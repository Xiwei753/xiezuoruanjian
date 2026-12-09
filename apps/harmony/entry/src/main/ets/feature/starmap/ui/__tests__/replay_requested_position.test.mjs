import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
import test from 'node:test'

const src = readFileSync(new URL('../StarMapProofReplayPanel.ets', import.meta.url), 'utf8')
const requests = src.slice(src.indexOf('  aboutToAppear()'), src.indexOf('  private focusLabel()'))
const playback = src.slice(src.indexOf('  private stopPlayback()'), src.indexOf('  private cycleSpeed()'))
const buttons = [...src.matchAll(/Button\('(上一步|下一步)'\)[\s\S]*?\.enabled\(([^\n]+)\)\s*\.onClick\(\(\) => \{([^}]+)\}\)/g)]
assert.equal(buttons.length, 2)
const handlers = buttons.map(([, name, enabled, code]) => `[${JSON.stringify(name)}]() { if (${enabled}) { ${code} } }`).join('\n')
const addTimeout = (view, callback) => {
  const handle = ++view.nextTimeout
  view.timeouts.set(handle, callback)
  return handle
}
const removeTimeout = (view, handle) => view.timeouts.delete(handle)
const Panel = new Function('assert', 'addTimeout', 'removeTimeout', 'return ' + stripTypeScriptTypes(`class Panel {
  requestVersion = 0
  requestedPosition = 0
  playhead = 0
  totalEvents = 2
  starmapId = 'test-map'
  errorMessage = ''
  queued = []
  bridge = { replayStarMapProof: raw => new Promise(resolve => this.queued.push({ ...JSON.parse(raw), resolve })) }
  timer = -1
  playing = false
  playbackSpeed = 1
  timeouts = new Map()
  nextTimeout = 0
  advanceClock() {
    const job = this.timeouts.entries().next().value
    assert.ok(job)
    this.timeouts.delete(job[0])
    job[1]()
  }
  draw() {}
  ${requests}
  ${playback.replaceAll('setTimeout(', 'addTimeout(this, ').replaceAll('clearTimeout(', 'removeTimeout(this, ')}
  ${handlers}
}`))(assert, addTimeout, removeTimeout)
const frame = (position) => ({
  success: true, data: { position, totalEvents: 2, rootStarmapId: 'test-map', state: { graph: {} } },
})
async function deliver(view, index, result) {
  view.queued[index].resolve(result)
  await Promise.resolve()
}
const positions = (view) => view.queued.map(q => q.targetPosition)

test('rapid steps are counted before a frame paints and stale replies stay ignored', async () => {
  const view = new Panel()
  view['下一步']()
  view['下一步']()
  view['下一步']() // the pending last position already prevents exceeding the available history
  view['上一步']()
  assert.deepEqual(positions(view), [1, 2, 1])
  assert.equal(view.playhead, 0)
  await deliver(view, 2, frame(1))
  await deliver(view, 0, { success: false, userMessage: 'old error' })
  await deliver(view, 1, frame(2))
  assert.equal(view.playhead, 1)
  assert.equal(view.errorMessage, '')
})

test('the latest failure restores the previous displayed position, and reopening invalidates old replies', async () => {
  const view = new Panel()
  view['下一步']()
  await deliver(view, 0, { success: false, userMessage: 'retry' })
  view['下一步']()
  assert.deepEqual(positions(view), [1, 1])
  view.aboutToDisappear()
  view.aboutToAppear()
  assert.deepEqual(positions(view), [1, 1, 0])
  await deliver(view, 1, frame(1))
  assert.equal(view.playhead, 0)
  assert.equal(view.errorMessage, 'retry')
  await deliver(view, 2, frame(0))
  assert.equal(view.errorMessage, '')
})

test('pausing freezes the visible star map even if an autoplay frame is already in flight', async () => {
  const view = new Panel()
  await view.togglePlayback()
  assert.equal(view.playing, true)
  view.advanceClock()
  assert.deepEqual(positions(view), [1])
  await view.togglePlayback()
  assert.equal(view.playing, false)
  await deliver(view, 0, frame(1))
  assert.equal(view.playhead, 0)
  assert.equal(view.requestedPosition, 0)
  assert.equal(view.timeouts.size, 0)
  await view.togglePlayback()
  view.advanceClock()
  assert.deepEqual(positions(view), [1, 1])
  await deliver(view, 1, frame(1))
  assert.equal(view.playhead, 1)
  assert.equal(view.timeouts.size, 1)
})

test('pausing at the end cancels the pending autoplay rewind', async () => {
  const view = new Panel()
  view.playhead = view.totalEvents
  view.requestedPosition = view.totalEvents
  const rewind = view.togglePlayback()
  assert.deepEqual(positions(view), [0])
  await view.togglePlayback()
  await deliver(view, 0, frame(0))
  await rewind
  assert.equal(view.playing, false)
  assert.equal(view.playhead, 2)
  assert.equal(view.requestedPosition, 2)
  assert.equal(view.timeouts.size, 0)
})
