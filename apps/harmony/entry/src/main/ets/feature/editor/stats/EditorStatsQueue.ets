// EditorStatsQueue.ets — 写作统计上报队列（Issue #829 评论 #5995146525 第 5 项起）。
//
// 这一层做两件事，它们各有独立生命周期：
// 1. 统计发送：编辑字数事件和实测写作片段交给进程级 `StatsWriteActor`（本模块内的
//    单例）串行送出；统计条目有界（积压时丢最旧一条，记成一次有界缺口事实，不再
//    永久阻塞后续统计查询）。发送失败的原事件与稳定 eventId 只保留在这份 actor 的
//    `failed` 里，不归任何 WritingScreen 所有（Issue #1069 复审 #7250901967）。
// 2. 正文证明事实：带逐字 changes 的编辑事务原始事实按 eventId + revision 有序保留，
//    保存时整批冻结交给 Core 生成证明批次，随正文一次提交；只有正文回执确认（ack）
//    才释放对应事实。统计发送失败/积压/丢弃都不影响这批事实，也不决定正文是否落盘。
//    带 changes 的统计与证明由 journal 决议后一次写入；没有 changes 的事件没有
//    可回放证明，统计作为真实统计事件进入共享 actor。
//
// Issue #981 复核：两类事实必须共用同一条进程级统计写入链，不能各自维护提交链，
// 否则统计页可能在字数事件之后、计时片段之前读到半套数据。页面销毁只结束自己的
// 编辑会话与证明事实，不能销毁统计 actor 的失败记录与重试入口。
//
// 平台端只透传编辑事实（cause + contentDelta），source 分类（HumanTyped / Pasted /
// Deleted / Unknown）由 Core 的 record_editor_change_stats 决定，这里不猜也不拼 source 字符串。
// 设备身份（deviceId）同样由 Core 自己读/建：早期版本在页面字段初始化时读
// settings.statsDeviceId，那时 loadSettings() 还没跑，拿到的是 null，于是所有 Harmony 统计
// 都写进了同一个 'unknown' 设备桶，且因为是 readonly 再也改不回来。
//
// 串行调度、drain 粒度、barrier 等待条件都在 stats_drain_loop.ts（纯 .ts，可被 Node 单测
// 直接加载真实代码）。之所以要拆开：ArkTS 不允许 .ts import .ets（编译期报 10605999），
// 调度逻辑留在 .ets 里就没法写回归测试，只能写和生产代码分叉的镜像实现。
//
// 早期版本踩过的坑，保留在这里避免以后又走回去：
// - 只在保存时拿整章 old/new 文本比一次：默认自动保存 30 秒，这 30 秒内真实敲的字不形成
//   任何实时事件；而且 Core 的旧启发式「净增 > 20 就当 paste」会把连续敲 30 个字误判成粘贴。
// - flush 等「整轮队列清空」：保存期间用户继续输入，一次自动保存可能永远等不到。
//   现在保存只冻结自己的 proof barrier，不 await 统计成功。
// - drain 一次吃完整个队列：barrier 早就完成了也还在等后面的 seq（#5997254152 第 2 项）。
// - 证明事件跟着统计队列一起被 MAX_QUEUE_SIZE 丢弃（Issue #1069 之前的语义）：
//   统计失败本来就不该阻止正文落盘，证明事实必须保留到正文回执确认。

import { EditorChange, EditorChangeStatsInput, EditorTransactionCause } from '../../../corebridge/dto/EditorDtos'
import { WritingActivitySegmentInput } from '../../../corebridge/dto/StatsDtos'
import { IWriterCoreBridge } from '../../../corebridge/IWriterCoreBridge'
import { StatsWriteBarrierRegistry } from '../../../corebridge/stats/StatsWriteBarrier'
import { SerialStatsDrain } from './stats_drain_loop'

enum QueuedStatsKind {
  EditorChange = 0,
  ActivitySegment = 1
}

/** 队列里一条待写命令：seq 交给调度层分配，业务字段由本队列持有。 */
interface QueuedStatsWrite {
  seq: number
  kind: QueuedStatsKind
  projectId: string
  volumeId: string
  chapterId: string
  eventId: string
  // 只有不带逐字 changes 的老格式编辑事件才走统计 drain；带 changes 的事件
  // 统计与证明都由正文 journal 提交，不再生成空统计任务。
  editorInput: EditorChangeStatsInput | null
  segment: WritingActivitySegmentInput | null
}

