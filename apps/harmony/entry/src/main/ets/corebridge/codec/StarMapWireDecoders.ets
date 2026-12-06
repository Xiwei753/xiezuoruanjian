// ─── StarMap Wire Decoders ───
// Issue #1077：本文件的 decoder 由 tools/bridge_codegen 从 Rust serde DTO 的
// Schemars 序列化契约生成；块外只保留 Core 契约无法表达的兼容逻辑。
// 不要手改生成块；改 Rust DTO 后运行：
//   cargo run --manifest-path tools/bridge_codegen/Cargo.toml -- --repo .

// 手写解码器依赖。
import { NodeType } from '../dto/StarMapDtos'

// <wire-generated>
// 本块由 tools/bridge_codegen 从 Rust serde DTO 的 Schemars 序列化契约生成。
// 不要手改 decoder：新增/修改字段只改 core/writer_core 的 Rust DTO，然后运行
//   cargo run --manifest-path tools/bridge_codegen/Cargo.toml -- --repo .
import { DecodeResult, ok, err, reqStr, optStr, reqNum, optNum, reqBool, optBool, nullStr, nullNum, nullObj, reqObj, optObj, reqArray, optArray, nullArray, reqStrArray, optStrArray, nullStrArray, reqNumArray, optNumArray, nullNumArray, decodeNumberTuple } from './WireDecodeSupport'
import { AnchorRole, CreateStarmapChildEmbedResult, EdgeKind, ReviewStatus, SourceKind, StarMapAnchor, StarMapAnchorTarget, StarMapAssetKind, StarMapAssetRef, StarMapAssetReference, StarMapAssetScope, StarMapCrossLayerConnectionPlan, StarMapEdge, StarMapEdgeRoute, StarMapEdgeRoutingPoint, StarMapEmbed, StarMapGraph, StarMapLibraryEntry, StarMapLibraryEntryView, StarMapLibraryFolder, StarMapLibraryView, StarMapLink, StarMapMeta, StarMapNode, StarMapNodeAssetBinding, StarMapNodeContent, StarMapNodeStyle, StarMapNodeTrajectorySample, StarMapPathSegment, StarMapPoint, StarMapPortal, StarMapProvenance, StarMapResolvedPath, StarMapTargetDetail, StarMapTargetPath } from '../dto/StarMapDtos'

function isAnchorRole (value: Object): boolean {
  if (typeof value !== 'string') { return false }
  const text: string = value
  return ['Source', 'Destination', 'Reference', 'Custom'].includes(text)
}

function isStarMapAssetKind (value: Object): boolean {
  if (typeof value !== 'string') { return false }
  const text: string = value
  return ['node', 'starMap'].includes(text)
}

function isEdgeKind (value: Object): boolean {
  if (typeof value !== 'string') { return false }
  const text: string = value
  return ['Contains', 'References', 'AppearsIn', 'Causes', 'RelatedTo', 'LocatedAt', 'CharacterRelation', 'Timeline', 'Foreshadows', 'Resolves', 'DependsOn', 'ConflictsWith', 'Custom'].includes(text)
}

function isReviewStatus (value: Object): boolean {
  if (typeof value !== 'string') { return false }
  const text: string = value
  return ['Accepted', 'Draft', 'NeedsReview', 'Rejected', 'Unknown'].includes(text)
}

function isSourceKind (value: Object): boolean {
  if (typeof value !== 'string') { return false }
  const text: string = value
  return ['Human', 'Import', 'Plugin', 'Ai', 'System', 'Unknown'].includes(text)
}

export function decodeCreateStarmapChildEmbedResult(data: Object): DecodeResult<CreateStarmapChildEmbedResult> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<CreateStarmapChildEmbedResult>('CreateStarmapChildEmbedResult: expected object')
  }
  const embedR = reqObj(data, 'embed')
  if (!embedR.ok || embedR.value === undefined) { return err<CreateStarmapChildEmbedResult>(`CreateStarmapChildEmbedResult.embed: ${embedR.error ?? 'missing object'}`) }
  const embedDecoded = decodeStarMapEmbed(embedR.value)
  if (!embedDecoded.ok || embedDecoded.value === undefined) { return err<CreateStarmapChildEmbedResult>(`CreateStarmapChildEmbedResult.embed: ${embedDecoded.error ?? 'decode failed'}`) }
  const embed: StarMapEmbed = embedDecoded.value
  const pendingR = reqBool(data, 'pending')
  if (!pendingR.ok || pendingR.value === undefined) { return err<CreateStarmapChildEmbedResult>(`CreateStarmapChildEmbedResult.pending: ${pendingR.error ?? 'missing or wrong type'}`) }
  const pending: boolean = pendingR.value
  const starmapR = reqObj(data, 'starmap')
  if (!starmapR.ok || starmapR.value === undefined) { return err<CreateStarmapChildEmbedResult>(`CreateStarmapChildEmbedResult.starmap: ${starmapR.error ?? 'missing object'}`) }
  const starmapDecoded = decodeStarMapMeta(starmapR.value)
  if (!starmapDecoded.ok || starmapDecoded.value === undefined) { return err<CreateStarmapChildEmbedResult>(`CreateStarmapChildEmbedResult.starmap: ${starmapDecoded.error ?? 'decode failed'}`) }
  const starmap: StarMapMeta = starmapDecoded.value
  const value: CreateStarmapChildEmbedResult = { embed: embed, pending: pending, starmap: starmap }
  return ok<CreateStarmapChildEmbedResult>(value)
}

export function decodeStarMapAnchor(data: Object): DecodeResult<StarMapAnchor> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapAnchor>('StarMapAnchor: expected object')
  }
  const anchorIdR = reqStr(data, 'anchorId')
  if (!anchorIdR.ok || anchorIdR.value === undefined) { return err<StarMapAnchor>(`StarMapAnchor.anchorId: ${anchorIdR.error ?? 'missing or wrong type'}`) }
  const anchorId: string = anchorIdR.value
  const labelR = nullStr(data, 'label')
  if (!labelR.ok) { return err<StarMapAnchor>(`StarMapAnchor.label: ${labelR.error ?? 'invalid'}`) }
  const label: string | null = labelR.value ?? null
  const roleR = reqStr(data, 'role')
  if (!roleR.ok || roleR.value === undefined) { return err<StarMapAnchor>(`StarMapAnchor.role: ${roleR.error ?? 'missing enum'}`) }
  if (!isAnchorRole(roleR.value)) { return err<StarMapAnchor>(`StarMapAnchor.role: unknown enum value`) }
  const role: AnchorRole = roleR.value as AnchorRole
  const targetR = reqObj(data, 'target')
  if (!targetR.ok || targetR.value === undefined) { return err<StarMapAnchor>(`StarMapAnchor.target: ${targetR.error ?? 'missing object'}`) }
  const targetDecoded = decodeStarMapAnchorTarget(targetR.value)
  if (!targetDecoded.ok || targetDecoded.value === undefined) { return err<StarMapAnchor>(`StarMapAnchor.target: ${targetDecoded.error ?? 'decode failed'}`) }
  const target: StarMapAnchorTarget = targetDecoded.value
  const value: StarMapAnchor = { anchorId: anchorId, label: label, role: role, target: target }
  return ok<StarMapAnchor>(value)
}

