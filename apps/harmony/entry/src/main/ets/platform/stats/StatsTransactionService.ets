// StatsTransactionService — 统计查询与缓存事务，位于平台事务层。
//
// UI 只负责展示与交互；这里统一封装 Core 统计桥、请求序号过滤、区间热力图预取和快照缓存。
// 同步内容变化由 UI 调用 clearCaches() 显式失效。

import { NativeStatsBridge, StatsExplorerRequestResult } from '../../corebridge/native/NativeStatsBridge'
import { NativeCoreModule } from '../../corebridge/native/NativeCoreModule'
import { ResultEnvelope } from '../../corebridge/dto/ResultEnvelope'
import {
  WritingStatsExplorer,
  WritingStatsHeatmap,
  WritingStatsHeatmapDay
} from '../../corebridge/dto/StatsDtos'

export interface PeriodHeatmapCacheEntry {
  days: WritingStatsHeatmapDay[]
  loadedYears: number[]
}

export interface ExplorerLoadResult {
  explorer: WritingStatsExplorer | null
  errorMessage: string
  stale: boolean
}

export interface PeriodYearLoadResult {
  days: WritingStatsHeatmapDay[] | null
  errorMessage: string
  cancelled: boolean
}

export class StatsTransactionService {
  private bridge: NativeStatsBridge = new NativeStatsBridge(new NativeCoreModule())
  private prefetchBridge: NativeStatsBridge | null = null
  private prefetching: boolean = false
  private cacheGeneration: number = 0
  private explorerRequestSeqUi: number = 0
  private prefetchExplorers: Map<string, Promise<WritingStatsExplorer | null>> =
    new Map<string, Promise<WritingStatsExplorer | null>>()
  private pendingPreparations: Map<string, Promise<PeriodHeatmapCacheEntry>> =
    new Map<string, Promise<PeriodHeatmapCacheEntry>>()
  private explorers: Map<string, WritingStatsExplorer> = new Map<string, WritingStatsExplorer>()
  private periodHeatmaps: Map<string, PeriodHeatmapCacheEntry> = new Map<string, PeriodHeatmapCacheEntry>()

  explorerCacheKey(preset: string, customStart: string, customEnd: string): string {
    return `${preset}|${customStart}|${customEnd}`
  }

  private rangeKey(startDate: string, endDate: string): string {
    return `${startDate}/${endDate}`
  }

  cachedExplorer(preset: string, customStart: string, customEnd: string): WritingStatsExplorer | null {
    const cached: WritingStatsExplorer | undefined = this.explorers.get(
      this.explorerCacheKey(preset, customStart, customEnd))
    return cached !== undefined ? cached : null
  }

  cachedPeriodHeatmap(startDate: string, endDate: string): PeriodHeatmapCacheEntry | null {
    const cached: PeriodHeatmapCacheEntry | undefined = this.periodHeatmaps.get(this.rangeKey(startDate, endDate))
    return cached !== undefined ? cached : null
  }

  cachePeriodHeatmap(startDate: string, endDate: string, days: WritingStatsHeatmapDay[],
    loadedYears: number[]): void {
    this.periodHeatmaps.set(this.rangeKey(startDate, endDate), {
      days: days.slice(),
      loadedYears: loadedYears.slice()
    })
  }

  clearCaches(): void {
    this.cacheGeneration += 1
    this.explorerRequestSeqUi += 1
    this.prefetchExplorers.clear()
    this.pendingPreparations.clear()
    this.explorers.clear()
    this.periodHeatmaps.clear()
  }

  /** 后台预取未选中的统计时段，独立 Bridge 不占用页面 Explorer 请求序号。 */
  async prefetchPeriodPanels(presets: string[]): Promise<void> {
    if (presets.length === 0 || this.prefetching) {
      return
    }
    this.prefetching = true
    const generation: number = this.cacheGeneration
    try {
      if (this.prefetchBridge === null) {
        this.prefetchBridge = new NativeStatsBridge(new NativeCoreModule())
      }
      const bridge: NativeStatsBridge = this.prefetchBridge
      for (const preset of presets) {
        if (generation !== this.cacheGeneration) {
          return
        }
        const cacheKey: string = this.explorerCacheKey(preset, '', '')
        let explorer: WritingStatsExplorer | null = this.cachedExplorer(preset, '', '')
        if (explorer === null) {
          let pending: Promise<WritingStatsExplorer | null> | undefined = this.prefetchExplorers.get(cacheKey)
          if (pending === undefined) {
            pending = this.fetchPrefetchedExplorer(bridge, preset, cacheKey, generation)
            this.prefetchExplorers.set(cacheKey, pending)
          }
          explorer = await pending
          if (this.prefetchExplorers.get(cacheKey) === pending) {
            this.prefetchExplorers.delete(cacheKey)
          }
          if (generation !== this.cacheGeneration) {
            return
          }
          if (explorer === null) {
            continue
          }
        }
        const range = explorer.selected.range
        if (generation !== this.cacheGeneration) {
          return
        }
        await this.preparePeriodPanel(range.startDate, range.endDate)
      }
    } finally {
      this.prefetching = false
    }
  }

  private async fetchPrefetchedExplorer(bridge: NativeStatsBridge, preset: string, cacheKey: string,
    generation: number): Promise<WritingStatsExplorer | null> {
    try {
      const response: StatsExplorerRequestResult =
        await bridge.getWritingStatsExplorer(preset, '', '')
      if (generation !== this.cacheGeneration) {
        return null
      }
      const result: ResultEnvelope<WritingStatsExplorer> = response.envelope
      if (!result.success || result.data === undefined) {
        return null
      }
      this.explorers.set(cacheKey, result.data)
      return result.data
    } catch (error) {
      return null
    }
  }

