import { common } from '@kit.AbilityKit'
import { HanddrawnCanvas } from '../../../platform/handdrawn/HanddrawnCanvas'
import { HanddrawnFrame, HanddrawnResource, HanddrawnTheme } from '../../../platform/handdrawn/HanddrawnTheme'

@ComponentV2
export struct HanddrawnThemeSettings {
  @Local private theme: HanddrawnTheme = HanddrawnTheme.instance()
  @Local private frame: HanddrawnFrame | null = null
  @Local private selectedId: string = ''
  @Local private busy: boolean = false
  @Local private failed: boolean = false
  @Local private playing: boolean = false

  private request: number = 0
  private timer: number = -1
  private startedAt: number = 0
  private duration: number = 0
  private visible: boolean = false

  aboutToAppear(): void {
    this.visible = true
    void this.initialize()
  }

  aboutToDisappear(): void {
    this.visible = false
    this.stop(false)
  }

  private context(): common.UIAbilityContext {
    return this.getUIContext().getHostContext() as common.UIAbilityContext
  }

  private async initialize(): Promise<void> {
    await this.theme.initialize(this.context())
    if (this.visible) {
      this.refresh()
    }
  }

  private refresh(): void {
    this.stop(false)
    const resources = this.theme.selection?.resources ?? []
    if (!resources.some((item: HanddrawnResource) => item.id === this.selectedId)) {
      this.selectedId = resources.length > 0 ? resources[0].id : ''
    }
    this.frame = null
    if (this.selectedId.length > 0) {
      this.sample(-1)
    }
  }

  private sample(time: number): void {
    const request = this.request
    this.theme.frame(this.selectedId, time, true).then((frame: HanddrawnFrame | null) => {
      if (request === this.request && this.visible) {
        this.frame = frame
        if (this.playing) {
          this.timer = setTimeout(() => this.step(), 32)
        }
      }
    }).catch(() => {
      if (request === this.request) {
        this.stop(false)
      }
    })
  }

  private play(): void {
    const duration = this.frame?.durationMs ?? 0
    if (duration <= 0) {
      return
    }
    this.stop(false)
    this.duration = duration
    this.playing = true
    this.startedAt = Date.now()
    this.sample(0)
  }

  private step(): void {
    const elapsed = Date.now() - this.startedAt
    if (elapsed >= this.duration) {
      this.stop(true)
    } else {
      this.sample(elapsed)
    }
  }

  private stop(showFinal: boolean): void {
    this.request += 1
    if (this.timer >= 0) {
      clearTimeout(this.timer)
      this.timer = -1
    }
    this.playing = false
    if (showFinal && this.selectedId.length > 0) {
      this.sample(-1)
    }
  }

  private async change(operation: string, enabled: boolean = false): Promise<void> {
    if (this.busy) {
      return
    }
    this.busy = true
    this.failed = false
    this.stop(true)
    try {
      await this.theme.initialize(this.context())
      if (operation === 'import') {
        await this.theme.importFromPicker(this.context())
      } else if (operation === 'enable') {
        await this.theme.enable(enabled)
      } else if (operation === 'animate') {
        await this.theme.animate(enabled)
      } else {
        await this.theme.reset()
      }
    } catch (_) {
      this.failed = true
    } finally {
      this.busy = false
      if (this.visible) {
        this.refresh()
      }
    }
  }

  private options(): SelectOption[] {
    return (this.theme.selection?.resources ?? []).map((resource: HanddrawnResource): SelectOption => {
      return { value: resource.id }
    })
  }

  private selected(): number {
    const resources = this.theme.selection?.resources ?? []
    return resources.findIndex((resource: HanddrawnResource) => resource.id === this.selectedId)
  }

  build() {
    Column({ space: 10 }) {
      Row({ space: 12 }) {
        Text(this.theme.selection?.name ?? $r('app.string.handdrawn_theme'))
          .layoutWeight(1)
          .maxLines(2)
          .textOverflow({ overflow: TextOverflow.Ellipsis })
        Button(this.theme.selection?.name ? $r('app.string.handdrawn_replace') : $r('app.string.handdrawn_import'))
          .enabled(!this.busy)
          .onClick(() => { void this.change('import') })
      }
      .width('100%')

      if (this.theme.selection?.name) {
        Row({ space: 12 }) {
          Text($r('app.string.handdrawn_enable')).layoutWeight(1)
          Toggle({ type: ToggleType.Switch, isOn: this.theme.selection?.enabled ?? false })
            .enabled(!this.busy)
            .onChange((enabled: boolean) => { void this.change('enable', enabled) })
        }
        .width('100%')

        Row({ space: 12 }) {
          Text($r('app.string.handdrawn_animate')).layoutWeight(1)
          Toggle({ type: ToggleType.Switch, isOn: this.theme.selection?.animationsEnabled ?? false })
            .enabled(!this.busy && (this.theme.selection?.enabled ?? false))
            .onChange((enabled: boolean) => { void this.change('animate', enabled) })
        }
        .width('100%')

        Row({ space: 12 }) {
          Select(this.options())
            .selected(this.selected())
            .value(this.selectedId)
            .layoutWeight(1)
            .onSelect((index: number) => {
              const resource = this.theme.selection?.resources[index]
              if (resource !== undefined) {
                this.selectedId = resource.id
                this.frame = null
                this.stop(true)
              }
            })
          HanddrawnCanvas({ frame: this.frame, iconSize: 64 })
        }
        .width('100%')

        Row({ space: 8 }) {
          if (this.playing) {
            Button($r('app.string.handdrawn_stop'))
              .onClick(() => { this.stop(true) })
          } else {
            Button($r('app.string.handdrawn_play'))
              .enabled((this.frame?.durationMs ?? 0) > 0 && !this.busy)
              .onClick(() => { this.play() })
          }
          Button($r('app.string.handdrawn_reset'))
            .enabled(!this.busy)
            .onClick(() => { void this.change('reset') })
        }
        .width('100%')
      }
      if (this.failed) {
        Text($r('app.string.handdrawn_error'))
          .fontColor($r('sys.color.font_secondary'))
      }
    }
    .alignItems(HorizontalAlign.Start)
    .width('100%')
    .padding({ left: 4, right: 4, top: 8, bottom: 8 })
  }
}
