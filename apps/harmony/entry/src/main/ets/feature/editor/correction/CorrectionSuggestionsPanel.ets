import {
  CorrectionExactIgnoreDto,
  CorrectionExactIgnoresDto,
  CorrectionExactIgnoreScope,
  MappedCorrectionSuggestion
} from './CorrectionDtos'
import { ResultEnvelope } from '../../../corebridge/dto/ResultEnvelope'
import { CorrectionIgnoreScope } from './ICorrectionBridge'

/**
 * Correction diagnostics presentation: progress, suggestions and their explicit actions.
 * Persistent exact ignores are managed here, in the context of the current work.
 */
@Component
export struct CorrectionSuggestionsPanel {
  @Prop @Watch('resetIgnoreManager') projectId: string = ''
  @Prop suggestions: MappedCorrectionSuggestion[] = []
  @Prop isChecking: boolean = false
  @Prop errorMessage: string = ''
  // Issue #1054：资源生命周期与“校对本章”的实际结果都要可见。
  @Prop resourceState: string = 'uninitialized'
  @Prop resourceMessage: string = ''
  @Prop checkMessage: string = ''
  // Issue #1064：前台每 60s 的增量检查进度；已校对字节来自 Core 的 checkedRanges。
  @Prop checkedBytes: number = 0
  @Prop totalBytes: number = 0
  @Prop pendingBytes: number = 0
  @Prop hasUncheckedSegments: boolean = false
  @Prop progressKnown: boolean = false
  onCheckChapter: (() => void) | null = null
  onApply: ((suggestion: MappedCorrectionSuggestion) => void) | null = null
  onIgnore: ((suggestion: MappedCorrectionSuggestion, scope: CorrectionIgnoreScope) => void) | null = null
  onAddDictionary: ((suggestion: MappedCorrectionSuggestion) => void) | null = null
  onJump: ((suggestion: MappedCorrectionSuggestion) => void) | null = null
  onListExactIgnores: (() => Promise<ResultEnvelope<CorrectionExactIgnoresDto>>) | null = null
  onRemoveExactIgnore:
    ((scope: CorrectionExactIgnoreScope, entry: CorrectionExactIgnoreDto) => Promise<ResultEnvelope<boolean>>) | null = null
  @State private selectedSuggestion: MappedCorrectionSuggestion | null = null
  @State private manageIgnores: boolean = false
  @State private ignoreBusy: boolean = false
  @State private ignoreError: string = ''
  @State private exactIgnores: CorrectionExactIgnoresDto | null = null
  private ignoreRequest: number = 0

  private resetIgnoreManager(): void {
    this.ignoreRequest++
    this.manageIgnores = false
    this.ignoreBusy = false
    this.ignoreError = ''
    this.exactIgnores = null
    this.selectedSuggestion = null
  }

  private async showIgnoreManager(): Promise<void> {
    this.manageIgnores = true
    this.exactIgnores = null
    await this.reloadExactIgnores(this.ignoreRequest)
  }

  private async reloadExactIgnores(request: number): Promise<void> {
    this.ignoreBusy = true
    this.ignoreError = ''
    const list = this.onListExactIgnores
    const result = list === null ? undefined : await list()
    if (request !== this.ignoreRequest) {
      return
    }
    this.ignoreBusy = false
    if (!result?.success || result.data === undefined) {
      this.ignoreError = '无法读取忽略列表，请重试。'
      return
    }
    this.exactIgnores = result.data
  }

  private async removeExactIgnore(scope: CorrectionExactIgnoreScope, entry: CorrectionExactIgnoreDto): Promise<void> {
    if (this.ignoreBusy) {
      return
    }
    const request = this.ignoreRequest
    this.ignoreBusy = true
    this.ignoreError = ''
    const remove = this.onRemoveExactIgnore
    const result = remove === null ? undefined : await remove(scope, entry)
    if (request !== this.ignoreRequest) {
      return
    }
    if (!result?.success) {
      this.ignoreBusy = false
      this.ignoreError = '未能恢复提醒，请重试。'
      return
    }
    await this.reloadExactIgnores(request)
  }

  private ignoreSelected(scope: CorrectionIgnoreScope): void {
    const suggestion = this.selectedSuggestion
    if (suggestion !== null) {
      this.onIgnore?.(suggestion, scope)
    }
  }

  private addSelectedToDictionary(): void {
    const suggestion = this.selectedSuggestion
    if (suggestion !== null) {
      this.onAddDictionary?.(suggestion)
    }
  }

  private reasonFor(suggestion: MappedCorrectionSuggestion): string {
    switch (suggestion.ruleId) {
      case 'fixed.should': return '常见固定错词：通常写作“应该”。'
      case 'fixed.already': return '常见固定错词：通常写作“已经”。'
      case 'particle.dei.urgent':
      case 'particle.dei.run':
      case 'particle.dei.slow': return '助词用法提示，请结合句意确认。'
      case 'confusion.custom': return '命中了混淆词词典中的词条。'
      case 'proper.similarity': return '与作品专名存在形近候选。'
      case 'neural.macbert4csc': return '离线神经网络模型根据上下文给出了等长替换建议，请结合语境核对。'
      default: return '检查到重复或标点规则提示，请结合上下文确认。'
    }
  }

