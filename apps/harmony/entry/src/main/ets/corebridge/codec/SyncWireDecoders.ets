// ─── Sync Wire Decoders ───
// Issue #1077：本文件的 decoder 由 tools/bridge_codegen 从 Rust serde DTO 的
// Schemars 序列化契约生成；块外只保留 Core 契约无法表达的兼容逻辑。
// 不要手改生成块；改 Rust DTO 后运行：
//   cargo run --manifest-path tools/bridge_codegen/Cargo.toml -- --repo .

// <wire-generated>
// 本块由 tools/bridge_codegen 从 Rust serde DTO 的 Schemars 序列化契约生成。
// 不要手改 decoder：新增/修改字段只改 core/writer_core 的 Rust DTO，然后运行
//   cargo run --manifest-path tools/bridge_codegen/Cargo.toml -- --repo .
import { DecodeResult, ok, err, reqStr, optStr, reqNum, optNum, reqBool, optBool, nullStr, nullNum, nullObj, reqObj, optObj, reqArray, optArray, nullArray, reqStrArray, optStrArray, nullStrArray, reqNumArray, optNumArray, nullNumArray, decodeNumberTuple } from './WireDecodeSupport'
import { ChapterVersion } from '../dto/ProjectDtos'
import { AllSyncConflictEntry, ChapterChangeReceipt, FullSyncDiagnosticsResult, FullSyncDryRunResult, FullSyncReport, FullSyncReportFailure, FullSyncResult, FullSyncState, FullSyncTargetPlan, FullSyncTargetResult, ProviderConfig, ProviderSecrets, SyncCapability, SyncConfig, SyncConflict, SyncConflictPreview, SyncCurrentTarget, SyncDiagnosticsResult, SyncOperationCounts, SyncOperationState, SyncPhaseProgress, SyncPlan, SyncResult, SyncSecrets, SyncState } from '../dto/SyncDtos'
import { decodeChapterVersion } from './ProjectWireDecoders'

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

export function decodeChapterChangeReceipt(data: Object): DecodeResult<ChapterChangeReceipt> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<ChapterChangeReceipt>('ChapterChangeReceipt: expected object')
  }
  const afterR = nullObj(data, 'after')
  if (!afterR.ok) { return err<ChapterChangeReceipt>(`ChapterChangeReceipt.after: ${afterR.error ?? 'invalid'}`) }
  let after: ChapterVersion | null = null
  if (afterR.value !== null && afterR.value !== undefined) {
    const afterDecoded = decodeChapterVersion(afterR.value)
    if (!afterDecoded.ok || afterDecoded.value === undefined) { return err<ChapterChangeReceipt>(`ChapterChangeReceipt.after: ${afterDecoded.error ?? 'decode failed'}`) }
    after = afterDecoded.value
  }
  const beforeR = nullObj(data, 'before')
  if (!beforeR.ok) { return err<ChapterChangeReceipt>(`ChapterChangeReceipt.before: ${beforeR.error ?? 'invalid'}`) }
  let before: ChapterVersion | null = null
  if (beforeR.value !== null && beforeR.value !== undefined) {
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
  if (providerConfigR.value !== null && providerConfigR.value !== undefined) {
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
  if (currentTargetR.value !== null && currentTargetR.value !== undefined) {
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

export function decodeSyncPhaseProgress(data: Object): DecodeResult<SyncPhaseProgress> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<SyncPhaseProgress>('SyncPhaseProgress: expected object')
  }
  const finished_targetsR = reqNum(data, 'finished_targets')
  if (!finished_targetsR.ok || finished_targetsR.value === undefined) { return err<SyncPhaseProgress>(`SyncPhaseProgress.finished_targets: ${finished_targetsR.error ?? 'missing or wrong type'}`) }
  const finished_targets: number = finished_targetsR.value
  const phaseR = nullStr(data, 'phase')
  if (!phaseR.ok) { return err<SyncPhaseProgress>(`SyncPhaseProgress.phase: ${phaseR.error ?? 'invalid'}`) }
  const phase: string | null = phaseR.value ?? null
  const total_targetsR = reqNum(data, 'total_targets')
  if (!total_targetsR.ok || total_targetsR.value === undefined) { return err<SyncPhaseProgress>(`SyncPhaseProgress.total_targets: ${total_targetsR.error ?? 'missing or wrong type'}`) }
  const total_targets: number = total_targetsR.value
  const value: SyncPhaseProgress = { finished_targets: finished_targets, phase: phase, total_targets: total_targets }
  return ok<SyncPhaseProgress>(value)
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
  if (providerSecretsR.value !== null && providerSecretsR.value !== undefined) {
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

// </wire-generated>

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
