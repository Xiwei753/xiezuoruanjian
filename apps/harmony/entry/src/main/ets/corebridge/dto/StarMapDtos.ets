// 星图线路 DTO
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

export type AnchorRole = 'Source' | 'Destination' | 'Reference' | 'Custom'


export interface CreateStarmapChildEmbedResult {
  embed: StarMapEmbed
  pending: boolean
  starmap: StarMapMeta
}


export type EdgeKind = 'Contains' | 'References' | 'AppearsIn' | 'Causes' | 'RelatedTo' | 'LocatedAt' | 'CharacterRelation' | 'Timeline' | 'Foreshadows' | 'Resolves' | 'DependsOn' | 'ConflictsWith' | 'Custom'


export type NodeType = 'Character' | 'Event' | 'Location' | 'Item' | 'Concept' | 'Theme' | 'Note' | 'Organization' | 'Timeline' | 'Plot' | 'Foreshadowing' | 'Chapter' | 'Custom'


export type ReviewStatus = 'Accepted' | 'Draft' | 'NeedsReview' | 'Rejected' | 'Unknown'


export type SourceKind = 'Human' | 'Import' | 'Plugin' | 'Ai' | 'System' | 'Unknown'


export interface StarMapAnchor {
  anchorId: string
  label: string | null
  role: AnchorRole
  target: StarMapAnchorTarget
}


export interface StarMapAnchorTarget {
  chapterId: string | null
  entityId: string | null
  entityType: string | null
  payload: string | null
  projectId: string | null
  rangeEnd: number | null
  rangeStart: number | null
  starmapId: string | null
  type: string
  volumeId: string | null
}


export type StarMapAssetKind = 'node' | 'starMap'


export interface StarMapAssetRef {
  assetId: string
  kind: StarMapAssetKind
}


export interface StarMapAssetReference {
  instanceId: string
  projectId: string | null
  referenceType: string
  starmapId: string
  target: StarMapAssetRef
}


export interface StarMapAssetScope {
  kind: 'global' | 'project'
  projectId?: string | null
}


export interface StarMapCrossLayerConnectionPlan {
  from: StarMapTargetPath
  hostSegments: StarMapPathSegment[]
  hostStarmapId: string
  to: StarMapTargetPath
}


export interface StarMapEdge {
  createdAt: number
  from: StarMapTargetPath
  id: string
  kind: EdgeKind
  label: string | null
  payload: string | null
  to: StarMapTargetPath
  updatedAt: number
}


export interface StarMapEdgePatch {
  from?: StarMapTargetPath | null
  kind?: EdgeKind | null
  label?: string | null
  payload?: string | null
  to?: StarMapTargetPath | null
}


export interface StarMapEdgePatchInput {
  clearLabel: boolean
  clearPayload: boolean
  from?: StarMapTargetPath | null
  kind?: EdgeKind | null
  label?: string | null
  payload?: string | null
  to?: StarMapTargetPath | null
}


export interface StarMapEdgeRoute {
  id: string
  label: StarMapEdgeRoutingPoint
  points: StarMapEdgeRoutingPoint[]
}


export interface StarMapEdgeRoutingAnchor {
  center: StarMapEdgeRoutingPoint
  halfHeight: number
  halfWidth: number
  id: string
  shape: StarMapEdgeRoutingShape
}


export interface StarMapEdgeRoutingEdge {
  from: string
  id: string
  labelHeight: number
  labelWidth: number
  to: string
}


export interface StarMapEdgeRoutingInput {
  anchors: StarMapEdgeRoutingAnchor[]
  edges: StarMapEdgeRoutingEdge[]
}


export interface StarMapEdgeRoutingPoint {
  x: number
  y: number
}


export type StarMapEdgeRoutingShape = 'rect' | 'circle'


export interface StarMapEmbed {
  createdAt: number
  hostPath: StarMapTargetPath
  instanceId: string
  label: string | null
  position: StarMapPoint
  provenance: StarMapProvenance
  targetStarmapId: string
  updatedAt: number
}


export interface StarMapEmbedPatch {
  hostPath?: StarMapTargetPath | null
  label?: string | null
  position?: StarMapPoint | null
  trajectory?: StarMapNodeTrajectorySample[]
}


export interface StarMapEmbedPatchInput {
  clearLabel?: boolean
  hostPath?: StarMapTargetPath | null
  label?: string | null
  position?: StarMapPoint | null
}


