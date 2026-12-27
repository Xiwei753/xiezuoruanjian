import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
import test from 'node:test'

const source = readFileSync(new URL('../AnnotationLinkNavigation.ets', import.meta.url), 'utf8')
const methods = source.slice(source.indexOf('async function nonCanvasObjectTitle'),
  source.indexOf('export async function annotationLinkRoute'))
const load = new Function('getBridge', 'linkObjectKindLabel',
  stripTypeScriptTypes(methods.replaceAll('export ', '')) + '\nreturn annotationObjectTitles;')

test('many links to one canvas use one title query, preserving order and labels', async () => {
  const resolve = load(() => ({
    getStarMapGraph: () => { throw new Error('full graph request') },
    getStarMap: async () => ({ data: { title: '图' } })
  }), ref => ref.kind)
  const queries = []
  const annotations = {
    starmapInstanceTitles: async (mapId, refs) => {
      queries.push([mapId, refs.map(ref => ref.objectId)])
      return { data: refs.map(ref => ref.objectId === 'gone' ? '' : ref.objectId) }
    }
  }
  const node = (map, id) => ({ ref: { kind: 'nodeInstance', starmapId: map, objectId: id, projectId: '' } })
  const many = Array.from({ length: 100 }, (_, i) => node('a', String(i)))
  const requests = [node('b', 'other'), ...many, { ...node('a', 'skip'), label: '手工' },
    node('a', 'gone'), { ref: { kind: 'embedInstance', starmapId: 'a', objectId: 'embed', projectId: '' } },
    { ref: { kind: 'starMap', objectId: 'a', projectId: '' } }, { ref: undefined }]
  const titles = await resolve(requests, annotations)
  assert.deepEqual(queries.map(query => [query[0], query[1].length]), [['b', 1], ['a', 102]])
  assert.equal(titles[0], 'nodeInstance：other')
  assert.deepEqual(titles.slice(1, 101), many.map(request => 'nodeInstance：' + request.ref.objectId))
  assert.deepEqual(titles.slice(101), ['nodeInstance：手工', 'nodeInstance', 'embedInstance：embed', 'starMap：图', '星图内跳转'])
})
