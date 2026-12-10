// WidePaneDivider — 宽屏写作工作台的可拖动面板分隔条（Issue #972）。
//
// 左右各一条真实分隔条：
//   - 左条只改变 chapterNavWidthVp；
//   - 右条只改变 toolPaneWidthVp。
// 拖动用 PanGesture 累计位移 + 起手宽度计算目标值，不每帧叠加增量。
// 宽度上下限由 WritingScreen 传入（现有 CHAPTER_NAV_* / TOOL_PANE_* 常量），
// 松开后 WritingScreen 仍会跑原有 reconcilePaneSpace。
//
// 面板折叠后本组件变成贴边 handle：左栏折叠仍可从最左边重新拉开，
// 右栏折叠仍保留这条 handle 与最右常驻工具轨。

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

  build() {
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
    .gesture(
      PanGesture()
        .onActionStart(() => {
          this.dragStartWidthVp = this.widthVp
        })
        .onActionUpdate((event: GestureEvent) => {
          if (this.collapsed) {
            return
          }
          // 左条向右拖变宽；右条向左拖变宽。event.offsetX 是相对起手点的累计位移。
          const delta: number = this.side === 'left' ? event.offsetX : -event.offsetX
          const target: number = this.dragStartWidthVp + delta
          const clamped: number = Math.max(this.minWidthVp, Math.min(this.maxWidthVp, target))
          this.onResize(clamped)
        })
    )
  }
}
