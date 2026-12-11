import { AnimatorResult, CircleShape, RectShape } from '@kit.ArkUI'
import { LightTheme, ThemeColors } from '../../../ui/theme/HarmonyThemeAdapter'
import { STARMAP_SELECTED_STROKE_COLOR } from './StarMapVisualTokens'
import hilog from '@ohos.hilog'
import {
  RetainedCamera, RetainedCard, RetainedPoint, RetainedScene,
  StarMapRetainedController, retainedCardRadius, retainedHitCard, retainedZoomAt
} from './StarMapRetainedSurface'

export interface StarMapRetainedProbeData {
  parent: RetainedScene
  child: RetainedScene
  portal: RetainedCard
}

interface ProbeCircle {
  x: number
  y: number
  radius: number
}

interface RetainedSelectionBox {
  x: number
  y: number
  width: number
  height: number
  radius: number
}

@Component
export struct StarMapRetainedProbe {
  @Prop @Watch('applyColors') colors: ThemeColors = LightTheme
  @Prop data: StarMapRetainedProbeData | null = null
  onClose: () => void = () => {}
  onResolveChild: (mapId: string, cardId: string) => Promise<RetainedScene | null> = () => Promise.resolve(null)
  onMove: (scene: RetainedScene, card: RetainedCard, dx: number, dy: number) => Promise<RetainedScene | null> =
    () => Promise.resolve(null)
  onEdit: (scene: RetainedScene, card: RetainedCard) => Promise<RetainedScene | null> = () => Promise.resolve(null)
  private parentGraph: RetainedScene | null = null
  private childGraph: RetainedScene | null = null
  private activePortal: RetainedCard | null = null
  private active: boolean = true
  private busy: boolean = false
  private selectedId: string = ''
  private dragCard: RetainedCard | null = null
  private dragX: number = 0
  private dragY: number = 0
  @State selectionBox: RetainedSelectionBox | null = null
  private readonly parentSurface: StarMapRetainedController = new StarMapRetainedController()
  private readonly childSurface: StarMapRetainedController = new StarMapRetainedController()
  private parentCamera: RetainedCamera = { zoom: 1, x: 0, y: 0 }
  private childCamera: RetainedCamera = { zoom: 1, x: 0, y: 0 }
  private panBaseline: RetainedCamera = { zoom: 1, x: 0, y: 0 }
  private pinching: boolean = false
  private panActive: boolean = false
  private baseline: RetainedCamera = { zoom: 1, x: 0, y: 0 }
  private widthVp: number = 0
  private heightVp: number = 0
  private ratio: number = 1
  private ratioBase: number = 1
  private childFit: number = 1
  private animator: AnimatorResult | null = null
  private initialized: boolean = false
  @State inChild: boolean = false
  @State cover: boolean = false
  @State circle: ProbeCircle = { x: 0, y: 0, radius: 0 }

  aboutToAppear(): void {
    this.applyColors()
  }

  private applyColors(): void {
    this.parentSurface.setColors(this.colors)
    this.childSurface.setColors(this.colors)
  }

  aboutToDisappear(): void {
    this.active = false
    const old: AnimatorResult | null = this.animator
    this.animator = null
    old?.cancel()
  }

  private place(width: number, height: number): void {
    if (this.initialized || this.data === null || width <= 0 || height <= 0) return
    this.initialized = true
    this.widthVp = width
    this.heightVp = height
    const p: RetainedCard = this.data.portal
    this.parentGraph = this.data.parent
    this.childGraph = this.data.child
    this.activePortal = p
    this.parentSurface.setScene(this.data.parent)
    this.childSurface.setScene(this.data.child)
    this.parentCamera = { zoom: 1, x: width / 2 - p.x - p.width / 2,
      y: height / 2 - p.y - p.height / 2 }
    this.childFit = Math.min(1, (width - 40) / this.data.child.width, (height - 50) / this.data.child.height)
    this.childCamera = { zoom: this.childFit, x: (width - this.data.child.width * this.childFit) / 2,
      y: (height - this.data.child.height * this.childFit) / 2 }
    this.parentSurface.setCamera(this.parentCamera)
    this.childSurface.setCamera(this.childCamera)
    hilog.info(0, 'StarMapRetainedQA', 'ready parent=%{public}d child=%{public}d fit=%{public}s center=%{public}s,%{public}s',
      this.data.parent.cards.length, this.data.child.cards.length, this.childFit.toFixed(3),
      (width / 2).toFixed(2), (height / 2).toFixed(2))
  }

