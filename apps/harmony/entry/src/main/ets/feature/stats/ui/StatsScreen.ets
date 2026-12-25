// StatsScreen — 统计页入口与共享快照状态（Issue #945）。
//
// 职责边界（遵守根 AGENTS.md 平台端边界）：
// - 只从 Core 的 Explorer DTO（#944）取一份统计快照，不在 ArkTS 重算天数 / 纪录 / 速度；
// - 持有页面状态：selectedPeriod（7d / 30d / 6mo / lifetime / custom）、
//   expandedPanel（none / range / lifetime，宽屏展开位置）、自选起止日期、
//   isLoading 与 errorMessage；宽窄两套正文只读同一份状态，不复制两份；
// - 宽窄分流只按外层传入的 layoutMode；旋转 / 展开设备后沿用
//   selectedPeriod，不重建导航栈（生涯与近七天只是同一页面换快照）；
// - 自选区间用系统日期选择（UIContext.showDatePickerDialog），确认后把用户所选
//   日期原样传给 Core（未来结束日不改写成今天），错误在页内显示。

import hilog from '@ohos.hilog'
import emitter from '@ohos.events.emitter'
import { UIContext } from '@kit.ArkUI'
import { NativeStatsBridge, StatsExplorerRequestResult, StatsHeatmapRequestResult } from '../../../corebridge/native/NativeStatsBridge'
import { SYNC_CONTENT_CHANGED_EVENT_ID } from '../../settings/presentation/SyncOperationController'
import { NativeCoreModule } from '../../../corebridge/native/NativeCoreModule'
import { ResultEnvelope } from '../../../corebridge/dto/ResultEnvelope'
import {
  WritingStatsExplorer,
  WritingStatsHeatmap,
  WritingStatsHeatmapDay,
  STATS_PRESET_LAST_7_DAYS,
  STATS_PRESET_LIFETIME,
  STATS_PRESET_CUSTOM
} from '../../../corebridge/dto/StatsDtos'
import { NavigationChromeStore } from '../../../app/navigation/NavigationChromeStore'
import { ScreenRole, ActionSlot, resolveScreenPolicy } from '../../../app/navigation/ScreenSemantics'
import { AdaptiveContext, AdaptiveState, AdaptiveObserver, SimpleAdaptiveObserver, getAdaptiveState } from '../../../ui/adaptive/AdaptiveContext'
import { PlatformApiResolver } from '../../../platform/version/PlatformApiResolver'
import { HdsAppDestinationApi23 } from '../../../app/navigation/impl/api23/HdsAppDestinationApi23'
import { buildNavMenuItems } from '../../../app/navigation/NavigationHeaderActionMenu'
import { handleRootBack } from '../../../app/navigation/RootBackHandler'
import { CompactPageState, CompactPageStateKind } from '../../../ui/components/CompactPageState'
import { HarmonyDiagnosticEvents, DiagnosticField } from '../../../platform/diagnostics/HarmonyDiagnosticEvents'
import { STATS_PANEL_NONE, STATS_PANEL_RANGE, STATS_PANEL_LIFETIME, formatIsoDate, parseIsoDate } from './StatsFormat'
import { CompactStatsContent } from './CompactStatsContent'
import { WideStatisticsPage } from './wide/WideStatisticsPage'
import { WideLayoutMode } from '../../../app/navigation/wide/WideLayoutMode'
import { Routes, StatsRouteParams } from '../../../app/navigation/Routes'
import { AppContinuationService } from '../../../platform/continuity/AppContinuationService'
import { ContinuationPayload } from '../../../platform/continuity/ContinuationPayload'

interface PeriodHeatmapCacheEntry {
  days: WritingStatsHeatmapDay[]
  loadedYears: number[]
}

interface StatsUiCache {
  selectedPeriod: string
  customStartDate: string
  customEndDate: string
  expandedPanel: string
  heatmapYear: number
  explorerKey: string
  explorer: WritingStatsExplorer | null
  // 按周期缓存 Explorer 与时段热力图，重复展开/切换时段不再重新查询 Core。
  explorers: Map<string, WritingStatsExplorer>
  heatmapYearCached: number
  heatmap: WritingStatsHeatmap | null
  periodHeatmaps: Map<string, PeriodHeatmapCacheEntry>
}

let statsUiCache: StatsUiCache | null = null

function statsExplorerCacheKey(period: string, customStart: string, customEnd: string): string {
  return `${period}|${customStart}|${customEnd}`
}

@Component
export struct StatsScreen {
  @Consume("navPathStack") navPathStack: NavPathStack
  // Issue #972：外壳唯一布局模式，由 PageMapForStack 传入。
  @Prop layoutMode: WideLayoutMode = WideLayoutMode.Compact
  // Core Explorer 快照（生涯摘要 + 四卡 + 选中时段详情），宽窄共用同一份。
  @State explorer: WritingStatsExplorer | null = null
  // 当前选中时段：Core 固定 preset 字符串。
  @State selectedPeriod: string = STATS_PRESET_LAST_7_DAYS
  // 宽屏展开位置：none（四卡总览）/ range（三栏详情）/ lifetime（生涯详情）。
  @State expandedPanel: string = STATS_PANEL_NONE
  // 自选区间：用户所选业务日（YYYY-MM-DD），未选时为空串。
  @State customStartDate: string = ''
  @State customEndDate: string = ''
  @State isLoading: boolean = true
  @State errorMessage: string = ''
  // 码字日历（#956）：独立年份维度，与 Explorer 选中时段并存。
  @State heatmapYear: number = new Date().getFullYear()
  @State heatmap: WritingStatsHeatmap | null = null
  @State heatmapError: string = ''
  // 时段展开详情的每日真值，独立于全年日历快照和 Explorer 趋势桶。
  @State periodHeatmapDays: WritingStatsHeatmapDay[] = []
  @State periodHeatmapLoadedYears: number[] = []
  @State periodHeatmapRangeKey: string = ''
  @State periodHeatmapLoading: boolean = false
  @State periodHeatmapError: string = ''
  @State adaptiveState: AdaptiveState = getAdaptiveState()
  @State useHdsNav: boolean = false
  @State headerActions: ActionSlot[] = []


