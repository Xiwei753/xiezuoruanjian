import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
import test from 'node:test'

const source = readFileSync(new URL('../SyncConflictViewModel.ets', import.meta.url), 'utf8')
const script = stripTypeScriptTypes(source.slice(source.indexOf('interface PeerConflictResolution'))
  .replace(/@ObservedV2\s*|@Trace\s*/g, '').replace(/\bexport /g, ''))
const entry = { targetKind: 'app', projectId: '', projectTitle: '',
  path: 'starmaps/test/nodes/example.json', kind: 'remote_deleted', createdAt: 1, conflictRevision: 'example' }
const list = (data) => ({ success: true, data })

async function fixture({ receipt, refreshed, aligned = true }) {
  const remaining = [list([entry]), refreshed]
  let reads = 0
  const bridge = {
    async listAllSyncConflicts() {
      reads++
      return remaining.shift()
    },
    async resolveSyncConflict() { return receipt }
  }
  const ctor = new Function('NativeSyncBridge', 'NativeCoreModule', 'ActiveWritingSessionRegistry', 'SyncPreflightError',
    'hilog', script + '\nreturn SyncConflictViewModel')
  const Model = ctor(class { constructor() { return bridge } }, class {},
    { getInstance: () => ({ withSyncBarrier: (action) => action({ reconcileAfterSync: async () => aligned }) }) },
    class extends Error {}, { info() {}, error() {} })
  const vm = new Model(false)
  await vm.loadConflicts()
  return { vm, item: vm.items[0], reads: () => reads }
}

test('a stale conflict disappears after a failed request without being reported as a new success', async () => {
  const f = await fixture({ receipt: { success: false, errorCode: 'OTHER' }, refreshed: list([]) })
  assert.equal(await f.vm.resolve(f.item, 'take_remote'), false)
  assert.equal(f.vm.remainingCount, 0)
  assert.equal(f.vm.resolveNoticeCode, 'SYNC_CONFLICT_NO_LONGER_LISTED')
  assert.equal(f.reads(), 2)
})

test('a real failure stays visible when the record still exists', async () => {
  const f = await fixture({ receipt: { success: false, errorCode: 'IO_ERROR' }, refreshed: list([entry]) })
  assert.equal(await f.vm.resolve(f.item, 'take_remote'), false)
  assert.equal(f.vm.remainingCount, 1)
  assert.equal(f.vm.items[0].actionErrorCode, 'IO_ERROR')
})

test('an accepted decision waits for confirmation; a read failure preserves the last count', async () => {
  const f = await fixture({ receipt: { success: true, data: true },
    refreshed: { success: false, errorCode: 'IO_ERROR' } })
  assert.equal(await f.vm.resolve(f.item, 'take_remote'), false)
  assert.equal(f.vm.remainingCount, 1)
  assert.equal(f.vm.listErrorCode, 'IO_ERROR')
})

test('queueing an old conflict for the next sync is not a completed decision', async () => {
  const f = await fixture({ receipt: { success: true, data: false }, refreshed: list([entry]) })
  assert.equal(await f.vm.resolve(f.item, 'take_remote'), false)
  assert.equal(f.vm.resolveNoticeCode, 'SYNC_REMOTE_QUEUED')
})

test('a confirmed commit keeps the editor refresh warning without reporting failure', async () => {
  const f = await fixture({ receipt: { success: true, data: true }, refreshed: list([]), aligned: false })
  assert.equal(await f.vm.resolve(f.item, 'take_remote'), true)
  assert.equal(f.vm.remainingCount, 0)
  assert.equal(f.vm.resolveNoticeCode, 'SYNC_SESSION_UNALIGNED')
})
