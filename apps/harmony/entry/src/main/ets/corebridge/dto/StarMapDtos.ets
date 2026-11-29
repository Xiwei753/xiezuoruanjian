// ─── StarMap DTOs ───
// Issue #753：字段与 Core api/types/starmap/*.rs 的 DTO 一字不差对齐。
// Core DTO 是唯一数据结构，Harmony FFI 只负责搬运。
//
// 线格式约定（已逐个核对 Core 源码）：
// - 所有 struct 都是 `#[serde(rename_all = "camelCase")]`。
// - starmap DTO 里没有任何 `skip_serializing_if`，因此 Rust `Option<T>` 字段
//   一定以 `"k":null` 出现 → ArkTS 写成 `T | null`，不写成可选属性。
// - 所有 enum 都没有 `rename_all` → 线格式是 Rust 变体名原样（PascalCase）。
// - 判别式对象（content / anchorTarget / endpoint / targetDetail / pathSegment）
//   是普通 struct，字段 `#[serde(rename = "type")]`，值与 Core 里手写的字符串一致。

// ─── 节点 ───

// StarMapNodeKindDto
export type NodeType = 'Character' | 'Event' | 'Location' | 'Item' | 'Concept' | 'Theme' | 'Note'
  | 'Organization' | 'Timeline' | 'Plot' | 'Foreshadowing' | 'Chapter' | 'Custom'

// StarMapAnchorRoleDto
export type AnchorRole = 'Source' | 'Destination' | 'Reference' | 'Custom'

// StarMapSourceKindDto
export type SourceKind = 'Human' | 'Import' | 'Plugin' | 'Ai' | 'System' | 'Unknown'

// StarMapReviewStatusDto
export type ReviewStatus = 'Accepted' | 'Draft' | 'NeedsReview' | 'Rejected' | 'Unknown'

// StarMapNodeContentDto
export interface StarMapNodeContent {
  type: string  // "empty" | "inline" | "chapterRef" | "entityRef"
  summary: string | null
  body: string | null
  projectId: string | null
  volumeId: string | null
  chapterId: string | null
  rangeStart: number | null
  rangeEnd: number | null
  entityType: string | null
  entityId: string | null
}

// StarMapAnchorTargetDto
export interface StarMapAnchorTarget {
  type: string  // "chapterRange" | "project" | "volume" | "chapter" | "character" | "item"
                // | "location" | "event" | "starmap" | "custom"
  projectId: string | null
  volumeId: string | null
  chapterId: string | null
  rangeStart: number | null
  rangeEnd: number | null
  entityId: string | null
  entityType: string | null
  starmapId: string | null
  payload: string | null  // JSON 字符串，非对象
}

// StarMapAnchorDto
export interface StarMapAnchor {
  anchorId: string
  target: StarMapAnchorTarget
  label: string | null
  role: AnchorRole
}

// StarMapPathSegmentDto
export interface StarMapPathSegment {
  type: string  // "enterPortal" | "enterEmbed"
  instanceId: string | null
  nodeId: string | null
}

// StarMapResolvedPathDto — resolve_starmap_path 的返回值，finalStarmapId 是逐段穿越后真正落在的星图 ID。
export interface StarMapResolvedPath {
  finalStarmapId: string
}

// StarMapTargetDetailDto
export interface StarMapTargetDetail {
  type: string  // "starmap" | "node" | "anchor" | "chapterRange" | "entity"
  nodeId: string | null
  anchorId: string | null
  projectId: string | null
  volumeId: string | null
  chapterId: string | null
  rangeStart: number | null
  rangeEnd: number | null
  entityType: string | null
  entityId: string | null
}

// StarMapTargetPathDto
export interface StarMapTargetPath {
  starmapId: string
  segments: StarMapPathSegment[]
  target: StarMapTargetDetail
}

// StarMapPointDto
export interface StarMapPoint {
  x: number
  y: number
}

// StarMapNodeStyleDto
export interface StarMapNodeStyle {
  fillColor: string | null
}

// StarMapPortalDto
export interface StarMapPortal {
  destinationStarmapId: string
  destinationTarget: StarMapTargetDetail | null
}

// StarMapProvenanceDto
export interface StarMapProvenance {
  source: SourceKind
  sourceId: string | null
  generatedBy: string | null
  promptId: string | null
  reviewStatus: ReviewStatus
  createdFromAnchor: string | null
}

// StarMapNodeDto（#1060）
// 节点是"共享素材本体 + 画布实例投影"两段身份：
// - assetId 是共享素材 ID，标签/链接按它绑定；
// - updatedAt 只是画布实例 revision（位置等实例事实）；
// - definitionRevision 是共享内容 revision（标题/正文/样式等）。
// 旧数据没有 assetId/definitionRevision，解码器按空串/0 兼容。
// Issue #1073：旧 Core 数据里该字段可能叫 targetNodeId；解码器只读兼容
// （先读 assetId，为空再读 targetNodeId，仍为空保留空串），不改契约、不写回字段。
export interface StarMapNode {
  id: string
  assetId: string
  title: string
  kind: NodeType
  payload: string | null  // JSON 字符串，非对象
  content: StarMapNodeContent
  anchors: StarMapAnchor[]
  portal: StarMapPortal | null
  position: StarMapPoint
  style: StarMapNodeStyle
  provenance: StarMapProvenance
  createdAt: number
  updatedAt: number
  definitionRevision: number
}

