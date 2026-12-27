import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
import test from 'node:test'

const read = name => readFileSync(new URL(`../${name}.ets`, import.meta.url), 'utf8')
const overlay = read('StarMapBacklinkOverlay')
const placement = overlay.slice(overlay.indexOf('const MARGIN'), overlay.indexOf('@Component'))
const place = new Function(stripTypeScriptTypes(placement.replace('export function', 'function')) +
  '\nreturn placeStarMapBacklinks;')()
const screen = read('StarMapScreen')
const methods = screen.slice(screen.indexOf('  private async refreshBacklinks'), screen.indexOf('  private selectedStarMapAnnotationTarget'))
const key = ref => [ref.kind, ref.projectId, ref.starmapId ?? '', ref.objectId].join(':')
const Model = new Function('annotationObjectKey', 'annotationObjectTitles', 'annotationLinkRoute', 'describeScenePath',
  'return ' + stripTypeScriptTypes(`class Model { ${methods} }`))(
  key, async requests => requests.map(request => request.ref.objectId),
  async target => ({ name: 'Writing', param: { chapterId: target.objectRef.objectId } }), JSON.stringify)

test('backlink stem starts at the actual card edge and avoids viewport clipping', () => {
  const left = place({ x: 100, y: 100, width: 100, height: 70 }, false, 800, 500, 2, 56)
  assert.equal(left.fromX, 200)
  assert.equal(left.toX, 220)
  const right = place({ x: 700, y: 465, width: 80, height: 60 }, false, 800, 500, 12, 56)
  assert.equal(right.fromX, 700)
  assert.equal(right.toX, 680)
  assert.equal(right.fromY, 465)
  assert.equal(right.y + right.height, 490)
  assert.equal(place({ x: 900, y: 100, width: 20, height: 30 }, false, 800, 500, 1, 0), null)
  assert.equal(place(null, true, 800, 500, 3, 56).y, 56)
})

test('selection loads real map/instance refs, rejects old replies and opens the chapter source', async () => {
  const view = new Model()
  const source = { kind: 'chapter', projectId: 'project', objectId: 'chapter' }
  const requests = []
  const pushed = []
  let release
  let selection = { kind: 'none', scenePath: [], itemId: '' }
  Object.assign(view, {
    backlinkGeneration: 0, annotationProjectId: 'project', starmapId: 'parent', activePath: [],
    selectionState: { getSelection: () => selection },
    annotations: {
      findBacklinks: async ({ objectRef }) => {
        requests.push(key(objectRef))
        if (objectRef.objectId === 'old') {
          await new Promise(resolve => { release = resolve })
          return { data: [{ source: { ...source, objectId: 'stale' } }] }
        }
        return { data: [{ source }] }
      },
      resolveLink: async target => ({ data: { state: 'exists', target } }),
    },
    bridge: { getStarMap: async () => ({ data: { projectId: null } }) },
    graph: { starmapId: 'parent', nodes: [], embeds: [{ instanceId: 'embed', targetStarmapId: 'child' }] },
    navPathStack: { pushPath: route => pushed.push(route) },
  })
  await view.refreshBacklinks()
  assert.equal(view.backlinkOverview, true)
  assert.deepEqual(requests, ['starMap:project::parent'])
  selection = { kind: 'node', scenePath: [], itemId: 'old' }
  const old = view.refreshBacklinks()
  selection = { kind: 'embed', scenePath: [], itemId: 'embed' }
  await view.refreshBacklinks()
  release()
  await old
  assert.equal(view.backlinkOverview, false)
  assert.deepEqual(requests.slice(1), ['nodeInstance::parent:old', 'embedInstance::parent:embed', 'starMap:::child'])
  assert.deepEqual(view.backlinks.map(row => row.title), ['chapter'])
  await view.openBacklink(view.backlinks[0].source)
  assert.deepEqual(pushed, [{ name: 'Writing', param: { chapterId: 'chapter' } }])
})
