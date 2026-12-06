import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
import test from 'node:test'

const src = readFileSync(new URL('../StarMapProofReplayPanel.ets', import.meta.url), 'utf8')
const requests = src.slice(src.indexOf('  aboutToAppear()'), src.indexOf('  private focusLabel()'))
const buttons = [...src.matchAll(/Button\('(上一步|下一步)'\)[\s\S]*?\.enabled\(([^\n]+)\)\s*\.onClick\(\(\) => \{([^}]+)\}\)/g)]
assert.equal(buttons.length, 2)
const handlers = buttons.map(([, name, enabled, code]) => `[${JSON.stringify(name)}]() { if (${enabled}) { ${code} } }`).join('\n')
const Panel = new Function('return ' + stripTypeScriptTypes(`class Panel {
  requestVersion = 0
  requestedPosition = 0
  playhead = 0
  totalEvents = 2
  starmapId = 'test-map'
  errorMessage = ''
  queued = []
  bridge = { replayStarMapProof: raw => new Promise(resolve => this.queued.push({ ...JSON.parse(raw), resolve })) }
  stopPlayback() {}
  draw() {}
  ${requests}
  ${handlers}
}`))()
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