// 正文证明事实：按 eventId + revision 有序保留到正文回执确认。
// 与统计条目分开存放 —— 统计队列有界且会丢最旧一条，证明事实不能跟着丢。
// seq 是独立的证明序号，与统计 drain 的 seq 不共享水位。
interface PendingProofFact {
  seq: number
  eventId: string
  projectId: string
  volumeId: string
  chapterId: string
  // 与统计发送共用同一份输入对象：同一事件只有一份待提交事实。
  input: EditorChangeStatsInput
}

/**
 * 进程级统计写入 actor。
 *
 * `SerialStatsDrain` 的 pending/failed/重试任务必须跨 WritingScreen 实例存活：
 * 一次短暂 Core 写入失败后，原命令与稳定 eventId 留在这里，下一次页面进入、
 * 统计页查询或关闭刷新继续重试；页面销毁不能带走任何待写统计
 * （Issue #1069 复审 #7250901967）。
 */
class StatsWriteActor {
  private static instance: StatsWriteActor | null = null
  private readonly drain: SerialStatsDrain<QueuedStatsWrite>
  private readonly barrierFlusher: () => Promise<boolean>

  static getInstance(bridge: IWriterCoreBridge): StatsWriteActor {
    if (StatsWriteActor.instance === null) {
      StatsWriteActor.instance = new StatsWriteActor(bridge)
    }
    return StatsWriteActor.instance
  }

  private constructor(bridge: IWriterCoreBridge) {
    this.barrierFlusher = (): Promise<boolean> => this.flushThrough(this.currentSeq())
    this.drain = new SerialStatsDrain<QueuedStatsWrite>(
      (item: QueuedStatsWrite): Promise<boolean> => {
        if (item.kind === QueuedStatsKind.ActivitySegment) {
          const segment = item.segment
          if (segment === null) {
            return Promise.resolve(false)
          }
          return bridge.recordWritingActivitySegment(segment).then((res) => res.success)
        }
        const input = item.editorInput
        if (input === null) {
          return Promise.resolve(false)
        }
        // 这里 await 的 Promise 背后是 Node-API async work：Rust 调用跑在线程池，
        // 磁盘 I/O 不在 ArkUI 主线程上。串行保证同时只有一条在飞。
        // 只有不带 changes 的老格式编辑事件会到这里；带 changes 的统计与证明
        // 由正文 journal 一次写入，不会再为同一 eventId 保留第二条统计事实。
        return bridge.recordEditorChangeStats(input).then((res) => res.success)
      }
    )
    // 只注册一次全局 flusher：统计页查询等待这份 actor；页面生命周期不解除它。
    StatsWriteBarrierRegistry.getInstance().register(this.barrierFlusher)
  }

  enqueueEditorChange(input: EditorChangeStatsInput, projectId: string, volumeId: string,
    chapterId: string, eventId: string): void {
    this.drain.enqueue({
      seq: 0, // 占位：入队时由调度层从账本分配并覆盖
      kind: QueuedStatsKind.EditorChange,
      projectId: projectId,
      volumeId: volumeId,
      chapterId: chapterId,
      eventId: eventId,
      editorInput: input,
      segment: null
    })
  }

  enqueueActivitySegment(segment: WritingActivitySegmentInput): void {
    this.drain.enqueue({
      seq: 0,
      kind: QueuedStatsKind.ActivitySegment,
      projectId: segment.projectId,
      volumeId: segment.volumeId,
      chapterId: segment.chapterId,
      eventId: segment.eventId,
      editorInput: null,
      segment: segment
    })
  }

  currentSeq(): number {
    return this.drain.currentSeq()
  }

  async flushThrough(barrier: number): Promise<boolean> {
    const clean: boolean = await this.drain.flushThrough(barrier)
    const gap = this.drain.takeStatsGap()
    if (gap !== null) {
      console.warn(`[EditorStatsQueue] 统计缺口：${gap.count} 条事件因积压未写入`
        + `（seq ${gap.firstSeq}-${gap.lastSeq}），本次查询只覆盖 Core 已持久化数据`)
    }
    return clean
  }

  dropped(): number {
    return this.drain.dropped()
  }
}

