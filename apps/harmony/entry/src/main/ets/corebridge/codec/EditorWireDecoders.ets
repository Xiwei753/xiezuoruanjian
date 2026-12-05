// ─── Editor Wire Decoders ───
// Issue #1077：本文件的 decoder 由 tools/bridge_codegen 从 Rust serde DTO 的
// Schemars 序列化契约生成；块外只保留 Core 契约无法表达的兼容逻辑。
// 不要手改生成块；改 Rust DTO 后运行：
//   cargo run --manifest-path tools/bridge_codegen/Cargo.toml -- --repo .

// <wire-generated>
// 本块由 tools/bridge_codegen 从 Rust serde DTO 的 Schemars 序列化契约生成。
// 不要手改 decoder：新增/修改字段只改 core/writer_core 的 Rust DTO，然后运行
//   cargo run --manifest-path tools/bridge_codegen/Cargo.toml -- --repo .
import { DecodeResult, ok, err, reqStr, optStr, reqNum, optNum, reqBool, optBool, nullStr, nullNum, nullObj, reqObj, optObj, reqArray, optArray, nullArray, reqStrArray, optStrArray, nullStrArray, reqNumArray, optNumArray, nullNumArray, decodeNumberTuple } from './WireDecodeSupport'
import { CompositionSession, DisplayPatch, EditorChange, EditorChangeKind, EditorCompositionState, EditorContentDelta, EditorEditOutcome, EditorEditResult, EditorOperationKind, EditorSessionSnapshot, EditorTransactionCause, OffsetMap, OffsetMapEntry, OffsetMapKind } from '../dto/EditorDtos'

function isEditorChangeKind (value: Object): boolean {
  if (typeof value !== 'string') { return false }
  const text: string = value
  return ['Insert', 'Delete'].includes(text)
}

function isEditorEditOutcome (value: Object): boolean {
  if (typeof value !== 'string') { return false }
  const text: string = value
  return ['applied', 'appliedWithAdjustedSelection', 'noChange', 'staleRevision', 'invalidOffset', 'invalidRange'].includes(text)
}

function isEditorOperationKind (value: Object): boolean {
  if (typeof value !== 'string') { return false }
  const text: string = value
  return ['insert', 'delete', 'replace', 'cursorOnly', 'compositionUpdate', 'compositionCommit', 'compositionCancel', 'load', 'format'].includes(text)
}

function isEditorTransactionCause (value: Object): boolean {
  if (typeof value !== 'string') { return false }
  const text: string = value
  return ['Typing', 'Delete', 'ImeComposition', 'TypingCommit', 'Paste', 'Undo', 'Redo', 'Load', 'Format', 'Programmatic'].includes(text)
}

function isOffsetMapKind (value: Object): boolean {
  if (typeof value !== 'string') { return false }
  const text: string = value
  return ['identity', 'shifted'].includes(text)
}

export function decodeCompositionSession(data: Object): DecodeResult<CompositionSession> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<CompositionSession>('CompositionSession: expected object')
  }
  const baseRevisionR = reqNum(data, 'baseRevision')
  if (!baseRevisionR.ok || baseRevisionR.value === undefined) { return err<CompositionSession>(`CompositionSession.baseRevision: ${baseRevisionR.error ?? 'missing or wrong type'}`) }
  const baseRevision: number = baseRevisionR.value
  const generationR = reqNum(data, 'generation')
  if (!generationR.ok || generationR.value === undefined) { return err<CompositionSession>(`CompositionSession.generation: ${generationR.error ?? 'missing or wrong type'}`) }
  const generation: number = generationR.value
  const sessionIdR = reqNum(data, 'sessionId')
  if (!sessionIdR.ok || sessionIdR.value === undefined) { return err<CompositionSession>(`CompositionSession.sessionId: ${sessionIdR.error ?? 'missing or wrong type'}`) }
  const sessionId: number = sessionIdR.value
  const value: CompositionSession = { baseRevision: baseRevision, generation: generation, sessionId: sessionId }
  return ok<CompositionSession>(value)
}

