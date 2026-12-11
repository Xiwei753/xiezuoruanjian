import { EDGE_ARROW_SIZE, edgeArrowPoints } from '../platform/StarMapGeometry'
import { NODE_CARD_PADDING, NODE_CARD_TITLE_FONT_SIZE, NODE_CARD_BODY_FONT_SIZE, NODE_CARD_BODY_PREVIEW_MAX_LINES } from '../platform/StarMapLayout'
import { LightTheme, ThemeColors } from '../../../ui/theme/HarmonyThemeAdapter'
import { ColorMetrics, DrawContext, FrameNode, NodeController, RenderNode, UIContext } from '@kit.ArkUI'
import { common2D, drawing, text } from '@kit.ArkGraphics2D'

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

// HarmonyOS regular card radius (vp), scaled with the world transform.
const RETAINED_CARD_RADIUS_VP: number = 16

export function retainedCardRadius(card: RetainedCard): number {
  const halfSide: number = Math.min(card.width, card.height) / 2
  return card.circular ? halfSide : Math.min(RETAINED_CARD_RADIUS_VP, halfSide)
}

export interface RetainedEdge {
  points: RetainedPoint[]
  dashed: boolean
  emphasis?: boolean
}

export interface RetainedPreview {
  cardId: string
  width: number
  height: number
  dots: RetainedPoint[]
  edges: RetainedPoint[][]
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
  backgroundWidth?: number
}

export interface RetainedScene {
  mapId: string
  originX: number
  originY: number
  width: number
  height: number
  cards: RetainedCard[]
  edges: RetainedEdge[]
  previews: RetainedPreview[]
  labels: RetainedLabel[]
  overviewDots?: RetainedPoint[]
}

export function retainedWorldPoint(camera: RetainedCamera, screen: RetainedPoint): RetainedPoint {
  return { x: (screen.x - camera.x) / camera.zoom, y: (screen.y - camera.y) / camera.zoom }
}

export function retainedHitCard(scene: RetainedScene, camera: RetainedCamera, screen: RetainedPoint): string {
  const p: RetainedPoint = retainedWorldPoint(camera, screen)
  for (let i: number = scene.cards.length - 1; i >= 0; i--) {
    const card: RetainedCard = scene.cards[i]
    if (p.x < card.x || p.x > card.x + card.width || p.y < card.y || p.y > card.y + card.height) continue
    if (!card.circular || Math.hypot(p.x - card.x - card.width / 2, p.y - card.y - card.height / 2)
      <= card.width / 2) return card.id
  }
  return ''
}

export function retainedZoomAt(camera: RetainedCamera, center: RetainedPoint, zoom: number): RetainedCamera {
  const anchor: RetainedPoint = retainedWorldPoint(camera, center)
  return { zoom: zoom, x: center.x - anchor.x * zoom, y: center.y - anchor.y * zoom }
}

function nativeColor(value: string): common2D.Color {
  const color: ColorMetrics = ColorMetrics.resourceColor(value)
  return { alpha: color.alpha, red: color.red, green: color.green, blue: color.blue }
}

class StarMapWorldRenderNode extends RenderNode {
  private edges: drawing.Path = new drawing.Path()
  private dashes: drawing.Path = new drawing.Path()
  private emphasizedEdges: drawing.Path = new drawing.Path()
  private emphasizedDashes: drawing.Path = new drawing.Path()
  private overviewDots: RetainedPoint[] = []
  private arrowheads: drawing.Path = new drawing.Path()
  private previews: RetainedPreview[] = []
  private cards: RetainedCard[] = []
  drawCount: number = 0
  private textPaints: RetainedTextPaint[] = []
  private readonly fonts: text.FontCollection = new text.FontCollection()
  private readonly ui: UIContext
  private readonly edgePen: drawing.Pen = new drawing.Pen()
  private readonly cardBrush: drawing.Brush = new drawing.Brush()
  private readonly cardPen: drawing.Pen = new drawing.Pen()
  private readonly dashPen: drawing.Pen = new drawing.Pen()
  private readonly emphasisPen: drawing.Pen = new drawing.Pen()
  private readonly emphasisDashPen: drawing.Pen = new drawing.Pen()
  private readonly labelBackground: drawing.Brush = new drawing.Brush()
  private foreground: common2D.Color = nativeColor(LightTheme.onSurface)
  private secondaryForeground: common2D.Color = nativeColor(LightTheme.onSurfaceVariant)
  private readonly dotBrush: drawing.Brush = new drawing.Brush()

