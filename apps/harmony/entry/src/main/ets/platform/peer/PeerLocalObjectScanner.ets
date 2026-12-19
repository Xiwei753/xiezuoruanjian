// PeerLocalObjectScanner — 本机附近设备同步对象的枚举与读取。
//
// 清单枚举、manifest 解析、全量文件读取和 MD5 计算由 TaskPool 任务执行；
// 单对象读取复用扫描器在主线程完成。两者只接受沙箱 root、设备 ID 和对象路径，
// 不接触 Core 桥接、UI 注册表或用户设置内容。

import fs from '@ohos.file.fs'
import { PeerCrypto } from './PeerCrypto'
import { isPeerAnnotationPath } from './PeerPathRules'
import { PeerScanObject } from './PeerLocalObjectProtocol'

export interface ScannedPeerContent {
  object: PeerScanObject
  bytes: Uint8Array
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

interface LocalObjectTarget {
  absolutePath: string
  manifestPath: string
  relativePath: string
  projectScoped: boolean
}

function encodePathSegment(value: string): string {
  const bytes: Uint8Array = PeerCrypto.utf8Encode(value)
  let encoded: string = ''
  for (let i = 0; i < bytes.length; i++) {
    encoded += bytes[i].toString(16).padStart(2, '0')
  }
  return encoded
}

export class PeerLocalObjectScanner {
  private root: string
  private localDeviceId: string
  private manifestIndexCache: Map<string, Map<string, ManifestFileRecord>> =
    new Map<string, Map<string, ManifestFileRecord>>()

  constructor(root: string, localDeviceId: string) {
    this.root = root
    this.localDeviceId = localDeviceId
  }

  listLocalObjects(): PeerScanObject[] {
    const objects: Map<string, PeerScanObject> = new Map<string, PeerScanObject>()
    this.collectAppObjects(objects)
    this.collectProjectObjects(objects)
    return Array.from(objects.values())
  }

  readLocalObject(path: string): ScannedPeerContent | null {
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
      const record: ManifestFileRecord | null = this.findManifestRecord(target)
      const stat = fs.statSync(target.absolutePath)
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

  private collectAppObjects(objects: Map<string, PeerScanObject>): void {
    this.scanDirectory(`${this.root}/annotations`, 'app/annotations/', false, objects, new Set<string>())
    this.scanDirectory(`${this.root}/starmaps`, 'app/starmaps/', false, objects, new Set<string>())
    this.scanDirectory(`${this.root}/stats/events`, 'app/stats/events/', false, objects, new Set<string>())
    this.collectGroupManifests(objects)
    this.collectLegacyManifest(objects)
  }

  private collectProjectObjects(objects: Map<string, PeerScanObject>): void {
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
      this.scanFile(`${projectRoot}/project.json`, `projects/${projectId}/project.json`,
        true, objects)
      this.scanDirectory(`${projectRoot}/annotations`, `projects/${projectId}/annotations/`,
        true, objects, new Set<string>())
      this.scanDirectory(`${projectRoot}/characters`, `projects/${projectId}/characters/`,
        true, objects, new Set<string>())
      this.scanDirectory(`${projectRoot}/volumes`, `projects/${projectId}/volumes/`,
        true, objects, new Set<string>())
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

  private collectGroupManifests(objects: Map<string, PeerScanObject>): void {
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
  private collectLegacyManifest(objects: Map<string, PeerScanObject>): void {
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
    objects: Map<string, PeerScanObject>, visited: Set<string>): void {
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
      this.scanFile(fullPath, remotePath, projectScoped, objects)
    }
  }

  private scanFile(fullPath: string, remotePath: string,
    projectScoped: boolean, objects: Map<string, PeerScanObject>): void {
    const relativePath: string = projectScoped
      ? remotePath.substring(`projects/`.length).split('/').slice(1).join('/')
      : remotePath.substring(`app/`.length)
    const allowed: boolean = projectScoped
      ? this.isProjectWhitelisted(relativePath)
      : this.isAppWhitelisted(relativePath)
    if (!allowed) {
      return
    }
    let bytes: Uint8Array
    let mtime: number
    try {
      mtime = fs.statSync(fullPath).mtime
      bytes = this.readBytes(fullPath)
    } catch (_e) {
      return
    }
    const target: LocalObjectTarget | null = this.resolveTarget(remotePath)
    const record: ManifestFileRecord | null = target === null
      ? null : this.findManifestRecord(target)
    const actualHash: string = PeerCrypto.md5Hex(bytes)
    const recordMatches: boolean = record !== null && record.op === 'upsert' &&
      record.content_hash === actualHash
    objects.set(remotePath, {
      path: remotePath,
      contentHash: actualHash,
      modifiedAtMs: recordMatches
        ? ((record as ManifestFileRecord).updated_at_ms ?? mtime * 1000)
        : mtime * 1000,
      deleted: false,
      deviceId: recordMatches && (record as ManifestFileRecord).device_id !== undefined
        ? (record as ManifestFileRecord).device_id as string : this.localDeviceId
    })
  }

  private addManifestRecord(objects: Map<string, PeerScanObject>, remotePath: string,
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

  private findManifestRecord(target: LocalObjectTarget): ManifestFileRecord | null {
    let index: Map<string, ManifestFileRecord> | undefined =
      this.manifestIndexCache.get(target.manifestPath)
    if (index === undefined) {
      index = new Map<string, ManifestFileRecord>()
      const manifest: SyncManifest = this.readManifest(target.manifestPath)
      manifest.files.forEach((record: ManifestFileRecord): void => {
        index!.set(record.path, record)
      })
      this.manifestIndexCache.set(target.manifestPath, index)
    }
    return index.get(target.relativePath) ?? null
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