export function decodeDisplayPatch(data: Object): DecodeResult<DisplayPatch> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<DisplayPatch>('DisplayPatch: expected object')
  }
  const baseRevisionR = reqNum(data, 'baseRevision')
  if (!baseRevisionR.ok || baseRevisionR.value === undefined) { return err<DisplayPatch>(`DisplayPatch.baseRevision: ${baseRevisionR.error ?? 'missing or wrong type'}`) }
  const baseRevision: number = baseRevisionR.value
  const insertedByteEndExclusiveR = reqNum(data, 'insertedByteEndExclusive')
  if (!insertedByteEndExclusiveR.ok || insertedByteEndExclusiveR.value === undefined) { return err<DisplayPatch>(`DisplayPatch.insertedByteEndExclusive: ${insertedByteEndExclusiveR.error ?? 'missing or wrong type'}`) }
  const insertedByteEndExclusive: number = insertedByteEndExclusiveR.value
  const insertedByteStartR = reqNum(data, 'insertedByteStart')
  if (!insertedByteStartR.ok || insertedByteStartR.value === undefined) { return err<DisplayPatch>(`DisplayPatch.insertedByteStart: ${insertedByteStartR.error ?? 'missing or wrong type'}`) }
  const insertedByteStart: number = insertedByteStartR.value
  const insertedTextR = reqStr(data, 'insertedText')
  if (!insertedTextR.ok || insertedTextR.value === undefined) { return err<DisplayPatch>(`DisplayPatch.insertedText: ${insertedTextR.error ?? 'missing or wrong type'}`) }
  const insertedText: string = insertedTextR.value
  const newRevisionR = reqNum(data, 'newRevision')
  if (!newRevisionR.ok || newRevisionR.value === undefined) { return err<DisplayPatch>(`DisplayPatch.newRevision: ${newRevisionR.error ?? 'missing or wrong type'}`) }
  const newRevision: number = newRevisionR.value
  const replaceByteEndExclusiveR = reqNum(data, 'replaceByteEndExclusive')
  if (!replaceByteEndExclusiveR.ok || replaceByteEndExclusiveR.value === undefined) { return err<DisplayPatch>(`DisplayPatch.replaceByteEndExclusive: ${replaceByteEndExclusiveR.error ?? 'missing or wrong type'}`) }
  const replaceByteEndExclusive: number = replaceByteEndExclusiveR.value
  const replaceByteStartR = reqNum(data, 'replaceByteStart')
  if (!replaceByteStartR.ok || replaceByteStartR.value === undefined) { return err<DisplayPatch>(`DisplayPatch.replaceByteStart: ${replaceByteStartR.error ?? 'missing or wrong type'}`) }
  const replaceByteStart: number = replaceByteStartR.value
  const resultingSelectionEndR = reqNum(data, 'resultingSelectionEnd')
  if (!resultingSelectionEndR.ok || resultingSelectionEndR.value === undefined) { return err<DisplayPatch>(`DisplayPatch.resultingSelectionEnd: ${resultingSelectionEndR.error ?? 'missing or wrong type'}`) }
  const resultingSelectionEnd: number = resultingSelectionEndR.value
  const resultingSelectionStartR = reqNum(data, 'resultingSelectionStart')
  if (!resultingSelectionStartR.ok || resultingSelectionStartR.value === undefined) { return err<DisplayPatch>(`DisplayPatch.resultingSelectionStart: ${resultingSelectionStartR.error ?? 'missing or wrong type'}`) }
  const resultingSelectionStart: number = resultingSelectionStartR.value
  const value: DisplayPatch = { baseRevision: baseRevision, insertedByteEndExclusive: insertedByteEndExclusive, insertedByteStart: insertedByteStart, insertedText: insertedText, newRevision: newRevision, replaceByteEndExclusive: replaceByteEndExclusive, replaceByteStart: replaceByteStart, resultingSelectionEnd: resultingSelectionEnd, resultingSelectionStart: resultingSelectionStart }
  return ok<DisplayPatch>(value)
}