  constructor(ui: UIContext) {
    super()
    this.ui = ui
    this.pivot = { x: 0, y: 0 }
    this.clipToFrame = false
    this.edgePen.setStrokeWidth(ui.vp2px(1.25))
    this.edgePen.setAntiAlias(true)
    this.dashPen.setStrokeWidth(ui.vp2px(1.25))
    this.dashPen.setAntiAlias(true)
    this.dashPen.setPathEffect(drawing.PathEffect.createDashPathEffect([ui.vp2px(6), ui.vp2px(4)], 0))
    this.emphasisPen.setStrokeWidth(ui.vp2px(2.5))
    this.emphasisPen.setAntiAlias(true)
    this.emphasisDashPen.setStrokeWidth(ui.vp2px(2.5))
    this.emphasisDashPen.setAntiAlias(true)
    this.emphasisDashPen.setPathEffect(drawing.PathEffect.createDashPathEffect([ui.vp2px(6), ui.vp2px(4)], 0))
    this.cardBrush.setAntiAlias(true)
    this.cardPen.setStrokeWidth(ui.vp2px(1))
    this.cardPen.setAntiAlias(true)
  }

  setColors(colors: ThemeColors): void {
    this.foreground = nativeColor(colors.onSurface)
    this.secondaryForeground = nativeColor(colors.onSurfaceVariant)
    const edge: common2D.Color = nativeColor(colors.outline)
    this.edgePen.setColor(edge)
    this.dashPen.setColor(edge)
    const emphasis: common2D.Color = nativeColor(colors.primary)
    this.emphasisPen.setColor(emphasis)
    this.emphasisDashPen.setColor(emphasis)
    this.labelBackground.setColor(nativeColor(colors.surface))
    this.dotBrush.setColor(this.secondaryForeground)
    this.cardBrush.setColor(nativeColor(colors.surfaceContainerLowest))
    this.cardPen.setColor(nativeColor(colors.outlineVariant))
  }

  replaceScene(scene: RetainedScene): void {
    this.frame = { x: 0, y: 0, width: scene.width, height: scene.height }
    this.edges = new drawing.Path()
    this.dashes = new drawing.Path()
    this.arrowheads = new drawing.Path()
    this.emphasizedEdges = new drawing.Path()
    this.emphasizedDashes = new drawing.Path()
    this.overviewDots = scene.overviewDots ?? []
    for (const edge of scene.edges) {
      const shaft: drawing.Path = edge.emphasis === true
        ? (edge.dashed ? this.emphasizedDashes : this.emphasizedEdges)
        : (edge.dashed ? this.dashes : this.edges)
      this.recordPath(shaft, edge.points)
      if (scene.overviewDots === undefined && edge.points.length > 1) {
        this.recordPath(this.arrowheads, edgeArrowPoints(edge.points, EDGE_ARROW_SIZE))
      }
    }
    this.previews = scene.previews
    this.cards = scene.cards
    this.replaceText(scene)
  }

  replaceText(scene: RetainedScene): void {
    this.textPaints = []
    for (const card of scene.cards) {
      const w: number = Math.max(1, card.width - 2 * NODE_CARD_PADDING)
      if (card.title.length > 0) {
        const title: text.Paragraph = this.layoutText(card.title, w, NODE_CARD_TITLE_FONT_SIZE, 2, true)
        this.textPaints.push({ paragraph: title, x: this.ui.vp2px(card.x + NODE_CARD_PADDING),
          y: this.ui.vp2px(card.y + (card.circular ? 13 : NODE_CARD_PADDING)), clipCard: card })
        if (!card.circular && card.body.length > 0) {
          const body: text.Paragraph = this.layoutText(card.body, w, NODE_CARD_BODY_FONT_SIZE, NODE_CARD_BODY_PREVIEW_MAX_LINES, false, this.secondaryForeground)
          this.textPaints.push({ paragraph: body, x: this.ui.vp2px(card.x + NODE_CARD_PADDING),
            y: this.ui.vp2px(card.y + NODE_CARD_PADDING + 4) + title.getHeight(), clipCard: card })
        }
      }
    }
    for (const label of scene.labels) {
      const paragraph: text.Paragraph = this.layoutText(label.value, 144, 11, 1, false, this.secondaryForeground)
      const width: number = Math.min(this.ui.vp2px(144), paragraph.getLongestLine())
      this.textPaints.push({ paragraph: paragraph, x: this.ui.vp2px(label.at.x) - width / 2,
        y: this.ui.vp2px(label.at.y) - paragraph.getHeight() / 2, backgroundWidth: width })
    }
    this.invalidate()
  }

  private recordPath(path: drawing.Path, points: RetainedPoint[]): void {
    if (points.length < 2) return
    path.moveTo(this.ui.vp2px(points[0].x), this.ui.vp2px(points[0].y))
    for (let i: number = 1; i < points.length; i++) {
      path.lineTo(this.ui.vp2px(points[i].x), this.ui.vp2px(points[i].y))
    }
  }

