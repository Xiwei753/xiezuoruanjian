import { starMapCardTextMeasure, starMapEdgeLabelMeasure } from './StarMapCanvasMetrics'
import { AnimatorResult, CircleShape, ComponentContent, RectShape } from '@kit.ArkUI'
import { image } from '@kit.ImageKit'
import { NativeAnnotationBridge } from '../../../corebridge/native/NativeAnnotationBridge'
import { annotationObjectKey } from '../../editor/annotation/AnnotationLinkTargets'
import { annotationLinkRoute, annotationObjectTitle } from '../../editor/annotation/AnnotationLinkNavigation'
import { StarMapBacklinkOverlay, StarMapBacklinkRow } from './StarMapBacklinkOverlay'
import { Routes, StarMapRouteParams } from '../../../app/navigation/Routes'
import { WideLayoutMode, WideLayoutState, WIDE_LEFT_PANE_WIDTH_VP, WIDE_TOOL_RAIL_WIDTH_VP } from '../../../app/navigation/wide/WideLayoutMode'
import hilog from '@ohos.hilog'
import { IWriterCoreBridge } from '../../../corebridge/IWriterCoreBridge'
import { StarMapGraph, StarMapNode, StarMapEdge, StarMapNodeUpdatePatch, StarMapEmbed, StarMapEdgeRoutingAnchor, StarMapEdgeRoutingEdge, StarMapPathSegment, StarMapPoint, StarMapTargetPath, StarMapAssetRef, StarMapAssetReference } from '../../../corebridge/dto/StarMapDtos'
import { HarmonyThemeAdapter, ThemeConfig, ThemeObserver, ThemeObserverImpl } from '../../../ui/theme/HarmonyThemeAdapter'
import { getBridge } from '../../../app/AppContext'
import { AdaptiveContext, AdaptiveState, AdaptiveObserver, SimpleAdaptiveObserver, getAdaptiveState } from '../../../ui/adaptive/AdaptiveContext'
import { ScreenRole, ActionSlot, resolveScreenPolicy } from '../../../app/navigation/ScreenSemantics'
import { NavigationChromeStore } from '../../../app/navigation/NavigationChromeStore'
import { PlatformApiResolver } from '../../../platform/version/PlatformApiResolver'
import { HdsAppDestinationApi23 } from '../../../app/navigation/impl/api23/HdsAppDestinationApi23'
import { buildNavMenuItems } from '../../../app/navigation/NavigationHeaderActionMenu'
import { StarMapGestureStateTracker } from '../platform/StarMapGestureState'
import { logPinchBegin, logPinchEnd } from '../platform/StarMapDiagnostics'
import {
  RecursiveSceneSource, EmbedFocusProbe,
  PlatformEdgeRender, PlatformNodeRect, resolveEdgeEndpointAnchor,
  deriveNodeRectFromLayoutNode, routingAnchor, routingEdge, buildEdgeRenders,
  buildRecursiveSceneContext, collectEmbedFocusProbes,
  canvasToScreen, convertPointToRoot, describeScenePath
} from '../platform/StarMapGeometry'
import {
  VisualLodContext, FocusCandidate, ProjectedEmbedMetrics,
  projectEmbedMetrics, resolveFocusScenePath,
  FOCUS_CENTER_ENTER_RATIO, FOCUS_ENTER_COVERAGE
} from '../platform/StarMapVisualLod'
import {
  StarMapSceneRegistry, StarMapSceneNode,
  computeCameraPinch, computeCameraZoomAround, computeContentBounds, computeFittedViewport, ContentBounds
} from '../platform/StarMapViewport'
import { StarMapSelectionState } from '../platform/StarMapSelectionState'
import { StarMapSelectionKind } from '../platform/StarMapSelectionState'
import { StarMapSyncBarrier } from '../platform/StarMapSyncBarrier'
import { AppContinuationService } from '../../../platform/continuity/AppContinuationService'
import { ContinuationPayload } from '../../../platform/continuity/ContinuationPayload'
import { StarMapScene, StarMapNodeEditDialogArgs, createStarMapNodeEditDialogContent,
  makeStarMapNodeEditPatch } from './StarMapScene'
import { nodeCardPreviewText, buildFreeformLayout, buildEmbedLayoutNodes, PlatformLayoutNode } from '../platform/StarMapLayout'
import { StarMapRetainedProbe, StarMapRetainedProbeData } from './StarMapRetainedProbe'
import { RetainedCard, RetainedPoint, RetainedScene, RetainedLabel, RetainedEdge, RetainedPreview } from './StarMapRetainedSurface'
import { StarMapLibraryPanel } from './StarMapLibraryPanel'
import { StarMapProofReplayPanel } from './StarMapProofReplayPanel'
import { CompactPageState, CompactPageStateKind } from '../../../ui/components/CompactPageState'
import { AnnotationObjectRefDto, nodeAssetRef } from '../../../corebridge/dto/AnnotationDtos'
import { AnnotationPanel } from '../../editor/annotation/AnnotationPanel'
import { WideTopActions } from '../../../app/navigation/wide/WideTopActions'
import { WideStarMapToolRail } from './wide/WideStarMapHome'
import { DesignTokens } from '../../../ui/theme/DesignTokens'

/**
 * 工具栏每次点击的**倍数**（#821）。
 *
 * #820 用 0.1 的加法步长：在 scale=2 时点一下是 2.1，在 scale=0.5 时
 * 是 0.6 —— 手感在两端完全不同，而且很快撞上原来的相机上限。
 * 改成乘法之后，每一档的相对变化一致，跨十几倍缩放都有同样的"点一下"体感；
 * 比例连续变化，只有 Number 真正上溢/下溢时 computeCameraZoomAround 才做数值规范化。
 */
const ZOOM_FACTOR: number = 1.2

interface StarMapSearchFocusGeometry {
  kind: 'node' | 'embed' | 'edge'
  itemId: string
  centerX: number
  centerY: number
}

/** 每个完整 route 各自保存的相机状态。 */
interface RouteCameraState {
  scale: number
  offsetX: number
  offsetY: number
}

interface RouteEntryContext {
  exitScale: number
  parentCenterX: number
  parentCenterY: number
  parentDiameter: number
  parentCamera: RouteCameraState
  childBounds: ContentBounds | null
  entryCamera: RouteCameraState | null
}

interface RouteArtworkTransform {
  scale: number
  x: number
  y: number
}

interface RoutePortalFrame {
  x: number
  y: number
  diameter: number
  scale: number
  offsetX: number
  offsetY: number
}

function routePortalFrame(from: RoutePortalFrame, to: RoutePortalFrame, t: number,
  entering: boolean): RoutePortalFrame {
  const p: number = t < 0.5 ? 4 * t * t * t : 1 - Math.pow(-2 * t + 2, 3) / 2
  const q: number = Math.min(1, (entering ? p : 1 - p) / 0.8)
  const eased: number = q * q * (3 - 2 * q)
  const content: number = entering ? eased : 1 - eased
  return { x: from.x + (to.x - from.x) * p, y: from.y + (to.y - from.y) * p,
    diameter: from.diameter + (to.diameter - from.diameter) * p,
    scale: from.scale + (to.scale - from.scale) * content,
    offsetX: from.offsetX + (to.offsetX - from.offsetX) * content,
    offsetY: from.offsetY + (to.offsetY - from.offsetY) * content }
}

const ROUTE_EXIT_RATIO: number = 0.82
const ROUTE_MOTION_MS: number = 260
const ROUTE_ARTWORK_ID: string = 'sujian-starmap-route-artwork'

@Component
export struct StarMapScreen {
  // 导航
  @Consume("navPathStack") navPathStack: NavPathStack

  // Issue #972：详情页可能从星图 Tab 打开，也可能从写作工作台（作品 Tab）打开。
  // 角色上报必须使用真实 owner Tab，否则 NavigationChromeStore 会把详情写进错误的标签缓存。
  @Prop screenTabIndex: number = 1

  // 根星图状态
  @State rootStarmapId: string = ''
  @State starmapId: string = ''
  /**
   * 当前活动画布的完整入口 route。空数组 = 根画布。
   * 每次进入 Embed 只追加一段；退出只移除最后一段。A→B→A / A→A 都是合法 route。
   */
  @State activePath: StarMapPathSegment[] = []
  /** 当前 route 依次经过的 starmapId（含根，允许重复）。只用于投影深度保护，不拒绝路径。 */
  @State activeStarmapIds: string[] = []
  @State starmapTitle: string = ''
  @State rootStarmapTitle: string = ''
  @State private embedTargetTitles: Map<string, string> = new Map()
  private embedTargetTitlesRequested: boolean = false
  @State graph: StarMapGraph | null = null
  @State isLoading: boolean = true
  @State errorMessage: string = ''
  @State private annotationProjectId: string = ''
  @State private compactAnnotationPanelOpen: boolean = false
  @State private starMapToolPanelOpen: boolean = false
  @State private selectedStarMapTool: string = 'ai'
  @State private starMapProofVisible: boolean = false
  /** 窄屏素材库抽屉；宽屏直接常驻左栏。 */
  @State private libraryDrawerOpen: boolean = false

  // 全局视角相机（#818/#1009）：当前活动画布只有这一台相机。
  // 工具栏 +/- 和画布双指捏合改的都是它；节点和入口都只是这张画布里的内容。
  // 切换 route 时按完整路径分别保存/恢复视角，不存在“单独缩放某个入口”这条路径。
  @State cameraScale: number = 1
  @State cameraOffsetX: number = 0
  @State cameraOffsetY: number = 0

  // 主题和适配
  @State themeConfig: ThemeConfig = HarmonyThemeAdapter.getInstance().getCurrentTheme()
  @State adaptiveState: AdaptiveState = getAdaptiveState()
  @State useHdsNav: boolean = false
  @State headerActions: ActionSlot[] = []

  // 只动画画布外层；不在动画的每帧重算节点、命中或子图。
  @State routeArtworkPlaying: boolean = false
  @State routeArtworkEntering: boolean = true
  @State routeFrame: image.PixelMap | undefined = undefined
  @State portalFrame: RoutePortalFrame = { x: 0, y: 0, diameter: 0, scale: 1, offsetX: 0, offsetY: 0 }
  private portalEnd: RoutePortalFrame = { x: 0, y: 0, diameter: 0, scale: 1, offsetX: 0, offsetY: 0 }
  private routeAnimator: AnimatorResult | null = null
  private routeMotionTimer: number = -1

  // Canvas 生命周期
  @State canvasActive: boolean = false

  // Issue #982：搜索结果精确落到节点/边/嵌入/链接时，图加载完成后解析几何、选中并居中。
  private searchFocusKind: string = ''
  private searchFocusId: string = ''
  private searchFocusHandled: boolean = false
  private searchFocusTimerId: number = -1

  // 加载序号：防止切层后旧异步结果覆盖新层
  private graphLoadGeneration: number = 0
  // route 解析序号：连续点入口/返回时，只允许最后一次导航落地
  private routeRequestGeneration: number = 0
  /** 每个完整 route 自己的相机。退出时恢复进入前的视角，而不是复用子画布相机。 */
  private routeCameras: Map<string, RouteCameraState> = new Map<string, RouteCameraState>()
  /** 进入 route 时的父入口快照，用于缩小回父画布。 */
  private routeEntryContexts: Map<string, RouteEntryContext> = new Map<string, RouteEntryContext>()
  /** route 加载/镜头恢复期间不触发缩放穿越，避免反馈环。 */
  private routeTransitioning: boolean = false
  @State pinchEpoch: number = 0
  private pinchBase: RouteCameraState = { scale: 1, offsetX: 0, offsetY: 0 }
  private pinchBaseRatio: number = 1
  private pinchRatio: number = 1
  private pinchX: number = 0
  private pinchY: number = 0
  private routePinchRatio: number = 1
  private routePinchEpoch: number = 0
  private zoomTraversalTimerId: number = -1
  private pendingZoomPrevious: number = -1
  private pendingZoomNext: number = -1
  // Issue #988：附近设备提交期间先等在途星图写入，提交后重载当前图。
  private unregisterPeerSync: (() => void) | null = null

  // 画布尺寸（用于 zoomAround 计算可视中心）
  // 同时也是**根 StarMap 实际视口**（#820）：不是物理屏幕，是这张星图真正能画东西的那块区域。
  @State canvasWidth: number = 0
  @State canvasHeight: number = 0