export class EditorStatsQueue {
  private readonly platform: string
  // 统计写入 actor 是进程级单例；本对象只持有编辑会话自己的证明事实。
  private readonly statsWriter: StatsWriteActor
  // 待提交的正文证明事实：只有正文回执确认过的 eventId 才从这里移除。
  // 与统计队列的有界积压/失败完全解耦，保存路径也不读统计屏障。
  private pendingProofFacts: PendingProofFact[] = []
  // 独立的证明序号：只给保存路径当 proofBarrier，不与统计 drain 的完成水位合并，
  // 否则给证明事件借统计 seq 会让 completedSeq 越过尚未写完的较早统计事件。
  private proofSeq: number = 0

  constructor(bridge: IWriterCoreBridge, platform: string) {
    this.platform = platform
    this.statsWriter = StatsWriteActor.getInstance(bridge)
    // 编辑页重新进入时主动重试共享 actor 里此前失败的事件；稳定 eventId 由 Core
    // 幂等去重，失败项仍留在 actor，不依赖上一页对象存活（#7250901967）。
    void this.statsWriter.flushThrough(this.statsWriter.currentSeq()).catch((): void => {
      console.warn('[EditorStatsQueue] 重试共享统计队列失败，事件仍保留在 actor')
    })
  }

  /**
   * 编辑事务发生后调用。入队是纯内存操作，不跨 NAPI、不 await，
   * 所以 state listener 调它不会阻塞编辑主链。
   */
  enqueueChange(projectId: string, volumeId: string, chapterId: string,
    cause: EditorTransactionCause, insertedChars: number, deletedChars: number,
    eventId: string, occurredAtMs: number,
    changes: EditorChange[] = [], sessionId: string = '',
    baseRevision: number = 0, newRevision: number = 0,
    oldSelectionAnchor: number = 0, oldSelectionHead: number = 0,
    newSelectionAnchor: number = 0, newSelectionHead: number = 0,
    baselineText: string = '', beforeTextSha256: string = '', afterTextSha256: string = ''): void {
    // 纯光标移动 / 选区变化：Core 那侧也不落盘，这里直接不进队列。
    if (insertedChars <= 0 && deletedChars <= 0) {
      return
    }
    // 统计事件必须带章节上下文，否则 Core 归不到 per_chapter 维度。
    if (chapterId.length === 0) {
      return
    }

    // 同一份输入只构造一份：带 changes 时它是证明批次来源；不带 changes 时
    // 它是真正的统计事件。
    const input: EditorChangeStatsInput = {
      platform: this.platform,
      projectId: projectId,
      volumeId: volumeId,
      chapterId: chapterId,
      cause: cause,
      insertedChars: insertedChars,
      deletedChars: deletedChars,
      eventId: eventId,
      occurredAtMs: occurredAtMs,
      changes: changes,
      sessionId: sessionId,
      baselineText: baselineText,
      baseRevision: baseRevision,
      newRevision: newRevision,
      oldSelectionAnchor: oldSelectionAnchor,
      oldSelectionHead: oldSelectionHead,
      newSelectionAnchor: newSelectionAnchor,
      newSelectionHead: newSelectionHead,
      beforeTextSha256: beforeTextSha256,
      afterTextSha256: afterTextSha256
    }
    // 带逐字 changes 的正常编辑：证明随正文 journal 提交，统计也由同一批次写入，
    // 不再生成一条会被 Core 直接丢弃的空统计任务（Issue #1069 评论 #7250757624）。
    if (changes.length > 0) {
      this.proofSeq += 1
      this.pendingProofFacts.push({
        seq: this.proofSeq,
        eventId: eventId,
        projectId: projectId,
        volumeId: volumeId,
        chapterId: chapterId,
        input: input
      })
      return
    }
    // 没有 changes 的老格式编辑事件没有可回放证明，仍作为真实统计事件入队。
    this.statsWriter.enqueueEditorChange(input, projectId, volumeId, chapterId, eventId)
  }

  /** Issue #981：实测写作片段与编辑字数事件进入同一串行队列，稳定 eventId 由平台预先固定。 */
  enqueueActivitySegment(segment: WritingActivitySegmentInput): void {
    if (segment.sessionId.length === 0 || (segment.chapterId ?? '').length === 0) {
      return
    }
    this.statsWriter.enqueueActivitySegment(segment)
  }

