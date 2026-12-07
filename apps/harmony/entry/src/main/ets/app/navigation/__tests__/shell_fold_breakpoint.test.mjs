import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
import test from 'node:test'

const read = name => readFileSync(new URL(name, import.meta.url), 'utf8')
const src = read('../PrimaryTabShell.ets')
const adaptive = read('../../../ui/adaptive/AdaptiveContext.ets')
const threshold = adaptive.match(/WIDTH_WIDE_MIN_VP: number = (\d+)/)[1]
const layout = read('../wide/WideLayoutMode.ets').replace(/^import .*\n/gm, '').replaceAll('export ', '')
const method = src.match(/  private handleShellAreaChange\(area: Area\): void \{[\s\S]+?\n  \}/)[0]
const Shell = new Function('return ' + stripTypeScriptTypes(`(() => {
  const WIDTH_WIDE_MIN_VP = ${threshold}
  const getAdaptiveState = () => ({ widthVp: 393 })
  ${layout}
  return class {
    ${method}
    resize(width) { this.handleShellAreaChange({ width }) }
    displayedMode() { return resolveWideLayoutMode(this.shellWidthVp) }
    sharedMode() { return getWideLayoutState().current() }
    constructor(width) {
      this.shellWidthVp = width
      getWideLayoutState().update(width)
    }
  }
})()`, { mode: 'transform' }))()

test('small width changes crossing either side of the breakpoint switch both layout consumers', () => {
  const shell = new Shell(839.9)
  shell.resize(840.1)
  assert.equal(shell.displayedMode(), shell.sharedMode())
  assert.equal(shell.shellWidthVp, 840.1)
  shell.resize(839.9)
  assert.equal(shell.displayedMode(), shell.sharedMode())
  assert.equal(shell.shellWidthVp, 839.9)
})

test('same-side jitter is ignored; normal fold-style wide/narrow changes still switch', () => {
  const shell = new Shell(839.6)
  shell.resize(839.8)
  assert.equal(shell.shellWidthVp, 839.6)
  for (const width of [900, 900.2, 393]) {
    shell.resize(width)
    assert.equal(shell.displayedMode(), shell.sharedMode())
  }
  assert.equal(shell.shellWidthVp, 393)
  shell.resize(NaN)
  assert.equal(shell.shellWidthVp, 393)
})