  /**
   * 当前视觉焦点的 scenePath 描述（根为 'root'）。
   *
   * 焦点只是"显示参考根"和接续状态的一部分，**不决定**任何渲染器、细节档位或
   * Embed 的展开/折叠；它**不是**页面、不是另一台相机、也不落盘。
   * 整棵树仍然只有一台全局相机，坐标系仍然是 root world → 全局相机 → 屏幕。
   * 窗口尺寸变化时它保持不动，不重新 fit 根图，也不把用户拽回根层。
   *
   * 只在这几个时机重算：全局相机变化、视口尺寸变化、捏合结束。
   * 绝不在 build() 或任何组件重建过程中写它（重建里改状态会触发重建死循环）。
   */
  @State focusScenePath: string = 'root'

  // 共享对象
  @State private backlinks: StarMapBacklinkRow[] = []
  @State private backlinkOverview: boolean = true
  @State private backlinkAnchorEpoch: number = 0
  @State private backlinkNamedEntry: AnnotationObjectRefDto | null = null
  private backlinkGeneration: number = 0
  private backlinkBusy: boolean = false
  private annotations: NativeAnnotationBridge = new NativeAnnotationBridge()

  private bridge: IWriterCoreBridge = getBridge()
  private themeAdapter: HarmonyThemeAdapter = HarmonyThemeAdapter.getInstance()
  private themeObserver: ThemeObserver | null = null
  private adaptiveObserver: AdaptiveObserver | null = null
  private gestureTracker: StarMapGestureStateTracker = new StarMapGestureStateTracker()
  // 全树唯一的选中状态（#816）：根和所有子 Scene 共用，选中身份是 scenePath + kind + itemId
  @State selectionState: StarMapSelectionState = new StarMapSelectionState()
  // 全树唯一的 Scene 注册表：双指入口按 scenePath 找归属层已作废（#818），
  // 这里只服务跨层连线（求最近公共祖先）和递归命中
  private sceneRegistry: StarMapSceneRegistry = new StarMapSceneRegistry()

  async aboutToAppear() {
    hilog.info(0x0000, 'StarMapScreen', 'route name=StarMap')
    // Issue #988：附近设备同步不能只靠 Home 刷新；活跃星图要先等在途 CRUD 落盘，
    // 提交完成后按磁盘最新 graph.json 重载，避免旧内存图在后续保存时覆盖同步结果。
    this.unregisterPeerSync = StarMapSyncBarrier.getInstance().register({
      beforePeerCommit: async (paths: string[]): Promise<void> => {
        await this.closeStarMapStores(paths)
      },
      afterPeerCommit: async (paths: string[], applied: number,
        conflicts: number): Promise<void> => {
        await this.reloadAfterPeerCommit(paths, applied, conflicts)
      }
    })
    // Issue #988：用户点选节点/Embed/边时立即冻结当前星图快照，而不是只等相机变化。
    this.selectionState.setChangedListener((): void => {
      this.updateContinuationSnapshot()
      void this.refreshBacklinks()
    })
    const paramsArr = this.navPathStack.getParamByName(Routes.StarMap) as StarMapRouteParams[]
    const params = paramsArr && paramsArr.length > 0 ? paramsArr[paramsArr.length - 1] : null
    if (params) {
      this.starmapId = params.starmapId
      this.rootStarmapId = params.starmapId
      this.activeStarmapIds = [params.starmapId]
      this.starmapTitle = params.starmapTitle
      this.rootStarmapTitle = params.starmapTitle
      if (params.focusKind !== undefined && params.focusId !== undefined) {
        this.searchFocusKind = params.focusKind
        this.searchFocusId = params.focusId
      }
      // Issue #988：接续恢复同一张星图的相机、视觉焦点和选中对象。
      if (params.cameraScale !== undefined && params.cameraScale > 0) {
        this.cameraScale = params.cameraScale
      }
      if (params.cameraOffsetX !== undefined) {
        this.cameraOffsetX = params.cameraOffsetX
      }
      if (params.cameraOffsetY !== undefined) {
        this.cameraOffsetY = params.cameraOffsetY
      }
      if (params.focusScenePath !== undefined && params.focusScenePath.length > 0) {
        this.focusScenePath = params.focusScenePath
      }
      if (params.selectedNodeId !== undefined && params.selectedNodeId.length > 0) {
        const selectedKind: StarMapSelectionKind =
          (params.selectedKind as StarMapSelectionKind | undefined) ?? 'node'
        this.selectionState.select([], selectedKind, params.selectedNodeId)
      }
      this.updateContinuationSnapshot()
      this.loadStarMap()
    } else {
      // 没有路由参数时不自动选择第一张星图，直接显示空状态
      this.isLoading = false
    }

    this.useHdsNav = PlatformApiResolver.getInstance().isApiAtLeast(23)
    this.headerActions = resolveScreenPolicy(ScreenRole.StarMapDetail).actionSlots

    const self = this
    this.themeObserver = new ThemeObserverImpl((theme: ThemeConfig) => {
      self.themeConfig = theme
    })
    this.themeAdapter.addObserver(this.themeObserver!)

    this.adaptiveObserver = new SimpleAdaptiveObserver((state: AdaptiveState) => {
      self.adaptiveState = state
    })
    AdaptiveContext.getInstance().addObserver(this.adaptiveObserver)
    this.adaptiveState = AdaptiveContext.getInstance().getCurrentState()

    this.canvasActive = true
  }

  aboutToDisappear() {
    this.canvasActive = false
    this.resetRouteArtwork()
    this.routeArtworkPlaying = false
    this.routeFrame = undefined
    this.routeRequestGeneration++
    this.gestureTracker.endPinch()
    this.backlinkGeneration++
    if (this.unregisterPeerSync !== null) {
      this.unregisterPeerSync()
      this.unregisterPeerSync = null
    }
    this.selectionState.setChangedListener(null)
    this.gestureTracker.reset()
    if (this.searchFocusTimerId !== -1) {
      clearTimeout(this.searchFocusTimerId)
      this.searchFocusTimerId = -1
    }
    if (this.themeObserver) {
      this.themeAdapter.removeObserver(this.themeObserver)
    }
    if (this.adaptiveObserver) {
      AdaptiveContext.getInstance().removeObserver(this.adaptiveObserver)
    }
  }

  private async reloadAfterPeerCommit(paths: string[], applied: number,
    conflicts: number): Promise<void> {
    if (applied <= 0) {
      return
    }
    if (this.embedTargetTitlesRequested &&
      paths.some((path: string): boolean => path === 'app/starmaps/index.json' ||
        (path.startsWith('app/starmaps/') && path.endsWith('.meta.json')))) {
      void this.loadEmbedTargetTitles()
    }
    const currentPrefix: string = `app/starmaps/${this.starmapId}/`
    const affectsCurrent: boolean = paths.some((path: string): boolean =>
      path === 'app/starmaps/index.json' || path === `${currentPrefix}graph.json` ||
      path.startsWith(currentPrefix))
    if (!affectsCurrent) {
      return
    }
    // 先让 Core 丢弃旧 Store（close 会 flush dirty），再从磁盘重载；
    // 只调用 getStarMapGraph 会命中原缓存，看不到 ETS 刚写入的对象。
    await this.closeStarMapStores(paths)
    await this.loadStarMap()
    if (conflicts > 0) {
      this.showSearchFocusToast(`附近设备同步完成，有 ${conflicts} 个星图冲突待处理`)
    }
  }

  private async closeStarMapStores(paths: string[]): Promise<void> {
    const ids: string[] = []
    const add = (id: string): void => {
      if (id.length > 0 && !ids.includes(id)) {
        ids.push(id)
      }
    }
    add(this.starmapId)
    paths.forEach((path: string): void => {
      const match = /^app\/starmaps\/([^/]+)\//.exec(path)
      if (match !== null) {
        add(match[1])
      }
    })
    for (const id of ids) {
      const result = await this.bridge.closeStarMapStore(id)
      if (!result.success) {
        const detail: string = result.userMessage ?? result.rawError ?? '星图缓存关闭失败'
        throw new Error(detail)
      }
    }
  }

  /** 有子图才请求列表，并让初始画布先完成布局，不阻塞图加载。 */
  private scheduleEmbedTargetTitles(): void {
    if (this.embedTargetTitlesRequested || this.graph === null || this.graph.embeds.length === 0) {
      return
    }
    this.embedTargetTitlesRequested = true
    setTimeout((): void => {
      if (this.canvasActive) {
        void this.loadEmbedTargetTitles()
      }
    }, 0)
  }

  /** 整个页面共享一份星图名称快照，嵌套画布只查询缓存。 */
  private async loadEmbedTargetTitles(): Promise<void> {
    const result = await this.bridge.listStarMaps()
    if (result.success && result.data !== undefined) {
      const titles = new Map<string, string>()
      for (const meta of result.data) {
        titles.set(meta.starmapId, meta.title)
      }
      this.embedTargetTitles = titles
    }
  }

  async loadStarMap(preloaded: StarMapGraph | null = null) {
    const generation = ++this.graphLoadGeneration
    const requestedStarmapId = this.starmapId

    this.isLoading = preloaded === null
    this.errorMessage = ''

    try {
      const data: StarMapGraph | null = preloaded ?? await this.readRouteGraph(requestedStarmapId)

      if (generation !== this.graphLoadGeneration ||
          requestedStarmapId !== this.starmapId) {
        return
      }

      if (data !== null) {
        this.graph = data
        const metaResult = await this.bridge.getStarMap(requestedStarmapId)
        if (generation !== this.graphLoadGeneration || requestedStarmapId !== this.starmapId) {
          return
        }
        if (metaResult.success && metaResult.data !== undefined) {
          this.annotationProjectId = metaResult.data.projectId ?? ''
        }
        this.updateContinuationSnapshot()
        void this.refreshBacklinks()
        // Issue #982：子 Scene 完成布局后会回调 onSceneGeometryReady；这里先排一次，
        // 视口尺寸或图数据哪个先到位都能触发同一条幂等定位。
        this.scheduleSearchFocus()
      } else {
        this.errorMessage = getContext(this).resourceManager.getStringSync($r('app.string.error_load_starmap').id)
      }
    } catch (err) {
      if (generation !== this.graphLoadGeneration ||
          requestedStarmapId !== this.starmapId) {
        return
      }
      this.errorMessage = getContext(this).resourceManager.getStringSync($r('app.string.error_load_starmap_detail').id)
    } finally {
      if (generation === this.graphLoadGeneration &&
          requestedStarmapId === this.starmapId) {
        this.isLoading = false
      }
    }
  }

  /**
   * 入口段真正的对象 ID：Embed 用 instanceId，Portal 用 nodeId。
   *
   * 路径身份本身统一走 describeScenePath；这里只用于在父画布 rects 里
   * 找到入口对应的实测矩形。
   */
  private routeSegmentObjectId(segment: StarMapPathSegment): string {
    if (segment.type === 'enterPortal') {
      return segment.nodeId ?? segment.instanceId ?? ''
    }
    return segment.instanceId ?? segment.nodeId ?? ''
  }

  private saveRouteCamera(path: StarMapPathSegment[]): void {
    this.routeCameras.set(describeScenePath(path), {
      scale: this.cameraScale,
      offsetX: this.cameraOffsetX,
      offsetY: this.cameraOffsetY
    })
  }

  private restoreRouteCamera(path: StarMapPathSegment[]): void {
    const camera: RouteCameraState | undefined = this.routeCameras.get(describeScenePath(path))
    if (camera === undefined) {
      this.cameraScale = 1
      this.cameraOffsetX = 0
      this.cameraOffsetY = 0
      return
    }
    this.cameraScale = Number.isFinite(camera.scale) && camera.scale > 0 ? camera.scale : 1
    this.cameraOffsetX = Number.isFinite(camera.offsetX) ? camera.offsetX : 0
    this.cameraOffsetY = Number.isFinite(camera.offsetY) ? camera.offsetY : 0
  }

  /** 逐段解析 route，得到含根的完整 starmap 链（允许重复）。 */
  private async resolveStarmapIdChain(path: StarMapPathSegment[]): Promise<string[] | null> {
    let ids: string[] = [this.rootStarmapId]
    let start: number = 0
    // 点击入口时 route 通常就是“当前活动路径 + 一段”，直接续用已解析链，
    // 避免在 100 层路径里为了进下一层反复重解所有前缀。
    if (path.length === this.activePath.length + 1 &&
        describeScenePath(path.slice(0, this.activePath.length)) === describeScenePath(this.activePath)) {
      ids = this.activeStarmapIds.slice()
      start = this.activePath.length
    }
    for (let i = start; i < path.length; i++) {
      const resolved = await this.bridge.resolveStarMapPath(
        this.rootStarmapId, path.slice(0, i + 1))
      if (!resolved.success || !resolved.data || !resolved.data.finalStarmapId) {
        return null
      }
      ids.push(resolved.data.finalStarmapId)
    }
    return ids
  }