export function decodeStarMapAnchorTarget(data: Object): DecodeResult<StarMapAnchorTarget> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapAnchorTarget>('StarMapAnchorTarget: expected object')
  }
  const chapterIdR = nullStr(data, 'chapterId')
  if (!chapterIdR.ok) { return err<StarMapAnchorTarget>(`StarMapAnchorTarget.chapterId: ${chapterIdR.error ?? 'invalid'}`) }
  const chapterId: string | null = chapterIdR.value ?? null
  const entityIdR = nullStr(data, 'entityId')
  if (!entityIdR.ok) { return err<StarMapAnchorTarget>(`StarMapAnchorTarget.entityId: ${entityIdR.error ?? 'invalid'}`) }
  const entityId: string | null = entityIdR.value ?? null
  const entityTypeR = nullStr(data, 'entityType')
  if (!entityTypeR.ok) { return err<StarMapAnchorTarget>(`StarMapAnchorTarget.entityType: ${entityTypeR.error ?? 'invalid'}`) }
  const entityType: string | null = entityTypeR.value ?? null
  const payloadR = nullStr(data, 'payload')
  if (!payloadR.ok) { return err<StarMapAnchorTarget>(`StarMapAnchorTarget.payload: ${payloadR.error ?? 'invalid'}`) }
  const payload: string | null = payloadR.value ?? null
  const projectIdR = nullStr(data, 'projectId')
  if (!projectIdR.ok) { return err<StarMapAnchorTarget>(`StarMapAnchorTarget.projectId: ${projectIdR.error ?? 'invalid'}`) }
  const projectId: string | null = projectIdR.value ?? null
  const rangeEndR = nullNum(data, 'rangeEnd')
  if (!rangeEndR.ok) { return err<StarMapAnchorTarget>(`StarMapAnchorTarget.rangeEnd: ${rangeEndR.error ?? 'invalid'}`) }
  const rangeEnd: number | null = rangeEndR.value ?? null
  const rangeStartR = nullNum(data, 'rangeStart')
  if (!rangeStartR.ok) { return err<StarMapAnchorTarget>(`StarMapAnchorTarget.rangeStart: ${rangeStartR.error ?? 'invalid'}`) }
  const rangeStart: number | null = rangeStartR.value ?? null
  const starmapIdR = nullStr(data, 'starmapId')
  if (!starmapIdR.ok) { return err<StarMapAnchorTarget>(`StarMapAnchorTarget.starmapId: ${starmapIdR.error ?? 'invalid'}`) }
  const starmapId: string | null = starmapIdR.value ?? null
  const typeR = reqStr(data, 'type')
  if (!typeR.ok || typeR.value === undefined) { return err<StarMapAnchorTarget>(`StarMapAnchorTarget.type: ${typeR.error ?? 'missing or wrong type'}`) }
  const type: string = typeR.value
  const volumeIdR = nullStr(data, 'volumeId')
  if (!volumeIdR.ok) { return err<StarMapAnchorTarget>(`StarMapAnchorTarget.volumeId: ${volumeIdR.error ?? 'invalid'}`) }
  const volumeId: string | null = volumeIdR.value ?? null
  const value: StarMapAnchorTarget = { chapterId: chapterId, entityId: entityId, entityType: entityType, payload: payload, projectId: projectId, rangeEnd: rangeEnd, rangeStart: rangeStart, starmapId: starmapId, type: type, volumeId: volumeId }
  return ok<StarMapAnchorTarget>(value)
}

export function decodeStarMapAssetRef(data: Object): DecodeResult<StarMapAssetRef> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapAssetRef>('StarMapAssetRef: expected object')
  }
  const assetIdR = reqStr(data, 'assetId')
  if (!assetIdR.ok || assetIdR.value === undefined) { return err<StarMapAssetRef>(`StarMapAssetRef.assetId: ${assetIdR.error ?? 'missing or wrong type'}`) }
  const assetId: string = assetIdR.value
  const kindR = reqStr(data, 'kind')
  if (!kindR.ok || kindR.value === undefined) { return err<StarMapAssetRef>(`StarMapAssetRef.kind: ${kindR.error ?? 'missing enum'}`) }
  if (!isStarMapAssetKind(kindR.value)) { return err<StarMapAssetRef>(`StarMapAssetRef.kind: unknown enum value`) }
  const kind: StarMapAssetKind = kindR.value as StarMapAssetKind
  const value: StarMapAssetRef = { assetId: assetId, kind: kind }
  return ok<StarMapAssetRef>(value)
}

export function decodeStarMapAssetReference(data: Object): DecodeResult<StarMapAssetReference> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapAssetReference>('StarMapAssetReference: expected object')
  }
  const instanceIdR = reqStr(data, 'instanceId')
  if (!instanceIdR.ok || instanceIdR.value === undefined) { return err<StarMapAssetReference>(`StarMapAssetReference.instanceId: ${instanceIdR.error ?? 'missing or wrong type'}`) }
  const instanceId: string = instanceIdR.value
  const projectIdR = nullStr(data, 'projectId')
  if (!projectIdR.ok) { return err<StarMapAssetReference>(`StarMapAssetReference.projectId: ${projectIdR.error ?? 'invalid'}`) }
  const projectId: string | null = projectIdR.value ?? null
  const referenceTypeR = reqStr(data, 'referenceType')
  if (!referenceTypeR.ok || referenceTypeR.value === undefined) { return err<StarMapAssetReference>(`StarMapAssetReference.referenceType: ${referenceTypeR.error ?? 'missing or wrong type'}`) }
  const referenceType: string = referenceTypeR.value
  const starmapIdR = reqStr(data, 'starmapId')
  if (!starmapIdR.ok || starmapIdR.value === undefined) { return err<StarMapAssetReference>(`StarMapAssetReference.starmapId: ${starmapIdR.error ?? 'missing or wrong type'}`) }
  const starmapId: string = starmapIdR.value
  const targetR = reqObj(data, 'target')
  if (!targetR.ok || targetR.value === undefined) { return err<StarMapAssetReference>(`StarMapAssetReference.target: ${targetR.error ?? 'missing object'}`) }
  const targetDecoded = decodeStarMapAssetRef(targetR.value)
  if (!targetDecoded.ok || targetDecoded.value === undefined) { return err<StarMapAssetReference>(`StarMapAssetReference.target: ${targetDecoded.error ?? 'decode failed'}`) }
  const target: StarMapAssetRef = targetDecoded.value
  const value: StarMapAssetReference = { instanceId: instanceId, projectId: projectId, referenceType: referenceType, starmapId: starmapId, target: target }
  return ok<StarMapAssetReference>(value)
}

