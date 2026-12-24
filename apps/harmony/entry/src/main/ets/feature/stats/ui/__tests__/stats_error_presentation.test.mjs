import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
import test from 'node:test'

const source = readFileSync(new URL('../StatsScreen.ets', import.meta.url), 'utf8')
const slice = (from, to) => source.slice(source.indexOf(from), source.indexOf(to, source.indexOf(from)))
const helper = source.includes('  private statsFailureMessage')
  ? slice('  private statsFailureMessage', '  /**') : ''
const cacheKey = source.slice(source.indexOf('function statsExplorerCacheKey('), source.indexOf('@Component'))
const saveCache = source.slice(source.indexOf('  private saveUiCache(): void {'), source.indexOf('  // Issue #988'))
const requests = slice('  private async loadExplorer', '  /** 为当前区间') +
  slice('  private async loadPeriodHeatmapYears', '  private mergePeriodHeatmapDays')
const StatsScreen = new Function('return ' + stripTypeScriptTypes(`(() => {
  let statsUiCache = null
  ${cacheKey}
  return class StatsScreen {
    ${helper}
    ${saveCache}
    ${requests}
  }
})()`))()
const range = '2026-01-01/2026-01-31'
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
const fields = ['errorMessage', 'heatmapError', 'periodHeatmapError']
const fallbacks = ['加载统计失败', '加载码字日历失败', '加载时段日历失败']
for (const [index, field] of fields.entries()) {
  test(`${field} renders localized fallback and preserves actionable text`, async () => {
    for (const [errorCode, userMessage, expected] of cases) {
      const view = new StatsScreen()
      const envelope = { success: false, errorCode, userMessage }
      view.periodHeatmapError = ''
      view.periodHeatmapRequestSeq = 1
      view.periodHeatmapRangeKey = range
      view.statsBridge = {
        getWritingStatsExplorer: async () => ({ requestSeq: 1, envelope }),
        getWritingStatsHeatmap: async () => ({ requestSeq: 1, envelope }),
        getPeriodWritingStatsHeatmap: async () => envelope,
        isLatestExplorerRequest: () => true,
        isLatestHeatmapRequest: () => true,
      }
      if (index === 0) await view.loadExplorer('custom', '2026-01-01', '2026-01-31')
      if (index === 1) await view.loadHeatmap(2026)
      if (index === 2) await view.loadPeriodHeatmapYears([2026], '2026-01-01', '2026-01-31', range, 1)
      assert.equal(view[field], expected ?? fallbacks[index], errorCode)
    }
  })
}
