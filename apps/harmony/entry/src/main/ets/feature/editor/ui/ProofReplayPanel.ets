// ProofReplayPanel — 手写证明回放（Issue #1008）。
// 只渲染 Core 返回的正文、选区、来源与校验结果，不在 ArkTS 侧推演编辑规则。
// 时间轴按章节内事件位置（0..N）定位，播放间隔由事件真实时间差和倍速计算。

import { FrameCallback, PathShape } from '@kit.ArkUI'
import { getHandwritingRanges, GlyphRange, handwritingClipAtProgress } from '../render/HandwritingReveal'
import { WritingWorkflowCoordinator } from '../session/WritingWorkflowCoordinator'
import { ProofDeviceBranch, proofSourceDeviceName, proofFrameMetadata } from './ProofReplayDisplay'

interface ProofInkEdit {
  erase: boolean
  utf16Offset: number
  text: string
}

class ProofInkFrameCallback extends FrameCallback {
  action: (() => void) | null = null

  onIdle(_timeLeftInNano: number): void {
    const action = this.action
    if (action !== null) {
      action()
    }
  }
}

interface ProofReplayFrame {
  noProofRecords?: boolean
  chapterId?: string
  deviceId?: string
  eventDeviceId?: string
  timelineDiscontinuity?: boolean
  inkEdit?: ProofInkEdit
  historyComplete?: boolean
  deviceAliases?: Record<string, string>
  eventId?: string
  position?: number
  totalEvents?: number
  timestampMs?: number
  nextTimestampMs?: number
  text?: string
  source?: string
  valid?: boolean
  errors?: string[]
  branches?: ProofDeviceBranch[]
}

@Component
export struct ProofReplayPanel {
  chapterId: string = ''
  coordinator: WritingWorkflowCoordinator | null = null

  @State private text: string = ''
  @StorageProp('bodyEditorFontFamily') @Watch('clearReplayInk') private inkFamily: string = ''
  @State private inkPreviewText: string | undefined = undefined
  @State private inkClip: PathShape | undefined = undefined
  private inkController: TextController = new TextController()
  private inkFrame: ProofInkFrameCallback = new ProofInkFrameCallback()
  private inkRanges: GlyphRange[] = []
  private inkFramePosted: boolean = false
  private inkErase: boolean = false
  private inkWidth: number = 0
  private inkHeight: number = 0
  private inkStarted: number = 0
  private inkDuration: number = 0
  @State private deviceId: string = ''
  @State private incomplete: boolean = false
  @State private discontinuity: boolean = false
  @State private eventPosition: number = 0
  @State private requestedPosition: number = 0
  @State private totalEvents: number = 0
  @State private timestampMs: number = 0
  @State private nextTimestampMs: number = 0
  @State private frameMetadata: string = ''
  @State private valid: boolean = false
  @State private errors: string = ''
  @State private playing: boolean = false
  @State private speed: number = 1
  @State private exportJson: string = ''
  @State private noProofRecords: boolean = false
  private timerId: number = -1
  private requestVersion: number = 0
  private playbackVersion: number = 0

  aboutToAppear(): void {
    this.inkFrame.action = (): void => this.drawReplayInk()
    void this.loadFrame(-1)
  }

  aboutToDisappear(): void {
    this.stopPlayback()
    this.requestVersion++
    this.inkFrame.action = null
    this.inkFramePosted = false
  }

  private stopPlayback(): void {
    this.playbackVersion++
    if (this.playing) {
      this.requestedPosition = this.eventPosition
    }
    this.playing = false
    this.clearReplayInk()
    if (this.timerId >= 0) {
      clearTimeout(this.timerId)
      this.timerId = -1
    }
  }

  private requestFrame(targetIndex: number, autoAdvance: boolean): string {
    if (targetIndex < 0) {
      return JSON.stringify({ chapterId: this.chapterId })
    }
    return JSON.stringify({
      chapterId: this.chapterId,
      targetIndex: targetIndex,
      autoAdvance: autoAdvance
    })
  }