  private portalCircle(): ProbeCircle {
    const card: RetainedCard | null = this.activePortal
    if (card === null) return { x: 0, y: 0, radius: 0 }
    return { x: this.parentCamera.x + (card.x + card.width / 2) * this.parentCamera.zoom,
      y: this.parentCamera.y + (card.y + card.height / 2) * this.parentCamera.zoom,
      radius: card.width * this.parentCamera.zoom / 2 }
  }

  private animatePortal(enter: boolean): void {
    if (this.animator !== null || this.data === null) return
    if (!enter) {
      const anchor: ProbeCircle = this.portalCircle()
      this.parentCamera = retainedZoomAt(this.parentCamera, { x: anchor.x, y: anchor.y }, this.parentCamera.zoom * .82)
      this.parentSurface.setCamera(this.parentCamera)
    }
    const portal: ProbeCircle = this.portalCircle()
    const full: ProbeCircle = { x: this.widthVp / 2, y: this.heightVp / 2,
      radius: Math.hypot(this.widthVp, this.heightVp) / 2 + 3 }
    const from: ProbeCircle = enter ? portal : full
    this.circle = from
    this.cover = true
    this.inChild = enter
    this.selectedId = ''
    this.selectionBox = null
    this.baseline = enter ? this.childCamera : this.parentCamera
    this.ratioBase = this.ratio
    const animator: AnimatorResult = this.getUIContext().createAnimator({
      duration: 260, easing: 'ease-in-out', delay: 0, fill: 'forwards',
      direction: 'normal', iterations: 1, begin: 0, end: 1
    })
    this.animator = animator
    const rootDraws: number = this.parentSurface.draws()
    const childDraws: number = this.childSurface.draws()
    hilog.info(0, 'StarMapRetainedQA', 'transition begin enter=%{public}s', String(enter))
    animator.onFrame = (t: number): void => {
      if (this.animator !== animator) return
      const edge: ProbeCircle = this.portalCircle()
      const progress: number = enter ? t : 1 - t
      this.circle = { x: edge.x + (full.x - edge.x) * progress, y: edge.y + (full.y - edge.y) * progress,
        radius: edge.radius + (full.radius - edge.radius) * progress }
      const scene: RetainedScene | null = this.childGraph
      if (scene !== null) {
        const z: number = edge.radius * Math.SQRT2 / Math.max(scene.width, scene.height)
        const x: number = edge.x - z * scene.width / 2
        const y: number = edge.y - z * scene.height / 2
        this.childSurface.setCamera({ zoom: z + (this.childCamera.zoom - z) * progress,
          x: x + (this.childCamera.x - x) * progress, y: y + (this.childCamera.y - y) * progress })
      }
    }
    animator.onFinish = (): void => {
      if (this.animator !== animator) return
      this.animator = null
      this.cover = false
      if (enter) this.childSurface.setCamera(this.childCamera)
      hilog.info(0, 'StarMapRetainedQA', 'transition end enter=%{public}s redraws=%{public}d/%{public}d',
        String(enter), this.parentSurface.draws() - rootDraws, this.childSurface.draws() - childDraws)
    }
    animator.play()
  }

  private graphInView(): RetainedScene | null {
    return this.inChild ? this.childGraph : this.parentGraph
  }

  private cameraInView(): RetainedCamera {
    return this.inChild ? this.childCamera : this.parentCamera
  }

  private hit(event: GestureEvent): RetainedCard | null {
    const finger = event.fingerList[0]
    const scene: RetainedScene | null = this.graphInView()
    if (scene === null || finger === undefined) return null
    const id: string = retainedHitCard(scene, this.cameraInView(), { x: finger.localX, y: finger.localY })
    return scene.cards.find((item: RetainedCard): boolean => item.id === id) ?? null
  }

  private showSelection(): void {
    const found: RetainedCard | undefined = this.graphInView()?.cards.find(
      (card: RetainedCard): boolean => card.id === this.selectedId)
    if (found === undefined) {
      this.selectionBox = null
      return
    }
    const cam: RetainedCamera = this.cameraInView()
    this.selectionBox = { x: cam.x + found.x * cam.zoom + this.dragX, y: cam.y + found.y * cam.zoom + this.dragY,
      width: found.width * cam.zoom, height: found.height * cam.zoom, radius: retainedCardRadius(found) * cam.zoom }
  }

  private tapObject(event: GestureEvent): void {
    if (this.busy || this.pinching || this.animator !== null) return
    const card: RetainedCard | null = this.hit(event)
    this.selectedId = card?.id ?? ''
    this.showSelection()
    if (card !== null) hilog.info(0, 'StarMapRetainedQA', 'selected circular=%{public}s', String(card.circular))
  }

