// PeerObjectStore — 附近设备同步的对象枚举与 Core 桥接（Issue #988 / #1076）。
//
// ETS 只枚举、暂存传输对象并提供星图稳定 ID 合并候选；Core 重读 live 后裁决和落盘：
// - 对象空间仍是 `app/`、`projects/<id>/`；
// - `manifest.sync.json` 的 content_hash 保持 Core 现有 MD5 语义，
//   传输分片的完整性使用独立的 SHA-256（见 PeerSyncTransport）；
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

const SYNC_CONTENT_CHANGED_EVENT_ID: number = 1001

// 用户正文：不能按 mtime 直接跳过来自附近设备的版本，必须进入三路保护。
export function isPeerDocumentPath(path: string): boolean {
  return path.endsWith('/chapter.md')
}

// 注解的五类独立记录；和 Core 同步白名单使用相同的目录及 ID 约束。
export function isPeerAnnotationPath(path: string): boolean {
  return /^(?:app|projects\/[^/]+)\/annotations\/(?:tags|bindings|entries|anchors|links)\/[A-Za-z0-9_-]+\.json$/.test(path)
}

// 星图索引 / GraphMeta：必须按稳定 ID 合并，不能整文件 LWW。
export function isPeerStarMapSemanticPath(path: string): boolean {
  return PeerStarMapMerge.isSemanticPath(path)
}

// 星图节点/边/嵌入等对象文件：按对象 ID 独立存在，双方都改时保留本机并记录冲突。
export function isPeerStarMapObjectPath(path: string): boolean {
  return path.startsWith('app/starmaps/') && !isPeerStarMapSemanticPath(path) &&
    !path.endsWith('/manifest.sync.json')
}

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

interface ManifestFileRecord {
  path: string
  content_hash?: string
  updated_at_ms?: number
  deleted_at_ms?: number | null
  device_id?: string
  op?: string
  schema_version?: number
}

interface SyncManifest {
  files: ManifestFileRecord[]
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

  constructor(root: string = getAppDataRoot()) {
    this.root = root
    const context = getAppContext().getAbilityContext()
    this.localDeviceId = context === null
      ? 'unknown'
      : HarmonyDeviceIdentity.getOrCreateDeviceId(context)
  }

