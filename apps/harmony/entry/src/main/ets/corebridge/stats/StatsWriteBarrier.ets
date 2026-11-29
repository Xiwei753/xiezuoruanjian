// StatsWriteBarrier.ets — Issue #981 进程级统计写入屏障。
//
// 编辑字数事件和实测写作片段由 EditorStatsQueue 内的进程级 StatsWriteActor 串行
// 写入 Core；统计页可能由另一个页面、另一个 NativeStatsBridge 实例发起查询。读取前
// 必须等待查询时刻之前已入队的全部写入完成，否则会读到半套字数/时长。
//
// 这里只保存“把队列刷到当前序号”的回调，不持有页面或 UI 状态。查询时等待
// 当时注册的全部调用方成功；仍可重试的失败项保留在共享 actor 里由后续查询重试。
// Issue #1069 复审 #7250901967：统计写入 actor 是进程级单例，flusher 只注册一次，
// 页面销毁不解除绑定；否则一次短暂写入失败后，页面对象连同 failed/eventId 一起消失，
// 写作时长与老格式统计就永远不再重试。

export type StatsWriteFlusher = () => Promise<boolean>

export class StatsWriteBarrierRegistry {
  private static instance: StatsWriteBarrierRegistry | null = null
  private readonly flushers: StatsWriteFlusher[] = []

  static getInstance(): StatsWriteBarrierRegistry {
    if (StatsWriteBarrierRegistry.instance === null) {
      StatsWriteBarrierRegistry.instance = new StatsWriteBarrierRegistry()
    }
    return StatsWriteBarrierRegistry.instance
  }

  register(flusher: StatsWriteFlusher): void {
    if (this.flushers.indexOf(flusher) < 0) {
      this.flushers.push(flusher)
    }
  }

  /**
   * 对每个已注册队列快照当前序号并等待写完。快照之后的新的写入不属于本次查询，
   * 不会让查询无限等待。
   */
  async awaitCurrentWrites(): Promise<boolean> {
    const snapshot: StatsWriteFlusher[] = this.flushers.slice()
    let clean: boolean = true
    for (const flusher of snapshot) {
      try {
        const result: boolean = await Promise.resolve(flusher())
        if (!result) {
          clean = false
        }
      } catch (e) {
        clean = false
      }
    }
    return clean
  }
}
