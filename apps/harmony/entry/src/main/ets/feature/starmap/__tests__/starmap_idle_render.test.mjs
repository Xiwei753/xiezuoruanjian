import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import test from 'node:test'
import { stripTypeScriptTypes } from 'node:module'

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
  assert.match(scene, /NodeContainer\(this\.retainedSurface\)/)
  const layers = scene.split('  SceneLayers() {')[1]
  assert.ok(layers.indexOf('NodeContainer(this.retainedSurface)') < layers.indexOf('Column() {}'))
  assert.doesNotMatch(scene, /Canvas\(this\.canvasCtx\)/)
  assert.doesNotMatch(component('StarMapScreen'), /绘制对照|retainedProbe/)
})

test('retained embedded preview keeps dashed paths but records no arrowheads', () => {
  const source = component('StarMapRetainedSurface')
  const body = source.split('  replaceScene(scene: RetainedScene): void {')[1].split('\n  }')[0]
  const record = new Function('scene', 'drawing', 'edgeArrowPoints', 'EDGE_ARROW_SIZE', stripTypeScriptTypes(body))
  const points = [{ x: 0, y: 0 }, { x: 5, y: 0 }]
  const arrow = [{ x: 3, y: 2 }, { x: 5, y: 0 }, { x: 3, y: -2 }]
  const scene = { width: 10, height: 10, overviewUnit: 1, cards: [], edges: [{ points, dashed: true }] }
  const pen = { setStrokeWidth() {} }
  const world = { recordPath(path, coords) { path.points = coords }, replaceText() {}, ui: { vp2px: x => x },
    edgePen: pen, dashPen: pen, emphasisPen: pen, emphasisDashPen: pen }
  const drawing = { Path: class {} }
  record.call(world, { ...scene, overviewDots: [] }, drawing, () => arrow, 7)
  assert.equal(world.dashes.points, points)
  assert.equal(world.arrowheads.points, undefined)
  record.call(world, scene, drawing, () => arrow, 7)
  assert.equal(world.dashes.points, points)
  assert.equal(world.arrowheads.points, arrow)
})

test('edge hit testing skips the arrowhead in an embedded preview', () => {
  const source = readFileSync(new URL('../platform/StarMapGeometry.ets', import.meta.url), 'utf8')
  const body = source.split('export function hitTestEdge(')[1]
    .split('): PlatformEdgeRender | null {')[1]
    .split('\n}\n\nfunction distanceToEdgePath')[0]
    .replace(/((?:const|let)\s+\w+): [\w\[\] |]+(?= =)/g, '$1')
  const hit = new Function('edges', 'x', 'y', 'tolerance', 'sceneScale', 'includeArrow',
    'edgeLabelWorldFactor', 'edgeArrowPoints', 'distanceToEdgePath', 'EDGE_ARROW_SIZE', 'EDGE_ARROW_MIN_SCALE', body)
  const call = (includeArrow, shaftDistance) => {
    const points = []
    const arrow = []
    const edge = { points, label: null }
    const result = hit([edge], 0, 0, 4, 1, includeArrow, () => 1, () => arrow,
      (path) => path === arrow ? 0 : shaftDistance, 8, 0.1)
    return result === edge
  }
  assert.equal(call(false, 1), true)
  assert.equal(call(false, 6), false)
  assert.equal(call(true, 6), true)
  assert.match(source, /current\.edges, canvasPoint\.x, canvasPoint\.y, edgeTolerance, current\.scale, embedPath\.length === 0/)
})

