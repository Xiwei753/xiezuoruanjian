import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
import test from 'node:test'

const source = readFileSync(new URL('../SearchScreen.ets', import.meta.url), 'utf8')
const method = source.match(/  private resultDedupeKey\(item: SearchResult\): string \{\n[^\n]+\n  \}/)[0]
const SearchScreen = new Function('return ' + stripTypeScriptTypes(`class SearchScreen {
${method}
}`))()
test('same start but a different end is a different search navigation target', () => {
  const view = new SearchScreen()
  const hit = { scope: 'chapter', objectId: 'chapter-a', field: 'body', byteStart: 5, byteEnd: 9 }
  assert.equal(view.resultDedupeKey(hit), view.resultDedupeKey({ ...hit }))
  assert.notEqual(view.resultDedupeKey(hit), view.resultDedupeKey({ ...hit, byteEnd: 12 }))
  assert.notEqual(view.resultDedupeKey(hit), view.resultDedupeKey({ ...hit, objectId: 'chapter-b' }))
})
