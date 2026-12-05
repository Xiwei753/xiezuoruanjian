// Project / Volume / Chapter / WritingStats 线路 DTO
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

export interface ChapterContent {
  content: string
  meta: ChapterMeta
  version: ChapterVersion
}


export interface ChapterMeta {
  createdAt: string
  hash: string
  id: string
  note: string | null
  order: number
  title: string
  updatedAt: string
  wordCount: number
}


export interface ChapterSaveReceipt {
  chapterRelativePath: string
  commitSequence: number
  contentHash: string
  contentLen: number
  metaHash: string
  pendingProjections: string[]
  transactionId: string
  updatedAt: string
  version: ChapterVersion
  wordCount: number
}


export interface ChapterVersion {
  contentSha256: string
  objectGeneration: string
  revision: number
}


export interface CurrentWritingSpeed {
  charsPerMinute: number
  charsTyped: number
  sampledAtMs: number
  windowSeconds: number
}


export interface DateRange {
  endDate: string
  startDate: string
}


export interface MoveChapterOutcome {
  historyPending: boolean
  journalToken: string
  moved: boolean
}


export interface Project {
  createdAt: string
  id: string
  title: string
  updatedAt: string
}


export interface ProjectStats {
  chapterCount: number
  totalWordCount: number
  volumeCount: number
}


export interface ProjectSummary {
  chapterCount: number
  createdAt: string
  id: string
  title: string
  totalWordCount: number
  updatedAt: string
  volumeCount: number
}


export interface ProjectTree {
  project: Project
  stats: ProjectStats
  volumes: VolumeTree[]
}


export interface ProjectWritingLifetimeStats {
  bestWritingDay: string | null
  bestWritingDayChars: number
  createdAt: string
  currentWordCount: number
  firstWrittenAt: string | null
  historyScope: string
  projectId: string
  totalHumanTypedChars: number
  writingDays: number
}


export interface SpeedCurve {
  bucketMinutes: number
  buckets: SpeedCurvePoint[]
  range: DateRange
}


export interface SpeedCurvePoint {
  charsPerMinute: number
  charsTyped: number
  endMs: number
  startMs: number
}


export interface Volume {
  createdAt: string
  id: string
  order: number
  title: string
  updatedAt: string
}


export interface VolumeTree {
  chapters: ChapterMeta[]
  volume: Volume
}


export interface WritingStats {
  daysCount: number
  range: DateRange
  totalActiveSeconds: number
  totalAiInsertedChars: number
  totalDeletedChars: number
  totalHumanTypedChars: number
  totalNetDeltaChars: number
  totalPastedChars: number
  totalSessions: number
  totalVerifiedTypedChars: number
}

// </wire-generated>