  private adaptiveObserver: AdaptiveObserver | null = null
  // Issue #968：最近一次上报的宽窄分流签名，避免重复写诊断。
  private lastReportedLayoutMode: string = ''
  // 请求序号在 Bridge 内维护：旧范围的晚到结果由 isLatestExplorerRequest 过滤。
  private statsBridge: NativeStatsBridge = new NativeStatsBridge(new NativeCoreModule())
  // 时段热力图只为横向可见的年份读取数据；滚动、切换范围会使旧年度请求立即失效。
  private periodHeatmapRequestSeq: number = 0
  private periodHeatmapVisibleYears: number[] = []
  // #936 SYNC_CONTENT_CHANGED 监听器：保存回调本体，退订时只移除本页（emitter.on 返回 void）。
  private syncChangedHandler: ((data: emitter.EventData) => void) | null = null
  private hasShown: boolean = false
  private pendingSnapshotRefresh: Promise<void[]> | null = null
  private pendingSnapshotRefreshKey: string = ""
  // 展开请求也要防止旧响应覆盖用户后续操作；连续点击同一张卡也必须各自有唯一 token。
  private pendingOpenRequest: string = ''
  private openRequestSeq: number = 0

  async aboutToAppear() {
    hilog.info(0x0000, 'StatsScreen', 'route name=Stats')
    if (statsUiCache !== null) {
      this.selectedPeriod = statsUiCache.selectedPeriod
      this.customStartDate = statsUiCache.customStartDate
      this.customEndDate = statsUiCache.customEndDate
      this.expandedPanel = statsUiCache.expandedPanel
      this.heatmapYear = statsUiCache.heatmapYear
    }
    const paramsArr = this.navPathStack.getParamByName(Routes.Stats) as StatsRouteParams[]
    const params = paramsArr && paramsArr.length > 0 ? paramsArr[paramsArr.length - 1] : undefined
    if (params !== null && params !== undefined) {
      const start: string = params.customStartDate ?? ''
      const end: string = params.customEndDate ?? ''
      const parsedStart: Date | null = parseIsoDate(start)
      const parsedEnd: Date | null = parseIsoDate(end)
      const hasCustomRange: boolean = parsedStart !== null && parsedEnd !== null &&
        formatIsoDate(parsedStart) === start && formatIsoDate(parsedEnd) === end && start <= end
      if (hasCustomRange) {
        this.customStartDate = start
        this.customEndDate = end
      }
      if (params.period !== undefined) {
        this.selectedPeriod = params.period === STATS_PRESET_CUSTOM && !hasCustomRange
          ? STATS_PRESET_LAST_7_DAYS : params.period
      }
      if (params.expandedPanel !== undefined) {
        this.expandedPanel = params.expandedPanel
      }
      if (params.heatmapYear !== undefined) {
        this.heatmapYear = params.heatmapYear
      }
    }
    if (statsUiCache !== null) {
      const cachedExplorerKey: string = statsExplorerCacheKey(this.selectedPeriod, this.customStartDate, this.customEndDate)
      if (statsUiCache.explorer !== null && statsUiCache.explorerKey === cachedExplorerKey) {
        this.explorer = statsUiCache.explorer
        this.isLoading = false
        this.applyCachedPeriodHeatmap(
          statsUiCache.explorer.selected.range.startDate,
          statsUiCache.explorer.selected.range.endDate)
      }
      if (statsUiCache.heatmap !== null && statsUiCache.heatmapYearCached === this.heatmapYear) {
        this.heatmap = statsUiCache.heatmap
      }
    }
    this.updateContinuationSnapshot()

    // #936：统计页保活期间，同步下载新内容或重新进入本页时，由同一条事件刷新 Explorer 与当前年份的日历快照。
    // 只在本页实际可见时刷新；页面不可见时跳过，回到本页的 onShown 会重新拉取快照。
    this.syncChangedHandler = (_data: emitter.EventData): void => {
      if (this.hasShown && NavigationChromeStore.getInstance().getCurrentRole() === ScreenRole.Stats) {
        this.clearStatsCaches()
        this.refreshStatsSnapshots(this.explorer !== null)
      }
    }
    emitter.on({ eventId: SYNC_CONTENT_CHANGED_EVENT_ID }, this.syncChangedHandler)

    // Issue #784：API23+ 用 HdsAppDestinationApi23 共享根页面壳；API < 23 用 NavDestination .menus() 接入 HeaderTrailing。
    this.useHdsNav = PlatformApiResolver.getInstance().isApiAtLeast(23)
    if (!this.useHdsNav) {
      this.headerActions = resolveScreenPolicy(ScreenRole.Stats).actionSlots
    }

    const self = this
    this.adaptiveObserver = new SimpleAdaptiveObserver((state: AdaptiveState) => {
      self.adaptiveState = state
    })
    AdaptiveContext.getInstance().addObserver(this.adaptiveObserver!)
    this.adaptiveState = AdaptiveContext.getInstance().getCurrentState()
  }

