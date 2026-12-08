import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
import test from 'node:test'

function loadSource(relative) {
  return readFileSync(new URL(relative, import.meta.url), 'utf8')
    .replace(/^import .*$/gm, '')
    .replace(/^export /gm, '')
    .replace(/^@ObservedV2\s*/gm, '')
    .replace(/@Trace /g, '')
}

const source = [
  loadSource('../../../settings/presentation/SettingsSectionContext.ets'),
  loadSource('../SearchController.ets')
].join('\n')
const buildController = new Function('getBridge', stripTypeScriptTypes(source) + '\nreturn new SearchController()')
const setting = key => ({ scope: 'setting', objectId: key, target: { settingKey: key } })
const settle = () => new Promise(resolve => setImmediate(resolve))

test('old diagnostics results are hidden without losing the next page or visible settings', async () => {
  const calls = []
  const controller = buildController(() => ({
    async globalSearchPage(query, scope, limit, cursor) {
      calls.push({ query, scope, cursor })
      return {
        success: true,
        data: cursor === null
          ? {
              items: ['diagnosticsEnabled', 'diagnosticsVerbose', 'statsDeviceId'].map(setting),
              nextCursor: 'next'
            }
          : { items: [setting('editorFontSize')], nextCursor: null }
      }
    }
  }))

  controller.setQuery('设置', true)
  await settle()
  assert.deepEqual(controller.items, [])
  assert.equal(controller.hasMore, true)

  controller.loadMore(true)
  await settle()
  assert.deepEqual(controller.items, [setting('editorFontSize')])
  assert.equal(controller.hasMore, false)
  assert.deepEqual(calls, [
    { query: '设置', scope: 'all', cursor: null },
    { query: '设置', scope: 'all', cursor: 'next' }
  ])
})
