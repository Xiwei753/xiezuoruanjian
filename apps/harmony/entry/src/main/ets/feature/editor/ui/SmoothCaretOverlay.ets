// SmoothCaretOverlay — 写作区平滑光标视觉层（Issue #1056）。
//
// 边界：
// - 只渲染一条细长光标矩形，输入是原生 RichEditor 已量好的相对几何（vp）；
// - 逐帧插值；中途收到新目标时，从最后画出的位置续接；
// - 视觉层不参与排版、选区、输入法与任何编辑事务，也不写 Core / 不触发保存；
// - 首次展示、切章、失焦重获焦点、滚动/全文替换由上层递增 jumpToken 要求直接定位，
//   普通点击、逐字输入、删除与方向键移动按 durationMs 平滑过渡。

import { FrameCallback } from '@kit.ArkUI'
import { CaretMotion, CaretPoint } from '../render/CaretMotion'

export interface SmoothCaretVisual {
  visible: boolean
  x: number
  y: number
  width: number
  height: number
  // 递增信号：与上次不同表示本次目标直接定位，不做跨屏插值。
  jumpToken: number
}

const DEFAULT_CARET_WIDTH_VP: number = 2
const MIN_CARET_HEIGHT_VP: number = 1
class CaretMotionFrame extends FrameCallback {
  action: ((timeMs: number) => void) | null = null

  onFrame(timeInNano: number): void {
    const action = this.action
    if (action !== null) {
      action(timeInNano / 1000000)
    }
  }
}

@Component
export struct SmoothCaretOverlay {
  @Prop @Watch('onVisualChanged') visual: SmoothCaretVisual = {
    visible: false,
    x: 0,
    y: 0,
    width: DEFAULT_CARET_WIDTH_VP,
    height: 0,
    jumpToken: 0
  }
  @Prop @Watch('onVisualChanged') durationMs: number = 0
  color: ResourceColor = $r('sys.color.ohos_id_color_text_primary')

  @State private renderVisible: boolean = false
  @State private renderX: number = 0
  @State private renderY: number = 0
  @State private renderWidth: number = DEFAULT_CARET_WIDTH_VP
  @State private renderHeight: number = 0

  // 已消费的直接定位信号；只有它变化时才不做插值。
  private appliedJumpToken: number = 0
  private motion: CaretMotion = new CaretMotion()
  private frame: CaretMotionFrame = new CaretMotionFrame()
  private framePosted: boolean = false

  aboutToAppear(): void {
    this.frame.action = (timeMs: number): void => {
      this.framePosted = false
      if (this.renderVisible && this.motion.active) {
        this.paintPosition(this.motion.sample(timeMs))
        this.postMotionFrame()
      }
    }
    this.onVisualChanged()
  }

  aboutToDisappear(): void {
    this.frame.action = null
    this.frame = new CaretMotionFrame()
    this.framePosted = false
    this.renderVisible = false
  }

  private paintPosition(point: CaretPoint): void {
    this.renderX = point.x
    this.renderY = point.y
  }

  private postMotionFrame(): void {
    if (!this.framePosted && this.motion.active && this.frame.action !== null) {
      this.framePosted = true
      this.getUIContext().postFrameCallback(this.frame)
    }
  }

  private onVisualChanged(): void {
    const target: SmoothCaretVisual = this.visual
    const jump: boolean = target.jumpToken !== this.appliedJumpToken
    this.appliedJumpToken = target.jumpToken
    if (!target.visible) {
      this.motion.snap(this.renderX, this.renderY)
      this.renderVisible = false
      return
    }
    const duration: number = Math.max(0, Math.round(this.durationMs))
    this.renderWidth = target.width > 0 ? target.width : DEFAULT_CARET_WIDTH_VP
    this.renderHeight = target.height > 0 ? target.height : MIN_CARET_HEIGHT_VP
    if (!this.renderVisible || jump || duration === 0) {
      this.paintPosition(this.motion.snap(target.x, target.y))
      this.renderVisible = true
      return
    }
    this.motion.retarget(target.x, target.y, duration)
    this.postMotionFrame()
  }

  build() {
    Stack() {
      if (this.renderVisible && this.renderHeight > 0) {
        Row()
          .width(this.renderWidth)
          .height(this.renderHeight)
          .position({ x: 0, y: 0 })
          .translate({ x: this.renderX, y: this.renderY })
          .backgroundColor(this.color)
          .borderRadius(Math.min(this.renderWidth, 2) / 2)
      }
    }
    .width('100%')
    .height('100%')
    // 裁切在正文可视区域内：光标滚出视口时视觉层不能停留在旧屏幕位置。
    .clip(true)
    .hitTestBehavior(HitTestMode.Transparent)
  }
}
