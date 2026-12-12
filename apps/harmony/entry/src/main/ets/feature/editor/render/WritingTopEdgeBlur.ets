// 正文进入窄屏顶栏时，让原生裁切前的短带渐变；顶部以下不参与模糊。
// ArkUI 的 stop 值是 [模糊强度, 归一化位置]，位置严格递增。
const EDGE_FALLOFF_VP = 20

export function writingTopEdgeBlurStops(heightVp: number): FractionStop[] {
  const end = Math.min(0.5, EDGE_FALLOFF_VP / heightVp)
  return [[1, 0], [0.35, end * 0.5], [0, end], [0, 1]]
}
