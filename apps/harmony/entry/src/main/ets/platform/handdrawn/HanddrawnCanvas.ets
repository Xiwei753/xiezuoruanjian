import { HarmonyThemeAdapter, ThemeConfig, ThemeObserver, ThemeObserverImpl } from '../../ui/theme/HarmonyThemeAdapter'
import { HanddrawnFrame } from './HanddrawnTheme'

// Filled circles and positively wound trapezoids intentionally share one fill
// operation, including when the stroke uses a translucent fixed color.
@ComponentV2
export struct HanddrawnCanvas {
  @Param frame: HanddrawnFrame | null = null
  @Param iconSize: number = 24

  private settings: RenderingContextSettings = new RenderingContextSettings(true)
  private context: CanvasRenderingContext2D = new CanvasRenderingContext2D(this.settings)
  private theme: ThemeConfig = HarmonyThemeAdapter.getInstance().getCurrentTheme()
  private themeObserver: ThemeObserver | null = null
  private ready: boolean = false

  aboutToAppear(): void {
    const adapter = HarmonyThemeAdapter.getInstance()
    this.theme = adapter.getCurrentTheme()
    this.themeObserver = new ThemeObserverImpl((value: ThemeConfig) => {
      this.theme = value
      this.draw()
    })
    adapter.addObserver(this.themeObserver)
  }

  aboutToDisappear(): void {
    this.ready = false
    if (this.themeObserver !== null) {
      HarmonyThemeAdapter.getInstance().removeObserver(this.themeObserver)
      this.themeObserver = null
    }
  }

  @Monitor('frame', 'size')
  onInkChanged(): void {
    this.draw()
  }

  private draw(): void {
    if (!this.ready) {
      return
    }
    const ctx = this.context
    ctx.clearRect(0, 0, this.iconSize, this.iconSize)
    const frame = this.frame
    if (frame === null) {
      return
    }
    const scale = Math.min(this.iconSize / frame.width, this.iconSize / frame.height)
    const rgba = frame.color.rgba
    ctx.save()
    ctx.translate((this.iconSize - frame.width * scale) / 2, (this.iconSize - frame.height * scale) / 2)
    ctx.scale(scale, scale)
    if (frame.color.role === 'fixed' && rgba !== undefined) {
      ctx.fillStyle = `rgba(${rgba[0]},${rgba[1]},${rgba[2]},${rgba[3] / 255})`
    } else {
      ctx.fillStyle = frame.color.role === 'accent' ? this.theme.colors.primary : this.theme.colors.onSurface
    }
    ctx.beginPath()
    for (const stroke of frame.strokes) {
      let previous: number[] | null = null
      for (const point of stroke.points) {
        const x = point[0]
        const y = point[1]
        const radius = point[2]
        ctx.moveTo(x + radius, y)
        ctx.arc(x, y, radius, 0, 2 * Math.PI)
        ctx.closePath()
        if (previous !== null) {
          this.segment(previous, point)
        }
        previous = point
      }
    }
    ctx.fill()
    ctx.restore()
  }

  private segment(previous: number[], current: number[]): void {
    const dx = current[0] - previous[0]
    const dy = current[1] - previous[1]
    const length = Math.sqrt(dx * dx + dy * dy)
    if (length === 0) {
      return
    }
    const nx = dy / length
    const ny = -dx / length
    const r0 = previous[2]
    const r1 = current[2]
    const ctx = this.context
    ctx.moveTo(previous[0] + nx * r0, previous[1] + ny * r0)
    ctx.lineTo(current[0] + nx * r1, current[1] + ny * r1)
    ctx.lineTo(current[0] - nx * r1, current[1] - ny * r1)
    ctx.lineTo(previous[0] - nx * r0, previous[1] - ny * r0)
    ctx.closePath()
  }

  build() {
    Canvas(this.context)
      .width(this.iconSize)
      .height(this.iconSize)
      .hitTestBehavior(HitTestMode.None)
      .accessibilityLevel('no')
      .onReady(() => {
        this.ready = true
        this.draw()
      })
  }
}