  /**
   * 当前统计 drain 入队过的最后一个序号。
   *
   * 只用于统计读取与页面关闭时的统计 flush；正文保存的证明上界是
   * {@link proofCurrentSeq}，两者水位独立（Issue #1069 评论 #7250757624）。
   */
  currentSeq(): number {
    return this.statsWriter.currentSeq()
  }

  /**
   * 当前证明事实的最后一个序号（保存路径的 proofBarrier 上界）。
   *
   * 带 changes 的编辑事务不进入统计 drain，因此证明序号必须独立维护；
   * 否则借用统计 seq 会让统计 completedSeq 越过尚未写完的较早统计事件。
   */
  proofCurrentSeq(): number {
    return this.proofSeq
  }

  /**
   * 冻结到 barrier 为止、属于该章节的正文证明事实（按证明序号，即入队顺序）。
   *
   * 只包含带逐字 changes、可回放成证明的编辑事务；没有 changes 的事件没有证明，
   * 其统计走普通统计 drain。保存请求把这份冻结输入交给 Core 生成
   * `ChapterProofProjection` 批次，再随正文一起提交。冻结不会移除事实：
   * 保存失败/重试时重取同一批，只有正文回执确认之后才由
   * {@link acknowledgeProofEvents} 释放。
   *
   * 统计发送失败、积压丢弃或有界队列的 `shift()` 都不会让这里少一条事实。
   */
  freezeProofBatchThrough(barrier: number, projectId: string, volumeId: string,
    chapterId: string): EditorChangeStatsInput[] {
    const inputs: EditorChangeStatsInput[] = []
    for (let i = 0; i < this.pendingProofFacts.length; i++) {
      const fact = this.pendingProofFacts[i]
      if (fact.seq <= barrier && fact.projectId === projectId
        && fact.volumeId === volumeId && fact.chapterId === chapterId) {
        inputs.push(fact.input)
      }
    }
    return inputs
  }

  /**
   * 正文 durable 回执确认后，只移除这次请求实际提交的 event ID 及其输入副本。
   * 未确认事件继续保留；旧会话/其他章节的 ID 不受影响。
   */
  acknowledgeProofEvents(eventIds: string[]): void {
    if (eventIds.length === 0) {
      return
    }
    const acknowledged: Set<string> = new Set<string>()
    for (let i = 0; i < eventIds.length; i++) {
      acknowledged.add(eventIds[i])
    }
    const remaining: PendingProofFact[] = []
    for (let i = 0; i < this.pendingProofFacts.length; i++) {
      const fact = this.pendingProofFacts[i]
      if (!acknowledged.has(fact.eventId)) {
        remaining.push(fact)
      }
    }
    this.pendingProofFacts = remaining
  }

  /**
   * 章节已被 Core 删除：丢弃该章节再也不会被提交的证明事实。
   * 只按精确路径丢弃，别的章节（含同卷兄弟章节）的事实原样保留。
   */
  discardProofFacts(projectId: string, volumeId: string, chapterId: string): void {
    const remaining: PendingProofFact[] = []
    for (let i = 0; i < this.pendingProofFacts.length; i++) {
      const fact = this.pendingProofFacts[i]
      if (fact.projectId !== projectId || fact.volumeId !== volumeId
        || fact.chapterId !== chapterId) {
        remaining.push(fact)
      }
    }
    this.pendingProofFacts = remaining
  }

  /**
   * 等到 barrier（含）之前入队的统计都已被 Core 处理完。
   *
   * 只服务统计读取（统计页/回放前的写入屏障）与页面关闭时的尾部刷新；
   * **正文保存不依赖它**：证明事实由 {@link freezeProofBatchThrough} 单独冻结，
   * 统计失败或积压不影响正文落盘。语义见 SerialStatsDrain.flushThrough。
   *
   * Issue #1069 复审 P2：积压丢弃是终态缺口，不再让所有查询永久 STATS_WRITE_PENDING。
   * 这里在第一次看到新缺口时记录一次“统计不完整”事实（范围/数量），之后查询照常
   * 读取 Core 已有真实数据。
   */
  async flushThrough(barrier: number): Promise<boolean> {
    return this.statsWriter.flushThrough(barrier)
  }

  /**
   * 因积压上限丢弃过多少条统计。正常应恒为 0，非 0 说明 Core 侧持续写失败。
   * 丢弃的只是统计条目，证明事实仍保留到正文回执确认。
   */
  dropped(): number {
    return this.statsWriter.dropped()
  }
}
