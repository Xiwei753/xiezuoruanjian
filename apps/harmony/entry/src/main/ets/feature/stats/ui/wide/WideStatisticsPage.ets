// WideStatisticsPage — 宽屏统计正文（Issue #972）。
//
// 结构严格按 docs/ui/reference/widescreen 的统计三张原图：
// - 顶部居中的生涯概览条；点按原地展开成全宽纪录卡，展开时四卡隐藏；
// - 默认四张高时段卡横排；点卡后原位置换成「左摘要 / 中纪录 / 右大图」三栏；
// - 周期区之后是常驻陪伴横条；
// - 时段展开与生涯展开共用区间热力图，不单独加载年度日历。
//
// 尺寸不再按某块平板写死：内容列取可用宽度的 88.3% 居中，纵向留白和段间距
// 用 aspectRatio 由内容宽度派生，卡片/展开框各自用宽高比自适应。
//
// 本组件只消费 StatsScreen 已经解码好的 Core 快照与回调：不查 Core、不重算统计，
// 也不创建二级页面；侧栏 / 顶栏由宽屏导航壳提供。

import {
  WritingStatsExplorer,
  WritingStatsHeatmapDay,
  STATS_PRESET_LAST_7_DAYS
} from '../../../../corebridge/dto/StatsDtos'
import { DesignTokens } from '../../../../ui/theme/DesignTokens'
import { COMPACT_CARD_SUPPORTING_FONT_VP } from '../../../../ui/theme/LayoutTokens'
import {
  EMPTY_STATS_EXPLORER,
  STATS_PANEL_LIFETIME,
  STATS_PANEL_NONE,
  STATS_PANEL_RANGE
} from '../StatsFormat'
import { WideLifetimeSummary } from './WideLifetimeSummary'
import {
  WIDE_CARD_ASPECT,
  WIDE_CARD_WIDTH_FRACTION,
  WidePeriodCards
} from './WidePeriodCards'
import { WIDE_EXPANDED_ASPECT, WidePeriodExpanded } from './WidePeriodExpanded'
import { WideCompanionship } from './WideCompanionship'

// 统计内容占宽屏正文可用宽度的比例（参考图约 973 / 1102vp）。
const WIDE_CONTENT_WIDTH: string = '88.3%'
// 以下 aspectRatio = 内容宽度 / 目标留白高度，留白随内容宽度等比缩放。
// 顶部约 23vp（973 / 23 ≈ 42.3），段间约 26vp（973 / 26 ≈ 37.4），底部约 32vp。
const WIDE_TOP_INSET_ASPECT: number = 42.3
const WIDE_SECTION_GAP_ASPECT: number = 37.4
// 生涯展开后概览条本身占满原四卡区域，陪伴条与它之间约 55vp（973 / 55 ≈ 17.7），
// 比普通段间距大，参考图里这一段留白明显更宽。
const WIDE_LIFETIME_EXPANDED_GAP_ASPECT: number = 17.7
const WIDE_BOTTOM_INSET_ASPECT: number = 30.4
// 时段卡展开/收起：以点击卡片为起点，向左右两侧拉开（左缘左移、右缘右移）。
const WIDE_DRAWER_DURATION_MS: number = 260

@Component
export struct WideStatisticsPage {
  @Prop animateTransition: boolean = false
  @Prop openingPreset: string = ''
  @Prop explorer: WritingStatsExplorer = EMPTY_STATS_EXPLORER
  @Prop selectedPeriod: string = STATS_PRESET_LAST_7_DAYS
  @Prop @Watch('onExpandedPanelChanged') expandedPanel: string = STATS_PANEL_NONE
  @Prop selectionMatches: boolean = false
  @Prop isLoading: boolean = false
  @Prop errorMessage: string = ''
  @Prop periodHeatmapDays: WritingStatsHeatmapDay[] = []
  @Prop periodHeatmapLoadedYears: number[] = []
  @Prop periodHeatmapLoading: boolean = false
  @Prop periodHeatmapError: string = ''
  @State drawerReveal: number = 0
  @State drawerClosing: boolean = false
  @State stageWidthVp: number = 0

  onMounted: () => void = () => {}
  onOpenPeriod: (preset: string) => void = (_preset: string) => {}
  onPickCustomRange: () => void = () => {}
  onToggleLifetime: () => void = () => {}
  onCloseExpanded: () => void = () => {}
  onRetry: () => void = () => {}
  onRetryPeriodHeatmap: () => void = () => {}
  onVisiblePeriodHeatmapYears: (years: number[]) => void = (_years: number[]) => {}