// 拖动轨迹关键点（StarMapProofTrajectorySample）：只作回放显示辅助。
export interface StarMapNodeTrajectorySample {
  x: number
  y: number
}

// StarMapNodeUpdatePatch（#1060）
// 平台端更新节点时只带要改的字段：JSON.stringify 会省略 undefined，
// Core 的 StarMapNodePatchInputDto 语义是"省略 = 不改"。
// - 内容编辑：带 title/content/... 且 expectedDefinitionRevision = node.definitionRevision，不带 position；
// - 只移动：走 moveStarMapNode(position, expectedInstanceRevision = node.updatedAt)，不走本 patch。
// content 是完整 StarMapNodeContent（字段名是 type，与 Core 线格式一致）。
export interface StarMapNodeUpdatePatch {
  title?: string
  kind?: NodeType
  payload?: string | null
  content?: StarMapNodeContent
  anchors?: StarMapAnchor[]
  portal?: StarMapPortal | null
  position?: StarMapPoint
  style?: StarMapNodeStyle
  provenance?: StarMapProvenance
  expectedDefinitionRevision?: number
  trajectory?: StarMapNodeTrajectorySample[]
}

// ─── 边 ───

// StarMapEdgeKindDto
export type EdgeKind = 'Contains' | 'References' | 'AppearsIn' | 'Causes' | 'RelatedTo'
  | 'LocatedAt' | 'CharacterRelation' | 'Timeline' | 'Foreshadows' | 'Resolves'
  | 'DependsOn' | 'ConflictsWith' | 'Custom'

// StarMapEdgeDto
export interface StarMapEdge {
  id: string
  from: StarMapTargetPath
  to: StarMapTargetPath
  kind: EdgeKind
  label: string | null
  payload: string | null  // JSON 字符串，非对象
  createdAt: number
  updatedAt: number
}

// ─── 内嵌 / 链接 ───

// StarMapEmbedDto
export interface StarMapEmbed {
  instanceId: string
  targetStarmapId: string
  label: string | null
  position: StarMapPoint
  hostPath: StarMapTargetPath
  provenance: StarMapProvenance
  createdAt: number
  updatedAt: number
}

// StarMapLinkDto
export interface StarMapLink {
  linkId: string
  source: StarMapTargetPath
  target: StarMapTargetPath
  label: string | null
  createdAt: number
  updatedAt: number
}

// ─── 素材库（#1037）───

export interface StarMapAssetRef {
  kind: string  // "node" | "starmap"
  assetId: string
}

export interface StarMapAssetScope {
  kind: string  // "global" | "project"
  projectId?: string
}

export interface StarMapLibraryEntry {
  entryId: string
  parentFolderId: string | null
  scope: StarMapAssetScope
  target: StarMapAssetRef
  createdAt: number
  updatedAt: number
}

export interface StarMapLibraryFolder {
  folderId: string
  parentFolderId: string | null
  scope: StarMapAssetScope
  name: string
  createdAt: number
  updatedAt: number
}

export interface StarMapLibraryEntryView {
  entry: StarMapLibraryEntry
  title: string
}

export interface StarMapLibraryView {
  scope: StarMapAssetScope
  entries: StarMapLibraryEntryView[]
  folders: StarMapLibraryFolder[]
}

export interface StarMapAssetReference {
  target: StarMapAssetRef
  projectId: string | null
  starmapId: string
  instanceId: string
}

// ─── 图 ───

// StarMapGraphDto
export interface StarMapGraph {
  schemaVersion: number
  starmapId: string
  nodes: StarMapNode[]
  edges: StarMapEdge[]
  embeds: StarMapEmbed[]
  links: StarMapLink[]
}

// ─── 元信息 ───

// StarMapMetaDto
export interface StarMapMeta {
  starmapId: string
  title: string
  description: string
  projectId: string | null
  accentColor: string
  createdAt: number
  updatedAt: number
}

// CreateStarMapChildEmbedResultDto（Issue #802：组合操作返回新星图 + 内嵌）
export interface CreateStarmapChildEmbedResult {
  starmap: StarMapMeta
  embed: StarMapEmbed
  pending: boolean
}

// StarMapCrossLayerConnectionPlanDto（#920：跨层连线宿主规划，宿主图由 Core 决定）
// hostSegments 是宿主 Scene 相对根星图的绝对路径；from/to 已绑定 hostStarmapId。
export interface StarMapCrossLayerConnectionPlan {
  hostStarmapId: string
  hostSegments: StarMapPathSegment[]
  from: StarMapTargetPath
  to: StarMapTargetPath
}
