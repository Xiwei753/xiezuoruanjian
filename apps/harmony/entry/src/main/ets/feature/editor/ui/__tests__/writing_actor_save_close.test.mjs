// 调用生产协调器的保存队列与关闭事务；仅替换 ArkUI、编辑器和 Core I/O。
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
import { test } from 'node:test'

const source = readFileSync(new URL('../../session/WritingWorkflowCoordinator.ets', import.meta.url), 'utf8')
const methods = [
  'sameVersion', 'sameSaveRequest', 'snapshotSaveSource', 'resolvePredecessorId',
  'isRequestCurrent', 'ensureSnapshotSaved', 'enqueueSaveRequest', 'findReusableSaveEntry',
  'refreshSaveIndicators', 'startSaveDrain', 'finishSaveDrain', 'drainSaveQueue',
  'executeSaveRequest', 'receiptMatchesRequest', 'applySaveReceipt', 'advanceSuccessors',
  'recordSaveFailure', 'performBackgroundSave', 'performGracefulClose', 'closeWithConflictRecovery', 'doGracefulClose', 'reconcileAfterSync'
].map(name => {
  const start = source.search(new RegExp(`^  (?:private )?(?:async )?${name}\\(`, 'm'))
  assert.notEqual(start, -1, name)
  const end = source.indexOf('\n  }', start)
  assert.notEqual(end, -1, name)
  return source.slice(start, end + 4)
}).join('\n')
const hilog = { warn() {}, error() {} }
const emitted = []
const diagnostics = []
const HarmonyDiagnosticEvents = { record: (...args) => diagnostics.push(args) }
const emitter = { emit: ({ eventId }) => emitted.push(eventId) }
const SYNC_DURABLE_COMMIT_EVENT_ID = 1
const CHAPTER_SAVED_EVENT_ID = 2
const WritingTextKey = { SaveError: 'error', SaveFailed: 'failed', AutoSaved: 'auto', Saved: 'saved' }
const TextOffsetMapper = { utf16ToUtf8: (text, end) => Buffer.byteLength(text.slice(0, end)) }
const Actor = eval(stripTypeScriptTypes(`(class Actor { ${methods} })`))
const ok = data => ({ success: true, data })
const version = (revision, contentSha256) => ({ revision, contentSha256, objectGeneration: 'generation' })

function setup(initialText, snapshotText = initialText) {
  let snapshot = { text: snapshotText, revision: 1, composition: null }
  const calls = []
  const proof = []
  let pendingSave
  const initialVersion = version(0, 'base')
  const actor = Object.assign(new Actor(), {
    projectId: 'project', volumeId: 'volume', chapterId: 'chapter', sessionEpoch: 1,
    content: snapshotText, lastSavedContent: initialText, lastSavedVersion: initialVersion,
    hasUnsavedChanges: initialText !== snapshotText, saveQueue: [], activeSaveEntry: null,
    saveDrainRunning: false, saveChainTail: null, closeTask: null, nextSaveRequestId: 1,
    textProvider: key => key, emit() {}, scheduleSaveMessageClear() {},
    recoverConflictForBarrier: async () => null, awaitBridgeIdle: async () => null,
    awaitBridgeFinishEditing: async () => null, finishActiveComposition: async () => ok(true),
    resolveEmptyOverwriteAuthorization: () => false,
    statsQueue: {
      proofCurrentSeq: () => snapshot.revision,
      freezeProofBatchThrough: barrier => proof.filter(event => event.seq <= barrier),
      acknowledgeProofEvents: ids => {
        for (const id of ids) {
          const index = proof.findIndex(event => event.eventId === id)
          if (index >= 0) proof.splice(index, 1)
        }
      }
    },
    buildProofBatch: async entries => JSON.stringify(entries.map(event => event.eventId)),
    proofEventIdsOfBatch: JSON.parse,
    editorCoordinator: {
      getSessionId: () => 1, getSnapshot: () => snapshot, whenIdle: async () => {},
      closeAsync: async () => { calls.push({ kind: 'close' }); return ok(true) }
    },
    bridge: {
      recordEditorChangeStats() { calls.push({ kind: 'unexpected-statistics-write' }) },
      saveChapterVersioned: async (_, text, base, baseContent, __, revision, batchJson) => {
        calls.push({ kind: 'save', text, base, baseContent, revision, proof: JSON.parse(batchJson) })
        return new Promise(resolve => { pendingSave = resolve })
      }
    }
  })
  return {
    actor, calls, proof, initialVersion,
    edit(text, revision) { snapshot = { text, revision, composition: null }; actor.hasUnsavedChanges = true },
    complete(text, ver, transactionId) {
      pendingSave(ok({
        chapterRelativePath: 'volumes/volume/chapters/chapter/chapter.md',
        version: ver, contentLen: Buffer.byteLength(text), transactionId, wordCount: [...text].length
      }))
    },
    fail(errorCode = 'SAVE_FAILED') { pendingSave({ success: false, errorCode }) }
  }
}