  private async doubleObject(event: GestureEvent): Promise<void> {
    if (this.busy || this.pinching || this.animator !== null) return
    const card: RetainedCard | null = this.hit(event)
    const scene: RetainedScene | null = this.graphInView()
    if (card === null || scene === null) return
    if (card.circular) {
      if (this.inChild) {
        this.getUIContext().getPromptAction().showToast({ message: '对照入口暂未接更深一层' })
        return
      }
      if (card.id !== this.activePortal?.id || this.childGraph === null) {
        this.busy = true
        const next: RetainedScene | null = await this.onResolveChild(scene.mapId, card.id)
        this.busy = false
        if (!this.active || next === null) return
        this.activePortal = card
        this.childGraph = next
        this.childSurface.setScene(next)
        this.childFit = Math.min(1, (this.widthVp - 40) / next.width, (this.heightVp - 50) / next.height)
        this.childCamera = { zoom: this.childFit, x: (this.widthVp - next.width * this.childFit) / 2,
          y: (this.heightVp - next.height * this.childFit) / 2 }
      }
      hilog.info(0, 'StarMapRetainedQA', 'double open embed')
      this.animatePortal(true)
      return
    }
    this.busy = true
    hilog.info(0, 'StarMapRetainedQA', 'double edit node')
    try {
      const next: RetainedScene | null = await this.onEdit(scene, card)
      if (this.active && next !== null) this.replaceGraph(scene, next)
    } finally {
      this.busy = false
    }
  }

  private armDrag(event: GestureEvent): void {
    if (this.busy || this.pinching || this.panActive || this.animator !== null) return
    const card: RetainedCard | null = this.hit(event)
    if (card === null) return
    this.selectedId = card.id
    this.dragCard = card
    this.dragX = 0
    this.dragY = 0
    this.showSelection()
    hilog.info(0, 'StarMapRetainedQA', 'hold object')
  }

  private replaceGraph(previous: RetainedScene, next: RetainedScene): void {
    const camera: RetainedCamera = this.cameraInView()
    const shifted: RetainedCamera = { zoom: camera.zoom,
      x: camera.x + (next.originX - previous.originX) * camera.zoom,
      y: camera.y + (next.originY - previous.originY) * camera.zoom }
    if (this.inChild) {
      this.childGraph = next
      this.childCamera = shifted
      this.childSurface.setScene(next)
      this.childSurface.setCamera(shifted)
    } else {
      this.parentGraph = next
      this.parentCamera = shifted
      this.parentSurface.setScene(next)
      this.parentSurface.setCamera(shifted)
      const id: string = this.activePortal?.id ?? ''
      this.activePortal = next.cards.find((card: RetainedCard): boolean => card.id === id) ?? null
    }
    this.showSelection()
  }

  private startPan(): void {
    if (!this.initialized || this.busy || this.pinching || this.animator !== null) return
    this.panBaseline = this.inChild ? this.childCamera : this.parentCamera
    this.panActive = true
  }

  private pan(event: GestureEvent): void {
    if (!this.panActive || this.pinching || this.busy) return
    if (this.dragCard !== null) {
      this.dragX = event.offsetX
      this.dragY = event.offsetY
      this.showSelection()
      return
    }
    const next: RetainedCamera = { zoom: this.panBaseline.zoom,
      x: this.panBaseline.x + event.offsetX, y: this.panBaseline.y + event.offsetY }
    if (this.inChild) {
      this.childCamera = next
      this.childSurface.setCamera(next)
    } else {
      this.parentCamera = next
      this.parentSurface.setCamera(next)
    }
    if (this.selectedId.length > 0) this.showSelection()
  }

  private async stopPan(save: boolean): Promise<void> {
    const wasPanning: boolean = this.panActive
    this.panActive = false
    const scene: RetainedScene | null = this.graphInView()
    const card: RetainedCard | null = this.dragCard
    this.dragCard = null
    const dx: number = this.dragX
    const dy: number = this.dragY
    this.dragX = 0
    this.dragY = 0
    if (card !== null) {
      this.showSelection()
      if (!save || !wasPanning || scene === null || Math.hypot(dx, dy) < 3) return
      const zoom: number = this.cameraInView().zoom
      this.busy = true
      try {
        const result: RetainedScene | null = await this.onMove(scene, card, dx / zoom, dy / zoom)
        if (this.active && result !== null) this.replaceGraph(scene, result)
      } finally {
        this.busy = false
      }
      return
    }
    if (!wasPanning) return
    this.showSelection()
    const next: RetainedCamera = this.cameraInView()
    hilog.info(0, 'StarMapRetainedQA', 'pan child=%{public}s delta=%{public}s,%{public}s',
      String(this.inChild), (next.x - this.panBaseline.x).toFixed(1), (next.y - this.panBaseline.y).toFixed(1))
  }