  /**
   * 进入入口瞬间的镜头：把父画布里“入口内部的真实投影”换算成子画布自己的相机。
   *
   * 子 Scene 的屏幕比例 = fitScale * 父相机比例，子 Scene 内容在父入口盒里的
   * 局部偏移也已经乘过父比例。这里按完整 route 求根屏幕坐标，不按 starmapId
   * 猜测，因此 A→A / A→B→A 的每一次入口都得到各自正确的实例镜头。
   */
  private entryCameraForRoute(path: StarMapPathSegment[]): RouteCameraState | null {
    if (path.length === 0) {
      return null
    }
    const parentPath: StarMapPathSegment[] = path.slice(0, -1)
    const last: StarMapPathSegment = path[path.length - 1]
    const rootHandle = this.sceneRegistry.getRoot()
    const parentHandle = this.sceneRegistry.find(parentPath)
    const childHandle = this.sceneRegistry.find(path)
    if (rootHandle === null || parentHandle === null || childHandle === null) {
      return null
    }
    const entryObjectId: string = this.routeSegmentObjectId(last)
    const rect: PlatformNodeRect | undefined =
      parentHandle.rects.find((item: PlatformNodeRect) => item.nodeId === entryObjectId)
    if (rect === undefined) {
      return null
    }
    const rootContext = buildRecursiveSceneContext(rootHandle)
    const parentLocal = canvasToScreen(
      rect.x, rect.y, parentHandle.scale, parentHandle.offsetX, parentHandle.offsetY)
    const parentRoot = convertPointToRoot(rootContext, parentPath, parentLocal.x, parentLocal.y)
    const childRoot = convertPointToRoot(
      rootContext, parentPath,
      parentLocal.x + childHandle.offsetX, parentLocal.y + childHandle.offsetY)
    const scale: number = childHandle.scale
    return {
      scale: Number.isFinite(scale) && scale > 0 ? scale : 1,
      offsetX: Number.isFinite(childRoot.x) ? childRoot.x : 0,
      offsetY: Number.isFinite(childRoot.y) ? childRoot.y : 0
    }
  }

  /** 默认给子图全览。手动打开才恢复记忆的查看位置；捏合穿越不跳到旧大倍率。 */
  private initialChildCamera(path: StarMapPathSegment[], fromZoom: boolean): RouteCameraState {
    const remembered: RouteCameraState | undefined = this.routeCameras.get(describeScenePath(path))
    if (!fromZoom && remembered !== undefined) return remembered
    const child = this.sceneRegistry.find(path)
    const bounds = child === null ? null : computeContentBounds(child.rects)
    if (bounds === null || this.canvasWidth <= 48 || this.canvasHeight <= 48) {
      return { scale: 1, offsetX: this.canvasWidth / 2, offsetY: this.canvasHeight / 2 }
    }
    const fit = computeFittedViewport(bounds, this.canvasWidth, this.canvasHeight, 24,
      this.canvasWidth, this.canvasHeight)
    const scale: number = Math.min(1, fit.zoomScale)
    const centerX: number = bounds.minX + bounds.width / 2
    const centerY: number = bounds.minY + bounds.height / 2
    return { scale: scale, offsetX: this.canvasWidth / 2 - centerX * scale,
      offsetY: this.canvasHeight / 2 - centerY * scale }
  }

  private artworkBetween(from: RouteCameraState, to: RouteCameraState): RouteArtworkTransform {
    const scale: number = from.scale / to.scale
    return { scale: scale, x: from.offsetX - to.offsetX * scale, y: from.offsetY - to.offsetY * scale }
  }

  private resetRouteArtwork(): void {
    if (this.routeMotionTimer >= 0) clearTimeout(this.routeMotionTimer)
    this.routeMotionTimer = -1
    const animator: AnimatorResult | null = this.routeAnimator
    this.routeAnimator = null
    animator?.cancel()
    this.portalFrame = { x: 0, y: 0, diameter: 0, scale: 1, offsetX: 0, offsetY: 0 }
  }

  private async readRouteGraph(starmapId: string): Promise<StarMapGraph | null> {
    try {
      const result = await this.bridge.getStarMapGraph(starmapId)
      return result.success && result.data !== undefined ? result.data : null
    } catch (error) {
      hilog.warn(0x0000, 'StarMapScreen', 'route graph read failed')
      return null
    }
  }

  private async freezeRouteArtwork(diameter: number): Promise<image.PixelMap | undefined> {
    if (diameter <= 0 || !this.canvasActive) return undefined
    try {
      return await this.getUIContext().getComponentSnapshot().get(ROUTE_ARTWORK_ID, { scale: 0.65 })
    } catch (error) {
      hilog.warn(0x0000, 'StarMapScreen', 'route artwork unavailable')
      return undefined
    }
  }

  private routeCircle(): CircleShape {
    const frame: RoutePortalFrame = this.portalFrame
    return new CircleShape({ width: frame.diameter, height: frame.diameter }).position({
      x: frame.x - frame.diameter / 2, y: frame.y - frame.diameter / 2
    })
  }

  private incomingRouteClip(): CircleShape | RectShape {
    if (this.routeArtworkPlaying && this.routeArtworkEntering) return this.routeCircle()
    return new RectShape({ width: this.canvasWidth, height: this.canvasHeight })
  }

  private stageRouteArtwork(entering: boolean, entryX: number, entryY: number, diameter: number,
    projection: RouteArtworkTransform | null, frame: image.PixelMap | undefined): void {
    if (frame === undefined || diameter <= 0 || this.canvasWidth <= 0 || this.canvasHeight <= 0) return
    const full: RoutePortalFrame = {
      x: this.canvasWidth / 2, y: this.canvasHeight / 2,
      diameter: Math.max(diameter, Math.hypot(this.canvasWidth, this.canvasHeight) + 8),
      scale: 1, offsetX: 0, offsetY: 0
    }
    const portal: RoutePortalFrame = { x: entryX, y: entryY, diameter: diameter,
      scale: projection?.scale ?? 1, offsetX: projection?.x ?? 0, offsetY: projection?.y ?? 0 }
    this.routeArtworkEntering = entering
    this.routeFrame = frame
    this.portalFrame = entering ? portal : full
    this.portalEnd = entering ? full : portal
    this.routeArtworkPlaying = true
  }

  private finishRouteWithMotion(request: number): void {
    if (request !== this.routeRequestGeneration) return
    if (!this.routeArtworkPlaying || !this.canvasActive) {
      this.resetRouteArtwork()
      this.routeFrame = undefined
      this.routeTransitioning = false
      return
    }
    const from: RoutePortalFrame = this.portalFrame
    const entering: boolean = this.routeArtworkEntering
    this.routeMotionTimer = setTimeout((): void => {
      this.routeMotionTimer = -1
      if (request !== this.routeRequestGeneration || !this.canvasActive) return
      const animator: AnimatorResult = this.getUIContext().createAnimator({
        duration: ROUTE_MOTION_MS, easing: 'linear', delay: 0, fill: 'forwards',
        direction: 'normal', iterations: 1, begin: 0, end: 1
      })
      this.routeAnimator = animator
      animator.onFrame = (value: number): void => {
        if (this.routeAnimator !== animator) return
        this.portalFrame = routePortalFrame(from, this.portalEnd, value, entering)
      }
      animator.onFinish = (): void => {
        if (this.routeAnimator !== animator) return
        this.routeAnimator = null
        this.resetRouteArtwork()
        this.routeArtworkPlaying = false
        this.routeFrame = undefined
        this.routeTransitioning = false
      }
      animator.play()
    }, 16)
  }

  /**
   * 按完整 route 切换当前活动画布。
   *
   * route 只追加一段 enterEmbed，解析和加载都交给 Core；同一 starmap 可以出现在
   * 任意多个路径位置，这里不做“已访问”拒绝。离开当前画布前先保存相机，
   * 返回时恢复原画布视角。
   */
  private async openActiveRoute(path: StarMapPathSegment[], fromZoom: boolean): Promise<void> {
    if (this.routeTransitioning) return
    this.routeTransitioning = true
    this.routePinchRatio = this.pinchRatio
    this.routePinchEpoch = this.pinchEpoch
    const request: number = ++this.routeRequestGeneration
    const ids: string[] | null = await this.resolveStarmapIdChain(path)
    if (request !== this.routeRequestGeneration || ids === null) {
      if (request === this.routeRequestGeneration) {
        this.routeTransitioning = false
        this.showSearchFocusToast('无法进入该子星图')
      }
      return
    }
    const targetStarmapId: string = ids[ids.length - 1]
    this.saveRouteCamera(this.activePath)
    const entryCamera: RouteCameraState | null = this.entryCameraForRoute(path)
    const target: RouteCameraState = this.initialChildCamera(path, fromZoom)
    const readableBaseline: number = Math.min(1, target.scale)
    const exitScale: number = readableBaseline * ROUTE_EXIT_RATIO
    const parent = this.sceneRegistry.find(this.activePath)
    const entryId: string = this.routeSegmentObjectId(path[path.length - 1])
    const entry = parent?.rects.find((rect: PlatformNodeRect): boolean => rect.nodeId === entryId)
    const center = entry === undefined
      ? { x: this.canvasWidth / 2, y: this.canvasHeight / 2 } as StarMapPoint
      : canvasToScreen(entry.x + entry.width / 2, entry.y + entry.height / 2,
        this.cameraScale, this.cameraOffsetX, this.cameraOffsetY)
    const diameter: number = entry === undefined ? 0 : Math.min(entry.width, entry.height) * this.cameraScale
    const preview = this.sceneRegistry.find(path)
    const childBounds: ContentBounds | null = preview === null ? null : computeContentBounds(preview.rects)
    this.routeEntryContexts.set(describeScenePath(path), {
      exitScale: exitScale, parentCenterX: center.x, parentCenterY: center.y, parentDiameter: diameter,
      childBounds: childBounds, entryCamera: entryCamera, parentCamera: this.currentRouteCamera()
    })
    const artwork: Promise<image.PixelMap | undefined> = this.freezeRouteArtwork(diameter)
    const data: StarMapGraph | null = await this.readRouteGraph(targetStarmapId)
    const frozen: image.PixelMap | undefined = await artwork
    if (request !== this.routeRequestGeneration || !this.canvasActive) return
    if (data === null) {
      this.routeTransitioning = false
      this.showSearchFocusToast('无法加载子星图')
      return
    }
    this.routeCameras.set(describeScenePath(path), target)
    this.stageRouteArtwork(true, center.x, center.y, diameter,
      entryCamera === null ? null : this.artworkBetween(entryCamera, target), frozen)
    // 一次交付新 route 和预载图，避免清空、重建两遍。
    this.activePath = path
    this.activeStarmapIds = ids
    this.starmapId = targetStarmapId
    this.focusScenePath = 'root'
    this.selectionState.clear()
    this.restoreRouteCamera(path)
    void this.loadStarMap(data)
    this.finishRouteWithMotion(request)
    hilog.info(0x0000, 'StarMapGesture', 'route_switch depth=%{public}d pinch=%{public}s scale=%{public}s',
      this.activePath.length, String(this.gestureTracker.isPinching()), this.cameraScale.toFixed(3))
    this.resumePinchAfterRoute()
  }

  private enterEmbedRoute(path: StarMapPathSegment[], fromZoom: boolean = false): void {
    void this.openActiveRoute(path, fromZoom)
  }