async function waitFor(condition) {
  for (let spin = 0; spin < 40 && !condition(); spin++) await Promise.resolve()
  assert.ok(condition(), 'save actor did not reach expected state')
}

test('unchanged text still saves pending proof before closing; duplicate close shares one transaction', async () => {
  const { actor, calls, proof, initialVersion, complete } = setup('同文')
  proof.push({ eventId: 'edit-restored', seq: 1 })
  const task = actor.performGracefulClose()
  const duplicate = actor.performGracefulClose()
  await waitFor(() => calls.length === 1)
  assert.deepEqual(calls[0], {
    kind: 'save', text: '同文', base: initialVersion, baseContent: '同文', revision: 1, proof: ['edit-restored']
  })
  complete('同文', initialVersion, 'proof-only')
  assert.equal(await task, true)
  assert.equal(await duplicate, true)
  assert.deepEqual(calls.map(call => call.kind), ['save', 'close'])
  assert.deepEqual(proof, [])
  assert.deepEqual(emitted.splice(0), [SYNC_DURABLE_COMMIT_EVENT_ID, CHAPTER_SAVED_EVENT_ID])
})

test('failed save keeps proof and blocks close; retry can close only after acknowledgment', async () => {
  const { actor, calls, proof, initialVersion, fail, complete } = setup('原文', '新文')
  proof.push({ eventId: 'pending', seq: 1 })
  const close = actor.performGracefulClose()
  await waitFor(() => calls.length === 1)
  fail()
  assert.equal(await close, false)
  assert.deepEqual(diagnostics.splice(0), [[
    'Error', 'App', 'editor.save.failed', 'WritingWorkflowCoordinator',
    [{ key: 'stage', value: 'commit' }, { key: 'errorCode', value: 'SAVE_FAILED' }]
  ]])
  assert.equal(actor.hasUnsavedChanges, true)
  assert.equal(actor.lastSavedVersion, initialVersion)
  assert.deepEqual(proof.map(event => event.eventId), ['pending'])
  assert.deepEqual(calls.map(call => call.kind), ['save'])
  const retry = actor.performGracefulClose()
  await waitFor(() => calls.length === 2)
  assert.deepEqual(calls[1], calls[0])
  complete('新文', version(1, 'new'), 'retry')
  assert.equal(await retry, true)
  assert.deepEqual(calls.map(call => call.kind), ['save', 'save', 'close'])
  assert.deepEqual(proof, [])
  emitted.splice(0)
})

test('close behind autosave keeps newer text and commits only unacknowledged proof', async () => {
  const { actor, calls, proof, complete, edit } = setup('', '甲')
  proof.push({ eventId: 'first', seq: 1 })
  const auto = actor.performBackgroundSave()
  await waitFor(() => calls.length === 1)
  edit('甲乙', 2)
  proof.push({ eventId: 'latest', seq: 2 })
  const close = actor.performGracefulClose()
  await waitFor(() => actor.saveQueue.length === 1)
  assert.deepEqual(calls.map(call => call.text), ['甲'])
  const first = version(1, 'first')
  complete('甲', first, 'auto')
  assert.equal(await auto, true)
  await waitFor(() => calls.length === 2)
  assert.equal(actor.hasUnsavedChanges, true)
  assert.deepEqual(calls[1], {
    kind: 'save', text: '甲乙', base: first, baseContent: '甲', revision: 2, proof: ['latest']
  })
  complete('甲乙', version(2, 'latest'), 'close')
  assert.equal(await close, true)
  assert.deepEqual(calls.map(call => call.kind), ['save', 'save', 'close'])
  assert.deepEqual(proof, [])
  assert.equal(actor.lastSavedContent, '甲乙')
  assert.equal(actor.hasUnsavedChanges, false)
  emitted.splice(0)
})


test('a rejected replay batch still persists the same nonempty text before closing', async () => {
  const { actor, calls, proof, fail, complete } = setup('磁盘', '没保存的编辑')
  proof.push({ eventId: 'old-proof', seq: 1 })
  const task = actor.performGracefulClose()
  await waitFor(() => calls.length === 1)
  fail('PROOF_BATCH_MISMATCH')
  await waitFor(() => calls.length === 2)
  assert.deepEqual(calls[1], { ...calls[0], proof: [] })
  complete('没保存的编辑', version(1, 'stored'), 'body-only')
  assert.equal(await task, true)
  assert.deepEqual(calls.map(call => call.kind), ['save', 'save', 'close'])
  assert.deepEqual(proof, [])
  assert.equal(actor.lastSavedContent, '没保存的编辑')
  assert.equal(actor.hasUnsavedChanges, false)
  assert.deepEqual(diagnostics.splice(0), [[
    'Warn', 'App', 'editor.save.proof_skipped', 'WritingWorkflowCoordinator',
    [{ key: 'errorCode', value: 'PROOF_BATCH_MISMATCH' }]
  ]])
  emitted.splice(0)
})