  listLocalObjects(): PeerStoredObject[] {
    const objects: Map<string, PeerStoredObject> = new Map<string, PeerStoredObject>()
    this.collectAppObjects(objects)
    this.collectProjectObjects(objects)
    return Array.from(objects.values())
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

  readLocalObject(path: string): PeerStoredContent | null {
    const target: LocalObjectTarget | null = this.resolveTarget(path)
    if (target === null || target.relativePath.endsWith('manifest.sync.json')) {
      return null
    }
    try {
      if (!fs.accessSync(target.absolutePath)) {
        return null
      }
      const bytes: Uint8Array = this.readBytes(target.absolutePath)
      const actualHash: string = PeerCrypto.md5Hex(bytes)
      const record: ManifestFileRecord | null = this.findManifestRecord(target, path)
      const stat = fs.statSync(target.absolutePath)
      // 旧 manifest 记录只有在“当前字节仍是记录里的版本”时才能沿用其时间/胜者身份。
      // 否则用户刚保存的新正文还带着旧记录的版本，发送端会把旧 MD5 和新字节混在一起。
      const recordMatches: boolean = record !== null && record.op === 'upsert' &&
        record.content_hash === actualHash
      return {
        object: {
          path: path,
          contentHash: actualHash,
          modifiedAtMs: recordMatches
            ? (record as ManifestFileRecord).updated_at_ms ?? stat.mtime * 1000
            : stat.mtime * 1000,
          deleted: false,
          deviceId: recordMatches && (record as ManifestFileRecord).device_id !== undefined
            ? (record as ManifestFileRecord).device_id as string : this.localDeviceId
        },
        bytes: bytes
      }
    } catch (_e) {
      return null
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

  private collectAppObjects(objects: Map<string, PeerStoredObject>): void {
    // 必须带 `app/` 前缀扫描；否则 settings.sync.json 会被错误截成 ings.sync.json。
    this.scanDirectory(this.root, 'app/', false, objects, new Set<string>())
    this.collectGroupManifests(objects)
    this.collectLegacyManifest(objects)
  }

  private collectProjectObjects(objects: Map<string, PeerStoredObject>): void {
    const projectsRoot: string = `${this.root}/projects`
    let entries: string[] = []
    try {
      entries = fs.listFileSync(projectsRoot)
    } catch (_e) {
      return
    }
    for (const projectId of entries) {
      const projectRoot: string = `${projectsRoot}/${projectId}`
      const stat = fs.statSync(projectRoot)
      if (!stat.isDirectory()) {
        continue
      }
      this.scanDirectory(projectRoot, `projects/${projectId}/`, true, objects, new Set<string>())
      const manifest: SyncManifest =
        this.readManifest(`${projectRoot}/app-meta/sync/manifest.sync.json`)
      manifest.files.forEach((record: ManifestFileRecord): void => {
        if (record.path === 'app-meta/sync/manifest.sync.json' ||
          !this.isProjectWhitelisted(record.path)) {
          return
        }
        this.addManifestRecord(objects, `projects/${projectId}/${record.path}`, record,
          `${projectRoot}/${record.path}`)
      })
    }
  }

  private collectGroupManifests(objects: Map<string, PeerStoredObject>): void {
    const groupsRoot: string = `${this.root}/app-meta/sync/groups`
    let groupDirs: string[] = []
    try {
      groupDirs = fs.listFileSync(groupsRoot)
    } catch (_e) {
      return
    }
    for (const groupDir of groupDirs) {
      const manifest: SyncManifest =
        this.readManifest(`${groupsRoot}/${groupDir}/manifest.sync.json`)
      manifest.files.forEach((record: ManifestFileRecord): void => {
        if (record.path.endsWith('manifest.sync.json') || !this.isAppWhitelisted(record.path)) {
          return
        }
        this.addManifestRecord(objects, `app/${record.path}`, record,
          `${this.root}/${record.path}`)
      })
    }
  }

  // 旧总 manifest 只补齐尚未迁移的组，不覆盖新 group manifest。
  private collectLegacyManifest(objects: Map<string, PeerStoredObject>): void {
    const legacy: SyncManifest = this.readManifest(`${this.root}/app-meta/sync/manifest.sync.json`)
    legacy.files.forEach((record: ManifestFileRecord): void => {
      if (record.path.endsWith('manifest.sync.json') || !this.isAppWhitelisted(record.path)) {
        return
      }
      const storageKey: string = this.appGroupStorageKey(record.path)
      if (this.appGroupManifestExists(storageKey)) {
        return
      }
      this.addManifestRecord(objects, `app/${record.path}`, record,
        `${this.root}/${record.path}`)
    })
  }

  private scanDirectory(directory: string, remotePrefix: string, projectScoped: boolean,
    objects: Map<string, PeerStoredObject>, visited: Set<string>): void {
    if (visited.has(directory)) {
      return
    }
    visited.add(directory)
    let entries: string[] = []
    try {
      entries = fs.listFileSync(directory)
    } catch (_e) {
      return
    }
    for (const name of entries) {
      if (name === 'manifest.sync.json' || name.endsWith('.peer-tmp') || name.endsWith('.lock') ||
        name.endsWith('.tmp')) {
        continue
      }
      const fullPath: string = `${directory}/${name}`
      const remotePath: string = `${remotePrefix}${name}`
      const stat = fs.statSync(fullPath)
      if (stat.isDirectory()) {
        this.scanDirectory(fullPath, `${remotePath}/`, projectScoped, objects, visited)
        continue
      }
      const relativePath: string = projectScoped
        ? remotePath.substring(`projects/`.length).split('/').slice(1).join('/')
        : remotePath.substring(`app/`.length)
      const allowed: boolean = projectScoped
        ? this.isProjectWhitelisted(relativePath)
        : this.isAppWhitelisted(relativePath)
      if (!allowed) {
        continue
      }
      let bytes: Uint8Array
      try {
        bytes = this.readBytes(fullPath)
      } catch (_e) {
        continue
      }
      const target: LocalObjectTarget | null = this.resolveTarget(remotePath)
      const record: ManifestFileRecord | null = target === null
        ? null : this.findManifestRecord(target, remotePath)
      const actualHash: string = PeerCrypto.md5Hex(bytes)
      const recordMatches: boolean = record !== null && record.op === 'upsert' &&
        record.content_hash === actualHash
      objects.set(remotePath, {
        path: remotePath,
        contentHash: actualHash,
        modifiedAtMs: recordMatches
          ? ((record as ManifestFileRecord).updated_at_ms ?? stat.mtime * 1000)
          : stat.mtime * 1000,
        deleted: false,
        deviceId: recordMatches && (record as ManifestFileRecord).device_id !== undefined
          ? (record as ManifestFileRecord).device_id as string : this.localDeviceId
      })
    }
  }

  private addManifestRecord(objects: Map<string, PeerStoredObject>, remotePath: string,
    record: ManifestFileRecord, absolutePath: string): void {
    if (record.op === 'delete') {
      let fileExists: boolean = false
      try {
        fileExists = fs.accessSync(absolutePath)
      } catch (_e) {
        fileExists = false
      }
      if (!fileExists) {
        objects.set(remotePath, {
          path: remotePath,
          contentHash: record.content_hash ?? '',
          modifiedAtMs: record.deleted_at_ms ?? record.updated_at_ms ?? 0,
          deleted: true,
          deviceId: record.device_id ?? 'unknown'
        })
        return
      }
    }
    try {
      const stat = fs.statSync(absolutePath)
      const bytes: Uint8Array = this.readBytes(absolutePath)
      const actualHash: string = PeerCrypto.md5Hex(bytes)
      const unchanged: boolean = record.op === 'upsert' && record.content_hash === actualHash
      objects.set(remotePath, {
        path: remotePath,
        contentHash: actualHash,
        modifiedAtMs: unchanged ? (record.updated_at_ms ?? stat.mtime * 1000) : stat.mtime * 1000,
        deleted: false,
        deviceId: unchanged && record.device_id !== undefined
          ? record.device_id : this.localDeviceId
      })
    } catch (_e) {
      // 清单仍是 upsert、文件已不存在：保留删除/冲突判断给业务层，不伪造墓碑。
    }
  }

  private findManifestRecord(target: LocalObjectTarget, remotePath: string): ManifestFileRecord | null {
    const manifest: SyncManifest = this.readManifest(target.manifestPath)
    const relative: string = target.relativePath
    for (const record of manifest.files) {
      if (record.path === relative) {
        return record
      }
    }
    return null
  }

  private readManifest(path: string): SyncManifest {
    try {
      if (!fs.accessSync(path)) {
        return { files: [] }
      }
      const text: string = PeerCrypto.utf8Decode(this.readBytes(path))
      const parsed: SyncManifest = JSON.parse(text) as SyncManifest
      if (parsed.files === undefined || !Array.isArray(parsed.files)) {
        return { files: [] }
      }
      return parsed
    } catch (_e) {
      return { files: [] }
    }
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
    if (relativePath === 'settings.sync.json') {
      return 'global'
    }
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

  private appGroupManifestExists(storageKey: string): boolean {
    try {
      return fs.accessSync(`${this.root}/app-meta/sync/groups/${storageKey}/manifest.sync.json`)
    } catch (_e) {
      return false
    }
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
    if (path === 'settings.sync.json' || path === 'app-meta/sync/manifest.sync.json') {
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
