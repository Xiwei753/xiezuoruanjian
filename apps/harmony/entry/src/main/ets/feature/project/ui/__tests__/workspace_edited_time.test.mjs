import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
import test from 'node:test'

process.env.TZ = 'UTC'
const source = readFileSync(new URL('../WorkspaceScreen.ets', import.meta.url), 'utf8')
const method = source.match(/  private formatTime\(isoString: string\): string \{[\s\S]+?\n  \}/)[0]
const Clock = new Function('return ' + stripTypeScriptTypes(`((RealDate) => {
  class Date extends RealDate { constructor(value = '2026-12-07T09:00:00Z') { super(value) } }
  const $r = id => ({ id })
  const getContext = () => ({ resourceManager: { getStringSync: (id) => id.endsWith('just_now') ? '刚刚' : '%s 分钟前' } })
  return class { ${method} }
})(Date)`))()
test('peer clock skew shows a calendar date, not just now', () => {
  const view = new Clock()
  assert.equal(view.formatTime('2026-12-09T09:00:00Z'), '12/9')
  assert.equal(view.formatTime('2026-11-22T09:00:00Z'), '11/22')
  assert.equal(view.formatTime('2026-12-07T08:27:00Z'), '33 分钟前')
  assert.equal(view.formatTime('2026-12-07T08:59:55Z'), '刚刚')
  assert.equal(view.formatTime('unknown'), '')
})