  /** 缓存当前页的展示快照；切回统计 tab 时先显示缓存值，再静默拉取新快照。 */
  private saveUiCache(): void {
    if (statsUiCache === null) {
      statsUiCache = {
        selectedPeriod: this.selectedPeriod,
        customStartDate: this.customStartDate,
        customEndDate: this.customEndDate,
        expandedPanel: this.expandedPanel,
        heatmapYear: this.heatmapYear,
        explorerKey: '',
        explorer: null,
        explorers: new Map<string, WritingStatsExplorer>(),
        heatmapYearCached: -1,
        heatmap: null,
        periodHeatmaps: new Map<string, PeriodHeatmapCacheEntry>()
      }
      return
    }
    statsUiCache.selectedPeriod = this.selectedPeriod
    statsUiCache.customStartDate = this.customStartDate
    statsUiCache.customEndDate = this.customEndDate
    statsUiCache.expandedPanel = this.expandedPanel
    statsUiCache.heatmapYear = this.heatmapYear
  }

  // Issue #988：统计 tab 接续恢复当前时段、宽屏展开位置和日历年份。
  private updateContinuationSnapshot(): void {
    this.saveUiCache()
    const payload: ContinuationPayload = {
      screen: 'stats',
      tabIndex: 2,
      statsPeriod: this.selectedPeriod,
      statsCustomStartDate: this.customStartDate.length > 0 ? this.customStartDate : undefined,
      statsCustomEndDate: this.customEndDate.length > 0 ? this.customEndDate : undefined,
      statsExpandedPanel: this.expandedPanel,
      statsHeatmapYear: this.heatmapYear
    }
    AppContinuationService.getInstance().updateCurrentScreen(payload)
  }

  // Issue #968：诊断只记录实际挂载的统计正文根容器，而不是根据布尔值预计会挂哪一个。
  // WideStatisticsPage / CompactStatsContent 的根容器 onAppear 回报这里，并带上同一份窗口 vp。
  private recordMountedContent(content: string): void {
    const signature: string = `${this.adaptiveState.widthVp}x${this.adaptiveState.heightVp}:${this.layoutMode === WideLayoutMode.Wide}:${content}`
    if (signature === this.lastReportedLayoutMode) {
      return
    }
    this.lastReportedLayoutMode = signature
    const fields: DiagnosticField[] = [
      { key: 'widthVp', value: String(this.adaptiveState.widthVp) },
      { key: 'heightVp', value: String(this.adaptiveState.heightVp) },
      { key: 'prefersWideLayout', value: String(this.layoutMode === WideLayoutMode.Wide) },
      { key: 'mountedContent', value: content },
      { key: 'showTitleBar', value: String(!(this.layoutMode === WideLayoutMode.Wide)) }
    ]
    HarmonyDiagnosticEvents.record('Info', 'App', 'layout.stats_content', 'StatsScreen', fields)
  }

  aboutToDisappear() {
    if (this.adaptiveObserver) {
      AdaptiveContext.getInstance().removeObserver(this.adaptiveObserver)
    }
    if (this.syncChangedHandler !== null) {
      emitter.off(SYNC_CONTENT_CHANGED_EVENT_ID, this.syncChangedHandler)
      this.syncChangedHandler = null
    }
  }

  private statsFailureMessage<T>(result: ResultEnvelope<T>, fallback: string): string {
    const code = result.errorCode
    if (code === 'NATIVE_ERROR' || code === 'PARSE_ERROR' || code === 'SCHEMA_MISMATCH') {
      return fallback
    }
    const message = result.userMessage
    return typeof message === 'string' && message.trim().length > 0 ? message : fallback
  }

  /**
   * 请求一份 Explorer 快照。只请求 #944 的 Explorer DTO；
   * 旧范围晚到结果（请求序号已过期）直接丢弃，不覆盖当前时段。
   */
  private async loadExplorer(preset: string, customStart: string, customEnd: string,
    silent: boolean = false): Promise<void> {
    if (!silent || this.explorer === null) {
      this.isLoading = true
    }
    this.errorMessage = ''
    const response: StatsExplorerRequestResult = await this.statsBridge.getWritingStatsExplorer(preset, customStart, customEnd)
    if (!this.statsBridge.isLatestExplorerRequest(response.requestSeq)) {
      return
    }
    this.isLoading = false
    const result: ResultEnvelope<WritingStatsExplorer> = response.envelope
    if (result.success && result.data !== undefined) {
      // 先登记区间，再由新图表回报其可见年份。
      this.loadPeriodHeatmap(result.data.selected.range.startDate, result.data.selected.range.endDate)
      this.explorer = result.data
      this.saveUiCache()
      if (statsUiCache !== null) {
        const cacheKey: string = statsExplorerCacheKey(preset, customStart, customEnd)
        statsUiCache.explorer = result.data
        statsUiCache.explorerKey = cacheKey
        statsUiCache.explorers.set(cacheKey, result.data)
      }
    } else {
      this.errorMessage = this.statsFailureMessage(result, '加载统计失败')
    }
  }

