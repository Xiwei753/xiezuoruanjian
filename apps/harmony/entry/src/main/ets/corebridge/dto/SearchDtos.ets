// 全局搜索线路 DTO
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

export interface SearchContext {
  currentChapterId?: string | null
  currentProjectId?: string | null
  currentSettingsSection?: string | null
  currentStarmapId?: string | null
  currentVolumeId?: string | null
  originScreen?: SearchOriginScreen
}


export type SearchField = 'title' | 'body'


export type SearchOriginScreen = 'general' | 'home' | 'project' | 'writing' | 'starmap' | 'settings'


export interface SearchResult {
  byteEnd: number
  byteStart: number
  field: SearchField
  objectId: string
  path: string
  scope: SearchScope
  score: number
  summary: string
  summaryMatchRanges: number[][]
  target: SearchTarget
  title: string
}


export interface SearchResultPage {
  items: SearchResult[]
  nextCursor: string | null
}


export type SearchScope = 'chapterBody' | 'chapterTitle' | 'chapterNote' | 'projectTitle' | 'volumeTitle' | 'starmapTitle' | 'starmapNode' | 'starmapEdgeLabel' | 'starmapLink' | 'starmapEmbed' | 'annotationTag' | 'annotationEntry' | 'annotationLink' | 'setting' | 'all'


export interface SearchTarget {
  chapterId: string | null
  edgeId: string | null
  embedId: string | null
  linkId: string | null
  nodeId: string | null
  projectId: string | null
  settingKey: string | null
  settingSection: string | null
  starmapId: string | null
  volumeId: string | null
}

// </wire-generated>


