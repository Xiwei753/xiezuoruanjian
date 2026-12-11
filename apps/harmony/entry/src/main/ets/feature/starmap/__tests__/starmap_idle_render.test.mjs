import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import test from 'node:test'

function component(name) {
  return readFileSync(new URL(`../ui/${name}.ets`, import.meta.url), 'utf8')
}

test('idle star map does not push frame-clock state down the nested scene tree', () => {
  const screen = component('StarMapScreen')
  assert.doesNotMatch(screen, /iterations\s*:\s*-1/)
  for (const componentName of ['StarMapScreen', 'StarMapEmbedScene', 'StarMapScene']) {
    assert.doesNotMatch(component(componentName), /motionProgress|moveEdgeWithWobble/)
  }
})

test('normal drawing and hit geometry share the routed edges, with a separate connection preview', () => {
  const scene = component('StarMapScene')
  assert.match(scene, /sceneHandle\.sync\(\s*this\.nodeRects, this\.getEmbedInstanceIds\(\), this\.localEdgeRenders,/)
  assert.match(scene, /this\.routedPreviewRenders === null \?\s*this\.localEdgeRenders : this\.routedPreviewRenders/)
  assert.match(scene, /\bDRAG_LIFT_SCALE: number = 1\.04/)
})