export function decodeEditorChange(data: Object): DecodeResult<EditorChange> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<EditorChange>('EditorChange: expected object')
  }
  const indexR = reqNum(data, 'index')
  if (!indexR.ok || indexR.value === undefined) { return err<EditorChange>(`EditorChange.index: ${indexR.error ?? 'missing or wrong type'}`) }
  const index: number = indexR.value
  const kindR = reqStr(data, 'kind')
  if (!kindR.ok || kindR.value === undefined) { return err<EditorChange>(`EditorChange.kind: ${kindR.error ?? 'missing enum'}`) }
  if (!isEditorChangeKind(kindR.value)) { return err<EditorChange>(`EditorChange.kind: unknown enum value`) }
  const kind: EditorChangeKind = kindR.value as EditorChangeKind
  const textR = reqStr(data, 'text')
  if (!textR.ok || textR.value === undefined) { return err<EditorChange>(`EditorChange.text: ${textR.error ?? 'missing or wrong type'}`) }
  const text: string = textR.value
  const value: EditorChange = { index: index, kind: kind, text: text }
  return ok<EditorChange>(value)
}

export function decodeEditorCompositionState(data: Object): DecodeResult<EditorCompositionState> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<EditorCompositionState>('EditorCompositionState: expected object')
  }
  const baseRevisionR = reqNum(data, 'baseRevision')
  if (!baseRevisionR.ok || baseRevisionR.value === undefined) { return err<EditorCompositionState>(`EditorCompositionState.baseRevision: ${baseRevisionR.error ?? 'missing or wrong type'}`) }
  const baseRevision: number = baseRevisionR.value
  const generationR = reqNum(data, 'generation')
  if (!generationR.ok || generationR.value === undefined) { return err<EditorCompositionState>(`EditorCompositionState.generation: ${generationR.error ?? 'missing or wrong type'}`) }
  const generation: number = generationR.value
  const preeditCursorUtf16R = reqNum(data, 'preeditCursorUtf16')
  if (!preeditCursorUtf16R.ok || preeditCursorUtf16R.value === undefined) { return err<EditorCompositionState>(`EditorCompositionState.preeditCursorUtf16: ${preeditCursorUtf16R.error ?? 'missing or wrong type'}`) }
  const preeditCursorUtf16: number = preeditCursorUtf16R.value
  const preeditTextR = reqStr(data, 'preeditText')
  if (!preeditTextR.ok || preeditTextR.value === undefined) { return err<EditorCompositionState>(`EditorCompositionState.preeditText: ${preeditTextR.error ?? 'missing or wrong type'}`) }
  const preeditText: string = preeditTextR.value
  const replaceByteEndExclusiveR = reqNum(data, 'replaceByteEndExclusive')
  if (!replaceByteEndExclusiveR.ok || replaceByteEndExclusiveR.value === undefined) { return err<EditorCompositionState>(`EditorCompositionState.replaceByteEndExclusive: ${replaceByteEndExclusiveR.error ?? 'missing or wrong type'}`) }
  const replaceByteEndExclusive: number = replaceByteEndExclusiveR.value
  const replaceByteStartR = reqNum(data, 'replaceByteStart')
  if (!replaceByteStartR.ok || replaceByteStartR.value === undefined) { return err<EditorCompositionState>(`EditorCompositionState.replaceByteStart: ${replaceByteStartR.error ?? 'missing or wrong type'}`) }
  const replaceByteStart: number = replaceByteStartR.value
  const sessionIdR = reqNum(data, 'sessionId')
  if (!sessionIdR.ok || sessionIdR.value === undefined) { return err<EditorCompositionState>(`EditorCompositionState.sessionId: ${sessionIdR.error ?? 'missing or wrong type'}`) }
  const sessionId: number = sessionIdR.value
  const value: EditorCompositionState = { baseRevision: baseRevision, generation: generation, preeditCursorUtf16: preeditCursorUtf16, preeditText: preeditText, replaceByteEndExclusive: replaceByteEndExclusive, replaceByteStart: replaceByteStart, sessionId: sessionId }
  return ok<EditorCompositionState>(value)
}

