import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
import test from 'node:test'

const src = readFileSync(new URL('../NavigationTransactionCoordinator.ets', import.meta.url), 'utf8')
const code = src.replace(/^import .*\n/gm, '').replace('export class NavigationTransactionCoordinator', 'class NavigationTransactionCoordinator')
const Coordinator = new Function('return ' + stripTypeScriptTypes(`(() => {
  const Routes = { Writing: 'Writing' }
  ${code}
  return NavigationTransactionCoordinator
})()`))()
const mkStack = () => ({
  top: { projectId: 'work-a', volumeId: 'volume', chapterId: 'chapter' },
  getAllPathName() { return this.top ? ['Writing'] : [] },
  getParamByName() { return this.top ? [this.top] : [] },
  pop() { this.top = null },
})

test('a queued return from the previous writing page cannot pop the replacement', async () => {
  const nav = Coordinator.getInstance()
  const stack = mkStack()
  let allowA
  const leaveA = new Promise(resolve => { allowA = resolve })
  nav.registerLeaveGuard(stack, 'Writing', () => leaveA)
  const target = { projectId: 'work-b', volumeId: 'volume', chapterId: 'chapter' }
  let newBack, callsB = 0
  const replace = nav.safeReplacePathWithStack(stack, 'next-chapter', () => {
    stack.top = target
    nav.registerLeaveGuard(stack, 'Writing', async () => { callsB++; return false })
    newBack = nav.safePopWithStack(stack)
  })
  const oldBack = nav.safePopWithStack(stack)
  allowA(true)
  assert.equal(await replace, true)
  assert.equal(await oldBack, false)
  assert.notEqual(oldBack, newBack, 'new chapter Back must go through its own guard')
  assert.equal(await newBack, false)
  assert.equal(callsB, 1)
  assert.deepEqual(stack.top, target)
  nav.registerLeaveGuard(stack, 'Writing', async () => true)
  assert.equal(await nav.safePopWithStack(stack), true)
  assert.equal(stack.top, null)
})

test('the previous guard cannot authorize popping the newly opened chapter', async () => {
  const nav = Coordinator.getInstance()
  const stack = mkStack()
  let allowA
  const leaveA = new Promise(resolve => { allowA = resolve })
  nav.registerLeaveGuard(stack, 'Writing', () => leaveA)
  const target = { ...stack.top, chapterId: 'chapter-b' }
  const replace = nav.safeReplacePathWithStack(stack, 'chapter-b', () => { stack.top = target })
  const oldBack = nav.safePopWithStack(stack)
  allowA(true)
  assert.equal(await replace, true)
  assert.equal(await oldBack, false)
  assert.deepEqual(stack.top, target)
})
