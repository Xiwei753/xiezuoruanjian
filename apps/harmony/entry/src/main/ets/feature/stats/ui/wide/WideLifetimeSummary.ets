// WideLifetimeSummary — 宽屏统计顶部生涯概览条（Issue #972）。
//
// 收起：居中横条，左侧「生涯」+ 总人写字数，中间首末写作日期与平均速度 / 日均字数，
// 右侧写作天数 / 历时天数与展开提示。
// 展开：横条原位置向下变成生涯纪录卡；年度码字热力图由父页面在陪伴横条后全宽展示。
// 不弹窗、不导航，四张时段卡由父页面隐藏。
//
// 数据全部来自 Core Explorer 的 lifetime / selected 快照，组件只做格式化。

import {
  WritingStatsExplorer,
  WritingStatsHeatmapDay,
  WritingStatsRecord,
  WritingStatsSelectedPeriod,
  STATS_PRESET_LIFETIME
} from '../../../../corebridge/dto/StatsDtos'
import { DesignTokens } from '../../../../ui/theme/DesignTokens'
import {
  COMPACT_CARD_SUPPORTING_FONT_VP,
  COMPACT_CARD_TITLE_FONT_VP
} from '../../../../ui/theme/LayoutTokens'
import {
  EMPTY_STATS_EXPLORER,
  formatAverage,
  formatAveragePerHour,
  formatDateHuman,
  formatDateRangeHuman,
  formatDurationHuman,
  formatHistoryScope,
  formatInt,
  formatMeasuredDuration,
  formatRecordValue
} from '../StatsFormat'
import { AnimatedStatsNumber } from '../AnimatedStatsNumber'
import { WidePeriodHeatmap } from './WidePeriodHeatmap'

// 收起态横条占统计内容宽度的比例（参考约 657 / 973vp）；展开后占满整行。
const LIFETIME_COLLAPSED_WIDTH: string = '67.5%'
// 展开大框固定为设计稿的 351vp 高度；内容宽度较窄时仍要给右热力图留足展开高度。
const WIDE_LIFETIME_EXPANDED_HEIGHT: number = 351
const WIDE_LIFETIME_RECORDS_WEIGHT: number = 3.8
const WIDE_LIFETIME_HEATMAP_WEIGHT: number = 4.0
const LIFETIME_DRAWER_DURATION_MS: number = 260
const LIFETIME_DRAWER_OFFSET: string = '18%'

@Component
export struct WideLifetimeSummary {
  @Prop explorer: WritingStatsExplorer = EMPTY_STATS_EXPLORER
  @Prop expanded: boolean = false
  @Prop isLoading: boolean = false
  @Prop periodHeatmapDays: WritingStatsHeatmapDay[] = []
  @Prop periodHeatmapLoadedYears: number[] = []
  @Prop periodHeatmapLoading: boolean = false
  @Prop periodHeatmapError: string = ''
  onToggle: () => void = () => {}
  onRetry: () => void = () => {}
  onRetryPeriodHeatmap: () => void = () => {}
  onVisiblePeriodHeatmapYears: (years: number[]) => void = (_years: number[]) => {}

  private leftPanelTransition(): TransitionEffect {
    return TransitionEffect.translate({ x: LIFETIME_DRAWER_OFFSET }).animation({
      duration: LIFETIME_DRAWER_DURATION_MS,
      curve: Curve.EaseOut
    })
  }

  private rightPanelTransition(): TransitionEffect {
    return TransitionEffect.translate({ x: `-${LIFETIME_DRAWER_OFFSET}` }).animation({
      duration: LIFETIME_DRAWER_DURATION_MS,
      curve: Curve.EaseOut
    })
  }

  private selected(): WritingStatsSelectedPeriod {
    return this.explorer.selected
  }

  /** 展开区只能消费真正的生涯快照；切时段过程中不把旧时段数据标成生涯。 */
  private lifetimeSelected(): boolean {
    return this.explorer.selected.preset === STATS_PRESET_LIFETIME
  }

  private recordValueText(record: WritingStatsRecord, unit: string): string {
    if (record.value === null) {
      return '暂无纪录'
    }
    return formatRecordValue(record.value, unit)
  }

  private recordDurationText(record: WritingStatsRecord): string {
    if (record.value === null) {
      return '暂无纪录'
    }
    return formatDurationHuman(record.value)
  }

  private recordDateText(record: WritingStatsRecord): string {
    return formatDateHuman(record.date)
  }

  private streakDateText(record: WritingStatsRecord): string {
    if (record.date === null) {
      return ''
    }
    return formatDateRangeHuman(record.date, record.endDate)
  }

