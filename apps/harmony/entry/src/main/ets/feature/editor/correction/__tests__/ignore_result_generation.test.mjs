import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
import test from 'node:test'

const source = readFileSync(new URL('../CorrectionCoordinator.ets', import.meta.url), 'utf8')
const extract = (begin, end) => source.slice(source.indexOf(begin), source.indexOf(end, source.indexOf(begin)))
const methods = [
  extract('  private currentRequest(', '  private enqueueApplyEdits('),
  extract('  private acceptCheckResult(', '  /** 用 Core 的 checkedRanges'),
  extract('  async ignore(', '  async listExactIgnores('),
  extract('  private removeSuggestion(', '  dispose()'),
].join('\n')
const Coordinator = new Function('return ' + stripTypeScriptTypes(`class Coordinator {
  current = { projectId: 'work', chapterId: 'A', sessionId: 4, revision: 6, text: '测试' }
  requestGeneration = 3
  errorMessage = ''
  suggestions = []
  editor = { getSnapshot: () => this.current, getSessionId: () => this.current.sessionId }
  notify() {}
  updateCheckedProgress() {}
  mapSuggestion(_text, _revision, item) { return item }
  ${methods}
}`))()
const item = { original: '测试', ruleId: 'fixture', textRevision: 6, startByte: 0, endByte: 6 }
const ok = data => ({ success: true, data })
const oldSnapshot = ok({ textRevision: 6, checkedRanges: [], hasUncheckedSegments: false, suggestions: [item] })
function pending() {
  let resolve
  const promise = new Promise(r => { resolve = r })
  return { promise, resolve }
}

test('ignoring a suggestion invalidates an earlier cache reply', async () => {
  const view = new Coordinator()
  const restore = pending()
  view.bridge = { getChapterSnapshot: () => restore.promise, ignore: async () => ok(true) }
  view.suggestions = [item]
  const reading = view.restoreChapterSnapshot(view.requestGeneration)
  await view.ignore(item, 'once')
  assert.deepEqual(view.suggestions, [])
  restore.resolve(oldSnapshot)
  await reading
  assert.deepEqual(view.suggestions, [])
})

test('same session and revision still accept the ignore across an equivalent snapshot', async () => {
  const view = new Coordinator()
  const ignoring = pending()
  view.bridge = { ignore: () => ignoring.promise }
  view.suggestions = [item]
  const task = view.ignore(item, 'once')
  view.current = { ...view.current }
  ignoring.resolve(ok(true))
  await task
  assert.deepEqual(view.suggestions, [])
})

test('a former chapter cannot change the current chapter after ignore completes', async () => {
  const view = new Coordinator()
  const ignoring = pending()
  view.bridge = { ignore: () => ignoring.promise }
  const task = view.ignore(item, 'once')
  view.current = { ...view.current, chapterId: 'B', sessionId: 5 }
  view.requestGeneration++
  view.suggestions = [item]
  ignoring.resolve(ok(true))
  await task
  assert.equal(view.requestGeneration, 4)
  assert.deepEqual(view.suggestions, [item])
})