  /** 退出当前活动画布：只移除 route 最后一段，回到进入前的入口实例。 */
  private async exitActiveCanvas(fromZoom: boolean = false): Promise<void> {
    if (this.routeTransitioning) return
    if (this.activePath.length === 0) {
      this.navPathStack.pop()
      return
    }
    this.routeTransitioning = true
    this.routePinchRatio = this.pinchRatio
    this.routePinchEpoch = this.pinchEpoch
    const request: number = ++this.routeRequestGeneration
    this.saveRouteCamera(this.activePath)
    const parentPath: StarMapPathSegment[] = this.activePath.slice(0, -1)
    const parentStarmapId: string = this.activeStarmapIds[parentPath.length] ?? this.rootStarmapId
    const context: RouteEntryContext | undefined = this.routeEntryContexts.get(describeScenePath(this.activePath))
    const diameter: number = context?.parentDiameter ?? 0
    const artwork: Promise<image.PixelMap | undefined> = this.freezeRouteArtwork(diameter)
    const data: StarMapGraph | null = await this.readRouteGraph(parentStarmapId)
    const frozen: image.PixelMap | undefined = await artwork
    if (request !== this.routeRequestGeneration || !this.canvasActive) return
    if (data === null) {
      this.routeTransitioning = false
      this.showSearchFocusToast('无法加载上层星图')
      return
    }
    const childCamera: RouteCameraState = { scale: this.cameraScale,
      offsetX: this.cameraOffsetX, offsetY: this.cameraOffsetY }
    if (fromZoom && context !== undefined) {
      this.routeCameras.set(describeScenePath(parentPath), this.parentCameraForExit(context, childCamera))
    }
    const parentCamera: RouteCameraState | undefined = this.routeCameras.get(describeScenePath(parentPath))
    if (context !== undefined && parentCamera !== undefined) {
      const transform: RouteArtworkTransform = this.artworkBetween(parentCamera, context.parentCamera)
      const centerX: number = context.parentCenterX * transform.scale + transform.x
      const centerY: number = context.parentCenterY * transform.scale + transform.y
      const entryCamera: RouteCameraState | null = context.entryCamera
      let projection: RouteArtworkTransform | null = null
      if (entryCamera !== null) {
        projection = this.artworkBetween({
          scale: entryCamera.scale * transform.scale,
          offsetX: entryCamera.offsetX * transform.scale + transform.x,
          offsetY: entryCamera.offsetY * transform.scale + transform.y
        }, childCamera)
      }
      this.stageRouteArtwork(false, centerX, centerY, diameter * transform.scale, projection, frozen)
    }
    this.activePath = parentPath
    this.activeStarmapIds = this.activeStarmapIds.slice(0, -1)
    this.starmapId = parentStarmapId
    this.focusScenePath = 'root'
    this.selectionState.clear()
    this.restoreRouteCamera(parentPath)
    void this.loadStarMap(data)
    this.finishRouteWithMotion(request)
    hilog.info(0x0000, 'StarMapGesture', 'route_switch depth=%{public}d pinch=%{public}s scale=%{public}s',
      this.activePath.length, String(this.gestureTracker.isPinching()), this.cameraScale.toFixed(3))
    this.resumePinchAfterRoute()
  }

  private parentCameraForExit(context: RouteEntryContext, child: RouteCameraState): RouteCameraState {
    const previous: RouteCameraState = context.parentCamera
    const entry: RouteCameraState | null = context.entryCamera
    const cap: number = previous.scale * ROUTE_EXIT_RATIO *
      Math.min(1, Math.min(this.canvasWidth, this.canvasHeight) * FOCUS_ENTER_COVERAGE / context.parentDiameter)
    const ratio: number = entry !== null ? entry.scale / previous.scale : 0
    const scale: number = ratio > 0 ? Math.min(child.scale / ratio, cap) : cap
    const worldX: number = (context.parentCenterX - previous.offsetX) / previous.scale
    const worldY: number = (context.parentCenterY - previous.offsetY) / previous.scale
    const bounds: ContentBounds | null = context.childBounds
    const x: number = bounds === null ? context.parentCenterX :
      child.offsetX + (bounds.minX + bounds.width / 2) * child.scale
    const y: number = bounds === null ? context.parentCenterY :
      child.offsetY + (bounds.minY + bounds.height / 2) * child.scale
    return { scale: scale, offsetX: x - worldX * scale, offsetY: y - worldY * scale }
  }

  private isWideLayout(): boolean {
    return WideLayoutState.getInstance().current() === WideLayoutMode.Wide
  }

  private selectStarMapTool(key: string): void {
    this.selectedStarMapTool = key
    this.starMapToolPanelOpen = true
  }

  private toggleStarMapToolPanel(): void {
    this.starMapToolPanelOpen = !this.starMapToolPanelOpen
  }

  private async refreshBacklinks(): Promise<void> {
    const generation = ++this.backlinkGeneration
    this.backlinks = []
    this.backlinkNamedEntry = null
    if (this.graph === null || this.graph.starmapId !== this.starmapId) return

    const selection = this.selectionState.getSelection()
    const isInActiveScene = describeScenePath(selection.scenePath) === describeScenePath(this.activePath)
    const isObject = isInActiveScene && (selection.kind === 'node' || selection.kind === 'embed')
    this.backlinkOverview = !isObject
    const refs: AnnotationObjectRefDto[] = []
    if (!isObject) {
      refs.push({ kind: 'starMap', projectId: this.annotationProjectId, objectId: this.starmapId })
    } else {
      const kind = selection.kind === 'embed' ? 'embedInstance' : 'nodeInstance'
      refs.push({ kind: kind, projectId: '', starmapId: this.starmapId, objectId: selection.itemId })
      const childId = selection.kind === 'embed'
        ? this.graph.embeds.find((item) => item.instanceId === selection.itemId)?.targetStarmapId
        : this.graph.nodes.find((item) => item.id === selection.itemId)?.portal?.destinationStarmapId
      if (childId !== undefined && childId.length > 0) {
        const child = await this.bridge.getStarMap(childId)
        if (generation !== this.backlinkGeneration) return
        if (child.data !== undefined) refs.push({ kind: 'starMap', projectId: child.data.projectId ?? '', objectId: childId })
      }
    }

    const incoming = await Promise.all(refs.map((ref) => this.annotations.findBacklinks({ objectRef: ref })))
    if (generation !== this.backlinkGeneration) return
    const sources: Map<string, AnnotationObjectRefDto> = new Map()
    for (const result of incoming) {
      for (const link of result.data ?? []) {
        sources.set(annotationObjectKey(link.source), link.source)
      }
    }
    const entries: StarMapBacklinkRow[] = await Promise.all(Array.from(sources.entries()).map(
      async (entry): Promise<StarMapBacklinkRow> => ({
        source: entry[1], key: entry[0], title: await annotationObjectTitle(entry[1], this.annotations)
      })))
    if (generation === this.backlinkGeneration) this.backlinks = entries
  }

  // Read the selected card's geometry through the same camera as StarMapScene.
  private backlinkAnchor(scale: number, offsetX: number, offsetY: number, _geometryEpoch: number): PlatformNodeRect | null {
    if (this.backlinkOverview) return null
    const selection = this.selectionState.getSelection()
    if (describeScenePath(selection.scenePath) !== describeScenePath(this.activePath)) return null
    const scene = this.sceneRegistry.find(this.activePath)
    const rect = scene?.rects.find((item) => item.nodeId === selection.itemId)
    if (rect === undefined) return null
    const position = canvasToScreen(rect.x, rect.y, scale, offsetX, offsetY)
    return { nodeId: rect.nodeId, x: position.x, y: position.y,
      width: rect.width * scale, height: rect.height * scale, radius: rect.radius * scale }
  }

  private async openBacklink(source: AnnotationObjectRefDto): Promise<void> {
    if (this.backlinkBusy) return
    this.backlinkBusy = true
    const generation = this.backlinkGeneration
    try {
      const result = await this.annotations.resolveLink({ objectRef: source })
      if (generation !== this.backlinkGeneration) return
      if (result.data?.state !== 'exists') {
        this.showSearchFocusToast('链接来源已不存在或尚未下载')
        return
      }
      if (result.data.target.objectRef?.kind === 'namedEntry') {
        this.backlinkNamedEntry = result.data.target.objectRef
        return
      }
      const route = await annotationLinkRoute(result.data.target, this.annotations)
      if (generation !== this.backlinkGeneration) return
      if (route === null) {
        this.showSearchFocusToast('无法打开链接来源')
        return
      }
      this.navPathStack.pushPath({ name: route.name, param: route.param })
    } finally {
      this.backlinkBusy = false
    }
  }

  private selectedStarMapAnnotationTarget(): AnnotationObjectRefDto {
    const selection = this.selectionState.getSelection()
    if (selection.itemId.length > 0 && selection.kind === 'node') {
      // #1060：节点标签按共享素材 assetId 绑定，不按画布实例 id；同一素材在
      // 多个画布上的实例共享标签。当前活动画布图就是选中项所在的图。
      const graph: StarMapGraph | null = this.graph
      const node: StarMapNode | undefined = graph !== null
        ? graph.nodes.find((item: StarMapNode) => item.id === selection.itemId)
        : undefined
      if (node !== undefined) {
        return nodeAssetRef(this.annotationProjectId,
          node.assetId.length > 0 ? node.assetId : node.id)
      }
      // 图还没加载完时退到画布实例身份，仍能定位到当前画布。
      const instanceRef: AnnotationObjectRefDto = {
        kind: 'nodeInstance',
        projectId: this.annotationProjectId,
        starmapId: this.starmapId,
        objectId: selection.itemId
      }
      return instanceRef
    }
    if (selection.itemId.length > 0 && selection.kind === 'embed') {
      const embedRef: AnnotationObjectRefDto = {
        kind: 'embedInstance',
        projectId: this.annotationProjectId,
        starmapId: this.starmapId,
        objectId: selection.itemId
      }
      return embedRef
    }
    return {
      kind: 'project',
      projectId: this.annotationProjectId,
      objectId: this.annotationProjectId
    }
  }

  /** 用当前打开的图和全屏视口算总览；不使用父圆内的小预览尺寸。 */
  private childOverviewCamera(): RouteCameraState | null {
    if (this.activePath.length === 0 || this.canvasWidth <= 48 || this.canvasHeight <= 48) return null
    const scene = this.sceneRegistry.find(this.activePath)
    const liveBounds: ContentBounds | null = scene === null ? null : computeContentBounds(scene.rects)
    const entry = this.routeEntryContexts.get(describeScenePath(this.activePath))
    const bounds: ContentBounds | null = liveBounds ?? entry?.childBounds ?? null
    if (bounds === null) return null
    const fit = computeFittedViewport(bounds, this.canvasWidth, this.canvasHeight, 24,
      this.canvasWidth, this.canvasHeight)
    return { scale: fit.zoomScale, offsetX: fit.offsetX, offsetY: fit.offsetY }
  }

  /** 第一次缩到全图时给这一轮手势一个停点；下一轮继续缩才允许退层。 */
  private snapChildOverview(scale: number): RouteCameraState | null {
    if (scale >= this.cameraScale) return null
    const overview = this.childOverviewCamera()
    if (overview === null || this.cameraScale <= overview.scale || scale > overview.scale) return null
    return overview
  }

  /**
   * Issue #982：搜索结果跳转星图对象。
   * 不把「打开星图」当成功：必须把稳定 Core id 解析成当前根 Scene 的画布几何，
   * 写入全树共享选中态，并按几何中心移动全局相机。link 没有独立位置，
   * 解析 source 到所属 node/embed 后选中/居中宿主对象。
   */
  private scheduleSearchFocus(): void {
    if (this.searchFocusHandled || this.searchFocusKind.length === 0 ||
      this.searchFocusId.length === 0 || this.searchFocusTimerId !== -1) {
      return
    }
    // 不在 build / 图数据 watch 的同步回调里直接改相机和选中，延后到下一帧。
    this.searchFocusTimerId = setTimeout((): void => {
      this.searchFocusTimerId = -1
      this.applySearchFocus()
    }, 0)
  }

  private applySearchFocus(): void {
    if (this.searchFocusHandled || this.searchFocusKind.length === 0 || this.searchFocusId.length === 0) {
      return
    }
    if (this.graph === null || this.canvasWidth <= 0 || this.canvasHeight <= 0) {
      return
    }
    const root: RecursiveSceneSource | null = this.sceneRegistry.getRoot()
    if (root === null) {
      return
    }
    // 根 Scene 句柄已注册但几何还没产出时继续等 onSceneGeometryReady / onAreaChange。
    if (root.rects.length === 0 && (this.graph.nodes.length > 0 || this.graph.embeds.length > 0)) {
      return
    }
    const focus: StarMapSearchFocusGeometry | null = this.resolveSearchFocusGeometry(root)
    if (focus === null) {
      // 图已经可用但目标不在当前星图（已删除/跨层不可见）：明确反馈，而不是只打开星图。
      this.searchFocusHandled = true
      this.showSearchFocusToast('未能在星图中定位目标')
      return
    }

    this.selectionState.select(this.activePath, focus.kind, focus.itemId)
    if (this.sceneRegistry !== null) {
      this.sceneRegistry.redrawAllEdges()
    }
    const cameraScale: number = this.cameraScale > 0 ? this.cameraScale : 1
    this.applyCamera(
      cameraScale,
      this.canvasWidth / 2 - focus.centerX * cameraScale,
      this.canvasHeight / 2 - focus.centerY * cameraScale
    )
    this.searchFocusHandled = true
  }