  build() {
    if (this.expanded) {
      this.ExpandedFrame()
    } else {
      this.CollapsedFrame()
    }
  }

  /** 收起态：同一份摘要条，宽度约内容宽的 67.5%，高度由文字与内边距自然撑开。 */
  @Builder
  CollapsedFrame() {
    Column() {
      this.SummaryHeader()
    }
    .width(LIFETIME_COLLAPSED_WIDTH)
    .borderRadius(DesignTokens.cardRadius)
    .backgroundColor($r('sys.color.ohos_id_color_card_bg'))
    .clip(true)
    .transition(TransitionEffect.translate({ y: '6%' }).animation({
      duration: 220,
      curve: Curve.EaseOut
    }))
    .onClick(() => {
      this.onToggle()
    })
  }

  /** 展开态：整内容宽，只保留生涯纪录，按内容自然定高。 */
  @Builder
  ExpandedFrame() {
    Column() {
      this.SummaryHeader()

      Divider()
        .color($r('sys.color.comp_divider'))

      if (this.lifetimeSelected()) {
        Row() {
          Column() {
            this.LifetimeDetail()
          }
          .layoutWeight(WIDE_LIFETIME_RECORDS_WEIGHT)
          .height('100%')
          .transition(this.leftPanelTransition())

          Column() {
            WidePeriodHeatmap({
              startDate: this.explorer.selected.range.startDate,
              endDate: this.explorer.selected.range.endDate,
              days: this.periodHeatmapDays,
              loadedYears: this.periodHeatmapLoadedYears,
              isLoading: this.periodHeatmapLoading,
              errorMessage: this.periodHeatmapError,
              onRetry: (): void => {
                this.onRetryPeriodHeatmap()
              },
              onVisibleYears: (years: number[]): void => {
                this.onVisiblePeriodHeatmapYears(years)
              }
            })
          }
          .layoutWeight(WIDE_LIFETIME_HEATMAP_WEIGHT)
          .height('100%')
          .padding({ left: '0.4%', right: '2.4%', top: '2%', bottom: '2%' })
          .transition(this.rightPanelTransition())
        }
        .width('100%')
        .layoutWeight(1)
        .alignItems(VerticalAlign.Top)
      } else if (this.isLoading) {
        this.DetailPlaceholder('正在加载生涯记录...', false)
      } else {
        this.DetailPlaceholder('生涯记录暂不可用', true)
      }
    }
    .width('100%')
    .height(WIDE_LIFETIME_EXPANDED_HEIGHT)
    .borderRadius(DesignTokens.cardRadius)
    .backgroundColor($r('sys.color.ohos_id_color_card_bg'))
    .clip(true)
    .transition(TransitionEffect.translate({ y: '6%' }).animation({
      duration: 220,
      curve: Curve.EaseOut
    }))
    .onClick(() => {
      this.onToggle()
    })
  }

  /** 概览摘要：始终显示 lifetime 真值；点整条切换展开 / 收起。 */
  @Builder
  SummaryHeader() {
    Row({ space: 20 }) {
      Column({ space: 2 }) {
        Text('生涯')
          .fontSize(22)
          .fontWeight(FontWeight.Bold)
          .fontColor($r('sys.color.font_primary'))
        Row({ space: 5 }) {
          AnimatedStatsNumber({ value: this.explorer.lifetime.totalHumanTypedChars, fontSize: 34 })
          Text('字')
            .fontSize(15)
            .fontColor($r('sys.color.font_secondary'))
            .margin({ bottom: 5 })
        }
        .alignItems(VerticalAlign.Bottom)
        Text(`其中可证实逐字 ${formatInt(this.explorer.lifetime.verifiedTypedChars)} 字`)
          .fontSize(11)
          .fontColor($r('sys.color.font_tertiary'))
      }
      .alignItems(HorizontalAlign.Start)

      Column({ space: 4 }) {
        Text(formatDateRangeHuman(
          this.explorer.lifetime.firstWritingDate,
          this.explorer.lifetime.lastWritingDate))
          .fontSize(14)
          .fontColor($r('sys.color.font_secondary'))
          .maxLines(1)
          .textOverflow({ overflow: TextOverflow.Ellipsis })
        Text(`平均 ${formatAveragePerHour(this.explorer.lifetime.averageCharsPerHour)} 字/时 · 日均 ${formatAverage(this.explorer.lifetime.averageCharsPerDay)} 字/天`)
          .fontSize(14)
          .fontColor($r('sys.color.font_secondary'))
          .maxLines(1)
          .textOverflow({ overflow: TextOverflow.Ellipsis })
        Text(this.explorer.lifetime.hasMeasuredTiming
          ? `写作 ${formatInt(this.explorer.lifetime.writingDays)} 天 · 会话用时 ${formatMeasuredDuration(this.explorer.lifetime.measuredWritingSeconds)}`
          : `写作 ${formatInt(this.explorer.lifetime.writingDays)} 天 · 仅统计新记录`)
          .fontSize(14)
          .fontColor($r('sys.color.font_tertiary'))
          .maxLines(1)
          .textOverflow({ overflow: TextOverflow.Ellipsis })
      }
      .layoutWeight(1)
      .alignItems(HorizontalAlign.Start)

      if (this.isLoading) {
        LoadingProgress()
          .width(18)
          .height(18)
      }
      SymbolGlyph(this.expanded ? $r('sys.symbol.chevron_left') : $r('sys.symbol.chevron_right'))
        .fontSize(20)
        .fontColor([$r('sys.color.icon_secondary')])
    }
    .width('100%')
    .padding({ left: 24, right: 24, top: 18, bottom: 18 })
    .alignItems(VerticalAlign.Center)
  }

