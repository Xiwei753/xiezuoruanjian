import { getAppContext, getAppDataRoot } from '../../../app/AppContext'
import { DesignTokens } from '../../../ui/theme/DesignTokens'
import { CorrectionResourceImporter } from '../../editor/correction/CorrectionResourceImporter'
import { NativeCorrectionBridge } from '../../editor/correction/NativeCorrectionBridge'

/** 可选导入入口；内置资源由写作会话准备，普通设置不读取资源状态。 */
@ComponentV2
export struct CorrectionResourceSettingsPanel {
  @Local isBusy: boolean = false
  @Local feedback: string = ''
  @Local failed: boolean = false

  private bridge: NativeCorrectionBridge = new NativeCorrectionBridge()

  private async importResource(model: boolean): Promise<void> {
    if (this.isBusy) {
      return
    }
    const context = getAppContext().getAbilityContext()
    const appDataRoot: string = getAppDataRoot()
    if (context === null || appDataRoot.length === 0) {
      this.failed = true
      this.feedback = '暂时无法导入，请稍后再试。'
      return
    }
    this.isBusy = true
    this.failed = false
    this.feedback = model ? '正在导入校对模型…' : '正在导入校对词典…'
    try {
      const result = model
        ? await CorrectionResourceImporter.importModel(context, appDataRoot, (path: string) => this.bridge.setModelPath(path))
        : await CorrectionResourceImporter.importDictionary(context, appDataRoot)
      if (result.status === 'imported') {
        this.feedback = model ? '校对模型已导入。' : '词典已导入，下次校对时生效。'
      } else if (result.status === 'cancelled') {
        this.feedback = ''
      } else {
        this.failed = true
        this.feedback = model
          ? '模型导入失败。请检查模型文件是否完整。'
          : '词典导入失败。请确认是支持的词典且文件非空。'
      }
    } finally {
      this.isBusy = false
    }
  }

  @Builder
  ImportMenu() {
    Menu() {
      MenuItem({ content: '导入 ONNX 模型' })
        .onClick(() => { void this.importResource(true) })
      MenuItem({ content: '导入词典（.txt）' })
        .onClick(() => { void this.importResource(false) })
    }
  }

  build() {
    Column({ space: 6 }) {
      Button('导入校对资源…', { type: ButtonType.Normal })
        .height(40)
        .fontSize(14)
        .fontColor($r('sys.color.font_primary'))
        .backgroundColor($r('sys.color.ohos_id_color_button_normal'))
        .borderRadius(DesignTokens.radiusSm)
        .enabled(!this.isBusy)
        .bindMenu(this.ImportMenu)

      if (this.feedback.length > 0) {
        Text(this.feedback)
          .fontSize(12)
          .fontColor(this.failed ? $r('sys.color.ohos_id_color_alert') : $r('sys.color.font_secondary'))
          .width('100%')
      }
    }
    .width('100%')
    .alignItems(HorizontalAlign.Start)
  }
}
