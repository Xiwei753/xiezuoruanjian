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
  assert.match(scene, /\bDRAG_LIFT_SCALE: number = 1\.04/)
})

test('retained embedded preview keeps dashed paths but records no arrowheads', () => {
  const source = component('StarMapRetainedSurface')
  const body = source.split('  replaceScene(scene: RetainedScene): void {')[1].split('\n  }')[0]
  const record = new Function('scene', 'drawing', 'edgeArrowPoints', 'EDGE_ARROW_SIZE', stripTypeScriptTypes(body))
  const points = [{ x: 0, y: 0 }, { x: 5, y: 0 }]
  const arrow = [{ x: 3, y: 2 }, { x: 5, y: 0 }, { x: 3, y: -2 }]
  const scene = { width: 10, height: 10, cards: [], previews: [], edges: [{ points, dashed: true }] }
  const world = { recordPath(path, coords) { path.points = coords }, replaceText() {} }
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
  assert.equal((source.match(/centerX: '0%', centerY: '0%'/g) ?? []).length, 3)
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
  assert.match(source, /EDGE_LABEL_FONT_SIZE \* labelFactor \* this\.boxScale\(\)\}vp sans-serif/)
})

test('embedded overview shares geometry and moves the retained layer without recording again', () => {
  const source = component('StarMapScene')
  assert.match(source, /NodeContainer\(this\.overviewSurface\)/)
  assert.match(source, /if \(this\.graph && this\.isCameraScene\(\)\) \{\s*ForEach\(this\.graph\.nodes/)
  const body = source.split('  private updateRetainedOverview(renders: PlatformEdgeRender[]): void {')[1].split('\n  }')[0]
  const update = new Function('renders', 'computeContentBounds', stripTypeScriptTypes(body))
  const packets = []
  const cameras = []
  const renders = [{ edgeId: 'e', kind: 'DependsOn', points: [{ x: -9, y: 11 }, { x: 23, y: 38 }] }]
  let zoom = .25
  const scene = {
    nodeRects: [{ x: 20, y: 30, width: 60, height: 20 }],
    selectionState: { isSelected: () => false }, routedPreviewId: '',
    boxScale: () => zoom, boxOffsetX: () => 3, boxOffsetY: () => -6,
    overviewSurface: { setScene: packet => packets.push(packet), setCamera: camera => cameras.push(camera) }
  }
  const bounds = () => ({ minX: 20, minY: 30, width: 60, height: 20 })
  update.call(scene, renders, bounds)
  zoom = .5
  update.call(scene, renders, bounds)
  assert.equal(packets.length, 1)
  assert.deepEqual(packets[0].overviewDots, [{ x: 63, y: 33 }])
  assert.deepEqual(packets[0].edges[0].points[0], { x: 4, y: 4 })
  assert.equal(packets[0].edges[0].dashed, true)
  assert.deepEqual(cameras.map(camera => ({
    x: camera.x + packets[0].overviewDots[0].x * camera.zoom,
    y: camera.y + packets[0].overviewDots[0].y * camera.zoom
  })), [{ x: 15.5, y: 4 }, { x: 28, y: 14 }])
})