export function decodeEditorContentDelta(data: Object): DecodeResult<EditorContentDelta> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<EditorContentDelta>('EditorContentDelta: expected object')
  }
  const deletedCharsR = reqNum(data, 'deletedChars')
  if (!deletedCharsR.ok || deletedCharsR.value === undefined) { return err<EditorContentDelta>(`EditorContentDelta.deletedChars: ${deletedCharsR.error ?? 'missing or wrong type'}`) }
  const deletedChars: number = deletedCharsR.value
  const deletedNonWhitespaceCharsR = reqNum(data, 'deletedNonWhitespaceChars')
  if (!deletedNonWhitespaceCharsR.ok || deletedNonWhitespaceCharsR.value === undefined) { return err<EditorContentDelta>(`EditorContentDelta.deletedNonWhitespaceChars: ${deletedNonWhitespaceCharsR.error ?? 'missing or wrong type'}`) }
  const deletedNonWhitespaceChars: number = deletedNonWhitespaceCharsR.value
  const insertedCharsR = reqNum(data, 'insertedChars')
  if (!insertedCharsR.ok || insertedCharsR.value === undefined) { return err<EditorContentDelta>(`EditorContentDelta.insertedChars: ${insertedCharsR.error ?? 'missing or wrong type'}`) }
  const insertedChars: number = insertedCharsR.value
  const insertedNonWhitespaceCharsR = reqNum(data, 'insertedNonWhitespaceChars')
  if (!insertedNonWhitespaceCharsR.ok || insertedNonWhitespaceCharsR.value === undefined) { return err<EditorContentDelta>(`EditorContentDelta.insertedNonWhitespaceChars: ${insertedNonWhitespaceCharsR.error ?? 'missing or wrong type'}`) }
  const insertedNonWhitespaceChars: number = insertedNonWhitespaceCharsR.value
  const value: EditorContentDelta = { deletedChars: deletedChars, deletedNonWhitespaceChars: deletedNonWhitespaceChars, insertedChars: insertedChars, insertedNonWhitespaceChars: insertedNonWhitespaceChars }
  return ok<EditorContentDelta>(value)
}

