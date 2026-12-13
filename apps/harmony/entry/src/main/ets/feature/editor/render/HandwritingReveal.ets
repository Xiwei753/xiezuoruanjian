import { PathShape } from '@kit.ArkUI'
import { text } from '@kit.ArkGraphics2D'
import { NativeCoreModule } from '../../../corebridge/native/NativeCoreModule'
import { EditorFontFile } from '../../../platform/font/EditorFontFile'
import { isIsolatedNativeGlyph } from '../../../platform/font/impl/api26/NativeGlyphRange'
import { CommittedInk } from '../input/NativeRichEditorBridge'

const PLAY_MS: number = 190
const MAX_GLYPHS: number = 8

type InkFrame = number[][][]

interface GlyphReveal {
  unitsPerEm: number
  bounds: number[]
  frames: InkFrame[]
}

interface RevealEnvelope {
  success: boolean
  data?: GlyphReveal | null
}

export interface GlyphRange {
  start: number
  end: number
  reveal: GlyphReveal
}

interface ClipTile {
  left: number
  top: number
  right: number
  bottom: number
}

interface PlacedInk {
  tile: ClipTile
  x: number
  baseline: number
  scale: number
  frames: InkFrame[]
}

const core = new NativeCoreModule()

export async function getHandwritingRanges(family: string, ink: CommittedInk): Promise<GlyphRange[]> {
  const path = EditorFontFile.sourceForFamily(family)
  if (path.length === 0 || /[\r\n]/.test(ink.text)) {
    return []
  }
  const result: GlyphRange[] = []
  const native = core.getNativeModule()
  const jobs: Promise<string>[] = []
  const ends: number[] = []
  for (let i = 0; i < ink.text.length;) {
    const scalar = ink.text.codePointAt(i)
    if (scalar === undefined) {
      return []
    }
    // 长编辑（输入法整句上屏、整段替换/删除）也只给前 MAX_GLYPHS 个字形生成
    // 墨迹范围：其余字符已由本帧正文一次性换行显示，不再逐个字形绘制，也不
    // 整步丢弃。range 只覆盖前缀，place() 仍按同一份正文索引定位，不会错位。
    if (jobs.length === MAX_GLYPHS) {
      break
    }
    i += scalar > 0xffff ? 2 : 1
    ends.push(ink.start + i)
    jobs.push(native.nativeHandwritingReveal(path, family, scalar))
  }
  const values = await Promise.all(jobs)
  for (let i = 0; i < values.length; i++) {
    const envelope = JSON.parse(values[i]) as RevealEnvelope
    const reveal = envelope.data
    if (envelope.success && reveal !== undefined && reveal !== null) {
      result.push({ start: i === 0 ? ink.start : ends[i - 1], end: ends[i], reveal: reveal })
    }
  }
  return result
}

function place(layout: LayoutManager, range: GlyphRange, family: string,
  width: number, height: number): PlacedInk | null {
  if (!isIsolatedNativeGlyph(layout, range.start, range.end)) {
    return null
  }
  const boxes = layout.getRectsForRange({ start: range.start, end: range.end },
    text.RectWidthStyle.TIGHT, text.RectHeightStyle.TIGHT)
  if (boxes.length !== 1 || boxes[0].direction !== text.TextDirection.LTR) {
    return null
  }
  const rect = boxes[0].rect
  let low = 0
  let high = layout.getLineCount() - 1
  while (low <= high) {
    const mid = Math.floor((low + high) / 2)
    const line = layout.getLineMetrics(mid)
    if (range.start < line.startIndex) {
      high = mid - 1
    } else if (range.end > line.endIndex) {
      low = mid + 1
    } else {
      // ArkUI's run map can retain paragraph-relative keys. The plain-text
      // editor uses one family/size per line; skip mixed font runs altogether.
      let em = 0
      let uniform = true
      line.runMetrics.forEach((run: text.RunMetrics): void => {
        const size = run.textStyle.fontSize ?? 0
        if (run.textStyle.fontFamilies?.includes(family) !== true || size <= 0 || (em > 0 && size !== em)) {
          uniform = false
        }
        em = size
      })
      if (!uniform || em <= 0 || line.baseline < rect.top || line.baseline > rect.bottom) {
        return null
      }
      const scale = em / range.reveal.unitsPerEm
      const bounds = range.reveal.bounds
      const tile: ClipTile = {
        left: rect.left + bounds[0] * scale - 1,
        top: line.baseline - bounds[3] * scale - 1,
        right: rect.left + bounds[2] * scale + 1,
        bottom: line.baseline - bounds[1] * scale + 1
      }
      // Reject overhanging or clipped glyphs instead of masking pixels owned by
      // a neighbouring cluster, the next line, or the editor's scrollbar.
      if (tile.left < Math.max(0, rect.left) || tile.right > Math.min(width, rect.right) ||
          tile.top < Math.max(0, rect.top) || tile.bottom > Math.min(height, rect.bottom)) {
        return null
      }
      return { tile: tile, x: rect.left, baseline: line.baseline, scale: scale, frames: range.reveal.frames }
    }
  }
  return null
}

function xy(x: number, y: number): string {
  return `${x.toFixed(2)} ${y.toFixed(2)}`
}

// Physical-pixel SVG commands. Outer viewport and each hole use opposite
// winding. Visible stroke contours retain Core's non-zero winding fill.
export function handwritingClip(layout: LayoutManager, ranges: GlyphRange[], family: string,
  width: number, height: number, elapsedMs: number): PathShape | undefined {
  return handwritingClipAtProgress(layout, ranges, family, width, height, elapsedMs / PLAY_MS)
}

export function handwritingClipAtProgress(layout: LayoutManager, ranges: GlyphRange[], family: string,
  width: number, height: number, progress: number): PathShape | undefined {
  if (progress >= 1 || width <= 0 || height <= 0) {
    return undefined
  }
  const glyphs: PlacedInk[] = []
  for (const range of ranges) {
    const glyph = place(layout, range, family, width, height)
    if (glyph !== null && !glyphs.some((other: PlacedInk): boolean =>
      glyph.tile.left < other.tile.right && glyph.tile.right > other.tile.left &&
      glyph.tile.top < other.tile.bottom && glyph.tile.bottom > other.tile.top)) {
      glyphs.push(glyph)
    }
  }
  if (glyphs.length === 0) {
    return undefined
  }
  let path = `M0 0L${xy(width, 0)}L${xy(width, height)}L${xy(0, height)}Z`
  for (const glyph of glyphs) {
    const box = glyph.tile
    path += `M${xy(box.left, box.top)}L${xy(box.left, box.bottom)}L${xy(box.right, box.bottom)}L${xy(box.right, box.top)}Z`
    const frame = glyph.frames[Math.floor(Math.max(0, progress) * glyph.frames.length)]
    for (const contour of frame) {
      for (let i = 0; i < contour.length; i++) {
        path += (i === 0 ? 'M' : 'L') + xy(
          glyph.x + contour[i][0] * glyph.scale, glyph.baseline - contour[i][1] * glyph.scale)
      }
      path += 'Z'
    }
  }
  return new PathShape({ commands: path })
}