  private resolveSearchFocusGeometry(
    root: RecursiveSceneSource
  ): StarMapSearchFocusGeometry | null {
    if (this.searchFocusKind === 'node' || this.searchFocusKind === 'embed') {
      const rect: PlatformNodeRect | null = this.findFocusRect(root, this.searchFocusId)
      if (rect === null) {
        return null
      }
      return {
        kind: this.searchFocusKind === 'embed' ? 'embed' : 'node',
        itemId: this.searchFocusId,
        centerX: rect.x + rect.width / 2,
        centerY: rect.y + rect.height / 2
      }
    }

    if (this.searchFocusKind === 'edge') {
      const edge: PlatformEdgeRender | undefined =
        root.edges.find((item: PlatformEdgeRender): boolean => item.edgeId === this.searchFocusId)
      if (edge === undefined) {
        return null
      }
      return {
        kind: 'edge',
        itemId: edge.edgeId,
        // 聚焦实际路由上的标注位置；端点直线中点可能不在线上。
        centerX: edge.labelPoint.x,
        centerY: edge.labelPoint.y
      }
    }

    if (this.searchFocusKind === 'link') {
      const source: StarMapTargetPath | null = this.resolveLinkSource(this.searchFocusKind, this.searchFocusId)
      if (source === null) {
        return null
      }
      const ownerId: string = this.resolveLinkOwnerId(source, root)
      if (ownerId.length === 0) {
        return null
      }
      const rect: PlatformNodeRect | null = this.findFocusRect(root, ownerId)
      if (rect === null) {
        return null
      }
      return {
        // link 没有独立坐标，选中并居中它所属的 node / embed。
        kind: root.embedInstanceIds.has(ownerId) ? 'embed' : 'node',
        itemId: ownerId,
        centerX: rect.x + rect.width / 2,
        centerY: rect.y + rect.height / 2
      }
    }
    return null
  }

  private findFocusRect(root: RecursiveSceneSource, itemId: string): PlatformNodeRect | null {
    const rect: PlatformNodeRect | undefined =
      root.rects.find((item: PlatformNodeRect): boolean => item.nodeId === itemId)
    return rect !== undefined ? rect : null
  }

  private resolveLinkSource(kind: string, id: string): StarMapTargetPath | null {
    if (this.graph === null) {
      return null
    }
    if (kind === 'link') {
      const link = this.graph.links.find((item): boolean => item.linkId === id)
      return link !== undefined ? link.source : null
    }
    return null
  }

  /**
   * 解析 link 的 source 到当前根画布上可绘制的对象。
   * 优先复用边端点同一套规则（本地 node/anchor，深路径取第一段 enterEmbed/enterPortal），
   * 规则不适用时再退回 source.target.nodeId。
   */
  private resolveLinkOwnerId(source: StarMapTargetPath, root: RecursiveSceneSource): string {
    const visibleAnchor: string | null = resolveEdgeEndpointAnchor(source, this.starmapId)
    if (visibleAnchor !== null && this.findFocusRect(root, visibleAnchor) !== null) {
      return visibleAnchor
    }
    const directNodeId: string | null = source.target.nodeId
    if (directNodeId !== null && this.findFocusRect(root, directNodeId) !== null) {
      return directNodeId
    }
    return ''
  }

  private showSearchFocusToast(message: string): void {
    try {
      this.getUIContext().getPromptAction().showToast({ message: message })
    } catch (_e) {
      // Toast 失败不影响星图本身打开。
    }
  }

  private currentRouteCamera(): RouteCameraState {
    return { scale: this.cameraScale, offsetX: this.cameraOffsetX, offsetY: this.cameraOffsetY }
  }

  private startCanvasPinch(event: GestureEvent): void {
    if (this.isLoading || this.starMapProofVisible) return
    this.pinchBase = this.currentRouteCamera()
    this.pinchBaseRatio = 1
    this.pinchRatio = 1
    this.pinchEpoch++
    this.gestureTracker.beginPinch(event.pinchCenterX, event.pinchCenterY)
    logPinchBegin(event.pinchCenterX, event.pinchCenterY, this.cameraScale)
  }

  private updateCanvasPinch(event: GestureEvent): void {
    if (!this.gestureTracker.isPinching() || !Number.isFinite(event.scale) || event.scale <= 0) return
    this.pinchRatio = event.scale
    this.pinchX = event.pinchCenterX
    this.pinchY = event.pinchCenterY
    this.applyCanvasPinch()
  }

  private applyCanvasPinch(): void {
    const next = computeCameraPinch({
      scale: this.pinchBase.scale, offsetX: this.pinchBase.offsetX, offsetY: this.pinchBase.offsetY
    }, this.pinchBase.scale,
      this.pinchBaseRatio, this.pinchRatio, this.pinchX, this.pinchY)
    this.applyCamera(next.scale, next.offsetX, next.offsetY)
  }

  private resumePinchAfterRoute(): void {
    if (!this.gestureTracker.isPinching()) return
    this.pinchBase = this.currentRouteCamera()
    if (this.pinchEpoch !== this.routePinchEpoch) {
      this.pinchBaseRatio = this.pinchRatio
      return
    }
    // ArkUI 的 scale 是从双指落下累计；换层后从跨越阈值时的比例接着算。
    // 读图期间积累的长段手势不可在同一帧倾倒到新图；已交接后的移动仍按原比例。
    const carry: number = Math.min(1.15, Math.max(0.87, this.pinchRatio / this.routePinchRatio))
    this.pinchBaseRatio = this.pinchRatio / carry
    if (carry !== 1) this.applyCanvasPinch()
  }

  private endCanvasPinch(): void {
    if (!this.gestureTracker.isPinching()) return
    this.gestureTracker.endPinch()
    logPinchEnd(this.cameraScale)
    this.recomputeVisualFocus()
    this.consumePendingZoomTraversal()
  }

  applyCamera(scale: number, offsetX: number, offsetY: number): void {
    if ((this.routeTransitioning && !this.routeArtworkPlaying) || (scale === this.cameraScale &&
        offsetX === this.cameraOffsetX && offsetY === this.cameraOffsetY)) return
    const previousScale: number = this.cameraScale
    // 缩小经过全览后可在同一手势继续退出；按钮缩小仍保留全览停点。
    if (!this.routeTransitioning && !this.gestureTracker.isPinching()) {
      const overview: RouteCameraState | null = this.snapChildOverview(scale)
      if (overview !== null) {
        scale = overview.scale
        offsetX = overview.offsetX
        offsetY = overview.offsetY
      }
    }
    if (!this.routeTransitioning && scale < previousScale && this.activePath.length > 0) {
      const exitScale: number | null = this.childExitScale()
      if (exitScale !== null && scale <= exitScale && this.gestureTracker.isPinching()) {
        // 固定退场起点到阈值；超出的缩放量在父图继续，双指无需松开。
        const crossingScale: number = Math.min(previousScale, exitScale)
        const portion: number = (previousScale - crossingScale) / (previousScale - scale)
        this.cameraScale = crossingScale
        this.cameraOffsetX += (offsetX - this.cameraOffsetX) * portion
        this.cameraOffsetY += (offsetY - this.cameraOffsetY) * portion
        void this.exitActiveCanvas(true)
        return
      }
    }
    if (this.routeArtworkPlaying && !this.routeArtworkEntering) {
      const end: RoutePortalFrame = this.portalEnd
      const k: number = scale / this.cameraScale
      const dx: number = offsetX - this.cameraOffsetX * k
      const dy: number = offsetY - this.cameraOffsetY * k
      this.portalEnd = { x: end.x * k + dx, y: end.y * k + dy, diameter: end.diameter * k,
        scale: end.scale * k, offsetX: end.offsetX * k + dx, offsetY: end.offsetY * k + dy }
    }
    this.cameraScale = scale
    this.cameraOffsetX = offsetX
    this.cameraOffsetY = offsetY
    // 相机变了，每颗 Embed 的屏幕投影都变了，视觉焦点要重新判一次（#820）。
    // 结果不变时不写 @State，避免每帧捏合都触发一次无谓重建。
    this.recomputeVisualFocus()
    this.scheduleZoomTraversal(previousScale, scale)
    this.updateContinuationSnapshot()
  }

  /**
   * 缩放穿越检查要等本帧投影同步后再做。
   *
   * Scene 的 @Watch 会把新相机同步进注册表；用 0ms 任务避开“刚写 @State、
   * 子组件还没重算”的那一帧。只有比例真的变了才排队，纯平移不触发。
   */
  private scheduleZoomTraversal(previousScale: number, nextScale: number): void {
    if (this.routeTransitioning || this.isLoading) {
      return
    }
    if (!Number.isFinite(previousScale) || !Number.isFinite(nextScale) ||
        previousScale <= 0 || nextScale <= 0 || previousScale === nextScale) {
      return
    }
    this.pendingZoomPrevious = previousScale
    this.pendingZoomNext = nextScale
    if (this.zoomTraversalTimerId >= 0) {
      clearTimeout(this.zoomTraversalTimerId)
    }
    this.zoomTraversalTimerId = setTimeout((): void => {
      this.zoomTraversalTimerId = -1
      this.consumePendingZoomTraversal()
    }, 0)
  }

  /** 帧后消费最近一次缩放；Scene 几何就绪回调也会再推一次，避免单步按钮错过。 */
  private consumePendingZoomTraversal(): void {
    if (this.pendingZoomPrevious <= 0 || this.pendingZoomNext <= 0) {
      return
    }
    const previous: number = this.pendingZoomPrevious
    const next: number = this.pendingZoomNext
    this.pendingZoomPrevious = -1
    this.pendingZoomNext = -1
    this.maybeTraverseByZoom(previous, next)
  }

  private childExitScale(): number | null {
    const entry: RouteEntryContext | undefined =
      this.routeEntryContexts.get(describeScenePath(this.activePath))
    if (entry === undefined) return null
    const overview: RouteCameraState | null = this.childOverviewCamera()
    if (overview !== null) return Math.min(entry.exitScale, overview.scale * ROUTE_EXIT_RATIO)
    return this.graph !== null && this.graph.nodes.length === 0 && this.graph.embeds.length === 0
      ? entry.exitScale : null
  }

  /**
   * 用真实投影覆盖率驱动进入/退出，而不是独立于画布的固定层级按钮。
   *
   * 放大：只看“当前活动画布的直接入口”——当前图里的 Embed 圆壳投影直径
   * 达到短边 70% 时，按它的完整入口 route 进入下一层。先进入最近一层，
   * 不跳过中间投影。
   *
   * 缩小：先留出能看完整张图的总览，再继续缩小才退场。
   */
  private maybeTraverseByZoom(previousScale: number, nextScale: number): void {
    if (this.routeTransitioning || this.isLoading ||
        this.canvasWidth <= 0 || this.canvasHeight <= 0) {
      return
    }
    if (nextScale < previousScale && this.activePath.length > 0) {
      const exitScale: number | null = this.childExitScale()
      if (exitScale === null) return
      if (nextScale <= exitScale) void this.exitActiveCanvas(true)
      return
    }
    if (nextScale <= previousScale) {
      return
    }
    const root = this.sceneRegistry.find(this.activePath)
    if (root === null) {
      return
    }
    const shortSide: number = Math.min(this.canvasWidth, this.canvasHeight)
    let bestId: string = ''
    let nearest: number = Number.POSITIVE_INFINITY
    for (const rect of root.rects) {
      const coverage: number = Math.min(rect.width, rect.height) * root.scale / shortSide
      if (!root.embedInstanceIds.has(rect.nodeId) || coverage < FOCUS_ENTER_COVERAGE) {
        continue
      }
      const center = canvasToScreen(rect.x + rect.width / 2, rect.y + rect.height / 2,
        root.scale, root.offsetX, root.offsetY)
      const dx: number = center.x / this.canvasWidth - 0.5
      const dy: number = center.y / this.canvasHeight - 0.5
      // 只进入用户正在放大的入口。相同直径的圆框不能按存储顺序任选一颗。
      const limit: number = 0.5 - FOCUS_CENTER_ENTER_RATIO
      if (Math.abs(dx) > limit || Math.abs(dy) > limit) continue
      const distance: number = dx * dx + dy * dy
      if (distance < nearest) {
        bestId = rect.nodeId
        nearest = distance
      }
    }
    if (bestId.length > 0) {
      this.enterEmbedRoute(this.activePath.concat([{ type: 'enterEmbed', instanceId: bestId, nodeId: null }]), true)
    }
  }

