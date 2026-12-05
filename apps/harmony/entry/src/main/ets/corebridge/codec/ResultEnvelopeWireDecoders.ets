// ─── ResultEnvelope Wire Decoders ───
// Issue #1077：本文件的 decoder 由 tools/bridge_codegen 从 Rust serde DTO 的
// Schemars 序列化契约生成；块外只保留 Core 契约无法表达的兼容逻辑。
// 不要手改生成块；改 Rust DTO 后运行：
//   cargo run --manifest-path tools/bridge_codegen/Cargo.toml -- --repo .

// <wire-generated>
// 本块由 tools/bridge_codegen 从 Rust serde DTO 的 Schemars 序列化契约生成。
// 不要手改 decoder：新增/修改字段只改 core/writer_core 的 Rust DTO，然后运行
//   cargo run --manifest-path tools/bridge_codegen/Cargo.toml -- --repo .
import { DecodeResult, ok, err, reqStr, optStr, reqNum, optNum, reqBool, optBool, nullStr, nullNum, nullObj, reqObj, optObj, reqArray, optArray, nullArray, reqStrArray, optStrArray, nullStrArray, reqNumArray, optNumArray, nullNumArray, decodeNumberTuple } from './WireDecodeSupport'
import { ProjectSummary } from '../dto/ProjectDtos'
import { AppSummary, ChangedEntity, ChapterLocation, RecentEdit, VolumeLocation } from '../dto/ResultEnvelope'
import { decodeProjectSummary } from './ProjectWireDecoders'

export function decodeAppSummary(data: Object): DecodeResult<AppSummary> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<AppSummary>('AppSummary: expected object')
  }
  const projectsR = reqArray(data, 'projects')
  if (!projectsR.ok) { return err<AppSummary>(`AppSummary.projects: ${projectsR.error ?? 'invalid'}`) }
  const projectsSrc: Object[] = projectsR.value ?? []
  const projects: ProjectSummary[] = []
  {
    for (let i = 0; i < projectsSrc.length; i++) {
      const item: Object = projectsSrc[i]
      const itemR = decodeProjectSummary(item)
      if (!itemR.ok || itemR.value === undefined) { return err<AppSummary>(`AppSummary.projects: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      projects.push(itemR.value)
    }
  }
  const recentEditR = nullObj(data, 'recentEdit')
  if (!recentEditR.ok) { return err<AppSummary>(`AppSummary.recentEdit: ${recentEditR.error ?? 'invalid'}`) }
  let recentEdit: RecentEdit | null = null
  if (recentEditR.value !== null && recentEditR.value !== undefined) {
    const recentEditDecoded = decodeRecentEdit(recentEditR.value)
    if (!recentEditDecoded.ok || recentEditDecoded.value === undefined) { return err<AppSummary>(`AppSummary.recentEdit: ${recentEditDecoded.error ?? 'decode failed'}`) }
    recentEdit = recentEditDecoded.value
  }
  const value: AppSummary = { projects: projects, recentEdit: recentEdit }
  return ok<AppSummary>(value)
}

export function decodeChangedEntity(data: Object): DecodeResult<ChangedEntity> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<ChangedEntity>('ChangedEntity: expected object')
  }
  const entityIdR = optStr(data, 'entityId')
  if (!entityIdR.ok) { return err<ChangedEntity>(`ChangedEntity.entityId: ${entityIdR.error ?? 'invalid'}`) }
  const entityId: string | undefined = entityIdR.value
  const entityTypeR = reqStr(data, 'entityType')
  if (!entityTypeR.ok || entityTypeR.value === undefined) { return err<ChangedEntity>(`ChangedEntity.entityType: ${entityTypeR.error ?? 'missing or wrong type'}`) }
  const entityType: string = entityTypeR.value
  const value: ChangedEntity = { entityId: entityId, entityType: entityType }
  return ok<ChangedEntity>(value)
}

export function decodeChapterLocation(data: Object): DecodeResult<ChapterLocation> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<ChapterLocation>('ChapterLocation: expected object')
  }
  const chapterIdR = reqStr(data, 'chapterId')
  if (!chapterIdR.ok || chapterIdR.value === undefined) { return err<ChapterLocation>(`ChapterLocation.chapterId: ${chapterIdR.error ?? 'missing or wrong type'}`) }
  const chapterId: string = chapterIdR.value
  const projectIdR = reqStr(data, 'projectId')
  if (!projectIdR.ok || projectIdR.value === undefined) { return err<ChapterLocation>(`ChapterLocation.projectId: ${projectIdR.error ?? 'missing or wrong type'}`) }
  const projectId: string = projectIdR.value
  const volumeIdR = reqStr(data, 'volumeId')
  if (!volumeIdR.ok || volumeIdR.value === undefined) { return err<ChapterLocation>(`ChapterLocation.volumeId: ${volumeIdR.error ?? 'missing or wrong type'}`) }
  const volumeId: string = volumeIdR.value
  const value: ChapterLocation = { chapterId: chapterId, projectId: projectId, volumeId: volumeId }
  return ok<ChapterLocation>(value)
}

export function decodeRecentEdit(data: Object): DecodeResult<RecentEdit> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<RecentEdit>('RecentEdit: expected object')
  }
  const chapterIdR = reqStr(data, 'chapterId')
  if (!chapterIdR.ok || chapterIdR.value === undefined) { return err<RecentEdit>(`RecentEdit.chapterId: ${chapterIdR.error ?? 'missing or wrong type'}`) }
  const chapterId: string = chapterIdR.value
  const projectIdR = reqStr(data, 'projectId')
  if (!projectIdR.ok || projectIdR.value === undefined) { return err<RecentEdit>(`RecentEdit.projectId: ${projectIdR.error ?? 'missing or wrong type'}`) }
  const projectId: string = projectIdR.value
  const timestampR = reqStr(data, 'timestamp')
  if (!timestampR.ok || timestampR.value === undefined) { return err<RecentEdit>(`RecentEdit.timestamp: ${timestampR.error ?? 'missing or wrong type'}`) }
  const timestamp: string = timestampR.value
  const volumeIdR = reqStr(data, 'volumeId')
  if (!volumeIdR.ok || volumeIdR.value === undefined) { return err<RecentEdit>(`RecentEdit.volumeId: ${volumeIdR.error ?? 'missing or wrong type'}`) }
  const volumeId: string = volumeIdR.value
  const value: RecentEdit = { chapterId: chapterId, projectId: projectId, timestamp: timestamp, volumeId: volumeId }
  return ok<RecentEdit>(value)
}

export function decodeVolumeLocation(data: Object): DecodeResult<VolumeLocation> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<VolumeLocation>('VolumeLocation: expected object')
  }
  const projectIdR = reqStr(data, 'projectId')
  if (!projectIdR.ok || projectIdR.value === undefined) { return err<VolumeLocation>(`VolumeLocation.projectId: ${projectIdR.error ?? 'missing or wrong type'}`) }
  const projectId: string = projectIdR.value
  const volumeIdR = reqStr(data, 'volumeId')
  if (!volumeIdR.ok || volumeIdR.value === undefined) { return err<VolumeLocation>(`VolumeLocation.volumeId: ${volumeIdR.error ?? 'missing or wrong type'}`) }
  const volumeId: string = volumeIdR.value
  const value: VolumeLocation = { projectId: projectId, volumeId: volumeId }
  return ok<VolumeLocation>(value)
}

// </wire-generated>
