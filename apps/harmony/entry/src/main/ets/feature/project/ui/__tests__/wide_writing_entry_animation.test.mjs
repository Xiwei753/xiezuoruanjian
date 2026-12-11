import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
import { test } from 'node:test'

function getMethod(file, name, next, chrome) {
  const source = readFileSync(new URL(`../${file}.ets`, import.meta.url), 'utf8')
  const start = source.indexOf(`  private ${name}(`)
  const end = source.indexOf(next, start)
  const method = source.slice(start, end).trim().replace(/^private /, '')
  return new Function('Routes', 'WideLayoutMode', 'NavigationChromeStore', 'ScreenRole',
    'return (' + stripTypeScriptTypes(`class Harness { ${method} }`) + ')')
      ({ Writing: 'writing' }, { Wide: 'wide', Compact: 'compact' }, { getInstance: () => chrome }, { Writing: 'writing' })
}

test('entering writing from a wide project or chapter has no page animation', () => {
  for (const [mode, animation] of [['wide', false], ['compact', true]]) {
    const calls = []
    const order = []
    const chrome = { prepareScreenRole: (role, tab) => order.push([role, tab]) }
    const Home = getMethod('HomeScreen', 'pushWritingRoute', '  // Issue #768', chrome)
    const Workspace = getMethod('WorkspaceScreen', 'navigateToWriting', '  private chapterSavedHandler', chrome)
    const stack = { pushPath: (route, animated) => { order.push('push'); calls.push({ route, animated }) } }
    const home = new Home()
    Object.assign(home, {
      navCoordinator: { getTabStack: () => stack, getNavPathStack: () => stack },
      layoutMode: mode, openNavigationGeneration: 0
    })
    home.pushWritingRoute({ projectId: 'qa', chapterId: 'chapter', chapterTitle: 'QA', volumeId: 'vol', projectTree: {} })
    const workspace = new Workspace()
    Object.assign(workspace, { navPathStack: stack, layoutMode: mode, viewModel: { projectId: 'qa' } })
    workspace.navigateToWriting('chapter', 'QA', 'vol')
    assert.deepEqual(order, mode === 'wide' ? [['writing', 0], 'push', ['writing', 0], 'push'] : ['push', 'push'])
    assert.deepEqual(calls.map(x => [x.route.name, x.route.param.chapterId, x.animated]),
      [['writing', 'chapter', animation], ['writing', 'chapter', animation]])
  }
})
