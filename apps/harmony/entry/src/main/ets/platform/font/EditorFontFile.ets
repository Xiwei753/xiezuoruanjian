import { common } from '@kit.AbilityKit'
import { fileIo, picker } from '@kit.CoreFileKit'
import { PlatformApiResolver } from '../version/PlatformApiResolver'
import { NativeCoreModule } from '../../corebridge/native/NativeCoreModule'
import { loadCheckedEditorFont } from './impl/api23/CheckedFontRegistration'

// Font selection is a device-only presentation preference, never stored in project/sync data.
const EDITOR_FONT_STORAGE_KEY: string = 'bodyEditorFontFamily'
const FONT_FILE: string = 'body-editor-font.ttf'

interface FontInkStatus {
  success: boolean
  data: boolean
}

export class EditorFontFile {
  private static ready: Promise<void> | null = null
  private static sequence: number = 0
  private static activeFamily: string = ''
  private static activePath: string = ''
  private static dynamicFamily: string = ''

  static sourceForFamily(family: string): string {
    return family === EditorFontFile.dynamicFamily ? EditorFontFile.activePath : ''
  }

  private static publish(family: string, path: string): void {
    EditorFontFile.activeFamily = family
    EditorFontFile.activePath = path
    EditorFontFile.dynamicFamily = ''
    if (path.length > 0 && PlatformApiResolver.getInstance().isApiAtLeast(26)) {
      void EditorFontFile.inspectInk(family, path)
    }
    AppStorage.setOrCreate(EDITOR_FONT_STORAGE_KEY, family)
  }

  private static async inspectInk(family: string, path: string): Promise<void> {
    try {
      const native = new NativeCoreModule().getNativeModule()
      const result = await native.nativeHandwritingFontAvailable(path, family)
      const status = JSON.parse(result) as FontInkStatus
      if (EditorFontFile.activeFamily === family && status.success && status.data) {
        EditorFontFile.dynamicFamily = family
      }
    } catch (_) {
      // A readable static font does not depend on the optional native reveal.
    }
  }

  static supported(): boolean {
    const platform = PlatformApiResolver.getInstance()
    return platform.isApiAtLeast(23) && platform.hasSystemCapability('SystemCapability.Graphics.Drawing')
  }

  static initialize(context: common.UIAbilityContext): Promise<void> {
    if (!EditorFontFile.supported()) {
      return Promise.resolve()
    }
    if (EditorFontFile.ready === null) {
      EditorFontFile.ready = EditorFontFile.loadSaved(context)
    }
    return EditorFontFile.ready
  }

  private static async loadSaved(context: common.UIAbilityContext): Promise<void> {
    try {
      const path = `${context.filesDir}/${FONT_FILE}`
      if (!fileIo.accessSync(path)) {
        return
      }
      const family = EditorFontFile.nextFamily()
      await loadCheckedEditorFont(family, path)
      EditorFontFile.publish(family, path)
    } catch (_) {
      // A missing or unreadable device font must not prevent opening a chapter.
    }
  }

  static async importFont(context: common.UIAbilityContext): Promise<boolean> {
    await EditorFontFile.initialize(context)
    const options = new picker.DocumentSelectOptions()
    options.fileSuffixFilters = ['TrueType (.ttf)|.ttf']
    options.maxSelectNumber = 1
    const paths = await new picker.DocumentViewPicker(context).select(options)
    if (paths.length === 0) {
      return false
    }

    const family = EditorFontFile.nextFamily()
    const candidate = `${context.filesDir}/${family}.ttf`
    try {
      const source = fileIo.openSync(paths[0], fileIo.OpenMode.READ_ONLY)
      try {
        await fileIo.copyFile(source.fd, candidate)
      } finally {
        fileIo.closeSync(source)
      }
      await loadCheckedEditorFont(family, candidate)
      // Replace only after validation; a bad import leaves the previous selection intact.
      const path = `${context.filesDir}/${FONT_FILE}`
      fileIo.renameSync(candidate, path)
      EditorFontFile.publish(family, path)
      return true
    } finally {
      if (fileIo.accessSync(candidate)) {
        fileIo.unlinkSync(candidate)
      }
    }
  }

  static async useSystemFont(context: common.UIAbilityContext): Promise<void> {
    await EditorFontFile.initialize(context)
    const path = `${context.filesDir}/${FONT_FILE}`
    if (fileIo.accessSync(path)) {
      fileIo.unlinkSync(path)
    }
    EditorFontFile.publish('', '')
  }

  private static nextFamily(): string {
    EditorFontFile.sequence += 1
    return `SujianBodyCustom${Date.now()}_${EditorFontFile.sequence}`
  }
}
