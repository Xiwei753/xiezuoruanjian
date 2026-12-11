import { AnimatorResult, CircleShape, RectShape } from '@kit.ArkUI'
import hilog from '@ohos.hilog'
import {
  RetainedCamera, RetainedCard, RetainedPoint, RetainedScene,
  StarMapRetainedController, retainedHitCard, retainedZoomAt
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

@Component
export struct StarMapRetainedProbe {
  @Prop data: StarMapRetainedProbeData | null = null
  onClose: () => void = () => {}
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

  aboutToDisappear(): void {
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
    const card: RetainedCard | undefined = this.data?.portal
    if (card === undefined) return { x: 0, y: 0, radius: 0 }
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
      const scene: RetainedScene | undefined = this.data?.child
      if (scene !== undefined) {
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

  private startPan(): void {
    if (!this.initialized || this.pinching || this.animator !== null) return
    this.panBaseline = this.inChild ? this.childCamera : this.parentCamera
    this.panActive = true
  }

  private pan(event: GestureEvent): void {
    if (!this.panActive || this.pinching) return
    const next: RetainedCamera = { zoom: this.panBaseline.zoom,
      x: this.panBaseline.x + event.offsetX, y: this.panBaseline.y + event.offsetY }
    if (this.inChild) {
      this.childCamera = next
      this.childSurface.setCamera(next)
    } else {
      this.parentCamera = next
      this.parentSurface.setCamera(next)
    }
  }

  private stopPan(): void {
    if (!this.panActive) return
    this.panActive = false
    const next: RetainedCamera = this.inChild ? this.childCamera : this.parentCamera
    hilog.info(0, 'StarMapRetainedQA', 'pan child=%{public}s delta=%{public}s,%{public}s',
      String(this.inChild), (next.x - this.panBaseline.x).toFixed(1), (next.y - this.panBaseline.y).toFixed(1))
  }

  private pinch(event: GestureEvent): void {
    if (!this.initialized || !Number.isFinite(event.scale) || event.scale <= 0) return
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
      .backgroundColor('#F3F5F8')
      .clipShape(this.shape())
      .visibility(this.inChild || this.cover ? Visibility.Visible : Visibility.Hidden)
      Button('退出绘制对照')
        .height(32).fontSize(12)
        .position({ x: 12, y: 12 })
        .onClick(() => this.onClose())
      Text(this.inChild ? '对照 · 子星图' : '对照 · 父星图')
        .fontSize(12).fontColor('#14243C').position({ x: 12, y: 54 })
    }
    .width('100%').height('100%').clip(true)
    .backgroundColor('#F3F5F8')
    .onAreaChange((_old: Area, next: Area) => this.place(Number(next.width), Number(next.height)))
    .priorityGesture(GestureGroup(GestureMode.Parallel,
      PinchGesture({ fingers: 2, distance: 1 })
        .onActionStart(() => {
          this.pinching = true
          this.panActive = false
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
        .onActionEnd(() => this.stopPan())
        .onActionCancel(() => this.stopPan())
    ))
    .onClick((event: ClickEvent) => {
      if (this.data === null) return
      const id: string = retainedHitCard(this.inChild ? this.data.child : this.data.parent,
        this.inChild ? this.childCamera : this.parentCamera, { x: event.x, y: event.y })
      if (id.length > 0) hilog.info(0, 'StarMapRetainedQA', 'card hit')
    })
  }
}
