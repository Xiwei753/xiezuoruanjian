import { AnnotationObjectRefDto } from '../../../corebridge/dto/AnnotationDtos'
import { PlatformNodeRect } from '../platform/StarMapGeometry'

export interface StarMapBacklinkRow {
  source: AnnotationObjectRefDto
  key: string
  title: string
}

interface BacklinkPlacement {
  x: number
  y: number
  width: number
  height: number
  fromX: number
  fromY: number
  toX: number
  toY: number
}

const MARGIN: number = 10
const GAP: number = 20
const ROW_HEIGHT: number = 36
const HEADING_HEIGHT: number = 38

function clamp(value: number, min: number, max: number): number {
  return Math.max(min, Math.min(max, value))
}

// Viewport-space placement. The stem and source buttons are presentation, never graph edges.
export function placeStarMapBacklinks(anchor: PlatformNodeRect | null, overview: boolean,
  width: number, height: number, count: number, overviewTop: number): BacklinkPlacement | null {
  if (count === 0 || width < 120 || height < 110) return null
  const panelWidth = Math.min(238, width - 2 * MARGIN)
  const panelHeight = Math.min(HEADING_HEIGHT + Math.min(5, count) * ROW_HEIGHT, height - 2 * MARGIN)
  if (overview) {
    return { x: MARGIN, y: clamp(overviewTop, MARGIN, height - panelHeight - MARGIN),
      width: panelWidth, height: panelHeight, fromX: 0, fromY: 0, toX: 0, toY: 0 }
  }
  if (anchor === null || anchor.x >= width || anchor.x + anchor.width <= 0 ||
      anchor.y >= height || anchor.y + anchor.height <= 0) return null
  const right = width - anchor.x - anchor.width
  const left = anchor.x
  const useRight = right >= panelWidth + GAP + MARGIN ||
    (left < panelWidth + GAP + MARGIN && right >= left)
  const fromX = clamp(useRight ? anchor.x + anchor.width : anchor.x, 0, width)
  const x = clamp(useRight ? fromX + GAP : fromX - panelWidth - GAP, MARGIN, width - panelWidth - MARGIN)
  const y = clamp(anchor.y, MARGIN, height - panelHeight - MARGIN)
  const toY = y + HEADING_HEIGHT / 2
  return { x: x, y: y, width: panelWidth, height: panelHeight, fromX: fromX,
    fromY: clamp(clamp(toY, anchor.y, anchor.y + anchor.height), 0, height),
    toX: useRight ? x : x + panelWidth, toY: toY }
}

@Component
export struct StarMapBacklinkOverlay {
  @Prop rows: StarMapBacklinkRow[] = []
  @Prop anchor: PlatformNodeRect | null = null
  @Prop overview: boolean = true
  @Prop viewportWidth: number = 0
  @Prop viewportHeight: number = 0
  @Prop overviewTop: number = MARGIN
  @Prop accent: string = ''
  @Prop surface: string = ''
  @Prop foreground: string = ''
  onOpen: (source: AnnotationObjectRefDto) => void = () => {}

  @Builder
  Horizontal(x1: number, x2: number, y: number) {
    Row().width(Math.abs(x2 - x1)).height(1)
      .position({ x: Math.min(x1, x2), y: y })
      .backgroundColor(this.accent).hitTestBehavior(HitTestMode.None)
  }

  @Builder
  BacklinkBody(placement: BacklinkPlacement) {
    if (!this.overview) {
      this.Horizontal(placement.fromX, (placement.fromX + placement.toX) / 2, placement.fromY)
      Row().width(1).height(Math.abs(placement.toY - placement.fromY))
        .position({ x: (placement.fromX + placement.toX) / 2, y: Math.min(placement.fromY, placement.toY) })
        .backgroundColor(this.accent).hitTestBehavior(HitTestMode.None)
      this.Horizontal((placement.fromX + placement.toX) / 2, placement.toX, placement.toY)
      Circle({ width: 5, height: 5 }).fill(this.accent)
        .position({ x: placement.fromX - 2.5, y: placement.fromY - 2.5 })
        .hitTestBehavior(HitTestMode.None)
    }

    Column() {
      Text(this.overview ? '链接到此星图' : '链接到此处')
        .width('100%').height(HEADING_HEIGHT).padding({ left: 12 })
        .fontColor(this.foreground).fontSize(13).fontWeight(FontWeight.Medium)
      Scroll() {
        Column() {
          ForEach(this.rows, (row: StarMapBacklinkRow) => {
            Button({ type: ButtonType.Normal, stateEffect: true }) {
              Text(row.title).width('100%').fontSize(13).fontColor(this.accent)
                .maxLines(1).textOverflow({ overflow: TextOverflow.Ellipsis })
            }
            .width('100%').height(ROW_HEIGHT)
            .padding({ left: 12, right: 8 }).backgroundColor(Color.Transparent)
            .accessibilityText(row.title)
            .onClick(() => { this.onOpen(row.source) })
          }, (row: StarMapBacklinkRow) => row.key)
        }.width('100%')
      }.layoutWeight(1).width('100%')
    }
    .width(placement.width).height(placement.height)
    .position({ x: placement.x, y: placement.y })
    .backgroundColor(this.surface).borderRadius(8).border({ width: 1, color: this.accent })
    .hitTestBehavior(HitTestMode.Block)
  }

  @Builder
  Place(placement: BacklinkPlacement | null) {
    if (placement !== null) this.BacklinkBody(placement)
  }

  build() {
    Stack({ alignContent: Alignment.TopStart }) {
      this.Place(placeStarMapBacklinks(this.anchor, this.overview, this.viewportWidth,
        this.viewportHeight, this.rows.length, this.overviewTop))
    }
    .width('100%').height('100%')
    .hitTestBehavior(HitTestMode.Transparent)
  }
}
