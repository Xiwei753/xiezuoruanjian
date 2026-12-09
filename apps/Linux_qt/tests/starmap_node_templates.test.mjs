import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { test } from 'node:test'
import { runInNewContext } from 'node:vm'

const source = readFileSync(new URL('../qml/StarMapNodeTemplates.js', import.meta.url), 'utf8')
  .replace(/^\.pragma library\s*/, '')
const { options, bodyFor, filterRows } = runInNewContext(
  source + '\n;({ options, bodyFor, filterRows })', { qsTranslate: (_, source) => source }
)

test('presets have stable kinds and save their own form fields', () => {
  const templates = options()
  assert.equal(new Set(templates.map(x => x.kind)).size, templates.length)
  const byKind = Object.fromEntries(templates.map(t => [t.kind, t]))
  assert.equal(bodyFor(byKind.Note, {}, '原笔记'), '原笔记')
  assert.equal(bodyFor(byKind.Note, {}, ''), '')
  const character = bodyFor(byKind.Character,
    { 身份: '领航员', 外貌: '灰眼睛', 能力: '读地图', 据点与影响范围: '本项不属于人物' }, '待定')
  for (const part of ['身份：\n领航员','外貌：\n灰眼睛','能力：\n读地图','待定'])
    assert.ok(character.includes(part))
  assert.ok(!character.includes('本项不属于人物'))
  assert.ok(bodyFor(byKind.Organization, {}, '').includes('据点与影响范围'))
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
