import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
import test from 'node:test'

const read = (name) => readFileSync(new URL(`../${name}.ets`, import.meta.url), 'utf8')
const stats = read('StatsScreen')
const load = stats.slice(stats.indexOf('  private async loadExplorer('), stats.indexOf('  /** 为当前区间'))
const matches = stats.slice(
  stats.indexOf('  private explorerMatchesSelection(') >= 0 ? stats.indexOf('  private explorerMatchesSelection(')
    : stats.indexOf('  private periodHeatmapMatchesSelection('),
  stats.indexOf('  /**\n   * #936 统一刷新入口'),
)
const Controller = new Function('return ' + stripTypeScriptTypes(`(() => {
  const STATS_PRESET_CUSTOM = 'custom'
  let statsUiCache = null
  return class {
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
  view.saveUiCache = () => {}
  view.prefetchOtherPeriods = () => {}
  const pending = []
  view.statsTransaction = {
    explorerCacheKey: (preset, start, end) => `${preset}|${start}|${end}`,
    loadExplorer: (preset, start, end) => new Promise(resolve => pending.push(resolve)),
  }
  view.loadPeriodHeatmap = (start, end) => { view.periodHeatmapRangeKey = `${start}/${end}` }
  const request = view.loadExplorer('custom', requested.startDate, requested.endDate)
  assert.equal(view.isLoading, true)
  assert.equal(view.periodHeatmapMatchesSelection(), false)
  pending[0]({ explorer: null, errorMessage: '无法加载', stale: false })
  await request
  assert.equal(view.errorMessage, '无法加载')
  assert.equal(view.periodHeatmapMatchesSelection(), false)
  const retry = view.loadExplorer('custom', requested.startDate, requested.endDate)
  pending[1]({
    explorer: { selected: { preset: 'custom', range: requested } },
    errorMessage: '',
    stale: false,
  })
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

test('wide statistics expands and collapses with drawer motion', () => {
  const wide = read('wide/WideStatisticsPage')
  const cards = read('wide/WidePeriodCards')
  const expanded = read('wide/WidePeriodExpanded')
  const lifetime = read('wide/WideLifetimeSummary')
  for (const source of [cards, expanded, lifetime, wide]) {
    assert.doesNotMatch(source, /TransitionEffect\.opacity|TransitionEffect\.scale/)
  }
  assert.match(cards, /@Prop dockReveal: number = 0/)
  assert.match(cards, /@Prop originIndex: number = -1/)
  assert.match(cards, /@Prop exitOffsetVp: number = 0/)
  assert.match(cards, /private cardDirection\(index: number\): number/)
  assert.match(cards, /\.translate\(\{ x: this\.cardDirection\(index\) \* this\.exitOffsetVp \* this\.dockReveal \}\)/)
  assert.match(cards, /\.opacity\(this\.cardOpacity\(index\)\)/)
  assert.doesNotMatch(cards, /geometryTransition/)
  assert.match(wide, /dockReveal: this\.drawerReveal/)
  assert.match(wide, /originIndex: this\.originIndex\(\)/)
  assert.match(wide, /exitOffsetVp: this\.exitOffsetVp\(\)/)
  assert.match(wide, /@Prop @Watch\('onExpandedPanelChanged'\) expandedPanel/)
  assert.match(wide, /WIDE_DRAWER_DURATION_MS: number = 260/)
  assert.match(wide, /\.width\(this\.drawerWidth\(\)\)/)
  assert.match(wide, /\.height\(this\.drawerHeight\(\)\)/)
  assert.match(wide, /\.translate\(\{ x: this\.drawerX\(\), y: 0 \}\)/)
  assert.match(wide, /private startDrawerOpen\(\): void/)
  assert.match(wide, /this\.PeriodDrawer\(\)/)
  assert.doesNotMatch(expanded, /geometryTransition/)
  assert.match(expanded, /\.width\('100%'\)\s*\.height\('100%'\)/)
  assert.match(lifetime, /TransitionEffect\.translate\(\{ x: '-100%' \}\)/)
  assert.match(lifetime, /TransitionEffect\.translate\(\{ x: '100%' \}\)/)
  assert.match(lifetime, /animateTransition: boolean = false/)
  assert.match(lifetime, /TransitionEffect\.IDENTITY/)
  assert.match(lifetime, /this\.animateTransition/)
  assert.match(wide, /animateTransition: this\.animateTransition/)
  assert.doesNotMatch(expanded, /leftPanelTransition|rightPanelTransition/)
  assert.doesNotMatch(lifetime, /leftPanelTransition|rightPanelTransition/)
  assert.equal((expanded.match(/this\.onClose\(\)/g) ?? []).length, 1)
  assert.equal((lifetime.match(/this\.onToggle\(\)/g) ?? []).length, 1)
  assert.ok(cards.includes('$r(\'sys.symbol.chevron_right\')'))
  assert.ok(expanded.includes('$r(\'sys.symbol.chevron_left\')'))
  assert.ok(lifetime.includes("this.expanded ? $r('sys.symbol.chevron_left') : $r('sys.symbol.chevron_right')"))
  assert.match(expanded, /\.onClick\(\(\) => \{\s*this\.onClose\(\)/)
  assert.match(lifetime, /\.onClick\(\(\) => \{\s*this\.onToggle\(\)/)
})

test('period card open shows progress, prefetches other periods, and blocks refresh races', () => {
  const cards = read('wide/WidePeriodCards')
  const wide = read('wide/WideStatisticsPage')
  assert.match(stats, /@State openingPreset: string = ''/)
  assert.match(stats, /this\.openingPreset = preset/)
  assert.match(stats, /if \(this\.openingPreset === preset\)/)
  assert.match(stats, /if \(this\.pendingOpenRequest\.length > 0\)/)
  assert.match(stats, /prefetchPeriodPanels\(presets\)/)
  assert.match(stats, /STATS_PANEL_TRANSITION_DURATION_MS: number = 260/)
  assert.match(stats, /this\.getUIContext\(\)\.animateTo\(\{/)
  assert.match(stats, /this\.expandedPanel = panel/)
  assert.match(stats, /this\.expandedPanel = STATS_PANEL_NONE/)
  assert.match(wide, /openingPreset: this\.openingPreset/)
  assert.match(cards, /openingPreset: string = ''/)
  assert.match(cards, /this\.openingPreset === card\.preset \|\|/)
})