  private async loadFrame(targetIndex: number, animate: boolean = false, playbackVersion: number = -1): Promise<void> {
    this.clearReplayInk()
    if (this.chapterId.length === 0 || this.coordinator === null) {
      return
    }
    const requestVersion = ++this.requestVersion
    if (targetIndex >= 0) {
      this.requestedPosition = targetIndex
    }
    const envelope = await this.coordinator.replayChapterProof(this.requestFrame(targetIndex, animate))
    if (requestVersion !== this.requestVersion ||
        (playbackVersion >= 0 && playbackVersion !== this.playbackVersion)) {
      return
    }
    if (!envelope.success || envelope.data === undefined || envelope.data === null) {
      this.requestedPosition = this.eventPosition
      this.noProofRecords = false
      this.errors = envelope.userMessage !== undefined ? envelope.userMessage : '无法读取回放数据'
      // 失败时位置不前进，暂停播放，避免定时器重复请求同一帧。
      this.stopPlayback()
      return
    }
    const frame = envelope.data as ProofReplayFrame
    this.noProofRecords = frame.noProofRecords === true
    if (this.noProofRecords) {
      this.stopPlayback()
      this.text = ''
      this.deviceId = ''
      this.incomplete = false
      this.discontinuity = false
      this.eventPosition = 0
      this.requestedPosition = 0
      this.totalEvents = 0
      this.timestampMs = 0
      this.nextTimestampMs = 0
      this.frameMetadata = ''
      this.valid = false
      this.errors = ''
      this.exportJson = ''
      return
    }
    const after = frame.text ?? ''
    const edit = frame.inkEdit
    let ranges: GlyphRange[] = []
    let preview = after
    if (animate && this.playing && this.valid && frame.valid === true && frame.timelineDiscontinuity !== true &&
        frame.position === this.eventPosition + 1 && edit !== undefined && this.inkFamily.length > 0) {
      preview = edit.erase ? this.text : after
      const start = edit.utf16Offset
      const end = start + edit.text.length
      if (preview.substring(start, end) === edit.text &&
          preview.substring(0, start) + preview.substring(end) === (edit.erase ? after : this.text)) {
        const font = this.inkFamily
        const requestedAt = Date.now()
        try {
          ranges = await getHandwritingRanges(font, { start: start, text: edit.text })
          if (font !== this.inkFamily || !this.playing || Date.now() - requestedAt > 120) {
            ranges = []
          }
        } catch (_) {
          // Font playback is optional; the verified proof frame is still usable.
        }
      }
    }
    if (requestVersion !== this.requestVersion ||
        (playbackVersion >= 0 && playbackVersion !== this.playbackVersion)) {
      return
    }
    this.text = after
    this.deviceId = frame.deviceId ?? ''
    this.incomplete = frame.historyComplete === false
    this.discontinuity = frame.timelineDiscontinuity === true
    this.eventPosition = frame.position !== undefined ? frame.position : 0
    this.requestedPosition = this.eventPosition
    this.totalEvents = frame.totalEvents !== undefined ? frame.totalEvents : 0
    this.timestampMs = frame.timestampMs !== undefined ? frame.timestampMs : 0
    this.nextTimestampMs = frame.nextTimestampMs !== undefined ? frame.nextTimestampMs : 0
    const deviceName = proofSourceDeviceName(frame.eventDeviceId ?? '', frame.branches ?? [], frame.deviceAliases)
    this.frameMetadata = proofFrameMetadata(frame.eventId ?? '', frame.source ?? '', this.timestampMs, deviceName)
    this.valid = frame.valid === true
    this.errors = frame.errors !== undefined ? frame.errors.join('\n') : ''
    if (ranges.length > 0 && edit !== undefined) {
      this.inkPreviewText = preview
      this.inkRanges = ranges
      this.inkErase = edit.erase
      this.inkDuration = Math.max(16, Math.min(this.playbackDelay(), Math.round(190 / this.speed)))
      this.scheduleInkFrame()
    }
  }

