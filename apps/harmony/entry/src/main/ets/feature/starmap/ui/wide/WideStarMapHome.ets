// WideStarMapHome — 宽屏星图首页（Issue #972）。
//
// 只画内容区，不提供外壳：
// - 左侧一级导航、右上同步 / 搜索 / 设置由外部 WideAppShell 统一提供；
// - 本组件不含窄屏 FAB、CompactPrimaryActionLayer、底部导航；
// - 内容从左上开始按星图卡片网格排列，最后一张同尺寸「新建星图」卡是创建入口；
// - 空列表显示「暂无星图」+「创建第一个星图」，不出现右下角 FAB。
//
// 数据、创建、打开、重命名、删除与重试全部由 StarMapListScreen 传入，
// 组件自己不访问 bridge，也不复制 Core 业务状态。

import { StarMapMeta } from '../../../../corebridge/dto/StarMapDtos'
import { CompactPageState, CompactPageStateKind } from '../../../../ui/components/CompactPageState'
import { DesignTokens } from '../../../../ui/theme/DesignTokens'
import { WideStarMapCoverCard } from './WideStarMapCoverCard'

// 宽屏网格与作品页共用同一套规则：列数由主画布实测宽度和封面最小可读宽度决定。
// 星图卡与作品卡同为竖向封面（宽:高 = 0.72），因此列线、行高和创建卡都能对上作品页。
const MIN_STARMAP_COVER_WIDTH_VP: number = 140
const WIDE_STARMAP_PAGE_PADDING_PERCENT: string = '2%'
const WIDE_STARMAP_PAGE_PADDING_RATIO: number = 0.04
const WIDE_STARMAP_CARD_GAP_RATIO: number = 0.011

interface WideStarMapToolEntry {
  key: string
  label: string
}

/** Wide StarMap detail pages reuse this rail while the list page keeps its grid-only layout. */
@ComponentV2
export struct WideStarMapToolRail {
  @Param selectedToolKey: string = 'ai'
  @Param panelVisible: boolean = false
  @Param onSelectTool: (key: string) => void = (_key: string): void => {}
  @Param onTogglePanel: () => void = (): void => {}

  private tools: WideStarMapToolEntry[] = [
    { key: 'ai', label: 'AI' },
    { key: 'tags', label: '标签' }
  ]

  @Builder
  ToolButton(entry: WideStarMapToolEntry) {
    Column() {
      Text(entry.label)
        .fontSize(11)
        .fontWeight(this.selectedToolKey === entry.key ? FontWeight.Bold : FontWeight.Normal)
        .fontColor($r('sys.color.font_primary'))
        .maxLines(1)
    }
    .width('100%')
    .height(52)
    .justifyContent(FlexAlign.Center)
    .borderRadius(DesignTokens.radiusSm)
    .backgroundColor(this.selectedToolKey === entry.key
      ? $r('sys.color.comp_background_gray')
      : Color.Transparent)
    .onClick(() => this.onSelectTool(entry.key))
  }

  build() {
    Column() {
      ForEach(this.tools, (entry: WideStarMapToolEntry) => {
        this.ToolButton(entry)
      }, (entry: WideStarMapToolEntry) => entry.key)

      Blank()

      Button({ type: ButtonType.Normal, stateEffect: true }) {
        Text(this.panelVisible ? '›' : '‹')
          .fontSize(16)
          .fontColor($r('sys.color.icon_secondary'))
      }
      .width(32)
      .height(32)
      .borderRadius(DesignTokens.radiusPill)
      .backgroundColor($r('sys.color.comp_background_gray'))
      .onClick(() => this.onTogglePanel())
    }
    .width(56)
    .height('100%')
    .padding({ top: 8, bottom: 8, left: 4, right: 4 })
    .alignItems(HorizontalAlign.Center)
    .border({ width: { left: 1 }, color: $r('sys.color.comp_divider') })
    .backgroundColor($r('sys.color.background_secondary'))
  }
}

@ComponentV2
export struct WideStarMapHome {
  @Param starMaps: StarMapMeta[] = []
  @Param isLoading: boolean = true
  @Param errorMessage: string = ''
  /** 动作表里存在 CreateStarMap 时才给创建入口，与窄屏 FAB 共用同一份语义。 */
  @Param canCreate: boolean = false

  /** 打开星图：参数与 StarMapListScreen.navigateToStarMap 一致。 */
  @Param onOpenStarMap: (starmapId: string, starmapTitle: string) => void =
    (_starmapId: string, _starmapTitle: string): void => {}
  /** 打开新建星图命名框：行为与现有 requestCreateStarMap 一致。 */
  @Param onCreate: () => void = (): void => {}
  /** 打开重命名框：行为与现有 startRename 一致。 */
  @Param onRename: (starmap: StarMapMeta) => void = (_starmap: StarMapMeta): void => {}
  /** 打开删除确认框：行为与现有 startDelete 一致。 */
  @Param onDelete: (starmap: StarMapMeta) => void = (_starmap: StarMapMeta): void => {}
  /** 重新加载列表：行为与现有 loadStarMaps 一致。 */
  @Param onRetry: () => void = (): void => {}

  // 网格实测宽度只用来换算列数和间距，卡片本身由等分列和封面比例决定。
  @Local gridWidthVp: number = 0

  private cardGapVp(): number {
    return this.gridWidthVp * WIDE_STARMAP_CARD_GAP_RATIO
  }