export interface StarMapGraph {
  assetBindings: StarMapNodeAssetBinding[]
  edges: StarMapEdge[]
  embeds: StarMapEmbed[]
  links: StarMapLink[]
  nodes: StarMapNode[]
  packageRevision: number
  schemaVersion: number
  starmapId: string
}


export interface StarMapLibraryEntry {
  automaticallyAdded?: boolean
  createdAt: number
  deletedAt?: number
  entryId: string
  parentFolderId: string | null
  scope: StarMapAssetScope
  target: StarMapAssetRef
  updatedAt: number
}


export interface StarMapLibraryEntryView {
  entry: StarMapLibraryEntry
  title: string
}


export interface StarMapLibraryFolder {
  createdAt: number
  deletedAt?: number
  folderId: string
  name: string
  parentFolderId: string | null
  scope: StarMapAssetScope
  updatedAt: number
}


export interface StarMapLibraryView {
  entries: StarMapLibraryEntryView[]
  folders: StarMapLibraryFolder[]
  scope: StarMapAssetScope
}


export interface StarMapLink {
  createdAt: number
  label: string | null
  linkId: string
  source: StarMapTargetPath
  target: StarMapTargetPath
  updatedAt: number
}


export interface StarMapLinkPatch {
  label?: string | null
  source?: StarMapTargetPath | null
  target?: StarMapTargetPath | null
}


export interface StarMapLinkPatchInput {
  clearLabel: boolean
  label?: string | null
  source?: StarMapTargetPath | null
  target?: StarMapTargetPath | null
}


export interface StarMapMeta {
  accentColor: string
  createdAt: number
  description: string
  projectId: string | null
  starmapId: string
  title: string
  updatedAt: number
}


export interface StarMapNode {
  anchors: StarMapAnchor[]
  assetId: string
  content: StarMapNodeContent
  createdAt: number
  definitionRevision: number
  id: string
  kind: NodeType
  payload: string | null
  portal: StarMapPortal | null
  position: StarMapPoint
  provenance: StarMapProvenance
  style: StarMapNodeStyle
  title: string
  updatedAt: number
}


export interface StarMapNodeAssetBinding {
  assetId: string
  instanceId: string
}


export interface StarMapNodeContent {
  body: string | null
  chapterId: string | null
  entityId: string | null
  entityType: string | null
  projectId: string | null
  rangeEnd: number | null
  rangeStart: number | null
  summary: string | null
  type: string
  volumeId: string | null
}


export interface StarMapNodePatchInput {
  anchors?: StarMapAnchor[] | null
  clearPayload?: boolean
  clearPortal?: boolean
  content?: StarMapNodeContent | null
  expectedDefinitionRevision?: number | null
  kind?: NodeType | null
  payload?: string | null
  portal?: StarMapPortal | null
  position?: StarMapPoint | null
  provenance?: StarMapProvenance | null
  style?: StarMapNodeStyle | null
  title?: string | null
}


export interface StarMapNodeStyle {
  fillColor: string | null
}


export interface StarMapNodeTrajectorySample {
  offsetMs?: number
  x: number
  y: number
}


export interface StarMapPathSegment {
  instanceId: string | null
  nodeId: string | null
  type: string
}


export interface StarMapPoint {
  x: number
  y: number
}


export interface StarMapPortal {
  destinationStarmapId: string
  destinationTarget: StarMapTargetDetail | null
}


export interface StarMapProvenance {
  createdFromAnchor: string | null
  generatedBy: string | null
  promptId: string | null
  reviewStatus: ReviewStatus
  source: SourceKind
  sourceId: string | null
}


export interface StarMapResolvedPath {
  finalStarmapId: string
}


export interface StarMapTargetDetail {
  anchorId: string | null
  chapterId: string | null
  entityId: string | null
  entityType: string | null
  nodeId: string | null
  projectId: string | null
  rangeEnd: number | null
  rangeStart: number | null
  type: string
  volumeId: string | null
}


export interface StarMapTargetPath {
  segments: StarMapPathSegment[]
  starmapId: string
  target: StarMapTargetDetail
}

// </wire-generated>


// ─── 平台端更新节点的 UI 输入（不是 Core 线路类型） ───
//
// Core 的 C ABI 入参是 StarMapNodePatchInputDto（clearPayload/clearPortal 语义），
// 桥接层负责把这里的“null = 清空”翻译成 clear 标志。
// 字段都是可选的：JSON.stringify 会省略 undefined，Core 视为“不改”。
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