  private clearReplayInk(): void {
    this.inkRanges = []
    this.inkStarted = 0
    this.inkClip = undefined
    this.inkPreviewText = undefined
  }

  private scheduleInkFrame(): void {
    if (!this.inkFramePosted) {
      try {
        this.getUIContext().postFrameCallback(this.inkFrame)
        this.inkFramePosted = true
      } catch (_) {
        this.clearReplayInk()
      }
    }
  }

  private drawReplayInk(): void {
    this.inkFramePosted = false
    if (this.inkRanges.length === 0) {
      return
    }
    const now = Date.now()
    if (this.inkStarted === 0) {
      this.inkStarted = now
    }
    const fraction = Math.max(0, (now - this.inkStarted) / this.inkDuration)
    if (fraction >= 1) {
      this.clearReplayInk()
      return
    }
    try {
      const context = this.getUIContext()
      const layout = this.inkController.getLayoutManager()
      this.inkClip = layout === undefined ? undefined : handwritingClipAtProgress(layout, this.inkRanges,
        this.inkFamily, context.vp2px(this.inkWidth), context.vp2px(this.inkHeight),
        this.inkErase ? 1 - fraction : fraction)
      this.scheduleInkFrame()
    } catch (_) {
      this.clearReplayInk()
    }
  }

  private playbackDelay(): number {
    const delta = this.nextTimestampMs > this.timestampMs ? this.nextTimestampMs - this.timestampMs : 260
    const target = delta / Math.max(1, this.speed)
    return Math.max(16, Math.min(2000, Math.round(target)))
  }

  private playbackStepCount(): number {
    const delta = this.nextTimestampMs > this.timestampMs ? this.nextTimestampMs - this.timestampMs : 260
    const target = delta / Math.max(1, this.speed)
    return Math.max(1, Math.round(this.playbackDelay() / Math.max(0.001, target)))
  }

  private scheduleNext(playbackVersion: number): void {
    if (playbackVersion !== this.playbackVersion || !this.playing || this.timerId >= 0) {
      return
    }
    if (this.eventPosition >= this.totalEvents) {
      // The last visual transition may still be running.
      this.playing = false
      return
    }
    const delay = this.playbackDelay()
    const steps = this.playbackStepCount()
    this.timerId = setTimeout((): void => {
      if (playbackVersion !== this.playbackVersion) {
        return
      }
      this.timerId = -1
      void this.loadFrame(this.eventPosition + steps, true, playbackVersion).then((): void => {
        this.scheduleNext(playbackVersion)
      })
    }, delay)
  }

  private async startPlayback(): Promise<void> {
    if (this.totalEvents <= 0) {
      return
    }
    this.playing = true
    const playbackVersion = ++this.playbackVersion
    // 打开时展示最近正文；在末尾点击播放时先回到第一条事件之前。
    if (this.eventPosition >= this.totalEvents) {
      const rewind = this.loadFrame(0, false, playbackVersion)
      const requestVersion = this.requestVersion
      await rewind
      if (requestVersion !== this.requestVersion || playbackVersion !== this.playbackVersion) {
        return
      }
    }
    this.scheduleNext(playbackVersion)
  }

  private isPlaybackActive(): boolean {
    return this.playing || this.inkPreviewText !== undefined
  }

  private togglePlayback(): void {
    if (this.isPlaybackActive()) {
      this.stopPlayback()
    } else {
      void this.startPlayback()
    }
  }

  private selectSpeed(speed: number): void {
    this.speed = Math.max(1, Math.min(32, Math.round(speed)))
  }

  private async exportPackage(): Promise<void> {
    if (this.coordinator === null || this.totalEvents <= 0) {
      return
    }
    const envelope = await this.coordinator.exportChapterProof(this.chapterId, this.deviceId)
    if (!envelope.success || envelope.data === undefined || envelope.data === null) {
      this.errors = envelope.userMessage !== undefined ? envelope.userMessage : '导出失败'
      return
    }
    this.exportJson = JSON.stringify(envelope.data, null, 2)
  }

