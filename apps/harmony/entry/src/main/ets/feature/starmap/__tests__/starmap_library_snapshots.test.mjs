import { readFileSync } from 'node:fs'
import assert from 'node:assert/strict'
import test from 'node:test'
import { stripTypeScriptTypes } from 'node:module'

// Imports in this module are DTO types only. Execute the production loader with a fake bridge.
const source = (name) => readFileSync(new URL(name, import.meta.url), 'utf8')
const implementation = source('../platform/StarMapLibrarySnapshots.ets').replace(/^import .*\n/gm, '')
const { StarMapLibrarySnapshots, GLOBAL_LIBRARY_SCOPE } = await import(
  'data:text/javascript,' + encodeURIComponent(stripTypeScriptTypes(implementation)))
const PROJECT = '{"kind":"project","projectId":"qa"}'
const node = (assetId) => ({ entry: { target: { kind: 'node', assetId } }, title: assetId })
const view = (...entries) => ({ entries, folders: [] })
const ok = (data) => ({ success: true, data })

test('both panes and canvas get the same two reads; a solo map has no project read', async () => {
  const calls = []
  const global = view(node('a'), { entry: { target: { kind: 'starMap', assetId: 'map' } } })
  const project = view(node('a'), node('b'))
  const list = async (scope) => {
    calls.push(scope)
    return ok(scope === PROJECT ? project : global)
  }
  const loader = new StarMapLibrarySnapshots()
  const pair = await loader.refresh(PROJECT, list)
  assert.deepEqual(calls, [GLOBAL_LIBRARY_SCOPE, PROJECT])
  assert.equal(pair.global.view, global)
  assert.equal(pair.project.view, project)
  assert.deepEqual(pair.registeredNodeIds, ['a', 'b'])
  calls.length = 0
  const standalone = await loader.refresh('', list)
  assert.deepEqual(calls, [GLOBAL_LIBRARY_SCOPE])
  assert.equal(standalone.project.view, null)
  assert.deepEqual(standalone.registeredNodeIds, ['a'])
})

test('a failed pane does not suppress the other catalog or its canvas actions', async () => {
  const loader = new StarMapLibrarySnapshots()
  const pair = await loader.refresh(PROJECT, async (scope) =>
    scope === PROJECT ? ok(view(node('available'))) : { success: false, userMessage: 'closed' })
  assert.equal(pair.global.error, 'closed')
  assert.equal(pair.project.error, '')
  assert.deepEqual(pair.registeredNodeIds, ['available'])
})

test('a late project result cannot overwrite a newer route snapshot', async () => {
  const loader = new StarMapLibrarySnapshots()
  let finishProject
  let startedProject
  const projectStarted = new Promise((resolve) => { startedProject = resolve })
  const older = loader.refresh(PROJECT, (scope) => {
    if (scope !== PROJECT) return Promise.resolve(ok(view(node('old'))))
    return new Promise((resolve) => {
      finishProject = resolve
      startedProject()
    })
  })
  await projectStarted
  const newer = await loader.refresh('', async () => ok(view(node('new'))))
  finishProject(ok(view(node('stale'))))
  assert.equal(await older, null)
  assert.deepEqual(newer.registeredNodeIds, ['new'])
})

test('successful release has one shared refresh and both layouts use the same panel builder', () => {
  const panel = source('../ui/StarMapLibraryPanel.ets')
  const screen = source('../ui/StarMapScreen.ets')
  assert.doesNotMatch(panel, /listStarMapLibrary\(|this\.reload\(/)
  assert.match(panel, /this\.onReleased\(item\.entry\.target\.kind === 'node'\)/)
  assert.match(screen, /afterLibraryReleased\(isNode: boolean\): Promise<void> \{\s*if \(isNode\) \{\s*await this\.loadStarMap\(null, false\)\s*\}\s*await this\.refreshLibrary\(\)\s*\}/)
  assert.equal((screen.match(/this\.LibraryColumn\(\)/g) ?? []).length, 2)
  assert.equal((screen.match(/this\.bridge\.listStarMapLibrary\(/g) ?? []).length, 1)
})
