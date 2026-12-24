import { EDGE_ARROW_SIZE, EDGE_LABEL_FONT_SIZE, edgeArrowPoints } from '../platform/StarMapGeometry'
import { DEFAULT_NODE_RADIUS, NODE_CARD_PADDING, NODE_CARD_TITLE_FONT_SIZE, NODE_CARD_BODY_FONT_SIZE,
  NODE_CARD_BODY_PREVIEW_MAX_LINES, NODE_CARD_TITLE_MAX_LINES, NODE_CARD_TITLE_BODY_GAP, NODE_CARD_ACCENT_SIZE,
  NODE_CARD_ACCENT_GAP, NODE_CARD_TITLE_LINE_HEIGHT } from '../platform/StarMapLayout'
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
  selected: boolean
  accent: string
  title: string
  body: string
}

export interface RetainedEdge {
  points: RetainedPoint[]
  dashed: boolean
  emphasis?: boolean
}

export interface RetainedLabel {
  value: string
  at: RetainedPoint
  width: number
  emphasis: boolean
}

interface RetainedTextPaint {
  paragraph: text.Paragraph
  x: number
  y: number
  clipCard?: RetainedCard
  backgroundWidth?: number
  label?: boolean
}

export interface RetainedScene {
  width: number
  height: number
  cards: RetainedCard[]
  edges: RetainedEdge[]
  labels: RetainedLabel[]
  overviewUnit: number
  overviewDots?: RetainedPoint[]
}

function nativeColor(value: ResourceColor): common2D.Color {
  const color: ColorMetrics = ColorMetrics.resourceColor(value)
  return { alpha: color.alpha, red: color.red, green: color.green, blue: color.blue }
}

/** 单个保留层实例的段落缓存上限；按 Map 插入顺序淘汰最久未用项，保证内存有界。 */
const RETAINED_TEXT_CACHE_LIMIT: number = 2048

