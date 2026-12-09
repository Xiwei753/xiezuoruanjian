// Run the production continuation methods in Node with only ArkUI and Core boundaries stubbed.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
import test from 'node:test'

const ets = new URL('../../../', import.meta.url)
const source = (path) => readFileSync(new URL(path, ets), 'utf8')
function section(text, start, end) {
  const from = text.indexOf(start)
  const to = end === undefined ? text.length : text.indexOf(end, from + start.length)
  assert.ok(from >= 0 && to >= from, start)
  return text.slice(from, to)
}
const screen = source('feature/stats/ui/StatsScreen.ets')
const service = source('platform/continuity/AppContinuationService.ets')
const navigation = source('app/navigation/AppNavigation.ets')
const format = source('feature/stats/ui/StatsFormat.ets')
const serviceCode = section(service, 'const WANT_PARAM_KEY').replace('export class', 'class')
const dateCode = section(format, 'function pad2', '/** 折线图横轴').replaceAll('export function', 'function')
const navCode = section(navigation, '  private async applyContinuation', '  private legacyContinuationScreen')
const screenCode = [
  section(screen, '  async aboutToAppear', '  // Issue #968'),
  section(screen, '  private refreshStatsSnapshots', '  /** 切换热力图年份'),
  section(screen, '  private closeExpandedPanel', '  private retrySelected'),
  section(screen, '  private showEndDatePicker', '  /** 日期选择器的初始位置'),
].join('\n')

const { AppContinuationService, StatsScreen, AppNavigation, stack } = new Function('return ' + stripTypeScriptTypes(`(() => {
const CONTINUATION_PAYLOAD_VERSION = 1
const Routes = { Stats: 'Stats' }
const TAB_HOME = 0, TAB_STARMAP = 1, TAB_STATS = 2
const STATS_PRESET_CUSTOM = 'custom', STATS_PRESET_LAST_7_DAYS = 'last7Days'
const STATS_PANEL_NONE = 'none', STATS_PANEL_RANGE = 'range'
const WideLayoutMode = { Wide: 'wide' }
const stack = {
  paths: [], clear() { this.paths = [] }, pushPath(path) { this.paths.push(path) },
  getParamByName(name) { return this.paths.filter(p => p.name === name).map(p => p.param) }
}
const NavigationTransactionCoordinator = { getInstance: () => ({
  getTabStack: () => stack, safeClearAndRebuild: (_key, rebuild) => rebuild()
}) }
const continuationTabIndex = p => p.tabIndex
const getWideLayoutState = () => ({current: () => 'wide'})
const hilog = { info() {} }
const emitter = { on() {} }, SYNC_CONTENT_CHANGED_EVENT_ID = 1
const PlatformApiResolver = { getInstance: () => ({ isApiAtLeast: () => true }) }
const AdaptiveContext = { getInstance: () => ({ addObserver() {}, getCurrentState() { return {} } }) }
class SimpleAdaptiveObserver {}
${dateCode}
${serviceCode}
class AppNavigation { ${navCode} }
class StatsScreen {
  navPathStack = stack
  layoutMode = 'wide'
  selectedPeriod = 'last7Days'
  expandedPanel = 'none'
  heatmapYear = 2026
  customStartDate = ''
  customEndDate = ''
  initialPickerDate() { return new Date(2026, 10, 3) }
  loadExplorer(...args) { this.explorerRequest = args }
  annualCalendarRequests = []
  loadHeatmap(year) { this.annualCalendarRequests.push(year) }
  ${screenCode}
}
return { AppContinuationService, StatsScreen, AppNavigation, stack }
})()
`))()

const wire = AppContinuationService.getInstance()
async function restore(payload) {
  const restored = wire.restoreFromWant({ continuationData: wire.serializeForWant(payload) })
  await new AppNavigation().applyContinuation(restored)
  const receiver = new StatsScreen()
  await receiver.aboutToAppear()
  receiver.onDestinationShown()
  return receiver
}

test('custom stats picker immediately hands off both dates and the shown screen loads them', async () => {
  stack.clear()
  const sender = new StatsScreen()
  await sender.aboutToAppear()
  sender.heatmapYear = 2025
  sender.showEndDatePicker({ showDatePickerDialog: (p) => p.onDateAccept(new Date(2027, 0, 12)) }, '2026-11-03')
  const snapshot = wire.getCurrentPayload()
  assert.equal(snapshot.statsPeriod, 'custom')
  assert.equal(snapshot.statsExpandedPanel, 'range')
  assert.equal(snapshot.statsHeatmapYear, 2025)
  const receiver = await restore(snapshot)
  assert.deepEqual(receiver.explorerRequest, ['custom', '2026-11-03', '2027-01-12'])
  assert.equal(receiver.heatmapYear, 2025)
  assert.deepEqual(receiver.annualCalendarRequests, [], 'the expanded range has no annual calendar')
  receiver.closeExpandedPanel()
  // ArkUI calls this watcher when the expanded panel changes.
  receiver.onAnnualCalendarVisibilityChanged()
  assert.deepEqual(receiver.annualCalendarRequests, [2025], 'the overview loads the restored year')
  assert.equal(wire.getCurrentPayload().statsExpandedPanel, 'none')
})

test('restoring the wide overview immediately loads its saved calendar year', async () => {
  const receiver = await restore({
    screen: 'stats', tabIndex: 2, statsPeriod: 'last7Days',
    statsExpandedPanel: 'none', statsHeatmapYear: 2024,
  })
  assert.deepEqual(receiver.explorerRequest, ['last7Days', '', ''])
  assert.deepEqual(receiver.annualCalendarRequests, [2024])
})

test('older or malformed stats handoffs request the default range', async () => {
  for (const dates of [
    {}, { statsCustomStartDate: '2026-11-03' },
    { statsCustomStartDate: '2026-02-30', statsCustomEndDate: '2026-03-01' },
    { statsCustomStartDate: '2026-11-03', statsCustomEndDate: '2026-11-01' },
  ]) {
    const receiver = await restore({ screen: 'stats', tabIndex: 2, statsPeriod: 'custom', ...dates })
    assert.deepEqual(receiver.explorerRequest, ['last7Days', '', ''])
  }
})
