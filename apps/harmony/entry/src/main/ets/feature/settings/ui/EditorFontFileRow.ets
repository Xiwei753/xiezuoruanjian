import { getAppContext } from '../../../app/AppContext'
import { EditorFontFile } from '../../../platform/font/EditorFontFile'

@ComponentV2
export struct EditorFontFileRow {
  @Local busy: boolean = false
  @Local message: ResourceStr = ''
  private supported: boolean = EditorFontFile.supported()

  private async changeFont(useSystem: boolean): Promise<void> {
    const context = getAppContext().getAbilityContext()
    if (this.busy || context === null) {
      return
    }
    this.busy = true
    this.message = ''
    try {
      if (useSystem) {
        await EditorFontFile.useSystemFont(context)
        this.message = $r('app.string.editor_font_system_applied')
      } else if (await EditorFontFile.importFont(context)) {
        this.message = $r('app.string.editor_font_import_applied')
      }
    } catch (_) {
      this.message = $r('app.string.editor_font_import_failed')
    } finally {
      this.busy = false
    }
  }

  build() {
    if (this.supported) {
      Column({ space: 6 }) {
        Text($r('app.string.editor_font_file'))
          .fontSize(16)
        Text($r('app.string.editor_font_file_note'))
          .fontSize(12)
          .fontColor($r('sys.color.font_secondary'))
        Row({ space: 8 }) {
          Button($r('app.string.editor_font_import'))
            .enabled(!this.busy)
            .onClick(() => { void this.changeFont(false) })
          Button($r('app.string.editor_font_system'))
            .enabled(!this.busy)
            .onClick(() => { void this.changeFont(true) })
        }
        if (this.message !== '') {
          Text(this.message)
            .fontSize(12)
            .fontColor($r('sys.color.font_secondary'))
        }
      }
      .alignItems(HorizontalAlign.Start)
      .width('100%')
      .padding({ left: 4, right: 4, bottom: 10 })
    }
  }
}
