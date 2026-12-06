import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
import test from 'node:test'

const source = readFileSync(new URL('../WideCalendarHeatmap.ets', import.meta.url), 'utf8')
const methods = source.slice(source.indexOf('  private canPreviousYear()'), source.indexOf('  private weekCount()'))
const limits = source.match(/^const WIDE_HEATMAP_(?:MIN|MAX)_YEAR: number = \d+$/gm).join('\n')
const YearNavigation = new Function('return ' + stripTypeScriptTypes(`(() => {
  ${limits}
  return class {
    snapshot() { return this.heatmap ?? { year: WIDE_HEATMAP_MAX_YEAR, days: [] } }
    ${methods}
  }
})()`))()

test('calendar keeps its selected-year controls visible during loading, empty results and errors', () => {
  const build = source.slice(source.indexOf('  build() {'))
  assert.match(build, /Column\(\)\s*\{\s*this\.HeaderRow\(\)\s*if \(this\.hasHeatmap\(\)\)/)
  assert.ok(source.includes('Text(`${this.heatmapYear}`)'))
})

test('calendar arrows use the requested year independent of the loaded snapshot', () => {
  const view = new YearNavigation()
  const changes = []
  view.heatmapYear = 2024
  view.onChangeYear = year => changes.push(year)
  for (const loaded of [null, { year: 2024, days: [] }, { year: 2023, days: [{}] }]) {
    view.heatmap = loaded
    view.shiftYear(-1)
    view.shiftYear(1)
  }
  assert.deepEqual(changes, [2023, 2025, 2023, 2025, 2023, 2025])
  view.heatmapYear = 1970
  view.shiftYear(-1)
  view.heatmapYear = new Date().getFullYear()
  view.shiftYear(1)
  assert.equal(changes.length, 6)
})
