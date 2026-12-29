import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
import test from 'node:test'

const source = readFileSync(new URL('../StarMapListScreen.ets', import.meta.url), 'utf8')
function method(name, next) {
  const start = source.indexOf('  private async ' + name + '(')
  const end = source.indexOf('  private ' + next + '(', start)
  assert.ok(start >= 0 && end > start)
  return source.slice(start, end)
}
const screenClass = stripTypeScriptTypes(`class Screen {
  starMaps = [{ starmapId: 'graph' }, { starmapId: 'other' }]
  renameTarget = this.starMaps[0]
  renameInput = '改名'
  deleteTarget = this.starMaps[0]
  toasts = []
  refreshes = 0
  getUIContext() {
    return { getPromptAction: () => ({ showToast: ({ message }) => this.toasts.push(message) }) }
  }
  async loadStarMaps() { this.refreshes++ }
  ${method('confirmRename', 'cancelRename')}
  ${method('confirmDelete', 'cancelDelete')}
}`)

function newScreen(result) {
  const request = async () => {
    if (result instanceof Error) throw result
    return result
  }
  const Screen = new Function('getBridge', 'hilog', screenClass + '\nreturn Screen')(
    () => ({ renameStarMap: request, deleteStarMap: request }),
    { error: () => {} }
  )
  return new Screen()
}

for (const action of ['confirmRename', 'confirmDelete']) {
  test(action + ' reports rejected Core receipt without changing list', async () => {
    const screen = newScreen({ success: false, userMessage: '星图不存在' })
    await screen[action]()
    assert.deepEqual(screen.toasts, ['星图不存在'])
    assert.equal(screen.starMaps.length, 2)
    assert.equal(screen.refreshes, 0)
  })

  test(action + ' reports bridge exception without changing list', async () => {
    const screen = newScreen(new Error('bridge failed'))
    await screen[action]()
    assert.deepEqual(screen.toasts, [action === 'confirmRename' ? '重命名星图失败' : '删除星图失败'])
    assert.equal(screen.starMaps.length, 2)
    assert.equal(screen.refreshes, 0)
  })
}
test('successful rename refreshes and successful delete removes only target', async () => {
  const renamed = newScreen({ success: true })
  await renamed.confirmRename()
  assert.equal(renamed.refreshes, 1)
  assert.deepEqual(renamed.toasts, [])
  const deleted = newScreen({ success: true })
  await deleted.confirmDelete()
  assert.deepEqual(deleted.starMaps, [{ starmapId: 'other' }])
  assert.deepEqual(deleted.toasts, [])
})
