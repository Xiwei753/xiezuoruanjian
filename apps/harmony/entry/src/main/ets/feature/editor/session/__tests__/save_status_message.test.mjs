import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
import { test } from 'node:test'

const source = readFileSync(new URL('../WritingWorkflowCoordinator.ets', import.meta.url), 'utf8')
const fieldsAndAccessors = source.match(
  /  private saveMessageText:[\s\S]*?\n  \}/g)?.[0] ?? "  saveMessage = ''"
const setter = source.match(/  private set saveMessage\(message: string\) \{[\s\S]*?\n  \}/)?.[0] ?? ''
const timer = source.match(/  private scheduleSaveMessageClear\(\): void \{[\s\S]*?\n  \}/)[0]
const makeWorkflow = new Function('setTimeout', 'clearTimeout', 'return (' + stripTypeScriptTypes(`
  new (class {
    ${fieldsAndAccessors}
    ${setter}
    ${timer}
    emit() {}
  })()
`) + ')')

function harness() {
  let id = 0
  const timers = new Map()
  const workflow = makeWorkflow(fn => { timers.set(++id, fn); return id }, key => timers.delete(key))
  return { workflow, timers, flush: () => { for (const fn of [...timers.values()]) fn() } }
}

test('an old success timeout cannot clear a later save failure', () => {
  const { workflow, flush } = harness()
  workflow.saveMessage = '已保存'
  workflow.scheduleSaveMessageClear()
  workflow.saveMessage = '保存失败'
  flush()
  assert.equal(workflow.saveMessage, '保存失败')
})

test('a repeated success message gets one fresh timeout', () => {
  const { workflow, timers, flush } = harness()
  workflow.saveMessage = '已保存'
  workflow.scheduleSaveMessageClear()
  workflow.saveMessage = '已保存'
  workflow.scheduleSaveMessageClear()
  assert.deepEqual([...timers.keys()], [2])
  flush()
  assert.equal(workflow.saveMessage, '')
})
