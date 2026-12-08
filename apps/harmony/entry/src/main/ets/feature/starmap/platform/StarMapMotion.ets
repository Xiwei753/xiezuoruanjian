/**
 * StarMapMotion — 星图节点运动逻辑纯计算模块。
 *
 * 从 StarMapScreen.ets 抽出的运动逻辑，不依赖 ArkUI 组件，不依赖 corebridge。
 * 只提供计算函数，不启动定时器；调用方应使用 ArkUI Animator 的 onFrame 逐帧回调驱动动画。
 */

// ── Motion 配置 ──────────────────────────────────────────────

/**
 * 平台运动配置接口。
 * 只保留平台实际读取的运动参数，不依赖 corebridge。
 */
export interface PlatformMotionConfig {
  /** 是否启用运动效果 */
  enabled: boolean
  /** 是否减少动画（无障碍） */
  reduceMotion: boolean
  /** 是否启用空闲漂浮 */
  idleWobbleEnabled: boolean
  /** 空闲漂浮振幅（vp） */
  idleAmplitudeVp: number
  /** 空闲漂浮周期（ms） */
  idlePeriodMs: number
  /** 拖动时节点放大倍数 */
  dragLiftScale: number
}

/**
 * 默认运动配置。
 */
export function defaultMotionConfig(): PlatformMotionConfig {
  return {
    enabled: true,
    reduceMotion: false,
    idleWobbleEnabled: true,
    idleAmplitudeVp: 2.0,
    idlePeriodMs: 4200,
    dragLiftScale: 1.04,
  }
}

// ── Idle wobble phase / amplitude ────────────────────────────

/**
 * 用 nodeId hash 算稳定 phase（弧度）。
 *
 * hash 算法：经典 DJB2 变体，`hash = hash * 31 + charCode`。
 * 结果映射到 [0, 2π) 区间，保证同一 nodeId 始终得到相同 phase。
 */
export function stablePhase(nodeId: string): number {
  let hash = 0
  for (let i = 0; i < nodeId.length; i++) {
    hash = ((hash << 5) - hash) + nodeId.charCodeAt(i)
    hash = hash & hash // Convert to 32bit integer
  }
  return (Math.abs(hash) % 360) * Math.PI / 180
}

// ── Idle wobble（progress 驱动）─────────────────────────────

/**
 * 计算节点的视觉水平偏移（idle wobble），基于动画 progress ∈ [0, 1]。
 *
 * progress 由 ArkUI Animator 的 onFrame 逐帧回调提供，每帧更新。
 * progress 直接映射到 sin 的完整周期：progress=0 → sin(phase)，progress=1 → sin(2π+phase)。
 *
 * 当 motion 未启用、idleWobble 未启用、reduceMotion 开启、或该节点正在被拖动时返回 0。
 *
 * @param nodeId         节点 ID
 * @param progress       动画进度 ∈ [0, 1]，由 Animator onFrame 提供
 * @param config         运动配置
 * @param draggingNodeId 当前正在拖动的节点 ID（空字符串表示无拖动）
 */
export function wobbleXFromProgress(
  nodeId: string,
  progress: number,
  config: PlatformMotionConfig,
  draggingNodeId: string,
): number {
  if (!config.enabled || !config.idleWobbleEnabled || config.reduceMotion || draggingNodeId === nodeId) {
    return 0
  }
  return Math.sin(progress * Math.PI * 2 + stablePhase(nodeId)) * config.idleAmplitudeVp
}

/**
 * 计算节点的视觉垂直偏移（idle wobble），基于动画 progress ∈ [0, 1]。
 * Y 方向通过 phase 偏移（+π/3）和振幅缩小（0.6x）与 X 方向区分，营造自然漂浮感。
 *
 * 使用与 X 方向相同的基频（progress × 2π），保证 Animator repeat 边界（progress 1→0）首尾连续，
 * 不会出现 Y 轴跳变。
 *
 * 当 motion 未启用、idleWobble 未启用、reduceMotion 开启、或该节点正在被拖动时返回 0。
 *
 * @param nodeId         节点 ID
 * @param progress       动画进度 ∈ [0, 1]，由 Animator onFrame 提供
 * @param config         运动配置
 * @param draggingNodeId 当前正在拖动的节点 ID（空字符串表示无拖动）
 */
export function wobbleYFromProgress(
  nodeId: string,
  progress: number,
  config: PlatformMotionConfig,
  draggingNodeId: string,
): number {
  if (!config.enabled || !config.idleWobbleEnabled || config.reduceMotion || draggingNodeId === nodeId) {
    return 0
  }
  return Math.cos(progress * Math.PI * 2 + stablePhase(nodeId) + Math.PI / 3) * config.idleAmplitudeVp * 0.6
}

// ── 辅助函数 ────────────────────────────────────────────────

/**
 * 判断当前配置下是否应该运行动画。
 * 调用方可用此函数决定是否启动 ArkUI animation 闭环。
 */
export function shouldAnimate(config: PlatformMotionConfig): boolean {
  return config.enabled && !config.reduceMotion
}