  private severityLabel(suggestion: MappedCorrectionSuggestion): string {
    switch (suggestion.severity) {
      case 'error': return '错误'
      case 'warning': return '提醒'
      default: return '参考'
    }
  }

  private resourceColor(): ResourceColor {
    if (this.resourceState === 'error') {
      return $r('sys.color.ohos_id_color_alert')
    }
    if (this.resourceState === 'rulesOnly') {
      return $r('sys.color.ohos_id_color_warning')
    }
    return $r('sys.color.font_secondary')
  }

  private resourceLabel(): string {
    if (this.resourceState === 'preparing') {
      return '资源准备中'
    }
    if (this.resourceState === 'ready') {
      return '模型可用'
    }
    if (this.resourceState === 'rulesOnly') {
      return '仅词典/规则'
    }
    if (this.resourceState === 'error') {
      return '资源不可用'
    }
    return '资源未初始化'
  }

  private checkedPercent(): number {
    if (!this.progressKnown) {
      return 0
    }
    if (this.totalBytes <= 0) {
      return 100
    }
    return Math.max(0, Math.min(100, Math.round(this.checkedBytes * 100 / this.totalBytes)))
  }

  private progressText(): string {
    if (!this.progressKnown) {
      return '正在读取校对进度…'
    }
    if (this.totalBytes <= 0) {
      return '本章暂无正文'
    }
    if (this.hasUncheckedSegments || this.pendingBytes > 0) {
      return `已校对 ${this.checkedPercent()}% · 待校对 ${100 - this.checkedPercent()}%`
    }
    return '已校对 100%'
  }

  private severityColor(suggestion: MappedCorrectionSuggestion): ResourceColor {
    switch (suggestion.severity) {
      case 'error': return $r('sys.color.ohos_id_color_alert')
      case 'warning': return $r('sys.color.ohos_id_color_warning')
      default: return $r('sys.color.font_secondary')
    }
  }

  @Builder
  IgnoreMenu() {
    Menu() {
      if (this.selectedSuggestion !== null) {
        MenuItem({ content: '忽略一次' })
          .onClick(() => this.ignoreSelected('once'))
        MenuItem({ content: '本章忽略' })
          .onClick(() => this.ignoreSelected('chapter'))
        MenuItem({ content: '此作品忽略' })
          .onClick(() => this.ignoreSelected('permanent'))
        MenuItem({ content: '所有作品忽略' })
          .onClick(() => this.ignoreSelected('global'))
        MenuItem({ content: '关闭此规则' })
          .onClick(() => this.ignoreSelected('rule'))
        MenuItem({ content: '加入词典' })
          .onClick(() => this.addSelectedToDictionary())
      }
    }
  }

  @Builder
  SuggestionActions(suggestion: MappedCorrectionSuggestion) {
    Flex({ wrap: FlexWrap.Wrap, justifyContent: FlexAlign.End, alignItems: ItemAlign.Center }) {
      Button('跳转')
        .height(30)
        .margin({ left: 8, top: 2, bottom: 2 })
        .onClick(() => this.onJump?.(suggestion))
      Button('采纳')
        .height(30)
        .margin({ left: 8, top: 2, bottom: 2 })
        .onClick(() => this.onApply?.(suggestion))
      Button('更多')
        .height(30)
        .margin({ left: 8, top: 2, bottom: 2 })
        .onClick(() => { this.selectedSuggestion = suggestion })
        .bindMenu(this.IgnoreMenu)
    }
  }

  @Builder
  IgnoreGroup(title: string, scope: CorrectionExactIgnoreScope, entries: CorrectionExactIgnoreDto[]) {
    Column({ space: 4 }) {
      Text(title)
        .fontSize(14)
        .fontWeight(FontWeight.Medium)
        .width('100%')
      if (entries.length === 0) {
        Text('暂无')
          .fontSize(12)
          .fontColor($r('sys.color.font_secondary'))
          .width('100%')
      }
      ForEach(entries, (entry: CorrectionExactIgnoreDto) => {
        Row({ space: 8 }) {
          Text(entry.original)
            .fontSize(14)
            .layoutWeight(1)
          Button('恢复提醒')
            .height(32)
            .enabled(!this.ignoreBusy)
            .onClick(() => { void this.removeExactIgnore(scope, entry) })
        }
        .width('100%')
      }, (entry: CorrectionExactIgnoreDto) => JSON.stringify([entry.ruleId, entry.original]))
    }
    .width('100%')
    .padding({ top: 4, bottom: 4 })
  }

