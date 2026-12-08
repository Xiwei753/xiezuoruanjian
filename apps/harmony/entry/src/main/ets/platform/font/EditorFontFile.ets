import { common } from '@kit.AbilityKit'
import { fileIo, picker } from '@kit.CoreFileKit'
import { PlatformApiResolver } from '../version/PlatformApiResolver'
import { loadCheckedEditorFont } from './impl/api23/CheckedFontRegistration'

// Font selection is a device-only presentation preference, never stored in project/sync data.
const EDITOR_FONT_STORAGE_KEY: string = 'bodyEditorFontFamily'
const FONT_FILE: string = 'body-editor-font.ttf'

export class EditorFontFile {
  private static ready: Promise<void> | null = null
  private static sequence: number = 0

  static supported(): boolean {
    const platform = PlatformApiResolver.getInstance()
    return platform.isApiAtLeast(23) && platform.hasSystemCapability('SystemCapability.Graphics.Drawing')
  }

  static initialize(context: common.UIAbilityContext): Promise<void> {
    if (!this.supported()) {
      return Promise.resolve()
    }
    if (this.ready === null) {
      this.ready = this.loadSaved(context)
    }
    return this.ready
  }

  private static async loadSaved(context: common.UIAbilityContext): Promise<void> {
    try {
      const path = `${context.filesDir}/${FONT_FILE}`
      if (!fileIo.accessSync(path)) {
        return
      }
      const family = this.nextFamily()
      await loadCheckedEditorFont(family, path)
      AppStorage.setOrCreate(EDITOR_FONT_STORAGE_KEY, family)
    } catch (_) {
      // A missing or unreadable device font must not prevent opening a chapter.
    }
  }

  static async importFont(context: common.UIAbilityContext): Promise<boolean> {
    await this.initialize(context)
    const options = new picker.DocumentSelectOptions()
    options.fileSuffixFilters = ['TrueType (.ttf)|.ttf']
    options.maxSelectNumber = 1
    const paths = await new picker.DocumentViewPicker(context).select(options)
    if (paths.length === 0) {
      return false
    }

    const family = this.nextFamily()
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
      fileIo.renameSync(candidate, `${context.filesDir}/${FONT_FILE}`)
      AppStorage.setOrCreate(EDITOR_FONT_STORAGE_KEY, family)
      return true
    } finally {
      if (fileIo.accessSync(candidate)) {
        fileIo.unlinkSync(candidate)
      }
    }
  }

  static async useSystemFont(context: common.UIAbilityContext): Promise<void> {
    await this.initialize(context)
    const path = `${context.filesDir}/${FONT_FILE}`
    if (fileIo.accessSync(path)) {
      fileIo.unlinkSync(path)
    }
    AppStorage.setOrCreate(EDITOR_FONT_STORAGE_KEY, '')
  }

  private static nextFamily(): string {
    this.sequence += 1
    return `SujianBodyCustom${Date.now()}_${this.sequence}`
  }
}
