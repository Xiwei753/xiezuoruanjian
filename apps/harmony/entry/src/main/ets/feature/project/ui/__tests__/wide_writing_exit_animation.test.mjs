import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
import { test } from 'node:test'

function method(relativeFile, start, end, scope = {}) {
  const source = readFileSync(new URL(relativeFile, import.meta.url), 'utf8')
  const i = source.indexOf(start)
  const j = source.indexOf(end, i)
  assert.ok(i >= 0 && j > i)
  const snippet = source.slice(i, j).trim().replace(/^private /, '')
  return new Function(...Object.keys(scope),
    'return (' + stripTypeScriptTypes(`class Harness { ${snippet} }`) + ')')(...Object.values(scope))
}

test('writing back waits for the save, then snaps to the correct wide destination', async () => {
  for (const [layoutMode, parent, expectedRole, saved] of [
    ['wide', undefined, 'projects', true],
    ['wide', 'workspace', 'workspace', true],
    ['wide', 'writing', 'writing', true],
    ['wide', 'workspace', null, false],
    ['compact', 'workspace', null, true]
  ]) {
    const trace = []
    const Transactions = method('../../../../app/navigation/NavigationTransactionCoordinator.ets',
      '  safePopWithStack(', '  // Issue #768：安全的 replace path')
    const Workflow = method('../../../editor/session/WritingWorkflowCoordinator.ets',
      '  requestLeave(', '  // Issue #629 评论14 第1项：宽屏左侧切章节。', {
        hilog: { error() {} }, WritingTextKey: { LeaveRejected: 'leaveRejected' }
      })
    const Screen = method('../../../editor/ui/WritingScreen.ets',
      '  private leaveWriting(', '  // 宽屏工具面板里的星图条目', {
        WideLayoutMode: { Wide: 'wide' },
        Routes: { Workspace: 'workspace', Writing: 'writing', Home: 'home' },
        ScreenRole: { ProjectList: 'projects', ProjectWorkspace: 'workspace', Writing: 'writing' },
        NavigationChromeStore: { getInstance: () => ({
          prepareScreenRole: (role, tab) => trace.push(['chrome', role, tab])
        }) }
      })
    const stack = {
      getAllPathName: () => parent ? [parent, 'writing'] : ['writing'],
      pop: animated => trace.push(['pop', animated])
    }
    const navigation = new Transactions()
    navigation.stackTopRoute = () => 'writing'
    let finishSave
    const save = new Promise(resolve => { finishSave = resolve })
    navigation.enqueueNavigation = async (_intent, target, removed, execute) => {
      assert.equal(target, stack)
      assert.deepEqual(removed, ['writing'])
      return await save && execute()
    }
    const writingWorkflow = Object.assign(new Workflow(), {
      navigation, navPathStack: stack, leaveTask: null, textProvider: key => key, emit() {}
    })
    const screen = Object.assign(new Screen(), {
      layoutMode, navPathStack: stack, writingWorkflow,
      flushContinuationState: () => {}
    })
    const leaving = screen.leaveWriting()
    assert.deepEqual(trace, [])
    finishSave(saved)
    assert.equal(await leaving, saved)
    assert.deepEqual(trace, [
      ...(expectedRole ? [['chrome', expectedRole, 0]] : []),
      ...(saved ? [['pop', layoutMode !== 'wide']] : [])
    ])
  }
})