  aboutToAppear(): void {
    this.drawerReveal = this.expandedPanel === STATS_PANEL_RANGE ? 1 : 0
  }

  onExpandedPanelChanged(): void {
    if (this.expandedPanel === STATS_PANEL_RANGE) {
      this.drawerClosing = false
      return
    }
    if (this.drawerReveal > 0 || this.drawerClosing) {
      this.drawerClosing = true
      this.getUIContext().animateTo({
        duration: WIDE_DRAWER_DURATION_MS,
        curve: Curve.EaseInOut,
        onFinish: (): void => {
          this.drawerClosing = false
        }
      }, (): void => {
        this.drawerReveal = 0
      })
    }
  }

  private startDrawerOpen(): void {
    if (this.expandedPanel !== STATS_PANEL_RANGE || this.drawerReveal >= 1) {
      return
    }
    this.drawerClosing = false
    this.getUIContext().animateTo({
      duration: WIDE_DRAWER_DURATION_MS,
      curve: Curve.EaseInOut
    }, (): void => {
      this.drawerReveal = 1
    })
  }

  private originIndex(): number {
    const cards = this.explorer.periodCards
    for (let index = 0; index < cards.length; index++) {
      if (cards[index].preset === this.selectedPeriod) {
        return index
      }
    }
    return -1
  }

  private cardWidthVp(): number {
    return this.stageWidthVp * WIDE_CARD_WIDTH_FRACTION
  }

  private cardHeightVp(): number {
    return this.cardWidthVp() / WIDE_CARD_ASPECT
  }

  private cardGapVp(): number {
    return Math.max(0, (this.stageWidthVp - this.cardWidthVp() * 4) / 3)
  }

  private exitOffsetVp(): number {
    return this.cardWidthVp() * 0.35 + this.cardGapVp()
  }

  private drawerX(): number {
    const origin: number = this.originIndex()
    if (origin < 0) {
      return 0
    }
    return origin * (this.cardWidthVp() + this.cardGapVp()) * (1 - this.drawerReveal)
  }

  private drawerWidth(): number {
    const cardWidth: number = this.cardWidthVp()
    return cardWidth + (this.stageWidthVp - cardWidth) * this.drawerReveal
  }

  private drawerHeight(): number {
    const cardHeight: number = this.cardHeightVp()
    const expandedHeight: number = this.stageWidthVp / WIDE_EXPANDED_ASPECT
    return cardHeight + (expandedHeight - cardHeight) * this.drawerReveal
  }

  build() {
    Column() {
      Scroll() {
        Row() {
          Column() {
            this.TopInset()

            if (this.errorMessage.length > 0) {
              this.ErrorStrip()
              this.SectionGap()
            }

            Row() {
              WideLifetimeSummary({
                animateTransition: this.animateTransition,
                explorer: this.explorer,
                expanded: this.expandedPanel === STATS_PANEL_LIFETIME,
                isLoading: this.isLoading,
                periodHeatmapDays: this.periodHeatmapDays,
                periodHeatmapLoadedYears: this.periodHeatmapLoadedYears,
                periodHeatmapLoading: this.periodHeatmapLoading,
                periodHeatmapError: this.periodHeatmapError,
                onToggle: (): void => {
                  this.onToggleLifetime()
                },
                onRetry: (): void => {
                  this.onRetry()
                },
                onRetryPeriodHeatmap: (): void => {
                  this.onRetryPeriodHeatmap()
                },
                onVisiblePeriodHeatmapYears: (years: number[]): void => {
                  this.onVisiblePeriodHeatmapYears(years)
                }
              })
            }
            .width('100%')
            .justifyContent(FlexAlign.Center)
            .clip(true)

            if (this.expandedPanel === STATS_PANEL_LIFETIME) {
              // 生涯展开态没有四卡区，陪伴条直接跟在展开框后，但留白比普通段间距大。
              this.LifetimeExpandedGap()
            } else {
              this.SectionGap()

              Stack({ alignContent: Alignment.TopStart }) {
                if (this.selectionMatches) {
                  this.PeriodCards()
                  if (this.expandedPanel === STATS_PANEL_RANGE || this.drawerClosing) {
                    this.PeriodDrawer()
                  }
                } else {
                  this.PeriodCards()
                }
              }
              .width('100%')
              .clip(true)
              .onAreaChange((_oldArea: Area, newArea: Area): void => {
                const width: number = Number(newArea.width)
                if (width !== this.stageWidthVp) {
                  this.stageWidthVp = width
                }
              })
              this.SectionGap()
            }

            WideCompanionship({
              elapsedCalendarDays: this.explorer.lifetime.elapsedCalendarDays
            })

            this.BottomInset()
          }
          .width(WIDE_CONTENT_WIDTH)
          .alignItems(HorizontalAlign.Start)
        }
        .width('100%')
        .justifyContent(FlexAlign.Center)
        .alignItems(VerticalAlign.Top)
      }
      .width('100%')
      .layoutWeight(1)
      .scrollBar(BarState.Off)
      .align(Alignment.Top)
    }
    .width('100%')
    .height('100%')
    .onAppear(() => {
      this.onMounted()
    })
  }

