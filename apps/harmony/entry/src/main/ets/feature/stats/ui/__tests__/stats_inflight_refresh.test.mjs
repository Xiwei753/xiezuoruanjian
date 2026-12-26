import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
import test from 'node:test'

const src = readFileSync(new URL('../StatsScreen.ets', import.meta.url), 'utf8')
const from = src.indexOf('  private refreshStatsSnapshots(')
const to = src.indexOf('  /** 窄屏顶部范围切换', from)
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
  pendingOpenRequest = ''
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
  const job = view.pendingSnapshotRefresh
  view.explorer[0].done()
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
  view.selectedPeriod = 'last30Days'
  view.onDestinationShown()
  assert.equal(view.explorer.length, 3)
  view.errorMessage = '统计失败'
  view.onDestinationShown()
  assert.equal(view.explorer.length, 4, 'return can retry a failed component')
})

test('stats no longer loads the standalone annual calendar', () => {
  const view = new Stats()
  view.onDestinationShown()
  assert.equal(view.explorer.length, 1)
  assert.equal(view.annual.length, 0)
  view.layoutMode = 'compact'
  view.onDestinationShown()
  assert.equal(view.annual.length, 0)
})