test('the recovery write must actually succeed; version rejection keeps the original editing session', async () => {
  const { actor, calls, proof, fail, initialVersion } = setup('磁盘', '修改')
  proof.push({ eventId: 'pending', seq: 1 })
  const task = actor.performGracefulClose()
  await waitFor(() => calls.length === 1)
  fail('PROOF_BATCH_INCOMPLETE')
  await waitFor(() => calls.length === 2)
  fail('CHAPTER_VERSION_CONFLICT')
  assert.equal(await task, false)
  assert.deepEqual(calls.map(call => call.kind), ['save', 'save'])
  assert.equal(actor.lastSavedVersion, initialVersion)
  assert.equal(actor.hasUnsavedChanges, true)
  assert.deepEqual(proof.map(event => event.eventId), ['pending'])
  diagnostics.splice(0)
})

test('a zero-byte overwrite does not use the proof fallback', async () => {
  const { actor, calls, fail } = setup('保留正文', '')
  const task = actor.performGracefulClose()
  await waitFor(() => calls.length === 1)
  fail('EMPTY_OVERWRITE_BLOCKED')
  assert.equal(await task, false)
  assert.deepEqual(calls.map(call => call.kind), ['save'])
  assert.equal(actor.lastSavedContent, '保留正文')
  diagnostics.splice(0)
})

test('failure to build a replay batch does not stop a valid body from reaching disk', async () => {
  const { actor, calls, proof, complete } = setup('旧', '新正文')
  proof.push({ eventId: 'unavailable', seq: 1 })
  actor.buildProofBatch = async () => null
  const task = actor.performGracefulClose()
  await waitFor(() => calls.length === 1)
  assert.deepEqual(calls[0].proof, [])
  complete('新正文', version(1, 'stored'), 'body-only')
  assert.equal(await task, true)
  assert.deepEqual(calls.map(call => call.kind), ['save', 'close'])
  assert.deepEqual(proof, [])
  diagnostics.splice(0)
  emitted.splice(0)
})


test('post-commit sync notification failure cannot block return or retain acknowledged proof', async () => {
  const { actor, calls, proof, complete } = setup('原文', '正文已落盘')
  proof.push({ eventId: 'recorded', seq: 1 })
  const originalEmit = emitter.emit
  emitter.emit = event => {
    if (event.eventId === SYNC_DURABLE_COMMIT_EVENT_ID) throw new Error('fixture: emitter unavailable')
    originalEmit(event)
  }
  try {
    const task = actor.performGracefulClose()
    await waitFor(() => calls.length === 1)
    const committedVersion = version(1, 'durable')
    complete('正文已落盘', committedVersion, 'returned-receipt')
    assert.equal(await task, true)
    assert.equal(actor.lastSavedVersion, committedVersion)
    assert.equal(actor.hasUnsavedChanges, false)
    assert.deepEqual(proof, [])
    assert.deepEqual(calls.map(call => call.kind), ['save', 'close'])
    assert.deepEqual(emitted.splice(0), [CHAPTER_SAVED_EVENT_ID])
  } finally {
    emitter.emit = originalEmit
  }
})

test('sync does not transfer the chapter body when the persisted version is unchanged', async () => {
  const { actor } = setup('原文')
  const calls = []
  actor.syncBarrierHeld = true
  actor.bridge.readChapterVersion = async id => {
    calls.push(id)
    return ok({ ...actor.lastSavedVersion })
  }
  actor.bridge.loadChapter = async () => assert.fail('unchanged body was loaded')
  assert.equal(await actor.reconcileAfterSync(), true)
  assert.deepEqual(calls, ['chapter'])
})

test('sync reads and uses the chapter body when its persisted version changes', async () => {
  const { actor } = setup('原文')
  const calls = []
  const incoming = version(1, 'incoming')
  actor.syncBarrierHeld = true
  actor.bridge.readChapterVersion = async () => {
    calls.push('version')
    return ok(incoming)
  }
  actor.bridge.loadChapter = async () => {
    calls.push('body')
    return ok({ content: '远端正文', version: incoming, meta: { wordCount: 4 } })
  }
  actor.beginSessionBoundary = () => 2
  actor.isReconcileCurrent = () => true
  actor.editorCoordinator.whenIdle = async () => {}
  // 会话正关闭；生产流程只更新持久化基线，不重开编辑器。
  actor.editorCoordinator.getSnapshot = () => null
  assert.equal(await actor.reconcileAfterSync(), true)
  assert.deepEqual(calls, ['version', 'body'])
  assert.equal(actor.lastSavedContent, '远端正文')
  assert.equal(actor.lastSavedVersion, incoming)
})

test('sync cannot overwrite the session if the version probe fails', async () => {
  const { actor } = setup('原文')
  actor.syncBarrierHeld = true
  actor.bridge.readChapterVersion = async () => ({ success: false })
  actor.bridge.loadChapter = async () => assert.fail('failed probe must not load the body')
  assert.equal(await actor.reconcileAfterSync(), false)
  assert.equal(actor.lastSavedContent, '原文')
})
