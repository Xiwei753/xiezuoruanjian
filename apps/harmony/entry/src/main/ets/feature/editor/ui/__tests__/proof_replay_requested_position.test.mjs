import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
import test from 'node:test'

const displaySrc = readFileSync(new URL('../ProofReplayDisplay.ets', import.meta.url), 'utf8')
const display = await import('data:text/javascript,' + encodeURIComponent(stripTypeScriptTypes(displaySrc)))

const src = readFileSync(new URL('../ProofReplayPanel.ets', import.meta.url), 'utf8')
const requests = src.slice(src.indexOf('  aboutToAppear()'), src.indexOf('  private scheduleNext()'))
const buttons = [...src.matchAll(/Button\('(上一步|下一步)'\)[\s\S]*?\.enabled\(([^\n]+)\)\s*\.onClick\(\(\) => \{([^}]+)\}\)/g)]
assert.equal(buttons.length, 2)
const handlers = buttons.map(([, name, enabled, code]) => `[${JSON.stringify(name)}]() { if (${enabled}) { ${code} } }`).join('\n')
const Panel = new Function('return ' + stripTypeScriptTypes(`(() => {
  const proofDeviceLabel = (_, id, names) => names?.[id] ?? "未知设备"
  const proofFrameMetadata = (id, source, timestampMs, deviceName) => ({ id, source, timestampMs, deviceName })
  return class {
    eventPosition = 2
    requestedPosition = 2
    totalEvents = 4
    chapterId = 'chapter'
    deviceId = 'device'
    requestVersion = 0
    timerId = -1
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
  await give(view, 2, frame(3, { eventId: 'accepted', source: 'HumanTyped', timestampMs: 123 }))
  await give(view, 0, { success: false, userMessage: 'old failure' })
  await give(view, 1, frame(4, { eventId: 'stale', timestampMs: 456 }))
  assert.equal(view.eventPosition, 3)
  assert.deepEqual(view.frameMetadata, { id: 'accepted', source: 'HumanTyped', timestampMs: 123, deviceName: "未知设备" })
  assert.equal(view.errors, '')
})

test('failure resets pending position to the painted frame for retry', async () => {
  const view = new Panel()
  view['下一步']()
  await give(view, 0, { success: false, userMessage: 'retry' })
  view['下一步']()
  await give(view, 1, frame(3))
  assert.deepEqual(view.queued.map(p => p.targetIndex), [3, 3])
  assert.deepEqual(view.frameMetadata, { id: '', source: '', timestampMs: 0, deviceName: "未知设备" })
})


test('source line shows its event device and hides unknown device IDs', async () => {
  const view = new Panel()
  const load = view.loadFrame(3)
  await give(view, 0, frame(3, {
    eventId: 'edit', source: 'sync_remote', timestampMs: 123,
    deviceId: 'local', eventDeviceId: 'author', deviceAliases: { local: 'c204', author: 'Pocket 2' }
  }))
  await load
  assert.equal(view.frameMetadata.deviceName, 'Pocket 2')
  assert.equal(view.deviceId, 'local')
  assert.equal(display.proofDeviceLabel([], 'internal-id'), '未知设备')
  assert.equal(display.proofDeviceLabel([{deviceId: 'local', platform: 'desktop', deviceClass: 'desktop'}], 'local'), 'Linux 电脑')
  assert.match(display.proofFrameMetadata('edit', 'human_typed', 123, 'c204'), /^来源：键盘输入 · c204 · 发生时间 /)
})