  /** 列数与作品页同口径：去掉左右 2% 页边距后的可用宽度决定列数。 */
  private starmapColumnCount(): number {
    if (this.gridWidthVp <= 0) {
      return 7
    }
    const contentWidth: number = this.gridWidthVp * (1 - WIDE_STARMAP_PAGE_PADDING_RATIO)
    const gap: number = this.cardGapVp()
    const fitCount: number = Math.floor((contentWidth + gap) / (MIN_STARMAP_COVER_WIDTH_VP + gap))
    return Math.max(1, fitCount)
  }

  private starmapColumnsTemplate(): string {
    const count: number = this.starmapColumnCount()
    let template: string = '1fr'
    for (let index: number = 1; index < count; index++) {
      template += ' 1fr'
    }
    return template
  }

  private onGridAreaChange(area: Area): void {
    const width: number = Number(area.width)
    if (width > 0 && width !== this.gridWidthVp) {
      this.gridWidthVp = width
    }
  }

  build() {
    Column() {
      if (this.isLoading) {
        CompactPageState({
          kind: CompactPageStateKind.Loading,
          title: '加载中...'
        })
      } else if (this.errorMessage.length > 0) {
        CompactPageState({
          kind: CompactPageStateKind.Error,
          title: this.errorMessage,
          onRetry: (): void => {
            this.onRetry()
          }
        })
      } else if (this.starMaps.length === 0) {
        this.EmptyState()
      } else {
        this.StarMapGrid()
      }
    }
    .width('100%')
    .height('100%')
    .backgroundColor($r('sys.color.background_secondary'))
  }

  /**
   * 星图封面网格：与作品页一样不画页内标题，从内容区左上按等分列排列；
   * 页边距、列数、卡片间距和竖向封面比例与 WideProjectHome 完全一致。
   * 「新建星图」是网格里的最后一张同尺寸卡，不是悬浮按钮。
   */
  @Builder
  StarMapGrid() {
    Grid() {
      ForEach(this.starMaps, (starmap: StarMapMeta) => {
        GridItem() {
          WideStarMapCoverCard({
            starmap: starmap,
            onOpen: (starmapId: string, starmapTitle: string): void => {
              this.onOpenStarMap(starmapId, starmapTitle)
            },
            onRename: (target: StarMapMeta): void => {
              this.onRename(target)
            },
            onDelete: (target: StarMapMeta): void => {
              this.onDelete(target)
            }
          })
        }
      }, (starmap: StarMapMeta) => starmap.starmapId)

      if (this.canCreate) {
        GridItem() {
          this.CreateStarMapCard()
        }
      }
    }
    .columnsTemplate(this.starmapColumnsTemplate())
    .columnsGap(this.cardGapVp())
    .rowsGap(this.cardGapVp())
    .width('100%')
    .layoutWeight(1)
    .padding({
      left: WIDE_STARMAP_PAGE_PADDING_PERCENT,
      right: WIDE_STARMAP_PAGE_PADDING_PERCENT,
      top: WIDE_STARMAP_PAGE_PADDING_PERCENT,
      bottom: WIDE_STARMAP_PAGE_PADDING_PERCENT
    })
    .onAreaChange((_oldArea: Area, newArea: Area): void => {
      this.onGridAreaChange(newArea)
    })
    .scrollBar(BarState.Off)
  }

  /** 新建卡：与星图封面同宽同高的竖向卡，跟在最后一张星图后面。 */
  @Builder
  CreateStarMapCard() {
    Column() {
      Text('+')
        .fontSize(40)
        .fontWeight(FontWeight.Normal)
        .fontColor($r('sys.color.icon_secondary'))
    }
    .width('100%')
    .aspectRatio(0.72)
    .justifyContent(FlexAlign.Center)
    .alignItems(HorizontalAlign.Center)
    .borderRadius(DesignTokens.cardRadius)
    .border({ width: 1, color: $r('sys.color.icon_secondary') })
    .backgroundColor($r('sys.color.ohos_id_color_card_bg'))
    .shadow({
      radius: DesignTokens.shadowLight.radius,
      color: DesignTokens.shadowLight.color,
      offsetY: DesignTokens.shadowLight.offsetY
    })
    .accessibilityText('新建星图')
    .onClick(() => this.onCreate())
  }

  /** 宽屏空状态：明确给出「创建第一个星图」操作，不提示右下角 FAB。 */
  @Builder
  EmptyState() {
    Column({ space: 8 }) {
      Text('暂无星图')
        .fontSize(20)
        .fontWeight(FontWeight.Medium)
        .fontColor($r('sys.color.font_primary'))

      Text('从一个节点开始，把故事里的人物、事件和线索连成一张图。')
        .fontSize(14)
        .fontColor($r('sys.color.font_secondary'))
        .textAlign(TextAlign.Center)

      if (this.canCreate) {
        Button('创建第一个星图')
          .fontSize(15)
          .height(40)
          .margin({ top: 12 })
          .borderRadius(DesignTokens.inputFieldRadius)
          .onClick(() => this.onCreate())
      }
    }
    .width('100%')
    .layoutWeight(1)
    .justifyContent(FlexAlign.Center)
    .alignItems(HorizontalAlign.Center)
    .padding(WIDE_STARMAP_PAGE_PADDING_PERCENT)
  }
}