  // Issue #988：星图接续状态只带稳定 ID、相机和焦点，不复制画布数据。
  private updateContinuationSnapshot(): void {
    if (this.starmapId.length === 0) {
      return
    }
    const selection = this.selectionState.getSelection()
    const payload: ContinuationPayload = {
      screen: 'starmap',
      tabIndex: 1,
      starmapId: this.starmapId,
      starmapTitle: this.starmapTitle,
      focusScenePath: this.focusScenePath,
      cameraScale: this.cameraScale,
      cameraOffsetX: this.cameraOffsetX,
      cameraOffsetY: this.cameraOffsetY
    }
    if (this.rootStarmapId !== this.starmapId) {
      payload.parentStarmapId = this.rootStarmapId
      payload.parentStarmapTitle = this.rootStarmapTitle
    }
    if (selection.kind !== 'none') {
      payload.selectedKind = selection.kind
      payload.selectedNodeId = selection.itemId
    }
    AppContinuationService.getInstance().updateCurrentScreen(payload)
  }

  /**
   * 重算视觉焦点（#820/#821）。
   *
   * 纯显示行为：读注册表里的 Scene 快照 → 收集候选 Embed 的圆心位置和所属层比例 →
   * 交给 StarMapVisualLod 的纯函数判（覆盖率过 0.70 进、过 0.55 出，中间那段滞回不动）。
   *
   * 覆盖率只依赖 Embed 的投影直径和根视口，与形状无关：Embed 的 world 尺寸
   * 恒为 DEFAULT_EMBED_DIAMETER，焦点判定不切换任何显示形态。
   *
   * 全程不写 Core、不新建页面、不动相机、不落盘；只在焦点真的变了时写一次 @State。
   * 注册表还没建起来（图没加载）时直接返回，保持 'root'。
   */
  private recomputeVisualFocus(): void {
    const rootScene: RecursiveSceneSource | null = this.sceneRegistry.getRoot()
    if (rootScene === null || this.canvasWidth <= 0 || this.canvasHeight <= 0) {
      return
    }
    const probes: EmbedFocusProbe[] = collectEmbedFocusProbes(
      buildRecursiveSceneContext(rootScene), this.canvasWidth, this.canvasHeight
    )
    const context: VisualLodContext = {
      viewportWidthVp: this.canvasWidth,
      viewportHeightVp: this.canvasHeight,
      focusScenePath: this.focusScenePath
    }
    const candidates: FocusCandidate[] = []
    for (const probe of probes) {
      const metrics: ProjectedEmbedMetrics = projectEmbedMetrics(probe.ownerScale, context)
      candidates.push({
        scenePath: probe.childScenePath,
        coverage: metrics.coverage,
        centerRatioX: probe.centerRatioX,
        centerRatioY: probe.centerRatioY
      })
    }
    const nextFocus: string = resolveFocusScenePath(this.focusScenePath, candidates)
    if (nextFocus !== this.focusScenePath) {
      this.focusScenePath = nextFocus
    }
  }

  /**
   * 任意一层的单指画布拖动都汇到这里，改的是唯一的全局相机（#818 复审）。
   *
   * 子星图不是独立窗口：手指落在根空白、子星图内部空白、二层子星图内部空白，
   * 拖的都是整张星图的视角，所以这里不关心是哪一层发起的。
   *
   * 注意是**目标值**不是增量：ArkUI PanGesture 的 event.offsetX/Y 是相对手势起点的
   * 累计位移，Scene 层已经算好了"起手基准 + 累计位移"，这里整份覆盖相机 offset。
   * 如果这里再写成 `cameraOffsetX + offsetX`，同一次手势的每一帧都会被叠加一遍。
   */
  panCameraTo(offsetX: number, offsetY: number) {
    this.applyCamera(this.cameraScale, offsetX, offsetY)
  }

  /**
   * 工具栏缩放：围绕可视画布中心改全局相机（#818）。
   *
   * 工具栏作用的是整棵树，不是"当前看进去的那张子星图"。
   */
  private zoomAround(centerX: number, centerY: number, nextScale: number) {
    const next = computeCameraZoomAround({
      scale: this.cameraScale,
      offsetX: this.cameraOffsetX,
      offsetY: this.cameraOffsetY
    }, centerX, centerY, nextScale)
    this.applyCamera(next.scale, next.offsetX, next.offsetY)
  }

  /** 放大一级（工具栏 +）：以可视画布中心为锚点，乘法步进（#821） */
  zoomIn() {
    this.zoomAround(this.canvasWidth / 2, this.canvasHeight / 2,
      this.cameraScale * ZOOM_FACTOR)
  }

  /** 缩小一级（工具栏 −）：乘法步进，连续缩放，只有数值上下溢时才规范化 */
  zoomOut() {
    this.zoomAround(this.canvasWidth / 2, this.canvasHeight / 2,
      this.cameraScale / ZOOM_FACTOR)
  }

  private libraryScopeJson(projectId: string): string {
    return projectId.length > 0
      ? JSON.stringify({ kind: 'project', projectId: projectId })
      : ''
  }

  /** 从库中插入引用：只新增当前画布实例，共享本体仍由 Core 管理。 */
  private async insertLibraryAsset(target: StarMapAssetRef, title: string): Promise<void> {
    if (this.starmapId.length === 0) {
      return
    }
    const position: StarMapPoint = {
      x: this.cameraWidthCenter(),
      y: this.cameraHeightCenter()
    }
    const result = target.kind === 'starMap'
      ? await this.bridge.addStarMapReference(this.starmapId, target.assetId, position)
      : await this.bridge.addStarMapNodeReference(this.starmapId, target.assetId, position)
    if (result.success) {
      if (target.kind === 'starMap') {
        const titles = new Map<string, string>(this.embedTargetTitles)
        titles.set(target.assetId, title)
        this.embedTargetTitles = titles
      }
      await this.loadStarMap()
      this.libraryDrawerOpen = false
    } else {
      this.errorMessage = result.userMessage ?? '插入素材失败'
    }
  }

  /** 单击库条目：星图进入原画布；节点定位当前画布中的引用或首个引用位置。 */
  private async openLibraryAsset(target: StarMapAssetRef, title: string): Promise<void> {
    if (target.kind === 'starMap') {
      await this.openLibraryStarmap(target.assetId)
      return
    }
    const result = await this.bridge.listStarMapAssetReferences(JSON.stringify(target))
    if (!result.success || result.data === undefined || result.data.length === 0) {
      this.errorMessage = result.userMessage ?? `“${title}”暂无引用`
      return
    }
    const current = result.data.find((ref: StarMapAssetReference): boolean =>
      ref.starmapId === this.starmapId)
    await this.openLibraryReference(current ?? result.data[0])
  }

  private async openLibraryStarmap(starmapId: string): Promise<void> {
    if (starmapId.length === 0) {
      return
    }
    this.saveRouteCamera(this.activePath)
    this.rootStarmapId = starmapId
    this.starmapId = starmapId
    this.activePath = []
    this.activeStarmapIds = [starmapId]
    this.focusScenePath = 'root'
    this.selectionState.clear()
    this.graph = null
    await this.loadStarMap()
    this.libraryDrawerOpen = false
  }

  private async openLibraryReference(reference: StarMapAssetReference): Promise<void> {
    if (reference.starmapId !== this.starmapId) {
      await this.openLibraryStarmap(reference.starmapId)
    }
    this.searchFocusKind = 'node'
    this.searchFocusId = reference.instanceId
    this.searchFocusHandled = false
    this.scheduleSearchFocus()
    this.libraryDrawerOpen = false
  }

  private cameraWidthCenter(): number {
    return (this.canvasWidth / 2 - this.cameraOffsetX) / this.cameraScale
  }

  private cameraHeightCenter(): number {
    return (this.canvasHeight / 2 - this.cameraOffsetY) / this.cameraScale
  }

  @Builder
  LibraryColumn() {
    Column() {
      StarMapLibraryPanel({
        scopeJson: '{"kind":"global"}',
        scopeLabel: '全局素材库',
        otherScopeJson: this.libraryScopeJson(this.annotationProjectId),
        canInsert: this.starmapId.length > 0,
        onInsert: (target: StarMapAssetRef, title: string): void => {
          this.insertLibraryAsset(target, title)
        },
        onOpen: (target: StarMapAssetRef, title: string): void => {
          this.openLibraryAsset(target, title)
        },
        onReferenceJump: (reference: StarMapAssetReference): void => {
          this.openLibraryReference(reference)
        }
      })
        .layoutWeight(1)

      Divider().color($r('sys.color.comp_divider'))

      StarMapLibraryPanel({
        scopeJson: this.libraryScopeJson(this.annotationProjectId),
        scopeLabel: '当前作品素材库',
        otherScopeJson: '{"kind":"global"}',
        canInsert: this.starmapId.length > 0,
        onInsert: (target: StarMapAssetRef, title: string): void => {
          this.insertLibraryAsset(target, title)
        },
        onOpen: (target: StarMapAssetRef, title: string): void => {
          this.openLibraryAsset(target, title)
        },
        onReferenceJump: (reference: StarMapAssetReference): void => {
          this.openLibraryReference(reference)
        }
      })
        .layoutWeight(1)
    }
    .width(WIDE_LEFT_PANE_WIDTH_VP)
    .height('100%')
    .backgroundColor($r('sys.color.background_secondary'))
    .border({ width: { right: 1 }, color: $r('sys.color.comp_divider') })
  }

  @Builder
  StarMapContent() {
    if (this.isWideLayout()) {
      Column() {
        WideTopActions({
          actionSlots: this.headerActions,
          safeTopVp: this.adaptiveState.safeTopVp,
          showBackButton: true,
          leadingTitle: this.rootStarmapTitle,
          onBack: (): void => { this.handleBack() }
        })

        Row() {
          this.LibraryColumn()
          this.StarMapCanvas()

          if (this.starMapToolPanelOpen) {
            Column() {
              this.StarMapToolPanel()
            }
            .width(320)
            .height('100%')
          }

          WideStarMapToolRail({
            selectedToolKey: this.selectedStarMapTool,
            panelVisible: this.starMapToolPanelOpen,
            onSelectTool: (key: string): void => {
              this.selectStarMapTool(key)
            },
            onTogglePanel: (): void => {
              this.toggleStarMapToolPanel()
            }
          })
          .width(WIDE_TOOL_RAIL_WIDTH_VP)
          .height('100%')
        }
        .width('100%')
        .layoutWeight(1)
      }
      .width('100%')
      .height('100%')
    } else {
      this.StarMapCanvas()
    }
  }

  @State retainedProbe: StarMapRetainedProbeData | null = null

  private retainedReadOnlyScene(rects: PlatformNodeRect[], routed: PlatformEdgeRender[],
    embedIds: Set<string>, bounds: ContentBounds, graph: StarMapGraph): RetainedScene {
    // 连线可能绕出节点外接框，原生层要包含整条路径，不能按卡片边界截断。
    let minX: number = bounds.minX - 8
    let minY: number = bounds.minY - 8
    let maxX: number = bounds.minX + bounds.width + 8
    let maxY: number = bounds.minY + bounds.height + 8
    for (const edge of routed) {
      for (const pt of edge.points) {
        minX = Math.min(minX, pt.x - 8)
        minY = Math.min(minY, pt.y - 8)
        maxX = Math.max(maxX, pt.x + 8)
        maxY = Math.max(maxY, pt.y + 8)
      }
      if (edge.label !== null && edge.label.length > 0) {
        minX = Math.min(minX, edge.labelPoint.x - 75)
        maxX = Math.max(maxX, edge.labelPoint.x + 75)
        minY = Math.min(minY, edge.labelPoint.y - 12)
        maxY = Math.max(maxY, edge.labelPoint.y + 12)
      }
    }
    const nodes: Map<string, StarMapNode> = new Map<string, StarMapNode>()
    for (const node of graph.nodes) nodes.set(node.id, node)
    const titles: Map<string, string> = new Map<string, string>()
    for (const embed of graph.embeds) titles.set(embed.instanceId,
      embed.label ?? this.embedTargetTitles.get(embed.targetStarmapId) ?? '')
    const cards: RetainedCard[] = rects.map((rect: PlatformNodeRect): RetainedCard => {
      const node: StarMapNode | undefined = nodes.get(rect.nodeId)
      const body: string = node !== undefined && (node.content.type === 'inline' || node.content.type === 'empty')
        ? node.content.body ?? '' : ''
      return { id: rect.nodeId, x: rect.x - minX, y: rect.y - minY, width: rect.width,
        height: rect.height, circular: embedIds.has(rect.nodeId),
        title: nodeCardPreviewText(node?.title ?? titles.get(rect.nodeId) ?? ''), body: nodeCardPreviewText(body) }
    })
    const edges: RetainedEdge[] = []
    const labels: RetainedLabel[] = []
    for (const edge of routed) {
      edges.push({ points: edge.points.map((point: StarMapPoint): RetainedPoint =>
        ({ x: point.x - minX, y: point.y - minY })),
        dashed: edge.kind === 'DependsOn' || edge.kind === 'ConflictsWith' })
      const value: string | null | undefined = edge.label ?? graph.edges.find((candidate) => candidate.id === edge.edgeId)?.label
      if (value !== undefined && value !== null && value.length > 0) {
        labels.push({ value: nodeCardPreviewText(value),
          at: { x: edge.labelPoint.x - minX, y: edge.labelPoint.y - minY } })
      }
    }
    return { mapId: graph.starmapId, originX: minX, originY: minY, width: maxX - minX, height: maxY - minY,
      cards: cards, edges: edges, labels: labels, previews: [] }
  }

