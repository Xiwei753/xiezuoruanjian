import { Routes, StarMapRouteParams, WorkspaceRouteParams, WritingRouteParams } from '../../../app/navigation/Routes'
import { getBridge } from '../../../app/AppContext'
import { NativeAnnotationBridge } from '../../../corebridge/native/NativeAnnotationBridge'
import { AnnotationObjectRefDto, AnnotationTargetDto } from '../../../corebridge/dto/AnnotationDtos'
import { linkObjectKindLabel } from './AnnotationLinkTargets'

export interface AnnotationLinkRoute {
  name: string
  param: StarMapRouteParams | WorkspaceRouteParams | WritingRouteParams
}

function starMapIdFor(ref: AnnotationObjectRefDto | undefined): string {
  if (ref?.kind === 'starMap') return ref.objectId
  if (ref?.kind === 'nodeInstance' || ref?.kind === 'embedInstance' || ref?.kind === 'canvasAnchor') {
    return ref.starmapId ?? ''
  }
  return ''
}

export async function annotationObjectTitle(ref: AnnotationObjectRefDto,
  annotations: NativeAnnotationBridge, label: string | null = null): Promise<string> {
  let title = label ?? ''
  if (title.length === 0) {
    const mapId = starMapIdFor(ref)
    if (ref.kind === 'starMap') {
      title = (await getBridge().getStarMap(ref.objectId)).data?.title ?? ''
    } else if (ref.kind === 'nodeInstance' || ref.kind === 'embedInstance') {
      const graph = (await getBridge().getStarMapGraph(mapId)).data
      title = ref.kind === 'nodeInstance' ? graph?.nodes.find((node) => node.id === ref.objectId)?.title ?? ''
        : graph?.embeds.find((embed) => embed.instanceId === ref.objectId)?.label ?? ''
    } else if (ref.kind === 'namedEntry') {
      const entries = await annotations.listNamedEntries(ref.projectId)
      title = entries.data?.find((entry) => entry.entryId === ref.objectId)?.canonicalName ?? ''
    } else if (ref.kind === 'project' || ref.kind === 'volume' || ref.kind === 'chapter') {
      const tree = (await getBridge().getProjectTree(ref.projectId)).data
      if (ref.kind === 'project') title = tree?.project.title ?? ''
      if (ref.kind === 'volume') {
        title = tree?.volumes.find((volume) => volume.volume.id === ref.objectId)?.volume.title ?? ''
      }
      if (ref.kind === 'chapter') {
        for (const volume of tree?.volumes ?? []) {
          const chapter = volume.chapters.find((item) => item.id === ref.objectId)
          if (chapter !== undefined) { title = chapter.title; break }
        }
      }
    }
  }
  const kind = linkObjectKindLabel(ref)
  return title.length > 0 ? `${kind}：${title}` : kind
}

export async function annotationLinkRoute(target: AnnotationTargetDto,
  annotations: NativeAnnotationBridge): Promise<AnnotationLinkRoute | null> {
  const ref = target.objectRef
  if (ref === undefined) {
    const canvas = target.canvasRoute
    if (canvas === undefined) return null
    const located = await getBridge().resolveStarMapPath(canvas.starmapId, canvas.segments)
    if (located.data === undefined) return null
    return starMapRoute(located.data.finalStarmapId, canvas.target.nodeId ?? '')
  }
  const mapId = starMapIdFor(ref)
  if (mapId.length > 0) {
    return starMapRoute(mapId, ref.kind === 'starMap' ? '' : ref.objectId, ref.kind === 'embedInstance')
  }
  if (ref.kind === 'nodeAsset') {
    const asset = await getBridge().listStarMapAssetReferences(JSON.stringify({ kind: 'node', assetId: ref.objectId }))
    const instance = asset.data?.[0]
    return instance === undefined ? null : starMapRoute(instance.starmapId, instance.instanceId)
  }
  if (ref.kind === 'textAnchor') {
    const result = await annotations.getTextAnchor(ref.projectId, ref.objectId)
    const anchor = result.data
    if (anchor === undefined || anchor === null) return null
    const param: WritingRouteParams = {
      projectId: anchor.projectId, chapterId: anchor.chapterId, searchByteStart: anchor.startByte,
      searchByteEnd: anchor.endByte, searchField: 'body'
    }
    return { name: Routes.Writing, param: param }
  }
  const tree = (await getBridge().getProjectTree(ref.projectId)).data
  if (tree === undefined) return null
  if (ref.kind === 'project' || ref.kind === 'volume') {
    const param: WorkspaceRouteParams = {
      projectId: ref.projectId, projectName: tree.project.title,
      focusVolumeId: ref.kind === 'volume' ? ref.objectId : undefined
    }
    return { name: Routes.Workspace, param: param }
  }
  if (ref.kind === 'chapter') {
    for (const volume of tree.volumes) {
      const chapter = volume.chapters.find((item) => item.id === ref.objectId)
      if (chapter === undefined) continue
      const param: WritingRouteParams = {
        projectId: ref.projectId, chapterId: chapter.id, chapterTitle: chapter.title, volumeId: volume.volume.id
      }
      return { name: Routes.Writing, param: param }
    }
  }
  return null
}

async function starMapRoute(mapId: string, focusId: string, embed: boolean = false): Promise<AnnotationLinkRoute | null> {
  const meta = await getBridge().getStarMap(mapId)
  if (!meta.success || meta.data === undefined) return null
  const param: StarMapRouteParams = {
    starmapId: mapId, starmapTitle: meta.data.title,
    focusKind: focusId.length > 0 ? (embed ? 'embed' : 'node') : undefined,
    focusId: focusId.length > 0 ? focusId : undefined
  }
  return { name: Routes.StarMap, param: param }
}