  @Builder
  PeriodDrawer() {
    Column() {
      WidePeriodExpanded({
        selectedPeriod: this.selectedPeriod,
        selected: this.explorer.selected,
        selectionMatches: this.selectionMatches,
        historyScope: this.explorer.historyScope,
        isLoading: this.isLoading,
        periodHeatmapDays: this.periodHeatmapDays,
        periodHeatmapLoadedYears: this.periodHeatmapLoadedYears,
        periodHeatmapLoading: this.periodHeatmapLoading,
        periodHeatmapError: this.periodHeatmapError,
        onClose: (): void => {
          this.onCloseExpanded()
        },
        onRetryPeriodHeatmap: (): void => {
          this.onRetryPeriodHeatmap()
        },
        onVisiblePeriodHeatmapYears: (years: number[]): void => {
          this.onVisiblePeriodHeatmapYears(years)
        }
      })
    }
    .width(this.drawerWidth())
    .height(this.drawerHeight())
    .translate({ x: this.drawerX(), y: 0 })
    .clip(true)
    .onAppear((): void => {
      this.startDrawerOpen()
    })
  }

  @Builder
  PeriodCards() {
    WidePeriodCards({
      dockReveal: this.drawerReveal,
      originIndex: this.originIndex(),
      exitOffsetVp: this.exitOffsetVp(),
      cards: this.explorer.periodCards,
      selectedPeriod: this.selectedPeriod,
      openingPreset: this.openingPreset,
      isLoading: this.isLoading,
      onOpenPeriod: (preset: string): void => {
        this.onOpenPeriod(preset)
      },
      onPickCustomRange: (): void => {
        this.onPickCustomRange()
      },
      onRetry: (): void => {
        this.onRetry()
      }
    })
  }

  /** 顶部留白：高度 = 内容宽度 / 42.3（约 23vp @973vp）。 */
  @Builder
  TopInset() {
    Row()
      .width('100%')
      .aspectRatio(WIDE_TOP_INSET_ASPECT)
  }

  /** 模块间距：高度 = 内容宽度 / 37.4（约 26vp @973vp）。 */
  @Builder
  SectionGap() {
    Row()
      .width('100%')
      .aspectRatio(WIDE_SECTION_GAP_ASPECT)
  }

  /** 生涯展开框与陪伴条之间的留白：约 55vp @973vp。 */
  @Builder
  LifetimeExpandedGap() {
    Row()
      .width('100%')
      .aspectRatio(WIDE_LIFETIME_EXPANDED_GAP_ASPECT)
  }

  /** 底部留白：高度 = 内容宽度 / 30.4（约 32vp @973vp）。 */
  @Builder
  BottomInset() {
    Row()
      .width('100%')
      .aspectRatio(WIDE_BOTTOM_INSET_ASPECT)
  }

  /** 页内错误条：Core 查询失败 / 自选日期非法时保留重试入口。 */
  @Builder
  ErrorStrip() {
    Row({ space: 8 }) {
      Text(this.errorMessage)
        .fontSize(COMPACT_CARD_SUPPORTING_FONT_VP)
        .fontColor($r('sys.color.ohos_id_color_alert'))
        .layoutWeight(1)
        .maxLines(2)
        .textOverflow({ overflow: TextOverflow.Ellipsis })
      Button($r('app.string.retry'))
        .fontSize(12)
        .onClick(() => {
          this.onRetry()
        })
    }
    .width('100%')
    .padding({ left: 12, right: 12, top: 8, bottom: 8 })
    .borderRadius(DesignTokens.radiusSm)
    .backgroundColor($r('sys.color.comp_background_gray'))
  }
}
