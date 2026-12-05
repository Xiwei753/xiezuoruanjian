// 编辑器线路 DTO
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

export interface CompositionSession {
  baseRevision: number
  generation: number
  sessionId: number
}


export interface DisplayPatch {
  baseRevision: number
  insertedByteEndExclusive: number
  insertedByteStart: number
  insertedText: string
  newRevision: number
  replaceByteEndExclusive: number
  replaceByteStart: number
  resultingSelectionEnd: number
  resultingSelectionStart: number
}


export interface EditorChange {
  index: number
  kind: EditorChangeKind
  text: string
}


export enum EditorChangeKind {
  Insert = 'Insert',
  Delete = 'Delete',
}


export interface EditorChangeStatsInput {
  afterTextSha256?: string
  baseRevision?: number
  baselineText?: string | null
  beforeTextSha256?: string
  cause: EditorTransactionCause
  changes?: EditorChange[]
  chapterId: string
  deletedChars: number
  eventId?: string
  insertedChars: number
  newRevision?: number
  newSelectionAnchor?: number
  newSelectionHead?: number
  occurredAtMs?: number
  oldSelectionAnchor?: number
  oldSelectionHead?: number
  parentEventId?: string
  platform: string
  projectId: string
  sessionId?: string
  syncSourceDeviceId?: string
  volumeId: string
}


export interface EditorCompositionState {
  baseRevision: number
  generation: number
  preeditCursorUtf16: number
  preeditText: string
  replaceByteEndExclusive: number
  replaceByteStart: number
  sessionId: number
}


export interface EditorContentDelta {
  deletedChars: number
  deletedNonWhitespaceChars: number
  insertedChars: number
  insertedNonWhitespaceChars: number
}


export enum EditorEditOutcome {
  Applied = 'applied',
  AppliedWithAdjustedSelection = 'appliedWithAdjustedSelection',
  NoChange = 'noChange',
  StaleRevision = 'staleRevision',
  InvalidOffset = 'invalidOffset',
  InvalidRange = 'invalidRange',
}


export interface EditorEditResult {
  afterTextSha256: string
  baseRevision: number
  beforeTextSha256: string
  cause: EditorTransactionCause
  changes: EditorChange[]
  composition?: EditorCompositionState
  compositionSession?: CompositionSession
  contentDelta: EditorContentDelta
  displayPatches: DisplayPatch[]
  newRevision: number
  newSelectionAnchor: number
  newSelectionHead: number
  offsetMap?: OffsetMap
  oldSelectionAnchor: number
  oldSelectionHead: number
  operationKind: EditorOperationKind
  outcome: EditorEditOutcome
  transactionId: number
}


export enum EditorOperationKind {
  Insert = 'insert',
  Delete = 'delete',
  Replace = 'replace',
  CursorOnly = 'cursorOnly',
  CompositionUpdate = 'compositionUpdate',
  CompositionCommit = 'compositionCommit',
  CompositionCancel = 'compositionCancel',
  Load = 'load',
  Format = 'format',
}


export interface EditorSessionSnapshot {
  chapterId: string
  composition?: EditorCompositionState
  cursor: number
  generation: number
  revision: number
  selectionAnchor: number
  text: string
}


export enum EditorTransactionCause {
  Typing = 'Typing',
  Delete = 'Delete',
  ImeComposition = 'ImeComposition',
  TypingCommit = 'TypingCommit',
  Paste = 'Paste',
  Undo = 'Undo',
  Redo = 'Redo',
  Load = 'Load',
  Format = 'Format',
  Programmatic = 'Programmatic',
}


export interface OffsetMap {
  entries: OffsetMapEntry[]
}


export interface OffsetMapEntry {
  kind: OffsetMapKind
  length: number
  newByteOffset: number
  oldByteOffset: number
}


export enum OffsetMapKind {
  Identity = 'identity',
  Shifted = 'shifted',
}

// </wire-generated>