  @Builder
  private ReplayContent() {
    Column({ space: 10 }) {
      Row({ space: 8 }) {
        Button(this.isPlaybackActive() ? '暂停' : '播放')
          .enabled(this.totalEvents > 0)
          .onClick(() => this.togglePlayback())
        Button('上一步')
          .enabled(this.requestedPosition > 0)
          .onClick(() => {
            this.stopPlayback()
            void this.loadFrame(Math.max(0, this.requestedPosition - 1))
          })
        Button('下一步')
          .enabled(this.requestedPosition < this.totalEvents)
          .onClick(() => {
            this.stopPlayback()
            void this.loadFrame(Math.min(this.totalEvents, this.requestedPosition + 1))
          })
        Blank()
        Text(`事件 ${this.eventPosition} / ${this.totalEvents}`)
          .fontSize(12)
      }
      .width('100%')

      Row({ space: 6 }) {
        Text('倍速').fontSize(12)
        Slider({
          value: this.speed,
          min: 1,
          max: 32,
          step: 1,
          style: SliderStyle.OutSet
        })
          .layoutWeight(1)
          .onChange((value: number) => {
            this.selectSpeed(value)
          })
        Text(`${this.speed}x`).fontSize(12).fontColor($r('sys.color.ohos_id_color_primary'))
      }
      .width('100%')

      Slider({
        value: this.eventPosition,
        min: 0,
        max: this.totalEvents > 0 ? this.totalEvents : 1,
        step: 1,
        style: SliderStyle.OutSet
      })
        .width('100%')
        .enabled(this.totalEvents > 0)
        .onChange((value: number) => {
          this.stopPlayback()
          void this.loadFrame(Math.round(value))
        })

      Text(this.frameMetadata)
        .fontSize(12)
        .width('100%')

      Scroll() {
        Text(this.inkPreviewText ?? this.text, { controller: this.inkController })
          .fontSize(15)
          .fontFamily(this.inkFamily.length > 0 ? this.inkFamily : 'HarmonyOS Sans')
          .width('100%')
          .clipShape(this.inkClip)
          .onAreaChange((_old: Area, value: Area): void => {
            this.inkWidth = Number(value.width)
            this.inkHeight = Number(value.height)
          })
      }
      .layoutWeight(1)
      .width('100%')

      Row({ space: 8 }) {
        Text(!this.valid ? '本步记录校验未通过' : this.incomplete ? '部分历史未能连续回放' : '本步记录校验通过')
          .fontSize(12)
          .fontColor(this.valid ? $r('sys.color.ohos_id_color_primary') : $r('sys.color.ohos_id_color_alert'))
        Blank()
        Button('导出本步记录的证明包（含历史正文）')
          .enabled(this.deviceId.length > 0 && this.totalEvents > 0)
          .onClick(() => { void this.exportPackage() })
      }
      .width('100%')

      if (this.discontinuity) {
        Text('此步起点与上一步不同，显示当时实际记录的版本')
          .fontSize(12)
          .width('100%')
      }

      if (this.exportJson.length > 0) {
        Scroll() {
          Text(this.exportJson)
            .fontSize(11)
            .fontFamily('monospace')
            .width('100%')
        }
        .height(140)
        .width('100%')
      }
    }
    .width('100%')
    .layoutWeight(1)
  }

  build() {
    Column({ space: 10 }) {
      if (this.noProofRecords) {
        Text('暂无已保存的回放记录')
          .fontSize(15)
      } else if (this.frameMetadata.length > 0) {
        this.ReplayContent()
      }

      if (this.errors.length > 0) {
        Text(this.errors)
          .fontSize(12)
          .fontColor($r('sys.color.ohos_id_color_alert'))
          .width('100%')
      }
    }
    .padding(16)
    .width('100%')
    .height('100%')
  }
}