export function decodeEditorEditResult(data: Object): DecodeResult<EditorEditResult> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<EditorEditResult>('EditorEditResult: expected object')
  }
  const afterTextSha256R = reqStr(data, 'afterTextSha256')
  if (!afterTextSha256R.ok || afterTextSha256R.value === undefined) { return err<EditorEditResult>(`EditorEditResult.afterTextSha256: ${afterTextSha256R.error ?? 'missing or wrong type'}`) }
  const afterTextSha256: string = afterTextSha256R.value
  const baseRevisionR = reqNum(data, 'baseRevision')
  if (!baseRevisionR.ok || baseRevisionR.value === undefined) { return err<EditorEditResult>(`EditorEditResult.baseRevision: ${baseRevisionR.error ?? 'missing or wrong type'}`) }
  const baseRevision: number = baseRevisionR.value
  const beforeTextSha256R = reqStr(data, 'beforeTextSha256')
  if (!beforeTextSha256R.ok || beforeTextSha256R.value === undefined) { return err<EditorEditResult>(`EditorEditResult.beforeTextSha256: ${beforeTextSha256R.error ?? 'missing or wrong type'}`) }
  const beforeTextSha256: string = beforeTextSha256R.value
  const causeR = reqStr(data, 'cause')
  if (!causeR.ok || causeR.value === undefined) { return err<EditorEditResult>(`EditorEditResult.cause: ${causeR.error ?? 'missing enum'}`) }
  if (!isEditorTransactionCause(causeR.value)) { return err<EditorEditResult>(`EditorEditResult.cause: unknown enum value`) }
  const cause: EditorTransactionCause = causeR.value as EditorTransactionCause
  const changesR = reqArray(data, 'changes')
  if (!changesR.ok) { return err<EditorEditResult>(`EditorEditResult.changes: ${changesR.error ?? 'invalid'}`) }
  const changesSrc: Object[] = changesR.value ?? []
  const changes: EditorChange[] = []
  {
    for (let i = 0; i < changesSrc.length; i++) {
      const item: Object = changesSrc[i]
      const itemR = decodeEditorChange(item)
      if (!itemR.ok || itemR.value === undefined) { return err<EditorEditResult>(`EditorEditResult.changes: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      changes.push(itemR.value)
    }
  }
  const compositionR = optObj(data, 'composition')
  if (!compositionR.ok) { return err<EditorEditResult>(`EditorEditResult.composition: ${compositionR.error ?? 'invalid'}`) }
  let composition: EditorCompositionState | undefined = undefined
  if (compositionR.value !== undefined) {
    const compositionDecoded = decodeEditorCompositionState(compositionR.value)
    if (!compositionDecoded.ok || compositionDecoded.value === undefined) { return err<EditorEditResult>(`EditorEditResult.composition: ${compositionDecoded.error ?? 'decode failed'}`) }
    composition = compositionDecoded.value
  }
  const compositionSessionR = optObj(data, 'compositionSession')
  if (!compositionSessionR.ok) { return err<EditorEditResult>(`EditorEditResult.compositionSession: ${compositionSessionR.error ?? 'invalid'}`) }
  let compositionSession: CompositionSession | undefined = undefined
  if (compositionSessionR.value !== undefined) {
    const compositionSessionDecoded = decodeCompositionSession(compositionSessionR.value)
    if (!compositionSessionDecoded.ok || compositionSessionDecoded.value === undefined) { return err<EditorEditResult>(`EditorEditResult.compositionSession: ${compositionSessionDecoded.error ?? 'decode failed'}`) }
    compositionSession = compositionSessionDecoded.value
  }
  const contentDeltaR = reqObj(data, 'contentDelta')
  if (!contentDeltaR.ok || contentDeltaR.value === undefined) { return err<EditorEditResult>(`EditorEditResult.contentDelta: ${contentDeltaR.error ?? 'missing object'}`) }
  const contentDeltaDecoded = decodeEditorContentDelta(contentDeltaR.value)
  if (!contentDeltaDecoded.ok || contentDeltaDecoded.value === undefined) { return err<EditorEditResult>(`EditorEditResult.contentDelta: ${contentDeltaDecoded.error ?? 'decode failed'}`) }
  const contentDelta: EditorContentDelta = contentDeltaDecoded.value
  const displayPatchesR = reqArray(data, 'displayPatches')
  if (!displayPatchesR.ok) { return err<EditorEditResult>(`EditorEditResult.displayPatches: ${displayPatchesR.error ?? 'invalid'}`) }
  const displayPatchesSrc: Object[] = displayPatchesR.value ?? []
  const displayPatches: DisplayPatch[] = []
  {
    for (let i = 0; i < displayPatchesSrc.length; i++) {
      const item: Object = displayPatchesSrc[i]
      const itemR = decodeDisplayPatch(item)
      if (!itemR.ok || itemR.value === undefined) { return err<EditorEditResult>(`EditorEditResult.displayPatches: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      displayPatches.push(itemR.value)
    }
  }
  const newRevisionR = reqNum(data, 'newRevision')
  if (!newRevisionR.ok || newRevisionR.value === undefined) { return err<EditorEditResult>(`EditorEditResult.newRevision: ${newRevisionR.error ?? 'missing or wrong type'}`) }
  const newRevision: number = newRevisionR.value
  const newSelectionAnchorR = reqNum(data, 'newSelectionAnchor')
  if (!newSelectionAnchorR.ok || newSelectionAnchorR.value === undefined) { return err<EditorEditResult>(`EditorEditResult.newSelectionAnchor: ${newSelectionAnchorR.error ?? 'missing or wrong type'}`) }
  const newSelectionAnchor: number = newSelectionAnchorR.value
  const newSelectionHeadR = reqNum(data, 'newSelectionHead')
  if (!newSelectionHeadR.ok || newSelectionHeadR.value === undefined) { return err<EditorEditResult>(`EditorEditResult.newSelectionHead: ${newSelectionHeadR.error ?? 'missing or wrong type'}`) }
  const newSelectionHead: number = newSelectionHeadR.value
  const offsetMapR = optObj(data, 'offsetMap')
  if (!offsetMapR.ok) { return err<EditorEditResult>(`EditorEditResult.offsetMap: ${offsetMapR.error ?? 'invalid'}`) }
  let offsetMap: OffsetMap | undefined = undefined
  if (offsetMapR.value !== undefined) {
    const offsetMapDecoded = decodeOffsetMap(offsetMapR.value)
    if (!offsetMapDecoded.ok || offsetMapDecoded.value === undefined) { return err<EditorEditResult>(`EditorEditResult.offsetMap: ${offsetMapDecoded.error ?? 'decode failed'}`) }
    offsetMap = offsetMapDecoded.value
  }
  const oldSelectionAnchorR = reqNum(data, 'oldSelectionAnchor')
  if (!oldSelectionAnchorR.ok || oldSelectionAnchorR.value === undefined) { return err<EditorEditResult>(`EditorEditResult.oldSelectionAnchor: ${oldSelectionAnchorR.error ?? 'missing or wrong type'}`) }
  const oldSelectionAnchor: number = oldSelectionAnchorR.value
  const oldSelectionHeadR = reqNum(data, 'oldSelectionHead')
  if (!oldSelectionHeadR.ok || oldSelectionHeadR.value === undefined) { return err<EditorEditResult>(`EditorEditResult.oldSelectionHead: ${oldSelectionHeadR.error ?? 'missing or wrong type'}`) }
  const oldSelectionHead: number = oldSelectionHeadR.value
  const operationKindR = reqStr(data, 'operationKind')
  if (!operationKindR.ok || operationKindR.value === undefined) { return err<EditorEditResult>(`EditorEditResult.operationKind: ${operationKindR.error ?? 'missing enum'}`) }
  if (!isEditorOperationKind(operationKindR.value)) { return err<EditorEditResult>(`EditorEditResult.operationKind: unknown enum value`) }
  const operationKind: EditorOperationKind = operationKindR.value as EditorOperationKind
  const outcomeR = reqStr(data, 'outcome')
  if (!outcomeR.ok || outcomeR.value === undefined) { return err<EditorEditResult>(`EditorEditResult.outcome: ${outcomeR.error ?? 'missing enum'}`) }
  if (!isEditorEditOutcome(outcomeR.value)) { return err<EditorEditResult>(`EditorEditResult.outcome: unknown enum value`) }
  const outcome: EditorEditOutcome = outcomeR.value as EditorEditOutcome
  const transactionIdR = reqNum(data, 'transactionId')
  if (!transactionIdR.ok || transactionIdR.value === undefined) { return err<EditorEditResult>(`EditorEditResult.transactionId: ${transactionIdR.error ?? 'missing or wrong type'}`) }
  const transactionId: number = transactionIdR.value
  const value: EditorEditResult = { afterTextSha256: afterTextSha256, baseRevision: baseRevision, beforeTextSha256: beforeTextSha256, cause: cause, changes: changes, composition: composition, compositionSession: compositionSession, contentDelta: contentDelta, displayPatches: displayPatches, newRevision: newRevision, newSelectionAnchor: newSelectionAnchor, newSelectionHead: newSelectionHead, offsetMap: offsetMap, oldSelectionAnchor: oldSelectionAnchor, oldSelectionHead: oldSelectionHead, operationKind: operationKind, outcome: outcome, transactionId: transactionId }
  return ok<EditorEditResult>(value)
}

export function decodeEditorSessionSnapshot(data: Object): DecodeResult<EditorSessionSnapshot> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<EditorSessionSnapshot>('EditorSessionSnapshot: expected object')
  }
  const chapterIdR = reqStr(data, 'chapterId')
  if (!chapterIdR.ok || chapterIdR.value === undefined) { return err<EditorSessionSnapshot>(`EditorSessionSnapshot.chapterId: ${chapterIdR.error ?? 'missing or wrong type'}`) }
  const chapterId: string = chapterIdR.value
  const compositionR = optObj(data, 'composition')
  if (!compositionR.ok) { return err<EditorSessionSnapshot>(`EditorSessionSnapshot.composition: ${compositionR.error ?? 'invalid'}`) }
  let composition: EditorCompositionState | undefined = undefined
  if (compositionR.value !== undefined) {
    const compositionDecoded = decodeEditorCompositionState(compositionR.value)
    if (!compositionDecoded.ok || compositionDecoded.value === undefined) { return err<EditorSessionSnapshot>(`EditorSessionSnapshot.composition: ${compositionDecoded.error ?? 'decode failed'}`) }
    composition = compositionDecoded.value
  }
  const cursorR = reqNum(data, 'cursor')
  if (!cursorR.ok || cursorR.value === undefined) { return err<EditorSessionSnapshot>(`EditorSessionSnapshot.cursor: ${cursorR.error ?? 'missing or wrong type'}`) }
  const cursor: number = cursorR.value
  const generationR = reqNum(data, 'generation')
  if (!generationR.ok || generationR.value === undefined) { return err<EditorSessionSnapshot>(`EditorSessionSnapshot.generation: ${generationR.error ?? 'missing or wrong type'}`) }
  const generation: number = generationR.value
  const revisionR = reqNum(data, 'revision')
  if (!revisionR.ok || revisionR.value === undefined) { return err<EditorSessionSnapshot>(`EditorSessionSnapshot.revision: ${revisionR.error ?? 'missing or wrong type'}`) }
  const revision: number = revisionR.value
  const selectionAnchorR = reqNum(data, 'selectionAnchor')
  if (!selectionAnchorR.ok || selectionAnchorR.value === undefined) { return err<EditorSessionSnapshot>(`EditorSessionSnapshot.selectionAnchor: ${selectionAnchorR.error ?? 'missing or wrong type'}`) }
  const selectionAnchor: number = selectionAnchorR.value
  const textR = reqStr(data, 'text')
  if (!textR.ok || textR.value === undefined) { return err<EditorSessionSnapshot>(`EditorSessionSnapshot.text: ${textR.error ?? 'missing or wrong type'}`) }
  const text: string = textR.value
  const value: EditorSessionSnapshot = { chapterId: chapterId, composition: composition, cursor: cursor, generation: generation, revision: revision, selectionAnchor: selectionAnchor, text: text }
  return ok<EditorSessionSnapshot>(value)
}

