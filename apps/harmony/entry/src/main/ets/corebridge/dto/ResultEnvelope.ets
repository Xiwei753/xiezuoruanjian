// 标准响应信封线路 DTO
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
import { ProjectSummary } from './ProjectDtos'


export interface AppSummary {
  projects: ProjectSummary[]
  recentEdit: RecentEdit | null
}


export interface ChangedEntity {
  entityId?: string
  entityType: string
}


export interface ChapterLocation {
  chapterId: string
  projectId: string
  volumeId: string
}


export interface RecentEdit {
  chapterId: string
  projectId: string
  timestamp: string
  volumeId: string
}


export interface VolumeLocation {
  projectId: string
  volumeId: string
}


export interface WireEnvelope {
  changedEntities: ChangedEntity[]
  changedPaths: string[]
  data?: Object
  diagnosticOperationId?: string
  errorCode?: string
  failureCategory?: string
  failureStage?: string
  messageArgs?: Record<string, string>
  messageKey?: string
  rawError?: string
  success: boolean
  warnings: string[]
}

// </wire-generated>


/**
 * FFI 失败信封的额外字段。
 *
 * `writer_core::ffi::err_json` 直接拼出 `userMessage`，而标准
 * `ResultEnvelope` 序列化没有这个字段；生成块只描述后者，这里用接口扩展
 * 保留 native 错误文案，避免 `parseRawEnvelope` 丢掉 `userMessage`。
 */
export interface NativeWireEnvelope extends WireEnvelope {
  userMessage?: string
}

// ─── ArkTS 本地信封与错误码 ───
//
// 线路字段由 Rust `WireResultEnvelopeDto` 生成（生成块里的 WireEnvelope）。
// 本地 `ResultEnvelope<T>` 是 UI 形态：保留 userMessage、messageArgs（Map）等
// Core 线路没有的本地字段，由 NativeCoreModule 的单一适配函数映射。
// `data` 只在成功时出现，且必须是各域 decoder 校验过的强类型；
// decoder 不通过时 Bridge 返回 SCHEMA_MISMATCH，绝不让 undefined 流到 UI。

export interface ResultEnvelope<T> {
  success: boolean
  data?: T
  errorCode?: string
  userMessage?: string
  messageKey?: string
  messageArgs?: Map<string, string>
  rawError?: string
  diagnosticOperationId?: string
  failureStage?: string
  failureCategory?: string
  warnings?: string[]
  changedPaths?: string[]
  changedEntities?: ChangedEntity[]
}

// 前四个是 ArkTS Bridge 自己构造的（JSON 解析失败 / decoder 契约不符 /
// native 调用抛异常 / 未实现），其余必须与 Core ffi/*.rs 里 err_json 的错误码一致。
export type ErrorCode =
  | 'PARSE_ERROR'
  | 'SCHEMA_MISMATCH'
  | 'NATIVE_ERROR'
  | 'NOT_IMPLEMENTED'
  | 'APP_STATE_ERROR'
  | 'BUILTIN_THEMES_ERROR'
  | 'CHAPTER_ALREADY_EXISTS'
  | 'CHAPTER_NOT_FOUND'
  | 'DEVICE_INFO_ERROR'
  | 'EDITOR_SESSION_CLOSE_FAILED'
  | 'EDITOR_SESSION_ERROR'
  | 'EMPTY_OVERWRITE_BLOCKED'
  | 'CHAPTER_VERSION_CONFLICT'
  | 'INVALID_ARG'
  | 'INVALID_ARGUMENT'
  | 'IO_READ_ERROR'
  | 'IO_WRITE_ERROR'
  | 'PALETTE_DELETE_ERROR'
  | 'PALETTE_LIST_ERROR'
  | 'PALETTE_LOAD_ERROR'
  | 'PROJECT_ALREADY_EXISTS'
  | 'PROJECT_NOT_FOUND'
  | 'SEARCH_ERROR'
  | 'SETTINGS_INVALID'
  | 'SETTINGS_NOT_FOUND'
  | 'STARMAP_ALREADY_EXISTS'
  | 'STARMAP_ERROR'
  | 'STARMAP_NOT_FOUND'
  | 'SYNC_NETWORK_ERROR'
  | 'SYNC_STATE_ERROR'
  | 'SYNC_AUTH_FAILED'
  | 'SYNC_PERMISSION_DENIED'
  | 'SYNC_REPO_NOT_FOUND'
  | 'SYNC_CONFLICT'
  | 'SYNC_CONFIG_INVALID'
  | 'SYNC_DISK_ERROR'
  | 'SYNC_TRANSPORT_ERROR'
  | 'SYNC_PROVIDER_ERROR'
  | 'UNKNOWN_ERROR'
  | 'VOLUME_ALREADY_EXISTS'
  | 'VOLUME_NOT_FOUND'

