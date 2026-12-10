import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
import test from 'node:test'

const read = name => readFileSync(new URL('../' + name + '.ets', import.meta.url), 'utf8')
const types = stripTypeScriptTypes(read('SyncRunTypes').replace(/^export /gm, ''))
const source = read('SyncOperationController')
const controller = stripTypeScriptTypes(source.slice(source.indexOf('// 同步完成事件 ID')).replace(/^export /gm, ''))

function fixture() {
  const create = new Function('NativeSyncBridge', 'NativeCoreModule', 'SyncRunPresentationState', 'hilog',
    types + '\n' + controller + '\nreturn SyncOperationController.getInstance()')
  const runtime = create(class {}, class {}, { getInstance: () => ({ begin() {}, finish() {} }) },
    { info() {}, warn() {}, error() {} })
  const runs = []
  runtime.executeSync = (_startedAtMs, trigger) => new Promise(resolve => runs.push({ trigger, resolve }))
  runtime.recordSyncStarted = () => {}
  runtime.recordSyncFinished = () => {}
  runtime.committedAutoSyncActive = async () => true
  return { runtime, runs }
}

test('repeated foreground events join the startup run, including its failure outcome', async () => {
  const { runtime, runs } = fixture()
  const startup = runtime.performSync('auto', 'startup')
  assert.equal(runtime.performSync('auto', 'foreground_handoff'), startup)
  assert.equal(runtime.performSync('auto', 'foreground_handoff'), startup)
  runs[0].resolve({ phase: 'failed' })
  assert.equal((await startup).phase, 'failed')
  await new Promise(resolve => setImmediate(resolve))
  assert.deepEqual(runs.map(run => run.trigger), ['startup'])
})

for (const trigger of ['background_handoff', 'durable_commit']) {
  test(trigger + ' still syncs data saved after the current snapshot', async () => {
    const { runtime, runs } = fixture()
    const active = runtime.performSync('auto', 'startup')
    const followUp = runtime.performSync('auto', trigger)
    assert.notEqual(followUp, active)
    assert.equal(runtime.performSync('auto', 'foreground_handoff'), active)
    runs[0].resolve({ phase: 'success' })
    await active
    await new Promise(resolve => setImmediate(resolve))
    assert.deepEqual(runs.map(run => run.trigger), ['startup', trigger])
    runs[1].resolve({ phase: 'success' })
    assert.equal((await followUp).phase, 'success')
  })
}