export function decodeStarMapCrossLayerConnectionPlan(data: Object): DecodeResult<StarMapCrossLayerConnectionPlan> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapCrossLayerConnectionPlan>('StarMapCrossLayerConnectionPlan: expected object')
  }
  const fromR = reqObj(data, 'from')
  if (!fromR.ok || fromR.value === undefined) { return err<StarMapCrossLayerConnectionPlan>(`StarMapCrossLayerConnectionPlan.from: ${fromR.error ?? 'missing object'}`) }
  const fromDecoded = decodeStarMapTargetPath(fromR.value)
  if (!fromDecoded.ok || fromDecoded.value === undefined) { return err<StarMapCrossLayerConnectionPlan>(`StarMapCrossLayerConnectionPlan.from: ${fromDecoded.error ?? 'decode failed'}`) }
  const from: StarMapTargetPath = fromDecoded.value
  const hostSegmentsR = reqArray(data, 'hostSegments')
  if (!hostSegmentsR.ok) { return err<StarMapCrossLayerConnectionPlan>(`StarMapCrossLayerConnectionPlan.hostSegments: ${hostSegmentsR.error ?? 'invalid'}`) }
  const hostSegmentsSrc: Object[] = hostSegmentsR.value ?? []
  const hostSegments: StarMapPathSegment[] = []
  {
    for (let i = 0; i < hostSegmentsSrc.length; i++) {
      const item: Object = hostSegmentsSrc[i]
      const itemR = decodeStarMapPathSegment(item)
      if (!itemR.ok || itemR.value === undefined) { return err<StarMapCrossLayerConnectionPlan>(`StarMapCrossLayerConnectionPlan.hostSegments: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      hostSegments.push(itemR.value)
    }
  }
  const hostStarmapIdR = reqStr(data, 'hostStarmapId')
  if (!hostStarmapIdR.ok || hostStarmapIdR.value === undefined) { return err<StarMapCrossLayerConnectionPlan>(`StarMapCrossLayerConnectionPlan.hostStarmapId: ${hostStarmapIdR.error ?? 'missing or wrong type'}`) }
  const hostStarmapId: string = hostStarmapIdR.value
  const toR = reqObj(data, 'to')
  if (!toR.ok || toR.value === undefined) { return err<StarMapCrossLayerConnectionPlan>(`StarMapCrossLayerConnectionPlan.to: ${toR.error ?? 'missing object'}`) }
  const toDecoded = decodeStarMapTargetPath(toR.value)
  if (!toDecoded.ok || toDecoded.value === undefined) { return err<StarMapCrossLayerConnectionPlan>(`StarMapCrossLayerConnectionPlan.to: ${toDecoded.error ?? 'decode failed'}`) }
  const to: StarMapTargetPath = toDecoded.value
  const value: StarMapCrossLayerConnectionPlan = { from: from, hostSegments: hostSegments, hostStarmapId: hostStarmapId, to: to }
  return ok<StarMapCrossLayerConnectionPlan>(value)
}

export function decodeStarMapEdge(data: Object): DecodeResult<StarMapEdge> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapEdge>('StarMapEdge: expected object')
  }
  const createdAtR = reqNum(data, 'createdAt')
  if (!createdAtR.ok || createdAtR.value === undefined) { return err<StarMapEdge>(`StarMapEdge.createdAt: ${createdAtR.error ?? 'missing or wrong type'}`) }
  const createdAt: number = createdAtR.value
  const fromR = reqObj(data, 'from')
  if (!fromR.ok || fromR.value === undefined) { return err<StarMapEdge>(`StarMapEdge.from: ${fromR.error ?? 'missing object'}`) }
  const fromDecoded = decodeStarMapTargetPath(fromR.value)
  if (!fromDecoded.ok || fromDecoded.value === undefined) { return err<StarMapEdge>(`StarMapEdge.from: ${fromDecoded.error ?? 'decode failed'}`) }
  const from: StarMapTargetPath = fromDecoded.value
  const idR = reqStr(data, 'id')
  if (!idR.ok || idR.value === undefined) { return err<StarMapEdge>(`StarMapEdge.id: ${idR.error ?? 'missing or wrong type'}`) }
  const id: string = idR.value
  const kindR = reqStr(data, 'kind')
  if (!kindR.ok || kindR.value === undefined) { return err<StarMapEdge>(`StarMapEdge.kind: ${kindR.error ?? 'missing enum'}`) }
  if (!isEdgeKind(kindR.value)) { return err<StarMapEdge>(`StarMapEdge.kind: unknown enum value`) }
  const kind: EdgeKind = kindR.value as EdgeKind
  const labelR = nullStr(data, 'label')
  if (!labelR.ok) { return err<StarMapEdge>(`StarMapEdge.label: ${labelR.error ?? 'invalid'}`) }
  const label: string | null = labelR.value ?? null
  const payloadR = nullStr(data, 'payload')
  if (!payloadR.ok) { return err<StarMapEdge>(`StarMapEdge.payload: ${payloadR.error ?? 'invalid'}`) }
  const payload: string | null = payloadR.value ?? null
  const toR = reqObj(data, 'to')
  if (!toR.ok || toR.value === undefined) { return err<StarMapEdge>(`StarMapEdge.to: ${toR.error ?? 'missing object'}`) }
  const toDecoded = decodeStarMapTargetPath(toR.value)
  if (!toDecoded.ok || toDecoded.value === undefined) { return err<StarMapEdge>(`StarMapEdge.to: ${toDecoded.error ?? 'decode failed'}`) }
  const to: StarMapTargetPath = toDecoded.value
  const updatedAtR = reqNum(data, 'updatedAt')
  if (!updatedAtR.ok || updatedAtR.value === undefined) { return err<StarMapEdge>(`StarMapEdge.updatedAt: ${updatedAtR.error ?? 'missing or wrong type'}`) }
  const updatedAt: number = updatedAtR.value
  const value: StarMapEdge = { createdAt: createdAt, from: from, id: id, kind: kind, label: label, payload: payload, to: to, updatedAt: updatedAt }
  return ok<StarMapEdge>(value)
}

export function decodeStarMapEdgeRoute(data: Object): DecodeResult<StarMapEdgeRoute> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapEdgeRoute>('StarMapEdgeRoute: expected object')
  }
  const idR = reqStr(data, 'id')
  if (!idR.ok || idR.value === undefined) { return err<StarMapEdgeRoute>(`StarMapEdgeRoute.id: ${idR.error ?? 'missing or wrong type'}`) }
  const id: string = idR.value
  const labelR = reqObj(data, 'label')
  if (!labelR.ok || labelR.value === undefined) { return err<StarMapEdgeRoute>(`StarMapEdgeRoute.label: ${labelR.error ?? 'missing object'}`) }
  const labelDecoded = decodeStarMapEdgeRoutingPoint(labelR.value)
  if (!labelDecoded.ok || labelDecoded.value === undefined) { return err<StarMapEdgeRoute>(`StarMapEdgeRoute.label: ${labelDecoded.error ?? 'decode failed'}`) }
  const label: StarMapEdgeRoutingPoint = labelDecoded.value
  const pointsR = reqArray(data, 'points')
  if (!pointsR.ok) { return err<StarMapEdgeRoute>(`StarMapEdgeRoute.points: ${pointsR.error ?? 'invalid'}`) }
  const pointsSrc: Object[] = pointsR.value ?? []
  const points: StarMapEdgeRoutingPoint[] = []
  {
    for (let i = 0; i < pointsSrc.length; i++) {
      const item: Object = pointsSrc[i]
      const itemR = decodeStarMapEdgeRoutingPoint(item)
      if (!itemR.ok || itemR.value === undefined) { return err<StarMapEdgeRoute>(`StarMapEdgeRoute.points: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      points.push(itemR.value)
    }
  }
  const value: StarMapEdgeRoute = { id: id, label: label, points: points }
  return ok<StarMapEdgeRoute>(value)
}

export function decodeStarMapEdgeRoutingPoint(data: Object): DecodeResult<StarMapEdgeRoutingPoint> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapEdgeRoutingPoint>('StarMapEdgeRoutingPoint: expected object')
  }
  const xR = reqNum(data, 'x')
  if (!xR.ok || xR.value === undefined) { return err<StarMapEdgeRoutingPoint>(`StarMapEdgeRoutingPoint.x: ${xR.error ?? 'missing or wrong type'}`) }
  const x: number = xR.value
  const yR = reqNum(data, 'y')
  if (!yR.ok || yR.value === undefined) { return err<StarMapEdgeRoutingPoint>(`StarMapEdgeRoutingPoint.y: ${yR.error ?? 'missing or wrong type'}`) }
  const y: number = yR.value
  const value: StarMapEdgeRoutingPoint = { x: x, y: y }
  return ok<StarMapEdgeRoutingPoint>(value)
}

export function decodeStarMapEmbed(data: Object): DecodeResult<StarMapEmbed> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapEmbed>('StarMapEmbed: expected object')
  }
  const createdAtR = reqNum(data, 'createdAt')
  if (!createdAtR.ok || createdAtR.value === undefined) { return err<StarMapEmbed>(`StarMapEmbed.createdAt: ${createdAtR.error ?? 'missing or wrong type'}`) }
  const createdAt: number = createdAtR.value
  const hostPathR = reqObj(data, 'hostPath')
  if (!hostPathR.ok || hostPathR.value === undefined) { return err<StarMapEmbed>(`StarMapEmbed.hostPath: ${hostPathR.error ?? 'missing object'}`) }
  const hostPathDecoded = decodeStarMapTargetPath(hostPathR.value)
  if (!hostPathDecoded.ok || hostPathDecoded.value === undefined) { return err<StarMapEmbed>(`StarMapEmbed.hostPath: ${hostPathDecoded.error ?? 'decode failed'}`) }
  const hostPath: StarMapTargetPath = hostPathDecoded.value
  const instanceIdR = reqStr(data, 'instanceId')
  if (!instanceIdR.ok || instanceIdR.value === undefined) { return err<StarMapEmbed>(`StarMapEmbed.instanceId: ${instanceIdR.error ?? 'missing or wrong type'}`) }
  const instanceId: string = instanceIdR.value
  const labelR = nullStr(data, 'label')
  if (!labelR.ok) { return err<StarMapEmbed>(`StarMapEmbed.label: ${labelR.error ?? 'invalid'}`) }
  const label: string | null = labelR.value ?? null
  const positionR = reqObj(data, 'position')
  if (!positionR.ok || positionR.value === undefined) { return err<StarMapEmbed>(`StarMapEmbed.position: ${positionR.error ?? 'missing object'}`) }
  const positionDecoded = decodeStarMapPoint(positionR.value)
  if (!positionDecoded.ok || positionDecoded.value === undefined) { return err<StarMapEmbed>(`StarMapEmbed.position: ${positionDecoded.error ?? 'decode failed'}`) }
  const position: StarMapPoint = positionDecoded.value
  const provenanceR = reqObj(data, 'provenance')
  if (!provenanceR.ok || provenanceR.value === undefined) { return err<StarMapEmbed>(`StarMapEmbed.provenance: ${provenanceR.error ?? 'missing object'}`) }
  const provenanceDecoded = decodeStarMapProvenance(provenanceR.value)
  if (!provenanceDecoded.ok || provenanceDecoded.value === undefined) { return err<StarMapEmbed>(`StarMapEmbed.provenance: ${provenanceDecoded.error ?? 'decode failed'}`) }
  const provenance: StarMapProvenance = provenanceDecoded.value
  const targetStarmapIdR = reqStr(data, 'targetStarmapId')
  if (!targetStarmapIdR.ok || targetStarmapIdR.value === undefined) { return err<StarMapEmbed>(`StarMapEmbed.targetStarmapId: ${targetStarmapIdR.error ?? 'missing or wrong type'}`) }
  const targetStarmapId: string = targetStarmapIdR.value
  const updatedAtR = reqNum(data, 'updatedAt')
  if (!updatedAtR.ok || updatedAtR.value === undefined) { return err<StarMapEmbed>(`StarMapEmbed.updatedAt: ${updatedAtR.error ?? 'missing or wrong type'}`) }
  const updatedAt: number = updatedAtR.value
  const value: StarMapEmbed = { createdAt: createdAt, hostPath: hostPath, instanceId: instanceId, label: label, position: position, provenance: provenance, targetStarmapId: targetStarmapId, updatedAt: updatedAt }
  return ok<StarMapEmbed>(value)
}