  /**
   * 请求指定年份的每日码字快照（#956）。与 Explorer 是两个独立维度：
   * 只加载该年的每日列表，不重算折线；旧请求晚到结果由请求序号过滤。
   */
  private async loadHeatmap(year: number): Promise<void> {
    this.heatmapError = ''
    const response: StatsHeatmapRequestResult = await this.statsBridge.getWritingStatsHeatmap(year)
    if (!this.statsBridge.isLatestHeatmapRequest(response.requestSeq)) {
      return
    }
    const result: ResultEnvelope<WritingStatsHeatmap> = response.envelope
    if (result.success && result.data !== undefined) {
      this.heatmap = result.data
      this.saveUiCache()
      if (statsUiCache !== null) {
        statsUiCache.heatmap = result.data
        statsUiCache.heatmapYearCached = year
      }
    } else {
      this.heatmap = null
      if (statsUiCache !== null) {
        statsUiCache.heatmap = null
        statsUiCache.heatmapYearCached = -1
      }
      this.heatmapError = this.statsFailureMessage(result, '加载码字日历失败')
    }
  }

  /** 为当前区间建立独立的可见年份快照；年份数据由热力图视口按需请求。 */
  private loadPeriodHeatmap(startDate: string, endDate: string): void {
    const rangeKey: string = `${startDate}/${endDate}`
    const sameRange: boolean = rangeKey === this.periodHeatmapRangeKey
    this.periodHeatmapRequestSeq += 1
    this.periodHeatmapRangeKey = rangeKey

    const start: Date | null = parseIsoDate(startDate)
    const end: Date | null = parseIsoDate(endDate)
    if (start === null || end === null || formatIsoDate(start) !== startDate ||
      formatIsoDate(end) !== endDate || start.getTime() > end.getTime()) {
      this.periodHeatmapVisibleYears = []
      this.periodHeatmapDays = []
      this.periodHeatmapLoadedYears = []
      this.periodHeatmapLoading = false
      this.periodHeatmapError = '时段日期无效'
      return
    }
    const cached: PeriodHeatmapCacheEntry | null = this.cachedPeriodHeatmap(rangeKey)
    if (cached !== null) {
      this.periodHeatmapVisibleYears = []
      this.periodHeatmapDays = cached.days.slice()
      this.periodHeatmapLoadedYears = cached.loadedYears.slice()
      this.periodHeatmapLoading = false
      this.periodHeatmapError = ''
      return
    }
    if (!sameRange) {
      this.periodHeatmapVisibleYears = []
    }
    this.periodHeatmapDays = []
    this.periodHeatmapLoadedYears = []
    this.periodHeatmapLoading = true
    this.periodHeatmapError = ''
    if (sameRange && this.periodHeatmapVisibleYears.length > 0) {
      this.requestMissingPeriodHeatmapYears(rangeKey)
    }
  }

  /** UI 视口变化时只保留并请求当前可见的年度快照。 */
  private onPeriodHeatmapVisibleYears(years: number[]): void {
    if (this.explorer === null ||
      (this.layoutMode === WideLayoutMode.Wide && this.expandedPanel === STATS_PANEL_NONE)) {
      return
    }
    const startDate: string = this.explorer.selected.range.startDate
    const endDate: string = this.explorer.selected.range.endDate
    const rangeKey: string = `${startDate}/${endDate}`
    if (this.periodHeatmapRangeKey !== rangeKey) {
      return
    }
    this.requestPeriodHeatmapYears(years, rangeKey)
  }

  private requestPeriodHeatmapYears(years: number[], rangeKey: string): void {
    const startDate: string = rangeKey.split('/')[0]
    const endDate: string = rangeKey.split('/')[1]
    const start: Date | null = parseIsoDate(startDate)
    const end: Date | null = parseIsoDate(endDate)
    if (start === null || end === null) {
      return
    }

    const requestedYears: number[] = []
    for (const year of years) {
      if (year >= start.getFullYear() && year <= end.getFullYear() && !requestedYears.includes(year)) {
        requestedYears.push(year)
      }
    }
    requestedYears.sort((left: number, right: number) => left - right)
    if (requestedYears.length === 0) {
      return
    }

    const changedViewport: boolean = requestedYears.length !== this.periodHeatmapVisibleYears.length ||
      requestedYears.some((year: number, index: number) => year !== this.periodHeatmapVisibleYears[index])
    if (!changedViewport) {
      return
    }

    this.periodHeatmapVisibleYears = requestedYears
    this.periodHeatmapLoadedYears = this.periodHeatmapLoadedYears.filter((year: number) => requestedYears.includes(year))
    this.periodHeatmapDays = this.periodHeatmapDays.filter((day: WritingStatsHeatmapDay) =>
      requestedYears.includes(Number(day.date.substring(0, 4))))
    this.requestMissingPeriodHeatmapYears(rangeKey)
  }

