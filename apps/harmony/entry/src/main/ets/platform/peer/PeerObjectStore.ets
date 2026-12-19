// PeerObjectStore — 附近设备同步的对象枚举与 Core 桥接（Issue #988 / #1076）。
//
// ETS 只枚举、暂存传输对象并提供星图稳定 ID 合并候选；Core 重读 live 后裁决和落盘：
// - 对象空间仍是 `app/`、`projects/<id>/`；
// - `manifest.sync.json` 的 content_hash 保持 Core 现有 MD5 语义，
//   传输文件的完整性使用独立的 SHA-256（见 PeerSyncTransport / PeerDfsFileChannel）；
// - App 对象按 Global / StarmapIndex / Starmap / StatsDevice 分组读取各自
//   的 group manifest，旧总 manifest 只作为未迁移组的回退；
// - 章节正文、注解、星图对象的三路裁决与 Peer 冲突快照由 Core 完成；
//   ACK 后才确认 Peer 基线，不借用 Git known_files。

import fs from '@ohos.file.fs'
import emitter from '@ohos.events.emitter'
import { getAppDataRoot, getAppContext } from '../../app/AppContext'
import { HarmonyDeviceIdentity } from '../identity/HarmonyDeviceIdentity'
import { NativeCoreModule } from '../../corebridge/native/NativeCoreModule'
import { PeerCrypto } from './PeerCrypto'
import { PeerStarMapMerge, PeerStarMapMergeResult } from './PeerStarMapMerge'
import { isPeerAnnotationPath, isPeerStarMapSemanticPath } from './PeerPathRules'
import { PeerLocalObjectTaskClient } from './PeerLocalObjectTaskClient'
import { PeerLocalObjectScanner } from './PeerLocalObjectScanner'

const SYNC_CONTENT_CHANGED_EVENT_ID: number = 1001

export interface PeerStoredObject {
  path: string
  // 现有 manifest 语义的 MD5（不是传输完整性 SHA-256）。
  contentHash: string
  modifiedAtMs: number
  deleted: boolean
  deviceId: string
}

export interface PeerStoredContent {
  object: PeerStoredObject
  bytes: Uint8Array
}

export interface PeerObjectCommitResult {
  success: boolean
  applied: number
  conflicts: number
  message: string
  // 本次真正落盘的对象版本；接收端 ACK 成功后再写入“附近设备共同基线”。
  appliedObjects?: PeerAgreementEntry[]
}

interface PeerSemanticMergeCandidate {
  localHash: string
  baseHash: string | null
  bytesBase64: string
  conflict: boolean
  description: string
}

interface PeerCoreCommitRequest {
  peerDeviceId: string
  localDeviceId: string
  path: string
  contentHash: string
  modifiedAtMs: number
  ownerDeviceId: string
  deleted: boolean
  bytesBase64: string
  semanticMerge: PeerSemanticMergeCandidate | null
}

interface PeerCoreCommitData {
  applied: boolean
  conflict: boolean
  contentHash: string
  deleted: boolean
}

// 附近设备自己的共同基线，按对端稳定 deviceId + 对象路径保存。
// 不写 Core 的 state.local.json:known_files；后者只能在 Git 同步成功提交后推进。
export interface PeerAgreementEntry {
  path: string
  contentHash: string
  deleted: boolean
}

interface PeerAgreementRecord {
  deviceId: string
  // v2 墓碑值带 !deleted: 前缀；这里只把存在的内容哈希用于星图候选合并。
  objects: Record<string, string>
  updatedAt: number
}

interface PeerAgreementFile {
  version: number
  devices: PeerAgreementRecord[]
}

interface StagedPeerObject extends PeerStoredObject {
  bytes: Uint8Array
}

interface LocalObjectTarget {
  absolutePath: string
  manifestPath: string
  relativePath: string
  projectScoped: boolean
}

function failed(message: string): PeerObjectCommitResult {
  return { success: false, applied: 0, conflicts: 0, message: message }
}

function encodePathSegment(value: string): string {
  const bytes: Uint8Array = PeerCrypto.utf8Encode(value)
  let encoded: string = ''
  for (let i = 0; i < bytes.length; i++) {
    encoded += bytes[i].toString(16).padStart(2, '0')
  }
  return encoded
}

export class PeerObjectStore {
  private root: string
  private localDeviceId: string
  private staged: Map<string, StagedPeerObject> = new Map<string, StagedPeerObject>()
  private core: NativeCoreModule = new NativeCoreModule()
  private taskClient: PeerLocalObjectTaskClient = PeerLocalObjectTaskClient.getInstance()
  private localScanner: PeerLocalObjectScanner | null = null

