import { common } from '@kit.AbilityKit'
import { fileIo, picker } from '@kit.CoreFileKit'
import { NativeCoreModule } from '../../corebridge/native/NativeCoreModule'

const MAX_PACK_BYTES: number = 8 * 1024 * 1024

export interface HanddrawnResource {
  id: string
  kind: string
  animated: boolean
  durationMs: number
}

export interface HanddrawnState {
  enabled: boolean
  animationsEnabled: boolean
  name: string | null
  resources: HanddrawnResource[]
}

interface HanddrawnColor {
  role: string
  rgba?: number[]
}

interface HanddrawnStroke {
  points: number[][]
}

export interface HanddrawnFrame {
  width: number
  height: number
  durationMs: number
  color: HanddrawnColor
  strokes: HanddrawnStroke[]
}

interface StateReply {
  success: boolean
  data: HanddrawnState
}

interface FrameReply {
  success: boolean
  data: HanddrawnFrame | null
}

// The install is device-local. All mutations and time sampling pass through
// the Rust store; ArkUI reads the last static icon frames without disk I/O.
@ObservedV2
export class HanddrawnTheme {
  private static readonly shared: HanddrawnTheme = new HanddrawnTheme()
  @Trace selection: HanddrawnState | null = null
  @Trace search: HanddrawnFrame | null = null
  @Trace add: HanddrawnFrame | null = null

  private root: string = ''
  private ready: Promise<void> | null = null
  private sequence: number = 0
  private publication: number = 0

  static instance(): HanddrawnTheme {
    return HanddrawnTheme.shared
  }

  initialize(context: common.UIAbilityContext): Promise<void> {
    if (this.ready === null) {
      this.root = context.filesDir
      this.ready = this.load()
    }
    return this.ready
  }

  private async load(): Promise<void> {
    try {
      const native = new NativeCoreModule().getNativeModule()
      await this.publish(await native.nativeHanddrawnThemeState(this.root))
    } catch (_) {
      // Startup and icon fallback do not depend on optional art resources.
    }
  }

  private parseSelection(response: string): HanddrawnState {
    const reply = JSON.parse(response) as StateReply
    if (!reply.success) {
      throw new Error('Handdrawn resource change was rejected')
    }
    return reply.data
  }

  private async publish(response: string): Promise<void> {
    const selection = this.parseSelection(response)
    const publication = ++this.publication
    this.selection = selection
    if (!selection.enabled) {
      this.search = null
      this.add = null
      return
    }
    // The pack is already persisted at this point. Rendering can fail independently
    // and should then fall back without misreporting the install itself.
    let search: HanddrawnFrame | null = null
    let add: HanddrawnFrame | null = null
    try {
      search = await this.frame('icon.search', -1, false)
      add = await this.frame('icon.add', -1, false)
    } catch (_) {}
    if (publication === this.publication) {
      this.search = search
      this.add = add
    }
  }

  async importFromPicker(context: common.UIAbilityContext): Promise<void> {
    await this.initialize(context)
    const options = new picker.DocumentSelectOptions()
    options.fileSuffixFilters = ['Sujian handdrawn (.sjart)|.sjart']
    options.maxSelectNumber = 1
    const paths = await new picker.DocumentViewPicker(context).select(options)
    if (paths.length === 0) {
      return
    }

    this.sequence += 1
    const candidate = `${context.cacheDir}/handdrawn-${Date.now()}-${this.sequence}.sjart`
    try {
      const source = await fileIo.open(paths[0], fileIo.OpenMode.READ_ONLY)
      try {
        const stat = await fileIo.stat(source.fd)
        if (stat.size > MAX_PACK_BYTES) {
          throw new Error('Handdrawn package is too large')
        }
        await fileIo.copyFile(source.fd, candidate)
      } finally {
        await fileIo.close(source)
      }
      const native = new NativeCoreModule().getNativeModule()
      await this.publish(await native.nativeHanddrawnThemeImport(this.root, candidate))
    } finally {
      // Cancellation or a failed copy/parse never alters the installed package.
      try { await fileIo.unlink(candidate) } catch (_) {}
    }
  }

  async enable(enabled: boolean): Promise<void> {
    const native = new NativeCoreModule().getNativeModule()
    await this.publish(await native.nativeHanddrawnThemeEnable(this.root, enabled))
  }

  async animate(enabled: boolean): Promise<void> {
    const native = new NativeCoreModule().getNativeModule()
    this.selection = this.parseSelection(await native.nativeHanddrawnThemeAnimation(this.root, enabled))
  }

  async reset(): Promise<void> {
    const native = new NativeCoreModule().getNativeModule()
    await this.publish(await native.nativeHanddrawnThemeReset(this.root))
  }

  async frame(id: string, timeMs: number, preview: boolean): Promise<HanddrawnFrame | null> {
    const native = new NativeCoreModule().getNativeModule()
    const raw = await native.nativeHanddrawnThemeFrame(this.root, id, timeMs, preview)
    const reply = JSON.parse(raw) as FrameReply
    return reply.success ? reply.data : null
  }
}
