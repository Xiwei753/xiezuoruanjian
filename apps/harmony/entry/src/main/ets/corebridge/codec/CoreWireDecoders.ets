// ─── Core Wire Decoders ───
// Issue #1077：Harmony 侧运行时数据解码。
//
// decoder 只认 Core 的 canonical camelCase DTO，不兼容页面私有别名。
// 发现契约不一致（字段缺失、类型错误）直接返回 `{ ok: false, error }`，
// Bridge 层据此构造 `SCHEMA_MISMATCH` ResultEnvelope，阻止 undefined 流到 UI。
//
// 本文件分三段：
// 1. 生成块：由 tools/bridge_codegen 从 Rust serde DTO 的 Schema 生成逐字段 decoder；
// 2. 共享 helper：WireDecodeSupport.ets（调用方直接从该模块导入 DecodeResult、
//    decodeArray、decodeOptional，不再经由本文件转出）；
// 3. 手写业务适配：旧字段兼容（StarMapNode.targetNodeId）、null→空串（AnnotationObjectRef）
//    和 internally tagged enum 的分支校验。只有这些函数手写字段访问。
//
// 不要手改生成块；新增/修改字段只改 core/writer_core 的 Rust DTO，然后运行
//   cargo run --manifest-path tools/bridge_codegen/Cargo.toml -- --repo .

// <wire-generated>
// 本块由 tools/bridge_codegen 从 Rust serde DTO 的 Schemars 序列化契约生成。
// 不要手改 decoder：新增/修改字段只改 core/writer_core 的 Rust DTO，然后运行
//   cargo run --manifest-path tools/bridge_codegen/Cargo.toml -- --repo .
import { DecodeResult, ok, err, reqStr, optStr, reqNum, optNum, reqBool, optBool, nullStr, nullNum, nullObj, reqObj, optObj, reqArray, optArray, nullArray, reqStrArray, optStrArray, nullStrArray, reqNumArray, optNumArray, nullNumArray, decodeNumberTuple } from './WireDecodeSupport'
import { AnnotationAutoMatchDto, AnnotationEditDto, AnnotationLinkOrigin, AnnotationLinkResolutionDto, AnnotationLinkResolutionState, AnnotationNamedEntryDto, AnnotationObjectKind, AnnotationObjectLinkDto, AnnotationObjectRefDto, AnnotationTagBindingDto, AnnotationTagDto, AnnotationTargetDto, AnnotationTextAnchorDto, ChapterAnnotationsDto } from '../dto/AnnotationDtos'
import { EditorConflictMaterialReceipt, EditorConflictMaterialWireRequest } from '../dto/EditorConflictDtos'
import { CompositionSession, DisplayPatch, EditorChange, EditorChangeKind, EditorChangeStatsInput, EditorCompositionState, EditorContentDelta, EditorEditOutcome, EditorEditResult, EditorOperationKind, EditorSessionSnapshot, EditorTransactionCause, OffsetMap, OffsetMapEntry, OffsetMapKind } from '../dto/EditorDtos'
import { ChapterContent, ChapterMeta, ChapterSaveReceipt, ChapterVersion, CurrentWritingSpeed, DateRange, MoveChapterOutcome, Project, ProjectStats, ProjectSummary, ProjectTree, ProjectWritingLifetimeStats, SpeedCurve, SpeedCurvePoint, Volume, VolumeTree, WritingStats } from '../dto/ProjectDtos'
import { AppSummary, ChangedEntity, ChapterLocation, RecentEdit, VolumeLocation, WireEnvelope } from '../dto/ResultEnvelope'
import { SearchContext, SearchField, SearchOriginScreen, SearchResult, SearchResultPage, SearchScope, SearchTarget } from '../dto/SearchDtos'
import { BuiltinThemeDto, DeviceInfo, LocalSettings, SyncableSettings, ThemeColorSchemeDto } from '../dto/SettingsDtos'
import { AnchorRole, CreateStarmapChildEmbedResult, EdgeKind, NodeType, ReviewStatus, SourceKind, StarMapAnchor, StarMapAnchorTarget, StarMapAssetKind, StarMapAssetRef, StarMapAssetReference, StarMapAssetScope, StarMapCrossLayerConnectionPlan, StarMapEdge, StarMapEdgePatch, StarMapEdgePatchInput, StarMapEmbed, StarMapEmbedPatch, StarMapEmbedPatchInput, StarMapGraph, StarMapLibraryEntry, StarMapLibraryEntryView, StarMapLibraryFolder, StarMapLibraryView, StarMapLink, StarMapLinkPatch, StarMapLinkPatchInput, StarMapMeta, StarMapNode, StarMapNodeAssetBinding, StarMapNodeContent, StarMapNodePatchInput, StarMapNodeStyle, StarMapNodeTrajectorySample, StarMapPathSegment, StarMapPoint, StarMapPortal, StarMapProvenance, StarMapResolvedPath, StarMapTargetDetail, StarMapTargetPath } from '../dto/StarMapDtos'
import { ContributionActorStats, ContributionCounts, ContributionDayActorStats, ContributionDayStats, ContributionDeviceStats, ContributionEntrypointStats, ContributionObjectTypeStats, ContributionSliceStats, ContributionStats, StarMapStatsRecord, StarMapStatsSummary, WritingActivitySegmentInput, WritingStatsExplorer, WritingStatsHeatmap, WritingStatsHeatmapDay, WritingStatsLifetime, WritingStatsPeriodCard, WritingStatsRecord, WritingStatsRecords, WritingStatsSelectedPeriod, WritingStatsTrend, WritingStatsTrendPoint } from '../dto/StatsDtos'
import { AllSyncConflictEntry, ChapterChangeReceipt, FullSyncDiagnosticsResult, FullSyncDryRunResult, FullSyncReport, FullSyncReportFailure, FullSyncResult, FullSyncState, FullSyncTargetPlan, FullSyncTargetResult, ProviderConfig, ProviderSecrets, SyncCapability, SyncConfig, SyncConflict, SyncConflictPreview, SyncCurrentTarget, SyncDiagnosticsResult, SyncOperationCounts, SyncOperationState, SyncPlan, SyncResult, SyncSecrets, SyncState } from '../dto/SyncDtos'

function isAnnotationLinkOrigin (value: Object): boolean {
  if (typeof value !== 'string') { return false }
  const text: string = value
  return ['manual'].includes(text)
}

function isAnnotationLinkResolutionState (value: Object): boolean {
  if (typeof value !== 'string') { return false }
  const text: string = value
  return ['exists', 'missing', 'projectNotDownloaded'].includes(text)
}

function isEditorChangeKind (value: Object): boolean {
  if (typeof value !== 'string') { return false }
  const text: string = value
  return ['Insert', 'Delete'].includes(text)
}

function isEditorEditOutcome (value: Object): boolean {
  if (typeof value !== 'string') { return false }
  const text: string = value
  return ['applied', 'appliedWithAdjustedSelection', 'noChange', 'staleRevision', 'invalidOffset', 'invalidRange'].includes(text)
}

function isEditorOperationKind (value: Object): boolean {
  if (typeof value !== 'string') { return false }
  const text: string = value
  return ['insert', 'delete', 'replace', 'cursorOnly', 'compositionUpdate', 'compositionCommit', 'compositionCancel', 'load', 'format'].includes(text)
}

function isEditorTransactionCause (value: Object): boolean {
  if (typeof value !== 'string') { return false }
  const text: string = value
  return ['Typing', 'Delete', 'ImeComposition', 'TypingCommit', 'Paste', 'Undo', 'Redo', 'Load', 'Format', 'Programmatic'].includes(text)
}

function isOffsetMapKind (value: Object): boolean {
  if (typeof value !== 'string') { return false }
  const text: string = value
  return ['identity', 'shifted'].includes(text)
}

function isSearchField (value: Object): boolean {
  if (typeof value !== 'string') { return false }
  const text: string = value
  return ['title', 'body'].includes(text)
}

function isSearchScope (value: Object): boolean {
  if (typeof value !== 'string') { return false }
  const text: string = value
  return ['chapterBody', 'chapterTitle', 'chapterNote', 'projectTitle', 'volumeTitle', 'starmapTitle', 'starmapNode', 'starmapEdgeLabel', 'starmapLink', 'starmapEmbed', 'annotationTag', 'annotationEntry', 'annotationLink', 'setting', 'all'].includes(text)
}

function isAnchorRole (value: Object): boolean {
  if (typeof value !== 'string') { return false }
  const text: string = value
  return ['Source', 'Destination', 'Reference', 'Custom'].includes(text)
}

function isStarMapAssetKind (value: Object): boolean {
  if (typeof value !== 'string') { return false }
  const text: string = value
  return ['node', 'starMap'].includes(text)
}

function isEdgeKind (value: Object): boolean {
  if (typeof value !== 'string') { return false }
  const text: string = value
  return ['Contains', 'References', 'AppearsIn', 'Causes', 'RelatedTo', 'LocatedAt', 'CharacterRelation', 'Timeline', 'Foreshadows', 'Resolves', 'DependsOn', 'ConflictsWith', 'Custom'].includes(text)
}

function isReviewStatus (value: Object): boolean {
  if (typeof value !== 'string') { return false }
  const text: string = value
  return ['Accepted', 'Draft', 'NeedsReview', 'Rejected', 'Unknown'].includes(text)
}

function isSourceKind (value: Object): boolean {
  if (typeof value !== 'string') { return false }
  const text: string = value
  return ['Human', 'Import', 'Plugin', 'Ai', 'System', 'Unknown'].includes(text)
}

export function decodeAllSyncConflictEntry(data: Object): DecodeResult<AllSyncConflictEntry> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<AllSyncConflictEntry>('AllSyncConflictEntry: expected object')
  }
  const conflictRevisionR = reqStr(data, 'conflictRevision')
  if (!conflictRevisionR.ok || conflictRevisionR.value === undefined) { return err<AllSyncConflictEntry>(`AllSyncConflictEntry.conflictRevision: ${conflictRevisionR.error ?? 'missing or wrong type'}`) }
  const conflictRevision: string = conflictRevisionR.value
  const createdAtR = reqNum(data, 'createdAt')
  if (!createdAtR.ok || createdAtR.value === undefined) { return err<AllSyncConflictEntry>(`AllSyncConflictEntry.createdAt: ${createdAtR.error ?? 'missing or wrong type'}`) }
  const createdAt: number = createdAtR.value
  const kindR = reqStr(data, 'kind')
  if (!kindR.ok || kindR.value === undefined) { return err<AllSyncConflictEntry>(`AllSyncConflictEntry.kind: ${kindR.error ?? 'missing or wrong type'}`) }
  const kind: string = kindR.value
  const pathR = reqStr(data, 'path')
  if (!pathR.ok || pathR.value === undefined) { return err<AllSyncConflictEntry>(`AllSyncConflictEntry.path: ${pathR.error ?? 'missing or wrong type'}`) }
  const path: string = pathR.value
  const projectIdR = reqStr(data, 'projectId')
  if (!projectIdR.ok || projectIdR.value === undefined) { return err<AllSyncConflictEntry>(`AllSyncConflictEntry.projectId: ${projectIdR.error ?? 'missing or wrong type'}`) }
  const projectId: string = projectIdR.value
  const projectTitleR = reqStr(data, 'projectTitle')
  if (!projectTitleR.ok || projectTitleR.value === undefined) { return err<AllSyncConflictEntry>(`AllSyncConflictEntry.projectTitle: ${projectTitleR.error ?? 'missing or wrong type'}`) }
  const projectTitle: string = projectTitleR.value
  const targetKindR = reqStr(data, 'targetKind')
  if (!targetKindR.ok || targetKindR.value === undefined) { return err<AllSyncConflictEntry>(`AllSyncConflictEntry.targetKind: ${targetKindR.error ?? 'missing or wrong type'}`) }
  const targetKind: string = targetKindR.value
  const value: AllSyncConflictEntry = { conflictRevision: conflictRevision, createdAt: createdAt, kind: kind, path: path, projectId: projectId, projectTitle: projectTitle, targetKind: targetKind }
  return ok<AllSyncConflictEntry>(value)
}

export function decodeAnnotationAutoMatch(data: Object): DecodeResult<AnnotationAutoMatchDto> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<AnnotationAutoMatchDto>('AnnotationAutoMatchDto: expected object')
  }
  const candidatesR = reqArray(data, 'candidates')
  if (!candidatesR.ok) { return err<AnnotationAutoMatchDto>(`AnnotationAutoMatchDto.candidates: ${candidatesR.error ?? 'invalid'}`) }
  const candidatesSrc: Object[] = candidatesR.value ?? []
  const candidates: AnnotationObjectRefDto[] = []
  {
    for (let i = 0; i < candidatesSrc.length; i++) {
      const item: Object = candidatesSrc[i]
      const itemR = decodeAnnotationObjectRef(item)
      if (!itemR.ok || itemR.value === undefined) { return err<AnnotationAutoMatchDto>(`AnnotationAutoMatchDto.candidates: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      candidates.push(itemR.value)
    }
  }
  const endByteR = reqNum(data, 'endByte')
  if (!endByteR.ok || endByteR.value === undefined) { return err<AnnotationAutoMatchDto>(`AnnotationAutoMatchDto.endByte: ${endByteR.error ?? 'missing or wrong type'}`) }
  const endByte: number = endByteR.value
  const entryIdsR = reqArray(data, 'entryIds')
  if (!entryIdsR.ok) { return err<AnnotationAutoMatchDto>(`AnnotationAutoMatchDto.entryIds: ${entryIdsR.error ?? 'invalid'}`) }
  const entryIdsSrc: Object[] = entryIdsR.value ?? []
  const entryIds: string[] = []
  {
    for (let i = 0; i < entryIdsSrc.length; i++) {
      const item: Object = entryIdsSrc[i]
      if (typeof item !== 'string') { return err<AnnotationAutoMatchDto>(`AnnotationAutoMatchDto.entryIds: item ${i} is not string`) }
      entryIds.push(item as string)
    }
  }
  const matchedTextR = reqStr(data, 'matchedText')
  if (!matchedTextR.ok || matchedTextR.value === undefined) { return err<AnnotationAutoMatchDto>(`AnnotationAutoMatchDto.matchedText: ${matchedTextR.error ?? 'missing or wrong type'}`) }
  const matchedText: string = matchedTextR.value
  const startByteR = reqNum(data, 'startByte')
  if (!startByteR.ok || startByteR.value === undefined) { return err<AnnotationAutoMatchDto>(`AnnotationAutoMatchDto.startByte: ${startByteR.error ?? 'missing or wrong type'}`) }
  const startByte: number = startByteR.value
  const value: AnnotationAutoMatchDto = { candidates: candidates, endByte: endByte, entryIds: entryIds, matchedText: matchedText, startByte: startByte }
  return ok<AnnotationAutoMatchDto>(value)
}

export function decodeAnnotationEdit(data: Object): DecodeResult<AnnotationEditDto> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<AnnotationEditDto>('AnnotationEditDto: expected object')
  }
  const newEndByteR = reqNum(data, 'newEndByte')
  if (!newEndByteR.ok || newEndByteR.value === undefined) { return err<AnnotationEditDto>(`AnnotationEditDto.newEndByte: ${newEndByteR.error ?? 'missing or wrong type'}`) }
  const newEndByte: number = newEndByteR.value
  const newStartByteR = reqNum(data, 'newStartByte')
  if (!newStartByteR.ok || newStartByteR.value === undefined) { return err<AnnotationEditDto>(`AnnotationEditDto.newStartByte: ${newStartByteR.error ?? 'missing or wrong type'}`) }
  const newStartByte: number = newStartByteR.value
  const oldEndByteR = reqNum(data, 'oldEndByte')
  if (!oldEndByteR.ok || oldEndByteR.value === undefined) { return err<AnnotationEditDto>(`AnnotationEditDto.oldEndByte: ${oldEndByteR.error ?? 'missing or wrong type'}`) }
  const oldEndByte: number = oldEndByteR.value
  const oldStartByteR = reqNum(data, 'oldStartByte')
  if (!oldStartByteR.ok || oldStartByteR.value === undefined) { return err<AnnotationEditDto>(`AnnotationEditDto.oldStartByte: ${oldStartByteR.error ?? 'missing or wrong type'}`) }
  const oldStartByte: number = oldStartByteR.value
  const value: AnnotationEditDto = { newEndByte: newEndByte, newStartByte: newStartByte, oldEndByte: oldEndByte, oldStartByte: oldStartByte }
  return ok<AnnotationEditDto>(value)
}

export function decodeAnnotationLinkResolution(data: Object): DecodeResult<AnnotationLinkResolutionDto> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<AnnotationLinkResolutionDto>('AnnotationLinkResolutionDto: expected object')
  }
  const stateR = reqStr(data, 'state')
  if (!stateR.ok || stateR.value === undefined) { return err<AnnotationLinkResolutionDto>(`AnnotationLinkResolutionDto.state: ${stateR.error ?? 'missing enum'}`) }
  if (!isAnnotationLinkResolutionState(stateR.value)) { return err<AnnotationLinkResolutionDto>(`AnnotationLinkResolutionDto.state: unknown enum value`) }
  const state: AnnotationLinkResolutionState = stateR.value as AnnotationLinkResolutionState
  const targetR = reqObj(data, 'target')
  if (!targetR.ok || targetR.value === undefined) { return err<AnnotationLinkResolutionDto>(`AnnotationLinkResolutionDto.target: ${targetR.error ?? 'missing object'}`) }
  const targetDecoded = decodeAnnotationTarget(targetR.value)
  if (!targetDecoded.ok || targetDecoded.value === undefined) { return err<AnnotationLinkResolutionDto>(`AnnotationLinkResolutionDto.target: ${targetDecoded.error ?? 'decode failed'}`) }
  const target: AnnotationTargetDto = targetDecoded.value
  const value: AnnotationLinkResolutionDto = { state: state, target: target }
  return ok<AnnotationLinkResolutionDto>(value)
}

export function decodeAnnotationNamedEntry(data: Object): DecodeResult<AnnotationNamedEntryDto> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<AnnotationNamedEntryDto>('AnnotationNamedEntryDto: expected object')
  }
  const aliasesR = reqArray(data, 'aliases')
  if (!aliasesR.ok) { return err<AnnotationNamedEntryDto>(`AnnotationNamedEntryDto.aliases: ${aliasesR.error ?? 'invalid'}`) }
  const aliasesSrc: Object[] = aliasesR.value ?? []
  const aliases: string[] = []
  {
    for (let i = 0; i < aliasesSrc.length; i++) {
      const item: Object = aliasesSrc[i]
      if (typeof item !== 'string') { return err<AnnotationNamedEntryDto>(`AnnotationNamedEntryDto.aliases: item ${i} is not string`) }
      aliases.push(item as string)
    }
  }
  const autoLinkEnabledR = reqBool(data, 'autoLinkEnabled')
  if (!autoLinkEnabledR.ok || autoLinkEnabledR.value === undefined) { return err<AnnotationNamedEntryDto>(`AnnotationNamedEntryDto.autoLinkEnabled: ${autoLinkEnabledR.error ?? 'missing or wrong type'}`) }
  const autoLinkEnabled: boolean = autoLinkEnabledR.value
  const canonicalNameR = reqStr(data, 'canonicalName')
  if (!canonicalNameR.ok || canonicalNameR.value === undefined) { return err<AnnotationNamedEntryDto>(`AnnotationNamedEntryDto.canonicalName: ${canonicalNameR.error ?? 'missing or wrong type'}`) }
  const canonicalName: string = canonicalNameR.value
  const confirmedMisspellingsR = reqArray(data, 'confirmedMisspellings')
  if (!confirmedMisspellingsR.ok) { return err<AnnotationNamedEntryDto>(`AnnotationNamedEntryDto.confirmedMisspellings: ${confirmedMisspellingsR.error ?? 'invalid'}`) }
  const confirmedMisspellingsSrc: Object[] = confirmedMisspellingsR.value ?? []
  const confirmedMisspellings: string[] = []
  {
    for (let i = 0; i < confirmedMisspellingsSrc.length; i++) {
      const item: Object = confirmedMisspellingsSrc[i]
      if (typeof item !== 'string') { return err<AnnotationNamedEntryDto>(`AnnotationNamedEntryDto.confirmedMisspellings: item ${i} is not string`) }
      confirmedMisspellings.push(item as string)
    }
  }
  const deletedAtMsR = nullNum(data, 'deletedAtMs')
  if (!deletedAtMsR.ok) { return err<AnnotationNamedEntryDto>(`AnnotationNamedEntryDto.deletedAtMs: ${deletedAtMsR.error ?? 'invalid'}`) }
  const deletedAtMs: number | null = deletedAtMsR.value ?? null
  const entryIdR = reqStr(data, 'entryId')
  if (!entryIdR.ok || entryIdR.value === undefined) { return err<AnnotationNamedEntryDto>(`AnnotationNamedEntryDto.entryId: ${entryIdR.error ?? 'missing or wrong type'}`) }
  const entryId: string = entryIdR.value
  const projectIdR = reqStr(data, 'projectId')
  if (!projectIdR.ok || projectIdR.value === undefined) { return err<AnnotationNamedEntryDto>(`AnnotationNamedEntryDto.projectId: ${projectIdR.error ?? 'missing or wrong type'}`) }
  const projectId: string = projectIdR.value
  const updatedAtMsR = reqNum(data, 'updatedAtMs')
  if (!updatedAtMsR.ok || updatedAtMsR.value === undefined) { return err<AnnotationNamedEntryDto>(`AnnotationNamedEntryDto.updatedAtMs: ${updatedAtMsR.error ?? 'missing or wrong type'}`) }
  const updatedAtMs: number = updatedAtMsR.value
  const value: AnnotationNamedEntryDto = { aliases: aliases, autoLinkEnabled: autoLinkEnabled, canonicalName: canonicalName, confirmedMisspellings: confirmedMisspellings, deletedAtMs: deletedAtMs, entryId: entryId, projectId: projectId, updatedAtMs: updatedAtMs }
  return ok<AnnotationNamedEntryDto>(value)
}

export function decodeAnnotationLink(data: Object): DecodeResult<AnnotationObjectLinkDto> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<AnnotationObjectLinkDto>('AnnotationObjectLinkDto: expected object')
  }
  const createdAtMsR = reqNum(data, 'createdAtMs')
  if (!createdAtMsR.ok || createdAtMsR.value === undefined) { return err<AnnotationObjectLinkDto>(`AnnotationObjectLinkDto.createdAtMs: ${createdAtMsR.error ?? 'missing or wrong type'}`) }
  const createdAtMs: number = createdAtMsR.value
  const deletedAtMsR = nullNum(data, 'deletedAtMs')
  if (!deletedAtMsR.ok) { return err<AnnotationObjectLinkDto>(`AnnotationObjectLinkDto.deletedAtMs: ${deletedAtMsR.error ?? 'invalid'}`) }
  const deletedAtMs: number | null = deletedAtMsR.value ?? null
  const labelR = nullStr(data, 'label')
  if (!labelR.ok) { return err<AnnotationObjectLinkDto>(`AnnotationObjectLinkDto.label: ${labelR.error ?? 'invalid'}`) }
  const label: string | null = labelR.value ?? null
  const linkIdR = reqStr(data, 'linkId')
  if (!linkIdR.ok || linkIdR.value === undefined) { return err<AnnotationObjectLinkDto>(`AnnotationObjectLinkDto.linkId: ${linkIdR.error ?? 'missing or wrong type'}`) }
  const linkId: string = linkIdR.value
  const originR = reqStr(data, 'origin')
  if (!originR.ok || originR.value === undefined) { return err<AnnotationObjectLinkDto>(`AnnotationObjectLinkDto.origin: ${originR.error ?? 'missing enum'}`) }
  if (!isAnnotationLinkOrigin(originR.value)) { return err<AnnotationObjectLinkDto>(`AnnotationObjectLinkDto.origin: unknown enum value`) }
  const origin: AnnotationLinkOrigin = originR.value as AnnotationLinkOrigin
  const sourceR = reqObj(data, 'source')
  if (!sourceR.ok || sourceR.value === undefined) { return err<AnnotationObjectLinkDto>(`AnnotationObjectLinkDto.source: ${sourceR.error ?? 'missing object'}`) }
  const sourceDecoded = decodeAnnotationObjectRef(sourceR.value)
  if (!sourceDecoded.ok || sourceDecoded.value === undefined) { return err<AnnotationObjectLinkDto>(`AnnotationObjectLinkDto.source: ${sourceDecoded.error ?? 'decode failed'}`) }
  const source: AnnotationObjectRefDto = sourceDecoded.value
  const targetR = reqObj(data, 'target')
  if (!targetR.ok || targetR.value === undefined) { return err<AnnotationObjectLinkDto>(`AnnotationObjectLinkDto.target: ${targetR.error ?? 'missing object'}`) }
  const targetDecoded = decodeAnnotationTarget(targetR.value)
  if (!targetDecoded.ok || targetDecoded.value === undefined) { return err<AnnotationObjectLinkDto>(`AnnotationObjectLinkDto.target: ${targetDecoded.error ?? 'decode failed'}`) }
  const target: AnnotationTargetDto = targetDecoded.value
  const updatedAtMsR = reqNum(data, 'updatedAtMs')
  if (!updatedAtMsR.ok || updatedAtMsR.value === undefined) { return err<AnnotationObjectLinkDto>(`AnnotationObjectLinkDto.updatedAtMs: ${updatedAtMsR.error ?? 'missing or wrong type'}`) }
  const updatedAtMs: number = updatedAtMsR.value
  const value: AnnotationObjectLinkDto = { createdAtMs: createdAtMs, deletedAtMs: deletedAtMs, label: label, linkId: linkId, origin: origin, source: source, target: target, updatedAtMs: updatedAtMs }
  return ok<AnnotationObjectLinkDto>(value)
}

export function decodeAnnotationTagBinding(data: Object): DecodeResult<AnnotationTagBindingDto> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<AnnotationTagBindingDto>('AnnotationTagBindingDto: expected object')
  }
  const bindingIdR = reqStr(data, 'bindingId')
  if (!bindingIdR.ok || bindingIdR.value === undefined) { return err<AnnotationTagBindingDto>(`AnnotationTagBindingDto.bindingId: ${bindingIdR.error ?? 'missing or wrong type'}`) }
  const bindingId: string = bindingIdR.value
  const deletedAtMsR = nullNum(data, 'deletedAtMs')
  if (!deletedAtMsR.ok) { return err<AnnotationTagBindingDto>(`AnnotationTagBindingDto.deletedAtMs: ${deletedAtMsR.error ?? 'invalid'}`) }
  const deletedAtMs: number | null = deletedAtMsR.value ?? null
  const projectIdR = reqStr(data, 'projectId')
  if (!projectIdR.ok || projectIdR.value === undefined) { return err<AnnotationTagBindingDto>(`AnnotationTagBindingDto.projectId: ${projectIdR.error ?? 'missing or wrong type'}`) }
  const projectId: string = projectIdR.value
  const tagIdR = reqStr(data, 'tagId')
  if (!tagIdR.ok || tagIdR.value === undefined) { return err<AnnotationTagBindingDto>(`AnnotationTagBindingDto.tagId: ${tagIdR.error ?? 'missing or wrong type'}`) }
  const tagId: string = tagIdR.value
  const targetR = reqObj(data, 'target')
  if (!targetR.ok || targetR.value === undefined) { return err<AnnotationTagBindingDto>(`AnnotationTagBindingDto.target: ${targetR.error ?? 'missing object'}`) }
  const targetDecoded = decodeAnnotationObjectRef(targetR.value)
  if (!targetDecoded.ok || targetDecoded.value === undefined) { return err<AnnotationTagBindingDto>(`AnnotationTagBindingDto.target: ${targetDecoded.error ?? 'decode failed'}`) }
  const target: AnnotationObjectRefDto = targetDecoded.value
  const updatedAtMsR = reqNum(data, 'updatedAtMs')
  if (!updatedAtMsR.ok || updatedAtMsR.value === undefined) { return err<AnnotationTagBindingDto>(`AnnotationTagBindingDto.updatedAtMs: ${updatedAtMsR.error ?? 'missing or wrong type'}`) }
  const updatedAtMs: number = updatedAtMsR.value
  const value: AnnotationTagBindingDto = { bindingId: bindingId, deletedAtMs: deletedAtMs, projectId: projectId, tagId: tagId, target: target, updatedAtMs: updatedAtMs }
  return ok<AnnotationTagBindingDto>(value)
}

export function decodeAnnotationTag(data: Object): DecodeResult<AnnotationTagDto> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<AnnotationTagDto>('AnnotationTagDto: expected object')
  }
  const colorR = nullStr(data, 'color')
  if (!colorR.ok) { return err<AnnotationTagDto>(`AnnotationTagDto.color: ${colorR.error ?? 'invalid'}`) }
  const color: string | null = colorR.value ?? null
  const deletedAtMsR = nullNum(data, 'deletedAtMs')
  if (!deletedAtMsR.ok) { return err<AnnotationTagDto>(`AnnotationTagDto.deletedAtMs: ${deletedAtMsR.error ?? 'invalid'}`) }
  const deletedAtMs: number | null = deletedAtMsR.value ?? null
  const nameR = reqStr(data, 'name')
  if (!nameR.ok || nameR.value === undefined) { return err<AnnotationTagDto>(`AnnotationTagDto.name: ${nameR.error ?? 'missing or wrong type'}`) }
  const name: string = nameR.value
  const projectIdR = reqStr(data, 'projectId')
  if (!projectIdR.ok || projectIdR.value === undefined) { return err<AnnotationTagDto>(`AnnotationTagDto.projectId: ${projectIdR.error ?? 'missing or wrong type'}`) }
  const projectId: string = projectIdR.value
  const tagIdR = reqStr(data, 'tagId')
  if (!tagIdR.ok || tagIdR.value === undefined) { return err<AnnotationTagDto>(`AnnotationTagDto.tagId: ${tagIdR.error ?? 'missing or wrong type'}`) }
  const tagId: string = tagIdR.value
  const updatedAtMsR = reqNum(data, 'updatedAtMs')
  if (!updatedAtMsR.ok || updatedAtMsR.value === undefined) { return err<AnnotationTagDto>(`AnnotationTagDto.updatedAtMs: ${updatedAtMsR.error ?? 'missing or wrong type'}`) }
  const updatedAtMs: number = updatedAtMsR.value
  const value: AnnotationTagDto = { color: color, deletedAtMs: deletedAtMs, name: name, projectId: projectId, tagId: tagId, updatedAtMs: updatedAtMs }
  return ok<AnnotationTagDto>(value)
}

export function decodeAnnotationTextAnchor(data: Object): DecodeResult<AnnotationTextAnchorDto> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<AnnotationTextAnchorDto>('AnnotationTextAnchorDto: expected object')
  }
  const anchorIdR = reqStr(data, 'anchorId')
  if (!anchorIdR.ok || anchorIdR.value === undefined) { return err<AnnotationTextAnchorDto>(`AnnotationTextAnchorDto.anchorId: ${anchorIdR.error ?? 'missing or wrong type'}`) }
  const anchorId: string = anchorIdR.value
  const chapterIdR = reqStr(data, 'chapterId')
  if (!chapterIdR.ok || chapterIdR.value === undefined) { return err<AnnotationTextAnchorDto>(`AnnotationTextAnchorDto.chapterId: ${chapterIdR.error ?? 'missing or wrong type'}`) }
  const chapterId: string = chapterIdR.value
  const deletedAtMsR = nullNum(data, 'deletedAtMs')
  if (!deletedAtMsR.ok) { return err<AnnotationTextAnchorDto>(`AnnotationTextAnchorDto.deletedAtMs: ${deletedAtMsR.error ?? 'invalid'}`) }
  const deletedAtMs: number | null = deletedAtMsR.value ?? null
  const endByteR = reqNum(data, 'endByte')
  if (!endByteR.ok || endByteR.value === undefined) { return err<AnnotationTextAnchorDto>(`AnnotationTextAnchorDto.endByte: ${endByteR.error ?? 'missing or wrong type'}`) }
  const endByte: number = endByteR.value
  const projectIdR = reqStr(data, 'projectId')
  if (!projectIdR.ok || projectIdR.value === undefined) { return err<AnnotationTextAnchorDto>(`AnnotationTextAnchorDto.projectId: ${projectIdR.error ?? 'missing or wrong type'}`) }
  const projectId: string = projectIdR.value
  const startByteR = reqNum(data, 'startByte')
  if (!startByteR.ok || startByteR.value === undefined) { return err<AnnotationTextAnchorDto>(`AnnotationTextAnchorDto.startByte: ${startByteR.error ?? 'missing or wrong type'}`) }
  const startByte: number = startByteR.value
  const updatedAtMsR = reqNum(data, 'updatedAtMs')
  if (!updatedAtMsR.ok || updatedAtMsR.value === undefined) { return err<AnnotationTextAnchorDto>(`AnnotationTextAnchorDto.updatedAtMs: ${updatedAtMsR.error ?? 'missing or wrong type'}`) }
  const updatedAtMs: number = updatedAtMsR.value
  const value: AnnotationTextAnchorDto = { anchorId: anchorId, chapterId: chapterId, deletedAtMs: deletedAtMs, endByte: endByte, projectId: projectId, startByte: startByte, updatedAtMs: updatedAtMs }
  return ok<AnnotationTextAnchorDto>(value)
}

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
  if (recentEditR.value !== null) {
    const recentEditDecoded = decodeRecentEdit(recentEditR.value)
    if (!recentEditDecoded.ok || recentEditDecoded.value === undefined) { return err<AppSummary>(`AppSummary.recentEdit: ${recentEditDecoded.error ?? 'decode failed'}`) }
    recentEdit = recentEditDecoded.value
  }
  const value: AppSummary = { projects: projects, recentEdit: recentEdit }
  return ok<AppSummary>(value)
}

export function decodeBuiltinTheme(data: Object): DecodeResult<BuiltinThemeDto> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<BuiltinThemeDto>('BuiltinThemeDto: expected object')
  }
  const dark_schemeR = reqObj(data, 'dark_scheme')
  if (!dark_schemeR.ok || dark_schemeR.value === undefined) { return err<BuiltinThemeDto>(`BuiltinThemeDto.dark_scheme: ${dark_schemeR.error ?? 'missing object'}`) }
  const dark_schemeDecoded = decodeThemeColorScheme(dark_schemeR.value)
  if (!dark_schemeDecoded.ok || dark_schemeDecoded.value === undefined) { return err<BuiltinThemeDto>(`BuiltinThemeDto.dark_scheme: ${dark_schemeDecoded.error ?? 'decode failed'}`) }
  const dark_scheme: ThemeColorSchemeDto = dark_schemeDecoded.value
  const light_schemeR = reqObj(data, 'light_scheme')
  if (!light_schemeR.ok || light_schemeR.value === undefined) { return err<BuiltinThemeDto>(`BuiltinThemeDto.light_scheme: ${light_schemeR.error ?? 'missing object'}`) }
  const light_schemeDecoded = decodeThemeColorScheme(light_schemeR.value)
  if (!light_schemeDecoded.ok || light_schemeDecoded.value === undefined) { return err<BuiltinThemeDto>(`BuiltinThemeDto.light_scheme: ${light_schemeDecoded.error ?? 'decode failed'}`) }
  const light_scheme: ThemeColorSchemeDto = light_schemeDecoded.value
  const nameR = reqStr(data, 'name')
  if (!nameR.ok || nameR.value === undefined) { return err<BuiltinThemeDto>(`BuiltinThemeDto.name: ${nameR.error ?? 'missing or wrong type'}`) }
  const name: string = nameR.value
  const theme_idR = reqStr(data, 'theme_id')
  if (!theme_idR.ok || theme_idR.value === undefined) { return err<BuiltinThemeDto>(`BuiltinThemeDto.theme_id: ${theme_idR.error ?? 'missing or wrong type'}`) }
  const theme_id: string = theme_idR.value
  const value: BuiltinThemeDto = { dark_scheme: dark_scheme, light_scheme: light_scheme, name: name, theme_id: theme_id }
  return ok<BuiltinThemeDto>(value)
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

export function decodeChapterAnnotations(data: Object): DecodeResult<ChapterAnnotationsDto> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<ChapterAnnotationsDto>('ChapterAnnotationsDto: expected object')
  }
  const anchorsR = reqArray(data, 'anchors')
  if (!anchorsR.ok) { return err<ChapterAnnotationsDto>(`ChapterAnnotationsDto.anchors: ${anchorsR.error ?? 'invalid'}`) }
  const anchorsSrc: Object[] = anchorsR.value ?? []
  const anchors: AnnotationTextAnchorDto[] = []
  {
    for (let i = 0; i < anchorsSrc.length; i++) {
      const item: Object = anchorsSrc[i]
      const itemR = decodeAnnotationTextAnchor(item)
      if (!itemR.ok || itemR.value === undefined) { return err<ChapterAnnotationsDto>(`ChapterAnnotationsDto.anchors: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      anchors.push(itemR.value)
    }
  }
  const autoMatchesR = reqArray(data, 'autoMatches')
  if (!autoMatchesR.ok) { return err<ChapterAnnotationsDto>(`ChapterAnnotationsDto.autoMatches: ${autoMatchesR.error ?? 'invalid'}`) }
  const autoMatchesSrc: Object[] = autoMatchesR.value ?? []
  const autoMatches: AnnotationAutoMatchDto[] = []
  {
    for (let i = 0; i < autoMatchesSrc.length; i++) {
      const item: Object = autoMatchesSrc[i]
      const itemR = decodeAnnotationAutoMatch(item)
      if (!itemR.ok || itemR.value === undefined) { return err<ChapterAnnotationsDto>(`ChapterAnnotationsDto.autoMatches: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      autoMatches.push(itemR.value)
    }
  }
  const baselineIdR = reqStr(data, 'baselineId')
  if (!baselineIdR.ok || baselineIdR.value === undefined) { return err<ChapterAnnotationsDto>(`ChapterAnnotationsDto.baselineId: ${baselineIdR.error ?? 'missing or wrong type'}`) }
  const baselineId: string = baselineIdR.value
  const bindingsR = reqArray(data, 'bindings')
  if (!bindingsR.ok) { return err<ChapterAnnotationsDto>(`ChapterAnnotationsDto.bindings: ${bindingsR.error ?? 'invalid'}`) }
  const bindingsSrc: Object[] = bindingsR.value ?? []
  const bindings: AnnotationTagBindingDto[] = []
  {
    for (let i = 0; i < bindingsSrc.length; i++) {
      const item: Object = bindingsSrc[i]
      const itemR = decodeAnnotationTagBinding(item)
      if (!itemR.ok || itemR.value === undefined) { return err<ChapterAnnotationsDto>(`ChapterAnnotationsDto.bindings: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      bindings.push(itemR.value)
    }
  }
  const chapterIdR = reqStr(data, 'chapterId')
  if (!chapterIdR.ok || chapterIdR.value === undefined) { return err<ChapterAnnotationsDto>(`ChapterAnnotationsDto.chapterId: ${chapterIdR.error ?? 'missing or wrong type'}`) }
  const chapterId: string = chapterIdR.value
  const linksR = reqArray(data, 'links')
  if (!linksR.ok) { return err<ChapterAnnotationsDto>(`ChapterAnnotationsDto.links: ${linksR.error ?? 'invalid'}`) }
  const linksSrc: Object[] = linksR.value ?? []
  const links: AnnotationObjectLinkDto[] = []
  {
    for (let i = 0; i < linksSrc.length; i++) {
      const item: Object = linksSrc[i]
      const itemR = decodeAnnotationLink(item)
      if (!itemR.ok || itemR.value === undefined) { return err<ChapterAnnotationsDto>(`ChapterAnnotationsDto.links: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      links.push(itemR.value)
    }
  }
  const projectIdR = reqStr(data, 'projectId')
  if (!projectIdR.ok || projectIdR.value === undefined) { return err<ChapterAnnotationsDto>(`ChapterAnnotationsDto.projectId: ${projectIdR.error ?? 'missing or wrong type'}`) }
  const projectId: string = projectIdR.value
  const textRevisionR = reqNum(data, 'textRevision')
  if (!textRevisionR.ok || textRevisionR.value === undefined) { return err<ChapterAnnotationsDto>(`ChapterAnnotationsDto.textRevision: ${textRevisionR.error ?? 'missing or wrong type'}`) }
  const textRevision: number = textRevisionR.value
  const value: ChapterAnnotationsDto = { anchors: anchors, autoMatches: autoMatches, baselineId: baselineId, bindings: bindings, chapterId: chapterId, links: links, projectId: projectId, textRevision: textRevision }
  return ok<ChapterAnnotationsDto>(value)
}

export function decodeChapterChangeReceipt(data: Object): DecodeResult<ChapterChangeReceipt> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<ChapterChangeReceipt>('ChapterChangeReceipt: expected object')
  }
  const afterR = nullObj(data, 'after')
  if (!afterR.ok) { return err<ChapterChangeReceipt>(`ChapterChangeReceipt.after: ${afterR.error ?? 'invalid'}`) }
  let after: ChapterVersion | null = null
  if (afterR.value !== null) {
    const afterDecoded = decodeChapterVersion(afterR.value)
    if (!afterDecoded.ok || afterDecoded.value === undefined) { return err<ChapterChangeReceipt>(`ChapterChangeReceipt.after: ${afterDecoded.error ?? 'decode failed'}`) }
    after = afterDecoded.value
  }
  const beforeR = nullObj(data, 'before')
  if (!beforeR.ok) { return err<ChapterChangeReceipt>(`ChapterChangeReceipt.before: ${beforeR.error ?? 'invalid'}`) }
  let before: ChapterVersion | null = null
  if (beforeR.value !== null) {
    const beforeDecoded = decodeChapterVersion(beforeR.value)
    if (!beforeDecoded.ok || beforeDecoded.value === undefined) { return err<ChapterChangeReceipt>(`ChapterChangeReceipt.before: ${beforeDecoded.error ?? 'decode failed'}`) }
    before = beforeDecoded.value
  }
  const chapterIdR = reqStr(data, 'chapterId')
  if (!chapterIdR.ok || chapterIdR.value === undefined) { return err<ChapterChangeReceipt>(`ChapterChangeReceipt.chapterId: ${chapterIdR.error ?? 'missing or wrong type'}`) }
  const chapterId: string = chapterIdR.value
  const contentChangedR = reqBool(data, 'contentChanged')
  if (!contentChangedR.ok || contentChangedR.value === undefined) { return err<ChapterChangeReceipt>(`ChapterChangeReceipt.contentChanged: ${contentChangedR.error ?? 'missing or wrong type'}`) }
  const contentChanged: boolean = contentChangedR.value
  const deletedR = reqBool(data, 'deleted')
  if (!deletedR.ok || deletedR.value === undefined) { return err<ChapterChangeReceipt>(`ChapterChangeReceipt.deleted: ${deletedR.error ?? 'missing or wrong type'}`) }
  const deleted: boolean = deletedR.value
  const operationIdR = reqStr(data, 'operationId')
  if (!operationIdR.ok || operationIdR.value === undefined) { return err<ChapterChangeReceipt>(`ChapterChangeReceipt.operationId: ${operationIdR.error ?? 'missing or wrong type'}`) }
  const operationId: string = operationIdR.value
  const projectIdR = reqStr(data, 'projectId')
  if (!projectIdR.ok || projectIdR.value === undefined) { return err<ChapterChangeReceipt>(`ChapterChangeReceipt.projectId: ${projectIdR.error ?? 'missing or wrong type'}`) }
  const projectId: string = projectIdR.value
  const volumeIdR = reqStr(data, 'volumeId')
  if (!volumeIdR.ok || volumeIdR.value === undefined) { return err<ChapterChangeReceipt>(`ChapterChangeReceipt.volumeId: ${volumeIdR.error ?? 'missing or wrong type'}`) }
  const volumeId: string = volumeIdR.value
  const value: ChapterChangeReceipt = { after: after, before: before, chapterId: chapterId, contentChanged: contentChanged, deleted: deleted, operationId: operationId, projectId: projectId, volumeId: volumeId }
  return ok<ChapterChangeReceipt>(value)
}

export function decodeChapterContent(data: Object): DecodeResult<ChapterContent> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<ChapterContent>('ChapterContent: expected object')
  }
  const contentR = reqStr(data, 'content')
  if (!contentR.ok || contentR.value === undefined) { return err<ChapterContent>(`ChapterContent.content: ${contentR.error ?? 'missing or wrong type'}`) }
  const content: string = contentR.value
  const metaR = reqObj(data, 'meta')
  if (!metaR.ok || metaR.value === undefined) { return err<ChapterContent>(`ChapterContent.meta: ${metaR.error ?? 'missing object'}`) }
  const metaDecoded = decodeChapterMeta(metaR.value)
  if (!metaDecoded.ok || metaDecoded.value === undefined) { return err<ChapterContent>(`ChapterContent.meta: ${metaDecoded.error ?? 'decode failed'}`) }
  const meta: ChapterMeta = metaDecoded.value
  const versionR = reqObj(data, 'version')
  if (!versionR.ok || versionR.value === undefined) { return err<ChapterContent>(`ChapterContent.version: ${versionR.error ?? 'missing object'}`) }
  const versionDecoded = decodeChapterVersion(versionR.value)
  if (!versionDecoded.ok || versionDecoded.value === undefined) { return err<ChapterContent>(`ChapterContent.version: ${versionDecoded.error ?? 'decode failed'}`) }
  const version: ChapterVersion = versionDecoded.value
  const value: ChapterContent = { content: content, meta: meta, version: version }
  return ok<ChapterContent>(value)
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

export function decodeChapterMeta(data: Object): DecodeResult<ChapterMeta> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<ChapterMeta>('ChapterMeta: expected object')
  }
  const createdAtR = reqStr(data, 'createdAt')
  if (!createdAtR.ok || createdAtR.value === undefined) { return err<ChapterMeta>(`ChapterMeta.createdAt: ${createdAtR.error ?? 'missing or wrong type'}`) }
  const createdAt: string = createdAtR.value
  const hashR = reqStr(data, 'hash')
  if (!hashR.ok || hashR.value === undefined) { return err<ChapterMeta>(`ChapterMeta.hash: ${hashR.error ?? 'missing or wrong type'}`) }
  const hash: string = hashR.value
  const idR = reqStr(data, 'id')
  if (!idR.ok || idR.value === undefined) { return err<ChapterMeta>(`ChapterMeta.id: ${idR.error ?? 'missing or wrong type'}`) }
  const id: string = idR.value
  const noteR = nullStr(data, 'note')
  if (!noteR.ok) { return err<ChapterMeta>(`ChapterMeta.note: ${noteR.error ?? 'invalid'}`) }
  const note: string | null = noteR.value ?? null
  const orderR = reqNum(data, 'order')
  if (!orderR.ok || orderR.value === undefined) { return err<ChapterMeta>(`ChapterMeta.order: ${orderR.error ?? 'missing or wrong type'}`) }
  const order: number = orderR.value
  const titleR = reqStr(data, 'title')
  if (!titleR.ok || titleR.value === undefined) { return err<ChapterMeta>(`ChapterMeta.title: ${titleR.error ?? 'missing or wrong type'}`) }
  const title: string = titleR.value
  const updatedAtR = reqStr(data, 'updatedAt')
  if (!updatedAtR.ok || updatedAtR.value === undefined) { return err<ChapterMeta>(`ChapterMeta.updatedAt: ${updatedAtR.error ?? 'missing or wrong type'}`) }
  const updatedAt: string = updatedAtR.value
  const wordCountR = reqNum(data, 'wordCount')
  if (!wordCountR.ok || wordCountR.value === undefined) { return err<ChapterMeta>(`ChapterMeta.wordCount: ${wordCountR.error ?? 'missing or wrong type'}`) }
  const wordCount: number = wordCountR.value
  const value: ChapterMeta = { createdAt: createdAt, hash: hash, id: id, note: note, order: order, title: title, updatedAt: updatedAt, wordCount: wordCount }
  return ok<ChapterMeta>(value)
}

export function decodeChapterSaveReceipt(data: Object): DecodeResult<ChapterSaveReceipt> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<ChapterSaveReceipt>('ChapterSaveReceipt: expected object')
  }
  const chapterRelativePathR = reqStr(data, 'chapterRelativePath')
  if (!chapterRelativePathR.ok || chapterRelativePathR.value === undefined) { return err<ChapterSaveReceipt>(`ChapterSaveReceipt.chapterRelativePath: ${chapterRelativePathR.error ?? 'missing or wrong type'}`) }
  const chapterRelativePath: string = chapterRelativePathR.value
  const commitSequenceR = reqNum(data, 'commitSequence')
  if (!commitSequenceR.ok || commitSequenceR.value === undefined) { return err<ChapterSaveReceipt>(`ChapterSaveReceipt.commitSequence: ${commitSequenceR.error ?? 'missing or wrong type'}`) }
  const commitSequence: number = commitSequenceR.value
  const contentHashR = reqStr(data, 'contentHash')
  if (!contentHashR.ok || contentHashR.value === undefined) { return err<ChapterSaveReceipt>(`ChapterSaveReceipt.contentHash: ${contentHashR.error ?? 'missing or wrong type'}`) }
  const contentHash: string = contentHashR.value
  const contentLenR = reqNum(data, 'contentLen')
  if (!contentLenR.ok || contentLenR.value === undefined) { return err<ChapterSaveReceipt>(`ChapterSaveReceipt.contentLen: ${contentLenR.error ?? 'missing or wrong type'}`) }
  const contentLen: number = contentLenR.value
  const metaHashR = reqStr(data, 'metaHash')
  if (!metaHashR.ok || metaHashR.value === undefined) { return err<ChapterSaveReceipt>(`ChapterSaveReceipt.metaHash: ${metaHashR.error ?? 'missing or wrong type'}`) }
  const metaHash: string = metaHashR.value
  const pendingProjectionsR = reqArray(data, 'pendingProjections')
  if (!pendingProjectionsR.ok) { return err<ChapterSaveReceipt>(`ChapterSaveReceipt.pendingProjections: ${pendingProjectionsR.error ?? 'invalid'}`) }
  const pendingProjectionsSrc: Object[] = pendingProjectionsR.value ?? []
  const pendingProjections: string[] = []
  {
    for (let i = 0; i < pendingProjectionsSrc.length; i++) {
      const item: Object = pendingProjectionsSrc[i]
      if (typeof item !== 'string') { return err<ChapterSaveReceipt>(`ChapterSaveReceipt.pendingProjections: item ${i} is not string`) }
      pendingProjections.push(item as string)
    }
  }
  const transactionIdR = reqStr(data, 'transactionId')
  if (!transactionIdR.ok || transactionIdR.value === undefined) { return err<ChapterSaveReceipt>(`ChapterSaveReceipt.transactionId: ${transactionIdR.error ?? 'missing or wrong type'}`) }
  const transactionId: string = transactionIdR.value
  const updatedAtR = reqStr(data, 'updatedAt')
  if (!updatedAtR.ok || updatedAtR.value === undefined) { return err<ChapterSaveReceipt>(`ChapterSaveReceipt.updatedAt: ${updatedAtR.error ?? 'missing or wrong type'}`) }
  const updatedAt: string = updatedAtR.value
  const versionR = reqObj(data, 'version')
  if (!versionR.ok || versionR.value === undefined) { return err<ChapterSaveReceipt>(`ChapterSaveReceipt.version: ${versionR.error ?? 'missing object'}`) }
  const versionDecoded = decodeChapterVersion(versionR.value)
  if (!versionDecoded.ok || versionDecoded.value === undefined) { return err<ChapterSaveReceipt>(`ChapterSaveReceipt.version: ${versionDecoded.error ?? 'decode failed'}`) }
  const version: ChapterVersion = versionDecoded.value
  const wordCountR = reqNum(data, 'wordCount')
  if (!wordCountR.ok || wordCountR.value === undefined) { return err<ChapterSaveReceipt>(`ChapterSaveReceipt.wordCount: ${wordCountR.error ?? 'missing or wrong type'}`) }
  const wordCount: number = wordCountR.value
  const value: ChapterSaveReceipt = { chapterRelativePath: chapterRelativePath, commitSequence: commitSequence, contentHash: contentHash, contentLen: contentLen, metaHash: metaHash, pendingProjections: pendingProjections, transactionId: transactionId, updatedAt: updatedAt, version: version, wordCount: wordCount }
  return ok<ChapterSaveReceipt>(value)
}

export function decodeChapterVersion(data: Object): DecodeResult<ChapterVersion> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<ChapterVersion>('ChapterVersion: expected object')
  }
  const contentSha256R = reqStr(data, 'contentSha256')
  if (!contentSha256R.ok || contentSha256R.value === undefined) { return err<ChapterVersion>(`ChapterVersion.contentSha256: ${contentSha256R.error ?? 'missing or wrong type'}`) }
  const contentSha256: string = contentSha256R.value
  const objectGenerationR = reqStr(data, 'objectGeneration')
  if (!objectGenerationR.ok || objectGenerationR.value === undefined) { return err<ChapterVersion>(`ChapterVersion.objectGeneration: ${objectGenerationR.error ?? 'missing or wrong type'}`) }
  const objectGeneration: string = objectGenerationR.value
  const revisionR = reqNum(data, 'revision')
  if (!revisionR.ok || revisionR.value === undefined) { return err<ChapterVersion>(`ChapterVersion.revision: ${revisionR.error ?? 'missing or wrong type'}`) }
  const revision: number = revisionR.value
  const value: ChapterVersion = { contentSha256: contentSha256, objectGeneration: objectGeneration, revision: revision }
  return ok<ChapterVersion>(value)
}

export function decodeCompositionSession(data: Object): DecodeResult<CompositionSession> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<CompositionSession>('CompositionSession: expected object')
  }
  const baseRevisionR = reqNum(data, 'baseRevision')
  if (!baseRevisionR.ok || baseRevisionR.value === undefined) { return err<CompositionSession>(`CompositionSession.baseRevision: ${baseRevisionR.error ?? 'missing or wrong type'}`) }
  const baseRevision: number = baseRevisionR.value
  const generationR = reqNum(data, 'generation')
  if (!generationR.ok || generationR.value === undefined) { return err<CompositionSession>(`CompositionSession.generation: ${generationR.error ?? 'missing or wrong type'}`) }
  const generation: number = generationR.value
  const sessionIdR = reqNum(data, 'sessionId')
  if (!sessionIdR.ok || sessionIdR.value === undefined) { return err<CompositionSession>(`CompositionSession.sessionId: ${sessionIdR.error ?? 'missing or wrong type'}`) }
  const sessionId: number = sessionIdR.value
  const value: CompositionSession = { baseRevision: baseRevision, generation: generation, sessionId: sessionId }
  return ok<CompositionSession>(value)
}

export function decodeContributionActorStats(data: Object): DecodeResult<ContributionActorStats> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<ContributionActorStats>('ContributionActorStats: expected object')
  }
  const actorR = reqStr(data, 'actor')
  if (!actorR.ok || actorR.value === undefined) { return err<ContributionActorStats>(`ContributionActorStats.actor: ${actorR.error ?? 'missing or wrong type'}`) }
  const actor: string = actorR.value
  const countsR = reqObj(data, 'counts')
  if (!countsR.ok || countsR.value === undefined) { return err<ContributionActorStats>(`ContributionActorStats.counts: ${countsR.error ?? 'missing object'}`) }
  const countsDecoded = decodeContributionCounts(countsR.value)
  if (!countsDecoded.ok || countsDecoded.value === undefined) { return err<ContributionActorStats>(`ContributionActorStats.counts: ${countsDecoded.error ?? 'decode failed'}`) }
  const counts: ContributionCounts = countsDecoded.value
  const retainedCharsR = reqNum(data, 'retainedChars')
  if (!retainedCharsR.ok || retainedCharsR.value === undefined) { return err<ContributionActorStats>(`ContributionActorStats.retainedChars: ${retainedCharsR.error ?? 'missing or wrong type'}`) }
  const retainedChars: number = retainedCharsR.value
  const value: ContributionActorStats = { actor: actor, counts: counts, retainedChars: retainedChars }
  return ok<ContributionActorStats>(value)
}

export function decodeContributionCounts(data: Object): DecodeResult<ContributionCounts> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<ContributionCounts>('ContributionCounts: expected object')
  }
  const aiDirectionOperationsR = reqNum(data, 'aiDirectionOperations')
  if (!aiDirectionOperationsR.ok || aiDirectionOperationsR.value === undefined) { return err<ContributionCounts>(`ContributionCounts.aiDirectionOperations: ${aiDirectionOperationsR.error ?? 'missing or wrong type'}`) }
  const aiDirectionOperations: number = aiDirectionOperationsR.value
  const aiInputCharsR = reqNum(data, 'aiInputChars')
  if (!aiInputCharsR.ok || aiInputCharsR.value === undefined) { return err<ContributionCounts>(`ContributionCounts.aiInputChars: ${aiInputCharsR.error ?? 'missing or wrong type'}`) }
  const aiInputChars: number = aiInputCharsR.value
  const aiOutputCharsR = reqNum(data, 'aiOutputChars')
  if (!aiOutputCharsR.ok || aiOutputCharsR.value === undefined) { return err<ContributionCounts>(`ContributionCounts.aiOutputChars: ${aiOutputCharsR.error ?? 'missing or wrong type'}`) }
  const aiOutputChars: number = aiOutputCharsR.value
  const createdObjectsR = reqNum(data, 'createdObjects')
  if (!createdObjectsR.ok || createdObjectsR.value === undefined) { return err<ContributionCounts>(`ContributionCounts.createdObjects: ${createdObjectsR.error ?? 'missing or wrong type'}`) }
  const createdObjects: number = createdObjectsR.value
  const deletedCharsR = reqNum(data, 'deletedChars')
  if (!deletedCharsR.ok || deletedCharsR.value === undefined) { return err<ContributionCounts>(`ContributionCounts.deletedChars: ${deletedCharsR.error ?? 'missing or wrong type'}`) }
  const deletedChars: number = deletedCharsR.value
  const deletedObjectsR = reqNum(data, 'deletedObjects')
  if (!deletedObjectsR.ok || deletedObjectsR.value === undefined) { return err<ContributionCounts>(`ContributionCounts.deletedObjects: ${deletedObjectsR.error ?? 'missing or wrong type'}`) }
  const deletedObjects: number = deletedObjectsR.value
  const insertedCharsR = reqNum(data, 'insertedChars')
  if (!insertedCharsR.ok || insertedCharsR.value === undefined) { return err<ContributionCounts>(`ContributionCounts.insertedChars: ${insertedCharsR.error ?? 'missing or wrong type'}`) }
  const insertedChars: number = insertedCharsR.value
  const linkedObjectsR = reqNum(data, 'linkedObjects')
  if (!linkedObjectsR.ok || linkedObjectsR.value === undefined) { return err<ContributionCounts>(`ContributionCounts.linkedObjects: ${linkedObjectsR.error ?? 'missing or wrong type'}`) }
  const linkedObjects: number = linkedObjectsR.value
  const modifiedCharsR = reqNum(data, 'modifiedChars')
  if (!modifiedCharsR.ok || modifiedCharsR.value === undefined) { return err<ContributionCounts>(`ContributionCounts.modifiedChars: ${modifiedCharsR.error ?? 'missing or wrong type'}`) }
  const modifiedChars: number = modifiedCharsR.value
  const operationsR = reqNum(data, 'operations')
  if (!operationsR.ok || operationsR.value === undefined) { return err<ContributionCounts>(`ContributionCounts.operations: ${operationsR.error ?? 'missing or wrong type'}`) }
  const operations: number = operationsR.value
  const unlinkedObjectsR = reqNum(data, 'unlinkedObjects')
  if (!unlinkedObjectsR.ok || unlinkedObjectsR.value === undefined) { return err<ContributionCounts>(`ContributionCounts.unlinkedObjects: ${unlinkedObjectsR.error ?? 'missing or wrong type'}`) }
  const unlinkedObjects: number = unlinkedObjectsR.value
  const updatedObjectsR = reqNum(data, 'updatedObjects')
  if (!updatedObjectsR.ok || updatedObjectsR.value === undefined) { return err<ContributionCounts>(`ContributionCounts.updatedObjects: ${updatedObjectsR.error ?? 'missing or wrong type'}`) }
  const updatedObjects: number = updatedObjectsR.value
  const value: ContributionCounts = { aiDirectionOperations: aiDirectionOperations, aiInputChars: aiInputChars, aiOutputChars: aiOutputChars, createdObjects: createdObjects, deletedChars: deletedChars, deletedObjects: deletedObjects, insertedChars: insertedChars, linkedObjects: linkedObjects, modifiedChars: modifiedChars, operations: operations, unlinkedObjects: unlinkedObjects, updatedObjects: updatedObjects }
  return ok<ContributionCounts>(value)
}

export function decodeContributionDayActorStats(data: Object): DecodeResult<ContributionDayActorStats> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<ContributionDayActorStats>('ContributionDayActorStats: expected object')
  }
  const actorR = reqStr(data, 'actor')
  if (!actorR.ok || actorR.value === undefined) { return err<ContributionDayActorStats>(`ContributionDayActorStats.actor: ${actorR.error ?? 'missing or wrong type'}`) }
  const actor: string = actorR.value
  const countsR = reqObj(data, 'counts')
  if (!countsR.ok || countsR.value === undefined) { return err<ContributionDayActorStats>(`ContributionDayActorStats.counts: ${countsR.error ?? 'missing object'}`) }
  const countsDecoded = decodeContributionCounts(countsR.value)
  if (!countsDecoded.ok || countsDecoded.value === undefined) { return err<ContributionDayActorStats>(`ContributionDayActorStats.counts: ${countsDecoded.error ?? 'decode failed'}`) }
  const counts: ContributionCounts = countsDecoded.value
  const dateR = reqStr(data, 'date')
  if (!dateR.ok || dateR.value === undefined) { return err<ContributionDayActorStats>(`ContributionDayActorStats.date: ${dateR.error ?? 'missing or wrong type'}`) }
  const date: string = dateR.value
  const entrypointsR = reqArray(data, 'entrypoints')
  if (!entrypointsR.ok) { return err<ContributionDayActorStats>(`ContributionDayActorStats.entrypoints: ${entrypointsR.error ?? 'invalid'}`) }
  const entrypointsSrc: Object[] = entrypointsR.value ?? []
  const entrypoints: ContributionEntrypointStats[] = []
  {
    for (let i = 0; i < entrypointsSrc.length; i++) {
      const item: Object = entrypointsSrc[i]
      const itemR = decodeContributionEntrypointStats(item)
      if (!itemR.ok || itemR.value === undefined) { return err<ContributionDayActorStats>(`ContributionDayActorStats.entrypoints: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      entrypoints.push(itemR.value)
    }
  }
  const slicesR = reqArray(data, 'slices')
  if (!slicesR.ok) { return err<ContributionDayActorStats>(`ContributionDayActorStats.slices: ${slicesR.error ?? 'invalid'}`) }
  const slicesSrc: Object[] = slicesR.value ?? []
  const slices: ContributionSliceStats[] = []
  {
    for (let i = 0; i < slicesSrc.length; i++) {
      const item: Object = slicesSrc[i]
      const itemR = decodeContributionSliceStats(item)
      if (!itemR.ok || itemR.value === undefined) { return err<ContributionDayActorStats>(`ContributionDayActorStats.slices: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      slices.push(itemR.value)
    }
  }
  const trustedOperationsR = reqNum(data, 'trustedOperations')
  if (!trustedOperationsR.ok || trustedOperationsR.value === undefined) { return err<ContributionDayActorStats>(`ContributionDayActorStats.trustedOperations: ${trustedOperationsR.error ?? 'missing or wrong type'}`) }
  const trustedOperations: number = trustedOperationsR.value
  const value: ContributionDayActorStats = { actor: actor, counts: counts, date: date, entrypoints: entrypoints, slices: slices, trustedOperations: trustedOperations }
  return ok<ContributionDayActorStats>(value)
}

export function decodeContributionDayStats(data: Object): DecodeResult<ContributionDayStats> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<ContributionDayStats>('ContributionDayStats: expected object')
  }
  const countsR = reqObj(data, 'counts')
  if (!countsR.ok || countsR.value === undefined) { return err<ContributionDayStats>(`ContributionDayStats.counts: ${countsR.error ?? 'missing object'}`) }
  const countsDecoded = decodeContributionCounts(countsR.value)
  if (!countsDecoded.ok || countsDecoded.value === undefined) { return err<ContributionDayStats>(`ContributionDayStats.counts: ${countsDecoded.error ?? 'decode failed'}`) }
  const counts: ContributionCounts = countsDecoded.value
  const dateR = reqStr(data, 'date')
  if (!dateR.ok || dateR.value === undefined) { return err<ContributionDayStats>(`ContributionDayStats.date: ${dateR.error ?? 'missing or wrong type'}`) }
  const date: string = dateR.value
  const value: ContributionDayStats = { counts: counts, date: date }
  return ok<ContributionDayStats>(value)
}

export function decodeContributionDeviceStats(data: Object): DecodeResult<ContributionDeviceStats> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<ContributionDeviceStats>('ContributionDeviceStats: expected object')
  }
  const countsR = reqObj(data, 'counts')
  if (!countsR.ok || countsR.value === undefined) { return err<ContributionDeviceStats>(`ContributionDeviceStats.counts: ${countsR.error ?? 'missing object'}`) }
  const countsDecoded = decodeContributionCounts(countsR.value)
  if (!countsDecoded.ok || countsDecoded.value === undefined) { return err<ContributionDeviceStats>(`ContributionDeviceStats.counts: ${countsDecoded.error ?? 'decode failed'}`) }
  const counts: ContributionCounts = countsDecoded.value
  const deviceIdR = reqStr(data, 'deviceId')
  if (!deviceIdR.ok || deviceIdR.value === undefined) { return err<ContributionDeviceStats>(`ContributionDeviceStats.deviceId: ${deviceIdR.error ?? 'missing or wrong type'}`) }
  const deviceId: string = deviceIdR.value
  const value: ContributionDeviceStats = { counts: counts, deviceId: deviceId }
  return ok<ContributionDeviceStats>(value)
}

export function decodeContributionEntrypointStats(data: Object): DecodeResult<ContributionEntrypointStats> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<ContributionEntrypointStats>('ContributionEntrypointStats: expected object')
  }
  const entrypointR = reqStr(data, 'entrypoint')
  if (!entrypointR.ok || entrypointR.value === undefined) { return err<ContributionEntrypointStats>(`ContributionEntrypointStats.entrypoint: ${entrypointR.error ?? 'missing or wrong type'}`) }
  const entrypoint: string = entrypointR.value
  const operationsR = reqNum(data, 'operations')
  if (!operationsR.ok || operationsR.value === undefined) { return err<ContributionEntrypointStats>(`ContributionEntrypointStats.operations: ${operationsR.error ?? 'missing or wrong type'}`) }
  const operations: number = operationsR.value
  const value: ContributionEntrypointStats = { entrypoint: entrypoint, operations: operations }
  return ok<ContributionEntrypointStats>(value)
}

export function decodeContributionObjectTypeStats(data: Object): DecodeResult<ContributionObjectTypeStats> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<ContributionObjectTypeStats>('ContributionObjectTypeStats: expected object')
  }
  const countsR = reqObj(data, 'counts')
  if (!countsR.ok || countsR.value === undefined) { return err<ContributionObjectTypeStats>(`ContributionObjectTypeStats.counts: ${countsR.error ?? 'missing object'}`) }
  const countsDecoded = decodeContributionCounts(countsR.value)
  if (!countsDecoded.ok || countsDecoded.value === undefined) { return err<ContributionObjectTypeStats>(`ContributionObjectTypeStats.counts: ${countsDecoded.error ?? 'decode failed'}`) }
  const counts: ContributionCounts = countsDecoded.value
  const objectTypeR = reqStr(data, 'objectType')
  if (!objectTypeR.ok || objectTypeR.value === undefined) { return err<ContributionObjectTypeStats>(`ContributionObjectTypeStats.objectType: ${objectTypeR.error ?? 'missing or wrong type'}`) }
  const objectType: string = objectTypeR.value
  const retainedCharsR = reqNum(data, 'retainedChars')
  if (!retainedCharsR.ok || retainedCharsR.value === undefined) { return err<ContributionObjectTypeStats>(`ContributionObjectTypeStats.retainedChars: ${retainedCharsR.error ?? 'missing or wrong type'}`) }
  const retainedChars: number = retainedCharsR.value
  const value: ContributionObjectTypeStats = { counts: counts, objectType: objectType, retainedChars: retainedChars }
  return ok<ContributionObjectTypeStats>(value)
}

export function decodeContributionSliceStats(data: Object): DecodeResult<ContributionSliceStats> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<ContributionSliceStats>('ContributionSliceStats: expected object')
  }
  const countsR = reqObj(data, 'counts')
  if (!countsR.ok || countsR.value === undefined) { return err<ContributionSliceStats>(`ContributionSliceStats.counts: ${countsR.error ?? 'missing object'}`) }
  const countsDecoded = decodeContributionCounts(countsR.value)
  if (!countsDecoded.ok || countsDecoded.value === undefined) { return err<ContributionSliceStats>(`ContributionSliceStats.counts: ${countsDecoded.error ?? 'decode failed'}`) }
  const counts: ContributionCounts = countsDecoded.value
  const hourR = reqNum(data, 'hour')
  if (!hourR.ok || hourR.value === undefined) { return err<ContributionSliceStats>(`ContributionSliceStats.hour: ${hourR.error ?? 'missing or wrong type'}`) }
  const hour: number = hourR.value
  const value: ContributionSliceStats = { counts: counts, hour: hour }
  return ok<ContributionSliceStats>(value)
}

export function decodeContributionStats(data: Object): DecodeResult<ContributionStats> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<ContributionStats>('ContributionStats: expected object')
  }
  const actorsR = reqArray(data, 'actors')
  if (!actorsR.ok) { return err<ContributionStats>(`ContributionStats.actors: ${actorsR.error ?? 'invalid'}`) }
  const actorsSrc: Object[] = actorsR.value ?? []
  const actors: ContributionActorStats[] = []
  {
    for (let i = 0; i < actorsSrc.length; i++) {
      const item: Object = actorsSrc[i]
      const itemR = decodeContributionActorStats(item)
      if (!itemR.ok || itemR.value === undefined) { return err<ContributionStats>(`ContributionStats.actors: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      actors.push(itemR.value)
    }
  }
  const dayActorsR = reqArray(data, 'dayActors')
  if (!dayActorsR.ok) { return err<ContributionStats>(`ContributionStats.dayActors: ${dayActorsR.error ?? 'invalid'}`) }
  const dayActorsSrc: Object[] = dayActorsR.value ?? []
  const dayActors: ContributionDayActorStats[] = []
  {
    for (let i = 0; i < dayActorsSrc.length; i++) {
      const item: Object = dayActorsSrc[i]
      const itemR = decodeContributionDayActorStats(item)
      if (!itemR.ok || itemR.value === undefined) { return err<ContributionStats>(`ContributionStats.dayActors: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      dayActors.push(itemR.value)
    }
  }
  const daysR = reqArray(data, 'days')
  if (!daysR.ok) { return err<ContributionStats>(`ContributionStats.days: ${daysR.error ?? 'invalid'}`) }
  const daysSrc: Object[] = daysR.value ?? []
  const days: ContributionDayStats[] = []
  {
    for (let i = 0; i < daysSrc.length; i++) {
      const item: Object = daysSrc[i]
      const itemR = decodeContributionDayStats(item)
      if (!itemR.ok || itemR.value === undefined) { return err<ContributionStats>(`ContributionStats.days: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      days.push(itemR.value)
    }
  }
  const devicesR = reqArray(data, 'devices')
  if (!devicesR.ok) { return err<ContributionStats>(`ContributionStats.devices: ${devicesR.error ?? 'invalid'}`) }
  const devicesSrc: Object[] = devicesR.value ?? []
  const devices: ContributionDeviceStats[] = []
  {
    for (let i = 0; i < devicesSrc.length; i++) {
      const item: Object = devicesSrc[i]
      const itemR = decodeContributionDeviceStats(item)
      if (!itemR.ok || itemR.value === undefined) { return err<ContributionStats>(`ContributionStats.devices: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      devices.push(itemR.value)
    }
  }
  const historyScopeR = reqStr(data, 'historyScope')
  if (!historyScopeR.ok || historyScopeR.value === undefined) { return err<ContributionStats>(`ContributionStats.historyScope: ${historyScopeR.error ?? 'missing or wrong type'}`) }
  const historyScope: string = historyScopeR.value
  const objectTypesR = reqArray(data, 'objectTypes')
  if (!objectTypesR.ok) { return err<ContributionStats>(`ContributionStats.objectTypes: ${objectTypesR.error ?? 'invalid'}`) }
  const objectTypesSrc: Object[] = objectTypesR.value ?? []
  const objectTypes: ContributionObjectTypeStats[] = []
  {
    for (let i = 0; i < objectTypesSrc.length; i++) {
      const item: Object = objectTypesSrc[i]
      const itemR = decodeContributionObjectTypeStats(item)
      if (!itemR.ok || itemR.value === undefined) { return err<ContributionStats>(`ContributionStats.objectTypes: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      objectTypes.push(itemR.value)
    }
  }
  const projectIdR = nullStr(data, 'projectId')
  if (!projectIdR.ok) { return err<ContributionStats>(`ContributionStats.projectId: ${projectIdR.error ?? 'invalid'}`) }
  const projectId: string | null = projectIdR.value ?? null
  const rangeR = reqObj(data, 'range')
  if (!rangeR.ok || rangeR.value === undefined) { return err<ContributionStats>(`ContributionStats.range: ${rangeR.error ?? 'missing object'}`) }
  const rangeDecoded = decodeDateRange(rangeR.value)
  if (!rangeDecoded.ok || rangeDecoded.value === undefined) { return err<ContributionStats>(`ContributionStats.range: ${rangeDecoded.error ?? 'decode failed'}`) }
  const range: DateRange = rangeDecoded.value
  const retainedTotalCharsR = reqNum(data, 'retainedTotalChars')
  if (!retainedTotalCharsR.ok || retainedTotalCharsR.value === undefined) { return err<ContributionStats>(`ContributionStats.retainedTotalChars: ${retainedTotalCharsR.error ?? 'missing or wrong type'}`) }
  const retainedTotalChars: number = retainedTotalCharsR.value
  const totalR = reqObj(data, 'total')
  if (!totalR.ok || totalR.value === undefined) { return err<ContributionStats>(`ContributionStats.total: ${totalR.error ?? 'missing object'}`) }
  const totalDecoded = decodeContributionCounts(totalR.value)
  if (!totalDecoded.ok || totalDecoded.value === undefined) { return err<ContributionStats>(`ContributionStats.total: ${totalDecoded.error ?? 'decode failed'}`) }
  const total: ContributionCounts = totalDecoded.value
  const value: ContributionStats = { actors: actors, dayActors: dayActors, days: days, devices: devices, historyScope: historyScope, objectTypes: objectTypes, projectId: projectId, range: range, retainedTotalChars: retainedTotalChars, total: total }
  return ok<ContributionStats>(value)
}

export function decodeCreateStarmapChildEmbedResult(data: Object): DecodeResult<CreateStarmapChildEmbedResult> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<CreateStarmapChildEmbedResult>('CreateStarmapChildEmbedResult: expected object')
  }
  const embedR = reqObj(data, 'embed')
  if (!embedR.ok || embedR.value === undefined) { return err<CreateStarmapChildEmbedResult>(`CreateStarmapChildEmbedResult.embed: ${embedR.error ?? 'missing object'}`) }
  const embedDecoded = decodeStarMapEmbed(embedR.value)
  if (!embedDecoded.ok || embedDecoded.value === undefined) { return err<CreateStarmapChildEmbedResult>(`CreateStarmapChildEmbedResult.embed: ${embedDecoded.error ?? 'decode failed'}`) }
  const embed: StarMapEmbed = embedDecoded.value
  const pendingR = reqBool(data, 'pending')
  if (!pendingR.ok || pendingR.value === undefined) { return err<CreateStarmapChildEmbedResult>(`CreateStarmapChildEmbedResult.pending: ${pendingR.error ?? 'missing or wrong type'}`) }
  const pending: boolean = pendingR.value
  const starmapR = reqObj(data, 'starmap')
  if (!starmapR.ok || starmapR.value === undefined) { return err<CreateStarmapChildEmbedResult>(`CreateStarmapChildEmbedResult.starmap: ${starmapR.error ?? 'missing object'}`) }
  const starmapDecoded = decodeStarMapMeta(starmapR.value)
  if (!starmapDecoded.ok || starmapDecoded.value === undefined) { return err<CreateStarmapChildEmbedResult>(`CreateStarmapChildEmbedResult.starmap: ${starmapDecoded.error ?? 'decode failed'}`) }
  const starmap: StarMapMeta = starmapDecoded.value
  const value: CreateStarmapChildEmbedResult = { embed: embed, pending: pending, starmap: starmap }
  return ok<CreateStarmapChildEmbedResult>(value)
}

export function decodeCurrentWritingSpeed(data: Object): DecodeResult<CurrentWritingSpeed> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<CurrentWritingSpeed>('CurrentWritingSpeed: expected object')
  }
  const charsPerMinuteR = reqNum(data, 'charsPerMinute')
  if (!charsPerMinuteR.ok || charsPerMinuteR.value === undefined) { return err<CurrentWritingSpeed>(`CurrentWritingSpeed.charsPerMinute: ${charsPerMinuteR.error ?? 'missing or wrong type'}`) }
  const charsPerMinute: number = charsPerMinuteR.value
  const charsTypedR = reqNum(data, 'charsTyped')
  if (!charsTypedR.ok || charsTypedR.value === undefined) { return err<CurrentWritingSpeed>(`CurrentWritingSpeed.charsTyped: ${charsTypedR.error ?? 'missing or wrong type'}`) }
  const charsTyped: number = charsTypedR.value
  const sampledAtMsR = reqNum(data, 'sampledAtMs')
  if (!sampledAtMsR.ok || sampledAtMsR.value === undefined) { return err<CurrentWritingSpeed>(`CurrentWritingSpeed.sampledAtMs: ${sampledAtMsR.error ?? 'missing or wrong type'}`) }
  const sampledAtMs: number = sampledAtMsR.value
  const windowSecondsR = reqNum(data, 'windowSeconds')
  if (!windowSecondsR.ok || windowSecondsR.value === undefined) { return err<CurrentWritingSpeed>(`CurrentWritingSpeed.windowSeconds: ${windowSecondsR.error ?? 'missing or wrong type'}`) }
  const windowSeconds: number = windowSecondsR.value
  const value: CurrentWritingSpeed = { charsPerMinute: charsPerMinute, charsTyped: charsTyped, sampledAtMs: sampledAtMs, windowSeconds: windowSeconds }
  return ok<CurrentWritingSpeed>(value)
}

export function decodeDateRange(data: Object): DecodeResult<DateRange> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<DateRange>('DateRange: expected object')
  }
  const endDateR = reqStr(data, 'endDate')
  if (!endDateR.ok || endDateR.value === undefined) { return err<DateRange>(`DateRange.endDate: ${endDateR.error ?? 'missing or wrong type'}`) }
  const endDate: string = endDateR.value
  const startDateR = reqStr(data, 'startDate')
  if (!startDateR.ok || startDateR.value === undefined) { return err<DateRange>(`DateRange.startDate: ${startDateR.error ?? 'missing or wrong type'}`) }
  const startDate: string = startDateR.value
  const value: DateRange = { endDate: endDate, startDate: startDate }
  return ok<DateRange>(value)
}

export function decodeDeviceInfo(data: Object): DecodeResult<DeviceInfo> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<DeviceInfo>('DeviceInfo: expected object')
  }
  const deviceClassR = reqStr(data, 'deviceClass')
  if (!deviceClassR.ok || deviceClassR.value === undefined) { return err<DeviceInfo>(`DeviceInfo.deviceClass: ${deviceClassR.error ?? 'missing or wrong type'}`) }
  const deviceClass: string = deviceClassR.value
  const deviceIdR = reqStr(data, 'deviceId')
  if (!deviceIdR.ok || deviceIdR.value === undefined) { return err<DeviceInfo>(`DeviceInfo.deviceId: ${deviceIdR.error ?? 'missing or wrong type'}`) }
  const deviceId: string = deviceIdR.value
  const platformR = reqStr(data, 'platform')
  if (!platformR.ok || platformR.value === undefined) { return err<DeviceInfo>(`DeviceInfo.platform: ${platformR.error ?? 'missing or wrong type'}`) }
  const platform: string = platformR.value
  const value: DeviceInfo = { deviceClass: deviceClass, deviceId: deviceId, platform: platform }
  return ok<DeviceInfo>(value)
}

export function decodeDisplayPatch(data: Object): DecodeResult<DisplayPatch> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<DisplayPatch>('DisplayPatch: expected object')
  }
  const baseRevisionR = reqNum(data, 'baseRevision')
  if (!baseRevisionR.ok || baseRevisionR.value === undefined) { return err<DisplayPatch>(`DisplayPatch.baseRevision: ${baseRevisionR.error ?? 'missing or wrong type'}`) }
  const baseRevision: number = baseRevisionR.value
  const insertedByteEndExclusiveR = reqNum(data, 'insertedByteEndExclusive')
  if (!insertedByteEndExclusiveR.ok || insertedByteEndExclusiveR.value === undefined) { return err<DisplayPatch>(`DisplayPatch.insertedByteEndExclusive: ${insertedByteEndExclusiveR.error ?? 'missing or wrong type'}`) }
  const insertedByteEndExclusive: number = insertedByteEndExclusiveR.value
  const insertedByteStartR = reqNum(data, 'insertedByteStart')
  if (!insertedByteStartR.ok || insertedByteStartR.value === undefined) { return err<DisplayPatch>(`DisplayPatch.insertedByteStart: ${insertedByteStartR.error ?? 'missing or wrong type'}`) }
  const insertedByteStart: number = insertedByteStartR.value
  const insertedTextR = reqStr(data, 'insertedText')
  if (!insertedTextR.ok || insertedTextR.value === undefined) { return err<DisplayPatch>(`DisplayPatch.insertedText: ${insertedTextR.error ?? 'missing or wrong type'}`) }
  const insertedText: string = insertedTextR.value
  const newRevisionR = reqNum(data, 'newRevision')
  if (!newRevisionR.ok || newRevisionR.value === undefined) { return err<DisplayPatch>(`DisplayPatch.newRevision: ${newRevisionR.error ?? 'missing or wrong type'}`) }
  const newRevision: number = newRevisionR.value
  const replaceByteEndExclusiveR = reqNum(data, 'replaceByteEndExclusive')
  if (!replaceByteEndExclusiveR.ok || replaceByteEndExclusiveR.value === undefined) { return err<DisplayPatch>(`DisplayPatch.replaceByteEndExclusive: ${replaceByteEndExclusiveR.error ?? 'missing or wrong type'}`) }
  const replaceByteEndExclusive: number = replaceByteEndExclusiveR.value
  const replaceByteStartR = reqNum(data, 'replaceByteStart')
  if (!replaceByteStartR.ok || replaceByteStartR.value === undefined) { return err<DisplayPatch>(`DisplayPatch.replaceByteStart: ${replaceByteStartR.error ?? 'missing or wrong type'}`) }
  const replaceByteStart: number = replaceByteStartR.value
  const resultingSelectionEndR = reqNum(data, 'resultingSelectionEnd')
  if (!resultingSelectionEndR.ok || resultingSelectionEndR.value === undefined) { return err<DisplayPatch>(`DisplayPatch.resultingSelectionEnd: ${resultingSelectionEndR.error ?? 'missing or wrong type'}`) }
  const resultingSelectionEnd: number = resultingSelectionEndR.value
  const resultingSelectionStartR = reqNum(data, 'resultingSelectionStart')
  if (!resultingSelectionStartR.ok || resultingSelectionStartR.value === undefined) { return err<DisplayPatch>(`DisplayPatch.resultingSelectionStart: ${resultingSelectionStartR.error ?? 'missing or wrong type'}`) }
  const resultingSelectionStart: number = resultingSelectionStartR.value
  const value: DisplayPatch = { baseRevision: baseRevision, insertedByteEndExclusive: insertedByteEndExclusive, insertedByteStart: insertedByteStart, insertedText: insertedText, newRevision: newRevision, replaceByteEndExclusive: replaceByteEndExclusive, replaceByteStart: replaceByteStart, resultingSelectionEnd: resultingSelectionEnd, resultingSelectionStart: resultingSelectionStart }
  return ok<DisplayPatch>(value)
}

export function decodeEditorChange(data: Object): DecodeResult<EditorChange> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<EditorChange>('EditorChange: expected object')
  }
  const indexR = reqNum(data, 'index')
  if (!indexR.ok || indexR.value === undefined) { return err<EditorChange>(`EditorChange.index: ${indexR.error ?? 'missing or wrong type'}`) }
  const index: number = indexR.value
  const kindR = reqStr(data, 'kind')
  if (!kindR.ok || kindR.value === undefined) { return err<EditorChange>(`EditorChange.kind: ${kindR.error ?? 'missing enum'}`) }
  if (!isEditorChangeKind(kindR.value)) { return err<EditorChange>(`EditorChange.kind: unknown enum value`) }
  const kind: EditorChangeKind = kindR.value as EditorChangeKind
  const textR = reqStr(data, 'text')
  if (!textR.ok || textR.value === undefined) { return err<EditorChange>(`EditorChange.text: ${textR.error ?? 'missing or wrong type'}`) }
  const text: string = textR.value
  const value: EditorChange = { index: index, kind: kind, text: text }
  return ok<EditorChange>(value)
}

export function decodeEditorCompositionState(data: Object): DecodeResult<EditorCompositionState> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<EditorCompositionState>('EditorCompositionState: expected object')
  }
  const baseRevisionR = reqNum(data, 'baseRevision')
  if (!baseRevisionR.ok || baseRevisionR.value === undefined) { return err<EditorCompositionState>(`EditorCompositionState.baseRevision: ${baseRevisionR.error ?? 'missing or wrong type'}`) }
  const baseRevision: number = baseRevisionR.value
  const generationR = reqNum(data, 'generation')
  if (!generationR.ok || generationR.value === undefined) { return err<EditorCompositionState>(`EditorCompositionState.generation: ${generationR.error ?? 'missing or wrong type'}`) }
  const generation: number = generationR.value
  const preeditCursorUtf16R = reqNum(data, 'preeditCursorUtf16')
  if (!preeditCursorUtf16R.ok || preeditCursorUtf16R.value === undefined) { return err<EditorCompositionState>(`EditorCompositionState.preeditCursorUtf16: ${preeditCursorUtf16R.error ?? 'missing or wrong type'}`) }
  const preeditCursorUtf16: number = preeditCursorUtf16R.value
  const preeditTextR = reqStr(data, 'preeditText')
  if (!preeditTextR.ok || preeditTextR.value === undefined) { return err<EditorCompositionState>(`EditorCompositionState.preeditText: ${preeditTextR.error ?? 'missing or wrong type'}`) }
  const preeditText: string = preeditTextR.value
  const replaceByteEndExclusiveR = reqNum(data, 'replaceByteEndExclusive')
  if (!replaceByteEndExclusiveR.ok || replaceByteEndExclusiveR.value === undefined) { return err<EditorCompositionState>(`EditorCompositionState.replaceByteEndExclusive: ${replaceByteEndExclusiveR.error ?? 'missing or wrong type'}`) }
  const replaceByteEndExclusive: number = replaceByteEndExclusiveR.value
  const replaceByteStartR = reqNum(data, 'replaceByteStart')
  if (!replaceByteStartR.ok || replaceByteStartR.value === undefined) { return err<EditorCompositionState>(`EditorCompositionState.replaceByteStart: ${replaceByteStartR.error ?? 'missing or wrong type'}`) }
  const replaceByteStart: number = replaceByteStartR.value
  const sessionIdR = reqNum(data, 'sessionId')
  if (!sessionIdR.ok || sessionIdR.value === undefined) { return err<EditorCompositionState>(`EditorCompositionState.sessionId: ${sessionIdR.error ?? 'missing or wrong type'}`) }
  const sessionId: number = sessionIdR.value
  const value: EditorCompositionState = { baseRevision: baseRevision, generation: generation, preeditCursorUtf16: preeditCursorUtf16, preeditText: preeditText, replaceByteEndExclusive: replaceByteEndExclusive, replaceByteStart: replaceByteStart, sessionId: sessionId }
  return ok<EditorCompositionState>(value)
}

export function decodeEditorConflictMaterialReceipt(data: Object): DecodeResult<EditorConflictMaterialReceipt> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<EditorConflictMaterialReceipt>('EditorConflictMaterialReceipt: expected object')
  }
  const conflictDirR = reqStr(data, 'conflictDir')
  if (!conflictDirR.ok || conflictDirR.value === undefined) { return err<EditorConflictMaterialReceipt>(`EditorConflictMaterialReceipt.conflictDir: ${conflictDirR.error ?? 'missing or wrong type'}`) }
  const conflictDir: string = conflictDirR.value
  const coreContentSha256R = reqStr(data, 'coreContentSha256')
  if (!coreContentSha256R.ok || coreContentSha256R.value === undefined) { return err<EditorConflictMaterialReceipt>(`EditorConflictMaterialReceipt.coreContentSha256: ${coreContentSha256R.error ?? 'missing or wrong type'}`) }
  const coreContentSha256: string = coreContentSha256R.value
  const nativeContentSha256R = reqStr(data, 'nativeContentSha256')
  if (!nativeContentSha256R.ok || nativeContentSha256R.value === undefined) { return err<EditorConflictMaterialReceipt>(`EditorConflictMaterialReceipt.nativeContentSha256: ${nativeContentSha256R.error ?? 'missing or wrong type'}`) }
  const nativeContentSha256: string = nativeContentSha256R.value
  const transactionIdR = reqStr(data, 'transactionId')
  if (!transactionIdR.ok || transactionIdR.value === undefined) { return err<EditorConflictMaterialReceipt>(`EditorConflictMaterialReceipt.transactionId: ${transactionIdR.error ?? 'missing or wrong type'}`) }
  const transactionId: string = transactionIdR.value
  const value: EditorConflictMaterialReceipt = { conflictDir: conflictDir, coreContentSha256: coreContentSha256, nativeContentSha256: nativeContentSha256, transactionId: transactionId }
  return ok<EditorConflictMaterialReceipt>(value)
}

export function decodeEditorContentDelta(data: Object): DecodeResult<EditorContentDelta> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<EditorContentDelta>('EditorContentDelta: expected object')
  }
  const deletedCharsR = reqNum(data, 'deletedChars')
  if (!deletedCharsR.ok || deletedCharsR.value === undefined) { return err<EditorContentDelta>(`EditorContentDelta.deletedChars: ${deletedCharsR.error ?? 'missing or wrong type'}`) }
  const deletedChars: number = deletedCharsR.value
  const deletedNonWhitespaceCharsR = reqNum(data, 'deletedNonWhitespaceChars')
  if (!deletedNonWhitespaceCharsR.ok || deletedNonWhitespaceCharsR.value === undefined) { return err<EditorContentDelta>(`EditorContentDelta.deletedNonWhitespaceChars: ${deletedNonWhitespaceCharsR.error ?? 'missing or wrong type'}`) }
  const deletedNonWhitespaceChars: number = deletedNonWhitespaceCharsR.value
  const insertedCharsR = reqNum(data, 'insertedChars')
  if (!insertedCharsR.ok || insertedCharsR.value === undefined) { return err<EditorContentDelta>(`EditorContentDelta.insertedChars: ${insertedCharsR.error ?? 'missing or wrong type'}`) }
  const insertedChars: number = insertedCharsR.value
  const insertedNonWhitespaceCharsR = reqNum(data, 'insertedNonWhitespaceChars')
  if (!insertedNonWhitespaceCharsR.ok || insertedNonWhitespaceCharsR.value === undefined) { return err<EditorContentDelta>(`EditorContentDelta.insertedNonWhitespaceChars: ${insertedNonWhitespaceCharsR.error ?? 'missing or wrong type'}`) }
  const insertedNonWhitespaceChars: number = insertedNonWhitespaceCharsR.value
  const value: EditorContentDelta = { deletedChars: deletedChars, deletedNonWhitespaceChars: deletedNonWhitespaceChars, insertedChars: insertedChars, insertedNonWhitespaceChars: insertedNonWhitespaceChars }
  return ok<EditorContentDelta>(value)
}

export function decodeEditorEditResult(data: Object): DecodeResult<EditorEditResult> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<EditorEditResult>('EditorEditResult: expected object')
  }
  const afterTextSha256R = reqStr(data, 'afterTextSha256')
  if (!afterTextSha256R.ok || afterTextSha256R.value === undefined) { return err<EditorEditResult>(`EditorEditResult.afterTextSha256: ${afterTextSha256R.error ?? 'missing or wrong type'}`) }
  const afterTextSha256: string = afterTextSha256R.value
  const baseRevisionR = reqNum(data, 'baseRevision')
  if (!baseRevisionR.ok || baseRevisionR.value === undefined) { return err<EditorEditResult>(`EditorEditResult.baseRevision: ${baseRevisionR.error ?? 'missing or wrong type'}`) }
  const baseRevision: number = baseRevisionR.value
  const beforeTextSha256R = reqStr(data, 'beforeTextSha256')
  if (!beforeTextSha256R.ok || beforeTextSha256R.value === undefined) { return err<EditorEditResult>(`EditorEditResult.beforeTextSha256: ${beforeTextSha256R.error ?? 'missing or wrong type'}`) }
  const beforeTextSha256: string = beforeTextSha256R.value
  const causeR = reqStr(data, 'cause')
  if (!causeR.ok || causeR.value === undefined) { return err<EditorEditResult>(`EditorEditResult.cause: ${causeR.error ?? 'missing enum'}`) }
  if (!isEditorTransactionCause(causeR.value)) { return err<EditorEditResult>(`EditorEditResult.cause: unknown enum value`) }
  const cause: EditorTransactionCause = causeR.value as EditorTransactionCause
  const changesR = reqArray(data, 'changes')
  if (!changesR.ok) { return err<EditorEditResult>(`EditorEditResult.changes: ${changesR.error ?? 'invalid'}`) }
  const changesSrc: Object[] = changesR.value ?? []
  const changes: EditorChange[] = []
  {
    for (let i = 0; i < changesSrc.length; i++) {
      const item: Object = changesSrc[i]
      const itemR = decodeEditorChange(item)
      if (!itemR.ok || itemR.value === undefined) { return err<EditorEditResult>(`EditorEditResult.changes: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      changes.push(itemR.value)
    }
  }
  const compositionR = optObj(data, 'composition')
  if (!compositionR.ok) { return err<EditorEditResult>(`EditorEditResult.composition: ${compositionR.error ?? 'invalid'}`) }
  let composition: EditorCompositionState | undefined = undefined
  if (compositionR.value !== undefined) {
    const compositionDecoded = decodeEditorCompositionState(compositionR.value)
    if (!compositionDecoded.ok || compositionDecoded.value === undefined) { return err<EditorEditResult>(`EditorEditResult.composition: ${compositionDecoded.error ?? 'decode failed'}`) }
    composition = compositionDecoded.value
  }
  const compositionSessionR = optObj(data, 'compositionSession')
  if (!compositionSessionR.ok) { return err<EditorEditResult>(`EditorEditResult.compositionSession: ${compositionSessionR.error ?? 'invalid'}`) }
  let compositionSession: CompositionSession | undefined = undefined
  if (compositionSessionR.value !== undefined) {
    const compositionSessionDecoded = decodeCompositionSession(compositionSessionR.value)
    if (!compositionSessionDecoded.ok || compositionSessionDecoded.value === undefined) { return err<EditorEditResult>(`EditorEditResult.compositionSession: ${compositionSessionDecoded.error ?? 'decode failed'}`) }
    compositionSession = compositionSessionDecoded.value
  }
  const contentDeltaR = reqObj(data, 'contentDelta')
  if (!contentDeltaR.ok || contentDeltaR.value === undefined) { return err<EditorEditResult>(`EditorEditResult.contentDelta: ${contentDeltaR.error ?? 'missing object'}`) }
  const contentDeltaDecoded = decodeEditorContentDelta(contentDeltaR.value)
  if (!contentDeltaDecoded.ok || contentDeltaDecoded.value === undefined) { return err<EditorEditResult>(`EditorEditResult.contentDelta: ${contentDeltaDecoded.error ?? 'decode failed'}`) }
  const contentDelta: EditorContentDelta = contentDeltaDecoded.value
  const displayPatchesR = reqArray(data, 'displayPatches')
  if (!displayPatchesR.ok) { return err<EditorEditResult>(`EditorEditResult.displayPatches: ${displayPatchesR.error ?? 'invalid'}`) }
  const displayPatchesSrc: Object[] = displayPatchesR.value ?? []
  const displayPatches: DisplayPatch[] = []
  {
    for (let i = 0; i < displayPatchesSrc.length; i++) {
      const item: Object = displayPatchesSrc[i]
      const itemR = decodeDisplayPatch(item)
      if (!itemR.ok || itemR.value === undefined) { return err<EditorEditResult>(`EditorEditResult.displayPatches: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      displayPatches.push(itemR.value)
    }
  }
  const newRevisionR = reqNum(data, 'newRevision')
  if (!newRevisionR.ok || newRevisionR.value === undefined) { return err<EditorEditResult>(`EditorEditResult.newRevision: ${newRevisionR.error ?? 'missing or wrong type'}`) }
  const newRevision: number = newRevisionR.value
  const newSelectionAnchorR = reqNum(data, 'newSelectionAnchor')
  if (!newSelectionAnchorR.ok || newSelectionAnchorR.value === undefined) { return err<EditorEditResult>(`EditorEditResult.newSelectionAnchor: ${newSelectionAnchorR.error ?? 'missing or wrong type'}`) }
  const newSelectionAnchor: number = newSelectionAnchorR.value
  const newSelectionHeadR = reqNum(data, 'newSelectionHead')
  if (!newSelectionHeadR.ok || newSelectionHeadR.value === undefined) { return err<EditorEditResult>(`EditorEditResult.newSelectionHead: ${newSelectionHeadR.error ?? 'missing or wrong type'}`) }
  const newSelectionHead: number = newSelectionHeadR.value
  const offsetMapR = optObj(data, 'offsetMap')
  if (!offsetMapR.ok) { return err<EditorEditResult>(`EditorEditResult.offsetMap: ${offsetMapR.error ?? 'invalid'}`) }
  let offsetMap: OffsetMap | undefined = undefined
  if (offsetMapR.value !== undefined) {
    const offsetMapDecoded = decodeOffsetMap(offsetMapR.value)
    if (!offsetMapDecoded.ok || offsetMapDecoded.value === undefined) { return err<EditorEditResult>(`EditorEditResult.offsetMap: ${offsetMapDecoded.error ?? 'decode failed'}`) }
    offsetMap = offsetMapDecoded.value
  }
  const oldSelectionAnchorR = reqNum(data, 'oldSelectionAnchor')
  if (!oldSelectionAnchorR.ok || oldSelectionAnchorR.value === undefined) { return err<EditorEditResult>(`EditorEditResult.oldSelectionAnchor: ${oldSelectionAnchorR.error ?? 'missing or wrong type'}`) }
  const oldSelectionAnchor: number = oldSelectionAnchorR.value
  const oldSelectionHeadR = reqNum(data, 'oldSelectionHead')
  if (!oldSelectionHeadR.ok || oldSelectionHeadR.value === undefined) { return err<EditorEditResult>(`EditorEditResult.oldSelectionHead: ${oldSelectionHeadR.error ?? 'missing or wrong type'}`) }
  const oldSelectionHead: number = oldSelectionHeadR.value
  const operationKindR = reqStr(data, 'operationKind')
  if (!operationKindR.ok || operationKindR.value === undefined) { return err<EditorEditResult>(`EditorEditResult.operationKind: ${operationKindR.error ?? 'missing enum'}`) }
  if (!isEditorOperationKind(operationKindR.value)) { return err<EditorEditResult>(`EditorEditResult.operationKind: unknown enum value`) }
  const operationKind: EditorOperationKind = operationKindR.value as EditorOperationKind
  const outcomeR = reqStr(data, 'outcome')
  if (!outcomeR.ok || outcomeR.value === undefined) { return err<EditorEditResult>(`EditorEditResult.outcome: ${outcomeR.error ?? 'missing enum'}`) }
  if (!isEditorEditOutcome(outcomeR.value)) { return err<EditorEditResult>(`EditorEditResult.outcome: unknown enum value`) }
  const outcome: EditorEditOutcome = outcomeR.value as EditorEditOutcome
  const transactionIdR = reqNum(data, 'transactionId')
  if (!transactionIdR.ok || transactionIdR.value === undefined) { return err<EditorEditResult>(`EditorEditResult.transactionId: ${transactionIdR.error ?? 'missing or wrong type'}`) }
  const transactionId: number = transactionIdR.value
  const value: EditorEditResult = { afterTextSha256: afterTextSha256, baseRevision: baseRevision, beforeTextSha256: beforeTextSha256, cause: cause, changes: changes, composition: composition, compositionSession: compositionSession, contentDelta: contentDelta, displayPatches: displayPatches, newRevision: newRevision, newSelectionAnchor: newSelectionAnchor, newSelectionHead: newSelectionHead, offsetMap: offsetMap, oldSelectionAnchor: oldSelectionAnchor, oldSelectionHead: oldSelectionHead, operationKind: operationKind, outcome: outcome, transactionId: transactionId }
  return ok<EditorEditResult>(value)
}

export function decodeEditorSessionSnapshot(data: Object): DecodeResult<EditorSessionSnapshot> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<EditorSessionSnapshot>('EditorSessionSnapshot: expected object')
  }
  const chapterIdR = reqStr(data, 'chapterId')
  if (!chapterIdR.ok || chapterIdR.value === undefined) { return err<EditorSessionSnapshot>(`EditorSessionSnapshot.chapterId: ${chapterIdR.error ?? 'missing or wrong type'}`) }
  const chapterId: string = chapterIdR.value
  const compositionR = optObj(data, 'composition')
  if (!compositionR.ok) { return err<EditorSessionSnapshot>(`EditorSessionSnapshot.composition: ${compositionR.error ?? 'invalid'}`) }
  let composition: EditorCompositionState | undefined = undefined
  if (compositionR.value !== undefined) {
    const compositionDecoded = decodeEditorCompositionState(compositionR.value)
    if (!compositionDecoded.ok || compositionDecoded.value === undefined) { return err<EditorSessionSnapshot>(`EditorSessionSnapshot.composition: ${compositionDecoded.error ?? 'decode failed'}`) }
    composition = compositionDecoded.value
  }
  const cursorR = reqNum(data, 'cursor')
  if (!cursorR.ok || cursorR.value === undefined) { return err<EditorSessionSnapshot>(`EditorSessionSnapshot.cursor: ${cursorR.error ?? 'missing or wrong type'}`) }
  const cursor: number = cursorR.value
  const generationR = reqNum(data, 'generation')
  if (!generationR.ok || generationR.value === undefined) { return err<EditorSessionSnapshot>(`EditorSessionSnapshot.generation: ${generationR.error ?? 'missing or wrong type'}`) }
  const generation: number = generationR.value
  const revisionR = reqNum(data, 'revision')
  if (!revisionR.ok || revisionR.value === undefined) { return err<EditorSessionSnapshot>(`EditorSessionSnapshot.revision: ${revisionR.error ?? 'missing or wrong type'}`) }
  const revision: number = revisionR.value
  const selectionAnchorR = reqNum(data, 'selectionAnchor')
  if (!selectionAnchorR.ok || selectionAnchorR.value === undefined) { return err<EditorSessionSnapshot>(`EditorSessionSnapshot.selectionAnchor: ${selectionAnchorR.error ?? 'missing or wrong type'}`) }
  const selectionAnchor: number = selectionAnchorR.value
  const textR = reqStr(data, 'text')
  if (!textR.ok || textR.value === undefined) { return err<EditorSessionSnapshot>(`EditorSessionSnapshot.text: ${textR.error ?? 'missing or wrong type'}`) }
  const text: string = textR.value
  const value: EditorSessionSnapshot = { chapterId: chapterId, composition: composition, cursor: cursor, generation: generation, revision: revision, selectionAnchor: selectionAnchor, text: text }
  return ok<EditorSessionSnapshot>(value)
}

export function decodeFullSyncDiagnosticsResult(data: Object): DecodeResult<FullSyncDiagnosticsResult> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<FullSyncDiagnosticsResult>('FullSyncDiagnosticsResult: expected object')
  }
  const diagnosticsR = reqObj(data, 'diagnostics')
  if (!diagnosticsR.ok || diagnosticsR.value === undefined) { return err<FullSyncDiagnosticsResult>(`FullSyncDiagnosticsResult.diagnostics: ${diagnosticsR.error ?? 'missing object'}`) }
  const diagnosticsDecoded = decodeSyncDiagnosticsResult(diagnosticsR.value)
  if (!diagnosticsDecoded.ok || diagnosticsDecoded.value === undefined) { return err<FullSyncDiagnosticsResult>(`FullSyncDiagnosticsResult.diagnostics: ${diagnosticsDecoded.error ?? 'decode failed'}`) }
  const diagnostics: SyncDiagnosticsResult = diagnosticsDecoded.value
  const value: FullSyncDiagnosticsResult = { diagnostics: diagnostics }
  return ok<FullSyncDiagnosticsResult>(value)
}

export function decodeFullSyncDryRunResult(data: Object): DecodeResult<FullSyncDryRunResult> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<FullSyncDryRunResult>('FullSyncDryRunResult: expected object')
  }
  const targetsR = reqArray(data, 'targets')
  if (!targetsR.ok) { return err<FullSyncDryRunResult>(`FullSyncDryRunResult.targets: ${targetsR.error ?? 'invalid'}`) }
  const targetsSrc: Object[] = targetsR.value ?? []
  const targets: FullSyncTargetPlan[] = []
  {
    for (let i = 0; i < targetsSrc.length; i++) {
      const item: Object = targetsSrc[i]
      const itemR = decodeFullSyncTargetPlan(item)
      if (!itemR.ok || itemR.value === undefined) { return err<FullSyncDryRunResult>(`FullSyncDryRunResult.targets: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      targets.push(itemR.value)
    }
  }
  const totalConflictsR = reqNum(data, 'totalConflicts')
  if (!totalConflictsR.ok || totalConflictsR.value === undefined) { return err<FullSyncDryRunResult>(`FullSyncDryRunResult.totalConflicts: ${totalConflictsR.error ?? 'missing or wrong type'}`) }
  const totalConflicts: number = totalConflictsR.value
  const totalIgnoredR = reqNum(data, 'totalIgnored')
  if (!totalIgnoredR.ok || totalIgnoredR.value === undefined) { return err<FullSyncDryRunResult>(`FullSyncDryRunResult.totalIgnored: ${totalIgnoredR.error ?? 'missing or wrong type'}`) }
  const totalIgnored: number = totalIgnoredR.value
  const totalToDeleteLocalR = reqNum(data, 'totalToDeleteLocal')
  if (!totalToDeleteLocalR.ok || totalToDeleteLocalR.value === undefined) { return err<FullSyncDryRunResult>(`FullSyncDryRunResult.totalToDeleteLocal: ${totalToDeleteLocalR.error ?? 'missing or wrong type'}`) }
  const totalToDeleteLocal: number = totalToDeleteLocalR.value
  const totalToDeleteRemoteR = reqNum(data, 'totalToDeleteRemote')
  if (!totalToDeleteRemoteR.ok || totalToDeleteRemoteR.value === undefined) { return err<FullSyncDryRunResult>(`FullSyncDryRunResult.totalToDeleteRemote: ${totalToDeleteRemoteR.error ?? 'missing or wrong type'}`) }
  const totalToDeleteRemote: number = totalToDeleteRemoteR.value
  const totalToDownloadR = reqNum(data, 'totalToDownload')
  if (!totalToDownloadR.ok || totalToDownloadR.value === undefined) { return err<FullSyncDryRunResult>(`FullSyncDryRunResult.totalToDownload: ${totalToDownloadR.error ?? 'missing or wrong type'}`) }
  const totalToDownload: number = totalToDownloadR.value
  const totalToUploadR = reqNum(data, 'totalToUpload')
  if (!totalToUploadR.ok || totalToUploadR.value === undefined) { return err<FullSyncDryRunResult>(`FullSyncDryRunResult.totalToUpload: ${totalToUploadR.error ?? 'missing or wrong type'}`) }
  const totalToUpload: number = totalToUploadR.value
  const value: FullSyncDryRunResult = { targets: targets, totalConflicts: totalConflicts, totalIgnored: totalIgnored, totalToDeleteLocal: totalToDeleteLocal, totalToDeleteRemote: totalToDeleteRemote, totalToDownload: totalToDownload, totalToUpload: totalToUpload }
  return ok<FullSyncDryRunResult>(value)
}

export function decodeFullSyncReport(data: Object): DecodeResult<FullSyncReport> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<FullSyncReport>('FullSyncReport: expected object')
  }
  const attempted_atR = reqNum(data, 'attempted_at')
  if (!attempted_atR.ok || attempted_atR.value === undefined) { return err<FullSyncReport>(`FullSyncReport.attempted_at: ${attempted_atR.error ?? 'missing or wrong type'}`) }
  const attempted_at: number = attempted_atR.value
  const completed_groupsR = reqNum(data, 'completed_groups')
  if (!completed_groupsR.ok || completed_groupsR.value === undefined) { return err<FullSyncReport>(`FullSyncReport.completed_groups: ${completed_groupsR.error ?? 'missing or wrong type'}`) }
  const completed_groups: number = completed_groupsR.value
  const failed_groupsR = reqNum(data, 'failed_groups')
  if (!failed_groupsR.ok || failed_groupsR.value === undefined) { return err<FullSyncReport>(`FullSyncReport.failed_groups: ${failed_groupsR.error ?? 'missing or wrong type'}`) }
  const failed_groups: number = failed_groupsR.value
  const failuresR = reqArray(data, 'failures')
  if (!failuresR.ok) { return err<FullSyncReport>(`FullSyncReport.failures: ${failuresR.error ?? 'invalid'}`) }
  const failuresSrc: Object[] = failuresR.value ?? []
  const failures: FullSyncReportFailure[] = []
  {
    for (let i = 0; i < failuresSrc.length; i++) {
      const item: Object = failuresSrc[i]
      const itemR = decodeFullSyncReportFailure(item)
      if (!itemR.ok || itemR.value === undefined) { return err<FullSyncReport>(`FullSyncReport.failures: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      failures.push(itemR.value)
    }
  }
  const pending_groupsR = reqNum(data, 'pending_groups')
  if (!pending_groupsR.ok || pending_groupsR.value === undefined) { return err<FullSyncReport>(`FullSyncReport.pending_groups: ${pending_groupsR.error ?? 'missing or wrong type'}`) }
  const pending_groups: number = pending_groupsR.value
  const value: FullSyncReport = { attempted_at: attempted_at, completed_groups: completed_groups, failed_groups: failed_groups, failures: failures, pending_groups: pending_groups }
  return ok<FullSyncReport>(value)
}

export function decodeFullSyncReportFailure(data: Object): DecodeResult<FullSyncReportFailure> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<FullSyncReportFailure>('FullSyncReportFailure: expected object')
  }
  const detailR = reqStr(data, 'detail')
  if (!detailR.ok || detailR.value === undefined) { return err<FullSyncReportFailure>(`FullSyncReportFailure.detail: ${detailR.error ?? 'missing or wrong type'}`) }
  const detail: string = detailR.value
  const error_categoryR = reqStr(data, 'error_category')
  if (!error_categoryR.ok || error_categoryR.value === undefined) { return err<FullSyncReportFailure>(`FullSyncReportFailure.error_category: ${error_categoryR.error ?? 'missing or wrong type'}`) }
  const error_category: string = error_categoryR.value
  const group_idR = reqStr(data, 'group_id')
  if (!group_idR.ok || group_idR.value === undefined) { return err<FullSyncReportFailure>(`FullSyncReportFailure.group_id: ${group_idR.error ?? 'missing or wrong type'}`) }
  const group_id: string = group_idR.value
  const message_keyR = reqStr(data, 'message_key')
  if (!message_keyR.ok || message_keyR.value === undefined) { return err<FullSyncReportFailure>(`FullSyncReportFailure.message_key: ${message_keyR.error ?? 'missing or wrong type'}`) }
  const message_key: string = message_keyR.value
  const occurred_atR = reqNum(data, 'occurred_at')
  if (!occurred_atR.ok || occurred_atR.value === undefined) { return err<FullSyncReportFailure>(`FullSyncReportFailure.occurred_at: ${occurred_atR.error ?? 'missing or wrong type'}`) }
  const occurred_at: number = occurred_atR.value
  const pathR = reqStr(data, 'path')
  if (!pathR.ok || pathR.value === undefined) { return err<FullSyncReportFailure>(`FullSyncReportFailure.path: ${pathR.error ?? 'missing or wrong type'}`) }
  const path: string = pathR.value
  const phaseR = reqStr(data, 'phase')
  if (!phaseR.ok || phaseR.value === undefined) { return err<FullSyncReportFailure>(`FullSyncReportFailure.phase: ${phaseR.error ?? 'missing or wrong type'}`) }
  const phase: string = phaseR.value
  const target_kindR = reqStr(data, 'target_kind')
  if (!target_kindR.ok || target_kindR.value === undefined) { return err<FullSyncReportFailure>(`FullSyncReportFailure.target_kind: ${target_kindR.error ?? 'missing or wrong type'}`) }
  const target_kind: string = target_kindR.value
  const value: FullSyncReportFailure = { detail: detail, error_category: error_category, group_id: group_id, message_key: message_key, occurred_at: occurred_at, path: path, phase: phase, target_kind: target_kind }
  return ok<FullSyncReportFailure>(value)
}

export function decodeFullSyncResult(data: Object): DecodeResult<FullSyncResult> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<FullSyncResult>('FullSyncResult: expected object')
  }
  const chapterChangesR = reqArray(data, 'chapterChanges')
  if (!chapterChangesR.ok) { return err<FullSyncResult>(`FullSyncResult.chapterChanges: ${chapterChangesR.error ?? 'invalid'}`) }
  const chapterChangesSrc: Object[] = chapterChangesR.value ?? []
  const chapterChanges: ChapterChangeReceipt[] = []
  {
    for (let i = 0; i < chapterChangesSrc.length; i++) {
      const item: Object = chapterChangesSrc[i]
      const itemR = decodeChapterChangeReceipt(item)
      if (!itemR.ok || itemR.value === undefined) { return err<FullSyncResult>(`FullSyncResult.chapterChanges: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      chapterChanges.push(itemR.value)
    }
  }
  const errorR = nullStr(data, 'error')
  if (!errorR.ok) { return err<FullSyncResult>(`FullSyncResult.error: ${errorR.error ?? 'invalid'}`) }
  const error: string | null = errorR.value ?? null
  const errorCategoryR = nullStr(data, 'errorCategory')
  if (!errorCategoryR.ok) { return err<FullSyncResult>(`FullSyncResult.errorCategory: ${errorCategoryR.error ?? 'invalid'}`) }
  const errorCategory: string | null = errorCategoryR.value ?? null
  const failureStageR = nullStr(data, 'failureStage')
  if (!failureStageR.ok) { return err<FullSyncResult>(`FullSyncResult.failureStage: ${failureStageR.error ?? 'invalid'}`) }
  const failureStage: string | null = failureStageR.value ?? null
  const localContentChangedR = reqBool(data, 'localContentChanged')
  if (!localContentChangedR.ok || localContentChangedR.value === undefined) { return err<FullSyncResult>(`FullSyncResult.localContentChanged: ${localContentChangedR.error ?? 'missing or wrong type'}`) }
  const localContentChanged: boolean = localContentChangedR.value
  const messageKeyR = nullStr(data, 'messageKey')
  if (!messageKeyR.ok) { return err<FullSyncResult>(`FullSyncResult.messageKey: ${messageKeyR.error ?? 'invalid'}`) }
  const messageKey: string | null = messageKeyR.value ?? null
  const overallStatusR = reqStr(data, 'overallStatus')
  if (!overallStatusR.ok || overallStatusR.value === undefined) { return err<FullSyncResult>(`FullSyncResult.overallStatus: ${overallStatusR.error ?? 'missing or wrong type'}`) }
  const overallStatus: string = overallStatusR.value
  const targetsR = reqArray(data, 'targets')
  if (!targetsR.ok) { return err<FullSyncResult>(`FullSyncResult.targets: ${targetsR.error ?? 'invalid'}`) }
  const targetsSrc: Object[] = targetsR.value ?? []
  const targets: FullSyncTargetResult[] = []
  {
    for (let i = 0; i < targetsSrc.length; i++) {
      const item: Object = targetsSrc[i]
      const itemR = decodeFullSyncTargetResult(item)
      if (!itemR.ok || itemR.value === undefined) { return err<FullSyncResult>(`FullSyncResult.targets: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      targets.push(itemR.value)
    }
  }
  const totalConflictsR = reqNum(data, 'totalConflicts')
  if (!totalConflictsR.ok || totalConflictsR.value === undefined) { return err<FullSyncResult>(`FullSyncResult.totalConflicts: ${totalConflictsR.error ?? 'missing or wrong type'}`) }
  const totalConflicts: number = totalConflictsR.value
  const totalDownloadedR = reqNum(data, 'totalDownloaded')
  if (!totalDownloadedR.ok || totalDownloadedR.value === undefined) { return err<FullSyncResult>(`FullSyncResult.totalDownloaded: ${totalDownloadedR.error ?? 'missing or wrong type'}`) }
  const totalDownloaded: number = totalDownloadedR.value
  const totalIgnoredR = reqNum(data, 'totalIgnored')
  if (!totalIgnoredR.ok || totalIgnoredR.value === undefined) { return err<FullSyncResult>(`FullSyncResult.totalIgnored: ${totalIgnoredR.error ?? 'missing or wrong type'}`) }
  const totalIgnored: number = totalIgnoredR.value
  const totalLocalDeletesR = reqNum(data, 'totalLocalDeletes')
  if (!totalLocalDeletesR.ok || totalLocalDeletesR.value === undefined) { return err<FullSyncResult>(`FullSyncResult.totalLocalDeletes: ${totalLocalDeletesR.error ?? 'missing or wrong type'}`) }
  const totalLocalDeletes: number = totalLocalDeletesR.value
  const totalOverwrittenR = reqNum(data, 'totalOverwritten')
  if (!totalOverwrittenR.ok || totalOverwrittenR.value === undefined) { return err<FullSyncResult>(`FullSyncResult.totalOverwritten: ${totalOverwrittenR.error ?? 'missing or wrong type'}`) }
  const totalOverwritten: number = totalOverwrittenR.value
  const totalRemoteDeletesR = reqNum(data, 'totalRemoteDeletes')
  if (!totalRemoteDeletesR.ok || totalRemoteDeletesR.value === undefined) { return err<FullSyncResult>(`FullSyncResult.totalRemoteDeletes: ${totalRemoteDeletesR.error ?? 'missing or wrong type'}`) }
  const totalRemoteDeletes: number = totalRemoteDeletesR.value
  const totalUploadedR = reqNum(data, 'totalUploaded')
  if (!totalUploadedR.ok || totalUploadedR.value === undefined) { return err<FullSyncResult>(`FullSyncResult.totalUploaded: ${totalUploadedR.error ?? 'missing or wrong type'}`) }
  const totalUploaded: number = totalUploadedR.value
  const value: FullSyncResult = { chapterChanges: chapterChanges, error: error, errorCategory: errorCategory, failureStage: failureStage, localContentChanged: localContentChanged, messageKey: messageKey, overallStatus: overallStatus, targets: targets, totalConflicts: totalConflicts, totalDownloaded: totalDownloaded, totalIgnored: totalIgnored, totalLocalDeletes: totalLocalDeletes, totalOverwritten: totalOverwritten, totalRemoteDeletes: totalRemoteDeletes, totalUploaded: totalUploaded }
  return ok<FullSyncResult>(value)
}

export function decodeFullSyncState(data: Object): DecodeResult<FullSyncState> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<FullSyncState>('FullSyncState: expected object')
  }
  const failed_targetsR = reqArray(data, 'failed_targets')
  if (!failed_targetsR.ok) { return err<FullSyncState>(`FullSyncState.failed_targets: ${failed_targetsR.error ?? 'invalid'}`) }
  const failed_targetsSrc: Object[] = failed_targetsR.value ?? []
  const failed_targets: string[] = []
  {
    for (let i = 0; i < failed_targetsSrc.length; i++) {
      const item: Object = failed_targetsSrc[i]
      if (typeof item !== 'string') { return err<FullSyncState>(`FullSyncState.failed_targets: item ${i} is not string`) }
      failed_targets.push(item as string)
    }
  }
  const last_attempt_timeR = nullNum(data, 'last_attempt_time')
  if (!last_attempt_timeR.ok) { return err<FullSyncState>(`FullSyncState.last_attempt_time: ${last_attempt_timeR.error ?? 'invalid'}`) }
  const last_attempt_time: number | null = last_attempt_timeR.value ?? null
  const last_success_timeR = nullNum(data, 'last_success_time')
  if (!last_success_timeR.ok) { return err<FullSyncState>(`FullSyncState.last_success_time: ${last_success_timeR.error ?? 'invalid'}`) }
  const last_success_time: number | null = last_success_timeR.value ?? null
  const overall_statusR = reqStr(data, 'overall_status')
  if (!overall_statusR.ok || overall_statusR.value === undefined) { return err<FullSyncState>(`FullSyncState.overall_status: ${overall_statusR.error ?? 'missing or wrong type'}`) }
  const overall_status: string = overall_statusR.value
  const value: FullSyncState = { failed_targets: failed_targets, last_attempt_time: last_attempt_time, last_success_time: last_success_time, overall_status: overall_status }
  return ok<FullSyncState>(value)
}

export function decodeFullSyncTargetPlan(data: Object): DecodeResult<FullSyncTargetPlan> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<FullSyncTargetPlan>('FullSyncTargetPlan: expected object')
  }
  const planR = reqObj(data, 'plan')
  if (!planR.ok || planR.value === undefined) { return err<FullSyncTargetPlan>(`FullSyncTargetPlan.plan: ${planR.error ?? 'missing object'}`) }
  const planDecoded = decodeSyncPlan(planR.value)
  if (!planDecoded.ok || planDecoded.value === undefined) { return err<FullSyncTargetPlan>(`FullSyncTargetPlan.plan: ${planDecoded.error ?? 'decode failed'}`) }
  const plan: SyncPlan = planDecoded.value
  const projectIdR = nullStr(data, 'projectId')
  if (!projectIdR.ok) { return err<FullSyncTargetPlan>(`FullSyncTargetPlan.projectId: ${projectIdR.error ?? 'invalid'}`) }
  const projectId: string | null = projectIdR.value ?? null
  const remotePrefixR = reqStr(data, 'remotePrefix')
  if (!remotePrefixR.ok || remotePrefixR.value === undefined) { return err<FullSyncTargetPlan>(`FullSyncTargetPlan.remotePrefix: ${remotePrefixR.error ?? 'missing or wrong type'}`) }
  const remotePrefix: string = remotePrefixR.value
  const targetKindR = reqStr(data, 'targetKind')
  if (!targetKindR.ok || targetKindR.value === undefined) { return err<FullSyncTargetPlan>(`FullSyncTargetPlan.targetKind: ${targetKindR.error ?? 'missing or wrong type'}`) }
  const targetKind: string = targetKindR.value
  const value: FullSyncTargetPlan = { plan: plan, projectId: projectId, remotePrefix: remotePrefix, targetKind: targetKind }
  return ok<FullSyncTargetPlan>(value)
}

export function decodeFullSyncTargetResult(data: Object): DecodeResult<FullSyncTargetResult> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<FullSyncTargetResult>('FullSyncTargetResult: expected object')
  }
  const projectIdR = nullStr(data, 'projectId')
  if (!projectIdR.ok) { return err<FullSyncTargetResult>(`FullSyncTargetResult.projectId: ${projectIdR.error ?? 'invalid'}`) }
  const projectId: string | null = projectIdR.value ?? null
  const remotePrefixR = reqStr(data, 'remotePrefix')
  if (!remotePrefixR.ok || remotePrefixR.value === undefined) { return err<FullSyncTargetResult>(`FullSyncTargetResult.remotePrefix: ${remotePrefixR.error ?? 'missing or wrong type'}`) }
  const remotePrefix: string = remotePrefixR.value
  const resultR = reqObj(data, 'result')
  if (!resultR.ok || resultR.value === undefined) { return err<FullSyncTargetResult>(`FullSyncTargetResult.result: ${resultR.error ?? 'missing object'}`) }
  const resultDecoded = decodeSyncResult(resultR.value)
  if (!resultDecoded.ok || resultDecoded.value === undefined) { return err<FullSyncTargetResult>(`FullSyncTargetResult.result: ${resultDecoded.error ?? 'decode failed'}`) }
  const result: SyncResult = resultDecoded.value
  const targetKindR = reqStr(data, 'targetKind')
  if (!targetKindR.ok || targetKindR.value === undefined) { return err<FullSyncTargetResult>(`FullSyncTargetResult.targetKind: ${targetKindR.error ?? 'missing or wrong type'}`) }
  const targetKind: string = targetKindR.value
  const value: FullSyncTargetResult = { projectId: projectId, remotePrefix: remotePrefix, result: result, targetKind: targetKind }
  return ok<FullSyncTargetResult>(value)
}

export function decodeLocalSettings(data: Object): DecodeResult<LocalSettings> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<LocalSettings>('LocalSettings: expected object')
  }
  const aiEnabledR = reqBool(data, 'aiEnabled')
  if (!aiEnabledR.ok || aiEnabledR.value === undefined) { return err<LocalSettings>(`LocalSettings.aiEnabled: ${aiEnabledR.error ?? 'missing or wrong type'}`) }
  const aiEnabled: boolean = aiEnabledR.value
  const appearanceModeR = reqStr(data, 'appearanceMode')
  if (!appearanceModeR.ok || appearanceModeR.value === undefined) { return err<LocalSettings>(`LocalSettings.appearanceMode: ${appearanceModeR.error ?? 'missing or wrong type'}`) }
  const appearanceMode: string = appearanceModeR.value
  const autoIndentEnabledR = reqBool(data, 'autoIndentEnabled')
  if (!autoIndentEnabledR.ok || autoIndentEnabledR.value === undefined) { return err<LocalSettings>(`LocalSettings.autoIndentEnabled: ${autoIndentEnabledR.error ?? 'missing or wrong type'}`) }
  const autoIndentEnabled: boolean = autoIndentEnabledR.value
  const autoIndentWidthR = reqNum(data, 'autoIndentWidth')
  if (!autoIndentWidthR.ok || autoIndentWidthR.value === undefined) { return err<LocalSettings>(`LocalSettings.autoIndentWidth: ${autoIndentWidthR.error ?? 'missing or wrong type'}`) }
  const autoIndentWidth: number = autoIndentWidthR.value
  const autoSaveDelayMsR = reqNum(data, 'autoSaveDelayMs')
  if (!autoSaveDelayMsR.ok || autoSaveDelayMsR.value === undefined) { return err<LocalSettings>(`LocalSettings.autoSaveDelayMs: ${autoSaveDelayMsR.error ?? 'missing or wrong type'}`) }
  const autoSaveDelayMs: number = autoSaveDelayMsR.value
  const autoSaveEnabledR = reqBool(data, 'autoSaveEnabled')
  if (!autoSaveEnabledR.ok || autoSaveEnabledR.value === undefined) { return err<LocalSettings>(`LocalSettings.autoSaveEnabled: ${autoSaveEnabledR.error ?? 'missing or wrong type'}`) }
  const autoSaveEnabled: boolean = autoSaveEnabledR.value
  const colorSourceR = reqStr(data, 'colorSource')
  if (!colorSourceR.ok || colorSourceR.value === undefined) { return err<LocalSettings>(`LocalSettings.colorSource: ${colorSourceR.error ?? 'missing or wrong type'}`) }
  const colorSource: string = colorSourceR.value
  const diagnosticsEnabledR = reqBool(data, 'diagnosticsEnabled')
  if (!diagnosticsEnabledR.ok || diagnosticsEnabledR.value === undefined) { return err<LocalSettings>(`LocalSettings.diagnosticsEnabled: ${diagnosticsEnabledR.error ?? 'missing or wrong type'}`) }
  const diagnosticsEnabled: boolean = diagnosticsEnabledR.value
  const diagnosticsVerboseR = reqBool(data, 'diagnosticsVerbose')
  if (!diagnosticsVerboseR.ok || diagnosticsVerboseR.value === undefined) { return err<LocalSettings>(`LocalSettings.diagnosticsVerbose: ${diagnosticsVerboseR.error ?? 'missing or wrong type'}`) }
  const diagnosticsVerbose: boolean = diagnosticsVerboseR.value
  const dynamicColorEnabledR = reqBool(data, 'dynamicColorEnabled')
  if (!dynamicColorEnabledR.ok || dynamicColorEnabledR.value === undefined) { return err<LocalSettings>(`LocalSettings.dynamicColorEnabled: ${dynamicColorEnabledR.error ?? 'missing or wrong type'}`) }
  const dynamicColorEnabled: boolean = dynamicColorEnabledR.value
  const editorCoordinatedTextCursorAnimationEnabledR = reqBool(data, 'editorCoordinatedTextCursorAnimationEnabled')
  if (!editorCoordinatedTextCursorAnimationEnabledR.ok || editorCoordinatedTextCursorAnimationEnabledR.value === undefined) { return err<LocalSettings>(`LocalSettings.editorCoordinatedTextCursorAnimationEnabled: ${editorCoordinatedTextCursorAnimationEnabledR.error ?? 'missing or wrong type'}`) }
  const editorCoordinatedTextCursorAnimationEnabled: boolean = editorCoordinatedTextCursorAnimationEnabledR.value
  const editorFontSizeR = reqNum(data, 'editorFontSize')
  if (!editorFontSizeR.ok || editorFontSizeR.value === undefined) { return err<LocalSettings>(`LocalSettings.editorFontSize: ${editorFontSizeR.error ?? 'missing or wrong type'}`) }
  const editorFontSize: number = editorFontSizeR.value
  const editorLineSpacingMultiplierR = reqNum(data, 'editorLineSpacingMultiplier')
  if (!editorLineSpacingMultiplierR.ok || editorLineSpacingMultiplierR.value === undefined) { return err<LocalSettings>(`LocalSettings.editorLineSpacingMultiplier: ${editorLineSpacingMultiplierR.error ?? 'missing or wrong type'}`) }
  const editorLineSpacingMultiplier: number = editorLineSpacingMultiplierR.value
  const editorSmoothCursorDurationMsR = reqNum(data, 'editorSmoothCursorDurationMs')
  if (!editorSmoothCursorDurationMsR.ok || editorSmoothCursorDurationMsR.value === undefined) { return err<LocalSettings>(`LocalSettings.editorSmoothCursorDurationMs: ${editorSmoothCursorDurationMsR.error ?? 'missing or wrong type'}`) }
  const editorSmoothCursorDurationMs: number = editorSmoothCursorDurationMsR.value
  const editorSmoothCursorEnabledR = reqBool(data, 'editorSmoothCursorEnabled')
  if (!editorSmoothCursorEnabledR.ok || editorSmoothCursorEnabledR.value === undefined) { return err<LocalSettings>(`LocalSettings.editorSmoothCursorEnabled: ${editorSmoothCursorEnabledR.error ?? 'missing or wrong type'}`) }
  const editorSmoothCursorEnabled: boolean = editorSmoothCursorEnabledR.value
  const editorTypingAnimationDurationMsR = reqNum(data, 'editorTypingAnimationDurationMs')
  if (!editorTypingAnimationDurationMsR.ok || editorTypingAnimationDurationMsR.value === undefined) { return err<LocalSettings>(`LocalSettings.editorTypingAnimationDurationMs: ${editorTypingAnimationDurationMsR.error ?? 'missing or wrong type'}`) }
  const editorTypingAnimationDurationMs: number = editorTypingAnimationDurationMsR.value
  const editorTypingAnimationEnabledR = reqBool(data, 'editorTypingAnimationEnabled')
  if (!editorTypingAnimationEnabledR.ok || editorTypingAnimationEnabledR.value === undefined) { return err<LocalSettings>(`LocalSettings.editorTypingAnimationEnabled: ${editorTypingAnimationEnabledR.error ?? 'missing or wrong type'}`) }
  const editorTypingAnimationEnabled: boolean = editorTypingAnimationEnabledR.value
  const localeR = nullStr(data, 'locale')
  if (!localeR.ok) { return err<LocalSettings>(`LocalSettings.locale: ${localeR.error ?? 'invalid'}`) }
  const locale: string | null = localeR.value ?? null
  const selectedBuiltinThemeIdR = reqStr(data, 'selectedBuiltinThemeId')
  if (!selectedBuiltinThemeIdR.ok || selectedBuiltinThemeIdR.value === undefined) { return err<LocalSettings>(`LocalSettings.selectedBuiltinThemeId: ${selectedBuiltinThemeIdR.error ?? 'missing or wrong type'}`) }
  const selectedBuiltinThemeId: string = selectedBuiltinThemeIdR.value
  const selectedPaletteIdR = reqStr(data, 'selectedPaletteId')
  if (!selectedPaletteIdR.ok || selectedPaletteIdR.value === undefined) { return err<LocalSettings>(`LocalSettings.selectedPaletteId: ${selectedPaletteIdR.error ?? 'missing or wrong type'}`) }
  const selectedPaletteId: string = selectedPaletteIdR.value
  const statsDeviceIdR = nullStr(data, 'statsDeviceId')
  if (!statsDeviceIdR.ok) { return err<LocalSettings>(`LocalSettings.statsDeviceId: ${statsDeviceIdR.error ?? 'invalid'}`) }
  const statsDeviceId: string | null = statsDeviceIdR.value ?? null
  const themeModeR = nullStr(data, 'themeMode')
  if (!themeModeR.ok) { return err<LocalSettings>(`LocalSettings.themeMode: ${themeModeR.error ?? 'invalid'}`) }
  const themeMode: string | null = themeModeR.value ?? null
  const value: LocalSettings = { aiEnabled: aiEnabled, appearanceMode: appearanceMode, autoIndentEnabled: autoIndentEnabled, autoIndentWidth: autoIndentWidth, autoSaveDelayMs: autoSaveDelayMs, autoSaveEnabled: autoSaveEnabled, colorSource: colorSource, diagnosticsEnabled: diagnosticsEnabled, diagnosticsVerbose: diagnosticsVerbose, dynamicColorEnabled: dynamicColorEnabled, editorCoordinatedTextCursorAnimationEnabled: editorCoordinatedTextCursorAnimationEnabled, editorFontSize: editorFontSize, editorLineSpacingMultiplier: editorLineSpacingMultiplier, editorSmoothCursorDurationMs: editorSmoothCursorDurationMs, editorSmoothCursorEnabled: editorSmoothCursorEnabled, editorTypingAnimationDurationMs: editorTypingAnimationDurationMs, editorTypingAnimationEnabled: editorTypingAnimationEnabled, locale: locale, selectedBuiltinThemeId: selectedBuiltinThemeId, selectedPaletteId: selectedPaletteId, statsDeviceId: statsDeviceId, themeMode: themeMode }
  return ok<LocalSettings>(value)
}

export function decodeMoveChapterOutcome(data: Object): DecodeResult<MoveChapterOutcome> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<MoveChapterOutcome>('MoveChapterOutcome: expected object')
  }
  const historyPendingR = reqBool(data, 'historyPending')
  if (!historyPendingR.ok || historyPendingR.value === undefined) { return err<MoveChapterOutcome>(`MoveChapterOutcome.historyPending: ${historyPendingR.error ?? 'missing or wrong type'}`) }
  const historyPending: boolean = historyPendingR.value
  const journalTokenR = reqStr(data, 'journalToken')
  if (!journalTokenR.ok || journalTokenR.value === undefined) { return err<MoveChapterOutcome>(`MoveChapterOutcome.journalToken: ${journalTokenR.error ?? 'missing or wrong type'}`) }
  const journalToken: string = journalTokenR.value
  const movedR = reqBool(data, 'moved')
  if (!movedR.ok || movedR.value === undefined) { return err<MoveChapterOutcome>(`MoveChapterOutcome.moved: ${movedR.error ?? 'missing or wrong type'}`) }
  const moved: boolean = movedR.value
  const value: MoveChapterOutcome = { historyPending: historyPending, journalToken: journalToken, moved: moved }
  return ok<MoveChapterOutcome>(value)
}

export function decodeOffsetMap(data: Object): DecodeResult<OffsetMap> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<OffsetMap>('OffsetMap: expected object')
  }
  const entriesR = reqArray(data, 'entries')
  if (!entriesR.ok) { return err<OffsetMap>(`OffsetMap.entries: ${entriesR.error ?? 'invalid'}`) }
  const entriesSrc: Object[] = entriesR.value ?? []
  const entries: OffsetMapEntry[] = []
  {
    for (let i = 0; i < entriesSrc.length; i++) {
      const item: Object = entriesSrc[i]
      const itemR = decodeOffsetMapEntry(item)
      if (!itemR.ok || itemR.value === undefined) { return err<OffsetMap>(`OffsetMap.entries: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      entries.push(itemR.value)
    }
  }
  const value: OffsetMap = { entries: entries }
  return ok<OffsetMap>(value)
}

export function decodeOffsetMapEntry(data: Object): DecodeResult<OffsetMapEntry> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<OffsetMapEntry>('OffsetMapEntry: expected object')
  }
  const kindR = reqStr(data, 'kind')
  if (!kindR.ok || kindR.value === undefined) { return err<OffsetMapEntry>(`OffsetMapEntry.kind: ${kindR.error ?? 'missing enum'}`) }
  if (!isOffsetMapKind(kindR.value)) { return err<OffsetMapEntry>(`OffsetMapEntry.kind: unknown enum value`) }
  const kind: OffsetMapKind = kindR.value as OffsetMapKind
  const lengthR = reqNum(data, 'length')
  if (!lengthR.ok || lengthR.value === undefined) { return err<OffsetMapEntry>(`OffsetMapEntry.length: ${lengthR.error ?? 'missing or wrong type'}`) }
  const length: number = lengthR.value
  const newByteOffsetR = reqNum(data, 'newByteOffset')
  if (!newByteOffsetR.ok || newByteOffsetR.value === undefined) { return err<OffsetMapEntry>(`OffsetMapEntry.newByteOffset: ${newByteOffsetR.error ?? 'missing or wrong type'}`) }
  const newByteOffset: number = newByteOffsetR.value
  const oldByteOffsetR = reqNum(data, 'oldByteOffset')
  if (!oldByteOffsetR.ok || oldByteOffsetR.value === undefined) { return err<OffsetMapEntry>(`OffsetMapEntry.oldByteOffset: ${oldByteOffsetR.error ?? 'missing or wrong type'}`) }
  const oldByteOffset: number = oldByteOffsetR.value
  const value: OffsetMapEntry = { kind: kind, length: length, newByteOffset: newByteOffset, oldByteOffset: oldByteOffset }
  return ok<OffsetMapEntry>(value)
}

export function decodeProject(data: Object): DecodeResult<Project> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<Project>('Project: expected object')
  }
  const createdAtR = reqStr(data, 'createdAt')
  if (!createdAtR.ok || createdAtR.value === undefined) { return err<Project>(`Project.createdAt: ${createdAtR.error ?? 'missing or wrong type'}`) }
  const createdAt: string = createdAtR.value
  const idR = reqStr(data, 'id')
  if (!idR.ok || idR.value === undefined) { return err<Project>(`Project.id: ${idR.error ?? 'missing or wrong type'}`) }
  const id: string = idR.value
  const titleR = reqStr(data, 'title')
  if (!titleR.ok || titleR.value === undefined) { return err<Project>(`Project.title: ${titleR.error ?? 'missing or wrong type'}`) }
  const title: string = titleR.value
  const updatedAtR = reqStr(data, 'updatedAt')
  if (!updatedAtR.ok || updatedAtR.value === undefined) { return err<Project>(`Project.updatedAt: ${updatedAtR.error ?? 'missing or wrong type'}`) }
  const updatedAt: string = updatedAtR.value
  const value: Project = { createdAt: createdAt, id: id, title: title, updatedAt: updatedAt }
  return ok<Project>(value)
}

export function decodeProjectStats(data: Object): DecodeResult<ProjectStats> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<ProjectStats>('ProjectStats: expected object')
  }
  const chapterCountR = reqNum(data, 'chapterCount')
  if (!chapterCountR.ok || chapterCountR.value === undefined) { return err<ProjectStats>(`ProjectStats.chapterCount: ${chapterCountR.error ?? 'missing or wrong type'}`) }
  const chapterCount: number = chapterCountR.value
  const totalWordCountR = reqNum(data, 'totalWordCount')
  if (!totalWordCountR.ok || totalWordCountR.value === undefined) { return err<ProjectStats>(`ProjectStats.totalWordCount: ${totalWordCountR.error ?? 'missing or wrong type'}`) }
  const totalWordCount: number = totalWordCountR.value
  const volumeCountR = reqNum(data, 'volumeCount')
  if (!volumeCountR.ok || volumeCountR.value === undefined) { return err<ProjectStats>(`ProjectStats.volumeCount: ${volumeCountR.error ?? 'missing or wrong type'}`) }
  const volumeCount: number = volumeCountR.value
  const value: ProjectStats = { chapterCount: chapterCount, totalWordCount: totalWordCount, volumeCount: volumeCount }
  return ok<ProjectStats>(value)
}

export function decodeProjectSummary(data: Object): DecodeResult<ProjectSummary> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<ProjectSummary>('ProjectSummary: expected object')
  }
  const chapterCountR = reqNum(data, 'chapterCount')
  if (!chapterCountR.ok || chapterCountR.value === undefined) { return err<ProjectSummary>(`ProjectSummary.chapterCount: ${chapterCountR.error ?? 'missing or wrong type'}`) }
  const chapterCount: number = chapterCountR.value
  const createdAtR = reqStr(data, 'createdAt')
  if (!createdAtR.ok || createdAtR.value === undefined) { return err<ProjectSummary>(`ProjectSummary.createdAt: ${createdAtR.error ?? 'missing or wrong type'}`) }
  const createdAt: string = createdAtR.value
  const idR = reqStr(data, 'id')
  if (!idR.ok || idR.value === undefined) { return err<ProjectSummary>(`ProjectSummary.id: ${idR.error ?? 'missing or wrong type'}`) }
  const id: string = idR.value
  const titleR = reqStr(data, 'title')
  if (!titleR.ok || titleR.value === undefined) { return err<ProjectSummary>(`ProjectSummary.title: ${titleR.error ?? 'missing or wrong type'}`) }
  const title: string = titleR.value
  const totalWordCountR = reqNum(data, 'totalWordCount')
  if (!totalWordCountR.ok || totalWordCountR.value === undefined) { return err<ProjectSummary>(`ProjectSummary.totalWordCount: ${totalWordCountR.error ?? 'missing or wrong type'}`) }
  const totalWordCount: number = totalWordCountR.value
  const updatedAtR = reqStr(data, 'updatedAt')
  if (!updatedAtR.ok || updatedAtR.value === undefined) { return err<ProjectSummary>(`ProjectSummary.updatedAt: ${updatedAtR.error ?? 'missing or wrong type'}`) }
  const updatedAt: string = updatedAtR.value
  const volumeCountR = reqNum(data, 'volumeCount')
  if (!volumeCountR.ok || volumeCountR.value === undefined) { return err<ProjectSummary>(`ProjectSummary.volumeCount: ${volumeCountR.error ?? 'missing or wrong type'}`) }
  const volumeCount: number = volumeCountR.value
  const value: ProjectSummary = { chapterCount: chapterCount, createdAt: createdAt, id: id, title: title, totalWordCount: totalWordCount, updatedAt: updatedAt, volumeCount: volumeCount }
  return ok<ProjectSummary>(value)
}

export function decodeProjectTree(data: Object): DecodeResult<ProjectTree> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<ProjectTree>('ProjectTree: expected object')
  }
  const projectR = reqObj(data, 'project')
  if (!projectR.ok || projectR.value === undefined) { return err<ProjectTree>(`ProjectTree.project: ${projectR.error ?? 'missing object'}`) }
  const projectDecoded = decodeProject(projectR.value)
  if (!projectDecoded.ok || projectDecoded.value === undefined) { return err<ProjectTree>(`ProjectTree.project: ${projectDecoded.error ?? 'decode failed'}`) }
  const project: Project = projectDecoded.value
  const statsR = reqObj(data, 'stats')
  if (!statsR.ok || statsR.value === undefined) { return err<ProjectTree>(`ProjectTree.stats: ${statsR.error ?? 'missing object'}`) }
  const statsDecoded = decodeProjectStats(statsR.value)
  if (!statsDecoded.ok || statsDecoded.value === undefined) { return err<ProjectTree>(`ProjectTree.stats: ${statsDecoded.error ?? 'decode failed'}`) }
  const stats: ProjectStats = statsDecoded.value
  const volumesR = reqArray(data, 'volumes')
  if (!volumesR.ok) { return err<ProjectTree>(`ProjectTree.volumes: ${volumesR.error ?? 'invalid'}`) }
  const volumesSrc: Object[] = volumesR.value ?? []
  const volumes: VolumeTree[] = []
  {
    for (let i = 0; i < volumesSrc.length; i++) {
      const item: Object = volumesSrc[i]
      const itemR = decodeVolumeTree(item)
      if (!itemR.ok || itemR.value === undefined) { return err<ProjectTree>(`ProjectTree.volumes: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      volumes.push(itemR.value)
    }
  }
  const value: ProjectTree = { project: project, stats: stats, volumes: volumes }
  return ok<ProjectTree>(value)
}

export function decodeProjectWritingLifetimeStats(data: Object): DecodeResult<ProjectWritingLifetimeStats> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<ProjectWritingLifetimeStats>('ProjectWritingLifetimeStats: expected object')
  }
  const bestWritingDayR = nullStr(data, 'bestWritingDay')
  if (!bestWritingDayR.ok) { return err<ProjectWritingLifetimeStats>(`ProjectWritingLifetimeStats.bestWritingDay: ${bestWritingDayR.error ?? 'invalid'}`) }
  const bestWritingDay: string | null = bestWritingDayR.value ?? null
  const bestWritingDayCharsR = reqNum(data, 'bestWritingDayChars')
  if (!bestWritingDayCharsR.ok || bestWritingDayCharsR.value === undefined) { return err<ProjectWritingLifetimeStats>(`ProjectWritingLifetimeStats.bestWritingDayChars: ${bestWritingDayCharsR.error ?? 'missing or wrong type'}`) }
  const bestWritingDayChars: number = bestWritingDayCharsR.value
  const createdAtR = reqStr(data, 'createdAt')
  if (!createdAtR.ok || createdAtR.value === undefined) { return err<ProjectWritingLifetimeStats>(`ProjectWritingLifetimeStats.createdAt: ${createdAtR.error ?? 'missing or wrong type'}`) }
  const createdAt: string = createdAtR.value
  const currentWordCountR = reqNum(data, 'currentWordCount')
  if (!currentWordCountR.ok || currentWordCountR.value === undefined) { return err<ProjectWritingLifetimeStats>(`ProjectWritingLifetimeStats.currentWordCount: ${currentWordCountR.error ?? 'missing or wrong type'}`) }
  const currentWordCount: number = currentWordCountR.value
  const firstWrittenAtR = nullStr(data, 'firstWrittenAt')
  if (!firstWrittenAtR.ok) { return err<ProjectWritingLifetimeStats>(`ProjectWritingLifetimeStats.firstWrittenAt: ${firstWrittenAtR.error ?? 'invalid'}`) }
  const firstWrittenAt: string | null = firstWrittenAtR.value ?? null
  const historyScopeR = reqStr(data, 'historyScope')
  if (!historyScopeR.ok || historyScopeR.value === undefined) { return err<ProjectWritingLifetimeStats>(`ProjectWritingLifetimeStats.historyScope: ${historyScopeR.error ?? 'missing or wrong type'}`) }
  const historyScope: string = historyScopeR.value
  const projectIdR = reqStr(data, 'projectId')
  if (!projectIdR.ok || projectIdR.value === undefined) { return err<ProjectWritingLifetimeStats>(`ProjectWritingLifetimeStats.projectId: ${projectIdR.error ?? 'missing or wrong type'}`) }
  const projectId: string = projectIdR.value
  const totalHumanTypedCharsR = reqNum(data, 'totalHumanTypedChars')
  if (!totalHumanTypedCharsR.ok || totalHumanTypedCharsR.value === undefined) { return err<ProjectWritingLifetimeStats>(`ProjectWritingLifetimeStats.totalHumanTypedChars: ${totalHumanTypedCharsR.error ?? 'missing or wrong type'}`) }
  const totalHumanTypedChars: number = totalHumanTypedCharsR.value
  const writingDaysR = reqNum(data, 'writingDays')
  if (!writingDaysR.ok || writingDaysR.value === undefined) { return err<ProjectWritingLifetimeStats>(`ProjectWritingLifetimeStats.writingDays: ${writingDaysR.error ?? 'missing or wrong type'}`) }
  const writingDays: number = writingDaysR.value
  const value: ProjectWritingLifetimeStats = { bestWritingDay: bestWritingDay, bestWritingDayChars: bestWritingDayChars, createdAt: createdAt, currentWordCount: currentWordCount, firstWrittenAt: firstWrittenAt, historyScope: historyScope, projectId: projectId, totalHumanTypedChars: totalHumanTypedChars, writingDays: writingDays }
  return ok<ProjectWritingLifetimeStats>(value)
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

export function decodeSearchResult(data: Object): DecodeResult<SearchResult> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<SearchResult>('SearchResult: expected object')
  }
  const byteEndR = reqNum(data, 'byteEnd')
  if (!byteEndR.ok || byteEndR.value === undefined) { return err<SearchResult>(`SearchResult.byteEnd: ${byteEndR.error ?? 'missing or wrong type'}`) }
  const byteEnd: number = byteEndR.value
  const byteStartR = reqNum(data, 'byteStart')
  if (!byteStartR.ok || byteStartR.value === undefined) { return err<SearchResult>(`SearchResult.byteStart: ${byteStartR.error ?? 'missing or wrong type'}`) }
  const byteStart: number = byteStartR.value
  const fieldR = reqStr(data, 'field')
  if (!fieldR.ok || fieldR.value === undefined) { return err<SearchResult>(`SearchResult.field: ${fieldR.error ?? 'missing enum'}`) }
  if (!isSearchField(fieldR.value)) { return err<SearchResult>(`SearchResult.field: unknown enum value`) }
  const field: SearchField = fieldR.value as SearchField
  const objectIdR = reqStr(data, 'objectId')
  if (!objectIdR.ok || objectIdR.value === undefined) { return err<SearchResult>(`SearchResult.objectId: ${objectIdR.error ?? 'missing or wrong type'}`) }
  const objectId: string = objectIdR.value
  const pathR = reqStr(data, 'path')
  if (!pathR.ok || pathR.value === undefined) { return err<SearchResult>(`SearchResult.path: ${pathR.error ?? 'missing or wrong type'}`) }
  const path: string = pathR.value
  const scopeR = reqStr(data, 'scope')
  if (!scopeR.ok || scopeR.value === undefined) { return err<SearchResult>(`SearchResult.scope: ${scopeR.error ?? 'missing enum'}`) }
  if (!isSearchScope(scopeR.value)) { return err<SearchResult>(`SearchResult.scope: unknown enum value`) }
  const scope: SearchScope = scopeR.value as SearchScope
  const scoreR = reqNum(data, 'score')
  if (!scoreR.ok || scoreR.value === undefined) { return err<SearchResult>(`SearchResult.score: ${scoreR.error ?? 'missing or wrong type'}`) }
  const score: number = scoreR.value
  const summaryR = reqStr(data, 'summary')
  if (!summaryR.ok || summaryR.value === undefined) { return err<SearchResult>(`SearchResult.summary: ${summaryR.error ?? 'missing or wrong type'}`) }
  const summary: string = summaryR.value
  const summaryMatchRangesR = reqArray(data, 'summaryMatchRanges')
  if (!summaryMatchRangesR.ok) { return err<SearchResult>(`SearchResult.summaryMatchRanges: ${summaryMatchRangesR.error ?? 'invalid'}`) }
  const summaryMatchRangesSrc: Object[] = summaryMatchRangesR.value ?? []
  const summaryMatchRanges: number[][] = []
  {
    for (let i = 0; i < summaryMatchRangesSrc.length; i++) {
      const item: Object = summaryMatchRangesSrc[i]
      const pair = decodeNumberTuple(item, `SearchResult.summaryMatchRanges[${i}]`)
      if (!pair.ok || pair.value === undefined) { return err<SearchResult>(`SearchResult.summaryMatchRanges: ${pair.error ?? 'invalid tuple'}`) }
      summaryMatchRanges.push(pair.value)
    }
  }
  const targetR = reqObj(data, 'target')
  if (!targetR.ok || targetR.value === undefined) { return err<SearchResult>(`SearchResult.target: ${targetR.error ?? 'missing object'}`) }
  const targetDecoded = decodeSearchTarget(targetR.value)
  if (!targetDecoded.ok || targetDecoded.value === undefined) { return err<SearchResult>(`SearchResult.target: ${targetDecoded.error ?? 'decode failed'}`) }
  const target: SearchTarget = targetDecoded.value
  const titleR = reqStr(data, 'title')
  if (!titleR.ok || titleR.value === undefined) { return err<SearchResult>(`SearchResult.title: ${titleR.error ?? 'missing or wrong type'}`) }
  const title: string = titleR.value
  const value: SearchResult = { byteEnd: byteEnd, byteStart: byteStart, field: field, objectId: objectId, path: path, scope: scope, score: score, summary: summary, summaryMatchRanges: summaryMatchRanges, target: target, title: title }
  return ok<SearchResult>(value)
}

export function decodeSearchResultPage(data: Object): DecodeResult<SearchResultPage> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<SearchResultPage>('SearchResultPage: expected object')
  }
  const itemsR = reqArray(data, 'items')
  if (!itemsR.ok) { return err<SearchResultPage>(`SearchResultPage.items: ${itemsR.error ?? 'invalid'}`) }
  const itemsSrc: Object[] = itemsR.value ?? []
  const items: SearchResult[] = []
  {
    for (let i = 0; i < itemsSrc.length; i++) {
      const item: Object = itemsSrc[i]
      const itemR = decodeSearchResult(item)
      if (!itemR.ok || itemR.value === undefined) { return err<SearchResultPage>(`SearchResultPage.items: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      items.push(itemR.value)
    }
  }
  const nextCursorR = nullStr(data, 'nextCursor')
  if (!nextCursorR.ok) { return err<SearchResultPage>(`SearchResultPage.nextCursor: ${nextCursorR.error ?? 'invalid'}`) }
  const nextCursor: string | null = nextCursorR.value ?? null
  const value: SearchResultPage = { items: items, nextCursor: nextCursor }
  return ok<SearchResultPage>(value)
}

export function decodeSearchTarget(data: Object): DecodeResult<SearchTarget> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<SearchTarget>('SearchTarget: expected object')
  }
  const chapterIdR = nullStr(data, 'chapterId')
  if (!chapterIdR.ok) { return err<SearchTarget>(`SearchTarget.chapterId: ${chapterIdR.error ?? 'invalid'}`) }
  const chapterId: string | null = chapterIdR.value ?? null
  const edgeIdR = nullStr(data, 'edgeId')
  if (!edgeIdR.ok) { return err<SearchTarget>(`SearchTarget.edgeId: ${edgeIdR.error ?? 'invalid'}`) }
  const edgeId: string | null = edgeIdR.value ?? null
  const embedIdR = nullStr(data, 'embedId')
  if (!embedIdR.ok) { return err<SearchTarget>(`SearchTarget.embedId: ${embedIdR.error ?? 'invalid'}`) }
  const embedId: string | null = embedIdR.value ?? null
  const linkIdR = nullStr(data, 'linkId')
  if (!linkIdR.ok) { return err<SearchTarget>(`SearchTarget.linkId: ${linkIdR.error ?? 'invalid'}`) }
  const linkId: string | null = linkIdR.value ?? null
  const nodeIdR = nullStr(data, 'nodeId')
  if (!nodeIdR.ok) { return err<SearchTarget>(`SearchTarget.nodeId: ${nodeIdR.error ?? 'invalid'}`) }
  const nodeId: string | null = nodeIdR.value ?? null
  const projectIdR = nullStr(data, 'projectId')
  if (!projectIdR.ok) { return err<SearchTarget>(`SearchTarget.projectId: ${projectIdR.error ?? 'invalid'}`) }
  const projectId: string | null = projectIdR.value ?? null
  const settingKeyR = nullStr(data, 'settingKey')
  if (!settingKeyR.ok) { return err<SearchTarget>(`SearchTarget.settingKey: ${settingKeyR.error ?? 'invalid'}`) }
  const settingKey: string | null = settingKeyR.value ?? null
  const settingSectionR = nullStr(data, 'settingSection')
  if (!settingSectionR.ok) { return err<SearchTarget>(`SearchTarget.settingSection: ${settingSectionR.error ?? 'invalid'}`) }
  const settingSection: string | null = settingSectionR.value ?? null
  const starmapIdR = nullStr(data, 'starmapId')
  if (!starmapIdR.ok) { return err<SearchTarget>(`SearchTarget.starmapId: ${starmapIdR.error ?? 'invalid'}`) }
  const starmapId: string | null = starmapIdR.value ?? null
  const volumeIdR = nullStr(data, 'volumeId')
  if (!volumeIdR.ok) { return err<SearchTarget>(`SearchTarget.volumeId: ${volumeIdR.error ?? 'invalid'}`) }
  const volumeId: string | null = volumeIdR.value ?? null
  const value: SearchTarget = { chapterId: chapterId, edgeId: edgeId, embedId: embedId, linkId: linkId, nodeId: nodeId, projectId: projectId, settingKey: settingKey, settingSection: settingSection, starmapId: starmapId, volumeId: volumeId }
  return ok<SearchTarget>(value)
}

export function decodeSpeedCurve(data: Object): DecodeResult<SpeedCurve> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<SpeedCurve>('SpeedCurve: expected object')
  }
  const bucketMinutesR = reqNum(data, 'bucketMinutes')
  if (!bucketMinutesR.ok || bucketMinutesR.value === undefined) { return err<SpeedCurve>(`SpeedCurve.bucketMinutes: ${bucketMinutesR.error ?? 'missing or wrong type'}`) }
  const bucketMinutes: number = bucketMinutesR.value
  const bucketsR = reqArray(data, 'buckets')
  if (!bucketsR.ok) { return err<SpeedCurve>(`SpeedCurve.buckets: ${bucketsR.error ?? 'invalid'}`) }
  const bucketsSrc: Object[] = bucketsR.value ?? []
  const buckets: SpeedCurvePoint[] = []
  {
    for (let i = 0; i < bucketsSrc.length; i++) {
      const item: Object = bucketsSrc[i]
      const itemR = decodeSpeedCurvePoint(item)
      if (!itemR.ok || itemR.value === undefined) { return err<SpeedCurve>(`SpeedCurve.buckets: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      buckets.push(itemR.value)
    }
  }
  const rangeR = reqObj(data, 'range')
  if (!rangeR.ok || rangeR.value === undefined) { return err<SpeedCurve>(`SpeedCurve.range: ${rangeR.error ?? 'missing object'}`) }
  const rangeDecoded = decodeDateRange(rangeR.value)
  if (!rangeDecoded.ok || rangeDecoded.value === undefined) { return err<SpeedCurve>(`SpeedCurve.range: ${rangeDecoded.error ?? 'decode failed'}`) }
  const range: DateRange = rangeDecoded.value
  const value: SpeedCurve = { bucketMinutes: bucketMinutes, buckets: buckets, range: range }
  return ok<SpeedCurve>(value)
}

export function decodeSpeedCurvePoint(data: Object): DecodeResult<SpeedCurvePoint> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<SpeedCurvePoint>('SpeedCurvePoint: expected object')
  }
  const charsPerMinuteR = reqNum(data, 'charsPerMinute')
  if (!charsPerMinuteR.ok || charsPerMinuteR.value === undefined) { return err<SpeedCurvePoint>(`SpeedCurvePoint.charsPerMinute: ${charsPerMinuteR.error ?? 'missing or wrong type'}`) }
  const charsPerMinute: number = charsPerMinuteR.value
  const charsTypedR = reqNum(data, 'charsTyped')
  if (!charsTypedR.ok || charsTypedR.value === undefined) { return err<SpeedCurvePoint>(`SpeedCurvePoint.charsTyped: ${charsTypedR.error ?? 'missing or wrong type'}`) }
  const charsTyped: number = charsTypedR.value
  const endMsR = reqNum(data, 'endMs')
  if (!endMsR.ok || endMsR.value === undefined) { return err<SpeedCurvePoint>(`SpeedCurvePoint.endMs: ${endMsR.error ?? 'missing or wrong type'}`) }
  const endMs: number = endMsR.value
  const startMsR = reqNum(data, 'startMs')
  if (!startMsR.ok || startMsR.value === undefined) { return err<SpeedCurvePoint>(`SpeedCurvePoint.startMs: ${startMsR.error ?? 'missing or wrong type'}`) }
  const startMs: number = startMsR.value
  const value: SpeedCurvePoint = { charsPerMinute: charsPerMinute, charsTyped: charsTyped, endMs: endMs, startMs: startMs }
  return ok<SpeedCurvePoint>(value)
}

export function decodeStarMapAnchor(data: Object): DecodeResult<StarMapAnchor> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapAnchor>('StarMapAnchor: expected object')
  }
  const anchorIdR = reqStr(data, 'anchorId')
  if (!anchorIdR.ok || anchorIdR.value === undefined) { return err<StarMapAnchor>(`StarMapAnchor.anchorId: ${anchorIdR.error ?? 'missing or wrong type'}`) }
  const anchorId: string = anchorIdR.value
  const labelR = nullStr(data, 'label')
  if (!labelR.ok) { return err<StarMapAnchor>(`StarMapAnchor.label: ${labelR.error ?? 'invalid'}`) }
  const label: string | null = labelR.value ?? null
  const roleR = reqStr(data, 'role')
  if (!roleR.ok || roleR.value === undefined) { return err<StarMapAnchor>(`StarMapAnchor.role: ${roleR.error ?? 'missing enum'}`) }
  if (!isAnchorRole(roleR.value)) { return err<StarMapAnchor>(`StarMapAnchor.role: unknown enum value`) }
  const role: AnchorRole = roleR.value as AnchorRole
  const targetR = reqObj(data, 'target')
  if (!targetR.ok || targetR.value === undefined) { return err<StarMapAnchor>(`StarMapAnchor.target: ${targetR.error ?? 'missing object'}`) }
  const targetDecoded = decodeStarMapAnchorTarget(targetR.value)
  if (!targetDecoded.ok || targetDecoded.value === undefined) { return err<StarMapAnchor>(`StarMapAnchor.target: ${targetDecoded.error ?? 'decode failed'}`) }
  const target: StarMapAnchorTarget = targetDecoded.value
  const value: StarMapAnchor = { anchorId: anchorId, label: label, role: role, target: target }
  return ok<StarMapAnchor>(value)
}

export function decodeStarMapAnchorTarget(data: Object): DecodeResult<StarMapAnchorTarget> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapAnchorTarget>('StarMapAnchorTarget: expected object')
  }
  const chapterIdR = nullStr(data, 'chapterId')
  if (!chapterIdR.ok) { return err<StarMapAnchorTarget>(`StarMapAnchorTarget.chapterId: ${chapterIdR.error ?? 'invalid'}`) }
  const chapterId: string | null = chapterIdR.value ?? null
  const entityIdR = nullStr(data, 'entityId')
  if (!entityIdR.ok) { return err<StarMapAnchorTarget>(`StarMapAnchorTarget.entityId: ${entityIdR.error ?? 'invalid'}`) }
  const entityId: string | null = entityIdR.value ?? null
  const entityTypeR = nullStr(data, 'entityType')
  if (!entityTypeR.ok) { return err<StarMapAnchorTarget>(`StarMapAnchorTarget.entityType: ${entityTypeR.error ?? 'invalid'}`) }
  const entityType: string | null = entityTypeR.value ?? null
  const payloadR = nullStr(data, 'payload')
  if (!payloadR.ok) { return err<StarMapAnchorTarget>(`StarMapAnchorTarget.payload: ${payloadR.error ?? 'invalid'}`) }
  const payload: string | null = payloadR.value ?? null
  const projectIdR = nullStr(data, 'projectId')
  if (!projectIdR.ok) { return err<StarMapAnchorTarget>(`StarMapAnchorTarget.projectId: ${projectIdR.error ?? 'invalid'}`) }
  const projectId: string | null = projectIdR.value ?? null
  const rangeEndR = nullNum(data, 'rangeEnd')
  if (!rangeEndR.ok) { return err<StarMapAnchorTarget>(`StarMapAnchorTarget.rangeEnd: ${rangeEndR.error ?? 'invalid'}`) }
  const rangeEnd: number | null = rangeEndR.value ?? null
  const rangeStartR = nullNum(data, 'rangeStart')
  if (!rangeStartR.ok) { return err<StarMapAnchorTarget>(`StarMapAnchorTarget.rangeStart: ${rangeStartR.error ?? 'invalid'}`) }
  const rangeStart: number | null = rangeStartR.value ?? null
  const starmapIdR = nullStr(data, 'starmapId')
  if (!starmapIdR.ok) { return err<StarMapAnchorTarget>(`StarMapAnchorTarget.starmapId: ${starmapIdR.error ?? 'invalid'}`) }
  const starmapId: string | null = starmapIdR.value ?? null
  const typeR = reqStr(data, 'type')
  if (!typeR.ok || typeR.value === undefined) { return err<StarMapAnchorTarget>(`StarMapAnchorTarget.type: ${typeR.error ?? 'missing or wrong type'}`) }
  const type: string = typeR.value
  const volumeIdR = nullStr(data, 'volumeId')
  if (!volumeIdR.ok) { return err<StarMapAnchorTarget>(`StarMapAnchorTarget.volumeId: ${volumeIdR.error ?? 'invalid'}`) }
  const volumeId: string | null = volumeIdR.value ?? null
  const value: StarMapAnchorTarget = { chapterId: chapterId, entityId: entityId, entityType: entityType, payload: payload, projectId: projectId, rangeEnd: rangeEnd, rangeStart: rangeStart, starmapId: starmapId, type: type, volumeId: volumeId }
  return ok<StarMapAnchorTarget>(value)
}

export function decodeStarMapAssetRef(data: Object): DecodeResult<StarMapAssetRef> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapAssetRef>('StarMapAssetRef: expected object')
  }
  const assetIdR = reqStr(data, 'assetId')
  if (!assetIdR.ok || assetIdR.value === undefined) { return err<StarMapAssetRef>(`StarMapAssetRef.assetId: ${assetIdR.error ?? 'missing or wrong type'}`) }
  const assetId: string = assetIdR.value
  const kindR = reqStr(data, 'kind')
  if (!kindR.ok || kindR.value === undefined) { return err<StarMapAssetRef>(`StarMapAssetRef.kind: ${kindR.error ?? 'missing enum'}`) }
  if (!isStarMapAssetKind(kindR.value)) { return err<StarMapAssetRef>(`StarMapAssetRef.kind: unknown enum value`) }
  const kind: StarMapAssetKind = kindR.value as StarMapAssetKind
  const value: StarMapAssetRef = { assetId: assetId, kind: kind }
  return ok<StarMapAssetRef>(value)
}

export function decodeStarMapAssetReference(data: Object): DecodeResult<StarMapAssetReference> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapAssetReference>('StarMapAssetReference: expected object')
  }
  const instanceIdR = reqStr(data, 'instanceId')
  if (!instanceIdR.ok || instanceIdR.value === undefined) { return err<StarMapAssetReference>(`StarMapAssetReference.instanceId: ${instanceIdR.error ?? 'missing or wrong type'}`) }
  const instanceId: string = instanceIdR.value
  const projectIdR = nullStr(data, 'projectId')
  if (!projectIdR.ok) { return err<StarMapAssetReference>(`StarMapAssetReference.projectId: ${projectIdR.error ?? 'invalid'}`) }
  const projectId: string | null = projectIdR.value ?? null
  const starmapIdR = reqStr(data, 'starmapId')
  if (!starmapIdR.ok || starmapIdR.value === undefined) { return err<StarMapAssetReference>(`StarMapAssetReference.starmapId: ${starmapIdR.error ?? 'missing or wrong type'}`) }
  const starmapId: string = starmapIdR.value
  const targetR = reqObj(data, 'target')
  if (!targetR.ok || targetR.value === undefined) { return err<StarMapAssetReference>(`StarMapAssetReference.target: ${targetR.error ?? 'missing object'}`) }
  const targetDecoded = decodeStarMapAssetRef(targetR.value)
  if (!targetDecoded.ok || targetDecoded.value === undefined) { return err<StarMapAssetReference>(`StarMapAssetReference.target: ${targetDecoded.error ?? 'decode failed'}`) }
  const target: StarMapAssetRef = targetDecoded.value
  const value: StarMapAssetReference = { instanceId: instanceId, projectId: projectId, starmapId: starmapId, target: target }
  return ok<StarMapAssetReference>(value)
}

export function decodeStarMapCrossLayerConnectionPlan(data: Object): DecodeResult<StarMapCrossLayerConnectionPlan> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapCrossLayerConnectionPlan>('StarMapCrossLayerConnectionPlan: expected object')
  }
  const fromR = reqObj(data, 'from')
  if (!fromR.ok || fromR.value === undefined) { return err<StarMapCrossLayerConnectionPlan>(`StarMapCrossLayerConnectionPlan.from: ${fromR.error ?? 'missing object'}`) }
  const fromDecoded = decodeStarMapTargetPath(fromR.value)
  if (!fromDecoded.ok || fromDecoded.value === undefined) { return err<StarMapCrossLayerConnectionPlan>(`StarMapCrossLayerConnectionPlan.from: ${fromDecoded.error ?? 'decode failed'}`) }
  const from: StarMapTargetPath = fromDecoded.value
  const hostSegmentsR = reqArray(data, 'hostSegments')
  if (!hostSegmentsR.ok) { return err<StarMapCrossLayerConnectionPlan>(`StarMapCrossLayerConnectionPlan.hostSegments: ${hostSegmentsR.error ?? 'invalid'}`) }
  const hostSegmentsSrc: Object[] = hostSegmentsR.value ?? []
  const hostSegments: StarMapPathSegment[] = []
  {
    for (let i = 0; i < hostSegmentsSrc.length; i++) {
      const item: Object = hostSegmentsSrc[i]
      const itemR = decodeStarMapPathSegment(item)
      if (!itemR.ok || itemR.value === undefined) { return err<StarMapCrossLayerConnectionPlan>(`StarMapCrossLayerConnectionPlan.hostSegments: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      hostSegments.push(itemR.value)
    }
  }
  const hostStarmapIdR = reqStr(data, 'hostStarmapId')
  if (!hostStarmapIdR.ok || hostStarmapIdR.value === undefined) { return err<StarMapCrossLayerConnectionPlan>(`StarMapCrossLayerConnectionPlan.hostStarmapId: ${hostStarmapIdR.error ?? 'missing or wrong type'}`) }
  const hostStarmapId: string = hostStarmapIdR.value
  const toR = reqObj(data, 'to')
  if (!toR.ok || toR.value === undefined) { return err<StarMapCrossLayerConnectionPlan>(`StarMapCrossLayerConnectionPlan.to: ${toR.error ?? 'missing object'}`) }
  const toDecoded = decodeStarMapTargetPath(toR.value)
  if (!toDecoded.ok || toDecoded.value === undefined) { return err<StarMapCrossLayerConnectionPlan>(`StarMapCrossLayerConnectionPlan.to: ${toDecoded.error ?? 'decode failed'}`) }
  const to: StarMapTargetPath = toDecoded.value
  const value: StarMapCrossLayerConnectionPlan = { from: from, hostSegments: hostSegments, hostStarmapId: hostStarmapId, to: to }
  return ok<StarMapCrossLayerConnectionPlan>(value)
}

export function decodeStarMapEdge(data: Object): DecodeResult<StarMapEdge> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapEdge>('StarMapEdge: expected object')
  }
  const createdAtR = reqNum(data, 'createdAt')
  if (!createdAtR.ok || createdAtR.value === undefined) { return err<StarMapEdge>(`StarMapEdge.createdAt: ${createdAtR.error ?? 'missing or wrong type'}`) }
  const createdAt: number = createdAtR.value
  const fromR = reqObj(data, 'from')
  if (!fromR.ok || fromR.value === undefined) { return err<StarMapEdge>(`StarMapEdge.from: ${fromR.error ?? 'missing object'}`) }
  const fromDecoded = decodeStarMapTargetPath(fromR.value)
  if (!fromDecoded.ok || fromDecoded.value === undefined) { return err<StarMapEdge>(`StarMapEdge.from: ${fromDecoded.error ?? 'decode failed'}`) }
  const from: StarMapTargetPath = fromDecoded.value
  const idR = reqStr(data, 'id')
  if (!idR.ok || idR.value === undefined) { return err<StarMapEdge>(`StarMapEdge.id: ${idR.error ?? 'missing or wrong type'}`) }
  const id: string = idR.value
  const kindR = reqStr(data, 'kind')
  if (!kindR.ok || kindR.value === undefined) { return err<StarMapEdge>(`StarMapEdge.kind: ${kindR.error ?? 'missing enum'}`) }
  if (!isEdgeKind(kindR.value)) { return err<StarMapEdge>(`StarMapEdge.kind: unknown enum value`) }
  const kind: EdgeKind = kindR.value as EdgeKind
  const labelR = nullStr(data, 'label')
  if (!labelR.ok) { return err<StarMapEdge>(`StarMapEdge.label: ${labelR.error ?? 'invalid'}`) }
  const label: string | null = labelR.value ?? null
  const payloadR = nullStr(data, 'payload')
  if (!payloadR.ok) { return err<StarMapEdge>(`StarMapEdge.payload: ${payloadR.error ?? 'invalid'}`) }
  const payload: string | null = payloadR.value ?? null
  const toR = reqObj(data, 'to')
  if (!toR.ok || toR.value === undefined) { return err<StarMapEdge>(`StarMapEdge.to: ${toR.error ?? 'missing object'}`) }
  const toDecoded = decodeStarMapTargetPath(toR.value)
  if (!toDecoded.ok || toDecoded.value === undefined) { return err<StarMapEdge>(`StarMapEdge.to: ${toDecoded.error ?? 'decode failed'}`) }
  const to: StarMapTargetPath = toDecoded.value
  const updatedAtR = reqNum(data, 'updatedAt')
  if (!updatedAtR.ok || updatedAtR.value === undefined) { return err<StarMapEdge>(`StarMapEdge.updatedAt: ${updatedAtR.error ?? 'missing or wrong type'}`) }
  const updatedAt: number = updatedAtR.value
  const value: StarMapEdge = { createdAt: createdAt, from: from, id: id, kind: kind, label: label, payload: payload, to: to, updatedAt: updatedAt }
  return ok<StarMapEdge>(value)
}

export function decodeStarMapEmbed(data: Object): DecodeResult<StarMapEmbed> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapEmbed>('StarMapEmbed: expected object')
  }
  const createdAtR = reqNum(data, 'createdAt')
  if (!createdAtR.ok || createdAtR.value === undefined) { return err<StarMapEmbed>(`StarMapEmbed.createdAt: ${createdAtR.error ?? 'missing or wrong type'}`) }
  const createdAt: number = createdAtR.value
  const hostPathR = reqObj(data, 'hostPath')
  if (!hostPathR.ok || hostPathR.value === undefined) { return err<StarMapEmbed>(`StarMapEmbed.hostPath: ${hostPathR.error ?? 'missing object'}`) }
  const hostPathDecoded = decodeStarMapTargetPath(hostPathR.value)
  if (!hostPathDecoded.ok || hostPathDecoded.value === undefined) { return err<StarMapEmbed>(`StarMapEmbed.hostPath: ${hostPathDecoded.error ?? 'decode failed'}`) }
  const hostPath: StarMapTargetPath = hostPathDecoded.value
  const instanceIdR = reqStr(data, 'instanceId')
  if (!instanceIdR.ok || instanceIdR.value === undefined) { return err<StarMapEmbed>(`StarMapEmbed.instanceId: ${instanceIdR.error ?? 'missing or wrong type'}`) }
  const instanceId: string = instanceIdR.value
  const labelR = nullStr(data, 'label')
  if (!labelR.ok) { return err<StarMapEmbed>(`StarMapEmbed.label: ${labelR.error ?? 'invalid'}`) }
  const label: string | null = labelR.value ?? null
  const positionR = reqObj(data, 'position')
  if (!positionR.ok || positionR.value === undefined) { return err<StarMapEmbed>(`StarMapEmbed.position: ${positionR.error ?? 'missing object'}`) }
  const positionDecoded = decodeStarMapPoint(positionR.value)
  if (!positionDecoded.ok || positionDecoded.value === undefined) { return err<StarMapEmbed>(`StarMapEmbed.position: ${positionDecoded.error ?? 'decode failed'}`) }
  const position: StarMapPoint = positionDecoded.value
  const provenanceR = reqObj(data, 'provenance')
  if (!provenanceR.ok || provenanceR.value === undefined) { return err<StarMapEmbed>(`StarMapEmbed.provenance: ${provenanceR.error ?? 'missing object'}`) }
  const provenanceDecoded = decodeStarMapProvenance(provenanceR.value)
  if (!provenanceDecoded.ok || provenanceDecoded.value === undefined) { return err<StarMapEmbed>(`StarMapEmbed.provenance: ${provenanceDecoded.error ?? 'decode failed'}`) }
  const provenance: StarMapProvenance = provenanceDecoded.value
  const targetStarmapIdR = reqStr(data, 'targetStarmapId')
  if (!targetStarmapIdR.ok || targetStarmapIdR.value === undefined) { return err<StarMapEmbed>(`StarMapEmbed.targetStarmapId: ${targetStarmapIdR.error ?? 'missing or wrong type'}`) }
  const targetStarmapId: string = targetStarmapIdR.value
  const updatedAtR = reqNum(data, 'updatedAt')
  if (!updatedAtR.ok || updatedAtR.value === undefined) { return err<StarMapEmbed>(`StarMapEmbed.updatedAt: ${updatedAtR.error ?? 'missing or wrong type'}`) }
  const updatedAt: number = updatedAtR.value
  const value: StarMapEmbed = { createdAt: createdAt, hostPath: hostPath, instanceId: instanceId, label: label, position: position, provenance: provenance, targetStarmapId: targetStarmapId, updatedAt: updatedAt }
  return ok<StarMapEmbed>(value)
}

export function decodeStarMapGraph(data: Object): DecodeResult<StarMapGraph> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapGraph>('StarMapGraph: expected object')
  }
  const assetBindingsR = reqArray(data, 'assetBindings')
  if (!assetBindingsR.ok) { return err<StarMapGraph>(`StarMapGraph.assetBindings: ${assetBindingsR.error ?? 'invalid'}`) }
  const assetBindingsSrc: Object[] = assetBindingsR.value ?? []
  const assetBindings: StarMapNodeAssetBinding[] = []
  {
    for (let i = 0; i < assetBindingsSrc.length; i++) {
      const item: Object = assetBindingsSrc[i]
      const itemR = decodeStarMapNodeAssetBinding(item)
      if (!itemR.ok || itemR.value === undefined) { return err<StarMapGraph>(`StarMapGraph.assetBindings: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      assetBindings.push(itemR.value)
    }
  }
  const edgesR = reqArray(data, 'edges')
  if (!edgesR.ok) { return err<StarMapGraph>(`StarMapGraph.edges: ${edgesR.error ?? 'invalid'}`) }
  const edgesSrc: Object[] = edgesR.value ?? []
  const edges: StarMapEdge[] = []
  {
    for (let i = 0; i < edgesSrc.length; i++) {
      const item: Object = edgesSrc[i]
      const itemR = decodeStarMapEdge(item)
      if (!itemR.ok || itemR.value === undefined) { return err<StarMapGraph>(`StarMapGraph.edges: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      edges.push(itemR.value)
    }
  }
  const embedsR = reqArray(data, 'embeds')
  if (!embedsR.ok) { return err<StarMapGraph>(`StarMapGraph.embeds: ${embedsR.error ?? 'invalid'}`) }
  const embedsSrc: Object[] = embedsR.value ?? []
  const embeds: StarMapEmbed[] = []
  {
    for (let i = 0; i < embedsSrc.length; i++) {
      const item: Object = embedsSrc[i]
      const itemR = decodeStarMapEmbed(item)
      if (!itemR.ok || itemR.value === undefined) { return err<StarMapGraph>(`StarMapGraph.embeds: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      embeds.push(itemR.value)
    }
  }
  const linksR = reqArray(data, 'links')
  if (!linksR.ok) { return err<StarMapGraph>(`StarMapGraph.links: ${linksR.error ?? 'invalid'}`) }
  const linksSrc: Object[] = linksR.value ?? []
  const links: StarMapLink[] = []
  {
    for (let i = 0; i < linksSrc.length; i++) {
      const item: Object = linksSrc[i]
      const itemR = decodeStarMapLink(item)
      if (!itemR.ok || itemR.value === undefined) { return err<StarMapGraph>(`StarMapGraph.links: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      links.push(itemR.value)
    }
  }
  const nodesR = reqArray(data, 'nodes')
  if (!nodesR.ok) { return err<StarMapGraph>(`StarMapGraph.nodes: ${nodesR.error ?? 'invalid'}`) }
  const nodesSrc: Object[] = nodesR.value ?? []
  const nodes: StarMapNode[] = []
  {
    for (let i = 0; i < nodesSrc.length; i++) {
      const item: Object = nodesSrc[i]
      const itemR = decodeStarMapNode(item)
      if (!itemR.ok || itemR.value === undefined) { return err<StarMapGraph>(`StarMapGraph.nodes: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      nodes.push(itemR.value)
    }
  }
  const packageRevisionR = reqNum(data, 'packageRevision')
  if (!packageRevisionR.ok || packageRevisionR.value === undefined) { return err<StarMapGraph>(`StarMapGraph.packageRevision: ${packageRevisionR.error ?? 'missing or wrong type'}`) }
  const packageRevision: number = packageRevisionR.value
  const schemaVersionR = reqNum(data, 'schemaVersion')
  if (!schemaVersionR.ok || schemaVersionR.value === undefined) { return err<StarMapGraph>(`StarMapGraph.schemaVersion: ${schemaVersionR.error ?? 'missing or wrong type'}`) }
  const schemaVersion: number = schemaVersionR.value
  const starmapIdR = reqStr(data, 'starmapId')
  if (!starmapIdR.ok || starmapIdR.value === undefined) { return err<StarMapGraph>(`StarMapGraph.starmapId: ${starmapIdR.error ?? 'missing or wrong type'}`) }
  const starmapId: string = starmapIdR.value
  const value: StarMapGraph = { assetBindings: assetBindings, edges: edges, embeds: embeds, links: links, nodes: nodes, packageRevision: packageRevision, schemaVersion: schemaVersion, starmapId: starmapId }
  return ok<StarMapGraph>(value)
}

export function decodeStarMapLibraryEntry(data: Object): DecodeResult<StarMapLibraryEntry> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapLibraryEntry>('StarMapLibraryEntry: expected object')
  }
  const createdAtR = reqNum(data, 'createdAt')
  if (!createdAtR.ok || createdAtR.value === undefined) { return err<StarMapLibraryEntry>(`StarMapLibraryEntry.createdAt: ${createdAtR.error ?? 'missing or wrong type'}`) }
  const createdAt: number = createdAtR.value
  const deletedAtR = optNum(data, 'deletedAt')
  if (!deletedAtR.ok) { return err<StarMapLibraryEntry>(`StarMapLibraryEntry.deletedAt: ${deletedAtR.error ?? 'invalid'}`) }
  const deletedAt: number | undefined = deletedAtR.value
  const entryIdR = reqStr(data, 'entryId')
  if (!entryIdR.ok || entryIdR.value === undefined) { return err<StarMapLibraryEntry>(`StarMapLibraryEntry.entryId: ${entryIdR.error ?? 'missing or wrong type'}`) }
  const entryId: string = entryIdR.value
  const parentFolderIdR = nullStr(data, 'parentFolderId')
  if (!parentFolderIdR.ok) { return err<StarMapLibraryEntry>(`StarMapLibraryEntry.parentFolderId: ${parentFolderIdR.error ?? 'invalid'}`) }
  const parentFolderId: string | null = parentFolderIdR.value ?? null
  const scopeR = reqObj(data, 'scope')
  if (!scopeR.ok || scopeR.value === undefined) { return err<StarMapLibraryEntry>(`StarMapLibraryEntry.scope: ${scopeR.error ?? 'missing object'}`) }
  const scopeDecoded = decodeStarMapAssetScope(scopeR.value)
  if (!scopeDecoded.ok || scopeDecoded.value === undefined) { return err<StarMapLibraryEntry>(`StarMapLibraryEntry.scope: ${scopeDecoded.error ?? 'decode failed'}`) }
  const scope: StarMapAssetScope = scopeDecoded.value
  const targetR = reqObj(data, 'target')
  if (!targetR.ok || targetR.value === undefined) { return err<StarMapLibraryEntry>(`StarMapLibraryEntry.target: ${targetR.error ?? 'missing object'}`) }
  const targetDecoded = decodeStarMapAssetRef(targetR.value)
  if (!targetDecoded.ok || targetDecoded.value === undefined) { return err<StarMapLibraryEntry>(`StarMapLibraryEntry.target: ${targetDecoded.error ?? 'decode failed'}`) }
  const target: StarMapAssetRef = targetDecoded.value
  const updatedAtR = reqNum(data, 'updatedAt')
  if (!updatedAtR.ok || updatedAtR.value === undefined) { return err<StarMapLibraryEntry>(`StarMapLibraryEntry.updatedAt: ${updatedAtR.error ?? 'missing or wrong type'}`) }
  const updatedAt: number = updatedAtR.value
  const value: StarMapLibraryEntry = { createdAt: createdAt, deletedAt: deletedAt, entryId: entryId, parentFolderId: parentFolderId, scope: scope, target: target, updatedAt: updatedAt }
  return ok<StarMapLibraryEntry>(value)
}

export function decodeStarMapLibraryEntryView(data: Object): DecodeResult<StarMapLibraryEntryView> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapLibraryEntryView>('StarMapLibraryEntryView: expected object')
  }
  const entryR = reqObj(data, 'entry')
  if (!entryR.ok || entryR.value === undefined) { return err<StarMapLibraryEntryView>(`StarMapLibraryEntryView.entry: ${entryR.error ?? 'missing object'}`) }
  const entryDecoded = decodeStarMapLibraryEntry(entryR.value)
  if (!entryDecoded.ok || entryDecoded.value === undefined) { return err<StarMapLibraryEntryView>(`StarMapLibraryEntryView.entry: ${entryDecoded.error ?? 'decode failed'}`) }
  const entry: StarMapLibraryEntry = entryDecoded.value
  const titleR = reqStr(data, 'title')
  if (!titleR.ok || titleR.value === undefined) { return err<StarMapLibraryEntryView>(`StarMapLibraryEntryView.title: ${titleR.error ?? 'missing or wrong type'}`) }
  const title: string = titleR.value
  const value: StarMapLibraryEntryView = { entry: entry, title: title }
  return ok<StarMapLibraryEntryView>(value)
}

export function decodeStarMapLibraryFolder(data: Object): DecodeResult<StarMapLibraryFolder> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapLibraryFolder>('StarMapLibraryFolder: expected object')
  }
  const createdAtR = reqNum(data, 'createdAt')
  if (!createdAtR.ok || createdAtR.value === undefined) { return err<StarMapLibraryFolder>(`StarMapLibraryFolder.createdAt: ${createdAtR.error ?? 'missing or wrong type'}`) }
  const createdAt: number = createdAtR.value
  const deletedAtR = optNum(data, 'deletedAt')
  if (!deletedAtR.ok) { return err<StarMapLibraryFolder>(`StarMapLibraryFolder.deletedAt: ${deletedAtR.error ?? 'invalid'}`) }
  const deletedAt: number | undefined = deletedAtR.value
  const folderIdR = reqStr(data, 'folderId')
  if (!folderIdR.ok || folderIdR.value === undefined) { return err<StarMapLibraryFolder>(`StarMapLibraryFolder.folderId: ${folderIdR.error ?? 'missing or wrong type'}`) }
  const folderId: string = folderIdR.value
  const nameR = reqStr(data, 'name')
  if (!nameR.ok || nameR.value === undefined) { return err<StarMapLibraryFolder>(`StarMapLibraryFolder.name: ${nameR.error ?? 'missing or wrong type'}`) }
  const name: string = nameR.value
  const parentFolderIdR = nullStr(data, 'parentFolderId')
  if (!parentFolderIdR.ok) { return err<StarMapLibraryFolder>(`StarMapLibraryFolder.parentFolderId: ${parentFolderIdR.error ?? 'invalid'}`) }
  const parentFolderId: string | null = parentFolderIdR.value ?? null
  const scopeR = reqObj(data, 'scope')
  if (!scopeR.ok || scopeR.value === undefined) { return err<StarMapLibraryFolder>(`StarMapLibraryFolder.scope: ${scopeR.error ?? 'missing object'}`) }
  const scopeDecoded = decodeStarMapAssetScope(scopeR.value)
  if (!scopeDecoded.ok || scopeDecoded.value === undefined) { return err<StarMapLibraryFolder>(`StarMapLibraryFolder.scope: ${scopeDecoded.error ?? 'decode failed'}`) }
  const scope: StarMapAssetScope = scopeDecoded.value
  const updatedAtR = reqNum(data, 'updatedAt')
  if (!updatedAtR.ok || updatedAtR.value === undefined) { return err<StarMapLibraryFolder>(`StarMapLibraryFolder.updatedAt: ${updatedAtR.error ?? 'missing or wrong type'}`) }
  const updatedAt: number = updatedAtR.value
  const value: StarMapLibraryFolder = { createdAt: createdAt, deletedAt: deletedAt, folderId: folderId, name: name, parentFolderId: parentFolderId, scope: scope, updatedAt: updatedAt }
  return ok<StarMapLibraryFolder>(value)
}

export function decodeStarMapLibraryView(data: Object): DecodeResult<StarMapLibraryView> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapLibraryView>('StarMapLibraryView: expected object')
  }
  const entriesR = reqArray(data, 'entries')
  if (!entriesR.ok) { return err<StarMapLibraryView>(`StarMapLibraryView.entries: ${entriesR.error ?? 'invalid'}`) }
  const entriesSrc: Object[] = entriesR.value ?? []
  const entries: StarMapLibraryEntryView[] = []
  {
    for (let i = 0; i < entriesSrc.length; i++) {
      const item: Object = entriesSrc[i]
      const itemR = decodeStarMapLibraryEntryView(item)
      if (!itemR.ok || itemR.value === undefined) { return err<StarMapLibraryView>(`StarMapLibraryView.entries: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      entries.push(itemR.value)
    }
  }
  const foldersR = reqArray(data, 'folders')
  if (!foldersR.ok) { return err<StarMapLibraryView>(`StarMapLibraryView.folders: ${foldersR.error ?? 'invalid'}`) }
  const foldersSrc: Object[] = foldersR.value ?? []
  const folders: StarMapLibraryFolder[] = []
  {
    for (let i = 0; i < foldersSrc.length; i++) {
      const item: Object = foldersSrc[i]
      const itemR = decodeStarMapLibraryFolder(item)
      if (!itemR.ok || itemR.value === undefined) { return err<StarMapLibraryView>(`StarMapLibraryView.folders: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      folders.push(itemR.value)
    }
  }
  const scopeR = reqObj(data, 'scope')
  if (!scopeR.ok || scopeR.value === undefined) { return err<StarMapLibraryView>(`StarMapLibraryView.scope: ${scopeR.error ?? 'missing object'}`) }
  const scopeDecoded = decodeStarMapAssetScope(scopeR.value)
  if (!scopeDecoded.ok || scopeDecoded.value === undefined) { return err<StarMapLibraryView>(`StarMapLibraryView.scope: ${scopeDecoded.error ?? 'decode failed'}`) }
  const scope: StarMapAssetScope = scopeDecoded.value
  const value: StarMapLibraryView = { entries: entries, folders: folders, scope: scope }
  return ok<StarMapLibraryView>(value)
}

export function decodeStarMapLink(data: Object): DecodeResult<StarMapLink> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapLink>('StarMapLink: expected object')
  }
  const createdAtR = reqNum(data, 'createdAt')
  if (!createdAtR.ok || createdAtR.value === undefined) { return err<StarMapLink>(`StarMapLink.createdAt: ${createdAtR.error ?? 'missing or wrong type'}`) }
  const createdAt: number = createdAtR.value
  const labelR = nullStr(data, 'label')
  if (!labelR.ok) { return err<StarMapLink>(`StarMapLink.label: ${labelR.error ?? 'invalid'}`) }
  const label: string | null = labelR.value ?? null
  const linkIdR = reqStr(data, 'linkId')
  if (!linkIdR.ok || linkIdR.value === undefined) { return err<StarMapLink>(`StarMapLink.linkId: ${linkIdR.error ?? 'missing or wrong type'}`) }
  const linkId: string = linkIdR.value
  const sourceR = reqObj(data, 'source')
  if (!sourceR.ok || sourceR.value === undefined) { return err<StarMapLink>(`StarMapLink.source: ${sourceR.error ?? 'missing object'}`) }
  const sourceDecoded = decodeStarMapTargetPath(sourceR.value)
  if (!sourceDecoded.ok || sourceDecoded.value === undefined) { return err<StarMapLink>(`StarMapLink.source: ${sourceDecoded.error ?? 'decode failed'}`) }
  const source: StarMapTargetPath = sourceDecoded.value
  const targetR = reqObj(data, 'target')
  if (!targetR.ok || targetR.value === undefined) { return err<StarMapLink>(`StarMapLink.target: ${targetR.error ?? 'missing object'}`) }
  const targetDecoded = decodeStarMapTargetPath(targetR.value)
  if (!targetDecoded.ok || targetDecoded.value === undefined) { return err<StarMapLink>(`StarMapLink.target: ${targetDecoded.error ?? 'decode failed'}`) }
  const target: StarMapTargetPath = targetDecoded.value
  const updatedAtR = reqNum(data, 'updatedAt')
  if (!updatedAtR.ok || updatedAtR.value === undefined) { return err<StarMapLink>(`StarMapLink.updatedAt: ${updatedAtR.error ?? 'missing or wrong type'}`) }
  const updatedAt: number = updatedAtR.value
  const value: StarMapLink = { createdAt: createdAt, label: label, linkId: linkId, source: source, target: target, updatedAt: updatedAt }
  return ok<StarMapLink>(value)
}

export function decodeStarMapMeta(data: Object): DecodeResult<StarMapMeta> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapMeta>('StarMapMeta: expected object')
  }
  const accentColorR = reqStr(data, 'accentColor')
  if (!accentColorR.ok || accentColorR.value === undefined) { return err<StarMapMeta>(`StarMapMeta.accentColor: ${accentColorR.error ?? 'missing or wrong type'}`) }
  const accentColor: string = accentColorR.value
  const createdAtR = reqNum(data, 'createdAt')
  if (!createdAtR.ok || createdAtR.value === undefined) { return err<StarMapMeta>(`StarMapMeta.createdAt: ${createdAtR.error ?? 'missing or wrong type'}`) }
  const createdAt: number = createdAtR.value
  const descriptionR = reqStr(data, 'description')
  if (!descriptionR.ok || descriptionR.value === undefined) { return err<StarMapMeta>(`StarMapMeta.description: ${descriptionR.error ?? 'missing or wrong type'}`) }
  const description: string = descriptionR.value
  const projectIdR = nullStr(data, 'projectId')
  if (!projectIdR.ok) { return err<StarMapMeta>(`StarMapMeta.projectId: ${projectIdR.error ?? 'invalid'}`) }
  const projectId: string | null = projectIdR.value ?? null
  const starmapIdR = reqStr(data, 'starmapId')
  if (!starmapIdR.ok || starmapIdR.value === undefined) { return err<StarMapMeta>(`StarMapMeta.starmapId: ${starmapIdR.error ?? 'missing or wrong type'}`) }
  const starmapId: string = starmapIdR.value
  const titleR = reqStr(data, 'title')
  if (!titleR.ok || titleR.value === undefined) { return err<StarMapMeta>(`StarMapMeta.title: ${titleR.error ?? 'missing or wrong type'}`) }
  const title: string = titleR.value
  const updatedAtR = reqNum(data, 'updatedAt')
  if (!updatedAtR.ok || updatedAtR.value === undefined) { return err<StarMapMeta>(`StarMapMeta.updatedAt: ${updatedAtR.error ?? 'missing or wrong type'}`) }
  const updatedAt: number = updatedAtR.value
  const value: StarMapMeta = { accentColor: accentColor, createdAt: createdAt, description: description, projectId: projectId, starmapId: starmapId, title: title, updatedAt: updatedAt }
  return ok<StarMapMeta>(value)
}

export function decodeStarMapNodeAssetBinding(data: Object): DecodeResult<StarMapNodeAssetBinding> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapNodeAssetBinding>('StarMapNodeAssetBinding: expected object')
  }
  const assetIdR = reqStr(data, 'assetId')
  if (!assetIdR.ok || assetIdR.value === undefined) { return err<StarMapNodeAssetBinding>(`StarMapNodeAssetBinding.assetId: ${assetIdR.error ?? 'missing or wrong type'}`) }
  const assetId: string = assetIdR.value
  const instanceIdR = reqStr(data, 'instanceId')
  if (!instanceIdR.ok || instanceIdR.value === undefined) { return err<StarMapNodeAssetBinding>(`StarMapNodeAssetBinding.instanceId: ${instanceIdR.error ?? 'missing or wrong type'}`) }
  const instanceId: string = instanceIdR.value
  const value: StarMapNodeAssetBinding = { assetId: assetId, instanceId: instanceId }
  return ok<StarMapNodeAssetBinding>(value)
}

export function decodeStarMapNodeContent(data: Object): DecodeResult<StarMapNodeContent> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapNodeContent>('StarMapNodeContent: expected object')
  }
  const bodyR = nullStr(data, 'body')
  if (!bodyR.ok) { return err<StarMapNodeContent>(`StarMapNodeContent.body: ${bodyR.error ?? 'invalid'}`) }
  const body: string | null = bodyR.value ?? null
  const chapterIdR = nullStr(data, 'chapterId')
  if (!chapterIdR.ok) { return err<StarMapNodeContent>(`StarMapNodeContent.chapterId: ${chapterIdR.error ?? 'invalid'}`) }
  const chapterId: string | null = chapterIdR.value ?? null
  const entityIdR = nullStr(data, 'entityId')
  if (!entityIdR.ok) { return err<StarMapNodeContent>(`StarMapNodeContent.entityId: ${entityIdR.error ?? 'invalid'}`) }
  const entityId: string | null = entityIdR.value ?? null
  const entityTypeR = nullStr(data, 'entityType')
  if (!entityTypeR.ok) { return err<StarMapNodeContent>(`StarMapNodeContent.entityType: ${entityTypeR.error ?? 'invalid'}`) }
  const entityType: string | null = entityTypeR.value ?? null
  const projectIdR = nullStr(data, 'projectId')
  if (!projectIdR.ok) { return err<StarMapNodeContent>(`StarMapNodeContent.projectId: ${projectIdR.error ?? 'invalid'}`) }
  const projectId: string | null = projectIdR.value ?? null
  const rangeEndR = nullNum(data, 'rangeEnd')
  if (!rangeEndR.ok) { return err<StarMapNodeContent>(`StarMapNodeContent.rangeEnd: ${rangeEndR.error ?? 'invalid'}`) }
  const rangeEnd: number | null = rangeEndR.value ?? null
  const rangeStartR = nullNum(data, 'rangeStart')
  if (!rangeStartR.ok) { return err<StarMapNodeContent>(`StarMapNodeContent.rangeStart: ${rangeStartR.error ?? 'invalid'}`) }
  const rangeStart: number | null = rangeStartR.value ?? null
  const summaryR = nullStr(data, 'summary')
  if (!summaryR.ok) { return err<StarMapNodeContent>(`StarMapNodeContent.summary: ${summaryR.error ?? 'invalid'}`) }
  const summary: string | null = summaryR.value ?? null
  const typeR = reqStr(data, 'type')
  if (!typeR.ok || typeR.value === undefined) { return err<StarMapNodeContent>(`StarMapNodeContent.type: ${typeR.error ?? 'missing or wrong type'}`) }
  const type: string = typeR.value
  const volumeIdR = nullStr(data, 'volumeId')
  if (!volumeIdR.ok) { return err<StarMapNodeContent>(`StarMapNodeContent.volumeId: ${volumeIdR.error ?? 'invalid'}`) }
  const volumeId: string | null = volumeIdR.value ?? null
  const value: StarMapNodeContent = { body: body, chapterId: chapterId, entityId: entityId, entityType: entityType, projectId: projectId, rangeEnd: rangeEnd, rangeStart: rangeStart, summary: summary, type: type, volumeId: volumeId }
  return ok<StarMapNodeContent>(value)
}

export function decodeStarMapNodeStyle(data: Object): DecodeResult<StarMapNodeStyle> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapNodeStyle>('StarMapNodeStyle: expected object')
  }
  const fillColorR = nullStr(data, 'fillColor')
  if (!fillColorR.ok) { return err<StarMapNodeStyle>(`StarMapNodeStyle.fillColor: ${fillColorR.error ?? 'invalid'}`) }
  const fillColor: string | null = fillColorR.value ?? null
  const value: StarMapNodeStyle = { fillColor: fillColor }
  return ok<StarMapNodeStyle>(value)
}

export function decodeStarMapNodeTrajectorySample(data: Object): DecodeResult<StarMapNodeTrajectorySample> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapNodeTrajectorySample>('StarMapNodeTrajectorySample: expected object')
  }
  const offsetMsR = optNum(data, 'offsetMs')
  if (!offsetMsR.ok) { return err<StarMapNodeTrajectorySample>(`StarMapNodeTrajectorySample.offsetMs: ${offsetMsR.error ?? 'invalid'}`) }
  const offsetMs: number | undefined = offsetMsR.value
  const xR = reqNum(data, 'x')
  if (!xR.ok || xR.value === undefined) { return err<StarMapNodeTrajectorySample>(`StarMapNodeTrajectorySample.x: ${xR.error ?? 'missing or wrong type'}`) }
  const x: number = xR.value
  const yR = reqNum(data, 'y')
  if (!yR.ok || yR.value === undefined) { return err<StarMapNodeTrajectorySample>(`StarMapNodeTrajectorySample.y: ${yR.error ?? 'missing or wrong type'}`) }
  const y: number = yR.value
  const value: StarMapNodeTrajectorySample = { offsetMs: offsetMs, x: x, y: y }
  return ok<StarMapNodeTrajectorySample>(value)
}

export function decodeStarMapPathSegment(data: Object): DecodeResult<StarMapPathSegment> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapPathSegment>('StarMapPathSegment: expected object')
  }
  const instanceIdR = nullStr(data, 'instanceId')
  if (!instanceIdR.ok) { return err<StarMapPathSegment>(`StarMapPathSegment.instanceId: ${instanceIdR.error ?? 'invalid'}`) }
  const instanceId: string | null = instanceIdR.value ?? null
  const nodeIdR = nullStr(data, 'nodeId')
  if (!nodeIdR.ok) { return err<StarMapPathSegment>(`StarMapPathSegment.nodeId: ${nodeIdR.error ?? 'invalid'}`) }
  const nodeId: string | null = nodeIdR.value ?? null
  const typeR = reqStr(data, 'type')
  if (!typeR.ok || typeR.value === undefined) { return err<StarMapPathSegment>(`StarMapPathSegment.type: ${typeR.error ?? 'missing or wrong type'}`) }
  const type: string = typeR.value
  const value: StarMapPathSegment = { instanceId: instanceId, nodeId: nodeId, type: type }
  return ok<StarMapPathSegment>(value)
}

export function decodeStarMapPoint(data: Object): DecodeResult<StarMapPoint> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapPoint>('StarMapPoint: expected object')
  }
  const xR = reqNum(data, 'x')
  if (!xR.ok || xR.value === undefined) { return err<StarMapPoint>(`StarMapPoint.x: ${xR.error ?? 'missing or wrong type'}`) }
  const x: number = xR.value
  const yR = reqNum(data, 'y')
  if (!yR.ok || yR.value === undefined) { return err<StarMapPoint>(`StarMapPoint.y: ${yR.error ?? 'missing or wrong type'}`) }
  const y: number = yR.value
  const value: StarMapPoint = { x: x, y: y }
  return ok<StarMapPoint>(value)
}

export function decodeStarMapPortal(data: Object): DecodeResult<StarMapPortal> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapPortal>('StarMapPortal: expected object')
  }
  const destinationStarmapIdR = reqStr(data, 'destinationStarmapId')
  if (!destinationStarmapIdR.ok || destinationStarmapIdR.value === undefined) { return err<StarMapPortal>(`StarMapPortal.destinationStarmapId: ${destinationStarmapIdR.error ?? 'missing or wrong type'}`) }
  const destinationStarmapId: string = destinationStarmapIdR.value
  const destinationTargetR = nullObj(data, 'destinationTarget')
  if (!destinationTargetR.ok) { return err<StarMapPortal>(`StarMapPortal.destinationTarget: ${destinationTargetR.error ?? 'invalid'}`) }
  let destinationTarget: StarMapTargetDetail | null = null
  if (destinationTargetR.value !== null) {
    const destinationTargetDecoded = decodeStarMapTargetDetail(destinationTargetR.value)
    if (!destinationTargetDecoded.ok || destinationTargetDecoded.value === undefined) { return err<StarMapPortal>(`StarMapPortal.destinationTarget: ${destinationTargetDecoded.error ?? 'decode failed'}`) }
    destinationTarget = destinationTargetDecoded.value
  }
  const value: StarMapPortal = { destinationStarmapId: destinationStarmapId, destinationTarget: destinationTarget }
  return ok<StarMapPortal>(value)
}

export function decodeStarMapProvenance(data: Object): DecodeResult<StarMapProvenance> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapProvenance>('StarMapProvenance: expected object')
  }
  const createdFromAnchorR = nullStr(data, 'createdFromAnchor')
  if (!createdFromAnchorR.ok) { return err<StarMapProvenance>(`StarMapProvenance.createdFromAnchor: ${createdFromAnchorR.error ?? 'invalid'}`) }
  const createdFromAnchor: string | null = createdFromAnchorR.value ?? null
  const generatedByR = nullStr(data, 'generatedBy')
  if (!generatedByR.ok) { return err<StarMapProvenance>(`StarMapProvenance.generatedBy: ${generatedByR.error ?? 'invalid'}`) }
  const generatedBy: string | null = generatedByR.value ?? null
  const promptIdR = nullStr(data, 'promptId')
  if (!promptIdR.ok) { return err<StarMapProvenance>(`StarMapProvenance.promptId: ${promptIdR.error ?? 'invalid'}`) }
  const promptId: string | null = promptIdR.value ?? null
  const reviewStatusR = reqStr(data, 'reviewStatus')
  if (!reviewStatusR.ok || reviewStatusR.value === undefined) { return err<StarMapProvenance>(`StarMapProvenance.reviewStatus: ${reviewStatusR.error ?? 'missing enum'}`) }
  if (!isReviewStatus(reviewStatusR.value)) { return err<StarMapProvenance>(`StarMapProvenance.reviewStatus: unknown enum value`) }
  const reviewStatus: ReviewStatus = reviewStatusR.value as ReviewStatus
  const sourceR = reqStr(data, 'source')
  if (!sourceR.ok || sourceR.value === undefined) { return err<StarMapProvenance>(`StarMapProvenance.source: ${sourceR.error ?? 'missing enum'}`) }
  if (!isSourceKind(sourceR.value)) { return err<StarMapProvenance>(`StarMapProvenance.source: unknown enum value`) }
  const source: SourceKind = sourceR.value as SourceKind
  const sourceIdR = nullStr(data, 'sourceId')
  if (!sourceIdR.ok) { return err<StarMapProvenance>(`StarMapProvenance.sourceId: ${sourceIdR.error ?? 'invalid'}`) }
  const sourceId: string | null = sourceIdR.value ?? null
  const value: StarMapProvenance = { createdFromAnchor: createdFromAnchor, generatedBy: generatedBy, promptId: promptId, reviewStatus: reviewStatus, source: source, sourceId: sourceId }
  return ok<StarMapProvenance>(value)
}

export function decodeStarMapResolvedPath(data: Object): DecodeResult<StarMapResolvedPath> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapResolvedPath>('StarMapResolvedPath: expected object')
  }
  const finalStarmapIdR = reqStr(data, 'finalStarmapId')
  if (!finalStarmapIdR.ok || finalStarmapIdR.value === undefined) { return err<StarMapResolvedPath>(`StarMapResolvedPath.finalStarmapId: ${finalStarmapIdR.error ?? 'missing or wrong type'}`) }
  const finalStarmapId: string = finalStarmapIdR.value
  const value: StarMapResolvedPath = { finalStarmapId: finalStarmapId }
  return ok<StarMapResolvedPath>(value)
}

export function decodeStarMapStatsRecord(data: Object): DecodeResult<StarMapStatsRecord> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapStatsRecord>('StarMapStatsRecord: expected object')
  }
  const activeSecondsR = reqNum(data, 'activeSeconds')
  if (!activeSecondsR.ok || activeSecondsR.value === undefined) { return err<StarMapStatsRecord>(`StarMapStatsRecord.activeSeconds: ${activeSecondsR.error ?? 'missing or wrong type'}`) }
  const activeSeconds: number = activeSecondsR.value
  const aiOperationsR = reqNum(data, 'aiOperations')
  if (!aiOperationsR.ok || aiOperationsR.value === undefined) { return err<StarMapStatsRecord>(`StarMapStatsRecord.aiOperations: ${aiOperationsR.error ?? 'missing or wrong type'}`) }
  const aiOperations: number = aiOperationsR.value
  const currentCharsR = reqNum(data, 'currentChars')
  if (!currentCharsR.ok || currentCharsR.value === undefined) { return err<StarMapStatsRecord>(`StarMapStatsRecord.currentChars: ${currentCharsR.error ?? 'missing or wrong type'}`) }
  const currentChars: number = currentCharsR.value
  const deletedCharsR = reqNum(data, 'deletedChars')
  if (!deletedCharsR.ok || deletedCharsR.value === undefined) { return err<StarMapStatsRecord>(`StarMapStatsRecord.deletedChars: ${deletedCharsR.error ?? 'missing or wrong type'}`) }
  const deletedChars: number = deletedCharsR.value
  const edgeOperationsR = reqNum(data, 'edgeOperations')
  if (!edgeOperationsR.ok || edgeOperationsR.value === undefined) { return err<StarMapStatsRecord>(`StarMapStatsRecord.edgeOperations: ${edgeOperationsR.error ?? 'missing or wrong type'}`) }
  const edgeOperations: number = edgeOperationsR.value
  const embedOperationsR = reqNum(data, 'embedOperations')
  if (!embedOperationsR.ok || embedOperationsR.value === undefined) { return err<StarMapStatsRecord>(`StarMapStatsRecord.embedOperations: ${embedOperationsR.error ?? 'missing or wrong type'}`) }
  const embedOperations: number = embedOperationsR.value
  const humanOperationsR = reqNum(data, 'humanOperations')
  if (!humanOperationsR.ok || humanOperationsR.value === undefined) { return err<StarMapStatsRecord>(`StarMapStatsRecord.humanOperations: ${humanOperationsR.error ?? 'missing or wrong type'}`) }
  const humanOperations: number = humanOperationsR.value
  const insertedCharsR = reqNum(data, 'insertedChars')
  if (!insertedCharsR.ok || insertedCharsR.value === undefined) { return err<StarMapStatsRecord>(`StarMapStatsRecord.insertedChars: ${insertedCharsR.error ?? 'missing or wrong type'}`) }
  const insertedChars: number = insertedCharsR.value
  const linkOperationsR = reqNum(data, 'linkOperations')
  if (!linkOperationsR.ok || linkOperationsR.value === undefined) { return err<StarMapStatsRecord>(`StarMapStatsRecord.linkOperations: ${linkOperationsR.error ?? 'missing or wrong type'}`) }
  const linkOperations: number = linkOperationsR.value
  const modifiedCharsR = reqNum(data, 'modifiedChars')
  if (!modifiedCharsR.ok || modifiedCharsR.value === undefined) { return err<StarMapStatsRecord>(`StarMapStatsRecord.modifiedChars: ${modifiedCharsR.error ?? 'missing or wrong type'}`) }
  const modifiedChars: number = modifiedCharsR.value
  const nodeOperationsR = reqNum(data, 'nodeOperations')
  if (!nodeOperationsR.ok || nodeOperationsR.value === undefined) { return err<StarMapStatsRecord>(`StarMapStatsRecord.nodeOperations: ${nodeOperationsR.error ?? 'missing or wrong type'}`) }
  const nodeOperations: number = nodeOperationsR.value
  const projectIdR = nullStr(data, 'projectId')
  if (!projectIdR.ok) { return err<StarMapStatsRecord>(`StarMapStatsRecord.projectId: ${projectIdR.error ?? 'invalid'}`) }
  const projectId: string | null = projectIdR.value ?? null
  const starmapIdR = reqStr(data, 'starmapId')
  if (!starmapIdR.ok || starmapIdR.value === undefined) { return err<StarMapStatsRecord>(`StarMapStatsRecord.starmapId: ${starmapIdR.error ?? 'missing or wrong type'}`) }
  const starmapId: string = starmapIdR.value
  const titleR = reqStr(data, 'title')
  if (!titleR.ok || titleR.value === undefined) { return err<StarMapStatsRecord>(`StarMapStatsRecord.title: ${titleR.error ?? 'missing or wrong type'}`) }
  const title: string = titleR.value
  const totalOperationsR = reqNum(data, 'totalOperations')
  if (!totalOperationsR.ok || totalOperationsR.value === undefined) { return err<StarMapStatsRecord>(`StarMapStatsRecord.totalOperations: ${totalOperationsR.error ?? 'missing or wrong type'}`) }
  const totalOperations: number = totalOperationsR.value
  const value: StarMapStatsRecord = { activeSeconds: activeSeconds, aiOperations: aiOperations, currentChars: currentChars, deletedChars: deletedChars, edgeOperations: edgeOperations, embedOperations: embedOperations, humanOperations: humanOperations, insertedChars: insertedChars, linkOperations: linkOperations, modifiedChars: modifiedChars, nodeOperations: nodeOperations, projectId: projectId, starmapId: starmapId, title: title, totalOperations: totalOperations }
  return ok<StarMapStatsRecord>(value)
}

export function decodeStarMapStats(data: Object): DecodeResult<StarMapStatsSummary> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapStatsSummary>('StarMapStatsSummary: expected object')
  }
  const activeSecondsR = reqNum(data, 'activeSeconds')
  if (!activeSecondsR.ok || activeSecondsR.value === undefined) { return err<StarMapStatsSummary>(`StarMapStatsSummary.activeSeconds: ${activeSecondsR.error ?? 'missing or wrong type'}`) }
  const activeSeconds: number = activeSecondsR.value
  const aiOperationsR = reqNum(data, 'aiOperations')
  if (!aiOperationsR.ok || aiOperationsR.value === undefined) { return err<StarMapStatsSummary>(`StarMapStatsSummary.aiOperations: ${aiOperationsR.error ?? 'missing or wrong type'}`) }
  const aiOperations: number = aiOperationsR.value
  const currentCharsR = reqNum(data, 'currentChars')
  if (!currentCharsR.ok || currentCharsR.value === undefined) { return err<StarMapStatsSummary>(`StarMapStatsSummary.currentChars: ${currentCharsR.error ?? 'missing or wrong type'}`) }
  const currentChars: number = currentCharsR.value
  const deletedCharsR = reqNum(data, 'deletedChars')
  if (!deletedCharsR.ok || deletedCharsR.value === undefined) { return err<StarMapStatsSummary>(`StarMapStatsSummary.deletedChars: ${deletedCharsR.error ?? 'missing or wrong type'}`) }
  const deletedChars: number = deletedCharsR.value
  const historyScopeR = reqStr(data, 'historyScope')
  if (!historyScopeR.ok || historyScopeR.value === undefined) { return err<StarMapStatsSummary>(`StarMapStatsSummary.historyScope: ${historyScopeR.error ?? 'missing or wrong type'}`) }
  const historyScope: string = historyScopeR.value
  const humanOperationsR = reqNum(data, 'humanOperations')
  if (!humanOperationsR.ok || humanOperationsR.value === undefined) { return err<StarMapStatsSummary>(`StarMapStatsSummary.humanOperations: ${humanOperationsR.error ?? 'missing or wrong type'}`) }
  const humanOperations: number = humanOperationsR.value
  const insertedCharsR = reqNum(data, 'insertedChars')
  if (!insertedCharsR.ok || insertedCharsR.value === undefined) { return err<StarMapStatsSummary>(`StarMapStatsSummary.insertedChars: ${insertedCharsR.error ?? 'missing or wrong type'}`) }
  const insertedChars: number = insertedCharsR.value
  const modifiedCharsR = reqNum(data, 'modifiedChars')
  if (!modifiedCharsR.ok || modifiedCharsR.value === undefined) { return err<StarMapStatsSummary>(`StarMapStatsSummary.modifiedChars: ${modifiedCharsR.error ?? 'missing or wrong type'}`) }
  const modifiedChars: number = modifiedCharsR.value
  const projectIdR = nullStr(data, 'projectId')
  if (!projectIdR.ok) { return err<StarMapStatsSummary>(`StarMapStatsSummary.projectId: ${projectIdR.error ?? 'invalid'}`) }
  const projectId: string | null = projectIdR.value ?? null
  const rangeR = reqObj(data, 'range')
  if (!rangeR.ok || rangeR.value === undefined) { return err<StarMapStatsSummary>(`StarMapStatsSummary.range: ${rangeR.error ?? 'missing object'}`) }
  const rangeDecoded = decodeDateRange(rangeR.value)
  if (!rangeDecoded.ok || rangeDecoded.value === undefined) { return err<StarMapStatsSummary>(`StarMapStatsSummary.range: ${rangeDecoded.error ?? 'decode failed'}`) }
  const range: DateRange = rangeDecoded.value
  const starmapsR = reqArray(data, 'starmaps')
  if (!starmapsR.ok) { return err<StarMapStatsSummary>(`StarMapStatsSummary.starmaps: ${starmapsR.error ?? 'invalid'}`) }
  const starmapsSrc: Object[] = starmapsR.value ?? []
  const starmaps: StarMapStatsRecord[] = []
  {
    for (let i = 0; i < starmapsSrc.length; i++) {
      const item: Object = starmapsSrc[i]
      const itemR = decodeStarMapStatsRecord(item)
      if (!itemR.ok || itemR.value === undefined) { return err<StarMapStatsSummary>(`StarMapStatsSummary.starmaps: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      starmaps.push(itemR.value)
    }
  }
  const totalOperationsR = reqNum(data, 'totalOperations')
  if (!totalOperationsR.ok || totalOperationsR.value === undefined) { return err<StarMapStatsSummary>(`StarMapStatsSummary.totalOperations: ${totalOperationsR.error ?? 'missing or wrong type'}`) }
  const totalOperations: number = totalOperationsR.value
  const totalRecordsR = reqNum(data, 'totalRecords')
  if (!totalRecordsR.ok || totalRecordsR.value === undefined) { return err<StarMapStatsSummary>(`StarMapStatsSummary.totalRecords: ${totalRecordsR.error ?? 'missing or wrong type'}`) }
  const totalRecords: number = totalRecordsR.value
  const value: StarMapStatsSummary = { activeSeconds: activeSeconds, aiOperations: aiOperations, currentChars: currentChars, deletedChars: deletedChars, historyScope: historyScope, humanOperations: humanOperations, insertedChars: insertedChars, modifiedChars: modifiedChars, projectId: projectId, range: range, starmaps: starmaps, totalOperations: totalOperations, totalRecords: totalRecords }
  return ok<StarMapStatsSummary>(value)
}

export function decodeStarMapTargetDetail(data: Object): DecodeResult<StarMapTargetDetail> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapTargetDetail>('StarMapTargetDetail: expected object')
  }
  const anchorIdR = nullStr(data, 'anchorId')
  if (!anchorIdR.ok) { return err<StarMapTargetDetail>(`StarMapTargetDetail.anchorId: ${anchorIdR.error ?? 'invalid'}`) }
  const anchorId: string | null = anchorIdR.value ?? null
  const chapterIdR = nullStr(data, 'chapterId')
  if (!chapterIdR.ok) { return err<StarMapTargetDetail>(`StarMapTargetDetail.chapterId: ${chapterIdR.error ?? 'invalid'}`) }
  const chapterId: string | null = chapterIdR.value ?? null
  const entityIdR = nullStr(data, 'entityId')
  if (!entityIdR.ok) { return err<StarMapTargetDetail>(`StarMapTargetDetail.entityId: ${entityIdR.error ?? 'invalid'}`) }
  const entityId: string | null = entityIdR.value ?? null
  const entityTypeR = nullStr(data, 'entityType')
  if (!entityTypeR.ok) { return err<StarMapTargetDetail>(`StarMapTargetDetail.entityType: ${entityTypeR.error ?? 'invalid'}`) }
  const entityType: string | null = entityTypeR.value ?? null
  const nodeIdR = nullStr(data, 'nodeId')
  if (!nodeIdR.ok) { return err<StarMapTargetDetail>(`StarMapTargetDetail.nodeId: ${nodeIdR.error ?? 'invalid'}`) }
  const nodeId: string | null = nodeIdR.value ?? null
  const projectIdR = nullStr(data, 'projectId')
  if (!projectIdR.ok) { return err<StarMapTargetDetail>(`StarMapTargetDetail.projectId: ${projectIdR.error ?? 'invalid'}`) }
  const projectId: string | null = projectIdR.value ?? null
  const rangeEndR = nullNum(data, 'rangeEnd')
  if (!rangeEndR.ok) { return err<StarMapTargetDetail>(`StarMapTargetDetail.rangeEnd: ${rangeEndR.error ?? 'invalid'}`) }
  const rangeEnd: number | null = rangeEndR.value ?? null
  const rangeStartR = nullNum(data, 'rangeStart')
  if (!rangeStartR.ok) { return err<StarMapTargetDetail>(`StarMapTargetDetail.rangeStart: ${rangeStartR.error ?? 'invalid'}`) }
  const rangeStart: number | null = rangeStartR.value ?? null
  const typeR = reqStr(data, 'type')
  if (!typeR.ok || typeR.value === undefined) { return err<StarMapTargetDetail>(`StarMapTargetDetail.type: ${typeR.error ?? 'missing or wrong type'}`) }
  const type: string = typeR.value
  const volumeIdR = nullStr(data, 'volumeId')
  if (!volumeIdR.ok) { return err<StarMapTargetDetail>(`StarMapTargetDetail.volumeId: ${volumeIdR.error ?? 'invalid'}`) }
  const volumeId: string | null = volumeIdR.value ?? null
  const value: StarMapTargetDetail = { anchorId: anchorId, chapterId: chapterId, entityId: entityId, entityType: entityType, nodeId: nodeId, projectId: projectId, rangeEnd: rangeEnd, rangeStart: rangeStart, type: type, volumeId: volumeId }
  return ok<StarMapTargetDetail>(value)
}

export function decodeStarMapTargetPath(data: Object): DecodeResult<StarMapTargetPath> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapTargetPath>('StarMapTargetPath: expected object')
  }
  const segmentsR = reqArray(data, 'segments')
  if (!segmentsR.ok) { return err<StarMapTargetPath>(`StarMapTargetPath.segments: ${segmentsR.error ?? 'invalid'}`) }
  const segmentsSrc: Object[] = segmentsR.value ?? []
  const segments: StarMapPathSegment[] = []
  {
    for (let i = 0; i < segmentsSrc.length; i++) {
      const item: Object = segmentsSrc[i]
      const itemR = decodeStarMapPathSegment(item)
      if (!itemR.ok || itemR.value === undefined) { return err<StarMapTargetPath>(`StarMapTargetPath.segments: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      segments.push(itemR.value)
    }
  }
  const starmapIdR = reqStr(data, 'starmapId')
  if (!starmapIdR.ok || starmapIdR.value === undefined) { return err<StarMapTargetPath>(`StarMapTargetPath.starmapId: ${starmapIdR.error ?? 'missing or wrong type'}`) }
  const starmapId: string = starmapIdR.value
  const targetR = reqObj(data, 'target')
  if (!targetR.ok || targetR.value === undefined) { return err<StarMapTargetPath>(`StarMapTargetPath.target: ${targetR.error ?? 'missing object'}`) }
  const targetDecoded = decodeStarMapTargetDetail(targetR.value)
  if (!targetDecoded.ok || targetDecoded.value === undefined) { return err<StarMapTargetPath>(`StarMapTargetPath.target: ${targetDecoded.error ?? 'decode failed'}`) }
  const target: StarMapTargetDetail = targetDecoded.value
  const value: StarMapTargetPath = { segments: segments, starmapId: starmapId, target: target }
  return ok<StarMapTargetPath>(value)
}

export function decodeSyncCapability(data: Object): DecodeResult<SyncCapability> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<SyncCapability>('SyncCapability: expected object')
  }
  const blockMessageKeyR = nullStr(data, 'blockMessageKey')
  if (!blockMessageKeyR.ok) { return err<SyncCapability>(`SyncCapability.blockMessageKey: ${blockMessageKeyR.error ?? 'invalid'}`) }
  const blockMessageKey: string | null = blockMessageKeyR.value ?? null
  const blockReasonCodeR = nullStr(data, 'blockReasonCode')
  if (!blockReasonCodeR.ok) { return err<SyncCapability>(`SyncCapability.blockReasonCode: ${blockReasonCodeR.error ?? 'invalid'}`) }
  const blockReasonCode: string | null = blockReasonCodeR.value ?? null
  const canRunR = reqBool(data, 'canRun')
  if (!canRunR.ok || canRunR.value === undefined) { return err<SyncCapability>(`SyncCapability.canRun: ${canRunR.error ?? 'missing or wrong type'}`) }
  const canRun: boolean = canRunR.value
  const messageArgs: Record<string, string> = (data as Record<string, Object>)['messageArgs'] as Object as Record<string, string>
  const value: SyncCapability = { blockMessageKey: blockMessageKey, blockReasonCode: blockReasonCode, canRun: canRun, messageArgs: messageArgs }
  return ok<SyncCapability>(value)
}

export function decodeSyncConfig(data: Object): DecodeResult<SyncConfig> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<SyncConfig>('SyncConfig: expected object')
  }
  const activeProviderR = reqStr(data, 'activeProvider')
  if (!activeProviderR.ok || activeProviderR.value === undefined) { return err<SyncConfig>(`SyncConfig.activeProvider: ${activeProviderR.error ?? 'missing or wrong type'}`) }
  const activeProvider: string = activeProviderR.value
  const autoSyncR = reqBool(data, 'autoSync')
  if (!autoSyncR.ok || autoSyncR.value === undefined) { return err<SyncConfig>(`SyncConfig.autoSync: ${autoSyncR.error ?? 'missing or wrong type'}`) }
  const autoSync: boolean = autoSyncR.value
  const enabledR = reqBool(data, 'enabled')
  if (!enabledR.ok || enabledR.value === undefined) { return err<SyncConfig>(`SyncConfig.enabled: ${enabledR.error ?? 'missing or wrong type'}`) }
  const enabled: boolean = enabledR.value
  const hasNetworkPermissionR = reqBool(data, 'hasNetworkPermission')
  if (!hasNetworkPermissionR.ok || hasNetworkPermissionR.value === undefined) { return err<SyncConfig>(`SyncConfig.hasNetworkPermission: ${hasNetworkPermissionR.error ?? 'missing or wrong type'}`) }
  const hasNetworkPermission: boolean = hasNetworkPermissionR.value
  const hasNetworkStatePermissionR = reqBool(data, 'hasNetworkStatePermission')
  if (!hasNetworkStatePermissionR.ok || hasNetworkStatePermissionR.value === undefined) { return err<SyncConfig>(`SyncConfig.hasNetworkStatePermission: ${hasNetworkStatePermissionR.error ?? 'missing or wrong type'}`) }
  const hasNetworkStatePermission: boolean = hasNetworkStatePermissionR.value
  const providerConfigR = nullObj(data, 'providerConfig')
  if (!providerConfigR.ok) { return err<SyncConfig>(`SyncConfig.providerConfig: ${providerConfigR.error ?? 'invalid'}`) }
  let providerConfig: ProviderConfig | null = null
  if (providerConfigR.value !== null) {
    const providerConfigDecoded = decodeProviderConfig(providerConfigR.value)
    if (!providerConfigDecoded.ok || providerConfigDecoded.value === undefined) { return err<SyncConfig>(`SyncConfig.providerConfig: ${providerConfigDecoded.error ?? 'decode failed'}`) }
    providerConfig = providerConfigDecoded.value
  }
  const syncIntervalSecondsR = reqNum(data, 'syncIntervalSeconds')
  if (!syncIntervalSecondsR.ok || syncIntervalSecondsR.value === undefined) { return err<SyncConfig>(`SyncConfig.syncIntervalSeconds: ${syncIntervalSecondsR.error ?? 'missing or wrong type'}`) }
  const syncIntervalSeconds: number = syncIntervalSecondsR.value
  const value: SyncConfig = { activeProvider: activeProvider, autoSync: autoSync, enabled: enabled, hasNetworkPermission: hasNetworkPermission, hasNetworkStatePermission: hasNetworkStatePermission, providerConfig: providerConfig, syncIntervalSeconds: syncIntervalSeconds }
  return ok<SyncConfig>(value)
}

export function decodeSyncConflict(data: Object): DecodeResult<SyncConflict> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<SyncConflict>('SyncConflict: expected object')
  }
  const baseHashR = reqStr(data, 'baseHash')
  if (!baseHashR.ok || baseHashR.value === undefined) { return err<SyncConflict>(`SyncConflict.baseHash: ${baseHashR.error ?? 'missing or wrong type'}`) }
  const baseHash: string = baseHashR.value
  const createdAtR = reqNum(data, 'createdAt')
  if (!createdAtR.ok || createdAtR.value === undefined) { return err<SyncConflict>(`SyncConflict.createdAt: ${createdAtR.error ?? 'missing or wrong type'}`) }
  const createdAt: number = createdAtR.value
  const descriptionR = reqStr(data, 'description')
  if (!descriptionR.ok || descriptionR.value === undefined) { return err<SyncConflict>(`SyncConflict.description: ${descriptionR.error ?? 'missing or wrong type'}`) }
  const description: string = descriptionR.value
  const kindR = reqStr(data, 'kind')
  if (!kindR.ok || kindR.value === undefined) { return err<SyncConflict>(`SyncConflict.kind: ${kindR.error ?? 'missing or wrong type'}`) }
  const kind: string = kindR.value
  const localHashR = reqStr(data, 'localHash')
  if (!localHashR.ok || localHashR.value === undefined) { return err<SyncConflict>(`SyncConflict.localHash: ${localHashR.error ?? 'missing or wrong type'}`) }
  const localHash: string = localHashR.value
  const localPathR = reqStr(data, 'localPath')
  if (!localPathR.ok || localPathR.value === undefined) { return err<SyncConflict>(`SyncConflict.localPath: ${localPathR.error ?? 'missing or wrong type'}`) }
  const localPath: string = localPathR.value
  const remoteHashR = reqStr(data, 'remoteHash')
  if (!remoteHashR.ok || remoteHashR.value === undefined) { return err<SyncConflict>(`SyncConflict.remoteHash: ${remoteHashR.error ?? 'missing or wrong type'}`) }
  const remoteHash: string = remoteHashR.value
  const remotePathR = reqStr(data, 'remotePath')
  if (!remotePathR.ok || remotePathR.value === undefined) { return err<SyncConflict>(`SyncConflict.remotePath: ${remotePathR.error ?? 'missing or wrong type'}`) }
  const remotePath: string = remotePathR.value
  const remoteSnapshotPathR = nullStr(data, 'remoteSnapshotPath')
  if (!remoteSnapshotPathR.ok) { return err<SyncConflict>(`SyncConflict.remoteSnapshotPath: ${remoteSnapshotPathR.error ?? 'invalid'}`) }
  const remoteSnapshotPath: string | null = remoteSnapshotPathR.value ?? null
  const value: SyncConflict = { baseHash: baseHash, createdAt: createdAt, description: description, kind: kind, localHash: localHash, localPath: localPath, remoteHash: remoteHash, remotePath: remotePath, remoteSnapshotPath: remoteSnapshotPath }
  return ok<SyncConflict>(value)
}

export function decodeSyncConflictPreview(data: Object): DecodeResult<SyncConflictPreview> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<SyncConflictPreview>('SyncConflictPreview: expected object')
  }
  const conflictRevisionR = reqStr(data, 'conflictRevision')
  if (!conflictRevisionR.ok || conflictRevisionR.value === undefined) { return err<SyncConflictPreview>(`SyncConflictPreview.conflictRevision: ${conflictRevisionR.error ?? 'missing or wrong type'}`) }
  const conflictRevision: string = conflictRevisionR.value
  const createdAtR = reqNum(data, 'createdAt')
  if (!createdAtR.ok || createdAtR.value === undefined) { return err<SyncConflictPreview>(`SyncConflictPreview.createdAt: ${createdAtR.error ?? 'missing or wrong type'}`) }
  const createdAt: number = createdAtR.value
  const kindR = reqStr(data, 'kind')
  if (!kindR.ok || kindR.value === undefined) { return err<SyncConflictPreview>(`SyncConflictPreview.kind: ${kindR.error ?? 'missing or wrong type'}`) }
  const kind: string = kindR.value
  const localContentR = reqStr(data, 'localContent')
  if (!localContentR.ok || localContentR.value === undefined) { return err<SyncConflictPreview>(`SyncConflictPreview.localContent: ${localContentR.error ?? 'missing or wrong type'}`) }
  const localContent: string = localContentR.value
  const mergeTokenR = nullStr(data, 'mergeToken')
  if (!mergeTokenR.ok) { return err<SyncConflictPreview>(`SyncConflictPreview.mergeToken: ${mergeTokenR.error ?? 'invalid'}`) }
  const mergeToken: string | null = mergeTokenR.value ?? null
  const pathR = reqStr(data, 'path')
  if (!pathR.ok || pathR.value === undefined) { return err<SyncConflictPreview>(`SyncConflictPreview.path: ${pathR.error ?? 'missing or wrong type'}`) }
  const path: string = pathR.value
  const remoteContentR = nullStr(data, 'remoteContent')
  if (!remoteContentR.ok) { return err<SyncConflictPreview>(`SyncConflictPreview.remoteContent: ${remoteContentR.error ?? 'invalid'}`) }
  const remoteContent: string | null = remoteContentR.value ?? null
  const remoteDeletedR = reqBool(data, 'remoteDeleted')
  if (!remoteDeletedR.ok || remoteDeletedR.value === undefined) { return err<SyncConflictPreview>(`SyncConflictPreview.remoteDeleted: ${remoteDeletedR.error ?? 'missing or wrong type'}`) }
  const remoteDeleted: boolean = remoteDeletedR.value
  const value: SyncConflictPreview = { conflictRevision: conflictRevision, createdAt: createdAt, kind: kind, localContent: localContent, mergeToken: mergeToken, path: path, remoteContent: remoteContent, remoteDeleted: remoteDeleted }
  return ok<SyncConflictPreview>(value)
}

export function decodeSyncCurrentTarget(data: Object): DecodeResult<SyncCurrentTarget> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<SyncCurrentTarget>('SyncCurrentTarget: expected object')
  }
  const phaseR = nullStr(data, 'phase')
  if (!phaseR.ok) { return err<SyncCurrentTarget>(`SyncCurrentTarget.phase: ${phaseR.error ?? 'invalid'}`) }
  const phase: string | null = phaseR.value ?? null
  const projectIdR = nullStr(data, 'projectId')
  if (!projectIdR.ok) { return err<SyncCurrentTarget>(`SyncCurrentTarget.projectId: ${projectIdR.error ?? 'invalid'}`) }
  const projectId: string | null = projectIdR.value ?? null
  const targetRemotePrefixR = nullStr(data, 'targetRemotePrefix')
  if (!targetRemotePrefixR.ok) { return err<SyncCurrentTarget>(`SyncCurrentTarget.targetRemotePrefix: ${targetRemotePrefixR.error ?? 'invalid'}`) }
  const targetRemotePrefix: string | null = targetRemotePrefixR.value ?? null
  const value: SyncCurrentTarget = { phase: phase, projectId: projectId, targetRemotePrefix: targetRemotePrefix }
  return ok<SyncCurrentTarget>(value)
}

export function decodeSyncDiagnosticsResult(data: Object): DecodeResult<SyncDiagnosticsResult> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<SyncDiagnosticsResult>('SyncDiagnosticsResult: expected object')
  }
  const authOkR = reqBool(data, 'authOk')
  if (!authOkR.ok || authOkR.value === undefined) { return err<SyncDiagnosticsResult>(`SyncDiagnosticsResult.authOk: ${authOkR.error ?? 'missing or wrong type'}`) }
  const authOk: boolean = authOkR.value
  const authStatusR = reqStr(data, 'authStatus')
  if (!authStatusR.ok || authStatusR.value === undefined) { return err<SyncDiagnosticsResult>(`SyncDiagnosticsResult.authStatus: ${authStatusR.error ?? 'missing or wrong type'}`) }
  const authStatus: string = authStatusR.value
  const errorCategoryR = reqStr(data, 'errorCategory')
  if (!errorCategoryR.ok || errorCategoryR.value === undefined) { return err<SyncDiagnosticsResult>(`SyncDiagnosticsResult.errorCategory: ${errorCategoryR.error ?? 'missing or wrong type'}`) }
  const errorCategory: string = errorCategoryR.value
  const hasNetworkPermissionR = reqBool(data, 'hasNetworkPermission')
  if (!hasNetworkPermissionR.ok || hasNetworkPermissionR.value === undefined) { return err<SyncDiagnosticsResult>(`SyncDiagnosticsResult.hasNetworkPermission: ${hasNetworkPermissionR.error ?? 'missing or wrong type'}`) }
  const hasNetworkPermission: boolean = hasNetworkPermissionR.value
  const hasNetworkStatePermissionR = reqBool(data, 'hasNetworkStatePermission')
  if (!hasNetworkStatePermissionR.ok || hasNetworkStatePermissionR.value === undefined) { return err<SyncDiagnosticsResult>(`SyncDiagnosticsResult.hasNetworkStatePermission: ${hasNetworkStatePermissionR.error ?? 'missing or wrong type'}`) }
  const hasNetworkStatePermission: boolean = hasNetworkStatePermissionR.value
  const networkOkR = reqBool(data, 'networkOk')
  if (!networkOkR.ok || networkOkR.value === undefined) { return err<SyncDiagnosticsResult>(`SyncDiagnosticsResult.networkOk: ${networkOkR.error ?? 'missing or wrong type'}`) }
  const networkOk: boolean = networkOkR.value
  const networkStateR = reqStr(data, 'networkState')
  if (!networkStateR.ok || networkStateR.value === undefined) { return err<SyncDiagnosticsResult>(`SyncDiagnosticsResult.networkState: ${networkStateR.error ?? 'missing or wrong type'}`) }
  const networkState: string = networkStateR.value
  const networkStatusR = reqStr(data, 'networkStatus')
  if (!networkStatusR.ok || networkStatusR.value === undefined) { return err<SyncDiagnosticsResult>(`SyncDiagnosticsResult.networkStatus: ${networkStatusR.error ?? 'missing or wrong type'}`) }
  const networkStatus: string = networkStatusR.value
  const providerDetailsR = nullStr(data, 'providerDetails')
  if (!providerDetailsR.ok) { return err<SyncDiagnosticsResult>(`SyncDiagnosticsResult.providerDetails: ${providerDetailsR.error ?? 'invalid'}`) }
  const providerDetails: string | null = providerDetailsR.value ?? null
  const providerTypeR = reqStr(data, 'providerType')
  if (!providerTypeR.ok || providerTypeR.value === undefined) { return err<SyncDiagnosticsResult>(`SyncDiagnosticsResult.providerType: ${providerTypeR.error ?? 'missing or wrong type'}`) }
  const providerType: string = providerTypeR.value
  const rawErrorR = nullStr(data, 'rawError')
  if (!rawErrorR.ok) { return err<SyncDiagnosticsResult>(`SyncDiagnosticsResult.rawError: ${rawErrorR.error ?? 'invalid'}`) }
  const rawError: string | null = rawErrorR.value ?? null
  const remoteOkR = reqBool(data, 'remoteOk')
  if (!remoteOkR.ok || remoteOkR.value === undefined) { return err<SyncDiagnosticsResult>(`SyncDiagnosticsResult.remoteOk: ${remoteOkR.error ?? 'missing or wrong type'}`) }
  const remoteOk: boolean = remoteOkR.value
  const successR = reqBool(data, 'success')
  if (!successR.ok || successR.value === undefined) { return err<SyncDiagnosticsResult>(`SyncDiagnosticsResult.success: ${successR.error ?? 'missing or wrong type'}`) }
  const success: boolean = successR.value
  const value: SyncDiagnosticsResult = { authOk: authOk, authStatus: authStatus, errorCategory: errorCategory, hasNetworkPermission: hasNetworkPermission, hasNetworkStatePermission: hasNetworkStatePermission, networkOk: networkOk, networkState: networkState, networkStatus: networkStatus, providerDetails: providerDetails, providerType: providerType, rawError: rawError, remoteOk: remoteOk, success: success }
  return ok<SyncDiagnosticsResult>(value)
}

export function decodeSyncOperationCounts(data: Object): DecodeResult<SyncOperationCounts> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<SyncOperationCounts>('SyncOperationCounts: expected object')
  }
  const conflictCountR = reqNum(data, 'conflictCount')
  if (!conflictCountR.ok || conflictCountR.value === undefined) { return err<SyncOperationCounts>(`SyncOperationCounts.conflictCount: ${conflictCountR.error ?? 'missing or wrong type'}`) }
  const conflictCount: number = conflictCountR.value
  const conflictsR = reqNum(data, 'conflicts')
  if (!conflictsR.ok || conflictsR.value === undefined) { return err<SyncOperationCounts>(`SyncOperationCounts.conflicts: ${conflictsR.error ?? 'missing or wrong type'}`) }
  const conflicts: number = conflictsR.value
  const downloadedR = reqNum(data, 'downloaded')
  if (!downloadedR.ok || downloadedR.value === undefined) { return err<SyncOperationCounts>(`SyncOperationCounts.downloaded: ${downloadedR.error ?? 'missing or wrong type'}`) }
  const downloaded: number = downloadedR.value
  const ignoredR = reqNum(data, 'ignored')
  if (!ignoredR.ok || ignoredR.value === undefined) { return err<SyncOperationCounts>(`SyncOperationCounts.ignored: ${ignoredR.error ?? 'missing or wrong type'}`) }
  const ignored: number = ignoredR.value
  const localDeletedR = reqNum(data, 'localDeleted')
  if (!localDeletedR.ok || localDeletedR.value === undefined) { return err<SyncOperationCounts>(`SyncOperationCounts.localDeleted: ${localDeletedR.error ?? 'missing or wrong type'}`) }
  const localDeleted: number = localDeletedR.value
  const overwrittenR = reqNum(data, 'overwritten')
  if (!overwrittenR.ok || overwrittenR.value === undefined) { return err<SyncOperationCounts>(`SyncOperationCounts.overwritten: ${overwrittenR.error ?? 'missing or wrong type'}`) }
  const overwritten: number = overwrittenR.value
  const remoteDeletedR = reqNum(data, 'remoteDeleted')
  if (!remoteDeletedR.ok || remoteDeletedR.value === undefined) { return err<SyncOperationCounts>(`SyncOperationCounts.remoteDeleted: ${remoteDeletedR.error ?? 'missing or wrong type'}`) }
  const remoteDeleted: number = remoteDeletedR.value
  const uploadedR = reqNum(data, 'uploaded')
  if (!uploadedR.ok || uploadedR.value === undefined) { return err<SyncOperationCounts>(`SyncOperationCounts.uploaded: ${uploadedR.error ?? 'missing or wrong type'}`) }
  const uploaded: number = uploadedR.value
  const value: SyncOperationCounts = { conflictCount: conflictCount, conflicts: conflicts, downloaded: downloaded, ignored: ignored, localDeleted: localDeleted, overwritten: overwritten, remoteDeleted: remoteDeleted, uploaded: uploaded }
  return ok<SyncOperationCounts>(value)
}

export function decodeSyncOperationState(data: Object): DecodeResult<SyncOperationState> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<SyncOperationState>('SyncOperationState: expected object')
  }
  const countsR = reqObj(data, 'counts')
  if (!countsR.ok || countsR.value === undefined) { return err<SyncOperationState>(`SyncOperationState.counts: ${countsR.error ?? 'missing object'}`) }
  const countsDecoded = decodeSyncOperationCounts(countsR.value)
  if (!countsDecoded.ok || countsDecoded.value === undefined) { return err<SyncOperationState>(`SyncOperationState.counts: ${countsDecoded.error ?? 'decode failed'}`) }
  const counts: SyncOperationCounts = countsDecoded.value
  const currentTargetR = nullObj(data, 'currentTarget')
  if (!currentTargetR.ok) { return err<SyncOperationState>(`SyncOperationState.currentTarget: ${currentTargetR.error ?? 'invalid'}`) }
  let currentTarget: SyncCurrentTarget | null = null
  if (currentTargetR.value !== null) {
    const currentTargetDecoded = decodeSyncCurrentTarget(currentTargetR.value)
    if (!currentTargetDecoded.ok || currentTargetDecoded.value === undefined) { return err<SyncOperationState>(`SyncOperationState.currentTarget: ${currentTargetDecoded.error ?? 'decode failed'}`) }
    currentTarget = currentTargetDecoded.value
  }
  const finishedTargetsR = reqNum(data, 'finishedTargets')
  if (!finishedTargetsR.ok || finishedTargetsR.value === undefined) { return err<SyncOperationState>(`SyncOperationState.finishedTargets: ${finishedTargetsR.error ?? 'missing or wrong type'}`) }
  const finishedTargets: number = finishedTargetsR.value
  const localContentChangedR = reqBool(data, 'localContentChanged')
  if (!localContentChangedR.ok || localContentChangedR.value === undefined) { return err<SyncOperationState>(`SyncOperationState.localContentChanged: ${localContentChangedR.error ?? 'missing or wrong type'}`) }
  const localContentChanged: boolean = localContentChangedR.value
  const operationIdR = reqStr(data, 'operationId')
  if (!operationIdR.ok || operationIdR.value === undefined) { return err<SyncOperationState>(`SyncOperationState.operationId: ${operationIdR.error ?? 'missing or wrong type'}`) }
  const operationId: string = operationIdR.value
  const operationKindR = reqStr(data, 'operationKind')
  if (!operationKindR.ok || operationKindR.value === undefined) { return err<SyncOperationState>(`SyncOperationState.operationKind: ${operationKindR.error ?? 'missing or wrong type'}`) }
  const operationKind: string = operationKindR.value
  const phaseKeyR = nullStr(data, 'phaseKey')
  if (!phaseKeyR.ok) { return err<SyncOperationState>(`SyncOperationState.phaseKey: ${phaseKeyR.error ?? 'invalid'}`) }
  const phaseKey: string | null = phaseKeyR.value ?? null
  const rawErrorR = nullStr(data, 'rawError')
  if (!rawErrorR.ok) { return err<SyncOperationState>(`SyncOperationState.rawError: ${rawErrorR.error ?? 'invalid'}`) }
  const rawError: string | null = rawErrorR.value ?? null
  const statusCodeR = reqStr(data, 'statusCode')
  if (!statusCodeR.ok || statusCodeR.value === undefined) { return err<SyncOperationState>(`SyncOperationState.statusCode: ${statusCodeR.error ?? 'missing or wrong type'}`) }
  const statusCode: string = statusCodeR.value
  const summaryArgs: Record<string, string> = (data as Record<string, Object>)['summaryArgs'] as Object as Record<string, string>
  const summaryKeyR = nullStr(data, 'summaryKey')
  if (!summaryKeyR.ok) { return err<SyncOperationState>(`SyncOperationState.summaryKey: ${summaryKeyR.error ?? 'invalid'}`) }
  const summaryKey: string | null = summaryKeyR.value ?? null
  const totalTargetsR = reqNum(data, 'totalTargets')
  if (!totalTargetsR.ok || totalTargetsR.value === undefined) { return err<SyncOperationState>(`SyncOperationState.totalTargets: ${totalTargetsR.error ?? 'missing or wrong type'}`) }
  const totalTargets: number = totalTargetsR.value
  const value: SyncOperationState = { counts: counts, currentTarget: currentTarget, finishedTargets: finishedTargets, localContentChanged: localContentChanged, operationId: operationId, operationKind: operationKind, phaseKey: phaseKey, rawError: rawError, statusCode: statusCode, summaryArgs: summaryArgs, summaryKey: summaryKey, totalTargets: totalTargets }
  return ok<SyncOperationState>(value)
}

export function decodeSyncPlan(data: Object): DecodeResult<SyncPlan> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<SyncPlan>('SyncPlan: expected object')
  }
  const conflictsR = reqArray(data, 'conflicts')
  if (!conflictsR.ok) { return err<SyncPlan>(`SyncPlan.conflicts: ${conflictsR.error ?? 'invalid'}`) }
  const conflictsSrc: Object[] = conflictsR.value ?? []
  const conflicts: string[] = []
  {
    for (let i = 0; i < conflictsSrc.length; i++) {
      const item: Object = conflictsSrc[i]
      if (typeof item !== 'string') { return err<SyncPlan>(`SyncPlan.conflicts: item ${i} is not string`) }
      conflicts.push(item as string)
    }
  }
  const filesToDeleteLocalR = reqArray(data, 'filesToDeleteLocal')
  if (!filesToDeleteLocalR.ok) { return err<SyncPlan>(`SyncPlan.filesToDeleteLocal: ${filesToDeleteLocalR.error ?? 'invalid'}`) }
  const filesToDeleteLocalSrc: Object[] = filesToDeleteLocalR.value ?? []
  const filesToDeleteLocal: string[] = []
  {
    for (let i = 0; i < filesToDeleteLocalSrc.length; i++) {
      const item: Object = filesToDeleteLocalSrc[i]
      if (typeof item !== 'string') { return err<SyncPlan>(`SyncPlan.filesToDeleteLocal: item ${i} is not string`) }
      filesToDeleteLocal.push(item as string)
    }
  }
  const filesToDeleteRemoteR = reqArray(data, 'filesToDeleteRemote')
  if (!filesToDeleteRemoteR.ok) { return err<SyncPlan>(`SyncPlan.filesToDeleteRemote: ${filesToDeleteRemoteR.error ?? 'invalid'}`) }
  const filesToDeleteRemoteSrc: Object[] = filesToDeleteRemoteR.value ?? []
  const filesToDeleteRemote: string[] = []
  {
    for (let i = 0; i < filesToDeleteRemoteSrc.length; i++) {
      const item: Object = filesToDeleteRemoteSrc[i]
      if (typeof item !== 'string') { return err<SyncPlan>(`SyncPlan.filesToDeleteRemote: item ${i} is not string`) }
      filesToDeleteRemote.push(item as string)
    }
  }
  const filesToDownloadR = reqArray(data, 'filesToDownload')
  if (!filesToDownloadR.ok) { return err<SyncPlan>(`SyncPlan.filesToDownload: ${filesToDownloadR.error ?? 'invalid'}`) }
  const filesToDownloadSrc: Object[] = filesToDownloadR.value ?? []
  const filesToDownload: string[] = []
  {
    for (let i = 0; i < filesToDownloadSrc.length; i++) {
      const item: Object = filesToDownloadSrc[i]
      if (typeof item !== 'string') { return err<SyncPlan>(`SyncPlan.filesToDownload: item ${i} is not string`) }
      filesToDownload.push(item as string)
    }
  }
  const filesToUploadR = reqArray(data, 'filesToUpload')
  if (!filesToUploadR.ok) { return err<SyncPlan>(`SyncPlan.filesToUpload: ${filesToUploadR.error ?? 'invalid'}`) }
  const filesToUploadSrc: Object[] = filesToUploadR.value ?? []
  const filesToUpload: string[] = []
  {
    for (let i = 0; i < filesToUploadSrc.length; i++) {
      const item: Object = filesToUploadSrc[i]
      if (typeof item !== 'string') { return err<SyncPlan>(`SyncPlan.filesToUpload: item ${i} is not string`) }
      filesToUpload.push(item as string)
    }
  }
  const ignoredFilesR = reqArray(data, 'ignoredFiles')
  if (!ignoredFilesR.ok) { return err<SyncPlan>(`SyncPlan.ignoredFiles: ${ignoredFilesR.error ?? 'invalid'}`) }
  const ignoredFilesSrc: Object[] = ignoredFilesR.value ?? []
  const ignoredFiles: string[] = []
  {
    for (let i = 0; i < ignoredFilesSrc.length; i++) {
      const item: Object = ignoredFilesSrc[i]
      if (typeof item !== 'string') { return err<SyncPlan>(`SyncPlan.ignoredFiles: item ${i} is not string`) }
      ignoredFiles.push(item as string)
    }
  }
  const value: SyncPlan = { conflicts: conflicts, filesToDeleteLocal: filesToDeleteLocal, filesToDeleteRemote: filesToDeleteRemote, filesToDownload: filesToDownload, filesToUpload: filesToUpload, ignoredFiles: ignoredFiles }
  return ok<SyncPlan>(value)
}

export function decodeSyncResult(data: Object): DecodeResult<SyncResult> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<SyncResult>('SyncResult: expected object')
  }
  const conflictsR = reqArray(data, 'conflicts')
  if (!conflictsR.ok) { return err<SyncResult>(`SyncResult.conflicts: ${conflictsR.error ?? 'invalid'}`) }
  const conflictsSrc: Object[] = conflictsR.value ?? []
  const conflicts: SyncConflict[] = []
  {
    for (let i = 0; i < conflictsSrc.length; i++) {
      const item: Object = conflictsSrc[i]
      const itemR = decodeSyncConflict(item)
      if (!itemR.ok || itemR.value === undefined) { return err<SyncResult>(`SyncResult.conflicts: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      conflicts.push(itemR.value)
    }
  }
  const downloadedFilesR = reqArray(data, 'downloadedFiles')
  if (!downloadedFilesR.ok) { return err<SyncResult>(`SyncResult.downloadedFiles: ${downloadedFilesR.error ?? 'invalid'}`) }
  const downloadedFilesSrc: Object[] = downloadedFilesR.value ?? []
  const downloadedFiles: string[] = []
  {
    for (let i = 0; i < downloadedFilesSrc.length; i++) {
      const item: Object = downloadedFilesSrc[i]
      if (typeof item !== 'string') { return err<SyncResult>(`SyncResult.downloadedFiles: item ${i} is not string`) }
      downloadedFiles.push(item as string)
    }
  }
  const errorR = nullStr(data, 'error')
  if (!errorR.ok) { return err<SyncResult>(`SyncResult.error: ${errorR.error ?? 'invalid'}`) }
  const error: string | null = errorR.value ?? null
  const errorCategoryR = nullStr(data, 'errorCategory')
  if (!errorCategoryR.ok) { return err<SyncResult>(`SyncResult.errorCategory: ${errorCategoryR.error ?? 'invalid'}`) }
  const errorCategory: string | null = errorCategoryR.value ?? null
  const ignoredFilesR = reqArray(data, 'ignoredFiles')
  if (!ignoredFilesR.ok) { return err<SyncResult>(`SyncResult.ignoredFiles: ${ignoredFilesR.error ?? 'invalid'}`) }
  const ignoredFilesSrc: Object[] = ignoredFilesR.value ?? []
  const ignoredFiles: string[] = []
  {
    for (let i = 0; i < ignoredFilesSrc.length; i++) {
      const item: Object = ignoredFilesSrc[i]
      if (typeof item !== 'string') { return err<SyncResult>(`SyncResult.ignoredFiles: item ${i} is not string`) }
      ignoredFiles.push(item as string)
    }
  }
  const localDeletesR = reqArray(data, 'localDeletes')
  if (!localDeletesR.ok) { return err<SyncResult>(`SyncResult.localDeletes: ${localDeletesR.error ?? 'invalid'}`) }
  const localDeletesSrc: Object[] = localDeletesR.value ?? []
  const localDeletes: string[] = []
  {
    for (let i = 0; i < localDeletesSrc.length; i++) {
      const item: Object = localDeletesSrc[i]
      if (typeof item !== 'string') { return err<SyncResult>(`SyncResult.localDeletes: item ${i} is not string`) }
      localDeletes.push(item as string)
    }
  }
  const messageKeyR = nullStr(data, 'messageKey')
  if (!messageKeyR.ok) { return err<SyncResult>(`SyncResult.messageKey: ${messageKeyR.error ?? 'invalid'}`) }
  const messageKey: string | null = messageKeyR.value ?? null
  const overwrittenFilesR = reqArray(data, 'overwrittenFiles')
  if (!overwrittenFilesR.ok) { return err<SyncResult>(`SyncResult.overwrittenFiles: ${overwrittenFilesR.error ?? 'invalid'}`) }
  const overwrittenFilesSrc: Object[] = overwrittenFilesR.value ?? []
  const overwrittenFiles: string[] = []
  {
    for (let i = 0; i < overwrittenFilesSrc.length; i++) {
      const item: Object = overwrittenFilesSrc[i]
      if (typeof item !== 'string') { return err<SyncResult>(`SyncResult.overwrittenFiles: item ${i} is not string`) }
      overwrittenFiles.push(item as string)
    }
  }
  const remoteDeletesR = reqArray(data, 'remoteDeletes')
  if (!remoteDeletesR.ok) { return err<SyncResult>(`SyncResult.remoteDeletes: ${remoteDeletesR.error ?? 'invalid'}`) }
  const remoteDeletesSrc: Object[] = remoteDeletesR.value ?? []
  const remoteDeletes: string[] = []
  {
    for (let i = 0; i < remoteDeletesSrc.length; i++) {
      const item: Object = remoteDeletesSrc[i]
      if (typeof item !== 'string') { return err<SyncResult>(`SyncResult.remoteDeletes: item ${i} is not string`) }
      remoteDeletes.push(item as string)
    }
  }
  const searchIndexRebuildErrorR = nullStr(data, 'searchIndexRebuildError')
  if (!searchIndexRebuildErrorR.ok) { return err<SyncResult>(`SyncResult.searchIndexRebuildError: ${searchIndexRebuildErrorR.error ?? 'invalid'}`) }
  const searchIndexRebuildError: string | null = searchIndexRebuildErrorR.value ?? null
  const statusR = reqStr(data, 'status')
  if (!statusR.ok || statusR.value === undefined) { return err<SyncResult>(`SyncResult.status: ${statusR.error ?? 'missing or wrong type'}`) }
  const status: string = statusR.value
  const uploadedFilesR = reqArray(data, 'uploadedFiles')
  if (!uploadedFilesR.ok) { return err<SyncResult>(`SyncResult.uploadedFiles: ${uploadedFilesR.error ?? 'invalid'}`) }
  const uploadedFilesSrc: Object[] = uploadedFilesR.value ?? []
  const uploadedFiles: string[] = []
  {
    for (let i = 0; i < uploadedFilesSrc.length; i++) {
      const item: Object = uploadedFilesSrc[i]
      if (typeof item !== 'string') { return err<SyncResult>(`SyncResult.uploadedFiles: item ${i} is not string`) }
      uploadedFiles.push(item as string)
    }
  }
  const value: SyncResult = { conflicts: conflicts, downloadedFiles: downloadedFiles, error: error, errorCategory: errorCategory, ignoredFiles: ignoredFiles, localDeletes: localDeletes, messageKey: messageKey, overwrittenFiles: overwrittenFiles, remoteDeletes: remoteDeletes, searchIndexRebuildError: searchIndexRebuildError, status: status, uploadedFiles: uploadedFiles }
  return ok<SyncResult>(value)
}

export function decodeSyncSecrets(data: Object): DecodeResult<SyncSecrets> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<SyncSecrets>('SyncSecrets: expected object')
  }
  const providerSecretsR = nullObj(data, 'providerSecrets')
  if (!providerSecretsR.ok) { return err<SyncSecrets>(`SyncSecrets.providerSecrets: ${providerSecretsR.error ?? 'invalid'}`) }
  let providerSecrets: ProviderSecrets | null = null
  if (providerSecretsR.value !== null) {
    const providerSecretsDecoded = decodeProviderSecrets(providerSecretsR.value)
    if (!providerSecretsDecoded.ok || providerSecretsDecoded.value === undefined) { return err<SyncSecrets>(`SyncSecrets.providerSecrets: ${providerSecretsDecoded.error ?? 'decode failed'}`) }
    providerSecrets = providerSecretsDecoded.value
  }
  const value: SyncSecrets = { providerSecrets: providerSecrets }
  return ok<SyncSecrets>(value)
}

export function decodeSyncState(data: Object): DecodeResult<SyncState> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<SyncState>('SyncState: expected object')
  }
  const conflictsR = nullArray(data, 'conflicts')
  if (!conflictsR.ok) { return err<SyncState>(`SyncState.conflicts: ${conflictsR.error ?? 'invalid'}`) }
  let conflicts: SyncConflict[] | null = null
  if (conflictsR.value !== null && conflictsR.value !== undefined) {
    const conflictsSrc: Object[] = conflictsR.value as Object[]
    const conflictsItems: SyncConflict[] = []
    for (let i = 0; i < conflictsSrc.length; i++) {
      const item: Object = conflictsSrc[i]
      const itemR = decodeSyncConflict(item)
      if (!itemR.ok || itemR.value === undefined) { return err<SyncState>(`SyncState.conflicts: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      conflictsItems.push(itemR.value)
    }
    conflicts = conflictsItems
  }
  const lastErrorR = nullStr(data, 'lastError')
  if (!lastErrorR.ok) { return err<SyncState>(`SyncState.lastError: ${lastErrorR.error ?? 'invalid'}`) }
  const lastError: string | null = lastErrorR.value ?? null
  const lastSyncTimeR = nullNum(data, 'lastSyncTime')
  if (!lastSyncTimeR.ok) { return err<SyncState>(`SyncState.lastSyncTime: ${lastSyncTimeR.error ?? 'invalid'}`) }
  const lastSyncTime: number | null = lastSyncTimeR.value ?? null
  const statusR = reqStr(data, 'status')
  if (!statusR.ok || statusR.value === undefined) { return err<SyncState>(`SyncState.status: ${statusR.error ?? 'missing or wrong type'}`) }
  const status: string = statusR.value
  const value: SyncState = { conflicts: conflicts, lastError: lastError, lastSyncTime: lastSyncTime, status: status }
  return ok<SyncState>(value)
}

export function decodeSyncableSettings(data: Object): DecodeResult<SyncableSettings> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<SyncableSettings>('SyncableSettings: expected object')
  }
  const fontSizeR = reqNum(data, 'fontSize')
  if (!fontSizeR.ok || fontSizeR.value === undefined) { return err<SyncableSettings>(`SyncableSettings.fontSize: ${fontSizeR.error ?? 'missing or wrong type'}`) }
  const fontSize: number = fontSizeR.value
  const themeModeR = reqStr(data, 'themeMode')
  if (!themeModeR.ok || themeModeR.value === undefined) { return err<SyncableSettings>(`SyncableSettings.themeMode: ${themeModeR.error ?? 'missing or wrong type'}`) }
  const themeMode: string = themeModeR.value
  const value: SyncableSettings = { fontSize: fontSize, themeMode: themeMode }
  return ok<SyncableSettings>(value)
}

export function decodeThemeColorScheme(data: Object): DecodeResult<ThemeColorSchemeDto> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<ThemeColorSchemeDto>('ThemeColorSchemeDto: expected object')
  }
  const backgroundR = reqStr(data, 'background')
  if (!backgroundR.ok || backgroundR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.background: ${backgroundR.error ?? 'missing or wrong type'}`) }
  const background: string = backgroundR.value
  const errorR = reqStr(data, 'error')
  if (!errorR.ok || errorR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.error: ${errorR.error ?? 'missing or wrong type'}`) }
  const error: string = errorR.value
  const error_containerR = reqStr(data, 'error_container')
  if (!error_containerR.ok || error_containerR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.error_container: ${error_containerR.error ?? 'missing or wrong type'}`) }
  const error_container: string = error_containerR.value
  const inverse_on_surfaceR = reqStr(data, 'inverse_on_surface')
  if (!inverse_on_surfaceR.ok || inverse_on_surfaceR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.inverse_on_surface: ${inverse_on_surfaceR.error ?? 'missing or wrong type'}`) }
  const inverse_on_surface: string = inverse_on_surfaceR.value
  const inverse_primaryR = reqStr(data, 'inverse_primary')
  if (!inverse_primaryR.ok || inverse_primaryR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.inverse_primary: ${inverse_primaryR.error ?? 'missing or wrong type'}`) }
  const inverse_primary: string = inverse_primaryR.value
  const inverse_surfaceR = reqStr(data, 'inverse_surface')
  if (!inverse_surfaceR.ok || inverse_surfaceR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.inverse_surface: ${inverse_surfaceR.error ?? 'missing or wrong type'}`) }
  const inverse_surface: string = inverse_surfaceR.value
  const on_backgroundR = reqStr(data, 'on_background')
  if (!on_backgroundR.ok || on_backgroundR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.on_background: ${on_backgroundR.error ?? 'missing or wrong type'}`) }
  const on_background: string = on_backgroundR.value
  const on_errorR = reqStr(data, 'on_error')
  if (!on_errorR.ok || on_errorR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.on_error: ${on_errorR.error ?? 'missing or wrong type'}`) }
  const on_error: string = on_errorR.value
  const on_error_containerR = reqStr(data, 'on_error_container')
  if (!on_error_containerR.ok || on_error_containerR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.on_error_container: ${on_error_containerR.error ?? 'missing or wrong type'}`) }
  const on_error_container: string = on_error_containerR.value
  const on_primaryR = reqStr(data, 'on_primary')
  if (!on_primaryR.ok || on_primaryR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.on_primary: ${on_primaryR.error ?? 'missing or wrong type'}`) }
  const on_primary: string = on_primaryR.value
  const on_primary_containerR = reqStr(data, 'on_primary_container')
  if (!on_primary_containerR.ok || on_primary_containerR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.on_primary_container: ${on_primary_containerR.error ?? 'missing or wrong type'}`) }
  const on_primary_container: string = on_primary_containerR.value
  const on_primary_fixedR = reqStr(data, 'on_primary_fixed')
  if (!on_primary_fixedR.ok || on_primary_fixedR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.on_primary_fixed: ${on_primary_fixedR.error ?? 'missing or wrong type'}`) }
  const on_primary_fixed: string = on_primary_fixedR.value
  const on_primary_fixed_variantR = reqStr(data, 'on_primary_fixed_variant')
  if (!on_primary_fixed_variantR.ok || on_primary_fixed_variantR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.on_primary_fixed_variant: ${on_primary_fixed_variantR.error ?? 'missing or wrong type'}`) }
  const on_primary_fixed_variant: string = on_primary_fixed_variantR.value
  const on_secondaryR = reqStr(data, 'on_secondary')
  if (!on_secondaryR.ok || on_secondaryR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.on_secondary: ${on_secondaryR.error ?? 'missing or wrong type'}`) }
  const on_secondary: string = on_secondaryR.value
  const on_secondary_containerR = reqStr(data, 'on_secondary_container')
  if (!on_secondary_containerR.ok || on_secondary_containerR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.on_secondary_container: ${on_secondary_containerR.error ?? 'missing or wrong type'}`) }
  const on_secondary_container: string = on_secondary_containerR.value
  const on_secondary_fixedR = reqStr(data, 'on_secondary_fixed')
  if (!on_secondary_fixedR.ok || on_secondary_fixedR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.on_secondary_fixed: ${on_secondary_fixedR.error ?? 'missing or wrong type'}`) }
  const on_secondary_fixed: string = on_secondary_fixedR.value
  const on_secondary_fixed_variantR = reqStr(data, 'on_secondary_fixed_variant')
  if (!on_secondary_fixed_variantR.ok || on_secondary_fixed_variantR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.on_secondary_fixed_variant: ${on_secondary_fixed_variantR.error ?? 'missing or wrong type'}`) }
  const on_secondary_fixed_variant: string = on_secondary_fixed_variantR.value
  const on_surfaceR = reqStr(data, 'on_surface')
  if (!on_surfaceR.ok || on_surfaceR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.on_surface: ${on_surfaceR.error ?? 'missing or wrong type'}`) }
  const on_surface: string = on_surfaceR.value
  const on_surface_variantR = reqStr(data, 'on_surface_variant')
  if (!on_surface_variantR.ok || on_surface_variantR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.on_surface_variant: ${on_surface_variantR.error ?? 'missing or wrong type'}`) }
  const on_surface_variant: string = on_surface_variantR.value
  const on_tertiaryR = reqStr(data, 'on_tertiary')
  if (!on_tertiaryR.ok || on_tertiaryR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.on_tertiary: ${on_tertiaryR.error ?? 'missing or wrong type'}`) }
  const on_tertiary: string = on_tertiaryR.value
  const on_tertiary_containerR = reqStr(data, 'on_tertiary_container')
  if (!on_tertiary_containerR.ok || on_tertiary_containerR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.on_tertiary_container: ${on_tertiary_containerR.error ?? 'missing or wrong type'}`) }
  const on_tertiary_container: string = on_tertiary_containerR.value
  const on_tertiary_fixedR = reqStr(data, 'on_tertiary_fixed')
  if (!on_tertiary_fixedR.ok || on_tertiary_fixedR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.on_tertiary_fixed: ${on_tertiary_fixedR.error ?? 'missing or wrong type'}`) }
  const on_tertiary_fixed: string = on_tertiary_fixedR.value
  const on_tertiary_fixed_variantR = reqStr(data, 'on_tertiary_fixed_variant')
  if (!on_tertiary_fixed_variantR.ok || on_tertiary_fixed_variantR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.on_tertiary_fixed_variant: ${on_tertiary_fixed_variantR.error ?? 'missing or wrong type'}`) }
  const on_tertiary_fixed_variant: string = on_tertiary_fixed_variantR.value
  const outlineR = reqStr(data, 'outline')
  if (!outlineR.ok || outlineR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.outline: ${outlineR.error ?? 'missing or wrong type'}`) }
  const outline: string = outlineR.value
  const outline_variantR = reqStr(data, 'outline_variant')
  if (!outline_variantR.ok || outline_variantR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.outline_variant: ${outline_variantR.error ?? 'missing or wrong type'}`) }
  const outline_variant: string = outline_variantR.value
  const primaryR = reqStr(data, 'primary')
  if (!primaryR.ok || primaryR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.primary: ${primaryR.error ?? 'missing or wrong type'}`) }
  const primary: string = primaryR.value
  const primary_containerR = reqStr(data, 'primary_container')
  if (!primary_containerR.ok || primary_containerR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.primary_container: ${primary_containerR.error ?? 'missing or wrong type'}`) }
  const primary_container: string = primary_containerR.value
  const primary_fixedR = reqStr(data, 'primary_fixed')
  if (!primary_fixedR.ok || primary_fixedR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.primary_fixed: ${primary_fixedR.error ?? 'missing or wrong type'}`) }
  const primary_fixed: string = primary_fixedR.value
  const primary_fixed_dimR = reqStr(data, 'primary_fixed_dim')
  if (!primary_fixed_dimR.ok || primary_fixed_dimR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.primary_fixed_dim: ${primary_fixed_dimR.error ?? 'missing or wrong type'}`) }
  const primary_fixed_dim: string = primary_fixed_dimR.value
  const scrimR = reqStr(data, 'scrim')
  if (!scrimR.ok || scrimR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.scrim: ${scrimR.error ?? 'missing or wrong type'}`) }
  const scrim: string = scrimR.value
  const secondaryR = reqStr(data, 'secondary')
  if (!secondaryR.ok || secondaryR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.secondary: ${secondaryR.error ?? 'missing or wrong type'}`) }
  const secondary: string = secondaryR.value
  const secondary_containerR = reqStr(data, 'secondary_container')
  if (!secondary_containerR.ok || secondary_containerR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.secondary_container: ${secondary_containerR.error ?? 'missing or wrong type'}`) }
  const secondary_container: string = secondary_containerR.value
  const secondary_fixedR = reqStr(data, 'secondary_fixed')
  if (!secondary_fixedR.ok || secondary_fixedR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.secondary_fixed: ${secondary_fixedR.error ?? 'missing or wrong type'}`) }
  const secondary_fixed: string = secondary_fixedR.value
  const secondary_fixed_dimR = reqStr(data, 'secondary_fixed_dim')
  if (!secondary_fixed_dimR.ok || secondary_fixed_dimR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.secondary_fixed_dim: ${secondary_fixed_dimR.error ?? 'missing or wrong type'}`) }
  const secondary_fixed_dim: string = secondary_fixed_dimR.value
  const surfaceR = reqStr(data, 'surface')
  if (!surfaceR.ok || surfaceR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.surface: ${surfaceR.error ?? 'missing or wrong type'}`) }
  const surface: string = surfaceR.value
  const surface_brightR = reqStr(data, 'surface_bright')
  if (!surface_brightR.ok || surface_brightR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.surface_bright: ${surface_brightR.error ?? 'missing or wrong type'}`) }
  const surface_bright: string = surface_brightR.value
  const surface_containerR = reqStr(data, 'surface_container')
  if (!surface_containerR.ok || surface_containerR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.surface_container: ${surface_containerR.error ?? 'missing or wrong type'}`) }
  const surface_container: string = surface_containerR.value
  const surface_container_highR = reqStr(data, 'surface_container_high')
  if (!surface_container_highR.ok || surface_container_highR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.surface_container_high: ${surface_container_highR.error ?? 'missing or wrong type'}`) }
  const surface_container_high: string = surface_container_highR.value
  const surface_container_highestR = reqStr(data, 'surface_container_highest')
  if (!surface_container_highestR.ok || surface_container_highestR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.surface_container_highest: ${surface_container_highestR.error ?? 'missing or wrong type'}`) }
  const surface_container_highest: string = surface_container_highestR.value
  const surface_container_lowR = reqStr(data, 'surface_container_low')
  if (!surface_container_lowR.ok || surface_container_lowR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.surface_container_low: ${surface_container_lowR.error ?? 'missing or wrong type'}`) }
  const surface_container_low: string = surface_container_lowR.value
  const surface_container_lowestR = reqStr(data, 'surface_container_lowest')
  if (!surface_container_lowestR.ok || surface_container_lowestR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.surface_container_lowest: ${surface_container_lowestR.error ?? 'missing or wrong type'}`) }
  const surface_container_lowest: string = surface_container_lowestR.value
  const surface_dimR = reqStr(data, 'surface_dim')
  if (!surface_dimR.ok || surface_dimR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.surface_dim: ${surface_dimR.error ?? 'missing or wrong type'}`) }
  const surface_dim: string = surface_dimR.value
  const surface_tintR = reqStr(data, 'surface_tint')
  if (!surface_tintR.ok || surface_tintR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.surface_tint: ${surface_tintR.error ?? 'missing or wrong type'}`) }
  const surface_tint: string = surface_tintR.value
  const surface_variantR = reqStr(data, 'surface_variant')
  if (!surface_variantR.ok || surface_variantR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.surface_variant: ${surface_variantR.error ?? 'missing or wrong type'}`) }
  const surface_variant: string = surface_variantR.value
  const tertiaryR = reqStr(data, 'tertiary')
  if (!tertiaryR.ok || tertiaryR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.tertiary: ${tertiaryR.error ?? 'missing or wrong type'}`) }
  const tertiary: string = tertiaryR.value
  const tertiary_containerR = reqStr(data, 'tertiary_container')
  if (!tertiary_containerR.ok || tertiary_containerR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.tertiary_container: ${tertiary_containerR.error ?? 'missing or wrong type'}`) }
  const tertiary_container: string = tertiary_containerR.value
  const tertiary_fixedR = reqStr(data, 'tertiary_fixed')
  if (!tertiary_fixedR.ok || tertiary_fixedR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.tertiary_fixed: ${tertiary_fixedR.error ?? 'missing or wrong type'}`) }
  const tertiary_fixed: string = tertiary_fixedR.value
  const tertiary_fixed_dimR = reqStr(data, 'tertiary_fixed_dim')
  if (!tertiary_fixed_dimR.ok || tertiary_fixed_dimR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.tertiary_fixed_dim: ${tertiary_fixed_dimR.error ?? 'missing or wrong type'}`) }
  const tertiary_fixed_dim: string = tertiary_fixed_dimR.value
  const value: ThemeColorSchemeDto = { background: background, error: error, error_container: error_container, inverse_on_surface: inverse_on_surface, inverse_primary: inverse_primary, inverse_surface: inverse_surface, on_background: on_background, on_error: on_error, on_error_container: on_error_container, on_primary: on_primary, on_primary_container: on_primary_container, on_primary_fixed: on_primary_fixed, on_primary_fixed_variant: on_primary_fixed_variant, on_secondary: on_secondary, on_secondary_container: on_secondary_container, on_secondary_fixed: on_secondary_fixed, on_secondary_fixed_variant: on_secondary_fixed_variant, on_surface: on_surface, on_surface_variant: on_surface_variant, on_tertiary: on_tertiary, on_tertiary_container: on_tertiary_container, on_tertiary_fixed: on_tertiary_fixed, on_tertiary_fixed_variant: on_tertiary_fixed_variant, outline: outline, outline_variant: outline_variant, primary: primary, primary_container: primary_container, primary_fixed: primary_fixed, primary_fixed_dim: primary_fixed_dim, scrim: scrim, secondary: secondary, secondary_container: secondary_container, secondary_fixed: secondary_fixed, secondary_fixed_dim: secondary_fixed_dim, surface: surface, surface_bright: surface_bright, surface_container: surface_container, surface_container_high: surface_container_high, surface_container_highest: surface_container_highest, surface_container_low: surface_container_low, surface_container_lowest: surface_container_lowest, surface_dim: surface_dim, surface_tint: surface_tint, surface_variant: surface_variant, tertiary: tertiary, tertiary_container: tertiary_container, tertiary_fixed: tertiary_fixed, tertiary_fixed_dim: tertiary_fixed_dim }
  return ok<ThemeColorSchemeDto>(value)
}

export function decodeVolume(data: Object): DecodeResult<Volume> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<Volume>('Volume: expected object')
  }
  const createdAtR = reqStr(data, 'createdAt')
  if (!createdAtR.ok || createdAtR.value === undefined) { return err<Volume>(`Volume.createdAt: ${createdAtR.error ?? 'missing or wrong type'}`) }
  const createdAt: string = createdAtR.value
  const idR = reqStr(data, 'id')
  if (!idR.ok || idR.value === undefined) { return err<Volume>(`Volume.id: ${idR.error ?? 'missing or wrong type'}`) }
  const id: string = idR.value
  const orderR = reqNum(data, 'order')
  if (!orderR.ok || orderR.value === undefined) { return err<Volume>(`Volume.order: ${orderR.error ?? 'missing or wrong type'}`) }
  const order: number = orderR.value
  const titleR = reqStr(data, 'title')
  if (!titleR.ok || titleR.value === undefined) { return err<Volume>(`Volume.title: ${titleR.error ?? 'missing or wrong type'}`) }
  const title: string = titleR.value
  const updatedAtR = reqStr(data, 'updatedAt')
  if (!updatedAtR.ok || updatedAtR.value === undefined) { return err<Volume>(`Volume.updatedAt: ${updatedAtR.error ?? 'missing or wrong type'}`) }
  const updatedAt: string = updatedAtR.value
  const value: Volume = { createdAt: createdAt, id: id, order: order, title: title, updatedAt: updatedAt }
  return ok<Volume>(value)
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

export function decodeVolumeTree(data: Object): DecodeResult<VolumeTree> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<VolumeTree>('VolumeTree: expected object')
  }
  const chaptersR = reqArray(data, 'chapters')
  if (!chaptersR.ok) { return err<VolumeTree>(`VolumeTree.chapters: ${chaptersR.error ?? 'invalid'}`) }
  const chaptersSrc: Object[] = chaptersR.value ?? []
  const chapters: ChapterMeta[] = []
  {
    for (let i = 0; i < chaptersSrc.length; i++) {
      const item: Object = chaptersSrc[i]
      const itemR = decodeChapterMeta(item)
      if (!itemR.ok || itemR.value === undefined) { return err<VolumeTree>(`VolumeTree.chapters: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      chapters.push(itemR.value)
    }
  }
  const volumeR = reqObj(data, 'volume')
  if (!volumeR.ok || volumeR.value === undefined) { return err<VolumeTree>(`VolumeTree.volume: ${volumeR.error ?? 'missing object'}`) }
  const volumeDecoded = decodeVolume(volumeR.value)
  if (!volumeDecoded.ok || volumeDecoded.value === undefined) { return err<VolumeTree>(`VolumeTree.volume: ${volumeDecoded.error ?? 'decode failed'}`) }
  const volume: Volume = volumeDecoded.value
  const value: VolumeTree = { chapters: chapters, volume: volume }
  return ok<VolumeTree>(value)
}

export function decodeWritingStats(data: Object): DecodeResult<WritingStats> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<WritingStats>('WritingStats: expected object')
  }
  const daysCountR = reqNum(data, 'daysCount')
  if (!daysCountR.ok || daysCountR.value === undefined) { return err<WritingStats>(`WritingStats.daysCount: ${daysCountR.error ?? 'missing or wrong type'}`) }
  const daysCount: number = daysCountR.value
  const rangeR = reqObj(data, 'range')
  if (!rangeR.ok || rangeR.value === undefined) { return err<WritingStats>(`WritingStats.range: ${rangeR.error ?? 'missing object'}`) }
  const rangeDecoded = decodeDateRange(rangeR.value)
  if (!rangeDecoded.ok || rangeDecoded.value === undefined) { return err<WritingStats>(`WritingStats.range: ${rangeDecoded.error ?? 'decode failed'}`) }
  const range: DateRange = rangeDecoded.value
  const totalActiveSecondsR = reqNum(data, 'totalActiveSeconds')
  if (!totalActiveSecondsR.ok || totalActiveSecondsR.value === undefined) { return err<WritingStats>(`WritingStats.totalActiveSeconds: ${totalActiveSecondsR.error ?? 'missing or wrong type'}`) }
  const totalActiveSeconds: number = totalActiveSecondsR.value
  const totalAiInsertedCharsR = reqNum(data, 'totalAiInsertedChars')
  if (!totalAiInsertedCharsR.ok || totalAiInsertedCharsR.value === undefined) { return err<WritingStats>(`WritingStats.totalAiInsertedChars: ${totalAiInsertedCharsR.error ?? 'missing or wrong type'}`) }
  const totalAiInsertedChars: number = totalAiInsertedCharsR.value
  const totalDeletedCharsR = reqNum(data, 'totalDeletedChars')
  if (!totalDeletedCharsR.ok || totalDeletedCharsR.value === undefined) { return err<WritingStats>(`WritingStats.totalDeletedChars: ${totalDeletedCharsR.error ?? 'missing or wrong type'}`) }
  const totalDeletedChars: number = totalDeletedCharsR.value
  const totalHumanTypedCharsR = reqNum(data, 'totalHumanTypedChars')
  if (!totalHumanTypedCharsR.ok || totalHumanTypedCharsR.value === undefined) { return err<WritingStats>(`WritingStats.totalHumanTypedChars: ${totalHumanTypedCharsR.error ?? 'missing or wrong type'}`) }
  const totalHumanTypedChars: number = totalHumanTypedCharsR.value
  const totalNetDeltaCharsR = reqNum(data, 'totalNetDeltaChars')
  if (!totalNetDeltaCharsR.ok || totalNetDeltaCharsR.value === undefined) { return err<WritingStats>(`WritingStats.totalNetDeltaChars: ${totalNetDeltaCharsR.error ?? 'missing or wrong type'}`) }
  const totalNetDeltaChars: number = totalNetDeltaCharsR.value
  const totalPastedCharsR = reqNum(data, 'totalPastedChars')
  if (!totalPastedCharsR.ok || totalPastedCharsR.value === undefined) { return err<WritingStats>(`WritingStats.totalPastedChars: ${totalPastedCharsR.error ?? 'missing or wrong type'}`) }
  const totalPastedChars: number = totalPastedCharsR.value
  const totalSessionsR = reqNum(data, 'totalSessions')
  if (!totalSessionsR.ok || totalSessionsR.value === undefined) { return err<WritingStats>(`WritingStats.totalSessions: ${totalSessionsR.error ?? 'missing or wrong type'}`) }
  const totalSessions: number = totalSessionsR.value
  const totalVerifiedTypedCharsR = reqNum(data, 'totalVerifiedTypedChars')
  if (!totalVerifiedTypedCharsR.ok || totalVerifiedTypedCharsR.value === undefined) { return err<WritingStats>(`WritingStats.totalVerifiedTypedChars: ${totalVerifiedTypedCharsR.error ?? 'missing or wrong type'}`) }
  const totalVerifiedTypedChars: number = totalVerifiedTypedCharsR.value
  const value: WritingStats = { daysCount: daysCount, range: range, totalActiveSeconds: totalActiveSeconds, totalAiInsertedChars: totalAiInsertedChars, totalDeletedChars: totalDeletedChars, totalHumanTypedChars: totalHumanTypedChars, totalNetDeltaChars: totalNetDeltaChars, totalPastedChars: totalPastedChars, totalSessions: totalSessions, totalVerifiedTypedChars: totalVerifiedTypedChars }
  return ok<WritingStats>(value)
}

export function decodeWritingStatsExplorer(data: Object): DecodeResult<WritingStatsExplorer> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<WritingStatsExplorer>('WritingStatsExplorer: expected object')
  }
  const contributionsR = optObj(data, 'contributions')
  if (!contributionsR.ok) { return err<WritingStatsExplorer>(`WritingStatsExplorer.contributions: ${contributionsR.error ?? 'invalid'}`) }
  let contributions: ContributionStats | undefined = undefined
  if (contributionsR.value !== undefined) {
    const contributionsDecoded = decodeContributionStats(contributionsR.value)
    if (!contributionsDecoded.ok || contributionsDecoded.value === undefined) { return err<WritingStatsExplorer>(`WritingStatsExplorer.contributions: ${contributionsDecoded.error ?? 'decode failed'}`) }
    contributions = contributionsDecoded.value
  }
  const historyScopeR = reqStr(data, 'historyScope')
  if (!historyScopeR.ok || historyScopeR.value === undefined) { return err<WritingStatsExplorer>(`WritingStatsExplorer.historyScope: ${historyScopeR.error ?? 'missing or wrong type'}`) }
  const historyScope: string = historyScopeR.value
  const lifetimeR = reqObj(data, 'lifetime')
  if (!lifetimeR.ok || lifetimeR.value === undefined) { return err<WritingStatsExplorer>(`WritingStatsExplorer.lifetime: ${lifetimeR.error ?? 'missing object'}`) }
  const lifetimeDecoded = decodeWritingStatsLifetime(lifetimeR.value)
  if (!lifetimeDecoded.ok || lifetimeDecoded.value === undefined) { return err<WritingStatsExplorer>(`WritingStatsExplorer.lifetime: ${lifetimeDecoded.error ?? 'decode failed'}`) }
  const lifetime: WritingStatsLifetime = lifetimeDecoded.value
  const periodCardsR = reqArray(data, 'periodCards')
  if (!periodCardsR.ok) { return err<WritingStatsExplorer>(`WritingStatsExplorer.periodCards: ${periodCardsR.error ?? 'invalid'}`) }
  const periodCardsSrc: Object[] = periodCardsR.value ?? []
  const periodCards: WritingStatsPeriodCard[] = []
  {
    for (let i = 0; i < periodCardsSrc.length; i++) {
      const item: Object = periodCardsSrc[i]
      const itemR = decodeWritingStatsPeriodCard(item)
      if (!itemR.ok || itemR.value === undefined) { return err<WritingStatsExplorer>(`WritingStatsExplorer.periodCards: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      periodCards.push(itemR.value)
    }
  }
  const selectedR = reqObj(data, 'selected')
  if (!selectedR.ok || selectedR.value === undefined) { return err<WritingStatsExplorer>(`WritingStatsExplorer.selected: ${selectedR.error ?? 'missing object'}`) }
  const selectedDecoded = decodeWritingStatsSelectedPeriod(selectedR.value)
  if (!selectedDecoded.ok || selectedDecoded.value === undefined) { return err<WritingStatsExplorer>(`WritingStatsExplorer.selected: ${selectedDecoded.error ?? 'decode failed'}`) }
  const selected: WritingStatsSelectedPeriod = selectedDecoded.value
  const starMapR = optObj(data, 'starMap')
  if (!starMapR.ok) { return err<WritingStatsExplorer>(`WritingStatsExplorer.starMap: ${starMapR.error ?? 'invalid'}`) }
  let starMap: StarMapStatsSummary | undefined = undefined
  if (starMapR.value !== undefined) {
    const starMapDecoded = decodeStarMapStats(starMapR.value)
    if (!starMapDecoded.ok || starMapDecoded.value === undefined) { return err<WritingStatsExplorer>(`WritingStatsExplorer.starMap: ${starMapDecoded.error ?? 'decode failed'}`) }
    starMap = starMapDecoded.value
  }
  const value: WritingStatsExplorer = { contributions: contributions, historyScope: historyScope, lifetime: lifetime, periodCards: periodCards, selected: selected, starMap: starMap }
  return ok<WritingStatsExplorer>(value)
}

export function decodeWritingStatsHeatmap(data: Object): DecodeResult<WritingStatsHeatmap> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<WritingStatsHeatmap>('WritingStatsHeatmap: expected object')
  }
  const daysR = reqArray(data, 'days')
  if (!daysR.ok) { return err<WritingStatsHeatmap>(`WritingStatsHeatmap.days: ${daysR.error ?? 'invalid'}`) }
  const daysSrc: Object[] = daysR.value ?? []
  const days: WritingStatsHeatmapDay[] = []
  {
    for (let i = 0; i < daysSrc.length; i++) {
      const item: Object = daysSrc[i]
      const itemR = decodeWritingStatsHeatmapDay(item)
      if (!itemR.ok || itemR.value === undefined) { return err<WritingStatsHeatmap>(`WritingStatsHeatmap.days: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      days.push(itemR.value)
    }
  }
  const endDateR = reqStr(data, 'endDate')
  if (!endDateR.ok || endDateR.value === undefined) { return err<WritingStatsHeatmap>(`WritingStatsHeatmap.endDate: ${endDateR.error ?? 'missing or wrong type'}`) }
  const endDate: string = endDateR.value
  const historyScopeR = reqStr(data, 'historyScope')
  if (!historyScopeR.ok || historyScopeR.value === undefined) { return err<WritingStatsHeatmap>(`WritingStatsHeatmap.historyScope: ${historyScopeR.error ?? 'missing or wrong type'}`) }
  const historyScope: string = historyScopeR.value
  const startDateR = reqStr(data, 'startDate')
  if (!startDateR.ok || startDateR.value === undefined) { return err<WritingStatsHeatmap>(`WritingStatsHeatmap.startDate: ${startDateR.error ?? 'missing or wrong type'}`) }
  const startDate: string = startDateR.value
  const yearR = reqNum(data, 'year')
  if (!yearR.ok || yearR.value === undefined) { return err<WritingStatsHeatmap>(`WritingStatsHeatmap.year: ${yearR.error ?? 'missing or wrong type'}`) }
  const year: number = yearR.value
  const value: WritingStatsHeatmap = { days: days, endDate: endDate, historyScope: historyScope, startDate: startDate, year: year }
  return ok<WritingStatsHeatmap>(value)
}

export function decodeWritingStatsHeatmapDay(data: Object): DecodeResult<WritingStatsHeatmapDay> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<WritingStatsHeatmapDay>('WritingStatsHeatmapDay: expected object')
  }
  const dateR = reqStr(data, 'date')
  if (!dateR.ok || dateR.value === undefined) { return err<WritingStatsHeatmapDay>(`WritingStatsHeatmapDay.date: ${dateR.error ?? 'missing or wrong type'}`) }
  const date: string = dateR.value
  const humanTypedCharsR = reqNum(data, 'humanTypedChars')
  if (!humanTypedCharsR.ok || humanTypedCharsR.value === undefined) { return err<WritingStatsHeatmapDay>(`WritingStatsHeatmapDay.humanTypedChars: ${humanTypedCharsR.error ?? 'missing or wrong type'}`) }
  const humanTypedChars: number = humanTypedCharsR.value
  const intensityR = reqNum(data, 'intensity')
  if (!intensityR.ok || intensityR.value === undefined) { return err<WritingStatsHeatmapDay>(`WritingStatsHeatmapDay.intensity: ${intensityR.error ?? 'missing or wrong type'}`) }
  const intensity: number = intensityR.value
  const statusR = reqStr(data, 'status')
  if (!statusR.ok || statusR.value === undefined) { return err<WritingStatsHeatmapDay>(`WritingStatsHeatmapDay.status: ${statusR.error ?? 'missing or wrong type'}`) }
  const status: string = statusR.value
  const value: WritingStatsHeatmapDay = { date: date, humanTypedChars: humanTypedChars, intensity: intensity, status: status }
  return ok<WritingStatsHeatmapDay>(value)
}

export function decodeWritingStatsLifetime(data: Object): DecodeResult<WritingStatsLifetime> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<WritingStatsLifetime>('WritingStatsLifetime: expected object')
  }
  const averageCharsPerDayR = nullNum(data, 'averageCharsPerDay')
  if (!averageCharsPerDayR.ok) { return err<WritingStatsLifetime>(`WritingStatsLifetime.averageCharsPerDay: ${averageCharsPerDayR.error ?? 'invalid'}`) }
  const averageCharsPerDay: number | null = averageCharsPerDayR.value ?? null
  const averageCharsPerHourR = nullNum(data, 'averageCharsPerHour')
  if (!averageCharsPerHourR.ok) { return err<WritingStatsLifetime>(`WritingStatsLifetime.averageCharsPerHour: ${averageCharsPerHourR.error ?? 'invalid'}`) }
  const averageCharsPerHour: number | null = averageCharsPerHourR.value ?? null
  const elapsedCalendarDaysR = reqNum(data, 'elapsedCalendarDays')
  if (!elapsedCalendarDaysR.ok || elapsedCalendarDaysR.value === undefined) { return err<WritingStatsLifetime>(`WritingStatsLifetime.elapsedCalendarDays: ${elapsedCalendarDaysR.error ?? 'missing or wrong type'}`) }
  const elapsedCalendarDays: number = elapsedCalendarDaysR.value
  const firstWritingDateR = nullStr(data, 'firstWritingDate')
  if (!firstWritingDateR.ok) { return err<WritingStatsLifetime>(`WritingStatsLifetime.firstWritingDate: ${firstWritingDateR.error ?? 'invalid'}`) }
  const firstWritingDate: string | null = firstWritingDateR.value ?? null
  const hasMeasuredTimingR = reqBool(data, 'hasMeasuredTiming')
  if (!hasMeasuredTimingR.ok || hasMeasuredTimingR.value === undefined) { return err<WritingStatsLifetime>(`WritingStatsLifetime.hasMeasuredTiming: ${hasMeasuredTimingR.error ?? 'missing or wrong type'}`) }
  const hasMeasuredTiming: boolean = hasMeasuredTimingR.value
  const lastWritingDateR = nullStr(data, 'lastWritingDate')
  if (!lastWritingDateR.ok) { return err<WritingStatsLifetime>(`WritingStatsLifetime.lastWritingDate: ${lastWritingDateR.error ?? 'invalid'}`) }
  const lastWritingDate: string | null = lastWritingDateR.value ?? null
  const measuredWritingSecondsR = reqNum(data, 'measuredWritingSeconds')
  if (!measuredWritingSecondsR.ok || measuredWritingSecondsR.value === undefined) { return err<WritingStatsLifetime>(`WritingStatsLifetime.measuredWritingSeconds: ${measuredWritingSecondsR.error ?? 'missing or wrong type'}`) }
  const measuredWritingSeconds: number = measuredWritingSecondsR.value
  const timedHumanTypedCharsR = reqNum(data, 'timedHumanTypedChars')
  if (!timedHumanTypedCharsR.ok || timedHumanTypedCharsR.value === undefined) { return err<WritingStatsLifetime>(`WritingStatsLifetime.timedHumanTypedChars: ${timedHumanTypedCharsR.error ?? 'missing or wrong type'}`) }
  const timedHumanTypedChars: number = timedHumanTypedCharsR.value
  const totalHumanTypedCharsR = reqNum(data, 'totalHumanTypedChars')
  if (!totalHumanTypedCharsR.ok || totalHumanTypedCharsR.value === undefined) { return err<WritingStatsLifetime>(`WritingStatsLifetime.totalHumanTypedChars: ${totalHumanTypedCharsR.error ?? 'missing or wrong type'}`) }
  const totalHumanTypedChars: number = totalHumanTypedCharsR.value
  const verifiedTypedCharsR = reqNum(data, 'verifiedTypedChars')
  if (!verifiedTypedCharsR.ok || verifiedTypedCharsR.value === undefined) { return err<WritingStatsLifetime>(`WritingStatsLifetime.verifiedTypedChars: ${verifiedTypedCharsR.error ?? 'missing or wrong type'}`) }
  const verifiedTypedChars: number = verifiedTypedCharsR.value
  const writingDaysR = reqNum(data, 'writingDays')
  if (!writingDaysR.ok || writingDaysR.value === undefined) { return err<WritingStatsLifetime>(`WritingStatsLifetime.writingDays: ${writingDaysR.error ?? 'missing or wrong type'}`) }
  const writingDays: number = writingDaysR.value
  const value: WritingStatsLifetime = { averageCharsPerDay: averageCharsPerDay, averageCharsPerHour: averageCharsPerHour, elapsedCalendarDays: elapsedCalendarDays, firstWritingDate: firstWritingDate, hasMeasuredTiming: hasMeasuredTiming, lastWritingDate: lastWritingDate, measuredWritingSeconds: measuredWritingSeconds, timedHumanTypedChars: timedHumanTypedChars, totalHumanTypedChars: totalHumanTypedChars, verifiedTypedChars: verifiedTypedChars, writingDays: writingDays }
  return ok<WritingStatsLifetime>(value)
}

export function decodeWritingStatsPeriodCard(data: Object): DecodeResult<WritingStatsPeriodCard> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<WritingStatsPeriodCard>('WritingStatsPeriodCard: expected object')
  }
  const averageCharsPerDayR = nullNum(data, 'averageCharsPerDay')
  if (!averageCharsPerDayR.ok) { return err<WritingStatsPeriodCard>(`WritingStatsPeriodCard.averageCharsPerDay: ${averageCharsPerDayR.error ?? 'invalid'}`) }
  const averageCharsPerDay: number | null = averageCharsPerDayR.value ?? null
  const averageCharsPerHourR = nullNum(data, 'averageCharsPerHour')
  if (!averageCharsPerHourR.ok) { return err<WritingStatsPeriodCard>(`WritingStatsPeriodCard.averageCharsPerHour: ${averageCharsPerHourR.error ?? 'invalid'}`) }
  const averageCharsPerHour: number | null = averageCharsPerHourR.value ?? null
  const hasMeasuredTimingR = reqBool(data, 'hasMeasuredTiming')
  if (!hasMeasuredTimingR.ok || hasMeasuredTimingR.value === undefined) { return err<WritingStatsPeriodCard>(`WritingStatsPeriodCard.hasMeasuredTiming: ${hasMeasuredTimingR.error ?? 'missing or wrong type'}`) }
  const hasMeasuredTiming: boolean = hasMeasuredTimingR.value
  const hasSelectionR = reqBool(data, 'hasSelection')
  if (!hasSelectionR.ok || hasSelectionR.value === undefined) { return err<WritingStatsPeriodCard>(`WritingStatsPeriodCard.hasSelection: ${hasSelectionR.error ?? 'missing or wrong type'}`) }
  const hasSelection: boolean = hasSelectionR.value
  const measuredWritingSecondsR = reqNum(data, 'measuredWritingSeconds')
  if (!measuredWritingSecondsR.ok || measuredWritingSecondsR.value === undefined) { return err<WritingStatsPeriodCard>(`WritingStatsPeriodCard.measuredWritingSeconds: ${measuredWritingSecondsR.error ?? 'missing or wrong type'}`) }
  const measuredWritingSeconds: number = measuredWritingSecondsR.value
  const presetR = reqStr(data, 'preset')
  if (!presetR.ok || presetR.value === undefined) { return err<WritingStatsPeriodCard>(`WritingStatsPeriodCard.preset: ${presetR.error ?? 'missing or wrong type'}`) }
  const preset: string = presetR.value
  const rangeR = nullObj(data, 'range')
  if (!rangeR.ok) { return err<WritingStatsPeriodCard>(`WritingStatsPeriodCard.range: ${rangeR.error ?? 'invalid'}`) }
  let range: DateRange | null = null
  if (rangeR.value !== null) {
    const rangeDecoded = decodeDateRange(rangeR.value)
    if (!rangeDecoded.ok || rangeDecoded.value === undefined) { return err<WritingStatsPeriodCard>(`WritingStatsPeriodCard.range: ${rangeDecoded.error ?? 'decode failed'}`) }
    range = rangeDecoded.value
  }
  const timedHumanTypedCharsR = reqNum(data, 'timedHumanTypedChars')
  if (!timedHumanTypedCharsR.ok || timedHumanTypedCharsR.value === undefined) { return err<WritingStatsPeriodCard>(`WritingStatsPeriodCard.timedHumanTypedChars: ${timedHumanTypedCharsR.error ?? 'missing or wrong type'}`) }
  const timedHumanTypedChars: number = timedHumanTypedCharsR.value
  const totalActiveSecondsR = reqNum(data, 'totalActiveSeconds')
  if (!totalActiveSecondsR.ok || totalActiveSecondsR.value === undefined) { return err<WritingStatsPeriodCard>(`WritingStatsPeriodCard.totalActiveSeconds: ${totalActiveSecondsR.error ?? 'missing or wrong type'}`) }
  const totalActiveSeconds: number = totalActiveSecondsR.value
  const totalHumanTypedCharsR = reqNum(data, 'totalHumanTypedChars')
  if (!totalHumanTypedCharsR.ok || totalHumanTypedCharsR.value === undefined) { return err<WritingStatsPeriodCard>(`WritingStatsPeriodCard.totalHumanTypedChars: ${totalHumanTypedCharsR.error ?? 'missing or wrong type'}`) }
  const totalHumanTypedChars: number = totalHumanTypedCharsR.value
  const verifiedTypedCharsR = reqNum(data, 'verifiedTypedChars')
  if (!verifiedTypedCharsR.ok || verifiedTypedCharsR.value === undefined) { return err<WritingStatsPeriodCard>(`WritingStatsPeriodCard.verifiedTypedChars: ${verifiedTypedCharsR.error ?? 'missing or wrong type'}`) }
  const verifiedTypedChars: number = verifiedTypedCharsR.value
  const writingDaysR = reqNum(data, 'writingDays')
  if (!writingDaysR.ok || writingDaysR.value === undefined) { return err<WritingStatsPeriodCard>(`WritingStatsPeriodCard.writingDays: ${writingDaysR.error ?? 'missing or wrong type'}`) }
  const writingDays: number = writingDaysR.value
  const value: WritingStatsPeriodCard = { averageCharsPerDay: averageCharsPerDay, averageCharsPerHour: averageCharsPerHour, hasMeasuredTiming: hasMeasuredTiming, hasSelection: hasSelection, measuredWritingSeconds: measuredWritingSeconds, preset: preset, range: range, timedHumanTypedChars: timedHumanTypedChars, totalActiveSeconds: totalActiveSeconds, totalHumanTypedChars: totalHumanTypedChars, verifiedTypedChars: verifiedTypedChars, writingDays: writingDays }
  return ok<WritingStatsPeriodCard>(value)
}

export function decodeWritingStatsRecord(data: Object): DecodeResult<WritingStatsRecord> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<WritingStatsRecord>('WritingStatsRecord: expected object')
  }
  const dateR = nullStr(data, 'date')
  if (!dateR.ok) { return err<WritingStatsRecord>(`WritingStatsRecord.date: ${dateR.error ?? 'invalid'}`) }
  const date: string | null = dateR.value ?? null
  const endDateR = nullStr(data, 'endDate')
  if (!endDateR.ok) { return err<WritingStatsRecord>(`WritingStatsRecord.endDate: ${endDateR.error ?? 'invalid'}`) }
  const endDate: string | null = endDateR.value ?? null
  const valueR = nullNum(data, 'value')
  if (!valueR.ok) { return err<WritingStatsRecord>(`WritingStatsRecord.value: ${valueR.error ?? 'invalid'}`) }
  const value: number | null = valueR.value ?? null
  const value: WritingStatsRecord = { date: date, endDate: endDate, value: value }
  return ok<WritingStatsRecord>(value)
}

export function decodeWritingStatsRecords(data: Object): DecodeResult<WritingStatsRecords> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<WritingStatsRecords>('WritingStatsRecords: expected object')
  }
  const bestDayR = reqObj(data, 'bestDay')
  if (!bestDayR.ok || bestDayR.value === undefined) { return err<WritingStatsRecords>(`WritingStatsRecords.bestDay: ${bestDayR.error ?? 'missing object'}`) }
  const bestDayDecoded = decodeWritingStatsRecord(bestDayR.value)
  if (!bestDayDecoded.ok || bestDayDecoded.value === undefined) { return err<WritingStatsRecords>(`WritingStatsRecords.bestDay: ${bestDayDecoded.error ?? 'decode failed'}`) }
  const bestDay: WritingStatsRecord = bestDayDecoded.value
  const fastestHourR = reqObj(data, 'fastestHour')
  if (!fastestHourR.ok || fastestHourR.value === undefined) { return err<WritingStatsRecords>(`WritingStatsRecords.fastestHour: ${fastestHourR.error ?? 'missing object'}`) }
  const fastestHourDecoded = decodeWritingStatsRecord(fastestHourR.value)
  if (!fastestHourDecoded.ok || fastestHourDecoded.value === undefined) { return err<WritingStatsRecords>(`WritingStatsRecords.fastestHour: ${fastestHourDecoded.error ?? 'decode failed'}`) }
  const fastestHour: WritingStatsRecord = fastestHourDecoded.value
  const longestSessionR = reqObj(data, 'longestSession')
  if (!longestSessionR.ok || longestSessionR.value === undefined) { return err<WritingStatsRecords>(`WritingStatsRecords.longestSession: ${longestSessionR.error ?? 'missing object'}`) }
  const longestSessionDecoded = decodeWritingStatsRecord(longestSessionR.value)
  if (!longestSessionDecoded.ok || longestSessionDecoded.value === undefined) { return err<WritingStatsRecords>(`WritingStatsRecords.longestSession: ${longestSessionDecoded.error ?? 'decode failed'}`) }
  const longestSession: WritingStatsRecord = longestSessionDecoded.value
  const longestStreakR = reqObj(data, 'longestStreak')
  if (!longestStreakR.ok || longestStreakR.value === undefined) { return err<WritingStatsRecords>(`WritingStatsRecords.longestStreak: ${longestStreakR.error ?? 'missing object'}`) }
  const longestStreakDecoded = decodeWritingStatsRecord(longestStreakR.value)
  if (!longestStreakDecoded.ok || longestStreakDecoded.value === undefined) { return err<WritingStatsRecords>(`WritingStatsRecords.longestStreak: ${longestStreakDecoded.error ?? 'decode failed'}`) }
  const longestStreak: WritingStatsRecord = longestStreakDecoded.value
  const value: WritingStatsRecords = { bestDay: bestDay, fastestHour: fastestHour, longestSession: longestSession, longestStreak: longestStreak }
  return ok<WritingStatsRecords>(value)
}

export function decodeWritingStatsSelectedPeriod(data: Object): DecodeResult<WritingStatsSelectedPeriod> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<WritingStatsSelectedPeriod>('WritingStatsSelectedPeriod: expected object')
  }
  const averageCharsPerDayR = nullNum(data, 'averageCharsPerDay')
  if (!averageCharsPerDayR.ok) { return err<WritingStatsSelectedPeriod>(`WritingStatsSelectedPeriod.averageCharsPerDay: ${averageCharsPerDayR.error ?? 'invalid'}`) }
  const averageCharsPerDay: number | null = averageCharsPerDayR.value ?? null
  const averageCharsPerHourR = nullNum(data, 'averageCharsPerHour')
  if (!averageCharsPerHourR.ok) { return err<WritingStatsSelectedPeriod>(`WritingStatsSelectedPeriod.averageCharsPerHour: ${averageCharsPerHourR.error ?? 'invalid'}`) }
  const averageCharsPerHour: number | null = averageCharsPerHourR.value ?? null
  const hasMeasuredTimingR = reqBool(data, 'hasMeasuredTiming')
  if (!hasMeasuredTimingR.ok || hasMeasuredTimingR.value === undefined) { return err<WritingStatsSelectedPeriod>(`WritingStatsSelectedPeriod.hasMeasuredTiming: ${hasMeasuredTimingR.error ?? 'missing or wrong type'}`) }
  const hasMeasuredTiming: boolean = hasMeasuredTimingR.value
  const heatmapDaysR = reqArray(data, 'heatmapDays')
  if (!heatmapDaysR.ok) { return err<WritingStatsSelectedPeriod>(`WritingStatsSelectedPeriod.heatmapDays: ${heatmapDaysR.error ?? 'invalid'}`) }
  const heatmapDaysSrc: Object[] = heatmapDaysR.value ?? []
  const heatmapDays: WritingStatsHeatmapDay[] = []
  {
    for (let i = 0; i < heatmapDaysSrc.length; i++) {
      const item: Object = heatmapDaysSrc[i]
      const itemR = decodeWritingStatsHeatmapDay(item)
      if (!itemR.ok || itemR.value === undefined) { return err<WritingStatsSelectedPeriod>(`WritingStatsSelectedPeriod.heatmapDays: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      heatmapDays.push(itemR.value)
    }
  }
  const measuredWritingSecondsR = reqNum(data, 'measuredWritingSeconds')
  if (!measuredWritingSecondsR.ok || measuredWritingSecondsR.value === undefined) { return err<WritingStatsSelectedPeriod>(`WritingStatsSelectedPeriod.measuredWritingSeconds: ${measuredWritingSecondsR.error ?? 'missing or wrong type'}`) }
  const measuredWritingSeconds: number = measuredWritingSecondsR.value
  const presetR = reqStr(data, 'preset')
  if (!presetR.ok || presetR.value === undefined) { return err<WritingStatsSelectedPeriod>(`WritingStatsSelectedPeriod.preset: ${presetR.error ?? 'missing or wrong type'}`) }
  const preset: string = presetR.value
  const rangeR = reqObj(data, 'range')
  if (!rangeR.ok || rangeR.value === undefined) { return err<WritingStatsSelectedPeriod>(`WritingStatsSelectedPeriod.range: ${rangeR.error ?? 'missing object'}`) }
  const rangeDecoded = decodeDateRange(rangeR.value)
  if (!rangeDecoded.ok || rangeDecoded.value === undefined) { return err<WritingStatsSelectedPeriod>(`WritingStatsSelectedPeriod.range: ${rangeDecoded.error ?? 'decode failed'}`) }
  const range: DateRange = rangeDecoded.value
  const recordsR = reqObj(data, 'records')
  if (!recordsR.ok || recordsR.value === undefined) { return err<WritingStatsSelectedPeriod>(`WritingStatsSelectedPeriod.records: ${recordsR.error ?? 'missing object'}`) }
  const recordsDecoded = decodeWritingStatsRecords(recordsR.value)
  if (!recordsDecoded.ok || recordsDecoded.value === undefined) { return err<WritingStatsSelectedPeriod>(`WritingStatsSelectedPeriod.records: ${recordsDecoded.error ?? 'decode failed'}`) }
  const records: WritingStatsRecords = recordsDecoded.value
  const timedHumanTypedCharsR = reqNum(data, 'timedHumanTypedChars')
  if (!timedHumanTypedCharsR.ok || timedHumanTypedCharsR.value === undefined) { return err<WritingStatsSelectedPeriod>(`WritingStatsSelectedPeriod.timedHumanTypedChars: ${timedHumanTypedCharsR.error ?? 'missing or wrong type'}`) }
  const timedHumanTypedChars: number = timedHumanTypedCharsR.value
  const totalActiveSecondsR = reqNum(data, 'totalActiveSeconds')
  if (!totalActiveSecondsR.ok || totalActiveSecondsR.value === undefined) { return err<WritingStatsSelectedPeriod>(`WritingStatsSelectedPeriod.totalActiveSeconds: ${totalActiveSecondsR.error ?? 'missing or wrong type'}`) }
  const totalActiveSeconds: number = totalActiveSecondsR.value
  const totalHumanTypedCharsR = reqNum(data, 'totalHumanTypedChars')
  if (!totalHumanTypedCharsR.ok || totalHumanTypedCharsR.value === undefined) { return err<WritingStatsSelectedPeriod>(`WritingStatsSelectedPeriod.totalHumanTypedChars: ${totalHumanTypedCharsR.error ?? 'missing or wrong type'}`) }
  const totalHumanTypedChars: number = totalHumanTypedCharsR.value
  const trendR = reqObj(data, 'trend')
  if (!trendR.ok || trendR.value === undefined) { return err<WritingStatsSelectedPeriod>(`WritingStatsSelectedPeriod.trend: ${trendR.error ?? 'missing object'}`) }
  const trendDecoded = decodeWritingStatsTrend(trendR.value)
  if (!trendDecoded.ok || trendDecoded.value === undefined) { return err<WritingStatsSelectedPeriod>(`WritingStatsSelectedPeriod.trend: ${trendDecoded.error ?? 'decode failed'}`) }
  const trend: WritingStatsTrend = trendDecoded.value
  const verifiedTypedCharsR = reqNum(data, 'verifiedTypedChars')
  if (!verifiedTypedCharsR.ok || verifiedTypedCharsR.value === undefined) { return err<WritingStatsSelectedPeriod>(`WritingStatsSelectedPeriod.verifiedTypedChars: ${verifiedTypedCharsR.error ?? 'missing or wrong type'}`) }
  const verifiedTypedChars: number = verifiedTypedCharsR.value
  const writingDaysR = reqNum(data, 'writingDays')
  if (!writingDaysR.ok || writingDaysR.value === undefined) { return err<WritingStatsSelectedPeriod>(`WritingStatsSelectedPeriod.writingDays: ${writingDaysR.error ?? 'missing or wrong type'}`) }
  const writingDays: number = writingDaysR.value
  const value: WritingStatsSelectedPeriod = { averageCharsPerDay: averageCharsPerDay, averageCharsPerHour: averageCharsPerHour, hasMeasuredTiming: hasMeasuredTiming, heatmapDays: heatmapDays, measuredWritingSeconds: measuredWritingSeconds, preset: preset, range: range, records: records, timedHumanTypedChars: timedHumanTypedChars, totalActiveSeconds: totalActiveSeconds, totalHumanTypedChars: totalHumanTypedChars, trend: trend, verifiedTypedChars: verifiedTypedChars, writingDays: writingDays }
  return ok<WritingStatsSelectedPeriod>(value)
}

export function decodeWritingStatsTrend(data: Object): DecodeResult<WritingStatsTrend> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<WritingStatsTrend>('WritingStatsTrend: expected object')
  }
  const granularityR = reqStr(data, 'granularity')
  if (!granularityR.ok || granularityR.value === undefined) { return err<WritingStatsTrend>(`WritingStatsTrend.granularity: ${granularityR.error ?? 'missing or wrong type'}`) }
  const granularity: string = granularityR.value
  const pointsR = reqArray(data, 'points')
  if (!pointsR.ok) { return err<WritingStatsTrend>(`WritingStatsTrend.points: ${pointsR.error ?? 'invalid'}`) }
  const pointsSrc: Object[] = pointsR.value ?? []
  const points: WritingStatsTrendPoint[] = []
  {
    for (let i = 0; i < pointsSrc.length; i++) {
      const item: Object = pointsSrc[i]
      const itemR = decodeWritingStatsTrendPoint(item)
      if (!itemR.ok || itemR.value === undefined) { return err<WritingStatsTrend>(`WritingStatsTrend.points: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      points.push(itemR.value)
    }
  }
  const value: WritingStatsTrend = { granularity: granularity, points: points }
  return ok<WritingStatsTrend>(value)
}

export function decodeWritingStatsTrendPoint(data: Object): DecodeResult<WritingStatsTrendPoint> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<WritingStatsTrendPoint>('WritingStatsTrendPoint: expected object')
  }
  const dateR = reqStr(data, 'date')
  if (!dateR.ok || dateR.value === undefined) { return err<WritingStatsTrendPoint>(`WritingStatsTrendPoint.date: ${dateR.error ?? 'missing or wrong type'}`) }
  const date: string = dateR.value
  const humanTypedCharsR = reqNum(data, 'humanTypedChars')
  if (!humanTypedCharsR.ok || humanTypedCharsR.value === undefined) { return err<WritingStatsTrendPoint>(`WritingStatsTrendPoint.humanTypedChars: ${humanTypedCharsR.error ?? 'missing or wrong type'}`) }
  const humanTypedChars: number = humanTypedCharsR.value
  const value: WritingStatsTrendPoint = { date: date, humanTypedChars: humanTypedChars }
  return ok<WritingStatsTrendPoint>(value)
}

// </wire-generated>

// ─── 手写业务适配 ───

// #1060：Core 把共享素材与画布实例拆成不同种类，旧记录名（starMapNode /
// starMapEmbed）在 Core 反序列化时已归一化，这里同样归一化，避免 UI 两套判断。
function normalizeObjectKind(raw: string): 'project' | 'volume' | 'chapter' | 'textAnchor' |
  'namedEntry' | 'starMap' | 'nodeAsset' | 'nodeInstance' | 'embedInstance' | 'canvasAnchor' | null {
  if (raw === 'starMapNode') { return 'nodeAsset' }
  if (raw === 'starMapEmbed') { return 'embedInstance' }
  if (raw === 'project' || raw === 'volume' || raw === 'chapter' || raw === 'textAnchor' ||
    raw === 'namedEntry' || raw === 'starMap' || raw === 'nodeAsset' ||
    raw === 'nodeInstance' || raw === 'embedInstance' || raw === 'canvasAnchor') {
    return raw
  }
  return null
}

function refString(obj: Object, key: string): DecodeResult<string | null> {
  const value: Object | undefined = (obj as Record<string, Object>)[key]
  if (value === undefined || value === null) { return ok<string | null>(null) }
  if (typeof value !== 'string') { return err<string | null>(`${key}: expected string or null`) }
  return ok<string | null>(value.length > 0 ? value : null)
}

export function decodeAnnotationObjectRef(data: Object): DecodeResult<AnnotationObjectRefDto> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<AnnotationObjectRefDto>('AnnotationObjectRefDto: expected object')
  }
  const kindR = reqStr(data, 'kind')
  if (!kindR.ok || kindR.value === undefined) {
    return err<AnnotationObjectRefDto>(`kind: ${kindR.error ?? 'missing'}`)
  }
  const kind = normalizeObjectKind(kindR.value)
  if (kind === null) { return err<AnnotationObjectRefDto>(`kind: unknown value ${kindR.value}`) }
  const objectIdR = reqStr(data, 'objectId')
  if (!objectIdR.ok || objectIdR.value === undefined) {
    return err<AnnotationObjectRefDto>(`objectId: ${objectIdR.error ?? 'missing'}`)
  }
  // projectId 是 Option：全局素材域在线格式里是 null，UI 用空串表示。
  const projectIdR = refString(data, 'projectId')
  if (!projectIdR.ok) { return err<AnnotationObjectRefDto>(`projectId: ${projectIdR.error ?? 'invalid'}`) }
  const starmapIdR = refString(data, 'starmapId')
  if (!starmapIdR.ok) { return err<AnnotationObjectRefDto>(`starmapId: ${starmapIdR.error ?? 'invalid'}`) }
  const anchorIdR = refString(data, 'anchorId')
  if (!anchorIdR.ok) { return err<AnnotationObjectRefDto>(`anchorId: ${anchorIdR.error ?? 'invalid'}`) }
  const value: AnnotationObjectRefDto = {
    kind: kind,
    projectId: (projectIdR.value ?? '') as string,
    objectId: objectIdR.value
  }
  if (starmapIdR.value !== null) { value.starmapId = starmapIdR.value }
  if (anchorIdR.value !== null) { value.anchorId = anchorIdR.value }
  return ok<AnnotationObjectRefDto>(value)
}

// #1060：链接目标是 objectRef 与 canvasRoute 二选一。
export function decodeAnnotationTarget(data: Object): DecodeResult<AnnotationTargetDto> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<AnnotationTargetDto>('AnnotationTargetDto: expected object')
  }
  const rec = data as Record<string, Object>
  const rawRef: Object | undefined = rec['objectRef']
  const rawRoute: Object | undefined = rec['canvasRoute']
  const hasRef: boolean = rawRef !== undefined && rawRef !== null
  const hasRoute: boolean = rawRoute !== undefined && rawRoute !== null
  if (hasRef && hasRoute) { return err<AnnotationTargetDto>('target has both objectRef and canvasRoute') }
  if (hasRef) {
    const decoded = decodeAnnotationObjectRef(rawRef as Object)
    if (!decoded.ok || decoded.value === undefined) {
      return err<AnnotationTargetDto>(`objectRef: ${decoded.error ?? 'decode failed'}`)
    }
    const refTarget: AnnotationTargetDto = { objectRef: decoded.value }
    return ok<AnnotationTargetDto>(refTarget)
  }
  if (hasRoute) {
    const decoded = decodeStarMapTargetPath(rawRoute as Object)
    if (!decoded.ok || decoded.value === undefined) {
      return err<AnnotationTargetDto>(`canvasRoute: ${decoded.error ?? 'decode failed'}`)
    }
    const routeTarget: AnnotationTargetDto = { canvasRoute: decoded.value }
    return ok<AnnotationTargetDto>(routeTarget)
  }
  return err<AnnotationTargetDto>('target has neither objectRef nor canvasRoute')
}

// internally tagged enum：线格式 `{"kind":"global"}` / `{"kind":"project","projectId":"..."}`。
export function decodeStarMapAssetScope(data: Object): DecodeResult<StarMapAssetScope> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapAssetScope>('StarMapAssetScope: expected object')
  }
  const kindR = reqStr(data, 'kind')
  if (!kindR.ok || kindR.value === undefined) {
    return err<StarMapAssetScope>(`kind: ${kindR.error ?? 'missing'}`)
  }
  if (kindR.value === 'global') {
    const globalScope: StarMapAssetScope = { kind: 'global' }
    return ok<StarMapAssetScope>(globalScope)
  }
  if (kindR.value !== 'project') {
    return err<StarMapAssetScope>(`kind: unknown value ${kindR.value}`)
  }
  const projectIdR = reqStr(data, 'projectId')
  if (!projectIdR.ok || projectIdR.value === undefined) {
    return err<StarMapAssetScope>(`projectId: ${projectIdR.error ?? 'missing'}`)
  }
  const projectScope: StarMapAssetScope = { kind: 'project', projectId: projectIdR.value }
  return ok<StarMapAssetScope>(projectScope)
}

// internally tagged enum：`{"type":"git_https",...}` / `{"type":"github",...}`。
// ArkTS 侧接口把变体字段并成可选字段，运行时按 type 校验必填集合。
export function decodeProviderConfig(data: Object): DecodeResult<ProviderConfig> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<ProviderConfig>('ProviderConfig: expected object')
  }
  const typeR = reqStr(data, 'type')
  if (!typeR.ok || typeR.value === undefined) {
    return err<ProviderConfig>(`type: ${typeR.error ?? 'missing'}`)
  }
  if (typeR.value !== 'git_https' && typeR.value !== 'github') {
    return err<ProviderConfig>(`type: unknown value ${typeR.value}`)
  }
  const remoteUrlR = reqStr(data, 'remote_url')
  if (!remoteUrlR.ok || remoteUrlR.value === undefined) {
    return err<ProviderConfig>(`remote_url: ${remoteUrlR.error ?? 'missing'}`)
  }
  const branchR = reqStr(data, 'branch')
  if (!branchR.ok || branchR.value === undefined) {
    return err<ProviderConfig>(`branch: ${branchR.error ?? 'missing'}`)
  }
  const usernameR = reqStr(data, 'username')
  if (!usernameR.ok || usernameR.value === undefined) {
    return err<ProviderConfig>(`username: ${usernameR.error ?? 'missing'}`)
  }
  const value: ProviderConfig = {
    type: typeR.value,
    remote_url: remoteUrlR.value,
    branch: branchR.value,
    username: usernameR.value
  }
  if (typeR.value === 'github') {
    const transportR = reqStr(data, 'transport')
    if (!transportR.ok || transportR.value === undefined) {
      return err<ProviderConfig>(`transport: ${transportR.error ?? 'missing'}`)
    }
    value.transport = transportR.value
  }
  return ok<ProviderConfig>(value)
}

export function decodeProviderSecrets(data: Object): DecodeResult<ProviderSecrets> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<ProviderSecrets>('ProviderSecrets: expected object')
  }
  const typeR = reqStr(data, 'type')
  if (!typeR.ok || typeR.value === undefined) {
    return err<ProviderSecrets>(`type: ${typeR.error ?? 'missing'}`)
  }
  if (typeR.value === 'git_https') {
    const secretR = reqStr(data, 'secret')
    if (!secretR.ok || secretR.value === undefined) {
      return err<ProviderSecrets>(`secret: ${secretR.error ?? 'missing'}`)
    }
    const gitSecrets: ProviderSecrets = { type: 'git_https', secret: secretR.value }
    return ok<ProviderSecrets>(gitSecrets)
  }
  if (typeR.value === 'github') {
    const tokenR = reqStr(data, 'token')
    if (!tokenR.ok || tokenR.value === undefined) {
      return err<ProviderSecrets>(`token: ${tokenR.error ?? 'missing'}`)
    }
    const githubSecrets: ProviderSecrets = { type: 'github', token: tokenR.value }
    return ok<ProviderSecrets>(githubSecrets)
  }
  return err<ProviderSecrets>(`type: unknown value ${typeR.value}`)
}

// #1060 / #1073：节点本体遵守“共享素材 + 画布实例”两段身份。Core 现在恒发
// assetId / definitionRevision；旧数据缺 historical 字段时按空串 / 0 兼容，
// assetId 为空再读旧字段 targetNodeId（只读兼容，不写回）。
export function decodeStarMapNode(data: Object): DecodeResult<StarMapNode> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapNode>('StarMapNode: expected object')
  }
  const idR = reqStr(data, 'id')
  if (!idR.ok || idR.value === undefined) { return err<StarMapNode>(`id: ${idR.error ?? 'missing'}`) }
  const titleR = reqStr(data, 'title')
  if (!titleR.ok || titleR.value === undefined) { return err<StarMapNode>(`title: ${titleR.error ?? 'missing'}`) }
  const kindR = reqStr(data, 'kind')
  if (!kindR.ok || kindR.value === undefined) { return err<StarMapNode>(`kind: ${kindR.error ?? 'missing'}`) }
  const createdAtR = reqNum(data, 'createdAt')
  if (!createdAtR.ok || createdAtR.value === undefined) { return err<StarMapNode>(`createdAt: ${createdAtR.error ?? 'missing'}`) }
  const updatedAtR = reqNum(data, 'updatedAt')
  if (!updatedAtR.ok || updatedAtR.value === undefined) { return err<StarMapNode>(`updatedAt: ${updatedAtR.error ?? 'missing'}`) }

  const contentObjR = reqObj(data, 'content')
  if (!contentObjR.ok || contentObjR.value === undefined) { return err<StarMapNode>(`content: ${contentObjR.error ?? 'missing'}`) }
  const contentR = decodeStarMapNodeContent(contentObjR.value)
  if (!contentR.ok || contentR.value === undefined) { return err<StarMapNode>(`content: ${contentR.error ?? 'decode failed'}`) }

  const anchorsArrR = reqArray(data, 'anchors')
  if (!anchorsArrR.ok || anchorsArrR.value === undefined) { return err<StarMapNode>(`anchors: ${anchorsArrR.error ?? 'missing'}`) }
  const anchors: StarMapAnchor[] = []
  for (let i = 0; i < anchorsArrR.value.length; i++) {
    const aR = decodeStarMapAnchor(anchorsArrR.value[i])
    if (!aR.ok || aR.value === undefined) { return err<StarMapNode>(`anchors[${i}]: ${aR.error ?? 'decode failed'}`) }
    anchors.push(aR.value)
  }

  const positionObjR = reqObj(data, 'position')
  if (!positionObjR.ok || positionObjR.value === undefined) { return err<StarMapNode>(`position: ${positionObjR.error ?? 'missing'}`) }
  const posX = reqNum(positionObjR.value, 'x')
  const posY = reqNum(positionObjR.value, 'y')
  if (!posX.ok || posX.value === undefined || !posY.ok || posY.value === undefined) {
    return err<StarMapNode>('position: x/y missing or not number')
  }
  const position: StarMapPoint = { x: posX.value, y: posY.value }

  const styleObjR = reqObj(data, 'style')
  if (!styleObjR.ok || styleObjR.value === undefined) { return err<StarMapNode>(`style: ${styleObjR.error ?? 'missing'}`) }
  const fillColorR = nullStr(styleObjR.value, 'fillColor')
  if (!fillColorR.ok) { return err<StarMapNode>(`style.fillColor: ${fillColorR.error ?? 'invalid'}`) }
  const style: StarMapNodeStyle = { fillColor: fillColorR.value ?? null }

  const provenanceObjR = reqObj(data, 'provenance')
  if (!provenanceObjR.ok || provenanceObjR.value === undefined) { return err<StarMapNode>(`provenance: ${provenanceObjR.error ?? 'missing'}`) }
  const provenanceR = decodeStarMapProvenance(provenanceObjR.value)
  if (!provenanceR.ok || provenanceR.value === undefined) { return err<StarMapNode>(`provenance: ${provenanceR.error ?? 'decode failed'}`) }

  const assetIdR = reqStr(data, 'assetId')
  const targetNodeIdR = reqStr(data, 'targetNodeId')
  const assetId: string = assetIdR.ok && assetIdR.value !== undefined && assetIdR.value.length > 0
    ? assetIdR.value
    : (targetNodeIdR.ok && targetNodeIdR.value !== undefined ? targetNodeIdR.value : '')
  const definitionRevisionR = reqNum(data, 'definitionRevision')
  const definitionRevision: number = definitionRevisionR.ok && definitionRevisionR.value !== undefined
    ? definitionRevisionR.value
    : 0

  const portalObjR = nullObj(data, 'portal')
  if (!portalObjR.ok) { return err<StarMapNode>(`portal: ${portalObjR.error ?? 'invalid'}`) }
  let portal: StarMapPortal | null = null
  if (portalObjR.value !== null && portalObjR.value !== undefined) {
    const portalR = decodeStarMapPortal(portalObjR.value)
    if (!portalR.ok || portalR.value === undefined) { return err<StarMapNode>(`portal: ${portalR.error ?? 'decode failed'}`) }
    portal = portalR.value
  }

  const payloadR = nullStr(data, 'payload')
  if (!payloadR.ok) { return err<StarMapNode>(`payload: ${payloadR.error ?? 'invalid'}`) }

  const value: StarMapNode = {
    id: idR.value,
    assetId: assetId,
    title: titleR.value,
    kind: kindR.value as NodeType,
    payload: payloadR.value ?? null,
    content: contentR.value,
    anchors: anchors,
    portal: portal,
    position: position,
    style: style,
    provenance: provenanceR.value,
    createdAt: createdAtR.value,
    updatedAt: updatedAtR.value,
    definitionRevision: definitionRevision
  }
  return ok<StarMapNode>(value)
}
