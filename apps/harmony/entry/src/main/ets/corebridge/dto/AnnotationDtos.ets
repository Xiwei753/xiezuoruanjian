// 标注与链接线路 DTO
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
import { StarMapTargetPath } from './StarMapDtos'


export interface AnnotationAutoMatchDto {
  candidates: AnnotationObjectRefDto[]
  endByte: number
  entryIds: string[]
  matchedText: string
  startByte: number
}


export interface AnnotationEditDto {
  newEndByte: number
  newStartByte: number
  oldEndByte: number
  oldStartByte: number
}


export type AnnotationLinkOrigin = 'manual'


export interface AnnotationLinkResolutionDto {
  state: AnnotationLinkResolutionState
  target: AnnotationTargetDto
}


export type AnnotationLinkResolutionState = 'exists' | 'missing' | 'projectNotDownloaded'


export interface AnnotationNamedEntryDto {
  aliases: string[]
  autoLinkEnabled: boolean
  canonicalName: string
  confirmedMisspellings: string[]
  deletedAtMs: number | null
  entryId: string
  projectId: string
  updatedAtMs: number
}


export type AnnotationObjectKind = 'project' | 'volume' | 'chapter' | 'textAnchor' | 'namedEntry' | 'starMap' | 'nodeAsset' | 'nodeInstance' | 'embedInstance' | 'canvasAnchor'


export interface AnnotationObjectLinkDto {
  createdAtMs: number
  deletedAtMs: number | null
  label: string | null
  linkId: string
  origin: AnnotationLinkOrigin
  source: AnnotationObjectRefDto
  target: AnnotationTargetDto
  updatedAtMs: number
}


export interface AnnotationObjectRefDto {
  anchorId: string | null
  kind: AnnotationObjectKind
  objectId: string
  projectId: string | null
  starmapId: string | null
}


export interface AnnotationTagBindingDto {
  bindingId: string
  deletedAtMs: number | null
  projectId: string
  tagId: string
  target: AnnotationObjectRefDto
  updatedAtMs: number
}


export interface AnnotationTagDto {
  color: string | null
  deletedAtMs: number | null
  name: string
  projectId: string
  tagId: string
  updatedAtMs: number
}


export interface AnnotationTargetDto {
  canvasRoute?: StarMapTargetPath
  objectRef?: AnnotationObjectRefDto
}


export interface AnnotationTextAnchorDto {
  anchorId: string
  chapterId: string
  deletedAtMs: number | null
  endByte: number
  projectId: string
  startByte: number
  updatedAtMs: number
}


export interface ChapterAnnotationsDto {
  anchors: AnnotationTextAnchorDto[]
  autoMatches: AnnotationAutoMatchDto[]
  baselineId: string
  bindings: AnnotationTagBindingDto[]
  chapterId: string
  links: AnnotationObjectLinkDto[]
  projectId: string
  textRevision: number
}

// </wire-generated>


// ─── 手写线路适配（Issue #1077） ───
//
// Core 的 AnnotationObjectRefDto 里 projectId/starmapId/anchorId 是 Option，
// 序列化时恒发 null；平台 UI 用空串/可选字段表示“没有”，由
// AnnotationWireDecoders.decodeAnnotationObjectRef 做 null→'' 归一化。
// 这里保留手工接口以避免把 null 语义扩散到所有调用点。
export interface AnnotationObjectRefDto {
  kind: AnnotationObjectKind
  projectId: string
  starmapId?: string
  anchorId?: string
  objectId: string
}

// ─── 共享节点素材引用（平台构造 helper，不是线路字段） ───

/**
 * 共享节点素材的对象引用（#1060）。
 *
 * 标签、链接按 assetId 绑定，不按画布实例 id：同一素材在多个画布上的实例
 * 共享同一份标签。调用方必须传 node.assetId。
 */
export function nodeAssetRef(projectId: string, assetId: string): AnnotationObjectRefDto {
  return { kind: 'nodeAsset', projectId: projectId, objectId: assetId }
}