class StarMapWorldRenderNode extends RenderNode {
  private edges: drawing.Path = new drawing.Path()
  private dashes: drawing.Path = new drawing.Path()
  private emphasizedEdges: drawing.Path = new drawing.Path()
  private emphasizedDashes: drawing.Path = new drawing.Path()
  private overviewUnit: number = 1
  private overviewDots: RetainedPoint[] = []
  private arrowheads: drawing.Path = new drawing.Path()
  private cards: RetainedCard[] = []
  private textPaints: RetainedTextPaint[] = []
  /** 文字内容/排版参数未变化时复用已 layout 的 Paragraph，拖动时避免整图重复排版。 */
  private readonly textCache: Map<string, text.Paragraph> = new Map<string, text.Paragraph>()
  private readonly fonts: text.FontCollection = new text.FontCollection()
  private readonly ui: UIContext
  private readonly edgePen: drawing.Pen = new drawing.Pen()
  private readonly cardBrush: drawing.Brush = new drawing.Brush()
  private showLabels: boolean = true
  private readonly selectionPen: drawing.Pen = new drawing.Pen()
  private readonly accentBrush: drawing.Brush = new drawing.Brush()
  private readonly cardPen: drawing.Pen = new drawing.Pen()
  private readonly dashPen: drawing.Pen = new drawing.Pen()
  private readonly emphasisPen: drawing.Pen = new drawing.Pen()
  private readonly emphasisDashPen: drawing.Pen = new drawing.Pen()
  private readonly labelBackground: drawing.Brush = new drawing.Brush()
  private foreground: common2D.Color = nativeColor(LightTheme.onSurface)
  private secondaryForeground: common2D.Color = nativeColor(LightTheme.onSurfaceVariant)
  private primary: common2D.Color = nativeColor(LightTheme.primary)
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
    this.accentBrush.setAntiAlias(true)
    this.dotBrush.setAntiAlias(true)
    this.selectionPen.setAntiAlias(true)
    this.selectionPen.setStrokeWidth(ui.vp2px(2))
    this.selectionPen.setColor(nativeColor($r('sys.color.ohos_id_color_emphasize')))
    this.cardPen.setStrokeWidth(ui.vp2px(1))
    this.cardPen.setAntiAlias(true)
  }

  setColors(colors: ThemeColors): void {
    this.foreground = nativeColor(colors.onSurface)
    this.secondaryForeground = nativeColor(colors.onSurfaceVariant)
    const edge: common2D.Color = nativeColor(colors.outline)
    this.edgePen.setColor(edge)
    this.dashPen.setColor(edge)
    this.primary = nativeColor(colors.primary)
    const emphasis: common2D.Color = this.primary
    this.emphasisPen.setColor(emphasis)
    this.emphasisDashPen.setColor(emphasis)
    this.labelBackground.setColor(nativeColor(colors.surface))
    this.dotBrush.setColor(this.secondaryForeground)
    this.cardBrush.setColor(nativeColor(colors.surfaceContainerLowest))
    this.cardPen.setColor(nativeColor(colors.outlineVariant))
    // 颜色进入排版 key，主题变化后旧段落不再命中，直接清空以免缓存被旧主题占满。
    this.textCache.clear()
  }

  replaceScene(scene: RetainedScene): void {
    this.frame = { x: 0, y: 0, width: scene.width, height: scene.height }
    this.edges = new drawing.Path()
    this.dashes = new drawing.Path()
    this.arrowheads = new drawing.Path()
    this.emphasizedEdges = new drawing.Path()
    this.emphasizedDashes = new drawing.Path()
    this.overviewDots = scene.overviewDots ?? []
    this.overviewUnit = scene.overviewUnit
    const isOverview: boolean = scene.overviewDots !== undefined
    const width: number = this.ui.vp2px(isOverview ? 0.95 * this.overviewUnit : 1.25)
    const emphasis: number = this.ui.vp2px(isOverview ? 1.6 * this.overviewUnit : 2.5)
    this.edgePen.setStrokeWidth(width)
    this.dashPen.setStrokeWidth(width)
    this.emphasisPen.setStrokeWidth(emphasis)
    this.emphasisDashPen.setStrokeWidth(emphasis)
    for (const edge of scene.edges) {
      const shaft: drawing.Path = edge.emphasis === true
        ? (edge.dashed ? this.emphasizedDashes : this.emphasizedEdges)
        : (edge.dashed ? this.dashes : this.edges)
      this.recordPath(shaft, edge.points)
      if (scene.overviewDots === undefined && edge.points.length > 1) {
        this.recordPath(this.arrowheads, edgeArrowPoints(edge.points, EDGE_ARROW_SIZE))
      }
    }
    this.cards = scene.cards
    this.replaceText(scene)
  }

  replaceText(scene: RetainedScene): void {
    this.textPaints = []
    for (const card of scene.cards) {
      const x: number = card.x + NODE_CARD_PADDING
      const y: number = card.y + NODE_CARD_PADDING
      const w: number = Math.max(1, card.width - 2 * NODE_CARD_PADDING)
      const titleOffset: number = NODE_CARD_ACCENT_SIZE + NODE_CARD_ACCENT_GAP
      const title: text.Paragraph = this.layoutText(card.title, Math.max(1, w - titleOffset),
        NODE_CARD_TITLE_FONT_SIZE, NODE_CARD_TITLE_MAX_LINES, card.selected)
      this.textPaints.push({ paragraph: title, x: this.ui.vp2px(x + titleOffset), y: this.ui.vp2px(y), clipCard: card })
      if (card.body.length > 0) {
        const body: text.Paragraph = this.layoutText(card.body, w, NODE_CARD_BODY_FONT_SIZE,
          NODE_CARD_BODY_PREVIEW_MAX_LINES, false, this.secondaryForeground)
        this.textPaints.push({ paragraph: body, x: this.ui.vp2px(x),
          y: this.ui.vp2px(y + NODE_CARD_TITLE_BODY_GAP) + title.getHeight(), clipCard: card })
      }
    }
    for (const label of scene.labels) {
      const paragraph: text.Paragraph = this.layoutText(label.value, label.width + 3, EDGE_LABEL_FONT_SIZE,
        1, false, label.emphasis ? this.primary : this.secondaryForeground)
      const width: number = Math.min(this.ui.vp2px(label.width), paragraph.getLongestLine())
      this.textPaints.push({ paragraph: paragraph, x: this.ui.vp2px(label.at.x) - width / 2,
        y: this.ui.vp2px(label.at.y) - paragraph.getHeight() / 2, backgroundWidth: width, label: true })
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

  private layoutText(value: string, width: number, font: number, lines: number, bold: boolean,
    color: common2D.Color = this.foreground): text.Paragraph {
    const widthPx: number = this.ui.vp2px(width)
    const fontPx: number = this.ui.vp2px(font)
    const key: string = `${lines}\u001f${bold ? 1 : 0}\u001f${widthPx}\u001f${fontPx}\u001f` +
      `${color.alpha},${color.red},${color.green},${color.blue}\u001f${value}`
    const cached: text.Paragraph | undefined = this.textCache.get(key)
    if (cached !== undefined) {
      // 命中后移到队尾，作为简版 LRU 的最近使用标记。
      this.textCache.delete(key)
      this.textCache.set(key, cached)
      return cached
    }
    const style: text.TextStyle = { fontSize: this.ui.vp2px(font), ellipsis: '…', color: color, fontWeight: bold ? text.FontWeight.W700 : text.FontWeight.W500 }
    const builder: text.ParagraphBuilder = new text.ParagraphBuilder({
      maxLines: lines, align: text.TextAlign.START, textStyle: style
    }, this.fonts)
    builder.pushStyle(style)
    builder.addText(value)
    const paragraph: text.Paragraph = builder.build()
    paragraph.layoutSync(widthPx)
    if (this.textCache.size >= RETAINED_TEXT_CACHE_LIMIT) {
      const oldest: string | undefined = this.textCache.keys().next().value
      if (oldest !== undefined) this.textCache.delete(oldest)
    }
    this.textCache.set(key, paragraph)
    return paragraph
  }

  moveCamera(camera: RetainedCamera): void {
    this.scale = { x: camera.zoom, y: camera.zoom }
    // RenderNode translation crosses directly into RenderService pixel coordinates.
    this.translation = { x: this.ui.vp2px(camera.x), y: this.ui.vp2px(camera.y) }
  }

  setLabelVisibility(visible: boolean): void {
    if (visible === this.showLabels) return
    this.showLabels = visible
    this.invalidate()
  }

  draw(context: DrawContext): void {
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
      canvas.drawCircle(this.ui.vp2px(dot.x), this.ui.vp2px(dot.y), this.ui.vp2px(1.65 * this.overviewUnit))
    }
    canvas.detachBrush()
    for (const card of this.cards) {
      const radius: number = this.ui.vp2px(Math.min(DEFAULT_NODE_RADIUS, card.width / 2, card.height / 2))
      canvas.attachBrush(this.cardBrush)
      canvas.attachPen(card.selected ? this.selectionPen : this.cardPen)
      canvas.drawRoundRect(new drawing.RoundRect({ left: this.ui.vp2px(card.x), top: this.ui.vp2px(card.y),
        right: this.ui.vp2px(card.x + card.width), bottom: this.ui.vp2px(card.y + card.height) }, radius, radius))
      canvas.detachPen()
      canvas.detachBrush()
      this.accentBrush.setColor(nativeColor(card.accent))
      canvas.attachBrush(this.accentBrush)
      canvas.drawCircle(this.ui.vp2px(card.x + NODE_CARD_PADDING + NODE_CARD_ACCENT_SIZE / 2),
        this.ui.vp2px(card.y + NODE_CARD_PADDING + NODE_CARD_TITLE_LINE_HEIGHT / 2),
        this.ui.vp2px(NODE_CARD_ACCENT_SIZE / 2))
      canvas.detachBrush()
    }
    for (const paint of this.textPaints) {
      if (paint.label === true && !this.showLabels) continue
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
  private world: StarMapWorldRenderNode | null = null
  private scene: RetainedScene | null = null
  private colors: ThemeColors = LightTheme
  private showLabels: boolean = true
  private camera: RetainedCamera = { zoom: 1, x: 0, y: 0 }

  makeNode(ui: UIContext): FrameNode {
    const root: FrameNode = new FrameNode(ui)
    const world: StarMapWorldRenderNode = new StarMapWorldRenderNode(ui)
    this.world = world
    root.getRenderNode()?.appendChild(world)
    world.setColors(this.colors)
    world.setLabelVisibility(this.showLabels)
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

  setLabelVisibility(visible: boolean): void {
    if (this.showLabels === visible) return
    this.showLabels = visible
    this.world?.setLabelVisibility(visible)
  }

  setCamera(camera: RetainedCamera): void {
    this.camera = camera
    this.world?.moveCamera(camera)
  }
}
