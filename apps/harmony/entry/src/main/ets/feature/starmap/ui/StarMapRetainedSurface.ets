import { NODE_CARD_PADDING, NODE_CARD_TITLE_FONT_SIZE, NODE_CARD_BODY_FONT_SIZE, NODE_CARD_BODY_PREVIEW_MAX_LINES } from '../platform/StarMapLayout'
import { DrawContext, FrameNode, NodeController, RenderNode, UIContext } from '@kit.ArkUI'
import { drawing, text } from '@kit.ArkGraphics2D'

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
  title: string
  body: string
}

export interface RetainedLabel {
  value: string
  at: RetainedPoint
}

interface RetainedTextPaint {
  paragraph: text.Paragraph
  x: number
  y: number
  clipCard?: RetainedCard
}

export interface RetainedScene {
  width: number
  height: number
  cards: RetainedCard[]
  edges: RetainedPoint[][]
  labels: RetainedLabel[]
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
  private textPaints: RetainedTextPaint[] = []
  private readonly fonts: text.FontCollection = new text.FontCollection()
  private readonly ui: UIContext
  private readonly edgePen: drawing.Pen = new drawing.Pen()
  private readonly cardBrush: drawing.Brush = new drawing.Brush()
  private readonly cardPen: drawing.Pen = new drawing.Pen()

  constructor(ui: UIContext) {
    super()
    this.ui = ui
    this.pivot = { x: 0, y: 0 }
    this.clipToFrame = false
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
    this.textPaints = []
    for (const card of scene.cards) {
      const w: number = Math.max(1, card.width - 2 * NODE_CARD_PADDING)
      if (card.title.length > 0) {
        const title: text.Paragraph = this.layoutText(card.title, w, NODE_CARD_TITLE_FONT_SIZE, 2, true)
        this.textPaints.push({ paragraph: title, x: this.ui.vp2px(card.x + NODE_CARD_PADDING),
          y: this.ui.vp2px(card.y + (card.circular ? 13 : NODE_CARD_PADDING)), clipCard: card })
        if (!card.circular && card.body.length > 0) {
          const body: text.Paragraph = this.layoutText(card.body, w, NODE_CARD_BODY_FONT_SIZE, NODE_CARD_BODY_PREVIEW_MAX_LINES, false)
          this.textPaints.push({ paragraph: body, x: this.ui.vp2px(card.x + NODE_CARD_PADDING),
            y: this.ui.vp2px(card.y + NODE_CARD_PADDING + 4) + title.getHeight(), clipCard: card })
        }
      }
    }
    for (const label of scene.labels) {
      const paragraph: text.Paragraph = this.layoutText(label.value, 144, 11, 1, true)
      this.textPaints.push({ paragraph: paragraph, x: this.ui.vp2px(label.at.x - 72),
        y: this.ui.vp2px(label.at.y - 8) })
    }
    this.invalidate()
  }

  private layoutText(value: string, width: number, font: number, lines: number, center: boolean): text.Paragraph {
    const style: text.TextStyle = { fontSize: this.ui.vp2px(font), ellipsis: '…',
      color: { alpha: 255, red: 26, green: 42, blue: 62 } }
    const builder: text.ParagraphBuilder = new text.ParagraphBuilder({
      maxLines: lines, align: center ? text.TextAlign.CENTER : text.TextAlign.START, textStyle: style
    }, this.fonts)
    builder.pushStyle(style)
    builder.addText(value)
    const paragraph: text.Paragraph = builder.build()
    paragraph.layoutSync(this.ui.vp2px(width))
    return paragraph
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
    for (const paint of this.textPaints) {
      const card: RetainedCard | undefined = paint.clipCard
      if (card !== undefined) {
        canvas.save()
        canvas.clipRect({ left: this.ui.vp2px(card.x), top: this.ui.vp2px(card.y),
          right: this.ui.vp2px(card.x + card.width), bottom: this.ui.vp2px(card.y + card.height - 3) })
      }
      paint.paragraph.paint(canvas, paint.x, paint.y)
      if (card !== undefined) canvas.restore()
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
