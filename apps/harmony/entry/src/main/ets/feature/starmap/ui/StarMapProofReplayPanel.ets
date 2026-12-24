// StarMapProofReplayPanel.ets — Issue #1036 星图创作记录只读回放（HarmonyOS）。
//
// 只消费 Core 的历史帧 JSON：节点、连线、Embed、子图和事件来源都由
// `frame.state.graph` 驱动；Core 按混合时间线返回当前事件所在的画布，
// 平台端不重算事件顺序，也不修改真实星图或切换实时导航。

import { IWriterCoreBridge } from '../../../corebridge/IWriterCoreBridge'

function historyPlatform(value: string): string {
  switch (value) {
    case 'harmony':
      return '鸿蒙'
    case 'linux':
    case 'desktop':
      return 'Linux'
    case 'windows':
      return 'Windows'
    case 'android':
      return 'Android'
    case 'macos':
      return 'macOS'
    case 'apple':
      return '苹果'
    default:
      return ''
  }
}
function historyDeviceClass(value: string): string {
  switch (value) {
    case 'desktop':
      return '电脑'
    case 'tablet':
      return '平板'
    case 'phone':
      return '手机'
    default:
      return ''
  }
}
function historyActor(value: string): string {
  switch (value) {
    case 'human':
      return '手动'
    case 'ai':
      return 'AI'
    case 'system':
      return '系统'
    default:
      return '未知来源'
  }
}
function historyAction(value: string): string {
  switch (value) {
    case 'create':
      return '新建'
    case 'update':
      return '修改'
    case 'delete':
      return '删除'
    case 'move':
      return '移动'
    case 'copy':
      return '复制'
    case 'link':
      return '连接'
    case 'unlink':
      return '移除引用'
    case 'rename':
      return '重命名'
    default:
      return '编辑'
  }
}
function historyObject(value: string): string {
  switch (value) {
    case 'star_map':
      return '星图'
    case 'star_map_node':
      return '节点'
    case 'star_map_edge':
      return '连线'
    case 'star_map_embed':
      return '子星图入口'
    case 'star_map_link':
      return '链接'
    default:
      return '星图对象'
  }
}

interface StarMapProofPoint {
  x: number
  y: number
}

interface StarMapProofNode {
  id: string
  title: string
  position: StarMapProofPoint
}

// 回放桥接原样透传 Core 的历史图 JSON。
interface StarMapProofPathSegment {
  type: string
  instance_id?: string
  node_id?: string
}

interface StarMapProofTarget {
  node_id?: string
}

interface StarMapProofTargetPath {
  starmapId?: string
  segments?: StarMapProofPathSegment[]
  target?: StarMapProofTarget
}

interface StarMapProofState {
  graph: StarMapProofGraph
}

interface StarMapProofEdge {
  id: string
  from: StarMapProofTargetPath
  to: StarMapProofTargetPath
}

interface StarMapProofLink {
  id: string
  source: StarMapProofTargetPath
  target: StarMapProofTargetPath
}

interface StarMapProofEmbed {
  instanceId: string
  label?: string
  position: StarMapProofPoint
}

interface StarMapProofGraph {
  nodes: StarMapProofNode[]
  edges?: StarMapProofEdge[]
  links?: StarMapProofLink[]
  embeds?: StarMapProofEmbed[]
}

interface StarMapProofEvent {
  platform: string
  deviceClass: string
  actor: string
  operation: string
  objectType: string
  objectId: string
  textInputKind?: string
}

interface StarMapHistoryFocus {
  starmapId: string
  label: string
}

interface StarMapProofFrame {
  rootStarmapId: string
  starmapId: string
  position: number
  totalEvents: number
  event?: StarMapProofEvent
  state: StarMapProofState
  historyComplete: boolean
  focusPath: StarMapHistoryFocus[]
}

@Component
export struct StarMapProofReplayPanel {
  @Prop bridge: IWriterCoreBridge | null = null
  @Prop starmapId: string = ''
  onClose: () => void = () => {}

  @State private frame: StarMapProofFrame | null = null
  @State private playhead: number = 0
  @State private requestedPosition: number = 0
  @State private totalEvents: number = 0
  @State private playing: boolean = false
  @State private playbackSpeed: number = 1
  @State private errorMessage: string = ''
  @State private canvasWidth: number = 0
  @State private canvasHeight: number = 0
  private timer: number = -1
  private requestVersion: number = 0
  private canvasReady: boolean = false
  private settings: RenderingContextSettings = new RenderingContextSettings(true)
  private context: CanvasRenderingContext2D = new CanvasRenderingContext2D(this.settings)
  private readonly speeds: number[] = [0.5, 1, 2, 4, 8, 16, 32]

