import { HanddrawnCanvas } from './HanddrawnCanvas'
import { HanddrawnFrame, HanddrawnTheme } from './HanddrawnTheme'

// A live icon plays its captured timeline once, on showing or enabling motion.
// Keep the real control and hit target outside this purely visual component.
@ComponentV2
export struct HanddrawnLiveIcon {
  @Param resourceId: string = ''
  @Param restFrame: HanddrawnFrame | null = null
  @Param animate: boolean = false
  @Param iconSize: number = 24

  @Local private frame: HanddrawnFrame | null = null
  private visible: boolean = false
  private generation: number = 0
  private timer: number = -1

  aboutToAppear(): void {
    this.visible = true
    this.restart()
  }

  aboutToDisappear(): void {
    this.visible = false
    this.cancel()
  }

  @Monitor('resourceId', 'restFrame', 'animate')
  onPlaybackChanged(): void {
    this.restart()
  }

  private cancel(): void {
    this.generation++
    if (this.timer !== -1) {
      clearTimeout(this.timer)
      this.timer = -1
    }
  }

  private restart(): void {
    this.cancel()
    const rest = this.restFrame
    if (!this.visible || !this.animate || rest === null || rest.durationMs <= 0) {
      this.frame = rest
      return
    }
    this.frame = null
    void this.advance(this.generation, Date.now(), 0, rest)
  }

  private async advance(generation: number, startedAt: number, elapsed: number,
    rest: HanddrawnFrame): Promise<void> {
    if (generation !== this.generation) {
      return
    }
    if (elapsed >= rest.durationMs) {
      this.frame = rest
      return
    }
    let next: HanddrawnFrame | null = null
    try {
      next = await HanddrawnTheme.instance().frame(this.resourceId, elapsed, false)
    } catch (_) {}
    if (generation !== this.generation) {
      return
    }
    if (next === null) {
      this.frame = rest
      return
    }
    this.frame = next
    this.timer = setTimeout(() => {
      this.timer = -1
      void this.advance(generation, startedAt, Date.now() - startedAt, rest)
    }, 33)
  }

  build() {
    HanddrawnCanvas({ frame: this.frame, iconSize: this.iconSize })
  }
}
