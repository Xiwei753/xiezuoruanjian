import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { test } from 'node:test'
import { runInNewContext } from 'node:vm'

const source = readFileSync(new URL('../qml/StarMapNodeTemplates.js', import.meta.url), 'utf8')
  .replace(/^\.pragma library\s*/, '')
const { options, filterRows } = runInNewContext(
  source + '\n;({ options, filterRows })', { qsTranslate: (_, source) => source }
)

test('existing node-kind filters keep their persisted ids', () => {
  assert.deepEqual(Array.from(options(), option => option.kind),
    ['Note', 'Character', 'Organization', 'Location', 'Event', 'Item', 'Concept', 'Plot', 'Foreshadowing'])
})

test('the create dialog submits an ordinary node without a template or tag selector', () => {
  const canvas = readFileSync(new URL('../qml/StarMapCanvas.qml', import.meta.url), 'utf8')
  const start = canvas.indexOf('    Popup {\n        id: createDialog')
  const end = canvas.indexOf('    // -----', start)
  assert.ok(start >= 0 && end > start)
  const dialog = canvas.slice(start, end)
  assert.doesNotMatch(dialog, /ComboBox|NodeTemplates|template|create_tag/)
  assert.match(dialog, /createNodeWithName\(name, contextMenuSceneX, contextMenuSceneY,\s*"Note", createBody.text.trim\(\)\)/)
  assert.match(dialog, /createSubStarmapWithName\(name, contextMenuSceneX, contextMenuSceneY\)/)
})

test('filter uses persisted types, preserves navigation and does not reorder rows', () => {
  const rows = [
    { title: '根', rowKind: 'root' },
    { title: '人物甲', rowKind: 'node', nodeKind: 'Character' },
    { title: '子星图', rowKind: 'embed' },
    { title: '势力乙', rowKind: 'node', nodeKind: 'Organization' },
    { title: '人物丙', rowKind: 'node', nodeKind: 'Character' }
  ]
  assert.equal(filterRows(rows, ''), rows)
  assert.deepEqual(filterRows(rows, 'Character').map(x => x.title),
                   ['根', '人物甲', '子星图', '人物丙'])
  assert.deepEqual(filterRows(rows, 'Organization').map(x => x.title), ['根', '子星图', '势力乙'])
})
