// WideWritingStatus — 宽屏写作工作台正文列底部状态条（Issue #972）。
//
// 硬约束：只属于正文列底部，不跨章节树 / 工具面板，也不承担页面导航。
// 内容按手稿三段：本次平均速度 · 今日字数 / 目标 · 时钟 + 保存状态。
// 数据全部由 WritingScreen 传入：
//   - sessionCharsPerHour / progressCurrent 来自 Core 写作统计；
//   - clockText 是页面维护的展示时钟；
//   - saveStatus / saveStatusColor 保留现有 getSaveStatusText / getSaveStatusColor 语义。

import { ComponentContent } from '@kit.ArkUI'
import { DesignTokens } from '../../../../ui/theme/DesignTokens'

interface DailyGoalDialogArgs {
  initialGoal: number
  save: (goal: number) => Promise<boolean>
  close: () => void
}

@ComponentV2
struct DailyGoalDialog {
  @Param initialGoal: number = 2000
  @Param save: (goal: number) => Promise<boolean> = async (_goal: number): Promise<boolean> => false
  @Param close: () => void = () => {}
  @Local draft: string = ''
  @Local errorText: string = ''
  @Local saving: boolean = false

  aboutToAppear(): void {
    this.draft = String(this.initialGoal)
  }

  private async confirm(): Promise<void> {
    if (this.saving) return
    const goal = Number(this.draft)
    if (!Number.isInteger(goal) || goal < 1 || goal > 999999) {
      this.errorText = '请输入 1 到 999999 之间的整数'
      return
    }
    this.saving = true
    try {
      if (await this.save(goal)) {
        this.close()
      } else {
        this.errorText = '保存失败，请重试'
      }
    } catch (_) {
      this.errorText = '保存失败，请重试'
    } finally {
      this.saving = false
    }
  }

  build() {
    Column({ space: 12 }) {
      Text('每日字数目标')
        .fontSize(20)
        .fontWeight(FontWeight.Medium)
      TextInput({ text: this.draft, placeholder: '输入字数' })
        .type(InputType.Number)
        .maxLength(6)
        .accessibilityText('每日目标字数')
        .enabled(!this.saving)
        .onChange((value: string): void => { this.draft = value; this.errorText = '' })
        .onSubmit((): void => { void this.confirm() })
      if (this.errorText.length > 0) {
        Text(this.errorText)
          .fontSize(13)
          .fontColor($r('sys.color.ohos_id_color_warning'))
      }
      Row({ space: 12 }) {
        Button($r('app.string.cancel'))
          .layoutWeight(1)
          .enabled(!this.saving)
          .onClick(() => { this.close() })
        Button('保存')
          .layoutWeight(1)
          .enabled(!this.saving)
          .onClick(() => { void this.confirm() })
      }
      .width('100%')
    }
    .alignItems(HorizontalAlign.Start)
    .width(320)
    .padding(20)
    .borderRadius(DesignTokens.dialogRadius)
    .backgroundColor($r('sys.color.background_secondary'))
  }
}

@Builder
function BuildDailyGoalDialog(args: DailyGoalDialogArgs) {
  DailyGoalDialog({ initialGoal: args.initialGoal, save: args.save, close: args.close })
}

const STATUS_BAR_CONTENT_HEIGHT_VP: number = 28

@ComponentV2
export struct WideWritingStatus {
  @Param sessionCharsPerHour: number | null = null
  @Param progressCurrent: number = 0
  @Param progressTarget: number = 0
  @Param onSaveDailyGoal: (goal: number) => Promise<boolean> = async (_goal: number): Promise<boolean> => false
  @Param toolRailHidden: boolean = false
  private goalDialog: ComponentContent<DailyGoalDialogArgs> | null = null
  @Param clockText: string = ''
  @Param saveStatus: string = ''
  @Param saveStatusColor: ResourceColor = '#0A59F7'

  private speedText(): string {
    const speed = this.sessionCharsPerHour
    return speed === null ? '本次平均 — 字/时' : `本次平均 ${Math.round(speed).toLocaleString()} 字/时`
  }

  private progressText(): string {
    if (this.progressTarget <= 0) {
      return `${this.progressCurrent.toLocaleString()} 字`
    }
    return `${this.progressCurrent.toLocaleString()} / ${this.progressTarget.toLocaleString()}`
  }

  private openGoal(): void {
    if (this.progressTarget <= 0 || this.goalDialog !== null) return
    const uiContext = this.getUIContext()
    const promptAction = uiContext.getPromptAction()
    const content = new ComponentContent<DailyGoalDialogArgs>(uiContext, wrapBuilder(BuildDailyGoalDialog), {
      initialGoal: this.progressTarget,
      save: (goal: number): Promise<boolean> => this.onSaveDailyGoal(goal),
      close: (): void => {
        if (this.goalDialog !== null) {
          void promptAction.closeCustomDialog(this.goalDialog)
        }
      }
    })
    this.goalDialog = content
    promptAction.openCustomDialog(content, {
      alignment: DialogAlignment.Center,
      maskColor: '#66000000',
      autoCancel: false,
      onDidDisappear: (): void => { this.goalDialog = null }
    }).catch((): void => { this.goalDialog = null })
  }

  build() {
    Column() {
      Column()
        .width('100%')
        .height(1)
        .backgroundColor($r('sys.color.comp_divider'))

      Row() {
        Text(this.speedText())
          .fontSize(12)
          .fontColor($r('sys.color.font_secondary'))

        Blank()
          .layoutWeight(1)

        Text(this.progressText())
          .fontSize(12)
          .fontColor($r('sys.color.font_secondary'))
          .accessibilityText('编辑每日字数目标')
          .onClick((): void => { this.openGoal() })

        Blank()
          .layoutWeight(1)

        Row() {
          Text(this.clockText)
            .fontSize(12)
            .fontColor($r('sys.color.font_secondary'))

          if (this.saveStatus.length > 0) {
            Text(this.saveStatus)
              .fontSize(12)
              .fontColor(this.saveStatusColor)
              .margin({ left: 8 })
          }
        }
        .alignItems(VerticalAlign.Center)
      }
      .width('100%')
      .height(STATUS_BAR_CONTENT_HEIGHT_VP)
      .padding({ left: 16, right: this.toolRailHidden ? 48 : 16 })
      .alignItems(VerticalAlign.Center)
    }
    .width('100%')
    .height(STATUS_BAR_CONTENT_HEIGHT_VP + 1)
    .alignItems(HorizontalAlign.Start)
    .backgroundColor($r('sys.color.background_secondary'))
  }
}