  private retainedChildGeometry(graph: StarMapGraph, mapId: string): RetainedScene | null {
    const ui: UIContext = this.getUIContext()
    const nodes: PlatformNodeRect[] = buildFreeformLayout(graph.nodes, starMapCardTextMeasure(ui))
      .map((node: PlatformLayoutNode): PlatformNodeRect => deriveNodeRectFromLayoutNode(node))
    const embeds: PlatformNodeRect[] = buildEmbedLayoutNodes(graph.embeds)
      .map((node: PlatformLayoutNode): PlatformNodeRect => deriveNodeRectFromLayoutNode(node))
    const rects: PlatformNodeRect[] = nodes.concat(embeds)
    const bounds: ContentBounds | null = computeContentBounds(rects)
    if (bounds === null) return null
    const ids: Set<string> = new Set<string>(graph.embeds.map((item): string => item.instanceId))
    const anchors: StarMapEdgeRoutingAnchor[] = nodes.map((rect: PlatformNodeRect) => routingAnchor(rect, false))
    for (const rect of embeds) anchors.push(routingAnchor(rect, true))
    const edges: StarMapEdgeRoutingEdge[] = []
    for (const edge of graph.edges) {
      const input: StarMapEdgeRoutingEdge | null = routingEdge(edge, mapId, starMapEdgeLabelMeasure(ui, edge.label))
      if (input !== null) edges.push(input)
    }
    const response = this.bridge.routeStarMapEdges({ anchors: anchors, edges: edges })
    const routed: PlatformEdgeRender[] = response.success && response.data !== undefined
      ? buildEdgeRenders(response.data, edges, graph.edges) : []
    return this.retainedReadOnlyScene(rects, routed, ids, bounds, graph)
  }

  private async openRetainedProbe(): Promise<void> {
    const graph: StarMapGraph | null = this.graph
    if (graph === null) return
    const parent: StarMapSceneNode | null = this.sceneRegistry.find(this.activePath)
    const firstJune = graph.embeds.find((item) => item.label === '六月')
    if (parent === null || firstJune === undefined) {
      this.showSearchFocusToast('对照入口只读取六月子星图')
      return
    }
    const child: StarMapSceneNode | null = this.sceneRegistry.findChildEmbed(this.activePath, firstJune.instanceId)
    const parentBounds: ContentBounds | null = computeContentBounds(parent.rects)
    if (parentBounds === null || child === null) {
      this.showSearchFocusToast('等六月预览加载完成后再试')
      return
    }
    const childGraph: StarMapGraph | null = await this.readRouteGraph(child.starmapId)
    if (!this.canvasActive || this.graph !== graph || this.activePath.length !== 0 || childGraph === null) return
    const geometry: RetainedScene = this.retainedReadOnlyScene(
      parent.rects, parent.edges, parent.embedInstanceIds, parentBounds, graph)
    const childGeometry: RetainedScene | null = this.retainedChildGeometry(childGraph, child.starmapId)
    if (childGeometry === null) return
    const portal: RetainedCard | undefined = geometry.cards.find((card: RetainedCard): boolean => card.id === firstJune.instanceId)
    if (portal === undefined) return
    for (const embed of graph.embeds) {
      const preview: StarMapSceneNode | null = this.sceneRegistry.findChildEmbed(this.activePath, embed.instanceId)
      if (preview === null) continue
      const bounds: ContentBounds | null = computeContentBounds(preview.rects)
      if (bounds === null) continue
      const overview: RetainedPreview = {
        cardId: embed.instanceId, width: bounds.width, height: bounds.height,
        dots: preview.rects.map((rect: PlatformNodeRect): RetainedPoint =>
          ({ x: rect.x + rect.width / 2 - bounds.minX, y: rect.y + rect.height / 2 - bounds.minY })),
        edges: preview.edges.map((edge: PlatformEdgeRender): RetainedPoint[] =>
          edge.points.map((point: StarMapPoint): RetainedPoint =>
            ({ x: point.x - bounds.minX, y: point.y - bounds.minY })))
      }
      geometry.previews.push(overview)
    }
    this.retainedProbe = { parent: geometry, child: childGeometry, portal: portal }
  }

  private async resolveRetainedChild(mapId: string, cardId: string): Promise<RetainedScene | null> {
    const graph: StarMapGraph | null = await this.readRouteGraph(mapId)
    const embed: StarMapEmbed | undefined = graph?.embeds.find((item: StarMapEmbed): boolean => item.instanceId === cardId)
    if (embed === undefined) return null
    const child: StarMapGraph | null = await this.readRouteGraph(embed.targetStarmapId)
    return child !== null ? this.retainedChildGeometry(child, embed.targetStarmapId) : null
  }

  private async moveRetainedObject(scene: RetainedScene, card: RetainedCard, dx: number, dy: number): Promise<RetainedScene | null> {
    const barrier: StarMapSyncBarrier = StarMapSyncBarrier.getInstance()
    await barrier.beginWrite()
    try {
      const graph: StarMapGraph | null = await this.readRouteGraph(scene.mapId)
      if (graph === null) return null
      if (card.circular) {
        const embed: StarMapEmbed | undefined = graph.embeds.find((item: StarMapEmbed): boolean => item.instanceId === card.id)
        if (embed === undefined) return null
        const position: StarMapPoint = { x: embed.position.x + dx, y: embed.position.y + dy }
        const result = await this.bridge.updateStarMapEmbed(scene.mapId, card.id, position)
        if (!result.success) {
          this.showSearchFocusToast(result.userMessage ?? '子星图移动失败')
          return null
        }
      } else {
        const node: StarMapNode | undefined = graph.nodes.find((item: StarMapNode): boolean => item.id === card.id)
        if (node === undefined) return null
        const position: StarMapPoint = { x: node.position.x + dx, y: node.position.y + dy }
        const result = await this.bridge.moveStarMapNode(scene.mapId, card.id, position, node.updatedAt)
        if (!result.success) {
          this.showSearchFocusToast(result.userMessage ?? '节点移动失败')
          return null
        }
      }
      return await this.refreshRetainedGeometry(scene)
    } finally {
      barrier.endWrite()
    }
  }

  private async refreshRetainedGeometry(previous: RetainedScene): Promise<RetainedScene | null> {
    const graph: StarMapGraph | null = await this.readRouteGraph(previous.mapId)
    if (graph === null) return null
    const next: RetainedScene | null = this.retainedChildGeometry(graph, previous.mapId)
    if (next !== null) next.previews = previous.previews
    return next
  }

  private async editRetainedNode(scene: RetainedScene, card: RetainedCard): Promise<RetainedScene | null> {
    const graph: StarMapGraph | null = await this.readRouteGraph(scene.mapId)
    const node: StarMapNode | undefined = graph?.nodes.find((item: StarMapNode): boolean => item.id === card.id)
    if (!this.canvasActive || this.retainedProbe === null || node === undefined) return null
    const editable: boolean = node.content.type === 'inline' || node.content.type === 'empty'
    return new Promise<RetainedScene | null>((resolve) => {
      const ui: UIContext = this.getUIContext()
      let saved: RetainedScene | null = null
      const dialog: ComponentContent<StarMapNodeEditDialogArgs> = createStarMapNodeEditDialogContent(ui, {
        initialTitle: node.title, initialBody: editable ? node.content.body ?? '' : '', showBody: editable,
        onSave: async (title: string, body: string): Promise<string | null> => {
          if (title.trim().length === 0) return '名称不能为空'
          const patch: StarMapNodeUpdatePatch | null = makeStarMapNodeEditPatch(node, title, body, editable)
          if (patch === null) return null
          const barrier: StarMapSyncBarrier = StarMapSyncBarrier.getInstance()
          await barrier.beginWrite()
          try {
            const result = await this.bridge.updateStarMapNodeDefinition(scene.mapId, node.id, patch)
            if (!result.success) return result.userMessage ?? '节点保存失败'
            saved = await this.refreshRetainedGeometry(scene)
            return null
          } finally {
            barrier.endWrite()
          }
        },
        onCancel: (): void => { void ui.getPromptAction().closeCustomDialog(dialog) }
      })
      void ui.getPromptAction().openCustomDialog(dialog, {
        alignment: DialogAlignment.Center, autoCancel: false, maskColor: '#80000000',
        onDidDisappear: (): void => { resolve(saved) }
      }).catch((): void => { resolve(null) })
    })
  }

  @Builder
  StarMapCanvas() {
    if (this.retainedProbe !== null) {
      Column() {
        StarMapRetainedProbe({
          data: this.retainedProbe,
          colors: this.themeConfig.colors,
          onResolveChild: (mapId: string, cardId: string): Promise<RetainedScene | null> =>
            this.resolveRetainedChild(mapId, cardId),
          onMove: (scene: RetainedScene, card: RetainedCard, dx: number, dy: number): Promise<RetainedScene | null> =>
            this.moveRetainedObject(scene, card, dx, dy),
          onEdit: (scene: RetainedScene, card: RetainedCard): Promise<RetainedScene | null> =>
            this.editRetainedNode(scene, card),
          onClose: (): void => {
            this.retainedProbe = null
            void this.loadStarMap()
          }
        })
      }
      .width('100%')
      .layoutWeight(1)
    } else {
      this.StandardStarMapCanvas()
    }
  }