  /** 展开态：生涯纪录占满卡片宽度；年度码字热力图位于页面下方独立全宽区域。 */
  @Builder
  LifetimeDetail() {
    Column() {
      Row() {
        Text('生涯纪录')
          .fontSize(COMPACT_CARD_TITLE_FONT_VP)
          .fontWeight(FontWeight.Medium)
          .fontColor($r('sys.color.font_primary'))
          .layoutWeight(1)
        Text(formatHistoryScope(this.explorer.historyScope))
          .fontSize(12)
          .fontColor($r('sys.color.font_tertiary'))
      }
      .width('100%')
      .margin({ bottom: 8 })

      this.RecordRow(
        '最多码字',
        this.recordDateText(this.selected().records.bestDay),
        this.recordValueText(this.selected().records.bestDay, '字'))
      this.RecordRow(
        '单小时最多码字',
        this.recordDateText(this.selected().records.fastestHour),
        this.recordValueText(this.selected().records.fastestHour, '字'))
      this.RecordRow(
        '最长码字',
        this.recordDateText(this.selected().records.longestSession),
        this.recordDurationText(this.selected().records.longestSession))
      this.RecordRow(
        '连续码字',
        this.streakDateText(this.selected().records.longestStreak),
        this.recordValueText(this.selected().records.longestStreak, '天'))
    }
    .width('100%')
    .padding({ left: 24, right: 24, top: 16, bottom: 18 })
    .alignItems(HorizontalAlign.Start)
  }

  @Builder
  RecordRow(label: string, dateText: string, valueText: string) {
    Row() {
      Text(label)
        .fontSize(15)
        .fontColor($r('sys.color.font_primary'))
        .layoutWeight(2)
        .maxLines(1)
        .textOverflow({ overflow: TextOverflow.Ellipsis })
      if (dateText.length > 0) {
        Text(dateText)
          .fontSize(12)
          .fontColor($r('sys.color.font_secondary'))
          .layoutWeight(3)
          .maxLines(1)
          .textOverflow({ overflow: TextOverflow.Ellipsis })
          .textAlign(TextAlign.End)
          .margin({ left: 8 })
      }
      Text(valueText)
        .fontSize(15)
        .fontWeight(FontWeight.Medium)
        .fontColor($r('sys.color.font_primary'))
        .layoutWeight(2)
        .maxLines(1)
        .textOverflow({ overflow: TextOverflow.Ellipsis })
        .textAlign(TextAlign.End)
        .margin({ left: 8 })
    }
    .width('100%')
    .padding({ top: 9, bottom: 9 })
    .alignItems(VerticalAlign.Center)
  }

  /** 生涯快照未到 / 查询失败：明确占位，失败时提供重试入口。 */
  @Builder
  DetailPlaceholder(message: string, showRetry: boolean) {
    Column({ space: 10 }) {
      if (showRetry) {
        Text(message)
          .fontSize(COMPACT_CARD_SUPPORTING_FONT_VP)
          .fontColor($r('sys.color.font_secondary'))
        Button($r('app.string.retry'))
          .fontSize(12)
          .onClick(() => {
            this.onRetry()
          })
      } else {
        LoadingProgress()
          .width(22)
          .height(22)
        Text(message)
          .fontSize(COMPACT_CARD_SUPPORTING_FONT_VP)
          .fontColor($r('sys.color.font_tertiary'))
      }
    }
    .width('100%')
    .padding({ top: 24, bottom: 24 })
    .justifyContent(FlexAlign.Center)
    .alignItems(HorizontalAlign.Center)
  }
}