  private failureMessage<T>(result: ResultEnvelope<T>, fallback: string): string {
    const code: string | undefined = result.errorCode
    if (code === 'NATIVE_ERROR' || code === 'PARSE_ERROR' || code === 'SCHEMA_MISMATCH') {
      return fallback
    }
    const message: string | undefined = result.userMessage
    return typeof message === 'string' && message.trim().length > 0 ? message : fallback
  }

  /** 请求一份 Explorer 快照；若后台已预取同一时段则共享结果，旧范围晚到结果返回 stale。 */
  async loadExplorer(preset: string, customStart: string, customEnd: string): Promise<ExplorerLoadResult> {
    const uiRequestSeq: number = ++this.explorerRequestSeqUi
    const cacheKey: string = this.explorerCacheKey(preset, customStart, customEnd)
    if (customStart.length === 0 && customEnd.length === 0) {
      const pending: Promise<WritingStatsExplorer | null> | undefined = this.prefetchExplorers.get(cacheKey)
      if (pending !== undefined) {
        const prefetched: WritingStatsExplorer | null = await pending
        if (uiRequestSeq !== this.explorerRequestSeqUi) {
          return { explorer: null, errorMessage: '', stale: true }
        }
        if (prefetched !== null) {
          return { explorer: prefetched, errorMessage: '', stale: false }
        }
      }
    }
    const response: StatsExplorerRequestResult =
      await this.bridge.getWritingStatsExplorer(preset, customStart, customEnd)
    if (uiRequestSeq !== this.explorerRequestSeqUi ||
      !this.bridge.isLatestExplorerRequest(response.requestSeq)) {
      return { explorer: null, errorMessage: '', stale: true }
    }
    const result: ResultEnvelope<WritingStatsExplorer> = response.envelope
    if (result.success && result.data !== undefined) {
      this.explorers.set(cacheKey, result.data)
      return { explorer: result.data, errorMessage: '', stale: false }
    }
    return { explorer: null, errorMessage: this.failureMessage(result, '加载统计失败'), stale: false }
  }

  /** 读取单年热力图；取消或过期时 cancelled=true，失败时返回错误消息。 */
  async loadPeriodYear(year: number, isCurrent: () => boolean): Promise<PeriodYearLoadResult> {
    const result: ResultEnvelope<WritingStatsHeatmap> | null =
      await this.bridge.getPeriodWritingStatsHeatmap(year, isCurrent)
    if (!isCurrent() || result === null) {
      return { days: null, errorMessage: '', cancelled: true }
    }
    if (result.success && result.data !== undefined) {
      return { days: result.data.days, errorMessage: '', cancelled: false }
    }
    return { days: null, errorMessage: this.failureMessage(result, '加载时段日历失败'), cancelled: false }
  }

  /** 展开前备齐区间内所有年份的热力图并写入缓存，避免展开后才加载。 */
  async preparePeriodPanel(startDate: string, endDate: string): Promise<PeriodHeatmapCacheEntry> {
    if (startDate.length !== 10 || endDate.length !== 10) {
      return { days: [], loadedYears: [] }
    }
    const startYear: number = Number(startDate.substring(0, 4))
    const endYear: number = Number(endDate.substring(0, 4))
    if (!Number.isFinite(startYear) || !Number.isFinite(endYear) || startYear > endYear) {
      return { days: [], loadedYears: [] }
    }
    const key: string = this.rangeKey(startDate, endDate)
    const pending: Promise<PeriodHeatmapCacheEntry> | undefined = this.pendingPreparations.get(key)
    if (pending !== undefined) {
      return pending
    }
    const promise: Promise<PeriodHeatmapCacheEntry> = this.loadPeriodPanel(startDate, endDate,
      startYear, endYear)
    this.pendingPreparations.set(key, promise)
    try {
      return await promise
    } finally {
      if (this.pendingPreparations.get(key) === promise) {
        this.pendingPreparations.delete(key)
      }
    }
  }

  private async loadPeriodPanel(startDate: string, endDate: string, startYear: number,
    endYear: number): Promise<PeriodHeatmapCacheEntry> {
    const cached: PeriodHeatmapCacheEntry | null = this.cachedPeriodHeatmap(startDate, endDate)
    const days: WritingStatsHeatmapDay[] = cached !== null ? cached.days.slice() : []
    const loadedYears: number[] = cached !== null ? cached.loadedYears.slice() : []
    let changed: boolean = false
    for (let year: number = startYear; year <= endYear; year++) {
      if (loadedYears.includes(year)) {
        continue
      }
      const result: PeriodYearLoadResult = await this.loadPeriodYear(year, (): boolean => true)
      if (result.days === null) {
        continue
      }
      for (const day of result.days) {
        if (day.date < startDate || day.date > endDate) {
          continue
        }
        const existingIndex: number = days.findIndex((existing: WritingStatsHeatmapDay) =>
          existing.date === day.date)
        if (existingIndex >= 0) {
          days[existingIndex] = day
        } else {
          days.push(day)
        }
      }
      days.sort((left: WritingStatsHeatmapDay, right: WritingStatsHeatmapDay) => left.date.localeCompare(right.date))
      loadedYears.push(year)
      changed = true
    }
    if (changed) {
      this.cachePeriodHeatmap(startDate, endDate, days, loadedYears)
    }
    return { days: days.slice(), loadedYears: loadedYears.slice() }
  }
}

let sharedStatsTransaction: StatsTransactionService | null = null

export function getStatsTransactionService(): StatsTransactionService {
  if (sharedStatsTransaction === null) {
    sharedStatsTransaction = new StatsTransactionService()
  }
  return sharedStatsTransaction
}