  constructor(root: string = getAppDataRoot()) {
    this.root = root
    const context = getAppContext().getAbilityContext()
    this.localDeviceId = context === null
      ? 'unknown'
      : HarmonyDeviceIdentity.getOrCreateDeviceId(context)
  }

  async listLocalObjects(): Promise<PeerStoredObject[]> {
    const scanned = await this.taskClient.scan(this.root, this.localDeviceId)
    return scanned.map((object): PeerStoredObject => {
      return {
        path: object.path,
        contentHash: object.contentHash,
        modifiedAtMs: object.modifiedAtMs,
        deleted: object.deleted,
        deviceId: object.deviceId
      }
    })
  }

  stagedPaths(): string[] {
    return Array.from(this.staged.keys())
  }

  // 只读取附近设备自己的共同基线；不会写 Git 的 known_files。
  // 必须以完整对象路径（app/... 或 projects/<id>/...）为键，不能只用项目内相对路径，
  // 否则不同项目中同名的 chapters/<id>/chapter.md 会互相覆盖基线。
  peerAgreementBase(peerDeviceId: string, path: string): string | null {
    if (peerDeviceId.length === 0) {
      return null
    }
    const target: LocalObjectTarget | null = this.resolveTarget(path)
    if (target === null) {
      return null
    }
    const file: PeerAgreementFile = this.readAgreements()
    const record: PeerAgreementRecord | undefined = file.devices.find(
      (item: PeerAgreementRecord): boolean => item.deviceId === peerDeviceId)
    if (record === undefined) {
      return null
    }
    const hash: string | undefined = record.objects[path]
    return hash === undefined || hash.length === 0 || hash.startsWith('!deleted:') ? null : hash
  }

  // 接收并 ACK 成功后调用：先落 live 文件/对象版本，再推进附近设备基线。
  confirmPeerObjects(peerDeviceId: string, entries: PeerAgreementEntry[]): void {
    if (peerDeviceId.length === 0 || entries.length === 0) {
      return
    }
    const raw: string = this.core.getNativeModule().nativeConfirmPeerAgreement(
      JSON.stringify({ peerDeviceId: peerDeviceId, entries: entries }))
    const result = this.core.parseRawEnvelope(raw)
    if (!result.success) {
      throw new Error(result.rawError ?? result.userMessage ?? '附近设备共同基线确认失败')
    }
  }

  // 单对象读取只做一次文件读取与 MD5，留在主线程；高频 TaskPool 任务会反复创建
  // Worker 并触发 EAWorkers 上限，导致对端请求无人应答。
  readLocalObject(path: string): PeerStoredContent | null {
    if (this.localScanner === null) {
      this.localScanner = new PeerLocalObjectScanner(this.root, this.localDeviceId)
    }
    const content = this.localScanner.readLocalObject(path)
    if (content === null) {
      return null
    }
    return {
      object: {
        path: content.object.path,
        contentHash: content.object.contentHash,
        modifiedAtMs: content.object.modifiedAtMs,
        deleted: content.object.deleted,
        deviceId: content.object.deviceId
      },
      bytes: content.bytes
    }
  }

  stageRemoteObject(path: string, bytes: Uint8Array, versionToken: string,
    modifiedAtMs: number, deleted: boolean, deviceId: string): PeerObjectCommitResult {
    const target: LocalObjectTarget | null = this.resolveTarget(path)
    if (target === null) {
      return failed(`不支持的同步对象路径：${path}`)
    }
    if (deleted) {
      this.staged.set(path, {
        path: path, contentHash: versionToken, modifiedAtMs: modifiedAtMs, deleted: true,
        deviceId: deviceId, bytes: new Uint8Array(0)
      })
      return { success: true, applied: 1, conflicts: 0, message: 'staged tombstone' }
    }
    const actualVersion: string = PeerCrypto.md5Hex(bytes)
    if (versionToken.length > 0 && versionToken !== actualVersion) {
      return failed('对象版本哈希不一致，已拒绝暂存')
    }
    this.staged.set(path, {
      path: path, contentHash: actualVersion, modifiedAtMs: modifiedAtMs, deleted: false,
      deviceId: deviceId, bytes: bytes
    })
    return { success: true, applied: 1, conflicts: 0, message: 'staged' }
  }

