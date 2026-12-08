import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
import { test } from 'node:test'
import { runInNewContext } from 'node:vm'

const source = readFileSync(new URL('../EditorFontFile.ets', import.meta.url), 'utf8')
const executable = stripTypeScriptTypes(source
  .replace(/^import .*$/gm, '')
  .replace('export class EditorFontFile', 'class EditorFontFile')) + '\nEditorFontFile'

function fixture() {
  const files = new Map()
  const storage = new Map()
  let selected = ['font.ttf']
  let allowed = true
  const context = { filesDir: '/sandbox' }
  const EditorFontFile = runInNewContext(executable, {
    PlatformApiResolver: {
      getInstance: () => ({ isApiAtLeast: () => allowed, hasSystemCapability: () => true })
    },
    picker: {
      DocumentSelectOptions: class {},
      DocumentViewPicker: class { async select() { return selected } }
    },
    fileIo: {
      OpenMode: { READ_ONLY: 0 },
      accessSync: (path) => files.has(path),
      openSync: (fd) => ({ fd }),
      closeSync() {},
      copyFile: async (fd, path) => { files.set(path, fd) },
      renameSync: (path, to) => { files.set(to, files.get(path)); files.delete(path) },
      unlinkSync: (path) => files.delete(path)
    },
    async loadCheckedEditorFont(_family, path) {
      if (files.get(path) === 'corrupt.ttf') {
        throw Error('rejected by checked font loader')
      }
    },
    NativeCoreModule: class {
      getNativeModule() {
        return { async nativeHandwritingFontAvailable(path) {
          return JSON.stringify({ success: true, data: files.get(path) === 'dynamic.ttf' })
        } }
      }
    },
    AppStorage: { setOrCreate: (key, family) => storage.set(key, family) }
  })
  return { EditorFontFile, context, files, storage,
    pick: (value) => { selected = value },
    disable: () => { allowed = false } }
}

test('commit only a checked file, keep previous file and alias on failed or cancelled import, reset', async () => {
  const f = fixture()
  const fsPath = '/sandbox/body-editor-font.ttf'
  const storageKey = 'bodyEditorFontFamily'
  assert.equal(await f.EditorFontFile.importFont(f.context), true)
  assert.equal(f.files.get(fsPath), 'font.ttf')
  const family = f.storage.get(storageKey)
  assert.match(family, /^SujianBodyCustom/)
  f.pick(['corrupt.ttf'])
  await assert.rejects(f.EditorFontFile.importFont(f.context), /rejected/)
  assert.equal(f.files.size, 1)
  assert.equal(f.files.get(fsPath), 'font.ttf')
  assert.equal(f.storage.get(storageKey), family)
  f.pick([])
  assert.equal(await f.EditorFontFile.importFont(f.context), false)
  assert.equal(f.storage.get(storageKey), family)
  await f.EditorFontFile.useSystemFont(f.context)
  assert.equal(f.files.has(fsPath), false)
  assert.equal(f.storage.get(storageKey), '')
})

test('register the saved file once per process and do not call unsupported API', async () => {
  const f = fixture()
  f.files.set('/sandbox/body-editor-font.ttf', 'font.ttf')
  f.disable()
  assert.equal(f.EditorFontFile.supported(), false)
  await f.EditorFontFile.initialize(f.context)
  assert.equal(f.storage.size, 0)
  const fresh = fixture()
  fresh.files.set('/sandbox/body-editor-font.ttf', 'font.ttf')
  const first = fresh.EditorFontFile.initialize(fresh.context)
  assert.equal(fresh.EditorFontFile.initialize(fresh.context), first)
  await first
  assert.match(fresh.storage.get('bodyEditorFontFamily'), /^SujianBodyCustom/)
})

test('only the current checked dynamic font exposes a reveal source', async () => {
  const f = fixture()
  const key = 'bodyEditorFontFamily'
  f.pick(['dynamic.ttf'])
  await f.EditorFontFile.importFont(f.context)
  await new Promise(setImmediate)
  const dynamicFamily = f.storage.get(key)
  assert.equal(f.EditorFontFile.sourceForFamily(dynamicFamily), '/sandbox/body-editor-font.ttf')
  f.pick(['static.ttf'])
  await f.EditorFontFile.importFont(f.context)
  assert.equal(f.EditorFontFile.sourceForFamily(dynamicFamily), '')
  assert.equal(f.EditorFontFile.sourceForFamily(f.storage.get(key)), '')
})