  /** 加载当前视口尚未成功读取的年份，保留已加载的数据。 */
  private requestMissingPeriodHeatmapYears(rangeKey: string): void {
    const startDate: string = rangeKey.split('/')[0]
    const endDate: string = rangeKey.split('/')[1]
    this.periodHeatmapRequestSeq += 1
    const requestSeq: number = this.periodHeatmapRequestSeq
    const missingYears: number[] = this.periodHeatmapVisibleYears.filter((year: number) =>
      !this.periodHeatmapLoadedYears.includes(year))
    this.periodHeatmapLoading = missingYears.length > 0
    this.periodHeatmapError = ''
    this.loadPeriodHeatmapYears(missingYears, startDate, endDate, rangeKey, requestSeq)
  }

  private async loadPeriodHeatmapYears(years: number[], startDate: string, endDate: string,
    rangeKey: string, requestSeq: number): Promise<void> {
    for (const year of years) {
      const isCurrent: () => boolean = (): boolean =>
        requestSeq === this.periodHeatmapRequestSeq && this.periodHeatmapRangeKey === rangeKey
      if (!isCurrent()) {
        return
      }
      const result: ResultEnvelope<WritingStatsHeatmap> | null =
        await this.statsBridge.getPeriodWritingStatsHeatmap(year, isCurrent)
      if (!isCurrent() || result === null) {
        return
      }
      if (result.success && result.data !== undefined) {
        const visibleDays: WritingStatsHeatmapDay[] = result.data.days.filter((day: WritingStatsHeatmapDay) =>
          day.date >= startDate && day.date <= endDate)
        this.mergePeriodHeatmapDays(visibleDays)
        if (!this.periodHeatmapLoadedYears.includes(year)) {
          this.periodHeatmapLoadedYears = this.periodHeatmapLoadedYears.concat([year])
        }
        this.cachePeriodHeatmap(rangeKey, this.periodHeatmapDays, this.periodHeatmapLoadedYears)
      } else if (this.periodHeatmapError.length === 0) {
        this.periodHeatmapError = this.statsFailureMessage(result, '加载时段日历失败')
      }
    }
    if (requestSeq === this.periodHeatmapRequestSeq && this.periodHeatmapRangeKey === rangeKey) {
      this.periodHeatmapLoading = false
    }
  }

  private mergePeriodHeatmapDays(days: WritingStatsHeatmapDay[]): void {
    const merged: WritingStatsHeatmapDay[] = this.periodHeatmapDays.slice()
    for (const day of days) {
      const existingIndex: number = merged.findIndex((existing: WritingStatsHeatmapDay) => existing.date === day.date)
      if (existingIndex >= 0) {
        merged[existingIndex] = day
      } else {
        merged.push(day)
      }
    }
    merged.sort((left: WritingStatsHeatmapDay, right: WritingStatsHeatmapDay) => left.date.localeCompare(right.date))
    this.periodHeatmapDays = merged
  }

  /** 时段日历失败后的原地重试，不重新请求 Explorer 或全年日历。 */
  private retryPeriodHeatmap(): void {
    if (this.explorer !== null) {
      this.requestMissingPeriodHeatmapYears(
        `${this.explorer.selected.range.startDate}/${this.explorer.selected.range.endDate}`)
    }
  }

  private explorerMatchesSelection(): boolean {
    const selected = this.explorer?.selected
    return selected !== undefined && selected.preset === this.selectedPeriod &&
      (this.selectedPeriod !== STATS_PRESET_CUSTOM ||
        (selected.range.startDate === this.customStartDate && selected.range.endDate === this.customEndDate))
  }

  private periodHeatmapMatchesSelection(): boolean {
    return this.explorerMatchesSelection() && this.explorer !== null &&
      this.periodHeatmapRangeKey === `${this.explorer.selected.range.startDate}/${this.explorer.selected.range.endDate}`
  }

  /**
   * #936 统一刷新入口：刷新 Explorer；只有宽屏总览需要独立的全年日历。
   * 两个请求各自的晚到结果由 Bridge 请求序号过滤，导航返回 / 同步内容变更都不会显示旧数据。
   */
  private refreshStatsSnapshots(silent: boolean = false): void {
    const key = this.snapshotRefreshKey()
    const requests: Promise<void>[] = [
      this.loadExplorer(this.selectedPeriod, this.customStartDate, this.customEndDate,
        silent && this.explorer !== null)
    ]
    const pending: Promise<void[]> = Promise.all(requests)
    this.pendingSnapshotRefresh = pending
    this.pendingSnapshotRefreshKey = key
    void pending.finally((): void => {
      if (this.pendingSnapshotRefresh === pending) {
        this.pendingSnapshotRefresh = null
      }
    })
  }

  private snapshotRefreshKey(): string {
    return JSON.stringify([this.selectedPeriod, this.customStartDate, this.customEndDate])
  }

  private cachedExplorer(preset: string, customStart: string, customEnd: string): WritingStatsExplorer | null {
    if (statsUiCache === null) {
      return null
    }
    const cached: WritingStatsExplorer | undefined =
      statsUiCache.explorers.get(statsExplorerCacheKey(preset, customStart, customEnd))
    return cached !== undefined ? cached : null
  }

  private cachedPeriodHeatmap(rangeKey: string): PeriodHeatmapCacheEntry | null {
    if (statsUiCache === null) {
      return null
    }
    const cached: PeriodHeatmapCacheEntry | undefined = statsUiCache.periodHeatmaps.get(rangeKey)
    return cached !== undefined ? cached : null
  }

