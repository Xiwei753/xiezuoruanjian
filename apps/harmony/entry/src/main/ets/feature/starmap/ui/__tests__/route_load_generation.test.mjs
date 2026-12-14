import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
import test from 'node:test'

const src = readFileSync(new URL('../StarMapScreen.ets', import.meta.url), 'utf8')
const load = src.slice(src.indexOf('  async loadStarMap('), src.indexOf('  /**\n   * 入口段'))
const routes = src.slice(src.indexOf('  private async openActiveRoute('), src.indexOf('  private isWideLayout('))
assert.ok(load.includes('async loadStarMap('))
assert.ok(routes.includes('async openActiveRoute('))
const Screen = new Function('return ' + stripTypeScriptTypes(`(() => {
const describeScenePath = path => path.join('/')
const ROUTE_EXIT_RATIO = 0.8
const hilog = { info() {} }
return class Screen {
  routeRequestGeneration = 0
  graphLoadGeneration = 0
  rootStarmapId = 'root'
  starmapId = 'root'
  activePath = []
  activeStarmapIds = ['root']
  selectionState = { clear() {} }
  sceneRegistry = { find() { return null } }
  gestureTracker = { isPinching() { return false } }
  routeCameras = new Map()
  routeEntryContexts = new Map()
  cameraScale = 1
  canvasActive = true
  routeTransitioning = false
  readRouteGraph = async id => (await this.bridge.getStarMapGraph(id)).data ?? null
  initialChildCamera() { return { scale: 1, offsetX: 0, offsetY: 0 } }
  freezeRouteArtwork() { return Promise.resolve(undefined) }
  stageRouteArtwork() {}
  finishRouteWithMotion() { this.routeTransitioning = false }
  currentRouteCamera() { return this.initialChildCamera() }
  resumePinchAfterRoute() {}
  saveRouteCamera() {}
  entryCameraForRoute() { return null }
  routeSegmentObjectId(segment) { return segment }
  restoreRouteCamera() {}
  updateContinuationSnapshot() { this.snapshots++ }
  refreshLibrary() { this.libraryRuns++ }
  libraryRuns = 0
  refreshBacklinks() { this.backlinkRuns++ }
  backlinkRuns = 0
  scheduleSearchFocus() { this.focusRuns++ }
  snapshots = 0
  focusRuns = 0
  ${load}
  ${routes}
} })()`))()
const ok = data => ({ success: true, data })
const deferred = () => {
  let resolve
  const promise = new Promise(fn => { resolve = fn })
  return { promise, resolve }
}

for (const exiting of [false, true]) {
  test(`old ${exiting ? 'exit' : 'entry'} cannot release the new route transition`, async () => {
    const view = new Screen()
    const currentGraph = deferred()
    const oldReadStarted = deferred()
    const newRoute = deferred()
    view.resolveStarmapIdChain = path => path[0] === 'B' ? newRoute.promise : Promise.resolve(['root', 'A'])
    view.bridge = {
      getStarMapGraph: () => {
        oldReadStarted.resolve()
        return currentGraph.promise
      },
      getStarMap: async () => ok({ projectId: '' }),
    }
    let old
    if (exiting) {
      view.activePath = ['A']
      view.activeStarmapIds = ['root', 'A']
      old = view.exitActiveCanvas()
    } else {
      old = view.openActiveRoute(['A'])
    }
    await oldReadStarted.promise
    // Simulate a route reset (for example, leaving and reopening the screen)
    // while the previous read is still pending.
    view.routeRequestGeneration++
    view.routeTransitioning = false
    const newer = view.openActiveRoute(['B'])
    currentGraph.resolve(ok({ nodes: [] }))
    await old
    assert.equal(view.routeTransitioning, true)
    newRoute.resolve(['root', 'B'])
    await newer
    assert.equal(view.routeTransitioning, false)
    assert.equal(view.starmapId, 'B')
  })
}

test('old metadata does not reschedule focus or snapshot for a newer graph', async () => {
  const view = new Screen()
  const oldMeta = deferred()
  const oldMetaStarted = deferred()
  view.bridge = {
    getStarMapGraph: async id => ok({ id }),
    getStarMap: id => {
      if (id === 'old') {
        oldMetaStarted.resolve()
        return oldMeta.promise
      }
      return Promise.resolve(ok({ projectId: 'new-project' }))
    },
  }
  view.starmapId = 'old'
  const first = view.loadStarMap()
  await oldMetaStarted.promise
  view.starmapId = 'new'
  await view.loadStarMap()
  oldMeta.resolve(ok({ projectId: 'old-project' }))
  await first
  assert.equal(view.graph.id, 'new')
  assert.equal(view.annotationProjectId, 'new-project')
  assert.equal(view.snapshots, 1)
  assert.equal(view.focusRuns, 1)
  assert.equal(view.backlinkRuns, 1)
  assert.equal(view.libraryRuns, 1)
})
