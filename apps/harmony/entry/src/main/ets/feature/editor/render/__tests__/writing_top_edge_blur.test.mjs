import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { test } from 'node:test'
import { runInNewContext } from 'node:vm'

const source = readFileSync(new URL('../WritingTopEdgeBlur.ets', import.meta.url), 'utf8')
const stopsFor = runInNewContext(source.replace('export function', 'function')
  .replace('heightVp: number): FractionStop[]', 'heightVp)') + '\nwritingTopEdgeBlurStops')

test('the falloff spans a fixed distance, not a percentage of the page', () => {
  for (const height of [300, 480, 800, 1100]) {
    const stops = stopsFor(height)
    assert.equal(stops[0][0], 1)
    assert.equal(stops[2][0], 0)
    assert.equal(stops[2][1] * height, 20)
    assert.equal(stops[3][0], 0)
  }
})

test('short editor heights still produce ordered ArkUI stops', () => {
  for (const height of [1, 12, 30, 100]) {
    const stops = stopsFor(height)
    assert.ok(stops.every((stop, index) => index === 0 || stop[1] > stops[index - 1][1]))
  }
})