  aboutToAppear() {
    void this.requestFrame(0)
  }

  aboutToDisappear() {
    this.stopPlayback()
    this.requestVersion++
  }

  private async requestFrame(target: number): Promise<void> {
    const bridge = this.bridge
    if (bridge === null || this.starmapId.length === 0) {
      return
    }
    const requestVersion = ++this.requestVersion
    this.requestedPosition = Math.max(0, Math.floor(target))
    const request = JSON.stringify({
      creationHistory: true,
      starmapId: this.starmapId,
      targetPosition: this.requestedPosition
    })
    const envelope = await bridge.replayStarMapProof(request)
    if (requestVersion !== this.requestVersion) {
      return
    }
    if (!envelope.success || envelope.data === undefined || envelope.data === null) {
      this.requestedPosition = this.playhead
      this.errorMessage = envelope.userMessage ?? '无法读取星图创作记录'
      this.stopPlayback()
      return
    }
    const frame = envelope.data as StarMapProofFrame
    if (frame.rootStarmapId !== this.starmapId || !frame.state?.graph) {
      this.requestedPosition = this.playhead
      this.errorMessage = '无法读取星图创作记录'
      this.stopPlayback()
      return
    }
    this.frame = frame
    this.playhead = frame.position
    this.requestedPosition = frame.position
    this.totalEvents = frame.totalEvents
    this.errorMessage = ''
    this.draw()
  }

  private focusLabel(): string {
    const path = this.frame?.focusPath ?? []
    return path.map((step: StarMapHistoryFocus): string => step.label || '子星图').join(' / ')
  }

  private stopPlayback(): void {
    this.playing = false
    if (this.timer >= 0) {
      clearTimeout(this.timer)
      this.timer = -1
    }
  }

  private async togglePlayback(): Promise<void> {
    if (this.playing) {
      this.stopPlayback()
      // A native request cannot be withdrawn. Reject its reply so Pause freezes
      // the visible frame and Resume continues from the visible position.
      this.requestVersion++
      this.requestedPosition = this.playhead
      return
    }
    if (this.totalEvents <= 0) {
      return
    }
    this.playing = true
    if (this.playhead >= this.totalEvents) {
      const rewind = this.requestFrame(0)
      const requestVersion = this.requestVersion
      await rewind
      if (requestVersion !== this.requestVersion) {
        return
      }
    }
    this.scheduleNext()
  }

  private scheduleNext(): void {
    if (!this.playing) return
    if (this.playhead >= this.totalEvents) {
      this.stopPlayback()
      return
    }
    const target = 200 / Math.max(0.5, this.playbackSpeed)
    const delay = Math.max(16, Math.round(target))
    const steps = Math.max(1, Math.round(delay / Math.max(1, target)))
    this.timer = setTimeout((): void => {
      this.timer = -1
      const frame = this.requestFrame(this.playhead + steps)
      const requestVersion = this.requestVersion
      void frame.then((): void => {
        if (requestVersion === this.requestVersion) this.scheduleNext()
      })
    }, delay)
  }

  private cycleSpeed(): void {
    const index = this.speeds.indexOf(this.playbackSpeed)
    this.playbackSpeed = this.speeds[(index + 1) % this.speeds.length]
  }

  private sourceText(): string {
    const event = this.frame?.event
    if (event === null || event === undefined) {
      return '起始状态'
    }
    const platform = historyPlatform(event.platform)
    const deviceClass = historyDeviceClass(event.deviceClass)
    const device = platform && deviceClass ? `${platform} ${deviceClass}` : platform || deviceClass || '未知设备'
    const actor = historyActor(event.actor)
    const action = historyAction(event.operation)
    const object = historyObject(event.objectType)
    const kind = event.textInputKind === 'whole_save' ? ' · 整段保存（非逐字）' : ''
    return `${device} · ${actor} · ${action}${object}${kind}`
  }

  private graph(): StarMapProofGraph {
    const graph = this.frame?.state?.graph
    return graph !== undefined && graph !== null
      ? graph
      : { nodes: [], edges: [], links: [], embeds: [] }
  }

