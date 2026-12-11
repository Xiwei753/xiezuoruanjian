import { DrawContext, FrameNode, NodeController, RenderNode, UIContext } from '@kit.ArkUI'
import { drawing } from '@kit.ArkGraphics2D'

export interface RetainedCamera {
  zoom: number
  x: number
  y: number
}

export interface RetainedPoint {
  x: number
  y: number
}

export interface RetainedCard {
  id: string
  x: number
  y: number
  width: number
  height: number
  circular: boolean
}

export interface RetainedScene {
  width: number
  height: number
  cards: RetainedCard[]
  edges: RetainedPoint[][]
  verifyPoint?: RetainedPoint
}

export function retainedWorldPoint(camera: RetainedCamera, screen: RetainedPoint): RetainedPoint {
  return { x: (screen.x - camera.x) / camera.zoom, y: (screen.y - camera.y) / camera.zoom }
}

export function retainedHitCard(scene: RetainedScene, camera: RetainedCamera, screen: RetainedPoint): string {
  const p: RetainedPoint = retainedWorldPoint(camera, screen)
  for (let i: number = scene.cards.length - 1; i >= 0; i--) {
    const card: RetainedCard = scene.cards[i]
    if (p.x >= card.x && p.x <= card.x + card.width &&
      p.y >= card.y && p.y <= card.y + card.height) return card.id
  }
  return ''
}

export function retainedZoomAt(camera: RetainedCamera, center: RetainedPoint, zoom: number): RetainedCamera {
  const anchor: RetainedPoint = retainedWorldPoint(camera, center)
  return { zoom: zoom, x: center.x - anchor.x * zoom, y: center.y - anchor.y * zoom }
}

class StarMapWorldRenderNode extends RenderNode {
  private edges: drawing.Path = new drawing.Path()
  private cards: RetainedCard[] = []
  drawCount: number = 0
  private verifyPoint: RetainedPoint | undefined = undefined
  private readonly verifyBrush: drawing.Brush = new drawing.Brush()
  private readonly ui: UIContext
  private readonly edgePen: drawing.Pen = new drawing.Pen()
  private readonly cardBrush: drawing.Brush = new drawing.Brush()
  private readonly cardPen: drawing.Pen = new drawing.Pen()

  constructor(ui: UIContext) {
    super()
    this.ui = ui
    this.pivot = { x: 0, y: 0 }
    this.clipToFrame = false
    this.verifyBrush.setColor(0xffff00a8)
    this.edgePen.setColor(0xff6a778a)
    this.edgePen.setStrokeWidth(ui.vp2px(1.25))
    this.edgePen.setAntiAlias(true)
    this.cardBrush.setColor(0xfff0f4fa)
    this.cardPen.setColor(0xff52617a)
    this.cardPen.setStrokeWidth(ui.vp2px(1))
  }

  replaceScene(scene: RetainedScene): void {
    this.frame = { x: 0, y: 0, width: scene.width, height: scene.height }
    const edges: drawing.Path = new drawing.Path()
    for (const segment of scene.edges) {
      if (segment.length < 2) continue
      edges.moveTo(this.ui.vp2px(segment[0].x), this.ui.vp2px(segment[0].y))
      for (let i: number = 1; i < segment.length; i++) {
        edges.lineTo(this.ui.vp2px(segment[i].x), this.ui.vp2px(segment[i].y))
      }
    }
    this.edges = edges
    this.cards = scene.cards
    this.verifyPoint = scene.verifyPoint
    this.invalidate()
  }

  moveCamera(camera: RetainedCamera): void {
    this.scale = { x: camera.zoom, y: camera.zoom }
    // RenderNode translation crosses directly into RenderService pixel coordinates.
    this.translation = { x: this.ui.vp2px(camera.x), y: this.ui.vp2px(camera.y) }
  }

  draw(context: DrawContext): void {
    this.drawCount++
    const canvas: drawing.Canvas = context.canvas
    canvas.attachPen(this.edgePen)
    canvas.drawPath(this.edges)
    canvas.detachPen()
    canvas.attachBrush(this.cardBrush)
    canvas.attachPen(this.cardPen)
    for (const card of this.cards) {
      if (card.circular) {
        canvas.drawCircle(this.ui.vp2px(card.x + card.width / 2),
          this.ui.vp2px(card.y + card.height / 2), this.ui.vp2px(card.width / 2))
        continue
      }
      canvas.drawRect({ left: this.ui.vp2px(card.x), top: this.ui.vp2px(card.y),
        right: this.ui.vp2px(card.x + card.width), bottom: this.ui.vp2px(card.y + card.height) })
    }
    canvas.detachPen()
    canvas.detachBrush()
    const marker: RetainedPoint | undefined = this.verifyPoint
    if (marker !== undefined) {
      canvas.attachBrush(this.verifyBrush)
      canvas.drawCircle(this.ui.vp2px(marker.x), this.ui.vp2px(marker.y), this.ui.vp2px(8))
      canvas.detachBrush()
    }
  }
}

export class StarMapRetainedController extends NodeController {
  private root: FrameNode | null = null
  private world: StarMapWorldRenderNode | null = null
  private scene: RetainedScene | null = null
  private camera: RetainedCamera = { zoom: 1, x: 0, y: 0 }

  makeNode(ui: UIContext): FrameNode {
    const root: FrameNode = new FrameNode(ui)
    const world: StarMapWorldRenderNode = new StarMapWorldRenderNode(ui)
    this.root = root
    this.world = world
    root.getRenderNode()?.appendChild(world)
    if (this.scene !== null) world.replaceScene(this.scene)
    world.moveCamera(this.camera)
    return root
  }

  setScene(scene: RetainedScene): void {
    this.scene = scene
    this.world?.replaceScene(scene)
  }

  draws(): number { return this.world?.drawCount ?? 0 }

  setCamera(camera: RetainedCamera): void {
    this.camera = camera
    this.world?.moveCamera(camera)
  }
}
