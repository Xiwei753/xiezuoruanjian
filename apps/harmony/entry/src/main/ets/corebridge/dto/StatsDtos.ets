// 统计页 Explorer 线路 DTO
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
import { DateRange } from './ProjectDtos'


export interface ContributionActorStats {
  actor: string
  counts: ContributionCounts
  retainedChars: number
}


export interface ContributionCounts {
  aiDirectionOperations: number
  aiInputChars: number
  aiOutputChars: number
  createdObjects: number
  deletedChars: number
  deletedObjects: number
  insertedChars: number
  linkedObjects: number
  modifiedChars: number
  operations: number
  unlinkedObjects: number
  updatedObjects: number
}


export interface ContributionDayActorStats {
  actor: string
  counts: ContributionCounts
  date: string
  entrypoints: ContributionEntrypointStats[]
  slices: ContributionSliceStats[]
  trustedOperations: number
}


export interface ContributionDayStats {
  counts: ContributionCounts
  date: string
}


export interface ContributionDeviceStats {
  counts: ContributionCounts
  deviceId: string
}


export interface ContributionEntrypointStats {
  entrypoint: string
  operations: number
}


export interface ContributionObjectTypeStats {
  counts: ContributionCounts
  objectType: string
  retainedChars: number
}


export interface ContributionSliceStats {
  counts: ContributionCounts
  hour: number
}


export interface ContributionStats {
  actors: ContributionActorStats[]
  dayActors: ContributionDayActorStats[]
  days: ContributionDayStats[]
  devices: ContributionDeviceStats[]
  historyScope: string
  objectTypes: ContributionObjectTypeStats[]
  projectId: string | null
  range: DateRange
  retainedTotalChars: number
  total: ContributionCounts
}


export interface StarMapStatsRecord {
  activeSeconds: number
  aiOperations: number
  currentChars: number
  deletedChars: number
  edgeOperations: number
  embedOperations: number
  humanOperations: number
  insertedChars: number
  linkOperations: number
  modifiedChars: number
  nodeOperations: number
  projectId: string | null
  starmapId: string
  title: string
  totalOperations: number
}


export interface StarMapStatsSummary {
  activeSeconds: number
  aiOperations: number
  currentChars: number
  deletedChars: number
  historyScope: string
  humanOperations: number
  insertedChars: number
  modifiedChars: number
  projectId: string | null
  range: DateRange
  starmaps: StarMapStatsRecord[]
  totalOperations: number
  totalRecords: number
}


export interface WritingActivitySegmentInput {
  chapterId?: string
  endAtMs: number
  eventId?: string
  pauseReason?: string
  platform?: string
  projectId: string
  sessionId: string
  starmapId?: string
  startAtMs: number
  volumeId?: string
}


export interface WritingStatsExplorer {
  contributions?: ContributionStats
  historyScope: string
  lifetime: WritingStatsLifetime
  periodCards: WritingStatsPeriodCard[]
  selected: WritingStatsSelectedPeriod
  starMap?: StarMapStatsSummary
}


export interface WritingStatsHeatmap {
  days: WritingStatsHeatmapDay[]
  endDate: string
  historyScope: string
  startDate: string
  year: number
}


export interface WritingStatsHeatmapDay {
  date: string
  humanTypedChars: number
  intensity: number
  status: string
}


export interface WritingStatsLifetime {
  averageCharsPerDay: number | null
  averageCharsPerHour: number | null
  elapsedCalendarDays: number
  firstWritingDate: string | null
  hasMeasuredTiming: boolean
  lastWritingDate: string | null
  measuredWritingSeconds: number
  timedHumanTypedChars: number
  totalHumanTypedChars: number
  verifiedTypedChars: number
  writingDays: number
}


export interface WritingStatsPeriodCard {
  averageCharsPerDay: number | null
  averageCharsPerHour: number | null
  hasMeasuredTiming: boolean
  hasSelection: boolean
  measuredWritingSeconds: number
  preset: string
  range: DateRange | null
  timedHumanTypedChars: number
  totalActiveSeconds: number
  totalHumanTypedChars: number
  verifiedTypedChars: number
  writingDays: number
}


export interface WritingStatsRecord {
  date: string | null
  endDate: string | null
  value: number | null
}


export interface WritingStatsRecords {
  bestDay: WritingStatsRecord
  fastestHour: WritingStatsRecord
  longestSession: WritingStatsRecord
  longestStreak: WritingStatsRecord
}


export interface WritingStatsSelectedPeriod {
  averageCharsPerDay: number | null
  averageCharsPerHour: number | null
  hasMeasuredTiming: boolean
  heatmapDays: WritingStatsHeatmapDay[]
  measuredWritingSeconds: number
  preset: string
  range: DateRange
  records: WritingStatsRecords
  timedHumanTypedChars: number
  totalActiveSeconds: number
  totalHumanTypedChars: number
  trend: WritingStatsTrend
  verifiedTypedChars: number
  writingDays: number
}


export interface WritingStatsTrend {
  granularity: string
  points: WritingStatsTrendPoint[]
}


export interface WritingStatsTrendPoint {
  date: string
  humanTypedChars: number
}

// </wire-generated>


// ─── 统计页 preset 固定字符串（Core WritingStatsPeriodCardDto / Selected 的 preset 取值） ───

export const STATS_PRESET_LAST_7_DAYS: string = 'last7Days'
export const STATS_PRESET_LAST_30_DAYS: string = 'last30Days'
export const STATS_PRESET_LAST_6_MONTHS: string = 'last6Months'
export const STATS_PRESET_LIFETIME: string = 'lifetime'
export const STATS_PRESET_CUSTOM: string = 'custom'

