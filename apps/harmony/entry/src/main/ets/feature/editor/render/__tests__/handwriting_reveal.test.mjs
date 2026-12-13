import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
import { test } from 'node:test'
import { runInNewContext } from 'node:vm'

const ets = (path) => readFileSync(new URL(path, import.meta.url), 'utf8')
  .replace(/^import .*$/gm, '').replace(/^export /gm, '')
const family = 'SyntheticImported'
const font = {
  unitsPerEm: 1000, bounds: [200, 200, 800, 800],
  frames: [[], [[[350, 800], [400, 800], [400, 500], [350, 500]]],
    [[[350, 800], [400, 800], [400, 200], [350, 200]]]]
}
const api = runInNewContext(stripTypeScriptTypes(
  ets('../../../../platform/font/impl/api26/NativeGlyphRange.ets') + '\n' + ets('../HandwritingReveal.ets')
) + '\n({ getHandwritingRanges, handwritingClip })', {
  PathShape: class { constructor(options) { this.commands = options.commands } },
  TextEncoding: { TEXT_ENCODING_UTF16: 1 },
  text: { TextDirection: { LTR: 1 }, RectWidthStyle: { TIGHT: 0 }, RectHeightStyle: { TIGHT: 0 } },
  EditorFontFile: { sourceForFamily: (name) => name === family ? '/sandbox/font.ttf' : '' },
  NativeCoreModule: class {
    getNativeModule() {
      return { async nativeHandwritingReveal(_path, _family, scalar) {
        const fixture = process.env.SUJIAN_SJHW_REVEAL_FIXTURE_DIR
        if (fixture && (scalar === 48 || scalar === 49)) {
          return readFileSync(`${fixture}/${String.fromCodePoint(scalar)}.json`, 'utf8')
        }
        return JSON.stringify({ success: true, data: [48, 49, 0x20000].includes(scalar) ? font : null })
      } }
    }
  }
})

function layout(options = {}) {
  const { rectTop = 20, direction = 1, name = family, joined = false } = options
  return {
    getGlyphRangeForCharacterRange: ({ start, end }, encoding) => {
      assert.equal(encoding, 1)
      return [{ start, end: start + 1 }, { start, end: joined ? end + 1 : end }]
    },
    getRectsForRange: ({ start }) => [{ direction, rect: {
      left: 40 + (start - 9) * 20, right: 60 + (start - 9) * 20, top: rectTop, bottom: rectTop + 26
    } }],
    getLineCount: () => 1,
    getLineMetrics: () => ({
      startIndex: 0, endIndex: 30, baseline: rectTop + 19,
      runMetrics: new Map([[0, { textStyle: { fontFamilies: [name], fontSize: 20 } }]])
    })
  }
}

test('UTF-16 offsets retain whole scalars and skip unimplemented glyphs', async () => {
  const ranges = await api.getHandwritingRanges(family, { start: 9, text: '0素𠀀1' })
  assert.deepEqual(Array.from(ranges, (r) => [r.start, r.end]), [[9, 10], [11, 13], [13, 14]])
  assert.equal((await api.getHandwritingRanges('', { start: 9, text: '01' })).length, 0)
  assert.equal((await api.getHandwritingRanges(family, { start: 9, text: '01\n' })).length, 0)
})

test('a run longer than MAX_GLYPHS keeps the leading ranges instead of dropping the step', async () => {
  // 长编辑（输入法整句上屏、整段替换/删除）只画前 8 个字形，其余字符
  // 随正文静态显示；不再整步返回空范围。
  const ranges = await api.getHandwritingRanges(family, { start: 9, text: '0'.repeat(12) })
  assert.deepEqual(Array.from(ranges, (r) => [r.start, r.end]),
    [[9, 10], [10, 11], [11, 12], [12, 13], [13, 14], [14, 15], [15, 16], [16, 17]])
})

test('clip uses native positions, reveals increasing ink and is removed at completion', async () => {
  const ranges = await api.getHandwritingRanges(family, { start: 9, text: '01' })
  const early = api.handwritingClip(layout(), ranges, family, 200, 120, 0)
  const later = api.handwritingClip(layout(), ranges, family, 200, 120, 175)
  assert.match(early.commands, /^M0 0L200\.00 0\.00L200\.00 120\.00L0\.00 120\.00Z/)
  assert.ok((early.commands.match(/M/g) ?? []).length >= 3)
  assert.ok(later.commands.length > early.commands.length)
  assert.equal(api.handwritingClip(layout(), ranges, family, 200, 120, 190), undefined)
})

test('a ligature, a fallback font, RTL and partially visible glyphs keep the native rendering', async () => {
  const ranges = await api.getHandwritingRanges(family, { start: 9, text: '0' })
  for (const model of [layout({ joined: true }), layout({ name: 'System' }),
    layout({ direction: 0 }), layout({ rectTop: 115 })]) {
    assert.equal(api.handwritingClip(model, ranges, family, 200, 120, 64), undefined)
  }
  assert.equal(api.handwritingClip(layout(), ranges, family, 45, 120, 64), undefined)
})
