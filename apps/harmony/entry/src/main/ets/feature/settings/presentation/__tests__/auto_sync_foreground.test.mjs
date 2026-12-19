import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
import test from 'node:test'

const source = readFileSync(new URL('../HarmonyAutoSyncScheduler.ets', import.meta.url), 'utf8')
// Run the real scheduler with deterministic I/O; no Harmony runtime or timers.
const script = stripTypeScriptTypes(source.slice(source.indexOf("const TAG =")).replace('export class ', 'class '))
const drain = () => new Promise(resolve => setImmediate(resolve))

function fixture(syncState) {
  const calls = []
  let mutationReads = 0
  const config = { enabled: true, autoSync: true, syncIntervalSeconds: 600 }
  const bridge = {
    async loadSyncConfig() { return { success: true, data: config } },
    async hasPendingMutations() {
      mutationReads += 1
      return { success: true, data: false }
    },
    async loadFullSyncState() {
      return { success: true, data: syncState ?? {
        last_success_time: null,
        last_attempt_time: Math.floor(Date.now() / 1000),
        failed_targets: ['synthetic']
      } }
    }
  }
  const controller = {
    retryDelayMs() { return 0 },
    async performSync(source, trigger) {
      calls.push([source, trigger])
      return { phase: 'failed', overallStatus: 'partial_conflict', errorCode: 'SYNC_CONFLICT' }
    }
  }
  const evaluate = new Function('NativeSyncBridge', 'NativeCoreModule', 'SyncOperationController',
    'NearbyDeviceSyncCoordinator', 'hilog', 'setInterval', 'setTimeout', 'clearInterval', 'clearTimeout',
    script + '\nreturn HarmonyAutoSyncScheduler.getInstance()')
  const scheduler = evaluate(class { constructor() { return bridge } }, class {},
    { getInstance: () => controller }, { getInstance: () => ({ requestAllSessionsSync() {} }) },
    { info() {}, warn() {} }, () => 1, () => 2, () => {}, () => {})
  scheduler.reconfigure(config)
  return { scheduler, calls, mutationReads: () => mutationReads }
}

test('duplicate foreground and Core-ready notifications do not repeat a failed handoff', async () => {
  const { scheduler, calls, mutationReads } = fixture()
  scheduler.onForeground()
  await drain()
  assert.deepEqual(calls, [['auto', 'foreground_handoff']])
  const initialReads = mutationReads()
  scheduler.onForeground()
  await drain()
  scheduler.onForeground()
  await drain()
  // Let the first ready event happen before the second idempotent announcement.
  await scheduler.onCoreReady()
  await drain()
  assert.equal(calls.at(-1)[1], 'startup')
  await scheduler.onCoreReady()
  await drain()

  assert.deepEqual(calls, [['auto', 'foreground_handoff'], ['auto', 'startup']])
  assert.equal(mutationReads(), initialReads + 1)
  assert.notEqual(scheduler.handoffPendingGeneration, 0)
})

test('real background-to-foreground and network recovery can retry a failed handoff', async () => {
  const { scheduler, calls } = fixture()
  scheduler.onForeground()
  await drain()
  scheduler.onBackground()
  scheduler.onForeground()
  await drain()
  scheduler.onNetworkRestored()
  await drain()
  assert.deepEqual(calls, [
    ['auto', 'foreground_handoff'], ['auto', 'foreground_handoff'], ['auto', 'handoff_retry']
  ])
  assert.notEqual(scheduler.handoffPendingGeneration, 0)
})

test('a failed sync leaves the next timer wake to Core even with a recent success', async () => {
  const now = Math.floor(Date.now() / 1000)
  const { scheduler, calls } = fixture({
    last_success_time: now - 120,
    last_attempt_time: now - 61,
    failed_targets: ['remote_probe']
  })
  await scheduler.runIfDue()
  assert.deepEqual(calls, [['auto', 'auto_timer']])
})

test('durable commit after a recent failed attempt waits for the configured interval', async () => {
  const now = Math.floor(Date.now() / 1000)
  const { scheduler, calls } = fixture({
    last_success_time: now - 3600,
    last_attempt_time: now - 5,
    overall_status: 'recoverable_error',
    failed_targets: ['app']
  })
  scheduler.onDurableCommit()
  await drain()
  assert.deepEqual(calls, [])
})

test('a successful sync still honors the normal configured interval', async () => {
  const now = Math.floor(Date.now() / 1000)
  const { scheduler, calls } = fixture({
    last_success_time: now - 120,
    last_attempt_time: now - 120,
    failed_targets: []
  })
  await scheduler.runIfDue()
  assert.deepEqual(calls, [])
})
