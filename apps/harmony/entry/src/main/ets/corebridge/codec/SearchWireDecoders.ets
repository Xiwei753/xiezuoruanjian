// ─── Search Wire Decoders ───
// Issue #1077：本文件的 decoder 由 tools/bridge_codegen 从 Rust serde DTO 的
// Schemars 序列化契约生成；块外只保留 Core 契约无法表达的兼容逻辑。
// 不要手改生成块；改 Rust DTO 后运行：
//   cargo run --manifest-path tools/bridge_codegen/Cargo.toml -- --repo .

// <wire-generated>
// 本块由 tools/bridge_codegen 从 Rust serde DTO 的 Schemars 序列化契约生成。
// 不要手改 decoder：新增/修改字段只改 core/writer_core 的 Rust DTO，然后运行
//   cargo run --manifest-path tools/bridge_codegen/Cargo.toml -- --repo .
import { DecodeResult, ok, err, reqStr, optStr, reqNum, optNum, reqBool, optBool, nullStr, nullNum, nullObj, reqObj, optObj, reqArray, optArray, nullArray, reqStrArray, optStrArray, nullStrArray, reqNumArray, optNumArray, nullNumArray, decodeNumberTuple } from './WireDecodeSupport'
import { SearchField, SearchResult, SearchResultPage, SearchScope, SearchTarget } from '../dto/SearchDtos'

function isSearchField (value: Object): boolean {
  if (typeof value !== 'string') { return false }
  const text: string = value
  return ['title', 'body'].includes(text)
}

function isSearchScope (value: Object): boolean {
  if (typeof value !== 'string') { return false }
  const text: string = value
  return ['chapterBody', 'chapterTitle', 'chapterNote', 'projectTitle', 'volumeTitle', 'starmapTitle', 'starmapNode', 'starmapEdgeLabel', 'starmapLink', 'starmapEmbed', 'annotationTag', 'annotationEntry', 'annotationLink', 'setting', 'all'].includes(text)
}

export function decodeSearchResult(data: Object): DecodeResult<SearchResult> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<SearchResult>('SearchResult: expected object')
  }
  const byteEndR = reqNum(data, 'byteEnd')
  if (!byteEndR.ok || byteEndR.value === undefined) { return err<SearchResult>(`SearchResult.byteEnd: ${byteEndR.error ?? 'missing or wrong type'}`) }
  const byteEnd: number = byteEndR.value
  const byteStartR = reqNum(data, 'byteStart')
  if (!byteStartR.ok || byteStartR.value === undefined) { return err<SearchResult>(`SearchResult.byteStart: ${byteStartR.error ?? 'missing or wrong type'}`) }
  const byteStart: number = byteStartR.value
  const fieldR = reqStr(data, 'field')
  if (!fieldR.ok || fieldR.value === undefined) { return err<SearchResult>(`SearchResult.field: ${fieldR.error ?? 'missing enum'}`) }
  if (!isSearchField(fieldR.value)) { return err<SearchResult>(`SearchResult.field: unknown enum value`) }
  const field: SearchField = fieldR.value as SearchField
  const objectIdR = reqStr(data, 'objectId')
  if (!objectIdR.ok || objectIdR.value === undefined) { return err<SearchResult>(`SearchResult.objectId: ${objectIdR.error ?? 'missing or wrong type'}`) }
  const objectId: string = objectIdR.value
  const pathR = reqStr(data, 'path')
  if (!pathR.ok || pathR.value === undefined) { return err<SearchResult>(`SearchResult.path: ${pathR.error ?? 'missing or wrong type'}`) }
  const path: string = pathR.value
  const scopeR = reqStr(data, 'scope')
  if (!scopeR.ok || scopeR.value === undefined) { return err<SearchResult>(`SearchResult.scope: ${scopeR.error ?? 'missing enum'}`) }
  if (!isSearchScope(scopeR.value)) { return err<SearchResult>(`SearchResult.scope: unknown enum value`) }
  const scope: SearchScope = scopeR.value as SearchScope
  const scoreR = reqNum(data, 'score')
  if (!scoreR.ok || scoreR.value === undefined) { return err<SearchResult>(`SearchResult.score: ${scoreR.error ?? 'missing or wrong type'}`) }
  const score: number = scoreR.value
  const summaryR = reqStr(data, 'summary')
  if (!summaryR.ok || summaryR.value === undefined) { return err<SearchResult>(`SearchResult.summary: ${summaryR.error ?? 'missing or wrong type'}`) }
  const summary: string = summaryR.value
  const summaryMatchRangesR = reqArray(data, 'summaryMatchRanges')
  if (!summaryMatchRangesR.ok) { return err<SearchResult>(`SearchResult.summaryMatchRanges: ${summaryMatchRangesR.error ?? 'invalid'}`) }
  const summaryMatchRangesSrc: Object[] = summaryMatchRangesR.value ?? []
  const summaryMatchRanges: number[][] = []
  {
    for (let i = 0; i < summaryMatchRangesSrc.length; i++) {
      const item: Object = summaryMatchRangesSrc[i]
      const pair = decodeNumberTuple(item, `SearchResult.summaryMatchRanges[${i}]`)
      if (!pair.ok || pair.value === undefined) { return err<SearchResult>(`SearchResult.summaryMatchRanges: ${pair.error ?? 'invalid tuple'}`) }
      summaryMatchRanges.push(pair.value)
    }
  }
  const targetR = reqObj(data, 'target')
  if (!targetR.ok || targetR.value === undefined) { return err<SearchResult>(`SearchResult.target: ${targetR.error ?? 'missing object'}`) }
  const targetDecoded = decodeSearchTarget(targetR.value)
  if (!targetDecoded.ok || targetDecoded.value === undefined) { return err<SearchResult>(`SearchResult.target: ${targetDecoded.error ?? 'decode failed'}`) }
  const target: SearchTarget = targetDecoded.value
  const titleR = reqStr(data, 'title')
  if (!titleR.ok || titleR.value === undefined) { return err<SearchResult>(`SearchResult.title: ${titleR.error ?? 'missing or wrong type'}`) }
  const title: string = titleR.value
  const value: SearchResult = { byteEnd: byteEnd, byteStart: byteStart, field: field, objectId: objectId, path: path, scope: scope, score: score, summary: summary, summaryMatchRanges: summaryMatchRanges, target: target, title: title }
  return ok<SearchResult>(value)
}

