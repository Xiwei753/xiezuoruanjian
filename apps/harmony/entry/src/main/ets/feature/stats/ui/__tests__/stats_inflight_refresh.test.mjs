import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
import test from 'node:test'

const src = readFileSync(new URL('../StatsScreen.ets', import.meta.url), 'utf8')
const from = src.indexOf('  private refreshStatsSnapshots()')
const to = src.indexOf('  /** 切换热力图年份', from)
const Stats = new Function('WideLayoutMode', 'STATS_PANEL_NONE', 'return ' + stripTypeScriptTypes(`class Stats {
  layoutMode = WideLayoutMode.Wide
  expandedPanel = STATS_PANEL_NONE
  selectedPeriod = 'last7Days'
  customStartDate = ''
  customEndDate = ''
  heatmapYear = 2026
  heatmapError = ''
  errorMessage = ''
  pendingSnapshotRefresh = null
  explorer = []
  annual = []
  queue(target, args) { return new Promise(done => target.push({args, done})) }
  loadExplorer(...args) { this.errorMessage = ''; return this.queue(this.explorer, args) }
  loadHeatmap(...args) { this.heatmapError = ''; return this.queue(this.annual, args) }
  ${src.slice(from, to)}
}`))({ Wide: 'wide', Compact: 'compact' }, 'none')

test('returning to the same Stats page during identical reads reuses them', async () => {
  const view = new Stats()
  assert.equal(view.explorer.length, 0)
  view.onDestinationShown()
  view.onDestinationShown()
  assert.equal(view.explorer.length, 1)
  assert.equal(view.annual.length, 1)
  const job = view.pendingSnapshotRefresh
  view.explorer[0].done()
  view.annual[0].done()
  await job
  view.onDestinationShown()
  assert.equal(view.explorer.length, 2, 'returning after a settled read still refreshes')
})

test('sync refresh, new inputs and failed reads are not suppressed', () => {
  const view = new Stats()
  view.onDestinationShown()
  view.refreshStatsSnapshots()
  view.onDestinationShown()
  assert.equal(view.explorer.length, 2, 'a sync refresh must run even during a previous refresh')
  view.heatmapYear = 2025
  view.onDestinationShown()
  assert.deepEqual(view.annual.at(-1).args, [2025])
  assert.equal(view.explorer.length, 3)
  view.heatmapError = '年历失败'
  view.onDestinationShown()
  assert.equal(view.explorer.length, 4, 'return can retry a failed component')
})

test('only the wide overview loads the annual calendar', () => {
  const view = new Stats()
  view.layoutMode = 'compact'
  view.onDestinationShown()
  assert.equal(view.explorer.length, 1)
  assert.equal(view.annual.length, 0)

  view.layoutMode = 'wide'
  view.onAnnualCalendarVisibilityChanged()
  assert.deepEqual(view.annual.map(({ args }) => args), [[2026]])
  assert.equal(view.explorer.length, 1)

  view.expandedPanel = 'range'
  view.onAnnualCalendarVisibilityChanged()
  view.refreshStatsSnapshots()
  assert.equal(view.annual.length, 1)
  assert.equal(view.explorer.length, 2)

  view.expandedPanel = 'none'
  view.onAnnualCalendarVisibilityChanged()
  assert.equal(view.annual.length, 2)
})
