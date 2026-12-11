// 左侧分隔条只保留收展按钮；右侧工具面板展开时仍可拖动调宽。

import { DesignTokens } from '../../../../ui/theme/DesignTokens'

// 分隔线保持 1vp；布局留出真实的 24vp 命中带，避免可见按钮溢出父节点后点不到。
export const PANE_HANDLE_WIDTH_VP: number = 24
const PANE_HANDLE_VISUAL_WIDTH_VP: number = 14
const PANE_HANDLE_HEIGHT_VP: number = 48

@ComponentV2
export struct WidePaneDivider {
  /** 'left' | 'right' */
  @Param side: string = 'left'
  @Param collapsed: boolean = false
  /** 当前面板宽度（vp），拖动起手时作为基准。 */
  @Param widthVp: number = 0
  @Param minWidthVp: number = 0
  @Param maxWidthVp: number = 0
  @Param onResize: (widthVp: number) => void = () => {}
  @Param onCollapse: () => void = () => {}
  @Param onExpand: () => void = () => {}

  private dragStartWidthVp: number = 0

  private handleGlyph(): string {
    if (this.collapsed) {
      return this.side === 'left' ? '›' : '‹'
    }
    return this.side === 'left' ? '‹' : '›'
  }

  private triggerHandle(): void {
    if (this.collapsed) {
      this.onExpand()
    } else {
      this.onCollapse()
    }
  }

  @Builder
  DividerContent() {
    Stack({ alignContent: Alignment.Center }) {
      Column()
        .width(1)
        .height('100%')
        .backgroundColor($r('sys.color.comp_divider'))

      // 箭头随分隔线居中；视觉胶囊比实际按钮窄。
      Button({ type: ButtonType.Normal, stateEffect: true }) {
        Column() {
          Text(this.handleGlyph())
            .fontSize(14)
            .fontColor($r('sys.color.icon_secondary'))
        }
        .width(PANE_HANDLE_VISUAL_WIDTH_VP)
        .height(PANE_HANDLE_HEIGHT_VP)
        .borderRadius(DesignTokens.radiusPill)
        .backgroundColor($r('sys.color.background_secondary'))
        .justifyContent(FlexAlign.Center)
        .alignItems(HorizontalAlign.Center)
      }
      .width(PANE_HANDLE_WIDTH_VP)
      .height(PANE_HANDLE_HEIGHT_VP)
      .backgroundColor(Color.Transparent)
      .accessibilityText(this.side === 'left'
        ? (this.collapsed ? '展开章节目录' : '收起章节目录')
        : (this.collapsed ? '展开工具面板' : '收起工具面板'))
      .onClick(() => { this.triggerHandle() })
    }
    .width(PANE_HANDLE_WIDTH_VP)
    .height('100%')
  }

  build() {
    if (this.side === 'right' && !this.collapsed) {
      Stack() {
        this.DividerContent()
      }
      .width(PANE_HANDLE_WIDTH_VP)
      .height('100%')
      .gesture(
        PanGesture({ direction: PanDirection.Horizontal })
          .onActionStart(() => {
            this.dragStartWidthVp = this.widthVp
          })
          .onActionUpdate((event: GestureEvent) => {
            const target: number = this.dragStartWidthVp - event.offsetX
            const clamped: number = Math.max(this.minWidthVp, Math.min(this.maxWidthVp, target))
            this.onResize(clamped)
          })
      )
    } else {
      this.DividerContent()
    }
  }
}
