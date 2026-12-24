import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
import test from 'node:test'

const source = readFileSync(new URL('../../platform/StarMapGestureState.ets', import.meta.url), 'utf8')
const cleaned = source.replace(/^import .*$/gm, '').replace(/^export /gm, '')
const tracker = new Function('isSameScenePath', stripTypeScriptTypes(cleaned) + '\nreturn StarMapGestureStateTracker')(
  (a, b) => JSON.stringify(a) === JSON.stringify(b)
)
const path = [{ type: 'enterEmbed', instanceId: 'a', nodeId: null }]
const point = { x: 200, y: 400 }

test('one native tap per touch still supports immediate selection and qualifies the second tap', () => {
  const state = new tracker()
  assert.equal(state.registerObjectTap([], 'node', 'm', 100, point), false)
  assert.equal(state.registerObjectTap([], 'node', 'm', 112, point), false)
  assert.equal(state.registerObjectTap([], 'node', 'm', 408, point), true)
  assert.equal(state.registerObjectTap([], 'node', 'm', 490, point), false)
})

test('double tap cannot cross objects, route, spatial tolerance, pan or pinch', () => {
  for (const guard of ['id', 'route', 'point', 'time', 'pan', 'pinch']) {
    const state = new tracker()
    state.registerObjectTap([], 'embed', 'm', 100, point)
    if (guard === 'pan') state.beginPanCanvas([], 0, 0)
    if (guard === 'pinch') { state.beginPinch(0, 0); state.endPinch() }
    assert.equal(state.registerObjectTap(guard === 'route' ? path : [], 'embed', guard === 'id' ? 'n' : 'm',
      guard === 'time' ? 480 : 245, guard === 'point' ? { x: 228, y: 400 } : point), false, guard)
  }
})

test('route and graph watchers relayout once, after the correct graph arrives', async () => {
  const sceneSource = readFileSync(new URL('../StarMapScene.ets', import.meta.url), 'utf8')
  const start = sceneSource.indexOf('  onGraphChange(): void {')
  const end = sceneSource.indexOf('  // ─── 布局与几何计算', start)
  assert.ok(start >= 0 && end > start)
  const Scene = new Function('return ' + stripTypeScriptTypes(`class Scene {
    canvasActive = true
    starmapId = 'parent'
    graph = { starmapId: 'child' }
    calls = []
    unregisterSceneHandle() { this.calls.push('unregister') }
    resetDragGeometry() {}
    recomputeLayoutAndGeometry(announce) { this.calls.push(['layout', announce]) }
    registerSceneHandle() { this.calls.push('register') }
    notifySceneGeometryReady() { this.calls.push('ready') }
    maybeFitView() { this.calls.push('fit') }
    ${sceneSource.slice(start, end)}
  }`))()
  const scene = new Scene()
  scene.onRouteIdentityChange()
  await Promise.resolve()
  assert.deepEqual(scene.calls, [])
  scene.graph = { starmapId: 'parent' }
  scene.onGraphChange()
  scene.onRouteIdentityChange()
  scene.onRouteIdentityChange()
  await Promise.resolve()
  assert.deepEqual(scene.calls, ['unregister', ['layout', false], 'register', 'ready', 'fit'])
})


test('only the active root owns tap detection, including the inside of preview circles', () => {
  const scene = readFileSync(new URL('../StarMapScene.ets', import.meta.url), 'utf8')
  assert.equal((scene.match(/TapGesture\(\{/g) ?? []).length, 1)
  assert.match(scene, /parallelGesture\(TapGesture[\s\S]*?this\.handleCanvasTap\(event\)/)
  assert.match(scene, /hit\.embedPath\[0\]\?\.instanceId/)
})


test('route animation blocks taps without disabling the scene or its ancestor pinch', () => {
  const screen = readFileSync(new URL('../StarMapScreen.ets', import.meta.url), 'utf8')
  assert.doesNotMatch(screen, /enabled\(!this\.routeArtworkPlaying\)/)
  assert.match(screen, /Column\(\) \{\}[\s\S]*?HitTestMode\.Default[\s\S]*?TapGesture\(\{ distanceThreshold: 3 \}\)/)
  assert.equal((screen.match(/PinchGesture\(\{/g) ?? []).length, 1)
})
