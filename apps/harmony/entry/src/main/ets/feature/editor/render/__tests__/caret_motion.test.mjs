import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
import { test } from 'node:test'

// Execute the production motion model with deterministic frame timestamps.
const source = readFileSync(new URL('../CaretMotion.ets', import.meta.url), 'utf8')
const { CaretMotion } = await import('data:text/javascript;base64,' +
  Buffer.from(stripTypeScriptTypes(source)).toString('base64'))

test('a distant second tap restarts from the last visible frame on both axes', () => {
  const motion = new CaretMotion()
  motion.snap(0, 0)
  motion.retarget(320, 480, 100)
  assert.deepEqual(motion.sample(1000), { x: 0, y: 0 })
  const before = motion.sample(1050)
  assert.deepEqual(before, { x: 280, y: 420 })
  motion.retarget(20, 100, 100)
  assert.deepEqual(motion.sample(1066), before)
  const after = motion.sample(1116)
  assert.deepEqual(after, { x: 52.5, y: 140 })
  assert.deepEqual(motion.sample(1166), { x: 20, y: 100 })
  assert.equal(motion.active, false)
})

test('several rapid taps coalesce to the latest target, not the old endpoint', () => {
  const motion = new CaretMotion()
  motion.snap(10, 10)
  motion.retarget(200, 150, 64)
  motion.retarget(30, 800, 64)
  motion.retarget(70, 30, 64)
  assert.deepEqual(motion.sample(1000), { x: 10, y: 10 })
  const frame = motion.sample(1032)
  motion.retarget(70, 30, 64)
  assert.deepEqual(frame, { x: 62.5, y: 27.5 })
  assert.deepEqual(motion.sample(1064), { x: 70, y: 30 })
  assert.equal(motion.active, false)
})

test('scroll and zero-duration setting cancel an in-flight route immediately', () => {
  const motion = new CaretMotion()
  motion.retarget(20, 200, 100)
  motion.sample(1000)
  motion.sample(1020)
  assert.deepEqual(motion.snap(7, 10), { x: 7, y: 10 })
  assert.deepEqual(motion.sample(1100), { x: 7, y: 10 })
  motion.retarget(60, 80, 100)
  motion.retarget(40, 90, 0)
  assert.deepEqual(motion.sample(1200), { x: 40, y: 90 })
  assert.equal(motion.active, false)
})