  private collectPoints(): Map<string, StarMapProofPoint> {
    const points = new Map<string, StarMapProofPoint>()
    for (const node of this.graph().nodes ?? []) {
      if (node.position !== undefined && node.position !== null) {
        points.set(`node:${node.id}`, node.position)
      }
    }
    for (const embed of this.graph().embeds ?? []) {
      if (embed.position !== undefined && embed.position !== null) {
        points.set(`embed:${embed.instanceId}`, embed.position)
      }
    }
    return points
  }

  /**
   * 历史帧只渲染当前图，跨层端点应接到当前图内可见的第一段入口。
   */
  private resolveEndpoint(
    path: StarMapProofTargetPath | undefined,
    points: Map<string, StarMapProofPoint>
  ): StarMapProofPoint | null {
    if (path === undefined || path === null) {
      return null
    }
    const segments = path.segments ?? []
    if (segments.length > 0) {
      const first = segments[0]
      if (first.type === 'enterEmbed' && first.instance_id !== undefined) {
        return points.get(`embed:${first.instance_id}`) ?? null
      }
      if (first.type === 'enterPortal' && first.node_id !== undefined) {
        return points.get(`node:${first.node_id}`) ?? null
      }
      return null
    }
    const nodeId = path.target?.node_id
    if (nodeId !== undefined && nodeId.length > 0) {
      return points.get(`node:${nodeId}`) ?? null
    }
    return null
  }

  private draw(): void {
    if (!this.canvasReady || this.canvasWidth <= 0 || this.canvasHeight <= 0) {
      return
    }
    const ctx = this.context
    const width = this.canvasWidth
    const height = this.canvasHeight
    ctx.clearRect(0, 0, width, height)
    ctx.fillStyle = '#F7F8FB'
    ctx.fillRect(0, 0, width, height)

    const graph = this.graph()
    const points = this.collectPoints()
    let minX = 0
    let minY = 0
    let maxX = 1
    let maxY = 1
    let seen = false
    points.forEach((point: StarMapProofPoint) => {
      if (!seen) {
        minX = point.x
        maxX = point.x
        minY = point.y
        maxY = point.y
        seen = true
      } else {
        minX = Math.min(minX, point.x)
        maxX = Math.max(maxX, point.x)
        minY = Math.min(minY, point.y)
        maxY = Math.max(maxY, point.y)
      }
    })
    const spanX = Math.max(1, maxX - minX)
    const spanY = Math.max(1, maxY - minY)
    let scale = Math.min((width - 96) / spanX, (height - 96) / spanY)
    scale = Math.max(0.2, Math.min(scale, 2.2))
    const centerX = (minX + maxX) / 2
    const centerY = (minY + maxY) / 2
    const screenX = (value: number): number => width / 2 + (value - centerX) * scale
    const screenY = (value: number): number => height / 2 + (value - centerY) * scale

    ctx.strokeStyle = '#B8C0CC'
    ctx.lineWidth = 1.5
    for (const edge of graph.edges ?? []) {
      const start = this.resolveEndpoint(edge.from, points)
      const end = this.resolveEndpoint(edge.to, points)
      if (start === null || end === null) {
        continue
      }
      ctx.beginPath()
      ctx.moveTo(screenX(start.x), screenY(start.y))
      ctx.lineTo(screenX(end.x), screenY(end.y))
      ctx.stroke()
    }
    ctx.strokeStyle = '#7C8BE0'
    ctx.setLineDash([5, 4])
    for (const link of graph.links ?? []) {
      const start = this.resolveEndpoint(link.source, points)
      const end = this.resolveEndpoint(link.target, points)
      if (start === null || end === null) {
        continue
      }
      ctx.beginPath()
      ctx.moveTo(screenX(start.x), screenY(start.y))
      ctx.lineTo(screenX(end.x), screenY(end.y))
      ctx.stroke()
    }
    ctx.setLineDash([])

    for (const embed of graph.embeds ?? []) {
      if (embed.position === undefined || embed.position === null) {
        continue
      }
      const x = screenX(embed.position.x)
      const y = screenY(embed.position.y)
      ctx.beginPath()
      ctx.fillStyle = '#EDE9FF'
      ctx.strokeStyle = '#7C8BE0'
      ctx.lineWidth = 2
      ctx.arc(x, y, 18, 0, Math.PI * 2)
      ctx.fill()
      ctx.stroke()
      const label = (embed.label ?? embed.instanceId).substring(0, 10)
      ctx.fillStyle = '#5B6170'
      ctx.font = '9px sans-serif'
      ctx.fillText(label, x + 22, y + 3)
    }

    const activeId = this.frame?.event?.objectId ?? ''
    for (const node of graph.nodes ?? []) {
      if (node.position === undefined || node.position === null) {
        continue
      }
      const x = screenX(node.position.x)
      const y = screenY(node.position.y)
      const active = node.id === activeId
      ctx.fillStyle = active ? '#DCE4FF' : '#FFFFFF'
      ctx.strokeStyle = active ? '#4F6DF5' : '#C9CFDA'
      ctx.lineWidth = active ? 2 : 1
      ctx.beginPath()
      ctx.rect(x - 48, y - 18, 96, 36)
      ctx.fill()
      ctx.stroke()
      ctx.fillStyle = '#30343B'
      ctx.font = '11px sans-serif'
      const title = node.title.length > 0 ? node.title : node.id
      ctx.fillText(title.substring(0, 14), x - 40, y + 4)
    }
  }