  @Builder
  IgnoreManager() {
    Column({ space: 8 }) {
      if (this.ignoreBusy) {
        LoadingProgress()
          .width(18)
          .height(18)
          .accessibilityText('正在更新忽略列表')
      }
      if (this.ignoreError.length > 0) {
        Row({ space: 8 }) {
          Text(this.ignoreError)
            .fontSize(12)
            .fontColor($r('sys.color.ohos_id_color_alert'))
            .layoutWeight(1)
          Button('刷新')
            .height(32)
            .onClick(() => { void this.showIgnoreManager() })
        }
        .width('100%')
      }
      if (this.exactIgnores !== null) {
        this.IgnoreGroup('当前作品', 'permanent', this.exactIgnores.work)
        this.IgnoreGroup('所有作品', 'global', this.exactIgnores.global)
      }
    }
    .width('100%')
  }

  build() {
    Column({ space: 8 }) {
      Flex({ wrap: FlexWrap.Wrap, justifyContent: FlexAlign.Start, alignItems: ItemAlign.Center }) {
        Text('智能校对')
          .fontSize(15)
          .fontWeight(FontWeight.Medium)
          .margin({ right: 8 })
        if (this.isChecking) {
          LoadingProgress()
            .width(16)
            .height(16)
            .margin({ right: 4 })
          Text('正在检查')
            .fontSize(12)
            .fontColor($r('sys.color.font_secondary'))
            .margin({ right: 8 })
        } else if (this.suggestions.length > 0) {
          Text(`发现 ${this.suggestions.length} 条建议`)
            .fontSize(12)
            .fontColor($r('sys.color.font_secondary'))
            .margin({ right: 8 })
        }
        Button('校对本章')
          .height(34)
          .margin({ left: 8 })
          .onClick(() => this.onCheckChapter?.())
        Button(this.manageIgnores ? '返回建议' : '管理忽略')
          .height(34)
          .margin({ left: 8 })
          .enabled(this.projectId.length > 0)
          .onClick(() => {
            if (this.manageIgnores) {
              this.resetIgnoreManager()
            } else {
              void this.showIgnoreManager()
            }
          })
      }
      .width('100%')

      Text(`校对进度：${this.progressText()}`)
        .fontSize(12)
        .fontColor($r('sys.color.font_secondary'))
        .width('100%')

      Text('前台写作时每 60 秒自动检查新增内容；手动“校对本章”只补查剩余未校对区间。')
        .fontSize(12)
        .fontColor($r('sys.color.font_tertiary'))
        .width('100%')

      if (this.resourceMessage.length > 0) {
        Text(`校对资源：${this.resourceLabel()} · ${this.resourceMessage}`)
          .fontSize(12)
          .fontColor(this.resourceColor())
          .width('100%')
      }

      if (this.errorMessage.length > 0) {
        Text(this.errorMessage)
          .fontSize(12)
          .fontColor($r('sys.color.ohos_id_color_alert'))
          .width('100%')
      }

      if (this.checkMessage.length > 0) {
        Text(this.checkMessage)
          .fontSize(12)
          .fontColor($r('sys.color.font_secondary'))
          .width('100%')
      }

      if (this.manageIgnores) {
        this.IgnoreManager()
      }

      if (!this.manageIgnores && !this.isChecking && this.suggestions.length === 0 &&
          this.errorMessage.length === 0 && this.checkMessage.length === 0) {
        Text('点击“校对本章”补查剩余区间；没有建议时会显示检查结果。')
          .fontSize(12)
          .fontColor($r('sys.color.font_secondary'))
          .width('100%')
      }

      if (!this.manageIgnores && this.suggestions.length > 0) {
        Column({ space: 8 }) {
          ForEach(this.suggestions, (suggestion: MappedCorrectionSuggestion) => {
            Column({ space: 6 }) {
              Flex({ wrap: FlexWrap.Wrap, justifyContent: FlexAlign.Start, alignItems: ItemAlign.Center }) {
                Text(this.severityLabel(suggestion))
                  .fontSize(12)
                  .fontWeight(FontWeight.Medium)
                  .fontColor(this.severityColor(suggestion))
                  .margin({ right: 8 })
                Text(`“${suggestion.original}” → “${suggestion.replacement}”`)
                  .fontSize(14)
                  .layoutWeight(1)
                  .constraintSize({ minWidth: 120 })
              }
              .width('100%')

              Text(this.reasonFor(suggestion))
                .fontSize(12)
                .fontColor($r('sys.color.font_secondary'))
                .width('100%')

              this.SuggestionActions(suggestion)
            }
            .width('100%')
            .padding(10)
            .borderRadius(8)
            .backgroundColor($r('sys.color.ohos_id_color_card_bg'))
          }, (suggestion: MappedCorrectionSuggestion) => `${suggestion.ruleId}_${suggestion.startByte}_${suggestion.endByte}`)
        }
        .width('100%')
      }
    }
    .width('100%')
    .padding({ left: 12, right: 12, top: 8, bottom: 8 })
    .backgroundColor($r('sys.color.background_secondary'))
  }
}