export function decodeStarMapGraph(data: Object): DecodeResult<StarMapGraph> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapGraph>('StarMapGraph: expected object')
  }
  const assetBindingsR = reqArray(data, 'assetBindings')
  if (!assetBindingsR.ok) { return err<StarMapGraph>(`StarMapGraph.assetBindings: ${assetBindingsR.error ?? 'invalid'}`) }
  const assetBindingsSrc: Object[] = assetBindingsR.value ?? []
  const assetBindings: StarMapNodeAssetBinding[] = []
  {
    for (let i = 0; i < assetBindingsSrc.length; i++) {
      const item: Object = assetBindingsSrc[i]
      const itemR = decodeStarMapNodeAssetBinding(item)
      if (!itemR.ok || itemR.value === undefined) { return err<StarMapGraph>(`StarMapGraph.assetBindings: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      assetBindings.push(itemR.value)
    }
  }
  const edgesR = reqArray(data, 'edges')
  if (!edgesR.ok) { return err<StarMapGraph>(`StarMapGraph.edges: ${edgesR.error ?? 'invalid'}`) }
  const edgesSrc: Object[] = edgesR.value ?? []
  const edges: StarMapEdge[] = []
  {
    for (let i = 0; i < edgesSrc.length; i++) {
      const item: Object = edgesSrc[i]
      const itemR = decodeStarMapEdge(item)
      if (!itemR.ok || itemR.value === undefined) { return err<StarMapGraph>(`StarMapGraph.edges: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      edges.push(itemR.value)
    }
  }
  const embedsR = reqArray(data, 'embeds')
  if (!embedsR.ok) { return err<StarMapGraph>(`StarMapGraph.embeds: ${embedsR.error ?? 'invalid'}`) }
  const embedsSrc: Object[] = embedsR.value ?? []
  const embeds: StarMapEmbed[] = []
  {
    for (let i = 0; i < embedsSrc.length; i++) {
      const item: Object = embedsSrc[i]
      const itemR = decodeStarMapEmbed(item)
      if (!itemR.ok || itemR.value === undefined) { return err<StarMapGraph>(`StarMapGraph.embeds: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      embeds.push(itemR.value)
    }
  }
  const linksR = reqArray(data, 'links')
  if (!linksR.ok) { return err<StarMapGraph>(`StarMapGraph.links: ${linksR.error ?? 'invalid'}`) }
  const linksSrc: Object[] = linksR.value ?? []
  const links: StarMapLink[] = []
  {
    for (let i = 0; i < linksSrc.length; i++) {
      const item: Object = linksSrc[i]
      const itemR = decodeStarMapLink(item)
      if (!itemR.ok || itemR.value === undefined) { return err<StarMapGraph>(`StarMapGraph.links: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      links.push(itemR.value)
    }
  }
  const nodesR = reqArray(data, 'nodes')
  if (!nodesR.ok) { return err<StarMapGraph>(`StarMapGraph.nodes: ${nodesR.error ?? 'invalid'}`) }
  const nodesSrc: Object[] = nodesR.value ?? []
  const nodes: StarMapNode[] = []
  {
    for (let i = 0; i < nodesSrc.length; i++) {
      const item: Object = nodesSrc[i]
      const itemR = decodeStarMapNode(item)
      if (!itemR.ok || itemR.value === undefined) { return err<StarMapGraph>(`StarMapGraph.nodes: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      nodes.push(itemR.value)
    }
  }
  const packageRevisionR = reqNum(data, 'packageRevision')
  if (!packageRevisionR.ok || packageRevisionR.value === undefined) { return err<StarMapGraph>(`StarMapGraph.packageRevision: ${packageRevisionR.error ?? 'missing or wrong type'}`) }
  const packageRevision: number = packageRevisionR.value
  const schemaVersionR = reqNum(data, 'schemaVersion')
  if (!schemaVersionR.ok || schemaVersionR.value === undefined) { return err<StarMapGraph>(`StarMapGraph.schemaVersion: ${schemaVersionR.error ?? 'missing or wrong type'}`) }
  const schemaVersion: number = schemaVersionR.value
  const starmapIdR = reqStr(data, 'starmapId')
  if (!starmapIdR.ok || starmapIdR.value === undefined) { return err<StarMapGraph>(`StarMapGraph.starmapId: ${starmapIdR.error ?? 'missing or wrong type'}`) }
  const starmapId: string = starmapIdR.value
  const value: StarMapGraph = { assetBindings: assetBindings, edges: edges, embeds: embeds, links: links, nodes: nodes, packageRevision: packageRevision, schemaVersion: schemaVersion, starmapId: starmapId }
  return ok<StarMapGraph>(value)
}

export function decodeStarMapLibraryEntry(data: Object): DecodeResult<StarMapLibraryEntry> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapLibraryEntry>('StarMapLibraryEntry: expected object')
  }
  const automaticallyAddedR = optBool(data, 'automaticallyAdded')
  if (!automaticallyAddedR.ok) { return err<StarMapLibraryEntry>(`StarMapLibraryEntry.automaticallyAdded: ${automaticallyAddedR.error ?? 'invalid'}`) }
  const automaticallyAdded: boolean | undefined = automaticallyAddedR.value
  const createdAtR = reqNum(data, 'createdAt')
  if (!createdAtR.ok || createdAtR.value === undefined) { return err<StarMapLibraryEntry>(`StarMapLibraryEntry.createdAt: ${createdAtR.error ?? 'missing or wrong type'}`) }
  const createdAt: number = createdAtR.value
  const deletedAtR = optNum(data, 'deletedAt')
  if (!deletedAtR.ok) { return err<StarMapLibraryEntry>(`StarMapLibraryEntry.deletedAt: ${deletedAtR.error ?? 'invalid'}`) }
  const deletedAt: number | undefined = deletedAtR.value
  const entryIdR = reqStr(data, 'entryId')
  if (!entryIdR.ok || entryIdR.value === undefined) { return err<StarMapLibraryEntry>(`StarMapLibraryEntry.entryId: ${entryIdR.error ?? 'missing or wrong type'}`) }
  const entryId: string = entryIdR.value
  const parentFolderIdR = nullStr(data, 'parentFolderId')
  if (!parentFolderIdR.ok) { return err<StarMapLibraryEntry>(`StarMapLibraryEntry.parentFolderId: ${parentFolderIdR.error ?? 'invalid'}`) }
  const parentFolderId: string | null = parentFolderIdR.value ?? null
  const scopeR = reqObj(data, 'scope')
  if (!scopeR.ok || scopeR.value === undefined) { return err<StarMapLibraryEntry>(`StarMapLibraryEntry.scope: ${scopeR.error ?? 'missing object'}`) }
  const scopeDecoded = decodeStarMapAssetScope(scopeR.value)
  if (!scopeDecoded.ok || scopeDecoded.value === undefined) { return err<StarMapLibraryEntry>(`StarMapLibraryEntry.scope: ${scopeDecoded.error ?? 'decode failed'}`) }
  const scope: StarMapAssetScope = scopeDecoded.value
  const targetR = reqObj(data, 'target')
  if (!targetR.ok || targetR.value === undefined) { return err<StarMapLibraryEntry>(`StarMapLibraryEntry.target: ${targetR.error ?? 'missing object'}`) }
  const targetDecoded = decodeStarMapAssetRef(targetR.value)
  if (!targetDecoded.ok || targetDecoded.value === undefined) { return err<StarMapLibraryEntry>(`StarMapLibraryEntry.target: ${targetDecoded.error ?? 'decode failed'}`) }
  const target: StarMapAssetRef = targetDecoded.value
  const updatedAtR = reqNum(data, 'updatedAt')
  if (!updatedAtR.ok || updatedAtR.value === undefined) { return err<StarMapLibraryEntry>(`StarMapLibraryEntry.updatedAt: ${updatedAtR.error ?? 'missing or wrong type'}`) }
  const updatedAt: number = updatedAtR.value
  const value: StarMapLibraryEntry = { automaticallyAdded: automaticallyAdded, createdAt: createdAt, deletedAt: deletedAt, entryId: entryId, parentFolderId: parentFolderId, scope: scope, target: target, updatedAt: updatedAt }
  return ok<StarMapLibraryEntry>(value)
}

export function decodeStarMapLibraryEntryView(data: Object): DecodeResult<StarMapLibraryEntryView> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapLibraryEntryView>('StarMapLibraryEntryView: expected object')
  }
  const entryR = reqObj(data, 'entry')
  if (!entryR.ok || entryR.value === undefined) { return err<StarMapLibraryEntryView>(`StarMapLibraryEntryView.entry: ${entryR.error ?? 'missing object'}`) }
  const entryDecoded = decodeStarMapLibraryEntry(entryR.value)
  if (!entryDecoded.ok || entryDecoded.value === undefined) { return err<StarMapLibraryEntryView>(`StarMapLibraryEntryView.entry: ${entryDecoded.error ?? 'decode failed'}`) }
  const entry: StarMapLibraryEntry = entryDecoded.value
  const titleR = reqStr(data, 'title')
  if (!titleR.ok || titleR.value === undefined) { return err<StarMapLibraryEntryView>(`StarMapLibraryEntryView.title: ${titleR.error ?? 'missing or wrong type'}`) }
  const title: string = titleR.value
  const value: StarMapLibraryEntryView = { entry: entry, title: title }
  return ok<StarMapLibraryEntryView>(value)
}

export function decodeStarMapLibraryFolder(data: Object): DecodeResult<StarMapLibraryFolder> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapLibraryFolder>('StarMapLibraryFolder: expected object')
  }
  const createdAtR = reqNum(data, 'createdAt')
  if (!createdAtR.ok || createdAtR.value === undefined) { return err<StarMapLibraryFolder>(`StarMapLibraryFolder.createdAt: ${createdAtR.error ?? 'missing or wrong type'}`) }
  const createdAt: number = createdAtR.value
  const deletedAtR = optNum(data, 'deletedAt')
  if (!deletedAtR.ok) { return err<StarMapLibraryFolder>(`StarMapLibraryFolder.deletedAt: ${deletedAtR.error ?? 'invalid'}`) }
  const deletedAt: number | undefined = deletedAtR.value
  const folderIdR = reqStr(data, 'folderId')
  if (!folderIdR.ok || folderIdR.value === undefined) { return err<StarMapLibraryFolder>(`StarMapLibraryFolder.folderId: ${folderIdR.error ?? 'missing or wrong type'}`) }
  const folderId: string = folderIdR.value
  const nameR = reqStr(data, 'name')
  if (!nameR.ok || nameR.value === undefined) { return err<StarMapLibraryFolder>(`StarMapLibraryFolder.name: ${nameR.error ?? 'missing or wrong type'}`) }
  const name: string = nameR.value
  const parentFolderIdR = nullStr(data, 'parentFolderId')
  if (!parentFolderIdR.ok) { return err<StarMapLibraryFolder>(`StarMapLibraryFolder.parentFolderId: ${parentFolderIdR.error ?? 'invalid'}`) }
  const parentFolderId: string | null = parentFolderIdR.value ?? null
  const scopeR = reqObj(data, 'scope')
  if (!scopeR.ok || scopeR.value === undefined) { return err<StarMapLibraryFolder>(`StarMapLibraryFolder.scope: ${scopeR.error ?? 'missing object'}`) }
  const scopeDecoded = decodeStarMapAssetScope(scopeR.value)
  if (!scopeDecoded.ok || scopeDecoded.value === undefined) { return err<StarMapLibraryFolder>(`StarMapLibraryFolder.scope: ${scopeDecoded.error ?? 'decode failed'}`) }
  const scope: StarMapAssetScope = scopeDecoded.value
  const updatedAtR = reqNum(data, 'updatedAt')
  if (!updatedAtR.ok || updatedAtR.value === undefined) { return err<StarMapLibraryFolder>(`StarMapLibraryFolder.updatedAt: ${updatedAtR.error ?? 'missing or wrong type'}`) }
  const updatedAt: number = updatedAtR.value
  const value: StarMapLibraryFolder = { createdAt: createdAt, deletedAt: deletedAt, folderId: folderId, name: name, parentFolderId: parentFolderId, scope: scope, updatedAt: updatedAt }
  return ok<StarMapLibraryFolder>(value)
}

export function decodeStarMapLibraryView(data: Object): DecodeResult<StarMapLibraryView> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapLibraryView>('StarMapLibraryView: expected object')
  }
  const entriesR = reqArray(data, 'entries')
  if (!entriesR.ok) { return err<StarMapLibraryView>(`StarMapLibraryView.entries: ${entriesR.error ?? 'invalid'}`) }
  const entriesSrc: Object[] = entriesR.value ?? []
  const entries: StarMapLibraryEntryView[] = []
  {
    for (let i = 0; i < entriesSrc.length; i++) {
      const item: Object = entriesSrc[i]
      const itemR = decodeStarMapLibraryEntryView(item)
      if (!itemR.ok || itemR.value === undefined) { return err<StarMapLibraryView>(`StarMapLibraryView.entries: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      entries.push(itemR.value)
    }
  }
  const foldersR = reqArray(data, 'folders')
  if (!foldersR.ok) { return err<StarMapLibraryView>(`StarMapLibraryView.folders: ${foldersR.error ?? 'invalid'}`) }
  const foldersSrc: Object[] = foldersR.value ?? []
  const folders: StarMapLibraryFolder[] = []
  {
    for (let i = 0; i < foldersSrc.length; i++) {
      const item: Object = foldersSrc[i]
      const itemR = decodeStarMapLibraryFolder(item)
      if (!itemR.ok || itemR.value === undefined) { return err<StarMapLibraryView>(`StarMapLibraryView.folders: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      folders.push(itemR.value)
    }
  }
  const scopeR = reqObj(data, 'scope')
  if (!scopeR.ok || scopeR.value === undefined) { return err<StarMapLibraryView>(`StarMapLibraryView.scope: ${scopeR.error ?? 'missing object'}`) }
  const scopeDecoded = decodeStarMapAssetScope(scopeR.value)
  if (!scopeDecoded.ok || scopeDecoded.value === undefined) { return err<StarMapLibraryView>(`StarMapLibraryView.scope: ${scopeDecoded.error ?? 'decode failed'}`) }
  const scope: StarMapAssetScope = scopeDecoded.value
  const value: StarMapLibraryView = { entries: entries, folders: folders, scope: scope }
  return ok<StarMapLibraryView>(value)
}

export function decodeStarMapLink(data: Object): DecodeResult<StarMapLink> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapLink>('StarMapLink: expected object')
  }
  const createdAtR = reqNum(data, 'createdAt')
  if (!createdAtR.ok || createdAtR.value === undefined) { return err<StarMapLink>(`StarMapLink.createdAt: ${createdAtR.error ?? 'missing or wrong type'}`) }
  const createdAt: number = createdAtR.value
  const labelR = nullStr(data, 'label')
  if (!labelR.ok) { return err<StarMapLink>(`StarMapLink.label: ${labelR.error ?? 'invalid'}`) }
  const label: string | null = labelR.value ?? null
  const linkIdR = reqStr(data, 'linkId')
  if (!linkIdR.ok || linkIdR.value === undefined) { return err<StarMapLink>(`StarMapLink.linkId: ${linkIdR.error ?? 'missing or wrong type'}`) }
  const linkId: string = linkIdR.value
  const sourceR = reqObj(data, 'source')
  if (!sourceR.ok || sourceR.value === undefined) { return err<StarMapLink>(`StarMapLink.source: ${sourceR.error ?? 'missing object'}`) }
  const sourceDecoded = decodeStarMapTargetPath(sourceR.value)
  if (!sourceDecoded.ok || sourceDecoded.value === undefined) { return err<StarMapLink>(`StarMapLink.source: ${sourceDecoded.error ?? 'decode failed'}`) }
  const source: StarMapTargetPath = sourceDecoded.value
  const targetR = reqObj(data, 'target')
  if (!targetR.ok || targetR.value === undefined) { return err<StarMapLink>(`StarMapLink.target: ${targetR.error ?? 'missing object'}`) }
  const targetDecoded = decodeStarMapTargetPath(targetR.value)
  if (!targetDecoded.ok || targetDecoded.value === undefined) { return err<StarMapLink>(`StarMapLink.target: ${targetDecoded.error ?? 'decode failed'}`) }
  const target: StarMapTargetPath = targetDecoded.value
  const updatedAtR = reqNum(data, 'updatedAt')
  if (!updatedAtR.ok || updatedAtR.value === undefined) { return err<StarMapLink>(`StarMapLink.updatedAt: ${updatedAtR.error ?? 'missing or wrong type'}`) }
  const updatedAt: number = updatedAtR.value
  const value: StarMapLink = { createdAt: createdAt, label: label, linkId: linkId, source: source, target: target, updatedAt: updatedAt }
  return ok<StarMapLink>(value)
}

export function decodeStarMapMeta(data: Object): DecodeResult<StarMapMeta> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapMeta>('StarMapMeta: expected object')
  }
  const accentColorR = reqStr(data, 'accentColor')
  if (!accentColorR.ok || accentColorR.value === undefined) { return err<StarMapMeta>(`StarMapMeta.accentColor: ${accentColorR.error ?? 'missing or wrong type'}`) }
  const accentColor: string = accentColorR.value
  const createdAtR = reqNum(data, 'createdAt')
  if (!createdAtR.ok || createdAtR.value === undefined) { return err<StarMapMeta>(`StarMapMeta.createdAt: ${createdAtR.error ?? 'missing or wrong type'}`) }
  const createdAt: number = createdAtR.value
  const descriptionR = reqStr(data, 'description')
  if (!descriptionR.ok || descriptionR.value === undefined) { return err<StarMapMeta>(`StarMapMeta.description: ${descriptionR.error ?? 'missing or wrong type'}`) }
  const description: string = descriptionR.value
  const projectIdR = nullStr(data, 'projectId')
  if (!projectIdR.ok) { return err<StarMapMeta>(`StarMapMeta.projectId: ${projectIdR.error ?? 'invalid'}`) }
  const projectId: string | null = projectIdR.value ?? null
  const starmapIdR = reqStr(data, 'starmapId')
  if (!starmapIdR.ok || starmapIdR.value === undefined) { return err<StarMapMeta>(`StarMapMeta.starmapId: ${starmapIdR.error ?? 'missing or wrong type'}`) }
  const starmapId: string = starmapIdR.value
  const titleR = reqStr(data, 'title')
  if (!titleR.ok || titleR.value === undefined) { return err<StarMapMeta>(`StarMapMeta.title: ${titleR.error ?? 'missing or wrong type'}`) }
  const title: string = titleR.value
  const updatedAtR = reqNum(data, 'updatedAt')
  if (!updatedAtR.ok || updatedAtR.value === undefined) { return err<StarMapMeta>(`StarMapMeta.updatedAt: ${updatedAtR.error ?? 'missing or wrong type'}`) }
  const updatedAt: number = updatedAtR.value
  const value: StarMapMeta = { accentColor: accentColor, createdAt: createdAt, description: description, projectId: projectId, starmapId: starmapId, title: title, updatedAt: updatedAt }
  return ok<StarMapMeta>(value)
}

export function decodeStarMapNodeAssetBinding(data: Object): DecodeResult<StarMapNodeAssetBinding> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapNodeAssetBinding>('StarMapNodeAssetBinding: expected object')
  }
  const assetIdR = reqStr(data, 'assetId')
  if (!assetIdR.ok || assetIdR.value === undefined) { return err<StarMapNodeAssetBinding>(`StarMapNodeAssetBinding.assetId: ${assetIdR.error ?? 'missing or wrong type'}`) }
  const assetId: string = assetIdR.value
  const instanceIdR = reqStr(data, 'instanceId')
  if (!instanceIdR.ok || instanceIdR.value === undefined) { return err<StarMapNodeAssetBinding>(`StarMapNodeAssetBinding.instanceId: ${instanceIdR.error ?? 'missing or wrong type'}`) }
  const instanceId: string = instanceIdR.value
  const value: StarMapNodeAssetBinding = { assetId: assetId, instanceId: instanceId }
  return ok<StarMapNodeAssetBinding>(value)
}

export function decodeStarMapNodeContent(data: Object): DecodeResult<StarMapNodeContent> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapNodeContent>('StarMapNodeContent: expected object')
  }
  const bodyR = nullStr(data, 'body')
  if (!bodyR.ok) { return err<StarMapNodeContent>(`StarMapNodeContent.body: ${bodyR.error ?? 'invalid'}`) }
  const body: string | null = bodyR.value ?? null
  const chapterIdR = nullStr(data, 'chapterId')
  if (!chapterIdR.ok) { return err<StarMapNodeContent>(`StarMapNodeContent.chapterId: ${chapterIdR.error ?? 'invalid'}`) }
  const chapterId: string | null = chapterIdR.value ?? null
  const entityIdR = nullStr(data, 'entityId')
  if (!entityIdR.ok) { return err<StarMapNodeContent>(`StarMapNodeContent.entityId: ${entityIdR.error ?? 'invalid'}`) }
  const entityId: string | null = entityIdR.value ?? null
  const entityTypeR = nullStr(data, 'entityType')
  if (!entityTypeR.ok) { return err<StarMapNodeContent>(`StarMapNodeContent.entityType: ${entityTypeR.error ?? 'invalid'}`) }
  const entityType: string | null = entityTypeR.value ?? null
  const projectIdR = nullStr(data, 'projectId')
  if (!projectIdR.ok) { return err<StarMapNodeContent>(`StarMapNodeContent.projectId: ${projectIdR.error ?? 'invalid'}`) }
  const projectId: string | null = projectIdR.value ?? null
  const rangeEndR = nullNum(data, 'rangeEnd')
  if (!rangeEndR.ok) { return err<StarMapNodeContent>(`StarMapNodeContent.rangeEnd: ${rangeEndR.error ?? 'invalid'}`) }
  const rangeEnd: number | null = rangeEndR.value ?? null
  const rangeStartR = nullNum(data, 'rangeStart')
  if (!rangeStartR.ok) { return err<StarMapNodeContent>(`StarMapNodeContent.rangeStart: ${rangeStartR.error ?? 'invalid'}`) }
  const rangeStart: number | null = rangeStartR.value ?? null
  const summaryR = nullStr(data, 'summary')
  if (!summaryR.ok) { return err<StarMapNodeContent>(`StarMapNodeContent.summary: ${summaryR.error ?? 'invalid'}`) }
  const summary: string | null = summaryR.value ?? null
  const typeR = reqStr(data, 'type')
  if (!typeR.ok || typeR.value === undefined) { return err<StarMapNodeContent>(`StarMapNodeContent.type: ${typeR.error ?? 'missing or wrong type'}`) }
  const type: string = typeR.value
  const volumeIdR = nullStr(data, 'volumeId')
  if (!volumeIdR.ok) { return err<StarMapNodeContent>(`StarMapNodeContent.volumeId: ${volumeIdR.error ?? 'invalid'}`) }
  const volumeId: string | null = volumeIdR.value ?? null
  const value: StarMapNodeContent = { body: body, chapterId: chapterId, entityId: entityId, entityType: entityType, projectId: projectId, rangeEnd: rangeEnd, rangeStart: rangeStart, summary: summary, type: type, volumeId: volumeId }
  return ok<StarMapNodeContent>(value)
}

export function decodeStarMapNodeStyle(data: Object): DecodeResult<StarMapNodeStyle> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapNodeStyle>('StarMapNodeStyle: expected object')
  }
  const fillColorR = nullStr(data, 'fillColor')
  if (!fillColorR.ok) { return err<StarMapNodeStyle>(`StarMapNodeStyle.fillColor: ${fillColorR.error ?? 'invalid'}`) }
  const fillColor: string | null = fillColorR.value ?? null
  const value: StarMapNodeStyle = { fillColor: fillColor }
  return ok<StarMapNodeStyle>(value)
}

export function decodeStarMapNodeTrajectorySample(data: Object): DecodeResult<StarMapNodeTrajectorySample> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapNodeTrajectorySample>('StarMapNodeTrajectorySample: expected object')
  }
  const offsetMsR = optNum(data, 'offsetMs')
  if (!offsetMsR.ok) { return err<StarMapNodeTrajectorySample>(`StarMapNodeTrajectorySample.offsetMs: ${offsetMsR.error ?? 'invalid'}`) }
  const offsetMs: number | undefined = offsetMsR.value
  const xR = reqNum(data, 'x')
  if (!xR.ok || xR.value === undefined) { return err<StarMapNodeTrajectorySample>(`StarMapNodeTrajectorySample.x: ${xR.error ?? 'missing or wrong type'}`) }
  const x: number = xR.value
  const yR = reqNum(data, 'y')
  if (!yR.ok || yR.value === undefined) { return err<StarMapNodeTrajectorySample>(`StarMapNodeTrajectorySample.y: ${yR.error ?? 'missing or wrong type'}`) }
  const y: number = yR.value
  const value: StarMapNodeTrajectorySample = { offsetMs: offsetMs, x: x, y: y }
  return ok<StarMapNodeTrajectorySample>(value)
}

export function decodeStarMapPathSegment(data: Object): DecodeResult<StarMapPathSegment> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapPathSegment>('StarMapPathSegment: expected object')
  }
  const instanceIdR = nullStr(data, 'instanceId')
  if (!instanceIdR.ok) { return err<StarMapPathSegment>(`StarMapPathSegment.instanceId: ${instanceIdR.error ?? 'invalid'}`) }
  const instanceId: string | null = instanceIdR.value ?? null
  const nodeIdR = nullStr(data, 'nodeId')
  if (!nodeIdR.ok) { return err<StarMapPathSegment>(`StarMapPathSegment.nodeId: ${nodeIdR.error ?? 'invalid'}`) }
  const nodeId: string | null = nodeIdR.value ?? null
  const typeR = reqStr(data, 'type')
  if (!typeR.ok || typeR.value === undefined) { return err<StarMapPathSegment>(`StarMapPathSegment.type: ${typeR.error ?? 'missing or wrong type'}`) }
  const type: string = typeR.value
  const value: StarMapPathSegment = { instanceId: instanceId, nodeId: nodeId, type: type }
  return ok<StarMapPathSegment>(value)
}

export function decodeStarMapPoint(data: Object): DecodeResult<StarMapPoint> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapPoint>('StarMapPoint: expected object')
  }
  const xR = reqNum(data, 'x')
  if (!xR.ok || xR.value === undefined) { return err<StarMapPoint>(`StarMapPoint.x: ${xR.error ?? 'missing or wrong type'}`) }
  const x: number = xR.value
  const yR = reqNum(data, 'y')
  if (!yR.ok || yR.value === undefined) { return err<StarMapPoint>(`StarMapPoint.y: ${yR.error ?? 'missing or wrong type'}`) }
  const y: number = yR.value
  const value: StarMapPoint = { x: x, y: y }
  return ok<StarMapPoint>(value)
}

export function decodeStarMapPortal(data: Object): DecodeResult<StarMapPortal> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapPortal>('StarMapPortal: expected object')
  }
  const destinationStarmapIdR = reqStr(data, 'destinationStarmapId')
  if (!destinationStarmapIdR.ok || destinationStarmapIdR.value === undefined) { return err<StarMapPortal>(`StarMapPortal.destinationStarmapId: ${destinationStarmapIdR.error ?? 'missing or wrong type'}`) }
  const destinationStarmapId: string = destinationStarmapIdR.value
  const destinationTargetR = nullObj(data, 'destinationTarget')
  if (!destinationTargetR.ok) { return err<StarMapPortal>(`StarMapPortal.destinationTarget: ${destinationTargetR.error ?? 'invalid'}`) }
  let destinationTarget: StarMapTargetDetail | null = null
  if (destinationTargetR.value !== null && destinationTargetR.value !== undefined) {
    const destinationTargetDecoded = decodeStarMapTargetDetail(destinationTargetR.value)
    if (!destinationTargetDecoded.ok || destinationTargetDecoded.value === undefined) { return err<StarMapPortal>(`StarMapPortal.destinationTarget: ${destinationTargetDecoded.error ?? 'decode failed'}`) }
    destinationTarget = destinationTargetDecoded.value
  }
  const value: StarMapPortal = { destinationStarmapId: destinationStarmapId, destinationTarget: destinationTarget }
  return ok<StarMapPortal>(value)
}

export function decodeStarMapProvenance(data: Object): DecodeResult<StarMapProvenance> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapProvenance>('StarMapProvenance: expected object')
  }
  const createdFromAnchorR = nullStr(data, 'createdFromAnchor')
  if (!createdFromAnchorR.ok) { return err<StarMapProvenance>(`StarMapProvenance.createdFromAnchor: ${createdFromAnchorR.error ?? 'invalid'}`) }
  const createdFromAnchor: string | null = createdFromAnchorR.value ?? null
  const generatedByR = nullStr(data, 'generatedBy')
  if (!generatedByR.ok) { return err<StarMapProvenance>(`StarMapProvenance.generatedBy: ${generatedByR.error ?? 'invalid'}`) }
  const generatedBy: string | null = generatedByR.value ?? null
  const promptIdR = nullStr(data, 'promptId')
  if (!promptIdR.ok) { return err<StarMapProvenance>(`StarMapProvenance.promptId: ${promptIdR.error ?? 'invalid'}`) }
  const promptId: string | null = promptIdR.value ?? null
  const reviewStatusR = reqStr(data, 'reviewStatus')
  if (!reviewStatusR.ok || reviewStatusR.value === undefined) { return err<StarMapProvenance>(`StarMapProvenance.reviewStatus: ${reviewStatusR.error ?? 'missing enum'}`) }
  if (!isReviewStatus(reviewStatusR.value)) { return err<StarMapProvenance>(`StarMapProvenance.reviewStatus: unknown enum value`) }
  const reviewStatus: ReviewStatus = reviewStatusR.value as ReviewStatus
  const sourceR = reqStr(data, 'source')
  if (!sourceR.ok || sourceR.value === undefined) { return err<StarMapProvenance>(`StarMapProvenance.source: ${sourceR.error ?? 'missing enum'}`) }
  if (!isSourceKind(sourceR.value)) { return err<StarMapProvenance>(`StarMapProvenance.source: unknown enum value`) }
  const source: SourceKind = sourceR.value as SourceKind
  const sourceIdR = nullStr(data, 'sourceId')
  if (!sourceIdR.ok) { return err<StarMapProvenance>(`StarMapProvenance.sourceId: ${sourceIdR.error ?? 'invalid'}`) }
  const sourceId: string | null = sourceIdR.value ?? null
  const value: StarMapProvenance = { createdFromAnchor: createdFromAnchor, generatedBy: generatedBy, promptId: promptId, reviewStatus: reviewStatus, source: source, sourceId: sourceId }
  return ok<StarMapProvenance>(value)
}

export function decodeStarMapResolvedPath(data: Object): DecodeResult<StarMapResolvedPath> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapResolvedPath>('StarMapResolvedPath: expected object')
  }
  const finalStarmapIdR = reqStr(data, 'finalStarmapId')
  if (!finalStarmapIdR.ok || finalStarmapIdR.value === undefined) { return err<StarMapResolvedPath>(`StarMapResolvedPath.finalStarmapId: ${finalStarmapIdR.error ?? 'missing or wrong type'}`) }
  const finalStarmapId: string = finalStarmapIdR.value
  const value: StarMapResolvedPath = { finalStarmapId: finalStarmapId }
  return ok<StarMapResolvedPath>(value)
}

export function decodeStarMapTargetDetail(data: Object): DecodeResult<StarMapTargetDetail> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapTargetDetail>('StarMapTargetDetail: expected object')
  }
  const anchorIdR = nullStr(data, 'anchorId')
  if (!anchorIdR.ok) { return err<StarMapTargetDetail>(`StarMapTargetDetail.anchorId: ${anchorIdR.error ?? 'invalid'}`) }
  const anchorId: string | null = anchorIdR.value ?? null
  const chapterIdR = nullStr(data, 'chapterId')
  if (!chapterIdR.ok) { return err<StarMapTargetDetail>(`StarMapTargetDetail.chapterId: ${chapterIdR.error ?? 'invalid'}`) }
  const chapterId: string | null = chapterIdR.value ?? null
  const entityIdR = nullStr(data, 'entityId')
  if (!entityIdR.ok) { return err<StarMapTargetDetail>(`StarMapTargetDetail.entityId: ${entityIdR.error ?? 'invalid'}`) }
  const entityId: string | null = entityIdR.value ?? null
  const entityTypeR = nullStr(data, 'entityType')
  if (!entityTypeR.ok) { return err<StarMapTargetDetail>(`StarMapTargetDetail.entityType: ${entityTypeR.error ?? 'invalid'}`) }
  const entityType: string | null = entityTypeR.value ?? null
  const nodeIdR = nullStr(data, 'nodeId')
  if (!nodeIdR.ok) { return err<StarMapTargetDetail>(`StarMapTargetDetail.nodeId: ${nodeIdR.error ?? 'invalid'}`) }
  const nodeId: string | null = nodeIdR.value ?? null
  const projectIdR = nullStr(data, 'projectId')
  if (!projectIdR.ok) { return err<StarMapTargetDetail>(`StarMapTargetDetail.projectId: ${projectIdR.error ?? 'invalid'}`) }
  const projectId: string | null = projectIdR.value ?? null
  const rangeEndR = nullNum(data, 'rangeEnd')
  if (!rangeEndR.ok) { return err<StarMapTargetDetail>(`StarMapTargetDetail.rangeEnd: ${rangeEndR.error ?? 'invalid'}`) }
  const rangeEnd: number | null = rangeEndR.value ?? null
  const rangeStartR = nullNum(data, 'rangeStart')
  if (!rangeStartR.ok) { return err<StarMapTargetDetail>(`StarMapTargetDetail.rangeStart: ${rangeStartR.error ?? 'invalid'}`) }
  const rangeStart: number | null = rangeStartR.value ?? null
  const typeR = reqStr(data, 'type')
  if (!typeR.ok || typeR.value === undefined) { return err<StarMapTargetDetail>(`StarMapTargetDetail.type: ${typeR.error ?? 'missing or wrong type'}`) }
  const type: string = typeR.value
  const volumeIdR = nullStr(data, 'volumeId')
  if (!volumeIdR.ok) { return err<StarMapTargetDetail>(`StarMapTargetDetail.volumeId: ${volumeIdR.error ?? 'invalid'}`) }
  const volumeId: string | null = volumeIdR.value ?? null
  const value: StarMapTargetDetail = { anchorId: anchorId, chapterId: chapterId, entityId: entityId, entityType: entityType, nodeId: nodeId, projectId: projectId, rangeEnd: rangeEnd, rangeStart: rangeStart, type: type, volumeId: volumeId }
  return ok<StarMapTargetDetail>(value)
}

export function decodeStarMapTargetPath(data: Object): DecodeResult<StarMapTargetPath> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapTargetPath>('StarMapTargetPath: expected object')
  }
  const segmentsR = reqArray(data, 'segments')
  if (!segmentsR.ok) { return err<StarMapTargetPath>(`StarMapTargetPath.segments: ${segmentsR.error ?? 'invalid'}`) }
  const segmentsSrc: Object[] = segmentsR.value ?? []
  const segments: StarMapPathSegment[] = []
  {
    for (let i = 0; i < segmentsSrc.length; i++) {
      const item: Object = segmentsSrc[i]
      const itemR = decodeStarMapPathSegment(item)
      if (!itemR.ok || itemR.value === undefined) { return err<StarMapTargetPath>(`StarMapTargetPath.segments: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      segments.push(itemR.value)
    }
  }
  const starmapIdR = reqStr(data, 'starmapId')
  if (!starmapIdR.ok || starmapIdR.value === undefined) { return err<StarMapTargetPath>(`StarMapTargetPath.starmapId: ${starmapIdR.error ?? 'missing or wrong type'}`) }
  const starmapId: string = starmapIdR.value
  const targetR = reqObj(data, 'target')
  if (!targetR.ok || targetR.value === undefined) { return err<StarMapTargetPath>(`StarMapTargetPath.target: ${targetR.error ?? 'missing object'}`) }
  const targetDecoded = decodeStarMapTargetDetail(targetR.value)
  if (!targetDecoded.ok || targetDecoded.value === undefined) { return err<StarMapTargetPath>(`StarMapTargetPath.target: ${targetDecoded.error ?? 'decode failed'}`) }
  const target: StarMapTargetDetail = targetDecoded.value
  const value: StarMapTargetPath = { segments: segments, starmapId: starmapId, target: target }
  return ok<StarMapTargetPath>(value)
}

// </wire-generated>

// internally tagged enum：线格式 `{"kind":"global"}` / `{"kind":"project","projectId":"..."}`。
export function decodeStarMapAssetScope(data: Object): DecodeResult<StarMapAssetScope> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapAssetScope>('StarMapAssetScope: expected object')
  }
  const kindR = reqStr(data, 'kind')
  if (!kindR.ok || kindR.value === undefined) {
    return err<StarMapAssetScope>(`kind: ${kindR.error ?? 'missing'}`)
  }
  if (kindR.value === 'global') {
    const globalScope: StarMapAssetScope = { kind: 'global' }
    return ok<StarMapAssetScope>(globalScope)
  }
  if (kindR.value !== 'project') {
    return err<StarMapAssetScope>(`kind: unknown value ${kindR.value}`)
  }
  const projectIdR = reqStr(data, 'projectId')
  if (!projectIdR.ok || projectIdR.value === undefined) {
    return err<StarMapAssetScope>(`projectId: ${projectIdR.error ?? 'missing'}`)
  }
  const projectScope: StarMapAssetScope = { kind: 'project', projectId: projectIdR.value }
  return ok<StarMapAssetScope>(projectScope)
}

// #1060 / #1073：节点本体遵守“共享素材 + 画布实例”两段身份。Core 现在恒发
// assetId / definitionRevision；旧数据缺 historical 字段时按空串 / 0 兼容，
// assetId 为空再读旧字段 targetNodeId（只读兼容，不写回）。
export function decodeStarMapNode(data: Object): DecodeResult<StarMapNode> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapNode>('StarMapNode: expected object')
  }
  const idR = reqStr(data, 'id')
  if (!idR.ok || idR.value === undefined) { return err<StarMapNode>(`id: ${idR.error ?? 'missing'}`) }
  const titleR = reqStr(data, 'title')
  if (!titleR.ok || titleR.value === undefined) { return err<StarMapNode>(`title: ${titleR.error ?? 'missing'}`) }
  const kindR = reqStr(data, 'kind')
  if (!kindR.ok || kindR.value === undefined) { return err<StarMapNode>(`kind: ${kindR.error ?? 'missing'}`) }
  const createdAtR = reqNum(data, 'createdAt')
  if (!createdAtR.ok || createdAtR.value === undefined) { return err<StarMapNode>(`createdAt: ${createdAtR.error ?? 'missing'}`) }
  const updatedAtR = reqNum(data, 'updatedAt')
  if (!updatedAtR.ok || updatedAtR.value === undefined) { return err<StarMapNode>(`updatedAt: ${updatedAtR.error ?? 'missing'}`) }

  const contentObjR = reqObj(data, 'content')
  if (!contentObjR.ok || contentObjR.value === undefined) { return err<StarMapNode>(`content: ${contentObjR.error ?? 'missing'}`) }
  const contentR = decodeStarMapNodeContent(contentObjR.value)
  if (!contentR.ok || contentR.value === undefined) { return err<StarMapNode>(`content: ${contentR.error ?? 'decode failed'}`) }

  const anchorsArrR = reqArray(data, 'anchors')
  if (!anchorsArrR.ok || anchorsArrR.value === undefined) { return err<StarMapNode>(`anchors: ${anchorsArrR.error ?? 'missing'}`) }
  const anchors: StarMapAnchor[] = []
  for (let i = 0; i < anchorsArrR.value.length; i++) {
    const aR = decodeStarMapAnchor(anchorsArrR.value[i])
    if (!aR.ok || aR.value === undefined) { return err<StarMapNode>(`anchors[${i}]: ${aR.error ?? 'decode failed'}`) }
    anchors.push(aR.value)
  }

  const positionObjR = reqObj(data, 'position')
  if (!positionObjR.ok || positionObjR.value === undefined) { return err<StarMapNode>(`position: ${positionObjR.error ?? 'missing'}`) }
  const posX = reqNum(positionObjR.value, 'x')
  const posY = reqNum(positionObjR.value, 'y')
  if (!posX.ok || posX.value === undefined || !posY.ok || posY.value === undefined) {
    return err<StarMapNode>('position: x/y missing or not number')
  }
  const position: StarMapPoint = { x: posX.value, y: posY.value }

  const styleObjR = reqObj(data, 'style')
  if (!styleObjR.ok || styleObjR.value === undefined) { return err<StarMapNode>(`style: ${styleObjR.error ?? 'missing'}`) }
  const fillColorR = nullStr(styleObjR.value, 'fillColor')
  if (!fillColorR.ok) { return err<StarMapNode>(`style.fillColor: ${fillColorR.error ?? 'invalid'}`) }
  const style: StarMapNodeStyle = { fillColor: fillColorR.value ?? null }

  const provenanceObjR = reqObj(data, 'provenance')
  if (!provenanceObjR.ok || provenanceObjR.value === undefined) { return err<StarMapNode>(`provenance: ${provenanceObjR.error ?? 'missing'}`) }
  const provenanceR = decodeStarMapProvenance(provenanceObjR.value)
  if (!provenanceR.ok || provenanceR.value === undefined) { return err<StarMapNode>(`provenance: ${provenanceR.error ?? 'decode failed'}`) }

  const assetIdR = reqStr(data, 'assetId')
  const targetNodeIdR = reqStr(data, 'targetNodeId')
  const assetId: string = assetIdR.ok && assetIdR.value !== undefined && assetIdR.value.length > 0
    ? assetIdR.value
    : (targetNodeIdR.ok && targetNodeIdR.value !== undefined ? targetNodeIdR.value : '')
  const definitionRevisionR = reqNum(data, 'definitionRevision')
  const definitionRevision: number = definitionRevisionR.ok && definitionRevisionR.value !== undefined
    ? definitionRevisionR.value
    : 0

  const portalObjR = nullObj(data, 'portal')
  if (!portalObjR.ok) { return err<StarMapNode>(`portal: ${portalObjR.error ?? 'invalid'}`) }
  let portal: StarMapPortal | null = null
  if (portalObjR.value !== null && portalObjR.value !== undefined) {
    const portalR = decodeStarMapPortal(portalObjR.value)
    if (!portalR.ok || portalR.value === undefined) { return err<StarMapNode>(`portal: ${portalR.error ?? 'decode failed'}`) }
    portal = portalR.value
  }

  const payloadR = nullStr(data, 'payload')
  if (!payloadR.ok) { return err<StarMapNode>(`payload: ${payloadR.error ?? 'invalid'}`) }

  const value: StarMapNode = {
    id: idR.value,
    assetId: assetId,
    title: titleR.value,
    kind: kindR.value as NodeType,
    payload: payloadR.value ?? null,
    content: contentR.value,
    anchors: anchors,
    portal: portal,
    position: position,
    style: style,
    provenance: provenanceR.value,
    createdAt: createdAtR.value,
    updatedAt: updatedAtR.value,
    definitionRevision: definitionRevision
  }
  return ok<StarMapNode>(value)
}
