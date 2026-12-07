import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
import test from 'node:test'

const read = path => readFileSync(new URL(path, import.meta.url), 'utf8')
const content = read('../SettingsContent.ets')
const font = read('../EditorFontSizeSlider.ets')
const viewModel = read('../../presentation/SettingsViewModel.ets')
const writer = read('../../../editor/ui/WritingScreen.ets')
function methods(source, ...names) {
  return names.map(name => {
    const index = source.search(new RegExp(`^  (?:private )?(?:async )?${name}\\(`, 'm'))
    assert.ok(index >= 0, name)
    return source.slice(index).split('\n  }')[0] + '\n  }'
  }).join('\n')
}
const callbacks = content.split('Slider({ value: this.viewModel.settings.editorLineSpacingMultiplier')[1]
const callback = (source, name, indent) => source.includes(`.${name}(`)
  ? source.split(`.${name}(`)[1].split(`\n${indent}})`)[0] + '\n}' : ''
const lineChange = callback(callbacks, 'onChange', '          ')
const lineTouch = callback(callbacks, 'onTouch', '          ')
const fontChange = callback(font, 'onChange', '      ')
const parts = new Function('return ' + stripTypeScriptTypes(`(() => {
  const SliderChangeMode = { Begin: 0, Moving: 1, End: 2, Click: 3 }
  const TouchType = { Cancel: 4 }
  const LOCAL_SETTINGS_FIELDS = ['editorFontSize', 'editorLineSpacingMultiplier']
  class Writer { ${methods(writer, 'loadSettings', 'applyPublishedSettings')} }
  class Settings { ${methods(viewModel, 'setEditorFontSize', 'updateSettings', 'snapshotLocalSettings',
    'localSettingsFieldEquals', 'saveSettings', 'drainLocalSettingsSaves')} }
  return {
    Writer, Settings,
    line(value, mode) { return (${lineChange})(value, mode) },
    touch(event) { ${lineTouch ? `return (${lineTouch})(event)` : ''} },
    font(value, mode) { return (${fontChange})(value, mode) },
  }
})()`))()

function fixture() {
  const calls = []
  let resolveLoad
  let persisted = { editorFontSize: 16, editorLineSpacingMultiplier: 1.1 }
  const screen = Object.assign(new parts.Writer(), {
    settings: { ...persisted },
    hasPendingEditorFormat: false,
    richEditorBridge: { syncFromCore: () => calls.push('sync') },
    themeAdapter: { updateFromSettings() {} },
    autoSaveObserver: null,
    bridge: { getLocalSettings: () => new Promise(resolve => { resolveLoad = resolve }) },
  })
  const vm = Object.assign(new parts.Settings(), {
    settings: { ...persisted },
    localSettingsDirtyFields: new Set(),
    localSettingsInFlightFields: new Set(),
    localSettingsSaveRunning: null,
    async persistLocalSettings(snapshot, fields) {
      calls.push('write')
      persisted = { ...persisted }
      for (const field of fields) persisted[field] = snapshot[field]
      screen.applyPublishedSettings({ ...persisted })
      return true
    },
  })
  return { calls, screen, vm, reply(data = persisted) { resolveLoad({ success: true, data: { ...data } }) } }
}

test('dragging line spacing previews numbers but persists once; cancel and unchanged click do not write', async () => {
  const { calls, screen, vm } = fixture()
  const slider = { viewModel: vm, editorLineSpacingDraft: null }
  for (const [value, mode] of [[1.2, 0], [1.3, 1], [1.9, 1]]) {
    parts.line.call(slider, value, mode)
    await vm.localSettingsSaveRunning
  }
  assert.deepEqual(calls, [])
  assert.equal(slider.editorLineSpacingDraft, 1.9)
  parts.line.call(slider, 2.3, 2)
  await vm.localSettingsSaveRunning
  assert.deepEqual(calls, ['write', 'sync'])
  assert.equal(screen.settings.editorLineSpacingMultiplier, 2.3)
  parts.line.call(slider, 2.6, 1)
  parts.touch.call(slider, { type: 4 })
  assert.equal(slider.editorLineSpacingDraft, null)
  parts.line.call(slider, 2.3, 3)
  await vm.localSettingsSaveRunning
  assert.deepEqual(calls, ['write', 'sync'])
})

test('a chapter opening cannot overwrite newer persisted typography', async () => {
  const { calls, screen, vm, reply } = fixture()
  const opening = screen.loadSettings()
  const slider = { onValueChange: n => vm.setEditorFontSize(n) }
  parts.font.call(slider, 20, 2)
  await vm.localSettingsSaveRunning
  assert.deepEqual(calls, ['write', 'sync'])
  reply({ editorFontSize: 16, editorLineSpacingMultiplier: 1.1 })
  await opening
  assert.equal(screen.settings.editorFontSize, 20)
  const next = screen.loadSettings()
  reply()
  await next
  assert.equal(screen.settings.editorFontSize, 20)
})
