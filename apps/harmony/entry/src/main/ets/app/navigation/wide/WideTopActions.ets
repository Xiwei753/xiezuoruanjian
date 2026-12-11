// WideTopActions — 宽屏右上全局动作条。
//
// Issue #972：宽屏顶栏从零重写为普通 ArkUI Button，不再使用 HDS HeaderActionCapsule
// 或 systemMaterial。动作仍完全来自平台动作表 ScreenSemantics，并通过唯一 dispatcher 执行。

import { HanddrawnSearchIcon } from '../../../platform/handdrawn/HanddrawnSearchIcon'
import { ActionRole, ActionSlot } from '../ScreenSemantics'
import { sortedHeaderTrailingActions } from '../NavigationHeaderActionModel'
import { NavigationHeaderActionDispatcher } from '../NavigationHeaderActionDispatcher'
import { DesignTokens } from '../../../ui/theme/DesignTokens'

import { WIDE_TOP_BAR_HEIGHT_VP } from './WideLayoutMode'

const TOP_ACTION_HEIGHT_VP: number = 40

@Component
export struct WideTopActions {
  /** 平台动作表下发的页头动作槽 */
  @Prop actionSlots: ActionSlot[] = []
  /** 顶部安全区高度（vp） */
  @Prop safeTopVp: number = 0
  /** 是否显示右上同步 / 搜索 / 设置。写作页等由壳层整体隐藏一级导航时不会渲染。 */
  @Prop visible: boolean = true
  @Prop showBackButton: boolean = false
  @Prop leadingTitle: string = ''
  onBack: () => void = () => {}

  private iconOf(role: ActionRole): Resource {
    if (role === ActionRole.Sync) {
      return $r('app.media.ic_refresh')
    }
    return $r('app.media.ic_settings')
  }

  private labelOf(role: ActionRole): string {
    if (role === ActionRole.Sync) {
      return '同步'
    }
    if (role === ActionRole.Search) {
      return '搜索'
    }
    return '设置'
  }

  @Builder
  ActionButton(slot: ActionSlot) {
    Button({ type: ButtonType.Normal }) {
      Row({ space: 6 }) {
        if (slot.role === ActionRole.Search) {
          HanddrawnSearchIcon({ iconSize: 20, nativeColor: $r('sys.color.font_primary') })
        } else {
          Image(this.iconOf(slot.role))
            .width(20)
            .height(20)
            .fillColor($r('sys.color.font_primary'))
        }

        Text(this.labelOf(slot.role))
          .fontSize(14)
          .fontColor($r('sys.color.font_primary'))
      }
      .alignItems(VerticalAlign.Center)
    }
    .height(TOP_ACTION_HEIGHT_VP)
    .padding({ left: 12, right: 12 })
    .borderRadius(DesignTokens.radiusSm)
    .backgroundColor(Color.Transparent)
    .stateEffect(true)
    .accessibilityText(this.labelOf(slot.role))
    .onClick(() => {
      NavigationHeaderActionDispatcher.getInstance().dispatchAction(slot.role)
    })
  }

  build() {
    if (this.visible) {
      Row({ space: 4 }) {
        if (this.showBackButton) {
          Button({ type: ButtonType.Normal, stateEffect: true }) {
            SymbolGlyph($r('sys.symbol.chevron_left'))
              .fontSize(24)
              .fontColor([$r('sys.color.icon_primary')])
          }
          .width(TOP_ACTION_HEIGHT_VP)
          .height(TOP_ACTION_HEIGHT_VP)
          .backgroundColor(Color.Transparent)
          .accessibilityText('返回')
          .onClick(() => { this.onBack() })
        }
        if (this.leadingTitle.length > 0) {
          Text(this.leadingTitle)
            .fontSize(20)
            .fontColor($r('sys.color.font_primary'))
            .maxLines(1)
            .textOverflow({ overflow: TextOverflow.Ellipsis })
            .layoutWeight(1)
        } else {
          Blank()
        }
        ForEach(sortedHeaderTrailingActions(this.actionSlots), (slot: ActionSlot) => {
          this.ActionButton(slot)
        }, (slot: ActionSlot) => `${slot.role}`)
      }
      .width('100%')
      .height(WIDE_TOP_BAR_HEIGHT_VP + this.safeTopVp)
      .padding({
        left: 24,
        right: 24,
        top: this.safeTopVp
      })
      .justifyContent(FlexAlign.End)
      .alignItems(VerticalAlign.Center)
      .border({ width: { bottom: 0.5 }, color: $r('sys.color.comp_divider') })
    }
  }
}