  @Builder
  StandardStarMapCanvas() {
    Stack() {
      if (this.routeArtworkPlaying && this.routeArtworkEntering && this.routeFrame !== undefined) {
        Image(this.routeFrame)
          .width('100%').height('100%').objectFit(ImageFit.Fill)
          .hitTestBehavior(HitTestMode.None)
      }
      Stack() {
        Stack() {
          StarMapScene({
            rootStarmapId: this.rootStarmapId,
            // 当前活动画布的完整 route；根画布为空数组。
            scenePath: this.activePath,
            starmapId: this.starmapId,
            projectId: this.annotationProjectId,
            graph: $graph,
            embedTargetTitles: this.embedTargetTitles,
            // 全局相机：根 Scene 是相机本体（#818）
            cameraViewport: {
              zoomScale: this.cameraScale, offsetX: this.cameraOffsetX, offsetY: this.cameraOffsetY
            },
            readRootCameraOffset: (): StarMapPoint => ({
              x: this.cameraOffsetX, y: this.cameraOffsetY
            }),
            onCameraChanged: (scale: number, offsetX: number, offsetY: number) => {
              this.applyCamera(scale, offsetX, offsetY)
            },
            // 任意一层空白处的单指拖动都汇回根相机（#818 复审：子星图不是独立窗口）
            onCameraPanTo: (offsetX: number, offsetY: number) => {
              this.panCameraTo(offsetX, offsetY)
            },
            // 活动画布既画本层真实内容，也把直接子图投影进入口圆壳。
            // ancestorStarmapIds 只控制循环投影最多展开一层，不参与 route 合法性判断。
            sceneDepth: 0,
            ancestorStarmapIds: this.activeStarmapIds,
            allowCycleProjection: true,
            onEnterEmbed: (path: StarMapPathSegment[]): void => {
              this.enterEmbedRoute(path)
            },
            pinchEpoch: this.pinchEpoch,
            // Issue #982：根 Scene 完成几何重算后通知页面把搜索目标解析成相机/选中。
            onSceneGeometryReady: () => {
              this.scheduleSearchFocus()
              this.consumePendingZoomTraversal()
              this.scheduleEmbedTargetTitles()
              if (!this.backlinkOverview && this.backlinks.length > 0) this.backlinkAnchorEpoch++
            },
            bridge: this.bridge,
            themeConfig: this.themeConfig,


            gestureTracker: this.gestureTracker,
            // 全树共用的选中状态和 Scene 注册表：从根一路传到每个子 Scene（#816）
            selectionState: this.selectionState,
            sceneRegistry: this.sceneRegistry,
            onCreateNode: (_path: StarMapPathSegment[], _starmapId: string, _title: string, _pos: StarMapPoint) => {},
            onCreateEmbed: (_path: StarMapPathSegment[], _starmapId: string, _title: string, _pos: StarMapPoint) => {},
            onCreateEdge: (_path: StarMapPathSegment[], _starmapId: string, _from: string, _to: string) => {},
            onMoveNode: (_path: StarMapPathSegment[], _starmapId: string, _nodeId: string, _pos: StarMapPoint) => {},
            onMoveEmbed: (_path: StarMapPathSegment[], _starmapId: string, _embedId: string, _pos: StarMapPoint) => {},
          })
        }
        .width('100%')
        .height('100%')
        .scale({
          x: this.routeArtworkEntering ? this.portalFrame.scale : 1,
          y: this.routeArtworkEntering ? this.portalFrame.scale : 1, centerX: '0%', centerY: '0%'
        })
        .translate({
          x: this.routeArtworkEntering ? this.portalFrame.offsetX : 0,
          y: this.routeArtworkEntering ? this.portalFrame.offsetY : 0
        })
      }
      .width('100%').height('100%')
      .backgroundColor($r('sys.color.background_secondary'))
      .id(ROUTE_ARTWORK_ID)
      .clipShape(this.incomingRouteClip())
      .enabled(!this.routeArtworkPlaying)
      if (this.routeArtworkPlaying && !this.routeArtworkEntering && this.routeFrame !== undefined) {
        Stack() {
          Image(this.routeFrame)
            .width('100%').height('100%').objectFit(ImageFit.Fill)
            .scale({ x: this.portalFrame.scale, y: this.portalFrame.scale, centerX: '0%', centerY: '0%' })
            .translate({ x: this.portalFrame.offsetX, y: this.portalFrame.offsetY })
        }
        .width('100%').height('100%')
        .backgroundColor($r('sys.color.background_secondary'))
        .clipShape(this.routeCircle())
        .hitTestBehavior(HitTestMode.None)
      }
      if (this.routeArtworkPlaying) {
        Circle({ width: this.portalFrame.diameter, height: this.portalFrame.diameter })
          .fill(Color.Transparent)
          .stroke(this.themeConfig.colors.outlineVariant)
          .strokeWidth(2)
          .position({ x: this.portalFrame.x - this.portalFrame.diameter / 2,
            y: this.portalFrame.y - this.portalFrame.diameter / 2 })
          .hitTestBehavior(HitTestMode.None)
      }

      if (this.activePath.length > 0) {
        Button('返回上层')
          .fontSize(13)
          .height(36)
          .padding({ left: 14, right: 14 })
          .backgroundColor(this.themeConfig.colors.surfaceContainerHigh)
          .fontColor(this.themeConfig.colors.onSurface)
          .onClick(() => {
            void this.exitActiveCanvas()
          })
          .position({ x: 12, y: 12 })
      }

      if (!this.isWideLayout()) {
        Button(this.libraryDrawerOpen ? '收起素材库' : '素材库')
          .fontSize(13)
          .height(36)
          .padding({ left: 12, right: 12 })
          .backgroundColor(this.themeConfig.colors.surfaceContainerHigh)
          .fontColor(this.themeConfig.colors.onSurface)
          .position({ x: 12, y: this.activePath.length > 0 ? 56 : 12 })
          .onClick(() => {
            this.libraryDrawerOpen = !this.libraryDrawerOpen
          })

        if (this.libraryDrawerOpen) {
          this.LibraryColumn()
        }
      }

      if (!this.isWideLayout() && this.annotationProjectId.length > 0 &&
          this.selectionState.hasSelection() &&
          (this.selectionState.selectedKind === 'node' || this.selectionState.selectedKind === 'embed')) {
        Column({ space: 8 }) {
          Button(this.compactAnnotationPanelOpen ? '收起标注' : '标注选中项')
            .onClick(() => {
              this.compactAnnotationPanelOpen = !this.compactAnnotationPanelOpen
            })
          if (this.compactAnnotationPanelOpen) {
            AnnotationPanel({
              projectId: this.annotationProjectId,
              target: this.selectedStarMapAnnotationTarget()
            })
              .width(340)
          }
        }
        .align(Alignment.TopStart)
        .padding(12)
      }

      if (!this.isLoading && !this.routeTransitioning && !this.libraryDrawerOpen &&
          !this.compactAnnotationPanelOpen && !this.starMapProofVisible && this.backlinks.length > 0) {
        StarMapBacklinkOverlay({
          rows: this.backlinks,
          overview: this.backlinkOverview,
          anchor: this.backlinkAnchor(this.cameraScale, this.cameraOffsetX, this.cameraOffsetY, this.backlinkAnchorEpoch),
          viewportWidth: this.canvasWidth,
          viewportHeight: this.canvasHeight,
          overviewTop: this.isWideLayout() ? (this.activePath.length > 0 ? 56 : 10) :
            (this.activePath.length > 0 ? 104 : 56),
          accent: this.themeConfig.colors.primary,
          surface: this.themeConfig.colors.surfaceContainerHigh,
          foreground: this.themeConfig.colors.onSurface,
          onOpen: (source: AnnotationObjectRefDto): void => { void this.openBacklink(source) }
        })
        if (this.backlinkNamedEntry !== null) {
          Column() {
            AnnotationPanel({ projectId: this.backlinkNamedEntry.projectId, target: this.backlinkNamedEntry })
              .layoutWeight(1)
            Button('关闭').onClick(() => { this.backlinkNamedEntry = null })
          }
          .width('90%').height('75%').constraintSize({ maxWidth: 480 })
          .padding(12).align(Alignment.Center)
          .backgroundColor(this.themeConfig.colors.surfaceContainerHigh)
        }
      }

      // 缩放控件：独立锚定右下角
      this.ZoomControls()

      // Loading 盖层（#932：复用窄屏统一状态组件）
      if (this.isLoading) {
        Column() {
          CompactPageState({
            kind: CompactPageStateKind.Loading,
            title: getContext(this).resourceManager.getStringSync($r('app.string.loading').id)
          })
        }
        .backgroundColor($r('sys.color.background_secondary'))
        .width('100%')
        .height('100%')
      }

      // Error 盖层（#932：复用窄屏统一状态组件）
      if (this.errorMessage) {
        Column() {
          CompactPageState({
            kind: CompactPageStateKind.Error,
            title: this.errorMessage,
            onRetry: () => {
              this.loadStarMap()
            }
          })
        }
        .backgroundColor($r('sys.color.background_secondary'))
        .width('100%')
        .height('100%')
      }

      if (this.activePath.length === 0) {
        Button('绘制对照').height(32).fontSize(12)
          .position({ x: 120, y: 12 })
          .onClick(() => { void this.openRetainedProbe() })
      }

      // Issue #1036：星图创作记录入口（只读回放 Core 历史帧）。
      Button('创作记录')
        .fontSize(12)
        .height(32)
        .position({ x: 12, y: 12 })
        .onClick(() => {
          this.starMapProofVisible = true
        })

      if (this.starMapProofVisible) {
        Column() {
          StarMapProofReplayPanel({
            bridge: this.bridge,
            starmapId: this.starmapId,
            onClose: (): void => {
              this.starMapProofVisible = false
            }
          })
        }
        .width('100%')
        .height('100%')
        .justifyContent(FlexAlign.Center)
        .alignItems(HorizontalAlign.Center)
        .backgroundColor('#66000000')
      }
    }
    .alignContent(Alignment.BottomEnd)
    .priorityGesture(
      PinchGesture({ fingers: 2, distance: 1 })
        .onActionStart((event: GestureEvent): void => this.startCanvasPinch(event))
        .onActionUpdate((event: GestureEvent): void => this.updateCanvasPinch(event))
        .onActionEnd((): void => this.endCanvasPinch())
        .onActionCancel((): void => this.endCanvasPinch())
    )
    .clip(true)
    .layoutWeight(1)
    .width('100%')
    .backgroundColor($r('sys.color.background_secondary'))
    .onAreaChange((_oldArea: Area, newArea: Area) => {
      this.canvasWidth = Number(newArea.width)
      this.canvasHeight = Number(newArea.height)
      // Issue #982：视口尺寸是相机居中的必要条件；图可能先于尺寸加载完成。
      this.scheduleSearchFocus()
      // 视口变了（分屏 / 折叠屏展开 / 横竖屏）：**只**更新视口尺寸。
      // 相机不动、focusScenePath 不动、不重新 fit 根图 —— 用户不会因为
      // 转个屏就被拽回根层看全局，那等于把正在写的内容从眼前搬走。
      //
      // 这里也**不能**顺手重算视觉焦点（#820 复核）：视口尺寸变化不改变任何
      // 画布内容或渲染档位。焦点是"用户在盯哪个子星图"，折叠屏展开一下、
      // 分屏拖宽一点就换焦点是没有理由的。
      // 焦点只在相机平移 / 缩放 / 捏合结束时才重算。
    })
  }

  @Builder
  StarMapToolPanel() {
    Column() {
      Row() {
        Text(this.selectedStarMapTool === 'tags' ? '标签' : 'AI')
          .fontSize(15)
          .fontWeight(FontWeight.Medium)
          .fontColor($r('sys.color.font_primary'))
        Blank()
        Button({ type: ButtonType.Normal, stateEffect: true }) {
          Text('›')
            .fontSize(16)
            .fontColor($r('sys.color.icon_secondary'))
        }
        .width(28)
        .height(28)
        .borderRadius(DesignTokens.radiusPill)
        .backgroundColor($r('sys.color.comp_background_gray'))
        .onClick(() => this.toggleStarMapToolPanel())
      }
      .width('100%')
      .height(52)
      .padding({ left: 14, right: 12 })
      .alignItems(VerticalAlign.Center)

      if (this.selectedStarMapTool === 'tags') {
        if (this.annotationProjectId.length > 0) {
          AnnotationPanel({
            projectId: this.annotationProjectId,
            target: this.selectedStarMapAnnotationTarget()
          })
            .width('100%')
            .layoutWeight(1)
        } else {
          Text('作品标签暂不可用')
            .fontSize(12)
            .fontColor($r('sys.color.font_secondary'))
            .padding(16)
        }
      } else {
        Column({ space: 8 }) {
          Text('AI 尚未启用')
            .fontSize(13)
            .fontWeight(FontWeight.Medium)
            .fontColor($r('sys.color.font_primary'))
          Text('当前版本没有可用的 AI 会话能力。')
            .fontSize(11)
            .fontColor($r('sys.color.font_tertiary'))
            .lineHeight(18)
        }
        .width('100%')
        .layoutWeight(1)
        .padding(16)
        .alignItems(HorizontalAlign.Start)
      }
    }
    .width('100%')
    .height('100%')
    .backgroundColor($r('sys.color.background_secondary'))
    .border({ width: { left: 1 }, color: $r('sys.color.comp_divider') })
  }

  @Builder
  ZoomControls() {
    Row({ space: 8 }) {
      Button({ type: ButtonType.Circle, stateEffect: true }) {
        SymbolGlyph($r('sys.symbol.minus'))
          .fontSize(20)
      }
      .width(40)
      .height(40)
      .onClick(() => this.zoomOut())

      Button({ type: ButtonType.Circle, stateEffect: true }) {
        SymbolGlyph($r('sys.symbol.plus'))
          .fontSize(20)
      }
      .width(40)
      .height(40)
      .onClick(() => this.zoomIn())
    }
    .margin({ right: 16, bottom: 32 })
  }

  private handleBack(): boolean {
    if (this.starMapProofVisible) {
      this.starMapProofVisible = false
    } else if (this.activePath.length > 0) {
      void this.exitActiveCanvas()
    } else {
      this.navPathStack.pop()
    }
    return true
  }

  build() {
    if (this.useHdsNav) {
      HdsAppDestinationApi23({
        title: this.rootStarmapTitle,
        screenRole: ScreenRole.StarMapDetail,
        screenTabIndex: this.screenTabIndex,
        isRoot: false,
        showTitleBar: !this.isWideLayout(),
        onBack: () => this.handleBack(),
        onShown: () => { void this.refreshBacklinks() }
      }) {
        this.StarMapContent()
      }
    } else {
      NavDestination() {
        this.StarMapContent()
      }
      .hideTitleBar(this.isWideLayout())
      .hideBackButton(false)
      .onBackPressed(() => this.handleBack())
      .title(this.rootStarmapTitle)
      .menus(buildNavMenuItems(this.headerActions))
      .onShown(() => {
        NavigationChromeStore.getInstance().reportScreenRole(ScreenRole.StarMapDetail, this.screenTabIndex)
        void this.refreshBacklinks()
      })
    }
  }
}
