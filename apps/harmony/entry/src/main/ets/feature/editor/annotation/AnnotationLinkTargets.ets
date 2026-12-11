import { AnnotationObjectRefDto } from '../../../corebridge/dto/AnnotationDtos'
import { SearchResult } from '../../../corebridge/dto/SearchDtos'

/** 只把搜索中真正有对象引用的结果交给内核，不把设置、连线、既有链接冒充成星图。 */
export function linkableObjectForSearchResult(result: SearchResult,
  currentProjectId: string): AnnotationObjectRefDto | null {
  const target = result.target
  const projectId = target.projectId ?? currentProjectId
  const entryPrefix = `annotation:${projectId}:entry:`
  if (result.scope === 'annotationEntry' && projectId.length > 0 && result.objectId.startsWith(entryPrefix)) {
    return { kind: 'namedEntry', projectId: projectId, objectId: result.objectId.substring(entryPrefix.length) }
  }
  if (result.scope === 'starmapNode' && target.nodeId !== null && target.starmapId !== null) {
    return { kind: 'nodeInstance', projectId: '', starmapId: target.starmapId, objectId: target.nodeId }
  }
  if (result.scope === 'starmapEmbed' && target.embedId !== null && target.starmapId !== null) {
    return { kind: 'embedInstance', projectId: '', starmapId: target.starmapId, objectId: target.embedId }
  }
  if (result.scope === 'starmapTitle' && target.starmapId !== null) {
    return { kind: 'starMap', projectId: target.projectId ?? '', objectId: target.starmapId }
  }
  if (projectId.length === 0) return null
  if (target.chapterId !== null &&
    (result.scope === 'chapterTitle' || result.scope === 'chapterBody' || result.scope === 'chapterNote')) {
    return { kind: 'chapter', projectId: projectId, objectId: target.chapterId }
  }
  if (result.scope === 'volumeTitle' && target.volumeId !== null) {
    return { kind: 'volume', projectId: projectId, objectId: target.volumeId }
  }
  if (result.scope === 'projectTitle' && target.projectId !== null) {
    return { kind: 'project', projectId: projectId, objectId: projectId }
  }
  return null
}

export function annotationObjectKey(ref: AnnotationObjectRefDto): string {
  return `${ref.kind}:${ref.projectId}:${ref.starmapId ?? ''}:${ref.objectId}`
}

export function linkObjectKindLabel(ref: AnnotationObjectRefDto): string {
  switch (ref.kind) {
    case 'project': return '作品'
    case 'volume': return '卷'
    case 'chapter': return '章节'
    case 'textAnchor': return '正文选区'
    case 'namedEntry': return '专名'
    case 'starMap': return '星图'
    case 'nodeAsset': return '节点素材'
    case 'nodeInstance': return '星图节点'
    case 'embedInstance': return '嵌入对象'
    case 'canvasAnchor': return '星图端口'
  }
}
