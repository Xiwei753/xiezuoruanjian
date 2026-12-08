import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
import test from 'node:test'

const src = readFileSync(new URL('../ProofReplayPanel.ets', import.meta.url), 'utf8')
const requests = src.slice(src.indexOf('  aboutToAppear()'), src.indexOf('  private scheduleNext()'))
const buttons = [...src.matchAll(/Button\('(上一步|下一步)'\)[\s\S]*?\.enabled\(([^\n]+)\)\s*\.onClick\(\(\) => \{([^}]+)\}\)/g)]
assert.equal(buttons.length, 2)
const handlers = buttons.map(([, name, enabled, code]) => `[${JSON.stringify(name)}]() { if (${enabled}) { ${code} } }`).join('\n')
const Panel = new Function('return ' + stripTypeScriptTypes(`(() => {
  const getHandwritingRanges = async (_family, edit) => [edit]
  const handwritingClipAtProgress = (_layout, _ranges, _family, _w, _h, progress) => progress
  const proofSourceDeviceName = (id) => id
  const proofFrameMetadata = (id, source, timestampMs, device) => ({ id, source, timestampMs, device })
  return class {
    eventPosition = 2
    requestedPosition = 2
    totalEvents = 4
    chapterId = 'chapter'
    deviceId = 'device'
    requestVersion = 0
    timerId = -1
    inkFamily = 'Sample'
    speed = 1
    inkFrame = {}
    inkController = { getLayoutManager: () => ({}) }
    getUIContext() { return { vp2px: x => x, postFrameCallback() {} } }
    queued = []
    coordinator = { replayChapterProof: raw => new Promise(resolve => this.queued.push({ ...JSON.parse(raw), resolve })) }
    ${requests}
    ${handlers}
  }
})()`))()
const frame = (position, options = {}) => ({ success: true, data: { position, totalEvents: 4, ...options } })
async function give(view, i, result) {
  view.queued[i].resolve(result)
  await Promise.resolve()
}

test('rapid steps use pending position and only accepted frame changes the visible source', async () => {
  const view = new Panel()
  view['下一步']()
  view['下一步']()
  view['下一步']()
  view['上一步']()
  assert.deepEqual(view.queued.map(p => p.targetIndex), [3, 4, 3])
  assert.equal(view.eventPosition, 2)
  await give(view, 2, frame(3, { eventId: 'accepted', source: 'HumanTyped', timestampMs: 123, eventDeviceId: 'desk' }))
  await give(view, 0, { success: false, userMessage: 'old failure' })
  await give(view, 1, frame(4, { eventId: 'stale', timestampMs: 456 }))
  assert.equal(view.eventPosition, 3)
  assert.deepEqual(view.frameMetadata, { id: 'accepted', source: 'HumanTyped', timestampMs: 123, device: 'desk' })
  assert.equal(view.errors, '')
  view['下一步']()
  assert.equal(view.queued[3].deviceId, undefined, 'the prior source must not scope the next request')
})

test('failure resets pending position to the painted frame for retry', async () => {
  const view = new Panel()
  view['下一步']()
  await give(view, 0, { success: false, userMessage: 'retry' })
  view['下一步']()
  await give(view, 1, frame(3))
  assert.deepEqual(view.queued.map(p => p.targetIndex), [3, 3])
  assert.deepEqual(view.frameMetadata, { id: '', source: '', timestampMs: 0, device: '' })
})

test('forward replay keeps erased text only for the reverse stroke transition', async () => {
  const view = new Panel()
  view.text = '左0右'
  view.valid = true
  view.playing = true
  const current = view.loadFrame(3, true)
  await give(view, 0, frame(3, { valid: true, text: '左右', inkEdit: {
    erase: true, utf16Offset: 1, text: '0'
  } }))
  await current
  assert.equal(view.text, '左右', 'canonical state advances exactly once')
  assert.equal(view.inkPreviewText, '左0右', 'layout retains the glyph during reverse animation')
  view.drawReplayInk()
  assert.equal(view.inkClip, 1)
  view.inkStarted = Date.now() - Math.floor(view.inkDuration / 2)
  view.drawReplayInk()
  assert.ok(view.inkClip > 0 && view.inkClip < 1)
  view.inkStarted = Date.now() - view.inkDuration - 1
  view.drawReplayInk()
  assert.equal(view.inkPreviewText, undefined)
  assert.equal(view.inkClip, undefined)
})

test('typing grows ink but jumping or discontinuous versions stay static', async () => {
  const view = new Panel()
  view.valid = true
  view.text = '左右'
  view.playing = true
  let pending = view.loadFrame(3, true)
  await give(view, 0, frame(3, { valid: true, text: '左0右', inkEdit: {
    erase: false, utf16Offset: 1, text: '0'
  } }))
  await pending
  view.drawReplayInk()
  assert.equal(view.inkClip, 0)
  pending = view.loadFrame(4, true)
  await give(view, 1, frame(4, { valid: true, timelineDiscontinuity: true, text: '左右', inkEdit: {
    erase: true, utf16Offset: 1, text: '0'
  } }))
  await pending
  assert.equal(view.inkPreviewText, undefined)
  assert.equal(view.text, '左右')
})
