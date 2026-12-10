// 同步线路 DTO
//
// Issue #1077：本文件的线路类型由 core/writer_core 的 Rust serde DTO 通过
// tools/bridge_codegen 生成（Schemars 序列化契约）。新增/修改字段只改 Rust DTO，
// 然后运行：
//   cargo run --manifest-path tools/bridge_codegen/Cargo.toml -- --repo .
// 生成块之外只保留平台本地语义（UI 输入类型、错误码、Map 适配等）。

// <wire-generated>
// 本块由 tools/bridge_codegen 从 Rust serde DTO 的 Schemars 序列化契约生成。
// 不要手改字段：新增/修改字段只改 core/writer_core 的 Rust DTO，然后运行
//   cargo run --manifest-path tools/bridge_codegen/Cargo.toml -- --repo .
import { ChapterVersion } from './ProjectDtos'


export interface AllSyncConflictEntry {
  conflictRevision: string
  createdAt: number
  kind: string
  path: string
  projectId: string
  projectTitle: string
  targetKind: string
}


export interface ChapterChangeReceipt {
  after: ChapterVersion | null
  before: ChapterVersion | null
  chapterId: string
  contentChanged: boolean
  deleted: boolean
  operationId: string
  projectId: string
  volumeId: string
}


export interface FullSyncDiagnosticsResult {
  diagnostics: SyncDiagnosticsResult
}


export interface FullSyncDryRunResult {
  targets: FullSyncTargetPlan[]
  totalConflicts: number
  totalIgnored: number
  totalToDeleteLocal: number
  totalToDeleteRemote: number
  totalToDownload: number
  totalToUpload: number
}


export interface FullSyncReport {
  attempted_at: number
  completed_groups: number
  failed_groups: number
  failures: FullSyncReportFailure[]
  pending_groups: number
}


export interface FullSyncReportFailure {
  detail: string
  error_category: string
  group_id: string
  message_key: string
  occurred_at: number
  path: string
  phase: string
  target_kind: string
}


export interface FullSyncResult {
  chapterChanges: ChapterChangeReceipt[]
  error: string | null
  errorCategory: string | null
  failureStage: string | null
  localContentChanged: boolean
  messageKey: string | null
  overallStatus: string
  targets: FullSyncTargetResult[]
  totalConflicts: number
  totalDownloaded: number
  totalIgnored: number
  totalLocalDeletes: number
  totalOverwritten: number
  totalRemoteDeletes: number
  totalUploaded: number
}


export interface FullSyncState {
  failed_targets: string[]
  last_attempt_time: number | null
  last_success_time: number | null
  overall_status: string
}


export interface FullSyncTargetPlan {
  plan: SyncPlan
  projectId: string | null
  remotePrefix: string
  targetKind: string
}


export interface FullSyncTargetResult {
  projectId: string | null
  remotePrefix: string
  result: SyncResult
  targetKind: string
}


export interface ProviderConfig {
  type: 'git_https' | 'github'
  branch: string
  remote_url: string
  transport?: string | null
  username: string
}


export interface ProviderSecrets {
  type: 'git_https' | 'github'
  secret?: string | null
  token?: string | null
}


export interface SyncCapability {
  blockMessageKey: string | null
  blockReasonCode: string | null
  canRun: boolean
  messageArgs: Record<string, string>
}


export interface SyncConfig {
  activeProvider: string
  autoSync: boolean
  enabled: boolean
  hasNetworkPermission: boolean
  hasNetworkStatePermission: boolean
  providerConfig: ProviderConfig | null
  syncIntervalSeconds: number
}


export interface SyncConflict {
  baseHash: string
  createdAt: number
  description: string
  kind: string
  localHash: string
  localPath: string
  remoteHash: string
  remotePath: string
  remoteSnapshotPath: string | null
}


export interface SyncConflictPreview {
  conflictRevision: string
  createdAt: number
  kind: string
  localContent: string
  mergeToken: string | null
  path: string
  remoteContent: string | null
  remoteDeleted: boolean
}


export interface SyncCurrentTarget {
  phase: string | null
  projectId: string | null
  targetRemotePrefix: string | null
}


export interface SyncDiagnosticsResult {
  authOk: boolean
  authStatus: string
  errorCategory: string
  hasNetworkPermission: boolean
  hasNetworkStatePermission: boolean
  networkOk: boolean
  networkState: string
  networkStatus: string
  providerDetails: string | null
  providerType: string
  rawError: string | null
  remoteOk: boolean
  success: boolean
}


export interface SyncOperationCounts {
  conflictCount: number
  conflicts: number
  downloaded: number
  ignored: number
  localDeleted: number
  overwritten: number
  remoteDeleted: number
  uploaded: number
}


export interface SyncOperationState {
  counts: SyncOperationCounts
  currentTarget: SyncCurrentTarget | null
  finishedTargets: number
  localContentChanged: boolean
  operationId: string
  operationKind: string
  phaseKey: string | null
  rawError: string | null
  statusCode: string
  summaryArgs: Record<string, string>
  summaryKey: string | null
  totalTargets: number
}


export interface SyncPhaseProgress {
  finished_targets: number
  phase: string | null
  total_targets: number
}


export interface SyncPlan {
  conflicts: string[]
  filesToDeleteLocal: string[]
  filesToDeleteRemote: string[]
  filesToDownload: string[]
  filesToUpload: string[]
  ignoredFiles: string[]
}


export interface SyncResult {
  conflicts: SyncConflict[]
  downloadedFiles: string[]
  error: string | null
  errorCategory: string | null
  ignoredFiles: string[]
  localDeletes: string[]
  messageKey: string | null
  overwrittenFiles: string[]
  remoteDeletes: string[]
  searchIndexRebuildError: string | null
  status: string
  uploadedFiles: string[]
}


export interface SyncSecrets {
  providerSecrets: ProviderSecrets | null
}


export interface SyncState {
  conflicts: SyncConflict[] | null
  lastError: string | null
  lastSyncTime: number | null
  status: string
}

// </wire-generated>


