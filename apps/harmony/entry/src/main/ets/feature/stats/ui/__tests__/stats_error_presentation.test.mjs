import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
import test from 'node:test'

const source = readFileSync(
  new URL('../../../../platform/stats/StatsTransactionService.ets', import.meta.url), 'utf8')
const failure = source.slice(
  source.indexOf('  private failureMessage'),
  source.indexOf('  /** 请求一份 Explorer'))
const Service = new Function('return ' + stripTypeScriptTypes(`(() => {
  return class {
    ${failure}
  }
})()`))()
const cases = [
  ['NATIVE_ERROR', 'TypeError: Native module missing', null],
  ['PARSE_ERROR', 'JSON parse error: invalid byte', null],
  ['SCHEMA_MISMATCH', 'SCHEMA_MISMATCH: unexpected field', null],
  ['OTHER_FAILURE', undefined, null],
  ['OTHER_FAILURE', null, null],
  ['OTHER_FAILURE', '  ', null],
  ['STATS_WRITE_PENDING', '统计仍在保存，请稍后重试', '统计仍在保存，请稍后重试'],
  ['INVALID_DATE_RANGE', '结束日期不能早于开始日期', '结束日期不能早于开始日期'],
]
const fallbacks = ['加载统计失败', '加载码字日历失败', '加载时段日历失败']

for (const [index, fallback] of fallbacks.entries()) {
  test(`stats fallback ${index} preserves actionable text`, () => {
    const service = new Service()
    for (const [errorCode, userMessage, expected] of cases) {
      const envelope = { success: false, errorCode, userMessage }
      assert.equal(service.failureMessage(envelope, fallback), expected ?? fallback, errorCode)
    }
  })
}