test('node and embed visuals meet the canvas edge endpoint after pan and zoom', () => {
  const source = component('StarMapScene')
  const math = [(a, b) => a + b, (a, b) => a - b, (a, b) => a * b]
  function method(name, ...args) {
    const match = source.match(new RegExp(`  private ${name}\\([^\\n]*\\) *: [^\\n]* \\{([\\s\\S]*?)\\n  \\}`))
    assert.ok(match, name)
    return new Function('finiteAdd', 'finiteSubtract', 'finiteMultiply', ...args, match[1]).bind(scene, ...math)
  }
  const scene = { getPlatformLayoutNode: () => ({ x: 887, y: -143 }) }
  const edgePointInBox = method('edgePointInBox', 'point')
  assert.equal((source.match(/centerX: '0%', centerY: '0%'/g) ?? []).length, 2)
  for (const [scale, ox, oy] of [[0.23, -149, 354], [2.1, 97, -605], [0.07, 22, 104]]) {
    Object.assign(scene, { boxScale: () => scale, boxOffsetX: () => ox, boxOffsetY: () => oy })
    const edge = edgePointInBox({ x: 887, y: -143 })
    for (const kind of ['Node', 'Embed']) {
      for (const axis of ['X', 'Y']) {
        assert.match(source, new RegExp(`${axis.toLowerCase()}: this\\.get${kind}Box${axis}\\(`))
        const boxOrigin = method(`get${kind}Box${axis}`, kind === 'Node' ? 'nodeId' : 'embedId')('item')
        assert.ok(Math.abs(boxOrigin - edge[axis.toLowerCase()]) < 1e-9)
      }
    }
  }
})

test('zoom enters the centered direct child even when an offscreen sibling comes first', () => {
  const source = component('StarMapScreen')
  const body = source.split('  private maybeTraverseByZoom(previousScale: number, nextScale: number): void {')[1]
    .split('\n  }')[0]
    .replace(/((?:const|let)\s+\w+): [\w[\] |]+(?= =)/g, '$1')
  const traverse = new Function('previousScale', 'nextScale', 'FOCUS_ENTER_COVERAGE',
    'FOCUS_CENTER_ENTER_RATIO', 'canvasToScreen', body)
  const parent = [{ type: 'enterEmbed', instanceId: 'parent', nodeId: null }]
  const input = {
    activePath: parent, canvasWidth: 400, canvasHeight: 600, isLoading: false,
    sceneRegistry: { find(path) {
      assert.deepEqual(path, parent)
      return {
        scale: 2, offsetX: -40, offsetY: 30,
        embedInstanceIds: new Set(['offscreen', 'near', 'focused']),
        rects: [
          { nodeId: 'offscreen', x: -400, y: 35, width: 200, height: 200 },
          { nodeId: 'near', x: -5, y: 35, width: 200, height: 200 },
          { nodeId: 'focused', x: 20, y: 35, width: 200, height: 200 }
        ]
      }
    } }, enterEmbedRoute(path) { this.entered = path }
  }
  const project = (x, y, s, ox, oy) => ({ x: x * s + ox, y: y * s + oy })
  traverse.call(input, 1.5, 2, 0.7, 0.30, project)
  assert.deepEqual(input.entered, [...parent, { type: 'enterEmbed', instanceId: 'focused', nodeId: null }])
})

test('ancestor zoom refreshes child hit geometry on lookup without invalidating its canvas', () => {
  const source = component('StarMapScene')
  assert.doesNotMatch(source, /@Prop[^\n]*inheritedScale/)
  assert.match(source, /readParentScale: \(\): number => this\.viewportScaleValue\(\)/)
  const viewport = readFileSync(new URL('../platform/StarMapViewport.ets', import.meta.url), 'utf8')
  const refresh = viewport.split('  refreshProjection(): void {')[1].split('\n  }')[0]
    .replace('const viewport: Viewport', 'const viewport')
  const find = viewport.split('  find(scenePath: StarMapPathSegment[]): StarMapSceneNode | null {')[1].split('\n  }')[0]
    .replace('const handle: StarMapSceneNode | undefined', 'const handle')
  const handle = { scale: 0.2, offsetX: 30, offsetY: 45,
    readProjection: () => ({ zoomScale: 0.8, offsetX: 120, offsetY: 180 }),
    refreshProjection: new Function(refresh) }
  const registry = { handles: new Map([['child', handle]]) }
  assert.equal(new Function('scenePath', 'describeScenePath', find).call(registry, [], () => 'child'), handle)
  assert.deepEqual([handle.scale, handle.offsetX, handle.offsetY], [0.8, 120, 180])
  const transform = source.split('  onTransformChange() {')[1].split('\n  }')[0]
  assert.match(transform, /this\.moveRetainedCamera\(\)/)
  assert.doesNotMatch(transform, /drawEdges|setScene/)
})