  private pinch(event: GestureEvent): void {
    if (!this.initialized || this.busy || !Number.isFinite(event.scale) || event.scale <= 0) return
    this.ratio = event.scale
    const p: RetainedPoint = { x: event.pinchCenterX, y: event.pinchCenterY }
    const zoom: number = Math.max(.05, Math.min(8, this.baseline.zoom * event.scale / this.ratioBase))
    const next: RetainedCamera = retainedZoomAt(this.baseline, p, zoom)
    if (this.inChild) {
      this.childCamera = next
      if (this.animator === null) this.childSurface.setCamera(next)
      if (this.animator === null && zoom <= this.childFit * .82) this.animatePortal(false)
    } else {
      this.parentCamera = next
      this.parentSurface.setCamera(next)
      if (this.animator === null && this.portalCircle().radius * 2 >= Math.min(this.widthVp, this.heightVp) * .7) {
        this.animatePortal(true)
      }
    }
  }

  private shape(): CircleShape | RectShape {
    if (!this.cover) return new RectShape({ width: this.widthVp, height: this.heightVp })
    const r: number = this.circle.radius
    return new CircleShape({ width: r * 2, height: r * 2 })
      .position({ x: this.circle.x - r, y: this.circle.y - r })
  }

  build() {
    Stack() {
      NodeContainer(this.parentSurface)
        .width('100%').height('100%')
      Stack() {
        NodeContainer(this.childSurface)
          .width('100%').height('100%')
      }
      .width('100%').height('100%')
      .backgroundColor(this.colors.surface)
      .clipShape(this.shape())
      .visibility(this.inChild || this.cover ? Visibility.Visible : Visibility.Hidden)
      if (this.selectionBox !== null) {
        Row() {}
          .width(this.selectionBox.width).height(this.selectionBox.height)
          .borderRadius(this.selectionBox.radius)
          .border({ width: 2, color: STARMAP_SELECTED_STROKE_COLOR })
          .position({ x: this.selectionBox.x, y: this.selectionBox.y })
          .hitTestBehavior(HitTestMode.None)
      }
      Button('退出绘制对照')
        .height(32).fontSize(12)
        .backgroundColor(this.colors.surfaceContainerHigh).fontColor(this.colors.onSurface)
        .position({ x: 12, y: 12 })
        .onClick(() => this.onClose())
      Text(this.inChild ? '对照 · 子星图' : '对照 · 父星图')
        .fontSize(12).fontColor(this.colors.onSurface).position({ x: 12, y: 54 })
    }
    .width('100%').height('100%').clip(true)
    .backgroundColor(this.colors.surface)
    .onAreaChange((_old: Area, next: Area) => this.place(Number(next.width), Number(next.height)))
    .priorityGesture(GestureGroup(GestureMode.Parallel,
      PinchGesture({ fingers: 2, distance: 1 })
        .onActionStart(() => {
          this.pinching = true
          void this.stopPan(false)
          this.selectedId = ''
          this.selectionBox = null
          this.baseline = this.inChild ? this.childCamera : this.parentCamera
          this.ratio = 1
          this.ratioBase = 1
        })
        .onActionUpdate((event: GestureEvent) => this.pinch(event))
        .onActionEnd(() => { this.pinching = false })
        .onActionCancel(() => { this.pinching = false }),
      PanGesture({ fingers: 1, direction: PanDirection.All, distance: 3 })
        .onActionStart(() => this.startPan())
        .onActionUpdate((event: GestureEvent) => this.pan(event))
        .onActionEnd(() => { void this.stopPan(true) })
        .onActionCancel(() => { void this.stopPan(false) }),
      LongPressGesture({ fingers: 1, duration: 380 })
        .onAction((event: GestureEvent) => this.armDrag(event))
        .onActionEnd(() => { if (!this.panActive) void this.stopPan(false) })
        .onActionCancel(() => { if (!this.panActive) void this.stopPan(false) }),
      GestureGroup(GestureMode.Exclusive,
        TapGesture({ count: 2, distanceThreshold: 3 }).onAction((event: GestureEvent) => { void this.doubleObject(event) }),
        TapGesture({ count: 1, distanceThreshold: 3 }).onAction((event: GestureEvent) => this.tapObject(event))
      )
    ))
  }
}