  private drawPreview(canvas: drawing.Canvas, card: RetainedCard, preview: RetainedPreview): void {
    const centerX: number = card.x + card.width / 2
    const centerY: number = card.y + card.height / 2 + 10
    const fit: number = Math.max(1, card.width * .58) / Math.max(1, preview.width, preview.height)
    const x: number = centerX - preview.width * fit / 2
    const y: number = centerY - preview.height * fit / 2
    const path: drawing.Path = new drawing.Path()
    for (const line of preview.edges) {
      this.recordPath(path, line.map((pt: RetainedPoint): RetainedPoint => ({
        x: x + pt.x * fit, y: y + pt.y * fit
      })))
    }
    canvas.attachPen(this.cardPen)
    canvas.drawPath(path)
    canvas.detachPen()
    canvas.attachBrush(this.dotBrush)
    for (const point of preview.dots) {
      canvas.drawCircle(this.ui.vp2px(x + point.x * fit), this.ui.vp2px(y + point.y * fit), this.ui.vp2px(1.65))
    }
    canvas.detachBrush()
  }

  private layoutText(value: string, width: number, font: number, lines: number, center: boolean,
    color: common2D.Color = this.foreground): text.Paragraph {
    const style: text.TextStyle = { fontSize: this.ui.vp2px(font), ellipsis: '…', color: color }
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
    canvas.drawPath(this.arrowheads)
    canvas.detachPen()
    canvas.attachPen(this.dashPen)
    canvas.drawPath(this.dashes)
    canvas.detachPen()
    canvas.attachPen(this.emphasisPen)
    canvas.drawPath(this.emphasizedEdges)
    canvas.detachPen()
    canvas.attachPen(this.emphasisDashPen)
    canvas.drawPath(this.emphasizedDashes)
    canvas.detachPen()
    canvas.attachBrush(this.dotBrush)
    for (const dot of this.overviewDots) {
      canvas.drawCircle(this.ui.vp2px(dot.x), this.ui.vp2px(dot.y), this.ui.vp2px(1.5))
    }
    canvas.detachBrush()
    canvas.attachBrush(this.cardBrush)
    canvas.attachPen(this.cardPen)
    for (const card of this.cards) {
      if (card.circular) {
        canvas.drawCircle(this.ui.vp2px(card.x + card.width / 2),
          this.ui.vp2px(card.y + card.height / 2), this.ui.vp2px(retainedCardRadius(card)))
        continue
      }
      const radius: number = this.ui.vp2px(retainedCardRadius(card))
      canvas.drawRoundRect(new drawing.RoundRect({ left: this.ui.vp2px(card.x), top: this.ui.vp2px(card.y),
        right: this.ui.vp2px(card.x + card.width), bottom: this.ui.vp2px(card.y + card.height) }, radius, radius))
    }
    canvas.detachPen()
    canvas.detachBrush()
    for (const preview of this.previews) {
      const card: RetainedCard | undefined = this.cards.find((item: RetainedCard): boolean => item.id === preview.cardId)
      if (card !== undefined) this.drawPreview(canvas, card, preview)
    }
    for (const paint of this.textPaints) {
      const card: RetainedCard | undefined = paint.clipCard
      if (card !== undefined) {
        canvas.save()
        canvas.clipRect({ left: this.ui.vp2px(card.x), top: this.ui.vp2px(card.y),
          right: this.ui.vp2px(card.x + card.width), bottom: this.ui.vp2px(card.y + card.height - 3) })
      }
      if (paint.backgroundWidth !== undefined) {
        const pad: number = this.ui.vp2px(3)
        canvas.attachBrush(this.labelBackground)
        canvas.drawRect({ left: paint.x - pad, top: paint.y, right: paint.x + paint.backgroundWidth + pad,
          bottom: paint.y + paint.paragraph.getHeight() })
        canvas.detachBrush()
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
  private colors: ThemeColors = LightTheme
  private camera: RetainedCamera = { zoom: 1, x: 0, y: 0 }

  makeNode(ui: UIContext): FrameNode {
    const root: FrameNode = new FrameNode(ui)
    const world: StarMapWorldRenderNode = new StarMapWorldRenderNode(ui)
    this.root = root
    this.world = world
    root.getRenderNode()?.appendChild(world)
    world.setColors(this.colors)
    if (this.scene !== null) world.replaceScene(this.scene)
    world.moveCamera(this.camera)
    return root
  }

  setScene(scene: RetainedScene): void {
    this.scene = scene
    this.world?.replaceScene(scene)
  }

  setColors(colors: ThemeColors): void {
    this.colors = colors
    this.world?.setColors(colors)
    if (this.scene !== null) this.world?.replaceText(this.scene)
  }

  draws(): number { return this.world?.drawCount ?? 0 }

  setCamera(camera: RetainedCamera): void {
    this.camera = camera
    this.world?.moveCamera(camera)
  }
}
