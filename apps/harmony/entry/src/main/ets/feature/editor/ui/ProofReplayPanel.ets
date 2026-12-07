// ProofReplayPanel — 手写证明回放（Issue #1008）。
// 只渲染 Core 返回的正文、选区、来源与校验结果，不在 ArkTS 侧推演编辑规则。
// 时间轴按章节内事件位置（0..N）定位，播放间隔由事件真实时间差和倍速计算。

import { WritingWorkflowCoordinator } from '../session/WritingWorkflowCoordinator'
import { ProofDeviceBranch, ProofDeviceOption, proofDeviceOptions, proofFrameMetadata } from './ProofReplayDisplay'

interface ProofReplayFrame {
  noProofRecords?: boolean
  chapterId?: string
  deviceId?: string
  deviceAliases?: Record<string, string>
  eventId?: string
  seq?: number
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
  @State private deviceId: string = ''
  @State private branches: ProofDeviceOption[] = []
  @State private eventPosition: number = 0
  @State private requestedPosition: number = 0
  @State private totalEvents: number = 0
  @State private timestampMs: number = 0
  @State private nextTimestampMs: number = 0
  @State private seq: number = 0
  @State private frameMetadata: string = ''
  @State private valid: boolean = false
  @State private errors: string = ''
  @State private playing: boolean = false
  @State private speed: number = 1
  @State private exportJson: string = ''
  @State private noProofRecords: boolean = false
  private timerId: number = -1
  private requestVersion: number = 0

  aboutToAppear(): void {
    void this.loadFrame(-1)
  }

  aboutToDisappear(): void {
    this.stopPlayback()
    this.requestVersion++
  }

  private stopPlayback(): void {
    this.playing = false
    if (this.timerId >= 0) {
      clearTimeout(this.timerId)
      this.timerId = -1
    }
  }

  private requestFrame(targetIndex: number, deviceId: string): string {
    if (targetIndex < 0) {
      return JSON.stringify({ chapterId: this.chapterId, deviceId: deviceId })
    }
    return JSON.stringify({
      chapterId: this.chapterId,
      deviceId: deviceId,
      targetIndex: targetIndex
    })
  }

  private async loadFrame(targetIndex: number, requestedDeviceId?: string): Promise<void> {
    if (this.chapterId.length === 0 || this.coordinator === null) {
      return
    }
    const deviceId = requestedDeviceId ?? this.deviceId
    const requestVersion = ++this.requestVersion
    if (targetIndex >= 0) {
      this.requestedPosition = targetIndex
    }
    const envelope = await this.coordinator.replayChapterProof(this.requestFrame(targetIndex, deviceId))
    if (requestVersion !== this.requestVersion) {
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
      this.branches = []
      this.eventPosition = 0
      this.requestedPosition = 0
      this.totalEvents = 0
      this.timestampMs = 0
      this.nextTimestampMs = 0
      this.seq = 0
      this.frameMetadata = ''
      this.valid = false
      this.errors = ''
      this.exportJson = ''
      return
    }
    this.text = frame.text !== undefined ? frame.text : ''
    this.deviceId = frame.deviceId ?? deviceId
    this.branches = proofDeviceOptions(frame.branches ?? [], this.deviceId, frame.deviceAliases)
    this.eventPosition = frame.position !== undefined ? frame.position : 0
    this.requestedPosition = this.eventPosition
    this.totalEvents = frame.totalEvents !== undefined ? frame.totalEvents : 0
    this.timestampMs = frame.timestampMs !== undefined ? frame.timestampMs : 0
    this.nextTimestampMs = frame.nextTimestampMs !== undefined ? frame.nextTimestampMs : 0
    this.seq = frame.seq !== undefined ? frame.seq : 0
    this.frameMetadata = proofFrameMetadata(frame.eventId ?? '', frame.source ?? '', this.timestampMs)
    this.valid = frame.valid === true
    this.errors = frame.errors !== undefined ? frame.errors.join('\n') : ''
  }

  private scheduleNext(): void {
    if (!this.playing) {
      return
    }
    if (this.eventPosition >= this.totalEvents) {
      this.stopPlayback()
      return
    }
    const delta = this.nextTimestampMs > this.timestampMs
      ? this.nextTimestampMs - this.timestampMs
      : 260
    const delay = Math.max(40, Math.min(2000, Math.round(delta / Math.max(0.5, this.speed))))
    this.timerId = setTimeout((): void => {
      if (!this.playing) {
        return
      }
      void this.loadFrame(this.eventPosition + 1).then((): void => {
        this.scheduleNext()
      })
    }, delay)
  }

  private async startPlayback(): Promise<void> {
    if (this.totalEvents <= 0) {
      return
    }
    this.playing = true
    // 打开时展示最近正文；在末尾点击播放时先回到第一条事件之前。
    if (this.eventPosition >= this.totalEvents) {
      const rewind = this.loadFrame(0)
      const requestVersion = this.requestVersion
      await rewind
      if (requestVersion !== this.requestVersion) {
        return
      }
    }
    this.scheduleNext()
  }

  private selectSpeed(speed: number): void {
    this.speed = speed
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
        Button(this.playing ? '暂停' : '播放')
          .enabled(this.totalEvents > 0)
          .onClick(() => {
            if (this.playing) {
              this.stopPlayback()
            } else {
              void this.startPlayback()
            }
          })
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

      if (this.branches.length > 1) {
        Scroll() {
          Row({ space: 6 }) {
            Text('设备分支').fontSize(12)
            ForEach(this.branches, (branch: ProofDeviceOption) => {
              Button(branch.label)
                .fontColor(this.deviceId === branch.deviceId
                  ? $r('sys.color.ohos_id_color_primary')
                  : $r('sys.color.ohos_id_color_text_primary'))
                .onClick(() => {
                  this.stopPlayback()
                  void this.loadFrame(-1, branch.deviceId)
                })
            }, (branch: ProofDeviceOption) => `${branch.deviceId}:${branch.label}`)
          }
        }
        .scrollable(ScrollDirection.Horizontal)
        .width('100%')
      } else if (this.branches.length === 1) {
        Text(`设备：${this.branches[0].label}`)
          .fontSize(12)
          .width('100%')
      }

      Row({ space: 6 }) {
        Text('倍速').fontSize(12)
        Button('0.5x').onClick(() => { this.selectSpeed(0.5) })
        Button('1x').onClick(() => { this.selectSpeed(1) })
        Button('2x').onClick(() => { this.selectSpeed(2) })
        Button('4x').onClick(() => { this.selectSpeed(4) })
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

      Text(this.frameMetadata.length > 0 ? `${this.frameMetadata} · 链序号 ${this.seq}` : '')
        .fontSize(12)
        .width('100%')

      Scroll() {
        Text(this.text)
          .fontSize(15)
          .width('100%')
      }
      .layoutWeight(1)
      .width('100%')

      Row({ space: 8 }) {
        Text(this.valid ? '哈希链校验通过' : '校验未通过或记录不完整')
          .fontSize(12)
          .fontColor(this.valid ? $r('sys.color.ohos_id_color_primary') : $r('sys.color.ohos_id_color_alert'))
        Blank()
        Button('导出证明包（含历史正文）')
          .enabled(this.totalEvents > 0)
          .onClick(() => { void this.exportPackage() })
      }
      .width('100%')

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