export function decodeSearchResultPage(data: Object): DecodeResult<SearchResultPage> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<SearchResultPage>('SearchResultPage: expected object')
  }
  const itemsR = reqArray(data, 'items')
  if (!itemsR.ok) { return err<SearchResultPage>(`SearchResultPage.items: ${itemsR.error ?? 'invalid'}`) }
  const itemsSrc: Object[] = itemsR.value ?? []
  const items: SearchResult[] = []
  {
    for (let i = 0; i < itemsSrc.length; i++) {
      const item: Object = itemsSrc[i]
      const itemR = decodeSearchResult(item)
      if (!itemR.ok || itemR.value === undefined) { return err<SearchResultPage>(`SearchResultPage.items: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      items.push(itemR.value)
    }
  }
  const nextCursorR = nullStr(data, 'nextCursor')
  if (!nextCursorR.ok) { return err<SearchResultPage>(`SearchResultPage.nextCursor: ${nextCursorR.error ?? 'invalid'}`) }
  const nextCursor: string | null = nextCursorR.value ?? null
  const value: SearchResultPage = { items: items, nextCursor: nextCursor }
  return ok<SearchResultPage>(value)
}

export function decodeSearchTarget(data: Object): DecodeResult<SearchTarget> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<SearchTarget>('SearchTarget: expected object')
  }
  const chapterIdR = nullStr(data, 'chapterId')
  if (!chapterIdR.ok) { return err<SearchTarget>(`SearchTarget.chapterId: ${chapterIdR.error ?? 'invalid'}`) }
  const chapterId: string | null = chapterIdR.value ?? null
  const edgeIdR = nullStr(data, 'edgeId')
  if (!edgeIdR.ok) { return err<SearchTarget>(`SearchTarget.edgeId: ${edgeIdR.error ?? 'invalid'}`) }
  const edgeId: string | null = edgeIdR.value ?? null
  const embedIdR = nullStr(data, 'embedId')
  if (!embedIdR.ok) { return err<SearchTarget>(`SearchTarget.embedId: ${embedIdR.error ?? 'invalid'}`) }
  const embedId: string | null = embedIdR.value ?? null
  const linkIdR = nullStr(data, 'linkId')
  if (!linkIdR.ok) { return err<SearchTarget>(`SearchTarget.linkId: ${linkIdR.error ?? 'invalid'}`) }
  const linkId: string | null = linkIdR.value ?? null
  const nodeIdR = nullStr(data, 'nodeId')
  if (!nodeIdR.ok) { return err<SearchTarget>(`SearchTarget.nodeId: ${nodeIdR.error ?? 'invalid'}`) }
  const nodeId: string | null = nodeIdR.value ?? null
  const projectIdR = nullStr(data, 'projectId')
  if (!projectIdR.ok) { return err<SearchTarget>(`SearchTarget.projectId: ${projectIdR.error ?? 'invalid'}`) }
  const projectId: string | null = projectIdR.value ?? null
  const settingKeyR = nullStr(data, 'settingKey')
  if (!settingKeyR.ok) { return err<SearchTarget>(`SearchTarget.settingKey: ${settingKeyR.error ?? 'invalid'}`) }
  const settingKey: string | null = settingKeyR.value ?? null
  const settingSectionR = nullStr(data, 'settingSection')
  if (!settingSectionR.ok) { return err<SearchTarget>(`SearchTarget.settingSection: ${settingSectionR.error ?? 'invalid'}`) }
  const settingSection: string | null = settingSectionR.value ?? null
  const starmapIdR = nullStr(data, 'starmapId')
  if (!starmapIdR.ok) { return err<SearchTarget>(`SearchTarget.starmapId: ${starmapIdR.error ?? 'invalid'}`) }
  const starmapId: string | null = starmapIdR.value ?? null
  const volumeIdR = nullStr(data, 'volumeId')
  if (!volumeIdR.ok) { return err<SearchTarget>(`SearchTarget.volumeId: ${volumeIdR.error ?? 'invalid'}`) }
  const volumeId: string | null = volumeIdR.value ?? null
  const value: SearchTarget = { chapterId: chapterId, edgeId: edgeId, embedId: embedId, linkId: linkId, nodeId: nodeId, projectId: projectId, settingKey: settingKey, settingSection: settingSection, starmapId: starmapId, volumeId: volumeId }
  return ok<SearchTarget>(value)
}

// </wire-generated>
