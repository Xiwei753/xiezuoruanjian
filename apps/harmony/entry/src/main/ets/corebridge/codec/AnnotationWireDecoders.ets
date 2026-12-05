// ─── Annotation Wire Decoders ───
// Issue #1077：本文件的 decoder 由 tools/bridge_codegen 从 Rust serde DTO 的
// Schemars 序列化契约生成；块外只保留 Core 契约无法表达的兼容逻辑。
// 不要手改生成块；改 Rust DTO 后运行：
//   cargo run --manifest-path tools/bridge_codegen/Cargo.toml -- --repo .

// <wire-generated>
// 本块由 tools/bridge_codegen 从 Rust serde DTO 的 Schemars 序列化契约生成。
// 不要手改 decoder：新增/修改字段只改 core/writer_core 的 Rust DTO，然后运行
//   cargo run --manifest-path tools/bridge_codegen/Cargo.toml -- --repo .
import { DecodeResult, ok, err, reqStr, optStr, reqNum, optNum, reqBool, optBool, nullStr, nullNum, nullObj, reqObj, optObj, reqArray, optArray, nullArray, reqStrArray, optStrArray, nullStrArray, reqNumArray, optNumArray, nullNumArray, decodeNumberTuple } from './WireDecodeSupport'
import { AnnotationAutoMatchDto, AnnotationEditDto, AnnotationLinkOrigin, AnnotationLinkResolutionDto, AnnotationLinkResolutionState, AnnotationNamedEntryDto, AnnotationObjectLinkDto, AnnotationObjectRefDto, AnnotationTagBindingDto, AnnotationTagDto, AnnotationTargetDto, AnnotationTextAnchorDto, ChapterAnnotationsDto } from '../dto/AnnotationDtos'

function isAnnotationLinkOrigin (value: Object): boolean {
  if (typeof value !== 'string') { return false }
  const text: string = value
  return ['manual'].includes(text)
}

function isAnnotationLinkResolutionState (value: Object): boolean {
  if (typeof value !== 'string') { return false }
  const text: string = value
  return ['exists', 'missing', 'projectNotDownloaded'].includes(text)
}

