import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
import test from 'node:test'

const read = (name) => readFileSync(new URL(`../${name}.ets`, import.meta.url), 'utf8')
const stats = read('StatsScreen')
const failureMessage = stats.includes('  private statsFailureMessage')
  ? stats.slice(stats.indexOf('  private statsFailureMessage'), stats.indexOf('  /**\n   * 请求一份 Explorer'))
  : ''
const load = stats.slice(stats.indexOf('  private async loadExplorer('), stats.indexOf('  /**\n   * 请求指定年份'))
const matches = stats.slice(
  stats.indexOf('  private explorerMatchesSelection(') >= 0 ? stats.indexOf('  private explorerMatchesSelection(')
    : stats.indexOf('  private periodHeatmapMatchesSelection('),
  stats.indexOf('  /**\n   * #936 统一刷新入口'),
)
const cacheKey = stats.slice(stats.indexOf('function statsExplorerCacheKey('), stats.indexOf('@Component'))
const saveCache = stats.slice(stats.indexOf('  private saveUiCache(): void {'), stats.indexOf('  // Issue #988'))
const Controller = new Function('return ' + stripTypeScriptTypes(`(() => {
  const STATS_PRESET_CUSTOM = 'custom'
  let statsUiCache = null
  ${cacheKey}
  return class {
    ${failureMessage}
    ${saveCache}
    ${load}
    ${matches}
  }
})()`))()

test('while a new custom range loads or fails, its chart never receives the previous range', async () => {
  const view = new Controller()
  const old = { startDate: '2024-01-01', endDate: '2024-02-28' }
  const requested = { startDate: '2026-08-01', endDate: '2026-09-10' }
  view.selectedPeriod = 'custom'
  view.explorer = { selected: { preset: 'custom', range: old } }
  view.periodHeatmapRangeKey = `${old.startDate}/${old.endDate}`
  view.customStartDate = requested.startDate
  view.customEndDate = requested.endDate
  const pending = []
  view.statsBridge = {
    getWritingStatsExplorer: () => new Promise(resolve => pending.push(resolve)),
    isLatestExplorerRequest: seq => seq === pending.length,
  }
  view.loadPeriodHeatmap = (start, end) => { view.periodHeatmapRangeKey = `${start}/${end}` }
  const request = view.loadExplorer('custom', requested.startDate, requested.endDate)
  assert.equal(view.isLoading, true)
  assert.equal(view.periodHeatmapMatchesSelection(), false)
  pending[0]({ requestSeq: 1, envelope: { success: false, userMessage: '无法加载' } })
  await request
  assert.equal(view.errorMessage, '无法加载')
  assert.equal(view.periodHeatmapMatchesSelection(), false)
  const retry = view.loadExplorer('custom', requested.startDate, requested.endDate)
  pending[1]({ requestSeq: 2, envelope: { success: true, data: { selected: { preset: 'custom', range: requested } } } })
  await retry
  assert.equal(view.periodHeatmapMatchesSelection(), true)
})

test('the respective layouts gate range-dependent cards and wide statistics has no standalone calendar', () => {
  for (const name of ['CompactStatsContent', 'wide/WidePeriodExpanded', 'wide/WideStatisticsPage']) {
    assert.match(read(name), /if \(this\.selectionMatches\)/, name)
  }
  const wide = read('wide/WideStatisticsPage')
  assert.match(wide, /WidePeriodExpanded\(\{[^}]*selectionMatches: this\.selectionMatches/)
  assert.doesNotMatch(wide, /WideCalendarHeatmap/)
})

test('repeated panel opens keep a unique request token', () => {
  assert.match(stats, /private openRequestSeq: number = 0/)
  assert.match(stats, /const requestToken: string = `range:\$\{\+\+this\.openRequestSeq\}:\$\{preset\}`/)
  assert.match(stats, /const requestToken: string = `lifetime:\$\{\+\+this\.openRequestSeq\}`/)
})

test('wide statistics expands and collapses with a shared drawer transition', () => {
  const wide = read('wide/WideStatisticsPage')
  const cards = read('wide/WidePeriodCards')
  const expanded = read('wide/WidePeriodExpanded')
  const lifetime = read('wide/WideLifetimeSummary')
  assert.doesNotMatch(wide, /TransitionEffect\.move/)
  assert.doesNotMatch(lifetime, /TransitionEffect\.move/)
  assert.ok(cards.includes('.geometryTransition(`stats-period-card-${card.preset}`)'))
  assert.ok(expanded.includes('.geometryTransition(this.geometryId())'))
  assert.equal(lifetime.split(".geometryTransition('stats-lifetime-card')").length - 1, 2)
  assert.match(stats, /this\.getUIContext\(\)\.animateTo\(/)
  assert.ok(cards.includes('$r(\'sys.symbol.chevron_right\')'))
  assert.ok(expanded.includes('$r(\'sys.symbol.chevron_left\')'))
  assert.ok(lifetime.includes("this.expanded ? $r('sys.symbol.chevron_left') : $r('sys.symbol.chevron_right')"))
  assert.match(expanded, /\.onClick\(\(\) => \{\s*this\.onClose\(\)/)
  assert.match(lifetime, /\.onClick\(\(\) => \{\s*this\.onToggle\(\)/)
})