  private cachePeriodHeatmap(rangeKey: string, days: WritingStatsHeatmapDay[], loadedYears: number[]): void {
    if (statsUiCache === null) {
      return
    }
    statsUiCache.periodHeatmaps.set(rangeKey, {
      days: days.slice(),
      loadedYears: loadedYears.slice()
    })
  }

  private clearStatsCaches(): void {
    if (statsUiCache !== null) {
      statsUiCache.explorers.clear()
      statsUiCache.periodHeatmaps.clear()
      statsUiCache.explorer = null
      statsUiCache.explorerKey = ''
    }
  }

  private applyCachedPeriodHeatmap(startDate: string, endDate: string): void {
    const rangeKey: string = `${startDate}/${endDate}`
    const cached: PeriodHeatmapCacheEntry | null = this.cachedPeriodHeatmap(rangeKey)
    if (cached === null) {
      return
    }
    this.periodHeatmapRequestSeq += 1
    this.periodHeatmapRangeKey = rangeKey
    this.periodHeatmapVisibleYears = []
    this.periodHeatmapDays = cached.days.slice()
    this.periodHeatmapLoadedYears = cached.loadedYears.slice()
    this.periodHeatmapLoading = false
    this.periodHeatmapError = ''
  }

  /** 展开前把该区间所有年份的每日数据备齐，避免展开后才出现“每日数据加载中”。 */
  private async ensurePeriodHeatmapForRange(startDate: string, endDate: string): Promise<void> {
    const rangeKey: string = `${startDate}/${endDate}`
    const start: Date | null = parseIsoDate(startDate)
    const end: Date | null = parseIsoDate(endDate)
    if (start === null || end === null || start.getTime() > end.getTime()) {
      return
    }
    const cached: PeriodHeatmapCacheEntry | null = this.cachedPeriodHeatmap(rangeKey)
    const days: WritingStatsHeatmapDay[] = cached !== null ? cached.days.slice() : []
    const loadedYears: number[] = cached !== null ? cached.loadedYears.slice() : []
    let changed: boolean = false
    for (let year: number = start.getFullYear(); year <= end.getFullYear(); year++) {
      if (loadedYears.includes(year)) {
        continue
      }
      const result: ResultEnvelope<WritingStatsHeatmap> | null =
        await this.statsBridge.getPeriodWritingStatsHeatmap(year, (): boolean => true)
      if (result === null) {
        continue
      }
      if (result.success && result.data !== undefined) {
        for (const day of result.data.days) {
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
        days.sort((left: WritingStatsHeatmapDay, right: WritingStatsHeatmapDay) =>
          left.date.localeCompare(right.date))
        loadedYears.push(year)
        changed = true
      }
    }
    if (changed) {
      this.cachePeriodHeatmap(rangeKey, days, loadedYears)
    }
  }

  private showExpandedPanel(panel: string, preset: string, explorer: WritingStatsExplorer): void {
    this.pendingOpenRequest = ''
    this.isLoading = false
    this.errorMessage = ''
    this.getUIContext().animateTo({
      duration: 260,
      curve: Curve.EaseInOut
    }, () => {
      this.selectedPeriod = preset
      this.explorer = explorer
      this.applyCachedPeriodHeatmap(explorer.selected.range.startDate, explorer.selected.range.endDate)
      this.expandedPanel = panel
    })
    this.updateContinuationSnapshot()
  }

  private onDestinationShown(): void {
    // 一级 Tab 可能预建未显示的页面；只在实际显示时开始读统计。
    this.hasShown = true
    if (this.pendingSnapshotRefresh !== null && this.pendingSnapshotRefreshKey === this.snapshotRefreshKey() &&
      this.errorMessage.length === 0) {
      return
    }
    this.refreshStatsSnapshots(this.explorer !== null)
  }

  /** 切换热力图年份：只加载该年快照，不改变 Explorer 选中时段。 */
  private changeHeatmapYear(year: number): void {
    if (year === this.heatmapYear) {
      return
    }
    this.heatmapYear = year
    // 先清空，避免短暂显示上一年数据；加载完成后写入新年份快照。
    this.heatmap = null
    this.loadHeatmap(year)
    this.updateContinuationSnapshot()
  }

  /** 宽屏日历区查询失败后的原地重试：只重取当前年份日历，不打断 Explorer 时段。 */
  private retryHeatmap(): void {
    this.loadHeatmap(this.heatmapYear)
  }

  /** 热力图日格选择：页内文字由组件显示，这里记录选择用于诊断。 */
  private onHeatmapSelectDay(date: string, chars: number): void {
    hilog.debug(0x0000, 'StatsScreen', 'heatmap day selected date=%{public}s chars=%{public}d', date, chars)
  }

  /** 窄屏顶部范围切换：命中缓存立即切换，未命中才读取 Core。 */
  private selectPeriod(preset: string): void {
    this.pendingOpenRequest = ''
    const cached: WritingStatsExplorer | null = this.cachedExplorer(preset, '', '')
    if (cached !== null) {
      this.isLoading = false
      this.errorMessage = ''
      this.selectedPeriod = preset
      this.explorer = cached
      this.applyCachedPeriodHeatmap(cached.selected.range.startDate, cached.selected.range.endDate)
      this.expandedPanel = STATS_PANEL_NONE
      this.updateContinuationSnapshot()
      return
    }
    this.selectedPeriod = preset
    this.expandedPanel = STATS_PANEL_NONE
    this.loadExplorer(preset, '', '')
    this.updateContinuationSnapshot()
  }

  /** 宽屏点时段卡：数据与热力图备齐后再展开，展开过程不出现加载占位。 */
  private async openPeriodInWide(preset: string): Promise<void> {
    const requestToken: string = `range:${++this.openRequestSeq}:${preset}`
    this.pendingOpenRequest = requestToken
    let cached: WritingStatsExplorer | null = this.cachedExplorer(preset, '', '')
    if (cached === null) {
      await this.loadExplorer(preset, '', '', true)
      if (this.pendingOpenRequest !== requestToken) {
        return
      }
      cached = this.cachedExplorer(preset, '', '')
      if (cached === null) {
        this.pendingOpenRequest = ''
        return
      }
    }
    await this.ensurePeriodHeatmapForRange(
      cached.selected.range.startDate, cached.selected.range.endDate)
    if (this.pendingOpenRequest !== requestToken) {
      return
    }
    this.showExpandedPanel(STATS_PANEL_RANGE, preset, cached)
  }

  /** 宽屏点生涯横条：展开 / 收起，展开前同样先备齐缓存。 */
  private async toggleLifetimePanel(): Promise<void> {
    if (this.expandedPanel === STATS_PANEL_LIFETIME) {
      this.pendingOpenRequest = ''
      this.getUIContext().animateTo({
        duration: 260,
        curve: Curve.EaseInOut
      }, () => {
        this.expandedPanel = STATS_PANEL_NONE
      })
      this.updateContinuationSnapshot()
      return
    }
    const requestToken: string = `lifetime:${++this.openRequestSeq}`
    this.pendingOpenRequest = requestToken
    let cached: WritingStatsExplorer | null = this.cachedExplorer(STATS_PRESET_LIFETIME, '', '')
    if (cached === null) {
      await this.loadExplorer(STATS_PRESET_LIFETIME, '', '', true)
      if (this.pendingOpenRequest !== requestToken) {
        return
      }
      cached = this.cachedExplorer(STATS_PRESET_LIFETIME, '', '')
      if (cached === null) {
        this.pendingOpenRequest = ''
        return
      }
    }
    await this.ensurePeriodHeatmapForRange(
      cached.selected.range.startDate, cached.selected.range.endDate)
    if (this.pendingOpenRequest !== requestToken) {
      return
    }
    this.showExpandedPanel(STATS_PANEL_LIFETIME, STATS_PRESET_LIFETIME, cached)
  }

  private closeExpandedPanel(): void {
    this.pendingOpenRequest = ''
    this.getUIContext().animateTo({
      duration: 260,
      curve: Curve.EaseInOut
    }, () => {
      this.expandedPanel = STATS_PANEL_NONE
    })
    this.updateContinuationSnapshot()
  }

  private retrySelected(): void {
    if (this.selectedPeriod === STATS_PRESET_CUSTOM) {
      if (this.customStartDate.length > 0 && this.customEndDate.length > 0) {
        this.loadExplorer(STATS_PRESET_CUSTOM, this.customStartDate, this.customEndDate)
      } else {
        this.openCustomRangePicker()
      }
      return
    }
    this.loadExplorer(this.selectedPeriod, '', '')
  }

  /** 自选区间：先选开始日期，再选结束日期；确认后原样交给 Core。 */
  private openCustomRangePicker(): void {
    const uiContext: UIContext = this.getUIContext()
    uiContext.showDatePickerDialog({
      selected: this.initialPickerDate(this.customStartDate),
      onDateAccept: (startValue: Date): void => {
        const startText: string = formatIsoDate(startValue)
        this.showEndDatePicker(uiContext, startText)
      }
    })
  }

  private showEndDatePicker(uiContext: UIContext, startText: string): void {
    let endInitial: Date = this.initialPickerDate(startText)
    if (this.customEndDate.length > 0) {
      const parsedEnd: Date | null = parseIsoDate(this.customEndDate)
      if (parsedEnd !== null && parsedEnd.getTime() >= endInitial.getTime()) {
        endInitial = parsedEnd
      }
    }
    uiContext.showDatePickerDialog({
      selected: endInitial,
      onDateAccept: (endValue: Date): void => {
        const endText: string = formatIsoDate(endValue)
        if (endText < startText) {
          uiContext.getPromptAction().showToast({ message: '结束日期不能早于开始日期' })
          return
        }
        this.customStartDate = startText
        this.customEndDate = endText
        this.selectedPeriod = STATS_PRESET_CUSTOM
        // 宽屏确认自选后在原卡区展开三栏；窄屏保持单页换快照。
        this.expandedPanel = this.layoutMode === WideLayoutMode.Wide ? STATS_PANEL_RANGE : STATS_PANEL_NONE
        // 用户所选日期原样传 Core：未来结束日不在这里改写成今天。
        this.loadExplorer(STATS_PRESET_CUSTOM, startText, endText)
        this.updateContinuationSnapshot()
      }
    })
  }

  /** 日期选择器的初始位置：优先已有自选，其次生涯首次写作日，否则今天。 */
  private initialPickerDate(existing: string): Date {
    const parsed: Date | null = parseIsoDate(existing)
    if (parsed !== null) {
      return parsed
    }
    if (this.explorer !== null && this.explorer.lifetime.firstWritingDate !== null) {
      const first: Date | null = parseIsoDate(this.explorer.lifetime.firstWritingDate)
      if (first !== null) {
        return first
      }
    }
    return new Date()
  }

  /**
   * 页面内容：加载 / 错误状态宽窄共用；拿到快照后按窗口形态分流——
   * 宽窄两套只读同一份 explorer / selectedPeriod / expandedPanel。
   */
  @Builder
  StatsContent() {
    Column() {
      if (this.explorer === null) {
        if (this.isLoading) {
          CompactPageState({
            kind: CompactPageStateKind.Loading,
            title: '加载中...'
          })
        } else {
          CompactPageState({
            kind: CompactPageStateKind.Error,
            title: this.errorMessage.length > 0 ? this.errorMessage : '加载统计失败',
            onRetry: () => {
              this.retrySelected()
            }
          })
        }
      } else if (this.layoutMode === WideLayoutMode.Wide) {
        WideStatisticsPage({
          explorer: this.explorer,
          selectedPeriod: this.selectedPeriod,
          selectionMatches: this.explorerMatchesSelection(),
          expandedPanel: this.expandedPanel,
          isLoading: this.isLoading,
          errorMessage: this.errorMessage,
          periodHeatmapDays: this.periodHeatmapMatchesSelection() ? this.periodHeatmapDays : [],
          periodHeatmapLoadedYears: this.periodHeatmapMatchesSelection() ? this.periodHeatmapLoadedYears : [],
          periodHeatmapLoading: this.periodHeatmapMatchesSelection() ? this.periodHeatmapLoading : true,
          periodHeatmapError: this.periodHeatmapMatchesSelection() ? this.periodHeatmapError : '',
          onMounted: (): void => {
            this.recordMountedContent('WideStatisticsPage')
          },
          onOpenPeriod: (preset: string): void => {
            void this.openPeriodInWide(preset)
          },
          onPickCustomRange: (): void => {
            this.openCustomRangePicker()
          },
          onToggleLifetime: (): void => {
            void this.toggleLifetimePanel()
          },
          onCloseExpanded: (): void => {
            this.closeExpandedPanel()
          },
          onRetry: (): void => {
            this.retrySelected()
          },
          onRetryPeriodHeatmap: (): void => {
            this.retryPeriodHeatmap()
          },
          onVisiblePeriodHeatmapYears: (years: number[]): void => {
            this.onPeriodHeatmapVisibleYears(years)
          }
        })
      } else {
        CompactStatsContent({
          explorer: this.explorer,
          selectedPeriod: this.selectedPeriod,
          selectionMatches: this.explorerMatchesSelection(),
          isLoading: this.isLoading,
          errorMessage: this.errorMessage,
          periodHeatmapDays: this.periodHeatmapMatchesSelection() ? this.periodHeatmapDays : [],
          periodHeatmapLoadedYears: this.periodHeatmapMatchesSelection() ? this.periodHeatmapLoadedYears : [],
          periodHeatmapLoading: this.periodHeatmapMatchesSelection() ? this.periodHeatmapLoading : true,
          periodHeatmapError: this.periodHeatmapMatchesSelection() ? this.periodHeatmapError : '',
          onMounted: (): void => {
            this.recordMountedContent('CompactStatsContent')
          },
          onRetryPeriodHeatmap: (): void => {
            this.retryPeriodHeatmap()
          },
          onVisiblePeriodHeatmapYears: (years: number[]): void => {
            this.onPeriodHeatmapVisibleYears(years)
          },
          onSelectPeriod: (preset: string): void => {
            this.selectPeriod(preset)
          },
          onPickCustomRange: (): void => {
            this.openCustomRangePicker()
          },
          onRetry: (): void => {
            this.retrySelected()
          }
        })
      }
    }
    .width('100%')
    .height('100%')
    // 与首页同口径：页面底色用系统 background_secondary（#F2F3F5），让悬浮底栏有底可滤。
    // 官方《组件颜色与界面背景颜色相近》faqs-arkui-1119。
    .backgroundColor($r('sys.color.background_secondary'))
  }

  build() {
    // Issue #784：API23+ 用 HdsAppDestinationApi23 共享根页面壳消费 HeaderTrailing；
    // API < 23 用 NavDestination .menus() 接入 HeaderTrailing 动作。
    // 页面内不新增导航：返回 / 动作走统一导航壳，分子页返回由 expandedPanel 状态表达。
    if (this.useHdsNav) {
      HdsAppDestinationApi23({
        title: '统计',
        screenRole: ScreenRole.Stats,
        screenTabIndex: 2,
        showTitleBar: !(this.layoutMode === WideLayoutMode.Wide),
        onShown: (): void => {
          this.onDestinationShown()
        }
      }) {
        this.StatsContent()
      }
    } else {
      NavDestination() {
        this.StatsContent()
      }
      .hideTitleBar(this.layoutMode === WideLayoutMode.Wide)
      .hideBackButton(true)
      .onBackPressed(() => handleRootBack())
      .title('统计')
      .menus(buildNavMenuItems(this.headerActions))
      .onShown(() => {
        NavigationChromeStore.getInstance().reportScreenRole(ScreenRole.Stats, 2)
        this.onDestinationShown()
      })
    }
  }
}