  async commitRemoteObjects(peerDeviceId: string = ''): Promise<PeerObjectCommitResult> {
    let applied: number = 0
    let conflicts: number = 0
    const appliedObjects: PeerAgreementEntry[] = []
    try {
      const pending: StagedPeerObject[] = Array.from(this.staged.values())
      // 星图成员表最后提交；每个对象仍由 Core 在工作区锁内重新比较和落盘。
      pending.sort((left: StagedPeerObject, right: StagedPeerObject): number =>
        this.commitOrder(left.path) - this.commitOrder(right.path))
      for (const object of pending) {
        if (object.path.endsWith('manifest.sync.json') ||
          this.isLocalOwnedStatsPartition(object.path)) {
          continue
        }
        const target: LocalObjectTarget | null = this.resolveTarget(object.path)
        if (target === null) {
          throw new Error(`无法解析对象路径：${object.path}`)
        }
        let semanticMerge: PeerSemanticMergeCandidate | null = null
        if (!object.deleted && isPeerStarMapSemanticPath(object.path)) {
          const localBytes: Uint8Array | null = this.readIfExists(target.absolutePath)
          if (localBytes !== null) {
            const localHash: string = PeerCrypto.md5Hex(localBytes)
            if (localHash !== object.contentHash) {
              const baseHash: string | null = this.peerAgreementBase(peerDeviceId, object.path)
              const hasBase: boolean = baseHash !== null
              const baseBytes: Uint8Array | undefined = baseHash === localHash ? localBytes :
                (baseHash === object.contentHash ? object.bytes : undefined)
              const merged: PeerStarMapMergeResult = PeerStarMapMerge.merge(object.path,
                localBytes, object.bytes, baseBytes, hasBase)
              semanticMerge = {
                localHash: localHash, baseHash: baseHash,
                bytesBase64: merged.conflict ? '' : PeerCrypto.base64Encode(merged.bytes),
                conflict: merged.conflict,
                description: merged.description
              }
            }
          }
        }
        const request: PeerCoreCommitRequest = {
          peerDeviceId: peerDeviceId, localDeviceId: this.localDeviceId,
          path: object.path, contentHash: object.contentHash,
          modifiedAtMs: Math.floor(object.modifiedAtMs), ownerDeviceId: object.deviceId,
          deleted: object.deleted,
          bytesBase64: object.deleted ? '' : PeerCrypto.base64Encode(object.bytes),
          semanticMerge: semanticMerge
        }
        const raw: string = await this.core.getNativeModule().nativeCommitPeerObject(JSON.stringify(request))
        const result = this.core.parseRawEnvelope(raw)
        if (!result.success || result.data === undefined) {
          throw new Error(result.rawError ?? result.userMessage ?? 'Core 提交附近设备对象失败')
        }
        const committed: PeerCoreCommitData = result.data as PeerCoreCommitData
        if (typeof committed.applied !== 'boolean' || typeof committed.conflict !== 'boolean' ||
          typeof committed.contentHash !== 'string' || typeof committed.deleted !== 'boolean') {
          throw new Error('Core 附近设备提交结果格式错误')
        }
        if (committed.conflict) {
          conflicts++
        }
        if (committed.applied) {
          applied++
          appliedObjects.push({ path: object.path, contentHash: committed.contentHash,
            deleted: committed.deleted })
        }
      }
      this.staged.clear()
      if (applied > 0 || conflicts > 0) {
        emitter.emit({ eventId: SYNC_CONTENT_CHANGED_EVENT_ID })
      }
      return { success: true, applied: applied, conflicts: conflicts,
        message: this.commitMessage(applied, conflicts), appliedObjects: appliedObjects }
    } catch (e) {
      return { success: false, applied: applied, conflicts: conflicts,
        message: `提交附近设备对象失败：${String(e)}`, appliedObjects: appliedObjects }
    }
  }

  private commitOrder(path: string): number {
    if (path === 'app/starmaps/index.json') {
      return 3
    }
    if (isPeerStarMapSemanticPath(path)) {
      return 2
    }
    return path.startsWith('app/starmaps/') ? 1 : 0
  }

  private agreementsPath(): string {
    return `${this.root}/app-meta/peer/agreements.local.json`
  }

  private readAgreements(): PeerAgreementFile {
    const path: string = this.agreementsPath()
    try {
      if (!fs.accessSync(path)) {
        return { version: 1, devices: [] }
      }
      const text: string = PeerCrypto.utf8Decode(this.readBytes(path))
      const parsed: PeerAgreementFile = JSON.parse(text) as PeerAgreementFile
      return {
        version: parsed.version ?? 1,
        devices: parsed.devices ?? []
      }
    } catch (_e) {
      // 损坏的附近设备基线不能当成“已同意”，更不能用它覆盖 Git 基线。
      return { version: 1, devices: [] }
    }
  }