export function decodeOffsetMap(data: Object): DecodeResult<OffsetMap> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<OffsetMap>('OffsetMap: expected object')
  }
  const entriesR = reqArray(data, 'entries')
  if (!entriesR.ok) { return err<OffsetMap>(`OffsetMap.entries: ${entriesR.error ?? 'invalid'}`) }
  const entriesSrc: Object[] = entriesR.value ?? []
  const entries: OffsetMapEntry[] = []
  {
    for (let i = 0; i < entriesSrc.length; i++) {
      const item: Object = entriesSrc[i]
      const itemR = decodeOffsetMapEntry(item)
      if (!itemR.ok || itemR.value === undefined) { return err<OffsetMap>(`OffsetMap.entries: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      entries.push(itemR.value)
    }
  }
  const value: OffsetMap = { entries: entries }
  return ok<OffsetMap>(value)
}

export function decodeOffsetMapEntry(data: Object): DecodeResult<OffsetMapEntry> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<OffsetMapEntry>('OffsetMapEntry: expected object')
  }
  const kindR = reqStr(data, 'kind')
  if (!kindR.ok || kindR.value === undefined) { return err<OffsetMapEntry>(`OffsetMapEntry.kind: ${kindR.error ?? 'missing enum'}`) }
  if (!isOffsetMapKind(kindR.value)) { return err<OffsetMapEntry>(`OffsetMapEntry.kind: unknown enum value`) }
  const kind: OffsetMapKind = kindR.value as OffsetMapKind
  const lengthR = reqNum(data, 'length')
  if (!lengthR.ok || lengthR.value === undefined) { return err<OffsetMapEntry>(`OffsetMapEntry.length: ${lengthR.error ?? 'missing or wrong type'}`) }
  const length: number = lengthR.value
  const newByteOffsetR = reqNum(data, 'newByteOffset')
  if (!newByteOffsetR.ok || newByteOffsetR.value === undefined) { return err<OffsetMapEntry>(`OffsetMapEntry.newByteOffset: ${newByteOffsetR.error ?? 'missing or wrong type'}`) }
  const newByteOffset: number = newByteOffsetR.value
  const oldByteOffsetR = reqNum(data, 'oldByteOffset')
  if (!oldByteOffsetR.ok || oldByteOffsetR.value === undefined) { return err<OffsetMapEntry>(`OffsetMapEntry.oldByteOffset: ${oldByteOffsetR.error ?? 'missing or wrong type'}`) }
  const oldByteOffset: number = oldByteOffsetR.value
  const value: OffsetMapEntry = { kind: kind, length: length, newByteOffset: newByteOffset, oldByteOffset: oldByteOffset }
  return ok<OffsetMapEntry>(value)
}

// </wire-generated>
