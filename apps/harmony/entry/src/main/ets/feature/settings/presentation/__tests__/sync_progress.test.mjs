import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
import test from 'node:test'

function loadPresentation() {
  const source = readFileSync(new URL('../SyncRunPresentationState.ets', import.meta.url), 'utf8')
  const script = stripTypeScriptTypes(source.replace(/^import .*\n/gm, '').replace(/^export /gm, ''))
  return new Function(script + '\nreturn { state: SyncRunPresentationState.getInstance(), syncProgressLabel }')()
}

test('renders only Core stages and real group counts', () => {
  const { state, syncProgressLabel } = loadPresentation()
  const snapshots = []
  state.subscribe(snapshot => snapshots.push(snapshot))
  state.begin('manual')
  assert.equal(syncProgressLabel(state.snapshot().progress), '正在同步…')
  state.updateProgress({ phase: 'provider_init', finished_targets: 0, total_targets: 0 })
  assert.equal(syncProgressLabel(state.snapshot().progress), '正在连接远端…')
  state.updateProgress({ phase: 'transfer', finished_targets: 1, total_targets: 3 })
  assert.match(syncProgressLabel(state.snapshot().progress), /已处理 1\/3 组/)
  state.updateProgress({ phase: 'transfer', finished_targets: 1, total_targets: 3 })
  state.updateProgress({ phase: null, finished_targets: 0, total_targets: 0 })
  assert.equal(snapshots.length, 3)
  state.updateProgress({ phase: 'remote_publish', finished_targets: 3, total_targets: 3 })
  assert.equal(syncProgressLabel(state.snapshot().progress), '正在提交到远端…')
})

test('joining automatic sync reveals the same run; terminal and next run clear progress', () => {
  const { state } = loadPresentation()
  state.begin('auto')
  state.updateProgress({ phase: 'transfer', finished_targets: 1, total_targets: 2 })
  const startedAt = state.snapshot().startedAtMs
  state.revealProgress()
  assert.equal(state.snapshot().requestedByUser, true)
  assert.equal(state.snapshot().source, 'auto')
  assert.equal(state.snapshot().startedAtMs, startedAt)
  assert.equal(state.snapshot().progress.finished_targets, 1)
  state.finish({ phase: 'failed', message: 'synthetic failure' })
  state.updateProgress({ phase: 'remote_publish', finished_targets: 2, total_targets: 2 })
  assert.equal(state.snapshot().progress, undefined)
  assert.equal(state.snapshot().phase, 'failed')
  state.begin('manual')
  assert.equal(state.snapshot().requestedByUser, undefined)
  assert.equal(state.snapshot().progress, undefined)
})