export function decodeAnnotationAutoMatch(data: Object): DecodeResult<AnnotationAutoMatchDto> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<AnnotationAutoMatchDto>('AnnotationAutoMatchDto: expected object')
  }
  const candidatesR = reqArray(data, 'candidates')
  if (!candidatesR.ok) { return err<AnnotationAutoMatchDto>(`AnnotationAutoMatchDto.candidates: ${candidatesR.error ?? 'invalid'}`) }
  const candidatesSrc: Object[] = candidatesR.value ?? []
  const candidates: AnnotationObjectRefDto[] = []
  {
    for (let i = 0; i < candidatesSrc.length; i++) {
      const item: Object = candidatesSrc[i]
      const itemR = decodeAnnotationObjectRef(item)
      if (!itemR.ok || itemR.value === undefined) { return err<AnnotationAutoMatchDto>(`AnnotationAutoMatchDto.candidates: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      candidates.push(itemR.value)
    }
  }
  const endByteR = reqNum(data, 'endByte')
  if (!endByteR.ok || endByteR.value === undefined) { return err<AnnotationAutoMatchDto>(`AnnotationAutoMatchDto.endByte: ${endByteR.error ?? 'missing or wrong type'}`) }
  const endByte: number = endByteR.value
  const entryIdsR = reqArray(data, 'entryIds')
  if (!entryIdsR.ok) { return err<AnnotationAutoMatchDto>(`AnnotationAutoMatchDto.entryIds: ${entryIdsR.error ?? 'invalid'}`) }
  const entryIdsSrc: Object[] = entryIdsR.value ?? []
  const entryIds: string[] = []
  {
    for (let i = 0; i < entryIdsSrc.length; i++) {
      const item: Object = entryIdsSrc[i]
      if (typeof item !== 'string') { return err<AnnotationAutoMatchDto>(`AnnotationAutoMatchDto.entryIds: item ${i} is not string`) }
      entryIds.push(item as string)
    }
  }
  const matchedTextR = reqStr(data, 'matchedText')
  if (!matchedTextR.ok || matchedTextR.value === undefined) { return err<AnnotationAutoMatchDto>(`AnnotationAutoMatchDto.matchedText: ${matchedTextR.error ?? 'missing or wrong type'}`) }
  const matchedText: string = matchedTextR.value
  const startByteR = reqNum(data, 'startByte')
  if (!startByteR.ok || startByteR.value === undefined) { return err<AnnotationAutoMatchDto>(`AnnotationAutoMatchDto.startByte: ${startByteR.error ?? 'missing or wrong type'}`) }
  const startByte: number = startByteR.value
  const value: AnnotationAutoMatchDto = { candidates: candidates, endByte: endByte, entryIds: entryIds, matchedText: matchedText, startByte: startByte }
  return ok<AnnotationAutoMatchDto>(value)
}

export function decodeAnnotationEdit(data: Object): DecodeResult<AnnotationEditDto> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<AnnotationEditDto>('AnnotationEditDto: expected object')
  }
  const newEndByteR = reqNum(data, 'newEndByte')
  if (!newEndByteR.ok || newEndByteR.value === undefined) { return err<AnnotationEditDto>(`AnnotationEditDto.newEndByte: ${newEndByteR.error ?? 'missing or wrong type'}`) }
  const newEndByte: number = newEndByteR.value
  const newStartByteR = reqNum(data, 'newStartByte')
  if (!newStartByteR.ok || newStartByteR.value === undefined) { return err<AnnotationEditDto>(`AnnotationEditDto.newStartByte: ${newStartByteR.error ?? 'missing or wrong type'}`) }
  const newStartByte: number = newStartByteR.value
  const oldEndByteR = reqNum(data, 'oldEndByte')
  if (!oldEndByteR.ok || oldEndByteR.value === undefined) { return err<AnnotationEditDto>(`AnnotationEditDto.oldEndByte: ${oldEndByteR.error ?? 'missing or wrong type'}`) }
  const oldEndByte: number = oldEndByteR.value
  const oldStartByteR = reqNum(data, 'oldStartByte')
  if (!oldStartByteR.ok || oldStartByteR.value === undefined) { return err<AnnotationEditDto>(`AnnotationEditDto.oldStartByte: ${oldStartByteR.error ?? 'missing or wrong type'}`) }
  const oldStartByte: number = oldStartByteR.value
  const value: AnnotationEditDto = { newEndByte: newEndByte, newStartByte: newStartByte, oldEndByte: oldEndByte, oldStartByte: oldStartByte }
  return ok<AnnotationEditDto>(value)
}

export function decodeAnnotationLinkResolution(data: Object): DecodeResult<AnnotationLinkResolutionDto> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<AnnotationLinkResolutionDto>('AnnotationLinkResolutionDto: expected object')
  }
  const stateR = reqStr(data, 'state')
  if (!stateR.ok || stateR.value === undefined) { return err<AnnotationLinkResolutionDto>(`AnnotationLinkResolutionDto.state: ${stateR.error ?? 'missing enum'}`) }
  if (!isAnnotationLinkResolutionState(stateR.value)) { return err<AnnotationLinkResolutionDto>(`AnnotationLinkResolutionDto.state: unknown enum value`) }
  const state: AnnotationLinkResolutionState = stateR.value as AnnotationLinkResolutionState
  const targetR = reqObj(data, 'target')
  if (!targetR.ok || targetR.value === undefined) { return err<AnnotationLinkResolutionDto>(`AnnotationLinkResolutionDto.target: ${targetR.error ?? 'missing object'}`) }
  const targetDecoded = decodeAnnotationTarget(targetR.value)
  if (!targetDecoded.ok || targetDecoded.value === undefined) { return err<AnnotationLinkResolutionDto>(`AnnotationLinkResolutionDto.target: ${targetDecoded.error ?? 'decode failed'}`) }
  const target: AnnotationTargetDto = targetDecoded.value
  const value: AnnotationLinkResolutionDto = { state: state, target: target }
  return ok<AnnotationLinkResolutionDto>(value)
}

export function decodeAnnotationNamedEntry(data: Object): DecodeResult<AnnotationNamedEntryDto> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<AnnotationNamedEntryDto>('AnnotationNamedEntryDto: expected object')
  }
  const aliasesR = reqArray(data, 'aliases')
  if (!aliasesR.ok) { return err<AnnotationNamedEntryDto>(`AnnotationNamedEntryDto.aliases: ${aliasesR.error ?? 'invalid'}`) }
  const aliasesSrc: Object[] = aliasesR.value ?? []
  const aliases: string[] = []
  {
    for (let i = 0; i < aliasesSrc.length; i++) {
      const item: Object = aliasesSrc[i]
      if (typeof item !== 'string') { return err<AnnotationNamedEntryDto>(`AnnotationNamedEntryDto.aliases: item ${i} is not string`) }
      aliases.push(item as string)
    }
  }
  const autoLinkEnabledR = reqBool(data, 'autoLinkEnabled')
  if (!autoLinkEnabledR.ok || autoLinkEnabledR.value === undefined) { return err<AnnotationNamedEntryDto>(`AnnotationNamedEntryDto.autoLinkEnabled: ${autoLinkEnabledR.error ?? 'missing or wrong type'}`) }
  const autoLinkEnabled: boolean = autoLinkEnabledR.value
  const canonicalNameR = reqStr(data, 'canonicalName')
  if (!canonicalNameR.ok || canonicalNameR.value === undefined) { return err<AnnotationNamedEntryDto>(`AnnotationNamedEntryDto.canonicalName: ${canonicalNameR.error ?? 'missing or wrong type'}`) }
  const canonicalName: string = canonicalNameR.value
  const confirmedMisspellingsR = reqArray(data, 'confirmedMisspellings')
  if (!confirmedMisspellingsR.ok) { return err<AnnotationNamedEntryDto>(`AnnotationNamedEntryDto.confirmedMisspellings: ${confirmedMisspellingsR.error ?? 'invalid'}`) }
  const confirmedMisspellingsSrc: Object[] = confirmedMisspellingsR.value ?? []
  const confirmedMisspellings: string[] = []
  {
    for (let i = 0; i < confirmedMisspellingsSrc.length; i++) {
      const item: Object = confirmedMisspellingsSrc[i]
      if (typeof item !== 'string') { return err<AnnotationNamedEntryDto>(`AnnotationNamedEntryDto.confirmedMisspellings: item ${i} is not string`) }
      confirmedMisspellings.push(item as string)
    }
  }
  const deletedAtMsR = nullNum(data, 'deletedAtMs')
  if (!deletedAtMsR.ok) { return err<AnnotationNamedEntryDto>(`AnnotationNamedEntryDto.deletedAtMs: ${deletedAtMsR.error ?? 'invalid'}`) }
  const deletedAtMs: number | null = deletedAtMsR.value ?? null
  const entryIdR = reqStr(data, 'entryId')
  if (!entryIdR.ok || entryIdR.value === undefined) { return err<AnnotationNamedEntryDto>(`AnnotationNamedEntryDto.entryId: ${entryIdR.error ?? 'missing or wrong type'}`) }
  const entryId: string = entryIdR.value
  const projectIdR = reqStr(data, 'projectId')
  if (!projectIdR.ok || projectIdR.value === undefined) { return err<AnnotationNamedEntryDto>(`AnnotationNamedEntryDto.projectId: ${projectIdR.error ?? 'missing or wrong type'}`) }
  const projectId: string = projectIdR.value
  const updatedAtMsR = reqNum(data, 'updatedAtMs')
  if (!updatedAtMsR.ok || updatedAtMsR.value === undefined) { return err<AnnotationNamedEntryDto>(`AnnotationNamedEntryDto.updatedAtMs: ${updatedAtMsR.error ?? 'missing or wrong type'}`) }
  const updatedAtMs: number = updatedAtMsR.value
  const value: AnnotationNamedEntryDto = { aliases: aliases, autoLinkEnabled: autoLinkEnabled, canonicalName: canonicalName, confirmedMisspellings: confirmedMisspellings, deletedAtMs: deletedAtMs, entryId: entryId, projectId: projectId, updatedAtMs: updatedAtMs }
  return ok<AnnotationNamedEntryDto>(value)
}

export function decodeAnnotationLink(data: Object): DecodeResult<AnnotationObjectLinkDto> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<AnnotationObjectLinkDto>('AnnotationObjectLinkDto: expected object')
  }
  const createdAtMsR = reqNum(data, 'createdAtMs')
  if (!createdAtMsR.ok || createdAtMsR.value === undefined) { return err<AnnotationObjectLinkDto>(`AnnotationObjectLinkDto.createdAtMs: ${createdAtMsR.error ?? 'missing or wrong type'}`) }
  const createdAtMs: number = createdAtMsR.value
  const deletedAtMsR = nullNum(data, 'deletedAtMs')
  if (!deletedAtMsR.ok) { return err<AnnotationObjectLinkDto>(`AnnotationObjectLinkDto.deletedAtMs: ${deletedAtMsR.error ?? 'invalid'}`) }
  const deletedAtMs: number | null = deletedAtMsR.value ?? null
  const labelR = nullStr(data, 'label')
  if (!labelR.ok) { return err<AnnotationObjectLinkDto>(`AnnotationObjectLinkDto.label: ${labelR.error ?? 'invalid'}`) }
  const label: string | null = labelR.value ?? null
  const linkIdR = reqStr(data, 'linkId')
  if (!linkIdR.ok || linkIdR.value === undefined) { return err<AnnotationObjectLinkDto>(`AnnotationObjectLinkDto.linkId: ${linkIdR.error ?? 'missing or wrong type'}`) }
  const linkId: string = linkIdR.value
  const originR = reqStr(data, 'origin')
  if (!originR.ok || originR.value === undefined) { return err<AnnotationObjectLinkDto>(`AnnotationObjectLinkDto.origin: ${originR.error ?? 'missing enum'}`) }
  if (!isAnnotationLinkOrigin(originR.value)) { return err<AnnotationObjectLinkDto>(`AnnotationObjectLinkDto.origin: unknown enum value`) }
  const origin: AnnotationLinkOrigin = originR.value as AnnotationLinkOrigin
  const sourceR = reqObj(data, 'source')
  if (!sourceR.ok || sourceR.value === undefined) { return err<AnnotationObjectLinkDto>(`AnnotationObjectLinkDto.source: ${sourceR.error ?? 'missing object'}`) }
  const sourceDecoded = decodeAnnotationObjectRef(sourceR.value)
  if (!sourceDecoded.ok || sourceDecoded.value === undefined) { return err<AnnotationObjectLinkDto>(`AnnotationObjectLinkDto.source: ${sourceDecoded.error ?? 'decode failed'}`) }
  const source: AnnotationObjectRefDto = sourceDecoded.value
  const targetR = reqObj(data, 'target')
  if (!targetR.ok || targetR.value === undefined) { return err<AnnotationObjectLinkDto>(`AnnotationObjectLinkDto.target: ${targetR.error ?? 'missing object'}`) }
  const targetDecoded = decodeAnnotationTarget(targetR.value)
  if (!targetDecoded.ok || targetDecoded.value === undefined) { return err<AnnotationObjectLinkDto>(`AnnotationObjectLinkDto.target: ${targetDecoded.error ?? 'decode failed'}`) }
  const target: AnnotationTargetDto = targetDecoded.value
  const updatedAtMsR = reqNum(data, 'updatedAtMs')
  if (!updatedAtMsR.ok || updatedAtMsR.value === undefined) { return err<AnnotationObjectLinkDto>(`AnnotationObjectLinkDto.updatedAtMs: ${updatedAtMsR.error ?? 'missing or wrong type'}`) }
  const updatedAtMs: number = updatedAtMsR.value
  const value: AnnotationObjectLinkDto = { createdAtMs: createdAtMs, deletedAtMs: deletedAtMs, label: label, linkId: linkId, origin: origin, source: source, target: target, updatedAtMs: updatedAtMs }
  return ok<AnnotationObjectLinkDto>(value)
}

export function decodeAnnotationTagBinding(data: Object): DecodeResult<AnnotationTagBindingDto> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<AnnotationTagBindingDto>('AnnotationTagBindingDto: expected object')
  }
  const bindingIdR = reqStr(data, 'bindingId')
  if (!bindingIdR.ok || bindingIdR.value === undefined) { return err<AnnotationTagBindingDto>(`AnnotationTagBindingDto.bindingId: ${bindingIdR.error ?? 'missing or wrong type'}`) }
  const bindingId: string = bindingIdR.value
  const deletedAtMsR = nullNum(data, 'deletedAtMs')
  if (!deletedAtMsR.ok) { return err<AnnotationTagBindingDto>(`AnnotationTagBindingDto.deletedAtMs: ${deletedAtMsR.error ?? 'invalid'}`) }
  const deletedAtMs: number | null = deletedAtMsR.value ?? null
  const projectIdR = reqStr(data, 'projectId')
  if (!projectIdR.ok || projectIdR.value === undefined) { return err<AnnotationTagBindingDto>(`AnnotationTagBindingDto.projectId: ${projectIdR.error ?? 'missing or wrong type'}`) }
  const projectId: string = projectIdR.value
  const tagIdR = reqStr(data, 'tagId')
  if (!tagIdR.ok || tagIdR.value === undefined) { return err<AnnotationTagBindingDto>(`AnnotationTagBindingDto.tagId: ${tagIdR.error ?? 'missing or wrong type'}`) }
  const tagId: string = tagIdR.value
  const targetR = reqObj(data, 'target')
  if (!targetR.ok || targetR.value === undefined) { return err<AnnotationTagBindingDto>(`AnnotationTagBindingDto.target: ${targetR.error ?? 'missing object'}`) }
  const targetDecoded = decodeAnnotationObjectRef(targetR.value)
  if (!targetDecoded.ok || targetDecoded.value === undefined) { return err<AnnotationTagBindingDto>(`AnnotationTagBindingDto.target: ${targetDecoded.error ?? 'decode failed'}`) }
  const target: AnnotationObjectRefDto = targetDecoded.value
  const updatedAtMsR = reqNum(data, 'updatedAtMs')
  if (!updatedAtMsR.ok || updatedAtMsR.value === undefined) { return err<AnnotationTagBindingDto>(`AnnotationTagBindingDto.updatedAtMs: ${updatedAtMsR.error ?? 'missing or wrong type'}`) }
  const updatedAtMs: number = updatedAtMsR.value
  const value: AnnotationTagBindingDto = { bindingId: bindingId, deletedAtMs: deletedAtMs, projectId: projectId, tagId: tagId, target: target, updatedAtMs: updatedAtMs }
  return ok<AnnotationTagBindingDto>(value)
}

export function decodeAnnotationTag(data: Object): DecodeResult<AnnotationTagDto> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<AnnotationTagDto>('AnnotationTagDto: expected object')
  }
  const colorR = nullStr(data, 'color')
  if (!colorR.ok) { return err<AnnotationTagDto>(`AnnotationTagDto.color: ${colorR.error ?? 'invalid'}`) }
  const color: string | null = colorR.value ?? null
  const deletedAtMsR = nullNum(data, 'deletedAtMs')
  if (!deletedAtMsR.ok) { return err<AnnotationTagDto>(`AnnotationTagDto.deletedAtMs: ${deletedAtMsR.error ?? 'invalid'}`) }
  const deletedAtMs: number | null = deletedAtMsR.value ?? null
  const nameR = reqStr(data, 'name')
  if (!nameR.ok || nameR.value === undefined) { return err<AnnotationTagDto>(`AnnotationTagDto.name: ${nameR.error ?? 'missing or wrong type'}`) }
  const name: string = nameR.value
  const projectIdR = reqStr(data, 'projectId')
  if (!projectIdR.ok || projectIdR.value === undefined) { return err<AnnotationTagDto>(`AnnotationTagDto.projectId: ${projectIdR.error ?? 'missing or wrong type'}`) }
  const projectId: string = projectIdR.value
  const tagIdR = reqStr(data, 'tagId')
  if (!tagIdR.ok || tagIdR.value === undefined) { return err<AnnotationTagDto>(`AnnotationTagDto.tagId: ${tagIdR.error ?? 'missing or wrong type'}`) }
  const tagId: string = tagIdR.value
  const updatedAtMsR = reqNum(data, 'updatedAtMs')
  if (!updatedAtMsR.ok || updatedAtMsR.value === undefined) { return err<AnnotationTagDto>(`AnnotationTagDto.updatedAtMs: ${updatedAtMsR.error ?? 'missing or wrong type'}`) }
  const updatedAtMs: number = updatedAtMsR.value
  const value: AnnotationTagDto = { color: color, deletedAtMs: deletedAtMs, name: name, projectId: projectId, tagId: tagId, updatedAtMs: updatedAtMs }
  return ok<AnnotationTagDto>(value)
}

export function decodeAnnotationTextAnchor(data: Object): DecodeResult<AnnotationTextAnchorDto> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<AnnotationTextAnchorDto>('AnnotationTextAnchorDto: expected object')
  }
  const anchorIdR = reqStr(data, 'anchorId')
  if (!anchorIdR.ok || anchorIdR.value === undefined) { return err<AnnotationTextAnchorDto>(`AnnotationTextAnchorDto.anchorId: ${anchorIdR.error ?? 'missing or wrong type'}`) }
  const anchorId: string = anchorIdR.value
  const chapterIdR = reqStr(data, 'chapterId')
  if (!chapterIdR.ok || chapterIdR.value === undefined) { return err<AnnotationTextAnchorDto>(`AnnotationTextAnchorDto.chapterId: ${chapterIdR.error ?? 'missing or wrong type'}`) }
  const chapterId: string = chapterIdR.value
  const deletedAtMsR = nullNum(data, 'deletedAtMs')
  if (!deletedAtMsR.ok) { return err<AnnotationTextAnchorDto>(`AnnotationTextAnchorDto.deletedAtMs: ${deletedAtMsR.error ?? 'invalid'}`) }
  const deletedAtMs: number | null = deletedAtMsR.value ?? null
  const endByteR = reqNum(data, 'endByte')
  if (!endByteR.ok || endByteR.value === undefined) { return err<AnnotationTextAnchorDto>(`AnnotationTextAnchorDto.endByte: ${endByteR.error ?? 'missing or wrong type'}`) }
  const endByte: number = endByteR.value
  const projectIdR = reqStr(data, 'projectId')
  if (!projectIdR.ok || projectIdR.value === undefined) { return err<AnnotationTextAnchorDto>(`AnnotationTextAnchorDto.projectId: ${projectIdR.error ?? 'missing or wrong type'}`) }
  const projectId: string = projectIdR.value
  const startByteR = reqNum(data, 'startByte')
  if (!startByteR.ok || startByteR.value === undefined) { return err<AnnotationTextAnchorDto>(`AnnotationTextAnchorDto.startByte: ${startByteR.error ?? 'missing or wrong type'}`) }
  const startByte: number = startByteR.value
  const updatedAtMsR = reqNum(data, 'updatedAtMs')
  if (!updatedAtMsR.ok || updatedAtMsR.value === undefined) { return err<AnnotationTextAnchorDto>(`AnnotationTextAnchorDto.updatedAtMs: ${updatedAtMsR.error ?? 'missing or wrong type'}`) }
  const updatedAtMs: number = updatedAtMsR.value
  const value: AnnotationTextAnchorDto = { anchorId: anchorId, chapterId: chapterId, deletedAtMs: deletedAtMs, endByte: endByte, projectId: projectId, startByte: startByte, updatedAtMs: updatedAtMs }
  return ok<AnnotationTextAnchorDto>(value)
}

export function decodeChapterAnnotations(data: Object): DecodeResult<ChapterAnnotationsDto> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<ChapterAnnotationsDto>('ChapterAnnotationsDto: expected object')
  }
  const anchorsR = reqArray(data, 'anchors')
  if (!anchorsR.ok) { return err<ChapterAnnotationsDto>(`ChapterAnnotationsDto.anchors: ${anchorsR.error ?? 'invalid'}`) }
  const anchorsSrc: Object[] = anchorsR.value ?? []
  const anchors: AnnotationTextAnchorDto[] = []
  {
    for (let i = 0; i < anchorsSrc.length; i++) {
      const item: Object = anchorsSrc[i]
      const itemR = decodeAnnotationTextAnchor(item)
      if (!itemR.ok || itemR.value === undefined) { return err<ChapterAnnotationsDto>(`ChapterAnnotationsDto.anchors: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      anchors.push(itemR.value)
    }
  }
  const autoMatchesR = reqArray(data, 'autoMatches')
  if (!autoMatchesR.ok) { return err<ChapterAnnotationsDto>(`ChapterAnnotationsDto.autoMatches: ${autoMatchesR.error ?? 'invalid'}`) }
  const autoMatchesSrc: Object[] = autoMatchesR.value ?? []
  const autoMatches: AnnotationAutoMatchDto[] = []
  {
    for (let i = 0; i < autoMatchesSrc.length; i++) {
      const item: Object = autoMatchesSrc[i]
      const itemR = decodeAnnotationAutoMatch(item)
      if (!itemR.ok || itemR.value === undefined) { return err<ChapterAnnotationsDto>(`ChapterAnnotationsDto.autoMatches: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      autoMatches.push(itemR.value)
    }
  }
  const baselineIdR = reqStr(data, 'baselineId')
  if (!baselineIdR.ok || baselineIdR.value === undefined) { return err<ChapterAnnotationsDto>(`ChapterAnnotationsDto.baselineId: ${baselineIdR.error ?? 'missing or wrong type'}`) }
  const baselineId: string = baselineIdR.value
  const bindingsR = reqArray(data, 'bindings')
  if (!bindingsR.ok) { return err<ChapterAnnotationsDto>(`ChapterAnnotationsDto.bindings: ${bindingsR.error ?? 'invalid'}`) }
  const bindingsSrc: Object[] = bindingsR.value ?? []
  const bindings: AnnotationTagBindingDto[] = []
  {
    for (let i = 0; i < bindingsSrc.length; i++) {
      const item: Object = bindingsSrc[i]
      const itemR = decodeAnnotationTagBinding(item)
      if (!itemR.ok || itemR.value === undefined) { return err<ChapterAnnotationsDto>(`ChapterAnnotationsDto.bindings: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      bindings.push(itemR.value)
    }
  }
  const chapterIdR = reqStr(data, 'chapterId')
  if (!chapterIdR.ok || chapterIdR.value === undefined) { return err<ChapterAnnotationsDto>(`ChapterAnnotationsDto.chapterId: ${chapterIdR.error ?? 'missing or wrong type'}`) }
  const chapterId: string = chapterIdR.value
  const linksR = reqArray(data, 'links')
  if (!linksR.ok) { return err<ChapterAnnotationsDto>(`ChapterAnnotationsDto.links: ${linksR.error ?? 'invalid'}`) }
  const linksSrc: Object[] = linksR.value ?? []
  const links: AnnotationObjectLinkDto[] = []
  {
    for (let i = 0; i < linksSrc.length; i++) {
      const item: Object = linksSrc[i]
      const itemR = decodeAnnotationLink(item)
      if (!itemR.ok || itemR.value === undefined) { return err<ChapterAnnotationsDto>(`ChapterAnnotationsDto.links: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      links.push(itemR.value)
    }
  }
  const projectIdR = reqStr(data, 'projectId')
  if (!projectIdR.ok || projectIdR.value === undefined) { return err<ChapterAnnotationsDto>(`ChapterAnnotationsDto.projectId: ${projectIdR.error ?? 'missing or wrong type'}`) }
  const projectId: string = projectIdR.value
  const textRevisionR = reqNum(data, 'textRevision')
  if (!textRevisionR.ok || textRevisionR.value === undefined) { return err<ChapterAnnotationsDto>(`ChapterAnnotationsDto.textRevision: ${textRevisionR.error ?? 'missing or wrong type'}`) }
  const textRevision: number = textRevisionR.value
  const value: ChapterAnnotationsDto = { anchors: anchors, autoMatches: autoMatches, baselineId: baselineId, bindings: bindings, chapterId: chapterId, links: links, projectId: projectId, textRevision: textRevision }
  return ok<ChapterAnnotationsDto>(value)
}

// </wire-generated>

// 手写区显式依赖：生成块已 import 共享 helper 与本文件 DTO 类型，
// 这里只补跨文件的 path decoder。
import { decodeStarMapTargetPath } from './StarMapWireDecoders'

// #1060：Core 把共享素材与画布实例拆成不同种类，旧记录名（starMapNode /
// starMapEmbed）在 Core 反序列化时已归一化，这里同样归一化，避免 UI 两套判断。
function normalizeObjectKind(raw: string): 'project' | 'volume' | 'chapter' | 'textAnchor' |
  'namedEntry' | 'starMap' | 'nodeAsset' | 'nodeInstance' | 'embedInstance' | 'canvasAnchor' | null {
  if (raw === 'starMapNode') { return 'nodeAsset' }
  if (raw === 'starMapEmbed') { return 'embedInstance' }
  if (raw === 'project' || raw === 'volume' || raw === 'chapter' || raw === 'textAnchor' ||
    raw === 'namedEntry' || raw === 'starMap' || raw === 'nodeAsset' ||
    raw === 'nodeInstance' || raw === 'embedInstance' || raw === 'canvasAnchor') {
    return raw
  }
  return null
}

function refString(obj: Object, key: string): DecodeResult<string | null> {
  const value: Object | undefined = (obj as Record<string, Object>)[key]
  if (value === undefined || value === null) { return ok<string | null>(null) }
  if (typeof value !== 'string') { return err<string | null>(`${key}: expected string or null`) }
  return ok<string | null>(value.length > 0 ? value : null)
}

export function decodeAnnotationObjectRef(data: Object): DecodeResult<AnnotationObjectRefDto> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<AnnotationObjectRefDto>('AnnotationObjectRefDto: expected object')
  }
  const kindR = reqStr(data, 'kind')
  if (!kindR.ok || kindR.value === undefined) {
    return err<AnnotationObjectRefDto>(`kind: ${kindR.error ?? 'missing'}`)
  }
  const kind = normalizeObjectKind(kindR.value)
  if (kind === null) { return err<AnnotationObjectRefDto>(`kind: unknown value ${kindR.value}`) }
  const objectIdR = reqStr(data, 'objectId')
  if (!objectIdR.ok || objectIdR.value === undefined) {
    return err<AnnotationObjectRefDto>(`objectId: ${objectIdR.error ?? 'missing'}`)
  }
  // projectId 是 Option：全局素材域在线格式里是 null，UI 用空串表示。
  const projectIdR = refString(data, 'projectId')
  if (!projectIdR.ok) { return err<AnnotationObjectRefDto>(`projectId: ${projectIdR.error ?? 'invalid'}`) }
  const starmapIdR = refString(data, 'starmapId')
  if (!starmapIdR.ok) { return err<AnnotationObjectRefDto>(`starmapId: ${starmapIdR.error ?? 'invalid'}`) }
  const anchorIdR = refString(data, 'anchorId')
  if (!anchorIdR.ok) { return err<AnnotationObjectRefDto>(`anchorId: ${anchorIdR.error ?? 'invalid'}`) }
  const value: AnnotationObjectRefDto = {
    kind: kind,
    projectId: (projectIdR.value ?? '') as string,
    objectId: objectIdR.value
  }
  if (starmapIdR.value !== null) { value.starmapId = starmapIdR.value }
  if (anchorIdR.value !== null) { value.anchorId = anchorIdR.value }
  return ok<AnnotationObjectRefDto>(value)
}

// #1060：链接目标是 objectRef 与 canvasRoute 二选一。
export function decodeAnnotationTarget(data: Object): DecodeResult<AnnotationTargetDto> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<AnnotationTargetDto>('AnnotationTargetDto: expected object')
  }
  const rec = data as Record<string, Object>
  const rawRef: Object | undefined = rec['objectRef']
  const rawRoute: Object | undefined = rec['canvasRoute']
  const hasRef: boolean = rawRef !== undefined && rawRef !== null
  const hasRoute: boolean = rawRoute !== undefined && rawRoute !== null
  if (hasRef && hasRoute) { return err<AnnotationTargetDto>('target has both objectRef and canvasRoute') }
  if (hasRef) {
    const decoded = decodeAnnotationObjectRef(rawRef as Object)
    if (!decoded.ok || decoded.value === undefined) {
      return err<AnnotationTargetDto>(`objectRef: ${decoded.error ?? 'decode failed'}`)
    }
    const refTarget: AnnotationTargetDto = { objectRef: decoded.value }
    return ok<AnnotationTargetDto>(refTarget)
  }
  if (hasRoute) {
    const decoded = decodeStarMapTargetPath(rawRoute as Object)
    if (!decoded.ok || decoded.value === undefined) {
      return err<AnnotationTargetDto>(`canvasRoute: ${decoded.error ?? 'decode failed'}`)
    }
    const routeTarget: AnnotationTargetDto = { canvasRoute: decoded.value }
    return ok<AnnotationTargetDto>(routeTarget)
  }
  return err<AnnotationTargetDto>('target has neither objectRef nor canvasRoute')
}