  build() {
    Column({ space: 8 }) {
      Row() {
        Text('星图创作记录')
          .fontSize(16)
          .fontWeight(FontWeight.Medium)
        Blank()
        Button('关闭')
          .fontSize(12)
          .onClick(() => {
            this.stopPlayback()
            this.onClose()
          })
      }
      .width('100%')

      Row({ space: 8 }) {
        Text(`位置 ${this.playhead} / ${this.totalEvents}`)
          .fontSize(11)
          .fontColor($r('sys.color.font_secondary'))
          .layoutWeight(1)
      }
      .width('100%')

      if (this.focusLabel().length > 0) {
        Text(this.focusLabel())
          .fontSize(11)
          .fontColor($r('sys.color.font_secondary'))
          .width('100%')
          .maxLines(1)
      }

      Text(this.sourceText())
        .fontSize(11)
        .fontColor($r('sys.color.font_tertiary'))
        .width('100%')
        .maxLines(2)

      if (this.frame !== null && !this.frame.historyComplete) {
        Text('此前历史不完整（从真实基线开始）')
          .fontSize(10)
          .fontColor($r('sys.color.font_tertiary'))
          .width('100%')
      }
      if (this.errorMessage.length > 0) {
        Text(this.errorMessage)
          .fontSize(11)
          .fontColor($r('sys.color.warning'))
          .width('100%')
      }
      // 真实画布：节点、连线、Embed 和跨层端点都由 Core 的历史图驱动。
      Canvas(this.context)
        .width('100%')
        .layoutWeight(1)
        .backgroundColor('#F7F8FB')
        .borderRadius(8)
        .onReady(() => {
          this.canvasReady = true
          this.draw()
        })
        .onAreaChange((_oldArea: Area, newArea: Area) => {
          this.canvasWidth = Number(newArea.width)
          this.canvasHeight = Number(newArea.height)
          this.draw()
        })

      Row({ space: 8 }) {
        Button(this.playing ? '暂停' : '播放')
          .fontSize(12)
          .enabled(this.totalEvents > 0)
          .onClick(() => { void this.togglePlayback() })
        Button('上一步')
          .fontSize(12)
          .enabled(this.requestedPosition > 0)
          .onClick(() => {
            this.stopPlayback()
            void this.requestFrame(Math.max(0, this.requestedPosition - 1))
          })
        Button('下一步')
          .fontSize(12)
          .enabled(this.requestedPosition < this.totalEvents)
          .onClick(() => {
            this.stopPlayback()
            void this.requestFrame(Math.min(this.totalEvents, this.requestedPosition + 1))
          })
        Button(`${this.playbackSpeed}x`)
          .fontSize(12)
          .onClick(() => this.cycleSpeed())
      }
      .width('100%')

      Slider({
        value: this.playhead,
        min: 0,
        max: Math.max(1, this.totalEvents),
        step: 1,
        style: SliderStyle.OutSet
      })
        .width('100%')
        .onChange((value: number) => {
          this.stopPlayback()
          const target = Math.max(0, Math.min(this.totalEvents, Math.floor(value)))
          void this.requestFrame(target)
        })
    }
    .width('92%')
    .height('82%')
    .padding(16)
    .backgroundColor($r('sys.color.background_primary'))
    .borderRadius(12)
  }
}
