import { EDGE_LABEL_FONT_SIZE } from '../platform/StarMapGeometry'
import { NodeTextHeightMeasure, PlatformPoint } from '../platform/StarMapLayout'

export function starMapCardTextMeasure(ui: UIContext): NodeTextHeightMeasure {
  return (value: string, fontSize: number, lineHeight: number, maxWidth: number,
    maxLines: number, fontWeight: number): number => {
    if (value.length === 0 || maxWidth <= 0) return 0
    const size: SizeOptions = ui.getMeasureUtils().measureTextSize({
      textContent: value, constraintWidth: maxWidth, fontSize: fontSize,
      lineHeight: lineHeight, maxLines: maxLines, fontWeight: fontWeight
    })
    return ui.px2vp(Number(size.height))
  }
}

export function starMapEdgeLabelMeasure(ui: UIContext, label: string | null): PlatformPoint {
  if (label === null || label.length === 0) return { x: 0, y: 0 }
  const size: SizeOptions = ui.getMeasureUtils().measureTextSize({
    textContent: label, fontFamily: 'sans-serif', fontSize: EDGE_LABEL_FONT_SIZE
  })
  return { x: ui.px2vp(Number(size.width)), y: ui.px2vp(Number(size.height)) }
}