test('embedded overview shares geometry and moves the retained layer without recording again', () => {
  const source = component('StarMapScene')
  assert.match(source, /NodeContainer\(this\.retainedSurface\)/)
  assert.match(source, /if \(this\.isCameraScene\(\)\) \{\s*ForEach\(this\.interactionLayout\.nodes/)
  const body = source.split('  private updateRetainedScene(renders: PlatformEdgeRender[]): void {')[1].split('\n  }')[0]
  const update = new Function('renders', 'computeContentBounds', 'starmapNodeColor', stripTypeScriptTypes(body))
  const packets = []
  const cameras = []
  const renders = [{ edgeId: 'e', kind: 'DependsOn', points: [{ x: -9, y: 11 }, { x: 23, y: 38 }] }]
  let zoom = .25
  let offsetX = 3
  const scene = {
    nodeRects: [{ x: 20, y: 30, width: 60, height: 20 }],
    selectionState: { isSelected: () => false }, routedPreviewId: '', isCameraScene: () => false,
    boxScale: () => zoom, boxOffsetX: () => offsetX, boxOffsetY: () => -6,
    moveRetainedCamera() {
      this.retainedSurface.setCamera({ zoom, x: offsetX + this.retainedOrigin.x * zoom, y: -6 + this.retainedOrigin.y * zoom })
    },
    retainedSurface: { setScene: packet => packets.push(packet), setCamera: camera => cameras.push(camera) }
  }
  const bounds = () => ({ minX: 20, minY: 30, width: 60, height: 20 })
  update.call(scene, renders, bounds)
  offsetX = 8
  update.call(scene, renders, bounds)
  assert.equal(packets.length, 1)
  assert.deepEqual(packets[0].overviewDots, [{ x: 75, y: 45 }])
  assert.deepEqual(packets[0].edges[0].points[0], { x: 16, y: 16 })
  assert.equal(packets[0].edges[0].dashed, true)
  assert.deepEqual(cameras.map(camera => ({
    x: camera.x + packets[0].overviewDots[0].x * camera.zoom,
    y: camera.y + packets[0].overviewDots[0].y * camera.zoom
  })), [{ x: 15.5, y: 4 }, { x: 20.5, y: 4 }])
})
test('child route starts readable, exits at its readable threshold, and animates only the artwork', () => {
  const source = component('StarMapScreen')
  const viewBody = source.split('  private initialChildCamera(path: StarMapPathSegment[], fromZoom: boolean): RouteCameraState {')[1]
    .split('\n  }')[0].replace(/(const\s+\w+): [\w |]+(?= =)/g, '$1')
  const screen = {
    canvasWidth: 400, canvasHeight: 700,
    routeCameras: new Map([['child', { scale: .12, offsetX: 999, offsetY: 999 }]]),
    sceneRegistry: { find: () => ({ rects: [{}] }) }
  }
  const readable = new Function('path', 'fromZoom', 'describeScenePath', 'computeContentBounds', 'computeFittedViewport', viewBody)
  const target = readable.call(screen, [], true, () => 'child', () => ({ minX: 30, minY: -80, width: 300, height: 400 }), () => ({ zoomScale: .7 }))
  assert.equal(target.scale, .7)
  assert.ok(Math.abs(target.offsetX - 74) < 1e-9)
  assert.ok(Math.abs(target.offsetY - 266) < 1e-9)
  const artwork = source.split('  private artworkBetween(from: RouteCameraState, to: RouteCameraState): RouteArtworkTransform {')[1]
    .split('\n  }')[0].replace('const scale: number', 'const scale')
  const from = { scale: .12, offsetX: 178, offsetY: 306 }
  const t = new Function('from', 'to', artwork)(from, target)
  assert.ok(Math.abs(t.scale * (target.scale * 200 + target.offsetX) + t.x - from.scale * 200 - from.offsetX) < 1e-9)
  const traversal = source.split('  private maybeTraverseByZoom(previousScale: number, nextScale: number): void {')[1]
    .split('\n  }')[0].replace(/((?:const|let)\s+\w+): [\w[\] |]+(?= =)/g, '$1')
  const zoom = new Function('previousScale', 'nextScale', 'describeScenePath', 'ROUTE_EXIT_RATIO', traversal)
  let exits = 0
  Object.assign(screen, { activePath: [{}], routeEntryContexts: new Map([['child', { exitScale: .82 }]]),
    childExitScale: () => .25 * .82, exitActiveCanvas() { exits += 1 } })
  zoom.call(screen, 1, .25, () => 'child', .82)
  assert.equal(exits, 0)
  zoom.call(screen, .25, .18, () => 'child', .82)
  assert.equal(exits, 1)
  assert.match(source, /this\.portalFrame\.scale/)
  assert.match(source, /createAnimator\(\{\s*duration: ROUTE_MOTION_MS/)
})


test('the same pinch switches at the threshold and rebases to the new canvas without lifting', () => {
  const source = component('StarMapScreen')
  const extract = (signature) => source.split(signature)[1].split('\n  }')[0]
    .replace(/((?:const|let)\s+\w+): [\w[\] |]+(?= =)/g, '$1')
  const apply = new Function('scale', 'offsetX', 'offsetY',
    extract('  applyCamera(scale: number, offsetX: number, offsetY: number): void {'))
  const resume = new Function(extract('  private resumePinchAfterRoute(): void {'))
  let exits = 0
  let updates = 0
  const screen = {
    activePath: [{}], cameraScale: .25, cameraOffsetX: 0, cameraOffsetY: 0,
    routeTransitioning: false, childExitScale: () => .2,
    gestureTracker: { isPinching: () => true },
    exitActiveCanvas() { exits++ },
    currentRouteCamera: () => ({ scale: .8, offsetX: 120, offsetY: 130 }),
    applyCanvasPinch() { updates++ },
    pinchEpoch: 1, routePinchEpoch: 1, pinchRatio: .5, routePinchRatio: .8
  }
  apply.call(screen, .05, 40, 80)
  assert.equal(exits, 1)
  assert.equal(screen.cameraScale, .2)
  assert.ok(Math.abs(screen.cameraOffsetX - 10) < 1e-9)
  screen.cameraScale = .12
  apply.call(screen, .08, 40, 80)
  assert.equal(exits, 2)
  assert.equal(screen.cameraScale, .12)
  assert.ok(Math.abs(screen.cameraOffsetX - 10) < 1e-9)
  resume.call(screen)
  assert.equal(screen.pinchBase.scale, .8)
  assert.ok(Math.abs(screen.pinchBaseRatio - (.5 / .87)) < 1e-9)
  assert.equal(updates, 1)
  screen.pinchEpoch++
  resume.call(screen)
  assert.equal(screen.pinchBaseRatio, .5)
  assert.equal(updates, 1)
  assert.equal((source.match(/PinchGesture\(\{/g) ?? []).length, 1)
  assert.doesNotMatch(component('StarMapScene'), /PinchGesture\(\{/)
})

test('a stale viewport registration cannot recurse into itself or an ancestor during route handoff', () => {
  const source = readFileSync(new URL('../platform/StarMapGeometry.ets', import.meta.url), 'utf8')
  const body = source.split('export function buildRecursiveSceneContext(root: RecursiveSceneSource): RecursiveSceneContext {')[1]
    .split('\n}\n')[0]
    .replace(/((?:const|let)\s+\w+): [\w\[\]<>, ]+(?= =)/g, '$1')
    .replace('new Map<string, RecursiveSceneContext>()', 'new Map()')
  const key = (segments) => segments.map((segment) => segment.instanceId).join('/')
  const render = new Function('root', 'describeScenePath', 'describeLastEmbedInstanceId', 'cloneScenePath',
    'buildRecursiveSceneContext', body)
  const walk = (r) => render(r, key, (p) => p.at(-1)?.instanceId ?? '', (p) => [...p], walk)
  const route = [{ type: 'enterEmbed', instanceId: 'june' }]
  const root = { scenePath: route, starmapId: 'reused-map' }
  const realChild = { scenePath: [...route, { type: 'enterEmbed', instanceId: 'july' }],
    starmapId: 'reused-map', getChildEmbeds: () => [root, realChild] }
  const foreign = { scenePath: [{ instanceId: 'other' }, { instanceId: 'july' }],
    getChildEmbeds() { throw new Error('sibling must never be followed') } }
  root.getChildEmbeds = () => [root, realChild, foreign]
  const result = walk(root)
  assert.deepEqual([...result.children.keys()], ['july'])
  assert.equal(result.children.get('july').children.size, 0)
})

test('pinch exit lands below entry coverage and keeps the child content center anchored', () => {
  const body = component('StarMapScreen').split(
    '  private parentCameraForExit(context: RouteEntryContext, child: RouteCameraState): RouteCameraState {')[1]
    .split('\n  }')[0].replace(/((?:const|let)\s+\w+): [\w[\] |]+(?= =)/g, '$1')
  const compute = new Function('context', 'child', 'FOCUS_ENTER_COVERAGE', 'ROUTE_EXIT_RATIO', body)
  const target = compute.call({ canvasWidth: 360, canvasHeight: 820 }, {
    parentCamera: { scale: 4, offsetX: -400, offsetY: -500 },
    parentCenterX: 200, parentCenterY: 318, parentDiameter: 800,
    entryCamera: { scale: .4 },
    childBounds: { minX: 0, minY: 0, width: 200, height: 300 }
  }, { scale: .12, offsetX: 165, offsetY: 310 }, .7, .82)
  assert.ok(target.scale * 800 / 4 <= 360 * .7 * .82 + 1e-9)
  assert.ok(Math.abs(target.offsetX + 150 * target.scale - 177) < 1e-9)
  assert.ok(Math.abs(target.offsetY + 204.5 * target.scale - 328) < 1e-9)
})

test('a route publishes hot zones together with matching measured geometry', () => {
  const source = component('StarMapScene')
  const body = source.split('  private publishInteractionLayout(): void {')[1]?.split('\n  }')[0]
  assert.ok(body, 'publish a single snapshot after the new layout exists')
  const publish = new Function('describeScenePath', stripTypeScriptTypes(body))
  const lookupBody = source.split('  private getPlatformLayoutNode(nodeId: string): PlatformLayoutNode | undefined {')[1]
    .split('\n  }')[0]
  const lookup = new Function('nodeId', lookupBody)
  const view = {
    scenePath: ['child'], graph: { nodes: [{ id: 'c' }], embeds: [] },
    platformLayoutNodes: [{ nodeId: 'c', x: 9, width: 120 }], embedLayoutNodes: []
  }
  const publishView = () => publish.call(view, (route) => route.join('/') || 'root')
  publishView()
  view.scenePath = []
  view.graph = { nodes: [{ id: 'p' }], embeds: [{ instanceId: 'child' }] }
  assert.deepEqual(view.interactionLayout.nodes.map((node) => node.id), ['c'])
  assert.equal(lookup.call(view, 'p'), undefined)
  view.platformLayoutNodes = [{ nodeId: 'p', x: 72, width: 250 }]
  view.embedLayoutNodes = [{ nodeId: 'child', x: 420, width: 200 }]
  publishView()
  assert.equal(view.interactionLayout.routeKey, 'root')
  assert.deepEqual(view.interactionLayout.nodes.map((node) => node.id), ['p'])
  assert.equal(lookup.call(view, 'c'), undefined)
  assert.equal(lookup.call(view, 'p').width, 250)
  assert.equal(lookup.call(view, 'child').x, 420)
  view.platformLayoutNodes = [{ nodeId: 'p', x: 150, width: 250 }]
  publishView()
  assert.equal(lookup.call(view, 'p').x, 150)
})