  private commitMessage(applied: number, conflicts: number): string {
    if (conflicts > 0 && applied > 0) {
      return `已合并 ${applied} 个附近设备对象，另有 ${conflicts} 个冲突待处理`
    }
    if (conflicts > 0) {
      return `已记录 ${conflicts} 个附近设备冲突，本地内容未被覆盖`
    }
    return applied > 0 ? `已合并 ${applied} 个附近设备对象` : '没有需要提交的对象'
  }

  clearStaged(): void {
    this.staged.clear()
  }

  private readIfExists(path: string): Uint8Array | null {
    try {
      return fs.accessSync(path) ? this.readBytes(path) : null
    } catch (_e) {
      return null
    }
  }

  private isLocalOwnedStatsPartition(path: string): boolean {
    const match = /^app\/stats\/events\/([^/]+)\//.exec(path)
    return match !== null && match[1] === this.localDeviceId
  }

  private readBytes(path: string): Uint8Array {
    const stat = fs.statSync(path)
    const buffer: ArrayBuffer = new ArrayBuffer(stat.size)
    const file = fs.openSync(path, fs.OpenMode.READ_ONLY)
    try {
      fs.readSync(file.fd, buffer)
    } finally {
      fs.closeSync(file)
    }
    return new Uint8Array(buffer)
  }

  private resolveTarget(path: string): LocalObjectTarget | null {
    if (!this.isAllowedPath(path)) {
      return null
    }
    if (path.startsWith('projects/')) {
      const rest: string = path.substring('projects/'.length)
      const slash: number = rest.indexOf('/')
      if (slash <= 0) {
        return null
      }
      const projectId: string = rest.substring(0, slash)
      const relativePath: string = rest.substring(slash + 1)
      const projectRoot: string = `${this.root}/projects/${projectId}`
      return {
        absolutePath: `${projectRoot}/${relativePath}`,
        manifestPath: `${projectRoot}/app-meta/sync/manifest.sync.json`,
        relativePath: relativePath,
        projectScoped: true
      }
    }
    const relativePath: string = path.substring('app/'.length)
    return {
      absolutePath: `${this.root}/${relativePath}`,
      manifestPath: `${this.root}/app-meta/sync/groups/${this.appGroupStorageKey(relativePath)}/manifest.sync.json`,
      relativePath: relativePath,
      projectScoped: false
    }
  }

  private appGroupStorageKey(relativePath: string): string {
    if (relativePath === 'starmaps/index.json') {
      return 'starmap-index'
    }
    const statsMatch = /^stats\/events\/([^/]+)\//.exec(relativePath)
    if (statsMatch !== null) {
      return `stats-device-${encodePathSegment(statsMatch[1])}`
    }
    const starmapMatch = /^starmaps\/([^/]+?)(?:\.meta\.json|\/.*)/.exec(relativePath)
    if (starmapMatch !== null) {
      return `starmap-${encodePathSegment(starmapMatch[1])}`
    }
    return 'global'
  }

  private isAllowedPath(path: string): boolean {
    if (path.length === 0 || path.startsWith('/') || path.includes('\\') || path.includes('..')) {
      return false
    }
    if (path.startsWith('app/')) {
      return this.isAppWhitelisted(path.substring('app/'.length))
    }
    if (path.startsWith('projects/')) {
      const rest: string = path.substring('projects/'.length)
      const slash: number = rest.indexOf('/')
      if (slash <= 0) {
        return false
      }
      return this.isProjectWhitelisted(rest.substring(slash + 1))
    }
    return false
  }

  private isProjectWhitelisted(path: string): boolean {
    if (path === 'project.json' || path === 'app-meta/sync/manifest.sync.json') {
      return true
    }
    if (path.startsWith('characters/')) {
      return true
    }
    if (isPeerAnnotationPath(`app/${path}`)) {
      return true
    }
    if (path.startsWith('volumes/')) {
      return path.endsWith('/volume.json') || path.endsWith('/chapter.md') ||
        path.endsWith('/chapter.meta.json')
    }
    return false
  }

  private isAppWhitelisted(path: string): boolean {
    // 设置按设备保存，不进入近场同步；只同步全局注解、星图和统计事件。
    if (path === 'app-meta/sync/manifest.sync.json') {
      return true
    }
    if (isPeerAnnotationPath(`app/${path}`)) {
      return true
    }
    if (path.startsWith('starmaps/')) {
      return true
    }
    return /^stats\/events\/[^/]+\/\d{4}-\d{2}-\d{2}\.(events|sessions)\.jsonl$/.test(path)
  }
}
