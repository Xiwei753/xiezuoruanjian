// AnimatedStatsNumber — 统计页整数数字的增减过渡。
//
// 首次显示直接使用目标值；后续刷新拿到新快照时，从当前显示值缓动到新值。
// 只做展示层动画，不参与 Core 统计口径或任何业务计算。

import { formatInt } from './StatsFormat'

const STATS_NUMBER_ANIMATION_DURATION_MS: number = 460
const STATS_NUMBER_ANIMATION_FRAME_MS: number = 16

@Component
export struct AnimatedStatsNumber {
  @Prop @Watch('onTargetValueChanged') value: number = 0
  @Prop fontSize: number = 32
  @Prop fontWeight: FontWeight = FontWeight.Bold
  @Prop textColor: ResourceColor = $r('sys.color.font_primary')
  @Prop suffix: string = ''
  @State displayed: number = 0

  private fromValue: number = 0
  private toValue: number = 0
  private animationStartedAt: number = 0
  private animationTimerId: number = -1
  private initialized: boolean = false

  aboutToAppear(): void {
    this.initialized = true
    this.fromValue = this.value
    this.toValue = this.value
    this.displayed = this.value
  }

  aboutToDisappear(): void {
    this.stopAnimation()
  }

  private stopAnimation(): void {
    if (this.animationTimerId !== -1) {
      clearInterval(this.animationTimerId)
      this.animationTimerId = -1
    }
  }

  private onTargetValueChanged(): void {
    if (!this.initialized || this.value === this.toValue) {
      return
    }
    this.stopAnimation()
    this.fromValue = this.displayed
    this.toValue = this.value
    if (this.fromValue === this.toValue) {
      this.displayed = this.toValue
      return
    }
    this.animationStartedAt = Date.now()
    this.animationTimerId = setInterval((): void => {
      this.tickAnimation()
    }, STATS_NUMBER_ANIMATION_FRAME_MS)
  }

  private tickAnimation(): void {
    const elapsed: number = Date.now() - this.animationStartedAt
    const progress: number = Math.min(elapsed / STATS_NUMBER_ANIMATION_DURATION_MS, 1)
    const eased: number = 1 - (1 - progress) * (1 - progress) * (1 - progress)
    this.displayed = Math.round(this.fromValue + (this.toValue - this.fromValue) * eased)
    if (progress >= 1) {
      this.displayed = this.toValue
      this.stopAnimation()
    }
  }

  build() {
    Text(this.suffix.length > 0 ? `${formatInt(this.displayed)}${this.suffix}` : formatInt(this.displayed))
      .fontSize(this.fontSize)
      .fontWeight(this.fontWeight)
      .fontColor(this.textColor)
      .maxLines(1)
      .textOverflow({ overflow: TextOverflow.Ellipsis })
  }
}
