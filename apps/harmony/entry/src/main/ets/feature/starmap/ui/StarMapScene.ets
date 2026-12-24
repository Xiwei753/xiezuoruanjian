import { RetainedCard, RetainedEdge, RetainedLabel, RetainedPoint, StarMapRetainedController } from './StarMapRetainedSurface'
import { starMapCardTextMeasure, starMapEdgeLabelMeasure } from './StarMapCanvasMetrics'
// ─── StarMapScene.ets ───
// 星图活动画布组件：负责当前 route 对应星图的完整显示和交互。
// 由 StarMapScreen 直接挂载一份；完整 route 变化时复用本实例并切换到新星图。
//
// 关键约束：
// 1. 所有 gestureTracker.begin* 调用传入 this.scenePath 作为 ownerScenePath
// 2. 所有 bridge mutation 调用使用 this.starmapId（当前画布对应的 starmapId）
// 3. Embed 的 title/border 区域负责选中入口；innerContent 区域追加路径段并切换活动画布
// 4. 不递归实例化子 Scene：每次只显示完整 route 终点的那一张画布
// 5. 菜单和对话框都不属于 Scene 的 Stack：菜单用 ArkUI 程序化 bindMenu（由系统定位、自动避让屏幕边缘），
//    对话框用 openCustomDialog 挂到窗口层级。否则菜单会被圆形 Embed 的 clip(true) 裁掉（Issue #813）。
// 6. bindMenu 按"被绑定组件"定位，所以菜单不能直接挂在全屏背景层或节点本体上：
//    Scene 栈里只放 1vp×1vp 的透明锚点，锚点位置在长按时记成手指的屏幕坐标，
//    这样菜单既贴着手指出现，又不会被父级 clip 裁掉（Issue #813 复审）。
// 7. 菜单必须接 onDisappear 把显示标记写回状态：程序化 bindMenu 的 isShow 不会自动双向同步，
//    不写回的话第二次长按同一对象会因为状态没变化而弹不出来（Issue #813 复审）。
// 8. Embed 的 title / 圆环由外层 Stack 的 onTouchIntercept 动态分流，不再用三根矩形窄条：
//    矩形条被 clip(true) 裁出来的只是圆内几段直线，斜着点边框会漏到内部入口点击层（Issue #813 复审）。
// 9. 圆形子视图必须同时声明圆形热区（responseRegion）并用 HitTestMode.Block 独占 title / 圆环：
//    组件默认热区是整个矩形，borderRadius + clip 只裁视觉不裁热区；内部真实子 Scene 自己接手势，
//    title / 圆环由外壳手势选中，双击作为进入入口的备用操作（Issue #813 复审）。
// 10. 预览和正式边共用 Rust 路由；吸附后在 Core 选定的宿主层暂时路由整组关系。
// 11. 双指缩放用真正的**高优先级 PinchGesture**（`priorityGesture`），只挂在根 Scene 的
//     最外层 Stack 上；child Scene 一律不挂（#818 复审，真机症状）。
//     之前是根 Stack 上的裸 `onTouch` 自己数手指模拟双指，这在真机上抢不到手势：
//     第一根手指落下时节点/Embed/空白各自的 Tap/Pan/LongPress 识别器就已经在竞争，
//     第二根手指落下时单指那边早就赢了（甚至已经把对象选中了）。
//     `gestureTracker.beginPinch()` 只改我们自己的状态，改不了 ArkUI 识别器的优先级，
//     所以必须换成真正声明优先级的 PinchGesture，用 `event.scale` / `event.pinchCenterX/Y`。
// 12. 双指只有一台**全局相机**（#818）：当前活动画布整体缩放，缩放目标不由
//     "两指中心落在哪个对象/入口"决定。旧方向"两指中心递归命中 → 找 ownerScenePath"已作废。
// 13. 活动画布有自己的全局相机；入口内的真实子图投影使用 local fit × 父相机累计比例，
//     不是第二台用户相机。投影与活动画布共用 authored 几何和同一套坐标变换。
//     相机比例只做显示变换，不乘进布局尺寸；极端值统一做有限收口。
// 14. 选中态全树只有一份（StarMapSelectionState），身份是 scenePath + kind + itemId。
//     每层各存一份 selectedNodeId 的话，父子两层会同时亮，且分不清选中的是哪一层的哪个东西。
// 15. 选中、connect 松手、菜单归属全部走 geometry 的递归命中一个入口，
//     不再各写一份"点在不在这一层"的判断；双指缩放不走它（#818：相机只有一台）。
// 16. 双指 > 所有单指（#818 复审）：Pinch 一旦认领，`beginPinch()` 会原子接管整个手势状态，
//     并收掉单指留下的业务现场（panActive / 菜单 / 创建菜单 / 连线预览线）；
//     所有单指回调入口统一先 `if (this.gestureTracker.isPinching()) return`，
//     否则晚到的单指回调会重新选中对象、弹菜单或起连线。
// 17. 活动画布就是正常全屏画布，空白处单指拖动直接改全局相机。
//     回传的是**目标值**不是增量：PanGesture 的 event.offsetX/Y 是相对手势起点的累计位移，
//     起手时记一份 panBaseCameraOffsetX/Y，更新时算 基准 + 累计值，整份覆盖相机 offset；
//     写成 `camera += event.offsetX` 会把同一手势的每一帧叠加一遍，越拖越远。
// 18. 活动画布里的对象可以自由移动：不再有“父 Embed 圆形安全区”这一层显示限制。
//     移动结果直接进 applyFreeformLayout 并写回 Core，不伪造坐标。
// 19. 新建也走同一套真实画布坐标（#1009）：performCreateNode / performCreateEmbed 直接写
//     Core 的 authored position，不再按父 Embed 圆形安全区裁剪。
// 20. 不再有显示细节档位：当前画布里的每个 Embed 都渲染同一套真实节点卡片、边和入口，
//     缩放只改变视角，不换形状、不换渲染器、不把文字卡片降级成圆点或缩略图。
//     子星图在任何缩放下都还是那颗正圆（DEFAULT_EMBED_DIAMETER，圆角 = 半径），
//     看不清是自然的光学结果，不是切换到另一套显示模型的信号。
// 21. 活动画布按完整 route 切换；同一 starmap 可以在不同路径位置重复出现。
//     入口圆内投影真实子图（含更深入口），但循环再次遇到祖先时只保留一层，
//     绝不把组件树撑成无限递归。身份始终是完整路径 + 入口实例。
// 22. 放大必须走**显示变换**，不许撑大布局：节点 / Embed 的 `.width()/.height()`
//     和 `.fontSize()` 一律保持局部基准尺寸（普通节点用每节点卡片度量（#984），
//     Embed 用固定直径），缩放只通过 `.scale()`（以左上角为锚点）实现。旧写法 `.width(160 * viewportScaleValue())` 在相机放大到几十倍时
//     会让 RenderService 按巨大的组件缓冲去分配。
// 23. 活动画布的盒子尺寸是屏幕画布视口；入口内子 Scene 的盒子是 Embed 局部尺寸，
//     两者都只通过同一 authored 几何 + 显示变换投影。
// 24. 视觉焦点只由 StarMapScreen 参考投影位置更新，用来记录接续状态；
//     它不参与渲染档位、不强制展开/折叠任何入口。当前画布画本层内容、入口及其有限层真实投影。
// 25. 相机比例没有产品上下限：工具栏 +/− 走乘性 ZOOM_FACTOR，双指捏合保持连续比例，
//     只有 Number 真正上溢/下溢时才做数值规范化，用户不应感觉到缩放硬停点。
// 26. 缩放不是布局变化：正常相机缩放不触发任何避让、不推开邻居。
//     同层对象按同一个相机比例等比放大，包括互相重叠也照画。避让 / 找空位只在用户
//     真的创建、移动、缩放了某个对象的 world bounds 时才发生。
// 27. 节点卡片和入口始终读 ./StarMapVisualTokens 与 StarMapLayout 的同一份度量，
//     本文件不另造低倍率视觉规则；#984 的文字卡片就是唯一显示形态。

import hilog from '@ohos.hilog'
import util from '@ohos.util'
import { ComponentContent, UIContext } from '@kit.ArkUI'
import { CreateTitleDialogArgs, createTitleDialogContent } from './CreateTitleDialog'
import { IWriterCoreBridge } from '../../../corebridge/IWriterCoreBridge'
import { StarMapWritingSessionTracker } from './StarMapWritingSessionTracker'
import {
  StarMapGraph, StarMapNode, StarMapEdge, StarMapEmbed,
  StarMapTargetPath, StarMapPoint, StarMapPathSegment,
  StarMapNodeContent, StarMapNodeUpdatePatch,
  StarMapEdgeRoutingInput, StarMapEdgeRoutingAnchor, StarMapEdgeRoutingEdge
} from '../../../corebridge/dto/StarMapDtos'
import { ThemeConfig } from '../../../ui/theme/HarmonyThemeAdapter'
import { DesignTokens } from '../../../ui/theme/DesignTokens'
import {
  COMPACT_DIALOG_CONTENT_PADDING_VP,
  COMPACT_DIALOG_MAX_WIDTH_VP,
  COMPACT_DIALOG_SIDE_INSET_VP,
  COMPACT_TEXT_INPUT_HEIGHT_VP
} from '../../../ui/theme/LayoutTokens'
import {
  PlatformNodeRect, PlatformEdgeRender,
  RecursiveSceneContext, RecursiveSceneSource, RecursiveHit,
  deriveNodeRectFromLayoutNode,
  buildEdgeRenders, routingAnchor, routingEdge, routingEndpointId,
  edgeLabelWorldFactor, buildPreviewEdgeRenders,
  screenToCanvas, canvasToScreen, buildCircleResponseBands,
  buildRecursiveSceneContext, resolveRecursiveHit, convertPointToRoot,
  buildTargetPathForHost, describeScenePath, describeTargetPath,
  embedHitMetricsForScene, describeEmbedInputNodeId, describeSceneInputNodeId,
  extractEmbedInstanceIdFromInputNodeId,
  EMBED_TITLE_HIT_HEIGHT, EMBED_BORDER_HIT_WIDTH, EmbedHitMetrics
} from '../platform/StarMapGeometry'
import {
  PlatformLayoutNode, PlatformPoint,
  buildFreeformLayout, buildEmbedLayoutNodes, applyFreeformLayout,
  DEFAULT_EMBED_DIAMETER,
  measureStarMapNodeCardByContent,
  StarMapNodeCardMetrics, NodeTextHeightMeasure,
  nodeCardPreviewText,

} from '../platform/StarMapLayout'
import { GestureState, StarMapGestureMode, StarMapGestureStateTracker } from '../platform/StarMapGestureState'
import { StarMapSelectionState } from '../platform/StarMapSelectionState'
import { StarMapSyncBarrier } from '../platform/StarMapSyncBarrier'
import {
  StarMapSceneNode, StarMapSceneRegistry, Viewport,
  ContentBounds, computeContentBounds, computeFittedViewport,
  finiteMultiply, finiteAdd, finiteSubtract,
  clampItemToEmbedSafeArea, computeEmbedInnerContentSafeSide, CIRCLE_INNER_SAFE_RATIO
} from '../platform/StarMapViewport'
import {
  logRecursiveHit, logCreateResult,
  logSelectionChanged, logConnectBegin, logConnectEnd
} from '../platform/StarMapDiagnostics'
import {
  STARMAP_EMBED_FIT_PADDING_VP, starmapNodeColor
} from './StarMapVisualTokens'
import { StarMapEmbedScene } from './StarMapEmbedScene'

// ─── 节点编辑对话框（#984）───

/**
 * 节点编辑对话框参数。
 *
 * `body` 是**原样文本**：进入编辑时不做 trim，保存时也原样交回宿主 Scene。
 * `showBody === false` 用于 chapterRef / entityRef：只改名称，
 * 不发送 content，绝不把引用型内容覆盖成 inline。
 */
function buildInlineNodeContent(node: StarMapNode, body: string): StarMapNodeContent {
    return {
      type: 'inline',
      summary: node.content.summary,
      body: body,
      projectId: node.content.projectId,
      volumeId: node.content.volumeId,
      chapterId: node.content.chapterId,
      rangeStart: node.content.rangeStart,
      rangeEnd: node.content.rangeEnd,
      entityType: node.content.entityType,
      entityId: node.content.entityId
    }
  }

export function makeStarMapNodeEditPatch(node: StarMapNode, title: string, body: string,
  editable: boolean): StarMapNodeUpdatePatch | null {
  const cleaned: string = title.trim()
  const titleChanged: boolean = cleaned !== node.title
  const bodyChanged: boolean = editable && body !== (node.content.body ?? '')
  if (!titleChanged && !bodyChanged) return null
  const patch: StarMapNodeUpdatePatch = { expectedDefinitionRevision: node.definitionRevision }
  if (titleChanged) patch.title = cleaned
  if (bodyChanged) patch.content = buildInlineNodeContent(node, body)
  return patch
}

export interface StarMapNodeEditDialogArgs {
  initialTitle: string
  initialBody: string
  showBody: boolean
  /** 返回 null 表示保存成功；返回字符串表示失败原因，对话框保持打开并显示。 */
  onSave: (title: string, body: string) => Promise<string | null>
  onCancel: () => void
}

interface StarMapInteractionLayout {
  routeKey: string
  nodes: StarMapNode[]
  embeds: StarMapEmbed[]
  byId: Map<string, PlatformLayoutNode>
}

/** 节点编辑保存结果：失败时 message 交给对话框展示，草稿不销毁。 */
interface StarMapNodeSaveResult {
  success: boolean
  message: string
}

/** 拖动节点/子图时几何重算的最小间隔，避免每个手势帧都跑整图路由与状态发布。 */
const DRAG_GEOMETRY_INTERVAL_MS: number = 33

/**
 * 节点编辑对话框：挂在窗口层级（openCustomDialog），不会被圆形 Embed 的 clip(true) 裁掉。
 *
 * 名称单行 TextInput；正文多行 TextArea，不设硬行数上限，Enter 由 TextArea 自己插入换行。
 * 这里**不监听 onSubmit / 不自动保存**，中文输入法组合期间不会触发写 Core；
 * 只有用户明确点"保存"才把当前文本交回宿主。
 */
@Component
struct StarMapNodeEditDialog {
  @Prop initialTitle: string = ''
  @Prop initialBody: string = ''
  @Prop showBody: boolean = true
  onSave: (title: string, body: string) => Promise<string | null> =
    (_title: string, _body: string) => Promise.resolve<string | null>(null)
  onCancel: () => void = () => {}
  @State inputTitle: string = ''
  @State inputBody: string = ''
  @State saving: boolean = false
  @State errorMessage: string = ''

  aboutToAppear() {
    this.inputTitle = this.initialTitle
    this.inputBody = this.initialBody
  }

  private async save(): Promise<void> {
    if (this.saving || this.inputTitle.trim().length === 0) {
      return
    }
    this.saving = true
    this.errorMessage = ''
    // 名称允许 trim；正文字段不 trim，原样交给 Core。
    const error: string | null = await this.onSave(this.inputTitle, this.inputBody)
    if (error === null) {
      // 保存成功才关闭窗口；关闭后组件会被销毁，不再写状态。
      this.onCancel()
      return
    }
    this.saving = false
    this.errorMessage = error
  }

  build() {
    Row() {
      Column() {
        Text($r('app.string.edit_node'))
          .fontSize(18)
          .fontWeight(FontWeight.Medium)
          .margin({ bottom: 16 })

        Text($r('app.string.node_name_label'))
          .fontSize(14)
          .fontColor($r('sys.color.font_secondary'))
          .margin({ bottom: 6 })

        TextInput({ text: this.inputTitle, placeholder: $r('app.string.node_name_placeholder') })
          .width('100%')
          .height(COMPACT_TEXT_INPUT_HEIGHT_VP)
          .fontSize(16)
          .borderRadius(DesignTokens.inputFieldRadius)
          .enabled(!this.saving)
          .onChange((value: string) => {
            this.inputTitle = value
            if (this.errorMessage.length > 0) {
              this.errorMessage = ''
            }
          })

        if (this.showBody) {
          Text($r('app.string.node_body_label'))
            .fontSize(14)
            .fontColor($r('sys.color.font_secondary'))
            .margin({ top: 12, bottom: 6 })

          // 多行正文：TextArea 编辑态默认 maxLines=3，会截断较长正文，这里显式放到足够大；
          // Enter 插入换行，不接 onSubmit 保存。文本原样保存在 inputBody，
          // 换行和连续空行不会被对话框改写。
          TextArea({ text: this.inputBody, placeholder: $r('app.string.node_body_placeholder') })
            .width('100%')
            .height(180)
            .fontSize(14)
            .maxLines(9999)
            .borderRadius(DesignTokens.inputFieldRadius)
            .enabled(!this.saving)
            .onChange((value: string) => {
              this.inputBody = value
              if (this.errorMessage.length > 0) {
                this.errorMessage = ''
              }
            })
        }

        if (this.errorMessage.length > 0) {
          Text(this.errorMessage)
            .width('100%')
            .fontSize(12)
            .fontColor($r('sys.color.ohos_id_color_warning'))
            .margin({ top: 8 })
        }

        Row() {
          Button($r('app.string.cancel'))
            .fontSize(14)
            .height(36)
            .enabled(!this.saving)
            .onClick(() => {
              this.onCancel()
            })

          Blank()

          Button(this.saving ? $r('app.string.saving') : $r('app.string.save'))
            .fontSize(14)
            .height(36)
            .enabled(!this.saving && this.inputTitle.trim().length > 0)
            .onClick(() => {
              void this.save()
            })
        }
        .width('100%')
        .margin({ top: 16 })
      }
      .width('100%')
      .constraintSize({ maxWidth: COMPACT_DIALOG_MAX_WIDTH_VP })
      .padding(COMPACT_DIALOG_CONTENT_PADDING_VP)
      .borderRadius(DesignTokens.dialogRadius)
      .backgroundColor($r('sys.color.background_secondary'))
    }
    .width('100%')
    .padding({ left: COMPACT_DIALOG_SIDE_INSET_VP, right: COMPACT_DIALOG_SIDE_INSET_VP })
    .justifyContent(FlexAlign.Center)
  }
}

/** 文件级 @Builder：ComponentContent 的 wrapBuilder 只接受直接函数引用。 */
@Builder
function StarMapNodeEditDialogBuilder(args: StarMapNodeEditDialogArgs) {
  StarMapNodeEditDialog({
    initialTitle: args.initialTitle,
    initialBody: args.initialBody,
    showBody: args.showBody,
    onSave: args.onSave,
    onCancel: args.onCancel
  })
}

/** 构造节点编辑对话框的 ComponentContent（窗口层级打开，见调用点）。 */
export function createStarMapNodeEditDialogContent(
  uiContext: UIContext,
  args: StarMapNodeEditDialogArgs
): ComponentContent<StarMapNodeEditDialogArgs> {
  return new ComponentContent<StarMapNodeEditDialogArgs>(
    uiContext, wrapBuilder(StarMapNodeEditDialogBuilder), args)
}



// ─── Embed 命中区尺寸 ───
// EMBED_TITLE_HIT_HEIGHT / EMBED_BORDER_HIT_WIDTH 直接 import 自 StarMapGeometry，
// 不在本文件再抄一份。命中测试和真实触摸必须用同一份数值：曾经几何用 3vp、
// UI 用 4vp，于是手指按这一圈会判成外层边框，而把线拖到同一点松手却判成子图内部。

// ─── 视口常量 ───

// 子图内容适配到 Embed 圆形可用区时的四边留白不在本地重复定义：
// 统一读 StarMapVisualTokens，当前画布与入口圆壳共用同一份几何真相。

// 缩放锚点不再自己算：改用高优先级 PinchGesture 事件里的 pinchCenterX / pinchCenterY，
// 它是双指中点在根组件坐标系里的位置（#818 复审）。

@Component
export struct StarMapScene {
  // ─── @Prop：从父组件只读传入 ───
  /** 根星图 ID（整个 StarMapScreen 生命周期内不变） */
  @Prop embedTargetTitles: Map<string, string> = new Map()
  @Prop rootStarmapId: string = ''
  /** 当前活动画布的完整入口路径（根画布为空数组） */
  @Prop @Watch('onRouteIdentityChange') scenePath: StarMapPathSegment[] = []
  /** 当前活动画布对应的星图 ID */
  @Prop @Watch('onRouteIdentityChange') starmapId: string = ''
  /**
   * 当前 Scene 的深度。活动画布模型下始终由页面传 0；
   * 保留该字段给独立复用的测试 / 预览调用点，不再参与循环递归展开。
   */
  @Prop sceneDepth: number = 0
  /** 当前 route 已出现的 starmapId（含根，允许重复），只用于循环投影边界。 */
  @Prop ancestorStarmapIds: string[] = []
  /** 是否允许把已出现在祖先链上的目标再投影一层。 */
  @Prop allowCycleProjection: boolean = true
  /** 主题配置 */
  @Prop @Watch('onThemeChanged') themeConfig: ThemeConfig = {
    mode: 'light',
    selectedBuiltinThemeId: '',
    colors: {
      primary: '#000000', onPrimary: '#FFFFFF',
      primaryContainer: '#E0E0E0', onPrimaryContainer: '#1A1C1E',
      secondary: '#51606F', onSecondary: '#FFFFFF',
      secondaryContainer: '#D5E2F0', onSecondaryContainer: '#0D1E2C',
      tertiary: '#695779', onTertiary: '#FFFFFF',
      tertiaryContainer: '#F0DBFF', onTertiaryContainer: '#241533',
      error: '#BA1A1A', onError: '#FFFFFF',
      errorContainer: '#FFDAD6', onErrorContainer: '#410002',
      background: '#FDFCFF', onBackground: '#1A1C1E',
      surface: '#FDFCFF', onSurface: '#1A1C1E',
      surfaceVariant: '#DFE2EB', onSurfaceVariant: '#43474E',
      surfaceContainerLowest: '#FFFFFF', surfaceContainerLow: '#F7F8FA',
      surfaceContainer: '#F1F2F5', surfaceContainerHigh: '#EBEDF0',
      surfaceContainerHighest: '#E6E7EA', surfaceDim: '#DAD9DD',
      surfaceBright: '#FDFCFF',
      outline: '#73777F', outlineVariant: '#C3C7CF',
      inverseSurface: '#2F3033', inverseOnSurface: '#F1F0F4',
      inversePrimary: '#A8C8FF',
      scrim: '#000000',
      textPrimary: '#1A1C1E', textSecondary: '#43474E',
      textHint: '#73777F', success: '#2ECC71',
      divider: '#E0E0E0', overlay: '#80000000'
    },
    fontSize: 14,
    fontFamily: 'HarmonyOS Sans',
    lineHeight: 1.5
  }

  // ─── @Link：与父组件双向绑定 ───
  /** 当前星图的图数据 */
  @Link @Watch('onGraphChange') graph: StarMapGraph | null
  // ─── @Prop：全局视角相机（#818）───
  // 整棵递归星图只有一台相机，状态由 StarMapScreen 持有。
  // 只有活动根 Scene 接收这些响应式值；子 Scene 随父圆壳平移。
  /** 同一次手势的比例和偏移一起更新，连线只绘制一次完整的相机状态。 */
  @Prop @Watch('onTransformChange') cameraViewport: Viewport = { zoomScale: 1, offsetX: 0, offsetY: 0 }
  /** 圆内图形随父组件缩放，命中和穿越在需要投影时才取祖先倍率。 */
  readParentScale: () => number = () => 1

  /**
   * 改全局相机的回调。只有根 Scene 会调，一路传到 StarMapScreen 写回相机。
   * 子 Scene 随父组件缩放，不订阅根相机。
   */
  onCameraChanged: (scale: number, offsetX: number, offsetY: number) => void =
    (_scale: number, _offsetX: number, _offsetY: number) => {}
  /** 手势起手时从页面读当前偏移，不订阅每一帧的平移。 */
  readRootCameraOffset: () => StarMapPoint = (): StarMapPoint => ({ x: 0, y: 0 })

  /**
   * 拖动画布的回调：只改根全局相机（#818 复审）。
   *
   * 子星图不是独立窗口，手指在子星图空白里拖，动的也是整张星图的视角。
   * 所以 child Scene 不写自己的 fitOffset，而是把目标 offset 交给根 Scene。
   *
   * 传的是**目标值**不是增量：PanGesture 的 event.offsetX/Y 是相对手势起点的
   * 累计位移，根 Scene 必须整份覆盖相机 offset，不能拿它再相加。
   */
  onCameraPanTo: (offsetX: number, offsetY: number) => void =
    (_offsetX: number, _offsetY: number) => {}

  /**
   * 请求根侧重算视觉焦点（#820）。
   *
   * 只有根 Scene 会在捏合手势收尾时调它；子 Scene 不调，因为焦点是全树唯一的显示态。
   * 单独留一个回调而不是让 Scene 自己改 focusScenePath：焦点住在 StarMapScreen，
   * Scene 只报告"树变了、相机稳了，该重判一次了"。
   */

  /**
   * Issue #982：根 Scene 完成几何重算后通知页面。
   * 搜索结果定位需要等 nodeRects / localEdgeRenders 真正产出后才能算中心点。
   */
  onSceneGeometryReady: () => void = () => {}

  /**
   * 全树唯一选中态。根 Scene 持有唯一一份，沿组件树传到每个子 Scene。
   * @ObjectLink 而不是 @State：它是共享对象，@State 会在每层各存一份拷贝。
   */
  @ObjectLink selectionState: StarMapSelectionState

  // ─── 普通属性：共享对象和回调 ───
  /** Core bridge（用于 mutation） */
  bridge: IWriterCoreBridge | null = null
  /** 星图所属项目；独立星图为空。用于统计归属，不参与渲染。 */
  @Prop projectId: string = ''
  /**
   * 当前可见库域里显式登记过的素材 ID。画布菜单只据此显示“取消同步”，
   * 普通共享本体（自动归属）不算素材。由 StarMapScreen 统一刷新。
   */
  @Prop registeredNodeAssetIds: string[] = []
  /** 菜单登记素材；由页面统一写 Core 并刷新库快照，Scene 不自己维护库状态。 */
  onRegisterAsset: (kind: string, assetId: string, scopeJson: string) => void =
    (_kind: string, _assetId: string, _scopeJson: string) => {}
  /** 单个节点实例取消同步；由页面调用 Core 后重载画布。 */
  onDetachNode: (starmapId: string, instanceId: string) => void =
    (_starmapId: string, _instanceId: string) => {}
  /** Issue #1036：星图前台计时（第一次真实人工操作才开始）。 */
  private starMapWritingSession: StarMapWritingSessionTracker = new StarMapWritingSessionTracker()
  private starMapWritingHeartbeat: number = -1
  /** 手势状态追踪器（共享） */
  gestureTracker: StarMapGestureStateTracker = new StarMapGestureStateTracker()
  /**
   * 递归 Scene 注册表（共享）。统一手势入口靠它从根往下找 Scene 句柄。
   * 没有注册表（比如单测或脱离 StarMapScreen 复用）时退化成"只有本层"。
   */
  sceneRegistry: StarMapSceneRegistry | null = null
  /**
   * 进入某个 Embed 入口：把完整 route 交给页面，由页面解析并切换当前活动画布。
   * 路径段在这里追加，重复 starmap_id / 自嵌入都不会被本地拒绝。
   */
  onEnterEmbed: (scenePath: StarMapPathSegment[]) => void = (_path) => {}
  /** 新建节点回调 */
  onCreateNode: (scenePath: StarMapPathSegment[], starmapId: string, title: string, position: StarMapPoint) => void = (_path, _id, _title, _pos) => {}
  /** 新建子星图回调 */
  onCreateEmbed: (scenePath: StarMapPathSegment[], starmapId: string, title: string, position: StarMapPoint) => void = (_path, _id, _title, _pos) => {}
  /** 新建边回调 */
  onCreateEdge: (scenePath: StarMapPathSegment[], starmapId: string, fromItemId: string, toItemId: string) => void = (_path, _id, _from, _to) => {}
  /** 移动节点回调 */
  onMoveNode: (scenePath: StarMapPathSegment[], starmapId: string, nodeId: string, position: StarMapPoint) => void = (_path, _id, _nodeId, _pos) => {}
  /** 移动 Embed 回调 */
  onMoveEmbed: (scenePath: StarMapPathSegment[], starmapId: string, embedInstanceId: string, position: StarMapPoint) => void = (_path, _id, _embedId, _pos) => {}

  // ─── @State：场景局部状态 ───
  /**
   * 局部适配比例：由本 Scene 的内容包围盒 + 父 Embed 可用区域算出来。
   * 这是**布局适配**，不是相机：用户改不了它，只有内容或容器尺寸变化会重算。
   * 根 Scene 不用它（根用的是全局相机）。
   */
  @State fitScale: number = 1
  /** 局部适配的居中偏移 X（子 Scene 用） */
  @State fitOffsetX: number = 0
  /** 局部适配的居中偏移 Y（子 Scene 用） */
  @State fitOffsetY: number = 0
  /** 平台层布局节点（普通节点） */
  private platformLayoutNodes: PlatformLayoutNode[] = []
  /** 平台层布局节点（Embed） */
  private embedLayoutNodes: PlatformLayoutNode[] = []
  // 热区的图数据、路径和尺寸一起发布，避免换层先挂新组件、随后用新布局重挂/量字。
  @State private interactionLayout: StarMapInteractionLayout = {
    routeKey: '', nodes: [], embeds: [], byId: new Map<string, PlatformLayoutNode>()
  }
  /** 节点显示矩形列表（含 Embed） */
  @State nodeRects: PlatformNodeRect[] = []
  /** 边渲染几何列表 */
  private localEdgeRenders: PlatformEdgeRender[] = []
  /** 当前手势模式 */
  @State gestureMode: StarMapGestureMode = 'idle'
  /** 是否显示节点菜单 */
  @State showNodeMenu: boolean = false
  /** 节点菜单对应的 nodeId */
  @State nodeMenuNodeId: string = ''
  /**
   * 当前正在编辑的节点 key（#984）：'<scenePath>#<nodeId>'。
   * 非空时节点卡片不参与画布手势，文本输入控件独占触摸 / 键盘；
   * 对话框关闭后清空，画布手势恢复。
   */
  @State inlineEditingKey: string = ''
  /** 节点菜单锚点（Scene 局部屏幕坐标）：长按时手指所在处，菜单从这儿弹出 */
  @State nodeMenuAnchor: PlatformPoint = { x: 0, y: 0 }
  /** 预览连线起点 */
  private freePreviewPoints: PlatformPoint[] = []
  private routedPreviewRenders: PlatformEdgeRender[] | null = null
  private routedPreviewId: string = ''
  private previewTargetKey: string = ''
  private previewEdgeId: string = ''
  private previewHost: StarMapSceneNode | null = null
  private routingInput: StarMapEdgeRoutingInput = { anchors: [], edges: [] }
  private labelMeasureCache: Map<string, PlatformPoint> = new Map<string, PlatformPoint>()
  /** 预览连线终点 */
  @State previewLineTo: PlatformPoint = { x: 0, y: 0 }
  /** 是否显示新建菜单 */
  @State showCreateMenu: boolean = false
  /** 新建菜单锚点（Scene 局部屏幕坐标）：空白长按时手指所在处，菜单从这儿弹出 */
  @State createMenuAnchor: PlatformPoint = { x: 0, y: 0 }
  /** 新建菜单位置（画布坐标）：新建项落在哪张星图的哪个位置 */
  @State createMenuCanvasPosition: PlatformPoint = { x: 0, y: 0 }
  /** Canvas 是否就绪 */
  /** 预览 Canvas 是否就绪 */
  @State previewCanvasReady: boolean = false
  /** Canvas 是否激活 */
  @State canvasActive: boolean = false

  // ─── 私有状态（非响应式） ───
  private moveNodeStartX: number = 0
  private moveNodeStartY: number = 0
  private moveEmbedStartX: number = 0
  private moveEmbedStartY: number = 0
  private panActive: boolean = false
  /**
   * 本次"拖画布"起手时的全局相机 offset。
   *
   * ArkUI 的 PanGesture event.offsetX/Y 是相对手势起点的累计位移，不是每帧增量，
   * 所以必须留一份基准：更新时算 基准 + 累计位移 得到目标 offset，整份交给根。
   * 直接 `camera += event.offsetX` 会把同一次手势里的每一帧都叠加一遍，越拖越远（#818 复审）。
   */
  private panBaseCameraOffsetX: number = 0
  private panBaseCameraOffsetY: number = 0
  /** 本 Scene 自己的区域尺寸（vp），用于算子图适配比例 */
  private sceneWidth: number = 0
  private sceneHeight: number = 0
  /**
   * 是否已经算过一次 fit view。
   * 首次加载后不自动重算；只有容器局部尺寸变化、或子层新建内容时显式 fitView() 才会重算（#816 / #818 复审）。
   * 移动已有对象不走这里——移动每帧 clamp 就够了，不需要整体重新适配。
   */
  private hasFittedView: boolean = false
  // #821：不再保留"上次 fit 时用的尺寸"—— 盒子恒为局部尺寸，不会被父层缩放
  // 撑大，也就不需要用尺寸变化反推什么时候该重算 fit。
  /** 注册到 sceneRegistry 的本层句柄 */
  private sceneHandle: StarMapSceneNode | null = null
  /** 上一次注册使用的路径。活动画布切换时要按旧路径注销，不能按新路径找。 */
  private registeredScenePath: StarMapPathSegment[] = []
  private hasRegisteredScene: boolean = false

  // ─── 跨层连线状态 ───
  /** connect 起点：相对根星图的完整 StarMapTargetPath（#816 跨层连线靠它） */
  private connectSourcePath: StarMapTargetPath | null = null
  /** connect 起点在本 Scene 的对象 ID（日志用） */
  private connectSourceId: string = ''
  /** connect 起点类型 */
  private connectSourceKind: string = 'node'

  // ─── 对话框宿主（窗口层级，不参与 Scene Stack 布局） ───
  /** 新建节点对话框的 ComponentContent：openCustomDialog 需要它来关闭对话框 */
  private createNodeDialogContent: ComponentContent<CreateTitleDialogArgs> | null = null
  /** 新建子星图对话框的 ComponentContent */
  private createEmbedDialogContent: ComponentContent<CreateTitleDialogArgs> | null = null
  /** 节点编辑对话框（#984）：窗口层级，不能被递归 Scene 的 clip 裁掉 */
  private nodeEditDialogContent: ComponentContent<StarMapNodeEditDialogArgs> | null = null

  // ─── Canvas 上下文 ───
  private readonly retainedSurface: StarMapRetainedController = new StarMapRetainedController()
  private retainedRenders: PlatformEdgeRender[] | null = null
  private retainedRects: PlatformNodeRect[] | null = null
  private sceneRefreshQueued: boolean = false
  private sceneRouteDirty: boolean = false
  private retainedNodeSelected: string = ''
  private retainedEdgeSelected: string = ''
  private retainedPreview: string = ''
  private retainedOverviewUnit: number = 0
  private retainedOrigin: PlatformPoint = { x: 0, y: 0 }
  private dragGeometryTimerId: number = -1
  private dragGeometryDirty: boolean = false
  private dragGeometryActive: boolean = false
  private lastDragGeometryMs: number = 0
  private routingInputGraph: StarMapGraph | null = null

  private previewCanvasSettings: RenderingContextSettings = new RenderingContextSettings(true)
  private previewCanvasCtx: CanvasRenderingContext2D = new CanvasRenderingContext2D(this.previewCanvasSettings)

  // ─── 生命周期 ───

  private noteStarMapActivity(): void {
    this.starMapWritingSession.start(this.bridge, this.projectId, this.starmapId)
  }

  aboutToAppear() {
    this.canvasActive = true
    this.onThemeChanged()
    this.recomputeLayoutAndGeometry()
    this.registerSceneHandle()
    this.maybeFitView()
    this.notifySceneGeometryReady()
    if (this.isCameraScene()) {
      this.starMapWritingHeartbeat = setInterval(() => {
        this.starMapWritingSession.heartbeat()
      }, 30000)
    }
  }

  aboutToDisappear() {
    this.canvasActive = false
    this.resetDragGeometry()
    this.clearRoutedPreview()
    if (this.starMapWritingHeartbeat >= 0) {
      clearInterval(this.starMapWritingHeartbeat)
      this.starMapWritingHeartbeat = -1
    }
    this.starMapWritingSession.close('leftEditor')
    this.unregisterSceneHandle()
    // 树里所有 Scene 共用一个 tracker。根 Scene 整页退出可以无条件清空；
    // 子 Scene 退出（Embed 被删、childGraph 重载、loading/error 分支切换）时，
    // 只有当前手势确实属于自己这棵子树才允许清，否则会把兄弟子树或根层
    // 正在进行的手势一起清掉（#816）。
    if (this.sceneDepth === 0 || this.gestureTracker.isOwnedBySceneSubtree(this.scenePath)) {
      this.gestureTracker.reset()
    }
    this.panActive = false
    this.gestureMode = 'idle'
    this.showNodeMenu = false
    this.showCreateMenu = false
    this.nodeMenuNodeId = ''
    this.inlineEditingKey = ''
    this.closeCreateDialogs()
    this.closeNodeEditDialog()
  }

  // ─── 显示变换（盒子坐标系）───

  /**
   * 本 Scene 在**自己的盒子坐标系**里的显示比例。
   *
   * #821：每个 Scene 的组件宽高都是局部基准尺寸不变，缩放一律走 `.scale()`。
   * 根 Scene 是全局相机，子 Scene 是 local fit —— 这两个值只在显示层用，
   * 几何 / 命中 / 注册表那一侧仍然读累计值 `viewportScaleValue()`。
   */
  private boxScale(): number {
    return this.isCameraScene() ? this.cameraViewport.zoomScale : this.fitScale
  }

  /** 本 Scene 盒子坐标系的 X 原点（局部坐标）。 */
  private boxOffsetX(): number {
    return this.isCameraScene() ? this.cameraViewport.offsetX : this.fitOffsetX
  }

  /** 本 Scene 盒子坐标系的 Y 原点（局部坐标）。 */
  private boxOffsetY(): number {
    return this.isCameraScene() ? this.cameraViewport.offsetY : this.fitOffsetY
  }

  /**
   * 一"盒子单位"等于多少屏幕 vp。
   *
   * 只给 Canvas 的 stroke / font 用：Canvas 画布是本 Scene 的 `100%×100%`，
   * 随祖先链一起被缩放，所以线宽和字号要除掉这段缩放才能在**屏幕上**保持恒定粗细。
   * 根 Scene 没有祖先（parentScale = 1），返回 1，行为与旧版一致。
   */
  private boxUnitVp(): number {
    return 1 / this.parentScale()
  }

  /**
   * 本 Scene 的**累计**有效比例：相机（或 local fit）× 全部祖先比例。
   *
   * 几何、命中、注册表、边渲染换算全部用这个累计值；界面上不允许再直接读
   * cameraScale / fitScale 当比例用。子 Scene 要乘祖先比例，否则相机放大时
   * 只有外层圆壳变大、圆里的节点纹丝不动。
   *
   * #821：`boxScale() × parentScale()` 就是这个累计值的等价形式（telescoping）：
   * 盒子 → 累计屏幕空间只差一段祖先比例。显示层用 boxScale()，几何层用这里。
   *
   * 必须是**方法**，不能是 getter：ArkUI 状态管理 V1 的 @Component 不支持 get
   * 访问器，编译器会把它当成一个从没被赋值的普通属性，于是每次读都是 undefined。
   * #816 首轮真机复测就是这么塌的（比例 NaN → 命中全落空 → 新建一律 PARSE_ERROR）。
   * 只有 @ComponentV2 才支持 getter（HomeScreen.ets 那种写法），这里是 V1，别改回去。
   */
  private viewportScaleValue(): number {
    return this.isCameraScene() ? this.cameraViewport.zoomScale : finiteMultiply(this.fitScale, this.parentScale())
  }

  /** 本 Scene 的累计视口偏移 X：根用全局相机，子用 `局部 fit 偏移 × 祖先累计`。 */
  private viewportOffsetX(): number {
    return this.isCameraScene() ? this.cameraViewport.offsetX : finiteMultiply(this.fitOffsetX, this.parentScale())
  }

  /** 本 Scene 的累计视口偏移 Y：根用全局相机，子用 `局部 fit 偏移 × 祖先累计`。 */
  private viewportOffsetY(): number {
    return this.isCameraScene() ? this.cameraViewport.offsetY : finiteMultiply(this.fitOffsetY, this.parentScale())
  }

  /** 本 Scene 是不是相机本体（全树只有根 Scene 是）。 */
  private isCameraScene(): boolean {
    return this.sceneDepth === 0
  }

  /**
   * 祖先累计比例的兜底取值。
   *
   * 0 或负数只会来自上游传错／除零，除掉它会让整棵子树的节点尺寸塌成 0、
   * 递归命中全部算成 NaN，所以这里兜回 1（等价于"没有祖先缩放"）。
   */
  private parentScale(): number {
    const scale: number = this.readParentScale()
    return scale > 0 ? scale : 1
  }

  /**
   * 本 Scene 的**局部**尺寸，也就是它自己的布局盒子大小。
   *
   * #821：子 Scene 的盒子恒为父 Embed 的局部 DEFAULT_EMBED_DIAMETER —— 放大是父层
   * `.scale()` 的显示变换，不会把子组件的布局盒子撑大 —— 所以 `onAreaChange` 报出来的
   * `sceneWidth` 本身就已经是局部尺寸，不需要再除掉 `parentScale()`。
   *
   * 这一点正是"同一张子图不因为什么时候打开而显示成不同大小"的原因（#818 复审）：
   * 局部 fit 拿到的永远是那份不随相机变的局部盒子。
   */
  private localSceneSize(): number {
    return this.sceneWidth
  }

  /**
   * 本 Scene 现在能不能改视口。
   *
   * 双指进行中时谁都别动视口：相机只有一台，双指正在改它的时候再叠一次单指平移，
   * 屏幕上就是"缩放抖一下"。
   */
  private canMutateViewport(): boolean {
    return !this.gestureTracker.isPinching()
  }

  // ─── 递归 Scene 句柄与注册表 ───

  /**
   * 构造本 Scene 在注册表里的记录。
   *
   * 记录上的几何字段是**快照**：递归命中要读 rects / scale / offset，
   * 所以每次重算几何都重新 sync 一次，否则统一手势入口拿到的是上一次布局的旧数据，
   * 会把手指判到别的对象上。
   */
  private buildSceneHandle(): StarMapSceneNode {
    if (this.sceneHandle === null) {
      const registeredPath: StarMapPathSegment[] = this.scenePath.slice()
      this.sceneHandle = new StarMapSceneNode(
        registeredPath,
        this.starmapId,
        (): RecursiveSceneSource[] => this.collectChildEmbeds(registeredPath),
        (from: StarMapTargetPath, to: StarMapTargetPath, edgeId: string): Promise<boolean> => {
          return this.createEdgeBetween(from, to, edgeId)
        },
        (): void => {
          this.drawEdges()
        },
        (from: StarMapTargetPath | null, to: StarMapTargetPath | null, edgeId: string): boolean => {
          return this.setRoutedPreview(from, to, edgeId)
        },
        (): Viewport => ({
          zoomScale: this.viewportScaleValue(), offsetX: this.viewportOffsetX(), offsetY: this.viewportOffsetY()
        })
      )
    }
    this.sceneHandle.sync(
      this.nodeRects, this.getEmbedInstanceIds(), this.localEdgeRenders,
      this.viewportScaleValue(), this.viewportOffsetX(), this.viewportOffsetY()
    )
    return this.sceneHandle
  }

  private registerSceneHandle(): void {
    if (this.sceneRegistry === null) {
      return
    }
    this.sceneHandle = null
    const handle: StarMapSceneNode = this.buildSceneHandle()
    this.registeredScenePath = this.scenePath.slice()
    this.hasRegisteredScene = true
    this.sceneRegistry.register(handle)
  }

  private unregisterSceneHandle(): void {
    if (this.sceneRegistry !== null && this.hasRegisteredScene && this.sceneHandle !== null) {
      this.sceneRegistry.unregister(this.registeredScenePath, this.sceneHandle)
    }
    this.registeredScenePath = []
    this.hasRegisteredScene = false
    this.sceneHandle = null
  }

  /**
   * 本层所有**已加载完成**的子 Scene 句柄。
   * 子图还没加载完就没有对应项，此时递归命中会停在"点在这个 Embed 上"，
   * 行为等价于"点子星图标题选中它"，不会退化成选空白。
   */
  private collectChildEmbeds(registeredPath: StarMapPathSegment[]): RecursiveSceneSource[] {
    const out: RecursiveSceneSource[] = []
    // 概览只画点和线，根本没有下一层组件。已经换路径的旧句柄也不能再读新的图。
    if (!this.isCameraScene() || this.sceneRegistry === null || !this.graph ||
        describeScenePath(this.scenePath) !== describeScenePath(registeredPath)) {
      return out
    }
    for (const embed of this.graph.embeds) {
      const child: StarMapSceneNode | null =
        this.sceneRegistry.findChildEmbed(registeredPath, embed.instanceId)
      if (child !== null) {
        out.push(child)
      }
    }
    return out
  }

  /**
   * 取整棵 Scene 树的递归上下文。统一手势入口用它做命中和坐标换算。
   * 没有注册表（脱离 StarMapScreen 单独复用）时返回 null，调用方退回本层行为。
   */
  private getRootContext(): RecursiveSceneContext | null {
    if (this.sceneRegistry === null) {
      return null
    }
    const root: StarMapSceneNode | null = this.sceneRegistry.getRoot()
    if (root === null) {
      return null
    }
    return buildRecursiveSceneContext(root)
  }

  // ─── 视口适配（fit view） ───

  /**
   * 首次布局完成时算一次 fit view。
   *
   * 只在"还没有算过"时算：移动已有对象不重算（每帧 clamp 就够了）。
   * 子层新建内容会走 refitAfterContentAdded() 显式重算一次——那是 local fit，
   * 和用户双指改的 global camera 是两回事，不会把用户缩放好的视角打回初始大小（#816 / #818 复审）。
   * 根 Scene 恒不自动适配（整屏显示，行为与之前一致）。
   */
  private maybeFitView(): void {
    if (this.hasFittedView) {
      return
    }
    // 根 Scene 不自动适配：它本来就整屏显示，工具栏 +/- 直接作用在它身上，
    // 自动适配会改掉这层一直以来的初始视图。
    if (this.sceneDepth === 0) {
      return
    }
    if (this.sceneWidth <= 0 || this.sceneHeight <= 0 || !this.graph) {
      return
    }
    this.fitView()
  }

  /**
   * 按当前内容重新适配视口（首次加载 / 显式 fit view）。
   *
   * 纯计算委托给 `applyFittedLocalViewport()`，和"父 Embed 基础尺寸真的变了"
   * 那条重算路径共用同一份实现，避免两边的可用区口径悄悄长歪（#820 复核）。
   */
  fitView(): void {
    this.hasFittedView = true
    this.applyFittedLocalViewport(this.sceneWidth, this.sceneHeight)
    // fitScale 变了，递归命中/坐标换算读的就是这份快照，必须立刻同步
    this.syncSceneHandle()
    // fit 可能发生在 Canvas 已经就绪之后，必须让已画出的线和节点一起移动。
    this.drawEdges()
  }

  /**
   * 按本 Scene 的**局部**尺寸重算一次 local fit（只有 fitView 一个调用方）。
   *
   * 可用区域取父 Embed 圆形内容区里"手能可靠点到"的内接正方形边长：
   * 子 Scene 的布局是正方形，四角会超出圆被父层 clip 裁掉，
   * 所以按 1/√2 折算，内容不会铺到圆外被切掉。
   *
   * #821：局部尺寸就是 `sceneWidth / sceneHeight` 本身（盒子恒为局部 200），
   * 不再除掉 inheritedScale；fitScale / fitOffset 与"打开这张子图时相机是多少"无关，
   * 屏幕上的呈现由 `.scale()` + `viewportScaleValue()` 统一乘出来（#818 复审）。
   */
  private applyFittedLocalViewport(localWidth: number, localHeight: number): void {
    const bounds: ContentBounds | null = computeContentBounds(this.nodeRects)
    if (bounds === null) {
      this.fitScale = 1
      this.fitOffsetX = 0
      this.fitOffsetY = 0
      return
    }
    // 可用区 = 圆的内接正方形先扣掉父 Embed 的标题 / 边框交互壳，再扣留白，
    // 与 clampItemToLocalSafeArea 走同一个函数（#818 复审）：
    // 只用内接正方形的话内容会一直顶到圆边，子子星图在父圆里占得过满，
    // 父圆的"点标题 / 边框选中"入口也会被内容压住。
    const available: number = computeEmbedInnerContentSafeSide(
      Math.min(localWidth, localHeight), STARMAP_EMBED_FIT_PADDING_VP
    )
    // 比例按可用区算，偏移按 Scene 自己的尺寸算：
    // 子 Scene 组件是铺满整个圆的，中心在局部宽度/2、局部高度/2。
    // 拿内接正方形的左上角当原点会让内容整体偏左上（#816 复审第 4 条）。
    // available 里已经扣过 STARMAP_EMBED_FIT_PADDING_VP，这里再传一次就会重复扣，
    // 所以 padding 传 0：留白只在 computeEmbedInnerContentSafeSide 里扣一次。
    const fitted: Viewport = computeFittedViewport(
      bounds, available, available, 0, localWidth, localHeight
    )
    this.fitScale = fitted.zoomScale
    this.fitOffsetX = fitted.offsetX
    this.fitOffsetY = fitted.offsetY
  }

  /**
   * 把当前视口和矩形快照写回 Scene 句柄。
   *
   * 递归命中、坐标换算全都从注册表里读 Scene 的 scale/offset，
   * 而相机/局部适配改的是 @Prop 上的 cameraScale、@State 上的 fitScale/fitOffset，
   * 两者之间没有自动联动。这里是唯一把它们对齐的地方。
   */
  private syncSceneHandle(): void {
    if (this.sceneHandle === null) {
      return
    }
    this.sceneHandle.sync(
      this.nodeRects, this.getEmbedInstanceIds(), this.localEdgeRenders,
      this.viewportScaleValue(), this.viewportOffsetX(), this.viewportOffsetY()
    )
  }

  /** 改全局相机。只有根 Scene 能调，子 Scene 没有独立相机可改（#818）。 */
  private applyCameraTransform(scale: number, offsetX: number, offsetY: number): void {
    if (!this.isCameraScene()) {
      return
    }
    this.onCameraChanged(scale, offsetX, offsetY)
  }

  private capturePanCameraOrigin(): void {
    const offset: StarMapPoint = this.readRootCameraOffset()
    this.panBaseCameraOffsetX = offset.x
    this.panBaseCameraOffsetY = offset.y
  }

  /**
   * 拖动画布 = 拖全局相机，任意一层都是（#818 复审）。
   *
   * 根 Scene 直接改全局相机；子 Scene 自己没有相机，把目标 offset 原样回传给根。
   * 子星图是父星图里的一个嵌入区域，不是独立窗口——手指在子图空白里拖，
   * 动的同样是整张星图的视角，所以这里不存在"改 child fitOffset"这条路径。
   *
   * 注意这里是"目标值"而不是"每帧增量"：ArkUI 的 PanGesture event.offsetX/Y
   * 是相对手势起点的累计位移，同一次手势里每帧都会重发从起点算起的总值
   * （华为官方示例也是 `offsetX = positionX + event.offsetX`）。
   * 如果这里写成 `camera += event.offsetX`，拖得越久累计得越离谱。
   * 正确写法是起手时记一份本次 Pan 的基准（panBaseCameraOffsetX/Y），
   * 更新时用 基准 + 累计位移 得到目标 offset。
   */
  private applyCameraPanTo(offsetX: number, offsetY: number): void {
    if (this.isCameraScene()) {
      this.applyCameraTransform(this.cameraViewport.zoomScale, offsetX, offsetY)
      return
    }
    this.onCameraPanTo(offsetX, offsetY)
  }

  /**
   * 把一个 item 的候选坐标限制在本 Scene 的安全区内（#818 复审）。
   *
   * 根 Scene 的画布是整屏，没有圆壳，不需要限制。
   * 子 Scene 被父 Embed 的圆形外壳包着，超出内接正方形的部分会被 clip(true) 裁掉，
   * 真机上就表现为"节点/子星图一拖就凭空消失"。所以写入前先夹一次，
   * 夹完的结果既进 applyFreeformLayout 也存进 Core，数据里不留圆外坐标。
   */
  private clampItemToLocalSafeArea(x: number, y: number, width: number, height: number): PlatformPoint {
    if (this.isCameraScene()) {
      return { x: x, y: y }
    }
    // #821：本 Scene 的盒子恒为局部尺寸，不用再除 parentScale
    const localWidth: number = this.sceneWidth
    const localHeight: number = this.sceneHeight
    // 圆壳直径取局部宽高中较小的一边：Embed 组件是等宽高的正圆
    const localSceneSize: number = Math.min(localWidth, localHeight)
    return clampItemToEmbedSafeArea(
      x, y, width, height,
      this.fitScale, this.fitOffsetX, this.fitOffsetY,
      localSceneSize, STARMAP_EMBED_FIT_PADDING_VP
    )
  }

  /**
   * Embed 投影组件的稳定身份：完整入口实例 route + 本图 Embed instanceId。
   *
   * A→A 重入时 starmapId 和本图 Embed 列表都可能相同，只有完整 route 不同；
   * 只用 embed.instanceId 当 ForEach key 会让组件沿用上一层的派生状态。
   */
  private embedComponentKey(embed: StarMapEmbed): string {
    return `${this.interactionLayout.routeKey}#embed:${embed.instanceId}`
  }

  /**
   * 某个 Embed 壳在这张图里的稳定输入节点 id（#818 复审）。
   *
   * id 的生成规则在 StarMapGeometry.describeEmbedInputNodeId（带 scenePath，
   * 因为同一个 instanceId 会在每一层父图里各出现一次），这里只做转发，
   * 几何层的递归命中与 UI 共享同一份 scenePath + instanceId 身份。
   */
  private embedInputNodeId(embedInstanceId: string): string {
    return describeEmbedInputNodeId(this.scenePath, embedInstanceId)
  }

  /**
   * 本 Scene 自己的稳定输入节点 id（#818 复审）。
   *
   * 根 Stack 与子 Stack 都要有：ArkUI 的 onChildTouchTest 只会把**显式设了 .id() 的
   * 命名节点**放进回调参数，父 Scene 想指名把事件发给某个 child Scene，就必须先能
   * 按 id 认出它。不给 id 就只能靠 Stack 的默认命中顺序，嵌套一深就分不清是哪一层。
   *
   * 注意它和父层那颗 Embed 内壳的 id **不是同一个字符串**（#818 复审）：
   *   父层 Embed 内壳：starmap_embed_input_root_<instanceId>
   *   本 Scene 壳：    starmap_embed_input_root/embed:<instanceId>
   * 真正需要的是"稳定且在整棵递归树里不重名"，不是两端字符串相同；
   * 父层指名转发时用的是前者，两者靠各自前缀在同一 scenePath 段里唯一来区分。
   */
  private sceneInputNodeId(): string {
    return describeSceneInputNodeId(this.scenePath)
  }

  /**
   * 组件局部坐标下的 Embed 标题带 / 圆环热区规格（#821 复审）。
   *
   * 口径只有一条：**24vp / 12vp 是屏幕侧的手指尺寸**，任何缩放下都得是一样宽。
   * ArkUI 给的 `touch.x / y` 和 `TouchTestInfo.x / y` 是这个组件**布局空间**的
   * 坐标（组件尺寸恒为本地 DEFAULT_EMBED_DIAMETER，`.scale()` 不参与换算），
   * 而本组件在屏幕上的累计比例是 `viewportScaleValue()`。所以：
   *
   * ```text
   * 本地热区 = 屏幕热区 / viewportScaleValue()
   * ```
   *
   * 这正是 embedHitMetricsForScene(sceneScale, radius) 干的事 —— 递归命中
   * （resolveRecursiveHit → hitTestWithScene）传的是同一个 sceneScale。
   * 之前 UI 侧传 1，等于把 24/12 当成本地尺寸：scale=4 时 UI 圆环在屏幕上
   * 宽到 48vp，递归命中那边仍按 12vp 算，同一个触点两套结论，
   * 缩放越大、层级越深偏得越远，#373 的"点标题 / 圆环选中子星图"就漂了。
   *
   * UI 和 Geometry 只允许有这一份口径，所以两个调用点都走它。
   *
   * @param radius 本组件局部坐标下的 Embed 半径（= 直径 / 2）
   * @returns 局部坐标下的标题带高度与圆环宽度
   */
  private embedLocalHitMetrics(radius: number): EmbedHitMetrics {
    return embedHitMetricsForScene(this.viewportScaleValue(), radius)
  }

  /**
   * 这颗 Embed 的内部区域是否应该继续下探到最深 child Scene（#818 复审）。
   *
   * #373 的统一输入规则在这一层落地：
   * - 1 指命中**标题带 / 圆环** → 不往下走，这一指属于"选中这个子星图"，归父 Scene；
   * - 1 指命中**内部** → 继续交给最深的 child Scene；
   * - 2 指（不论落在哪一层）→ 根 Scene 那唯一一份 PinchGesture 认领，改全局相机。
   *
   * **坐标口径（这里最容易写错，#818 复审专门盯这一点）**：
   * 这个回调挂在**单颗 Embed 自己的外层 Stack** 上，它给出的 `children` 是
   * Stack 里面那些命名子节点（也就是包住 child Scene 的那根 innerContent Column）。
   * ArkUI 对 TouchTestInfo 的定义是：
   * - `x / y` —— 触点相对**这个子组件**的左上角；
   * - `parentX / parentY` —— 触点相对**父组件**的左上角，而父组件就是这颗已经
   *   `.position(...)` 过的 Embed Stack。
   *
   * 所以这里**只能用 `child.x / child.y`**，它们已经是相对 Embed 壳内部的坐标。
   * 之前那版又减了一遍 `getEmbedScreenX/Y()`（父 Scene 里的 Embed 原点），
   * 等于把原点扣了两次：Embed 摆在父 Scene 的 (300,200)、手指点在圆心时，
   * parentX/parentY 是 (100,100)，再减一次就变成 (-200,-100)，圆命中直接失败，
   * 于是大部分子星图位置上 FORWARD_COMPETITION 根本走不到（#818 复审）。
   *
   * 圆半径同样直接取 `child.rect`：这个矩形就是这块 innerContent 的实际大小，
   * 也就是本地 DEFAULT_EMBED_DIAMETER（#821：外壳几何恒定，缩放走 .scale()），
   * 不需要再拿任何缩放因子反推。
   *
   * 标题带与圆环的判定必须和 resolveRecursiveHit 完全一致，所以同样调
   * embedHitMetricsForScene，不在这里再抄一份 24 / 12；累计比例统一由
   * embedLocalHitMetrics 提供（见那里的口径说明）。
   *
   * @param child 触摸测试命中的那一个 Embed 内壳节点（ArkUI 只收命名节点）
   * @returns 命中内部就 true（可以下探），标题带 / 圆环 / 圆外都 false
   */
  private shouldForwardTouchToChild(child: TouchTestInfo): boolean {
    if (child === undefined || child === null || child.rect === undefined || child.rect === null) {
      return false
    }
    const rectWidth: number = child.rect.width
    const rectHeight: number = child.rect.height
    if (!Number.isFinite(rectWidth) || !Number.isFinite(rectHeight) ||
      rectWidth <= 0 || rectHeight <= 0) {
      return false
    }
    const radius: number = Math.min(rectWidth, rectHeight) / 2
    // x / y 已经相对这个子组件左上角，直接就是 Embed 壳内部的局部坐标
    const localX: number = child.x
    const localY: number = child.y
    if (!Number.isFinite(localX) || !Number.isFinite(localY)) {
      return false
    }
    const metrics: EmbedHitMetrics = this.embedLocalHitMetrics(radius)
    const dx: number = localX - radius
    const dy: number = localY - radius
    const dist: number = Math.sqrt(dx * dx + dy * dy)
    if (dist > radius) {
      // 圆外：事件落回父星图
      return false
    }
    if (localY <= metrics.titleHitHeight) {
      // 标题带 = 选中这个子星图，不下沉
      return false
    }
    if (dist >= radius - metrics.borderHitWidth) {
      // 圆环 = 选中这个子星图，不下沉
      return false
    }
    return true
  }

  /**
   * onChildTouchTest 的统一入口（#818 复审）。
   *
   * 这里**只做事件分发**，不新增任何手势识别器：双指仍然只有根 Scene 那一份
   * PinchGesture。FORWARD_COMPETITION 的含义是"把事件投给这个被命中的子节点，
   * 同时系统仍决定要不要投给别的兄弟"，所以根的两指识别链不会被深层 touch-test 截断，
   * 同时 child 的单指手势也仍然留在竞争里。
   *
   * 明确不用 DEFAULT：DEFAULT 等于"自定义分发不生效、按命中状态由系统派"，
   * 嵌套一深就回到"被深层 touch-test 分流掉、触点回不到根 Pinch"的老问题。
   */
  private routeChildTouchTest(children: TouchTestInfo[]): TouchResult {
    if (children === undefined || children === null || children.length === 0) {
      return { strategy: TouchTestStrategy.DEFAULT }
    }
    for (const child of children) {
      if (child === undefined || child === null) {
        continue
      }
      // instanceId 只用来确认"这是当前 Scene 自己的 Embed 内壳节点"，
      // 不拿它去算坐标：坐标一律用 child.x / child.y（相对子组件原点）。
      const instanceId: string | null = extractEmbedInstanceIdFromInputNodeId(this.scenePath, child.id)
      if (instanceId === null) {
        continue
      }
      if (this.shouldForwardTouchToChild(child)) {
        return { strategy: TouchTestStrategy.FORWARD_COMPETITION, id: child.id }
      }
    }
    return { strategy: TouchTestStrategy.DEFAULT }
  }

  /**
 * 子 Scene 新增内容后重算一次 local fit（#818 复审）。
 *
 * 为什么只有 clamp 还不够：空子星图首次 fitView() 时没有内容，fitScale 会停在 1
 * 且 hasFittedView 已经是 true，之后第一次新建节点 / 二级子星图时
 * maybeFitView() 不会再跑，于是新对象可能比当前安全区还大。
 * 这里显式重算一次，把整张子内容重新塞回父 Embed 的安全区：
 *
 * - 空子星图第一次建节点 → local fit 缩小，节点不会被裁；
 * - 空子星图第一次建二级子星图 → 显示尺寸严格小于父 Embed；
 * - 已有内容再加 → 必要时整体缩小。
 *
 * 根 Scene 不需要：它的画布是整屏，没有圆壳，也没有 local fit。
 * 全局相机完全不受影响——用户双指改的是 global camera，这里改的是 local fit，
 * 两者不是一回事，所以不存在"重新 fit 会把用户缩放重置掉"的顾虑。
 */
private refitAfterContentAdded(): void {
    if (!this.isCameraScene()) {
      this.fitView()
    }
  }

  /**
   * 取一个 item 在画布坐标下的显示尺寸。
   *
   * 做边界限制时需要 item 的完整矩形（夹的是显示矩形，不是左上角坐标），
   * 查不到布局节点时退回调用方给的默认值。
   */
  private itemCanvasSize(itemId: string, fallbackWidth: number, fallbackHeight: number): PlatformPoint {
    const node: PlatformLayoutNode | null | undefined = this.getPlatformLayoutNode(itemId)
    if (node === null || node === undefined) {
      return { x: fallbackWidth, y: fallbackHeight }
    }
    return { x: node.width, y: node.height }
  }

  @Prop @Watch('onCanvasPinchStart') pinchEpoch: number = 0

  private onCanvasPinchStart(): void {
    if (!this.isCameraScene() || !this.gestureTracker.isPinching()) return
    this.closeSupersededConnectIfNeeded()
    this.clearConnectVisualState()
    this.panActive = false
    this.showNodeMenu = false
    this.showCreateMenu = false
    this.nodeMenuNodeId = ''
  }

  /** 连线路由只允许写入或预览在 Core 指定的宿主，不能退回其他画布。 */
  private findSceneHandle(scenePath: StarMapPathSegment[]): StarMapSceneNode | null {
    if (this.sceneRegistry === null) {
      return this.isSamePath(scenePath, this.scenePath) ? this.buildSceneHandle() : null
    }
    return this.sceneRegistry.find(scenePath)
  }

  // ─── 选中态 ───

  private isNodeSelected(nodeId: string): boolean {
    return this.selectionState.isSelected(this.scenePath, 'node', nodeId)
  }

  private isEmbedSelected(instanceId: string): boolean {
    return this.selectionState.isSelected(this.scenePath, 'embed', instanceId)
  }

  /**
   * 选中一个对象。
   *
   * 全树只有一份状态，且身份是 scenePath + kind + itemId：
   * 选子图里的节点会立刻让父层那个 Embed 取消选中（因为 scenePath 不同），
   * 选二级子星图的标题也只会选中那一个 Embed。
   */
  private selectItem(kind: 'node' | 'embed' | 'edge', itemId: string): void {
    logSelectionChanged(describeScenePath(this.scenePath), kind, itemId)
    this.selectionState.select(this.scenePath, kind, itemId)
    this.redrawAllSceneEdges()
  }

  /**
   * 共享选中一变就让**每一层**重画边。
   *
   * 边的高亮是 drawEdges 里读 selectionState 画的，而 ArkUI 的 Canvas onReady 只在
   * 首次准备好时触发一次，外部状态变化之后不会自动重放之前的绘图命令。原来能触发
   * 因此选中边以后需要显式重画，不能等到下一次缩放或平移。
   * 更要紧的是选中是整棵树共享的一份：先选子层的边再点根层的节点，子层那条高亮也得
   * 擦掉，所以只重画当前这层不够，必须遍历注册表里所有已注册的 Scene。
   */
  private redrawAllSceneEdges(): void {
    if (this.sceneRegistry === null) {
      // 没有注册表（独立使用本组件时）只能重画自己
      this.drawEdges()
      return
    }
    this.sceneRegistry.redrawAllEdges()
  }

  /** 活动画布处理所有点按；子图预览不抢自己的点击识别。 */
  private handleCanvasTap(event: GestureEvent): void {
    if (this.gestureTracker.isPinching()) return
    const context: RecursiveSceneContext | null = this.getRootContext()
    if (context === null) return
    const point: PlatformPoint = this.gestureScreenPoint(event, 0, 0)
    const hit: RecursiveHit = resolveRecursiveHit(context, point.x, point.y)
    // 点中了缩略图内部的线、点或空白，都归到当前可见的第一个圆形入口。
    const embedId: string = hit.embedPath[0]?.instanceId ??
      (hit.target?.objectKind === 'embed' ? hit.target.objectId : '')
    if (embedId !== '') {
      const embed: StarMapEmbed | undefined = this.graph?.embeds.find(
        (item: StarMapEmbed): boolean => item.instanceId === embedId)
      if (embed !== undefined) {
        if (this.isDoubleObjectTap(this.scenePath, 'embed', embed.instanceId, event)) {
          this.enterEmbedByInstance(embed)
        } else {
          this.selectItem('embed', embed.instanceId)
        }
        return
      }
    }
    if (hit.target === null) {
      this.clearSelection()
    } else if (hit.target.objectKind === 'node') {
      this.handleNodeTap(hit.target.objectId, event)
    } else if (hit.target.objectKind === 'edge') {
      this.gestureTracker.clearObjectTap()
      this.selectItem('edge', hit.target.objectId)
    }
  }

  /** 点空白：清空全树选中。 */
  private clearSelection(): void {
    this.gestureTracker.clearObjectTap()
    if (!this.selectionState.hasSelection()) {
      return
    }
    logSelectionChanged(describeScenePath(this.scenePath), 'none', '')
    this.selectionState.clear()
    this.redrawAllSceneEdges()
  }

  // ─── @Watch 处理 ───

  onTransformChange() {
    // 相机变了（#818）：递归命中读的 scale/offset 由 StarMapSceneNode.refreshProjection
    // 在注册表查询时按需刷新，不需要每帧重建/同步几何快照；这里只移动保留层。
    this.moveRetainedCamera()
    if (this.gestureMode === 'connect') this.drawPreviewLine()
    // 相机只改视角：布局矩形、authored position 和显示形态一律不动，
    // 因此也不把纯相机变换当作“几何就绪”通知页面（缩放穿越由页面自己的帧后检查处理）。
  }

  onGraphChange(): void {
    this.scheduleSceneRefresh()
  }

  onRouteIdentityChange(): void {
    this.sceneRouteDirty = true
    this.scheduleSceneRefresh()
  }

  /** route、地图 ID 和图数据同次写入；三个 Watch 只用最终快照布局一次。 */
  private scheduleSceneRefresh(): void {
    // 换图 / 换路由时丢弃旧拖动留下的节流收尾，避免在新图或新路由上补跑 dragOnly 重建。
    this.resetDragGeometry()
    if (this.sceneRefreshQueued) return
    this.sceneRefreshQueued = true
    void Promise.resolve().then((): void => {
      this.sceneRefreshQueued = false
      if (!this.canvasActive) return
      if (this.graph !== null && this.graph.starmapId !== this.starmapId) return
      const routeChanged: boolean = this.sceneRouteDirty
      this.sceneRouteDirty = false
      if (routeChanged) {
        this.unregisterSceneHandle()
        this.hasFittedView = false
      }
      this.recomputeLayoutAndGeometry(!routeChanged)
      if (routeChanged) {
        this.registerSceneHandle()
        this.notifySceneGeometryReady()
      }
      this.maybeFitView()
    })
  }

  // ─── 布局与几何计算 ───

  /**
   * 从 graph 重建布局节点和几何数据。
   * 在 graph 变化、节点/Embed 移动后调用。
   */
  recomputeLayoutAndGeometry(announce: boolean = true) {
    if (!this.graph) {
      this.platformLayoutNodes = []
      this.embedLayoutNodes = []
      this.recomputeGeometry(announce)
      return
    }
    this.platformLayoutNodes = buildFreeformLayout(this.graph.nodes,
      this.isCameraScene() ? this.nodeTextHeightMeasure() : undefined)
    this.embedLayoutNodes = buildEmbedLayoutNodes(this.graph.embeds)
    this.recomputeGeometry(announce)
  }

  /**
   * 重新计算几何：nodeRects + localEdgeRenders。
   * 在节点位置变化、graph 加载后调用。
   */
  recomputeGeometry(announce: boolean = true, dragOnly: boolean = false) {
    this.publishInteractionLayout()
    if (!this.graph) {
      this.nodeRects = []
      this.localEdgeRenders = []
      this.routingInput = { anchors: [], edges: [] }
      this.routingInputGraph = null
      return
    }
    const nodeRects: PlatformNodeRect[] = this.platformLayoutNodes.map((ln: PlatformLayoutNode) => deriveNodeRectFromLayoutNode(ln))
    const embedRects: PlatformNodeRect[] = this.embedLayoutNodes.map((ln: PlatformLayoutNode) => deriveNodeRectFromLayoutNode(ln))
    this.nodeRects = nodeRects.concat(embedRects)
    if (!this.isCameraScene()) {
      this.routingInput = { anchors: [], edges: [] }
      this.routingInputGraph = null
      this.localEdgeRenders = buildPreviewEdgeRenders(
        this.nodeRects, this.graph.edges, this.starmapId, this.getEmbedInstanceIds())
      // 拖动中的中间帧只更新视觉与命中矩形；句柄在抬手时统一精确同步。
      if (!dragOnly) this.buildSceneHandle()
      this.drawEdges()
      return
    }
    // 拖动只改变节点/子图位置：未变化的锚点对象直接复用，边输入在同一张图内也复用，
    // 只重建被拖动项的几何；最终抬手帧走完整重建，结果与原先逐帧重建一致。
    const previousAnchors: Map<string, StarMapEdgeRoutingAnchor> =
      dragOnly ? this.anchorIndex(this.routingInput.anchors) : new Map<string, StarMapEdgeRoutingAnchor>()
    const anchors: StarMapEdgeRoutingAnchor[] = []
    for (const rect of nodeRects) anchors.push(this.reusableAnchor(rect, false, previousAnchors))
    for (const rect of embedRects) anchors.push(this.reusableAnchor(rect, true, previousAnchors))
    let edges: StarMapEdgeRoutingEdge[]
    if (dragOnly && this.routingInputGraph === this.graph && this.routingInput.edges.length > 0) {
      edges = this.routingInput.edges
    } else {
      edges = []
      for (const edge of this.graph.edges) {
        const input: StarMapEdgeRoutingEdge | null = routingEdge(edge, this.starmapId, this.measureEdgeLabel(edge.label))
        if (input !== null) edges.push(input)
      }
      this.routingInputGraph = this.graph
    }
    // 拖动会移动一个端口或障碍物。一次更新所有受影响的通道，不能保留其中一条旧路线。
    this.routingInput = { anchors: anchors, edges: edges }
    this.localEdgeRenders = this.routeEdges(this.routingInput)
    // 布局变了就同步快照：递归命中要读的是最新 rects
    if (!dragOnly) this.buildSceneHandle()
    this.drawEdges()
    if (announce) this.notifySceneGeometryReady()
  }

  private anchorIndex(anchors: StarMapEdgeRoutingAnchor[]): Map<string, StarMapEdgeRoutingAnchor> {
    const index: Map<string, StarMapEdgeRoutingAnchor> = new Map<string, StarMapEdgeRoutingAnchor>()
    for (const anchor of anchors) index.set(anchor.id, anchor)
    return index
  }

  private reusableAnchor(rect: PlatformNodeRect, circular: boolean,
    previous: Map<string, StarMapEdgeRoutingAnchor>): StarMapEdgeRoutingAnchor {
    const id: string = (circular ? 'embed:' : 'node:') + rect.nodeId
    const old: StarMapEdgeRoutingAnchor | undefined = previous.get(id)
    const centerX: number = rect.x + rect.width / 2
    const centerY: number = rect.y + rect.height / 2
    if (old !== undefined && old.center.x === centerX && old.center.y === centerY &&
      old.halfWidth === rect.width / 2 && old.halfHeight === rect.height / 2 &&
      old.shape === (circular ? 'circle' : 'rect')) {
      return old
    }
    return routingAnchor(rect, circular)
  }

  private measureEdgeLabel(label: string | null): PlatformPoint {
    if (label === null || label.length === 0) return { x: 0, y: 0 }
    const cached: PlatformPoint | undefined = this.labelMeasureCache.get(label)
    if (cached !== undefined) return cached
    const result: PlatformPoint = starMapEdgeLabelMeasure(this.getUIContext(), label)
    this.labelMeasureCache.set(label, result)
    return result
  }

  private routeEdges(input: StarMapEdgeRoutingInput): PlatformEdgeRender[] {
    if (this.bridge === null || this.graph === null || input.edges.length === 0) return []
    const result = this.bridge.routeStarMapEdges(input)
    if (!result.success || !result.data) {
      hilog.warn(0x0000, 'StarMapScene', 'Shared edge routing failed: %{public}s', result.errorCode ?? '')
      return []
    }
    return buildEdgeRenders(result.data, input.edges, this.graph.edges)
  }

  /** 只有根 Scene 需要向页面报告几何就绪；子 Scene 的布局由父层负责。 */
  private notifySceneGeometryReady(): void {
    if (this.sceneDepth === 0) {
      this.onSceneGeometryReady()
    }
  }

  // ─── 坐标计算 ───

  /**
   * 获取平台层布局节点（普通节点或 Embed）
   */
  private publishInteractionLayout(): void {
    const byId: Map<string, PlatformLayoutNode> = new Map<string, PlatformLayoutNode>()
    for (const layout of this.embedLayoutNodes) byId.set(layout.nodeId, layout)
    for (const layout of this.platformLayoutNodes) byId.set(layout.nodeId, layout)
    this.interactionLayout = {
      routeKey: describeScenePath(this.scenePath), nodes: this.graph?.nodes ?? [],
      embeds: this.graph?.embeds ?? [], byId: byId
    }
  }

  private getPlatformLayoutNode(nodeId: string): PlatformLayoutNode | undefined {
    return this.interactionLayout.byId.get(nodeId)
  }

  /**
   * 节点在**本 Scene 盒子坐标系**里的 x（含 fit / camera 变换）。
   *
   * #821：返回盒子坐标而不是累计屏幕坐标。组件用 `.width(常量).scale(boxScale)`
   * 渲染，`.position()` 直接接收盒子坐标。
   * 要累计屏幕坐标时乘一次 `parentScale()`，等价于 `viewportScaleValue()`。
   */
  private getNodeBoxX(nodeId: string): number {
    const ln = this.getPlatformLayoutNode(nodeId)
    const baseX = ln ? ln.x : 0
    return finiteAdd(finiteMultiply(baseX, this.boxScale()), this.boxOffsetX())
  }

  /** `getNodeBoxX` 的 Y 版本。 */
  private getNodeBoxY(nodeId: string): number {
    const ln = this.getPlatformLayoutNode(nodeId)
    const baseY = ln ? ln.y : 0
    return finiteAdd(finiteMultiply(baseY, this.boxScale()), this.boxOffsetY())
  }

  /** 在宿主层将候选线与既有线一起路由，使用同一个即将持久化的边 ID。 */
  private setRoutedPreview(from: StarMapTargetPath | null, to: StarMapTargetPath | null, edgeId: string): boolean {
    if (from === null || to === null) {
      if (this.routedPreviewId !== edgeId) return false
      this.routedPreviewRenders = null
      this.routedPreviewId = ''
      this.drawEdges()
      return false
    }
    const fromId: string | null = routingEndpointId(from, this.starmapId)
    const toId: string | null = routingEndpointId(to, this.starmapId)
    if (fromId === null || toId === null) return false
    const candidate: StarMapEdgeRoutingEdge = { id: edgeId, from: fromId, to: toId, labelWidth: 0, labelHeight: 0 }
    const routes: PlatformEdgeRender[] = this.routeEdges({
      anchors: this.routingInput.anchors, edges: [...this.routingInput.edges, candidate]
    })
    if (!routes.some((edge: PlatformEdgeRender): boolean => edge.edgeId === edgeId)) return false
    this.routedPreviewRenders = routes
    this.routedPreviewId = edgeId
    this.drawEdges()
    return true
  }

  private updateConnectPreview(pointer: PlatformPoint): void {
    this.previewLineTo = pointer
    const source: StarMapTargetPath | null = this.connectSourcePath
    const context: RecursiveSceneContext | null = this.getRootContext()
    if (source === null || this.bridge === null) return

    let target: StarMapTargetPath | null = null
    if (context !== null) {
      const vp: PlatformPoint = this.boxPointToViewport(pointer)
      const rootPoint: PlatformPoint = convertPointToRoot(context, this.scenePath, vp.x, vp.y)
      const hit: RecursiveHit = resolveRecursiveHit(context, rootPoint.x, rootPoint.y)
      if (hit.target !== null && hit.target.objectKind !== 'edge') {
        target = buildTargetPathForHost(this.rootStarmapId, [], {
          scenePath: hit.target.scenePath,
          starmapId: hit.target.starmapId,
          kind: hit.target.objectKind === 'embed' ? 'embed' : 'node',
          itemId: hit.target.objectId
        })
      }
    }
    const key: string = target === null ? '' : describeTargetPath(target)
    if (key !== this.previewTargetKey) {
      this.clearRoutedPreview()
      this.previewTargetKey = key
      if (target !== null && key !== describeTargetPath(source)) {
        const plan = this.bridge.planStarMapCrossLayerConnection(source, target)
        if (plan.success && plan.data) {
          const host: StarMapSceneNode | null = this.findSceneHandle(plan.data.hostSegments)
          if (host !== null && host.previewEdge(plan.data.from, plan.data.to, this.previewEdgeId)) {
            this.previewHost = host
          }
        }
      }
    }
    this.freePreviewPoints = []
    if (this.previewHost === null) {
      // 未吸附时，手指只是一块极小的临时矩形；仍用相同的路由、避障和端口求交。
      const position: PlatformPoint = screenToCanvas(pointer.x, pointer.y,
        this.boxScale(), this.boxOffsetX(), this.boxOffsetY())
      const pointerId: string = 'pointer:' + this.previewEdgeId
      const pointerAnchor: StarMapEdgeRoutingAnchor = {
        id: pointerId, center: { x: position.x, y: position.y },
        halfWidth: 0.001, halfHeight: 0.001, shape: 'rect'
      }
      const edge: StarMapEdgeRoutingEdge = {
        id: this.previewEdgeId, from: this.connectSourceKind + ':' + this.connectSourceId,
        to: pointerId, labelWidth: 0, labelHeight: 0
      }
      const routes: PlatformEdgeRender[] = this.routeEdges({
        anchors: [...this.routingInput.anchors, pointerAnchor], edges: [edge]
      })
      if (routes.length > 0) this.freePreviewPoints = routes[0].points
    }
    this.drawPreviewLine()
  }

  private clearRoutedPreview(): void {
    if (this.previewHost !== null) this.previewHost.previewEdge(null, null, this.previewEdgeId)
    this.previewHost = null
    this.previewTargetKey = ''
    this.freePreviewPoints = []
  }

  /** Embed 在**本 Scene 盒子坐标系**里的 x。 */
  private getEmbedBoxX(embedId: string): number {
    const ln = this.getPlatformLayoutNode(embedId)
    const baseX = ln ? ln.x : 0
    return finiteAdd(finiteMultiply(baseX, this.boxScale()), this.boxOffsetX())
  }

  /** Embed 在**本 Scene 盒子坐标系**里的 y。 */
  private getEmbedBoxY(embedId: string): number {
    const ln = this.getPlatformLayoutNode(embedId)
    const baseY = ln ? ln.y : 0
    return finiteAdd(finiteMultiply(baseY, this.boxScale()), this.boxOffsetY())
  }

  /**
   * 判断 nodeId 是否是 Embed
   */
  private isEmbed(nodeId: string): boolean {
    if (!this.graph) return false
    return this.graph.embeds.some(e => e.instanceId === nodeId)
  }

  // ─── 手势辅助 ───

  /**
   * 手势触点坐标（**盒子坐标系**）。
   *
   * ArkUI 的 GestureEvent 是在**绑定手势的那个组件自己的局部坐标**里报的，
   * `finger.localX / localY` 因此已经是盒子坐标，锚点也必须传盒子坐标
   * （`getNodeBoxX/Y`、`getEmbedBoxX/Y`）。
   */
  private gestureScreenPoint(
    event: GestureEvent | undefined,
    anchorX: number,
    anchorY: number
  ): PlatformPoint {
    if (!event || !event.fingerList || event.fingerList.length === 0) {
      return { x: anchorX, y: anchorY }
    }
    const finger = event.fingerList[0]
    if (!finger) {
      return { x: anchorX, y: anchorY }
    }
    return {
      x: anchorX + finger.localX,
      y: anchorY + finger.localY
    }
  }

  /**
   * 盒子坐标 → 累计屏幕坐标（#821）。
   *
   * 几何层（递归命中、convertPointToRoot、跨层连线）统一工作在**累计屏幕空间**，
   * 而 ArkUI 手势给的是本 Scene 的盒子坐标，两者只差一段祖先累计比例。
   * 凡是"把手指坐标交给 geometry"的入口都必须先过这里，免得子 Scene 里
   * 命中判定整体偏掉一个 parentScale 倍（越深的层偏得越多）。
   */
  private boxPointToViewport(point: PlatformPoint): PlatformPoint {
    const scale: number = this.parentScale()
    return { x: point.x * scale, y: point.y * scale }
  }

  // ─── Mutation 方法 ───

  /**
   * 构造 item 的 StarMapTargetPath 端点，**统一相对根星图**。
   *
   * 之前这里是以"当前 Scene 的 starmapId + 空 segments"起手，于是每层的端点路径
   * 只在自己那一层里有效，"父节点拖到子节点上"这种跨层连线根本无法表达。
   * 现在起点统一相对根星图：segments 就是本 Scene 的绝对路径（Embed 再追加一段 enterEmbed），
   * 交给 Core 的 plan_cross_layer_connection 换算到真正的宿主 Scene。
   */
  private buildItemTargetPath(itemId: string): StarMapTargetPath {
    return buildTargetPathForHost(this.rootStarmapId, [], {
      scenePath: this.scenePath,
      starmapId: this.starmapId,
      kind: this.isEmbed(itemId) ? 'embed' : 'node',
      itemId: itemId
    })
  }

  // ─── 跨层连线 ───

  /**
   * 开始连线：记下起点相对**根星图**的完整路径。
   *
   * 起点必须存完整路径而不是"本层的 itemId"：跨层连线要靠它和终点的路径
   * 求最近公共祖先，宿主是父层还是祖父层完全由这两条路径决定。
   */
  beginConnectFrom(itemId: string, point: PlatformPoint) {
    const sourcePath: StarMapTargetPath = this.buildItemTargetPath(itemId)
    this.gestureTracker.beginConnect(this.scenePath, itemId, point.x, point.y)
    this.connectSourcePath = sourcePath
    this.connectSourceId = itemId
    this.connectSourceKind = this.isEmbed(itemId) ? 'embed' : 'node'
    this.previewEdgeId = util.generateRandomUUID(false)
    this.previewCanvasReady = false
    this.gestureMode = 'connect'
    this.showNodeMenu = false
    this.updateConnectPreview(point)
    logConnectBegin(sourcePath)
  }

  /**
   * 结束连线：用递归命中解析终点，再按最近公共祖先决定边落在哪张图上。
   *
   * 五种情形（#816 明确要求覆盖）都收敛到同一条规则：
   * 父 Node → 子 Node、子 Node → 父 Node、同一 Embed 里的两个子 Node、
   * 两个不同 Embed 里的 Node、子 Node → 更深一层的子 Embed/Node。
   * 同层连线算出来的方案和之前完全一致，所以不需要第二套分支。
   */
  /** 入参是**盒子坐标**（#821），内部换算到累计屏幕空间再做递归命中。 */
  async finishConnect(localBoxX: number, localBoxY: number) {
    const sourcePath: StarMapTargetPath | null = this.connectSourcePath
    const candidateId: string = this.previewEdgeId
    if (sourcePath === null) {
      return
    }
    const context: RecursiveSceneContext | null = this.getRootContext()
    if (context === null) {
      logConnectEnd(sourcePath, null, '', false, 'no_scene_context')
      return
    }

    // 本 Scene 累计屏幕坐标 → 根 Scene 屏幕坐标，递归命中只能在根坐标系里做
    const viewportPoint: PlatformPoint = this.boxPointToViewport({ x: localBoxX, y: localBoxY })
    const rootPoint: PlatformPoint = convertPointToRoot(
      context, this.scenePath, viewportPoint.x, viewportPoint.y
    )
    const hit: RecursiveHit = resolveRecursiveHit(context, rootPoint.x, rootPoint.y)
    logRecursiveHit(hit)

    if (hit.target === null) {
      logConnectEnd(sourcePath, null, '', false, 'blank_target')
      return
    }
    if (hit.target.objectKind === 'embed' && hit.target.hitRegion === 'innerContent' &&
      this.isSamePath(hit.target.scenePath, this.scenePath) && hit.target.objectId === this.connectSourceId) {
      logConnectEnd(sourcePath, null, '', false, 'self')
      return
    }
    // 递归命中现在能返回 edge，但边不是合法的连线端点：把 edgeId 当成 nodeId 递给
    // Core 就是拿一条不存在的节点去建边。统一命中可以共用，可命中的对象集合却不能
    // 直接当成连线的合法端点集合（#816 复审第 8 条）。
    if (hit.target.objectKind === 'edge') {
      logConnectEnd(sourcePath, null, '', false, 'edge_target')
      return
    }

    const targetPath: StarMapTargetPath = buildTargetPathForHost(this.rootStarmapId, [], {
      scenePath: hit.target.scenePath,
      starmapId: hit.target.starmapId,
      kind: hit.target.objectKind === 'embed' ? 'embed' : 'node',
      itemId: hit.target.objectId
    })

    // 宿主由 Core 决定：两条从根星图出发的绝对端点路径交给 Core，
    // 自环 / 不可解析 / 不同根星图都会被 Core 拒绝。平台端不再算最近公共祖先。
    if (this.bridge === null) {
      logConnectEnd(sourcePath, targetPath, '', false, 'no_bridge')
      return
    }
    const planEnvelope = this.bridge.planStarMapCrossLayerConnection(sourcePath, targetPath)
    if (!planEnvelope.success || !planEnvelope.data) {
      logConnectEnd(sourcePath, targetPath, '', false, 'core_plan_failed')
      return
    }
    const plan = planEnvelope.data

    // 边只能落在宿主 Scene 上：把两条相对宿主的端点路径交给它去写 Core
    const hostHandle: StarMapSceneNode | null = this.findSceneHandle(plan.hostSegments)
    if (hostHandle === null || hostHandle.starmapId !== plan.hostStarmapId) {
      logConnectEnd(sourcePath, targetPath, plan.hostStarmapId, false, 'no_host_scene')
      return
    }
    // 必须 await：诊断要能区分"递归命中没找到目标"和"路径算出来了但 Core 拒绝"，
    // 不等结果的话 connect_end 只会在取消路径上被写到（#816 复审第 6 条）。
    // 保持候选通道直到保存完成；异步收尾只清理自己这次手势的预览。
    if (this.previewHost === hostHandle) this.previewHost = null
    try {
      const created: boolean = await hostHandle.createEdgeBetween(plan.from, plan.to, candidateId)
      logConnectEnd(sourcePath, targetPath, plan.hostStarmapId, created, created ? '' : 'core_failed')
    } finally {
      hostHandle.previewEdge(null, null, candidateId)
    }
  }

  private isSamePath(a: StarMapPathSegment[], b: StarMapPathSegment[]): boolean {
    if (a.length !== b.length) {
      return false
    }
    for (let i = 0; i < a.length; i++) {
      if (a[i].type !== b[i].type || a[i].instanceId !== b[i].instanceId || a[i].nodeId !== b[i].nodeId) {
        return false
      }
    }
    return true
  }

  /**
   * 连线收尾：只有在全局状态**仍然**是我发起的 connect 时才落边并清空 tracker。
   *
   * 第二根手指落下后根 Scene 会把全局状态切成 pinch，这时旧 connect 的
   * onActionEnd / onActionCancel 只准清自己的预览，不准碰全局 tracker，
   * 否则刚认领的双指缩放会被一起清掉（#816）。
   */
  private finishOwnedConnect() {
    const state: GestureState = this.gestureTracker.getState()
    if (state.mode === 'connect' && this.gestureTracker.isConnectOwnedByScene(this.scenePath)) {
      // 终点在根坐标系里做递归命中，父子跨层的边由最近公共祖先那张图承接
      void this.finishConnect(this.previewLineTo.x, this.previewLineTo.y)
      this.gestureTracker.reset()
    } else {
      // 已被 pinch 接管：不动全局，但要把这条 connect 的结束边界补上
      this.closeSupersededConnectIfNeeded()
    }
    this.clearConnectVisualState()
  }

  /**
   * 连线被**新手势接管**（这里只可能是 pinch）时，补齐这条 connect 的结束边界日志。
   *
   * #816 要求 connect_begin / connect_end 成对出现。真机上会出现这样的时序：
   * beginConnect → logConnectBegin → 第二根手指落下 → beginPinch → 旧 connect 的
   * onActionEnd / onActionCancel 晚到。此时 clearIfOwnedBy('connect') 返回 false，
   * 只清预览不打日志，诊断包里就只剩一个没有下文的 connect_begin，下一次看诊断
   * 分不清是"连线卡死"还是"被新手势接管"。
   *
   * 这里刻意和"能不能清新 tracker"分成两件事：
   * - 接管后**绝不能** reset 当前的 pinch，那会把刚认领的缩放一起清掉。
   * - 但"不碰 tracker"不等于"不能给自己这条旧连线写结束日志"。
   *
   * 记完立刻把 connectSourcePath 置空，保证同一次 connect 只记一条；
   * 迟到的 End 和 Cancel 都可能到达，只该有一条。
   */
  private closeSupersededConnectIfNeeded() {
    const sourcePath: StarMapTargetPath | null = this.connectSourcePath
    if (sourcePath === null) {
      return
    }
    if (this.gestureTracker.getState().mode !== 'pinch') {
      return
    }
    this.connectSourcePath = null
    logConnectEnd(sourcePath, null, '', false, 'superseded_by_pinch')
  }

  /**
   * 连线被**取消**（触摸被系统取消，不是抬手）时的收尾。
   *
   * 取消时如果全局仍然是自己发起的 connect，必须把 tracker 清回 idle ——
   * 否则 tracker 会卡在 connect，后续别层手势会因为"不是 idle、owner 也不是我"
   * 被全部挡住。已经被 pinch 接管时 clearIfOwnedBy 返回 false，只清旧预览。
   *
   * 边界日志：清掉 connectSourcePath 之前先取快照。真机上系统把手势 Cancel 掉时，
   * 诊断包里原本只会有 connect_begin 后面接一个 connect_end 也看不到的空洞，
   * 分不清是程序卡死、事件没回来，还是系统正常取消。这里补一条 cancelled 记录。
   * 被 pinch 接管时改为补 superseded_by_pinch：同样要成对，但只记边界，不动全局
   * tracker（当前跑的是 pinch，reset 它等于把刚认领的缩放清掉）。
   */
  private cancelOwnedConnect() {
    const sourcePath: StarMapTargetPath | null = this.connectSourcePath
    const cancelledOwnConnect: boolean = this.gestureTracker.clearIfOwnedBy('connect', this.scenePath)
    if (cancelledOwnConnect && sourcePath !== null) {
      logConnectEnd(sourcePath, null, '', false, 'cancelled')
    } else {
      // 已被 pinch 接管：只补旧 connect 的结束日志，不碰全局 tracker
      this.closeSupersededConnectIfNeeded()
    }
    this.clearConnectVisualState()
  }

  /**
   * 只清连线预览的本地痕迹（起点路径、预览画布、菜单标记）。
   * 这里刻意不碰 gestureTracker：手势可能已经被 pinch 接管。
   */
  private clearConnectVisualState() {
    this.clearRoutedPreview()
    this.previewEdgeId = ''
    this.connectSourcePath = null
    this.connectSourceId = ''
    this.deactivatePreviewCanvas()
    this.gestureMode = 'idle'
    this.showNodeMenu = false
    this.nodeMenuNodeId = ''
  }

  /**
   * 单指拖动画布的收尾。
   *
   * 分两件事看：
   * - 「清不清全局 tracker」需要看 ownership。beginPinch 会把 ownerScenePath
   *   也写成归属层，同一层的旧 pan 到这里 isOwnedByScene 仍是 true，所以光靠
   *   owner 判断挡不住，必须靠 clearIfOwnedBy 的 mode 核对（#816）。
   * - 「本层 UI 状态收不收」不看 ownership。旧 handler 已经结束了，本地
   *   gestureMode 没有任何理由继续停在 panCanvas，否则全局是 pinch、本地还是
   *   panCanvas，两边分叉。
   */
  private finishOwnedPan() {
    // gestureMode 可能在拖动对象途中被同层 panCanvas 改写；若拖动节流仍挂着，
    // 这里也补一次最终几何落定，不能把节点/子图停在中间位置。
    this.finishDragGeometry()
    this.panActive = false
    this.gestureTracker.clearIfOwnedBy('panCanvas', this.scenePath)
    this.gestureMode = 'idle'
  }

  private clearDragGeometryTimer(): void {
    if (this.dragGeometryTimerId !== -1) {
      clearTimeout(this.dragGeometryTimerId)
      this.dragGeometryTimerId = -1
    }
  }

  /** 换图 / 换路由 / 离页时丢弃未执行的拖动节流，并让下一次拖动首帧立即落定。 */
  private resetDragGeometry(): void {
    this.clearDragGeometryTimer()
    this.dragGeometryDirty = false
    this.dragGeometryActive = false
    this.lastDragGeometryMs = 0
  }

  /**
   * 拖动中间帧：位置布局立即更新，几何/路由/保留层按固定间隔节流。
   * 手势结束或取消时由 finishDragGeometry 强制补齐最后一帧。
   */
  private requestDragGeometry(): void {
    this.dragGeometryActive = true
    this.dragGeometryDirty = true
    const now: number = Date.now()
    const elapsed: number = now - this.lastDragGeometryMs
    if (this.lastDragGeometryMs === 0 || elapsed >= DRAG_GEOMETRY_INTERVAL_MS) {
      this.flushDragGeometry()
      return
    }
    if (this.dragGeometryTimerId !== -1) return
    this.dragGeometryTimerId = setTimeout((): void => {
      this.dragGeometryTimerId = -1
      this.flushDragGeometry()
    }, DRAG_GEOMETRY_INTERVAL_MS - elapsed)
  }

  private flushDragGeometry(): void {
    if (!this.dragGeometryDirty) return
    this.dragGeometryDirty = false
    this.lastDragGeometryMs = Date.now()
    this.recomputeGeometry(false, true)
  }

  private finishDragGeometry(): void {
    if (!this.dragGeometryActive) return
    this.dragGeometryActive = false
    this.dragGeometryDirty = false
    this.clearDragGeometryTimer()
    // 下一次拖动不应被上一次收尾的节流窗口延后首帧。
    this.lastDragGeometryMs = 0
    // 抬手/取消时基于最新 authored 坐标做一次精确重建：
    // 保存、快照和递归命中都必须看到最终位置与边路由。
    this.recomputeGeometry(true)
  }

  /**
   * 移动节点 / 移动 Embed 的收尾。
   *
   * 只有 mode 和操作对象都还是自己时才落盘；被 pinch 接管时不落盘也不清全局。
   * 本层 gestureMode 一定要收回 idle，理由同 finishOwnedPan。
   */
  private finishOwnedMove(moveMode: StarMapGestureMode, itemId: string, saveFn: () => void) {
    const state: GestureState = this.gestureTracker.getState()
    const owns: boolean = state.mode === moveMode && state.activeItemId === itemId &&
      this.gestureTracker.isActiveItemInScene(this.scenePath)
    this.panActive = false
    if (owns) {
      saveFn()
      this.gestureTracker.reset()
    }
    this.gestureMode = 'idle'
  }

  /**
   * Node 上那个 PanGesture 的收尾入口。
   *
   * 这一个 handler 有两条起手路径：菜单选了"移动"走 moveNode，否则走 panCanvas
   * 拖画布。结束时不能再固定当成 moveNode 收 —— 真走的是 panCanvas 时
   * finishOwnedMove('moveNode', ...) 会 owns=false，tracker 就永远卡在 panCanvas，
   * 之后别层交互全被"不是 idle、owner 也不是我"挡住。
   *
   * 分流看**本层**的 gestureMode，不用当前全局 mode：全局可能已经被 pinch 接管，
   * 那时读全局只会猜不出"当初这个 handler 走的是哪条路"。本层 gestureMode 才是
   * 起手时自己写下的，是唯一可靠的来源（#816）。
   */
  private finishNodePan(nodeId: string, cancelled: boolean) {
    if (this.gestureMode === 'moveNode') {
      this.finishDragGeometry()
      this.finishOwnedMove('moveNode', nodeId, cancelled ? () => {} : () => {
        void this.saveNodePosition(nodeId)
      })
      return
    }
    this.finishOwnedPan()
  }

  /** Embed 上那个 PanGesture 的收尾入口，分流理由同 finishNodePan。 */
  private finishEmbedPan(embedInstanceId: string, cancelled: boolean) {
    if (this.gestureMode === 'moveEmbed') {
      this.finishDragGeometry()
      this.finishOwnedMove('moveEmbed', embedInstanceId, cancelled ? () => {} : () => {
        void this.saveEmbedPosition(embedInstanceId)
      })
      return
    }
    this.finishOwnedPan()
  }

  /**
   * Issue #988：星图 CRUD 是异步 bridge 写入。附近设备同步提交前必须等这些
   * 在途写入落盘；提交期间新的星图写入也不能插进合并中间。这里用统一包装
   * 记录 pendingWrites，失败也保证 endWrite。
   */
  private async withPeerWriteBarrier<T>(action: () => Promise<T>): Promise<T> {
    const barrier: StarMapSyncBarrier = StarMapSyncBarrier.getInstance()
    await barrier.beginWrite()
    try {
      return await action()
    } finally {
      barrier.endWrite()
    }
  }

  /**
   * 落一条边：通过 bridge 的星图 CRUD API 写回**宿主 Scene**的图。
   *
   * 端点路径已经由 Core 的 plan_cross_layer_connection 换算成相对本 Scene，
   * 所以这里直接透传，
   * 不再做任何坐标或层级判断。边一定存进宿主那张图，这是 Core 的既有语义
   * （facade/starmap_ops/graph.rs::add_starmap_edge 把边写进 starmap_id 自己的图）。
   */
  async createEdgeBetween(from: StarMapTargetPath, to: StarMapTargetPath, edgeId: string): Promise<boolean> {
    const bridge: IWriterCoreBridge | null = this.bridge
    if (!bridge) {
      return false
    }
    const result = await this.withPeerWriteBarrier(
      async () => bridge.addStarMapEdge(this.starmapId, from, to, 'RelatedTo', null, edgeId))
    if (result.success && result.data) {
      this.noteStarMapActivity()
      // 成功分支必须留痕：Issue #813 的诊断包里只有 create_starmap_child_embed，
      // 无法判断是"没画线"还是"画了线但没落库"。这条日志同时覆盖普通节点和 Embed 端点。
      hilog.info(
        0x0000, 'StarMapScene',
        `createEdge ok: starmapId=${this.starmapId}, edgeId=${result.data.id}`
      )
      if (this.graph) {
        this.graph = {
          assetBindings: this.graph.assetBindings,
          packageRevision: this.graph.packageRevision,
          schemaVersion: this.graph.schemaVersion,
          starmapId: this.graph.starmapId,
          nodes: this.graph.nodes,
          edges: [...this.graph.edges, result.data],
          embeds: this.graph.embeds,
          links: this.graph.links
        }
        this.recomputeGeometry()
      }
      this.onCreateEdge(this.scenePath, this.starmapId, from.target.nodeId ?? '', to.target.nodeId ?? '')
      return true
    }
    hilog.error(0x0000, 'StarMapScene', `createEdge failed: ${result.errorCode}, ${result.userMessage}`)
    return false
  }

  /**
   * 保存节点位置：只移动画布实例，走独立命令。
   * 使用 this.starmapId。
   *
   * #1060：位置属于画布实例，命令只带 position + expectedInstanceRevision
   * （node.updatedAt）；共享内容 revision 由内容编辑命令负责，这里不碰。
   */
  async saveNodePosition(nodeId: string) {
    const ln = this.getPlatformLayoutNode(nodeId)
    const bridge: IWriterCoreBridge | null = this.bridge
    if (!ln || !bridge) return
    const graph: StarMapGraph | null = this.graph
    const node: StarMapNode | undefined = graph !== null
      ? graph.nodes.find((item: StarMapNode) => item.id === nodeId)
      : undefined
    if (node === undefined) {
      hilog.error(0x0000, 'StarMapScene', `saveNodePosition: node not in graph: ${nodeId}`)
      return
    }
    hilog.info(0x0000, 'StarMapScene', `saveNodePosition: ${nodeId} → (${ln.x}, ${ln.y})`)
    const result = await this.withPeerWriteBarrier(
      async () => bridge.moveStarMapNode(this.starmapId, nodeId,
        { x: ln.x, y: ln.y }, node.updatedAt))
    if (!result.success) {
      hilog.error(0x0000, 'StarMapScene', `saveNodePosition failed: ${result.errorCode ?? ''}, ${result.userMessage}`)
    } else {
      this.noteStarMapActivity()
      // 用 Core 写回的节点刷新本地实例 revision（updatedAt）和 position，
      // 否则下一次拖动还拿旧 revision，会被 Core 当成并发冲突拒绝。
      const updated: StarMapNode | undefined = result.data
      const graphAfter: StarMapGraph | null = this.graph
      if (updated !== undefined && graphAfter !== null) {
        this.graph = {
          assetBindings: graphAfter.assetBindings,
          packageRevision: graphAfter.packageRevision,
          schemaVersion: graphAfter.schemaVersion,
          starmapId: graphAfter.starmapId,
          nodes: graphAfter.nodes.map((item: StarMapNode) => item.id === nodeId ? updated : item),
          edges: graphAfter.edges,
          embeds: graphAfter.embeds,
          links: graphAfter.links
        }
      }
    }
    this.onMoveNode(this.scenePath, this.starmapId, nodeId, { x: ln.x, y: ln.y })
  }

  // ─── 节点编辑（#984） ───

  /** 节点编辑的稳定 key：同一 nodeId 在不同 Scene 里是不同对象。 */
  private nodeEditKey(nodeId: string): string {
    return `${describeScenePath(this.scenePath)}#${nodeId}`
  }

  /** 当前是否正在编辑这个节点（#984：编辑期间节点卡片让出画布手势）。 */
  private isEditingNode(nodeId: string): boolean {
    return this.inlineEditingKey === this.nodeEditKey(nodeId)
  }

  /** 普通节点可编辑的正文：empty / inline 有正文区；引用型内容只改名称。 */
  private canEditNodeBody(node: StarMapNode): boolean {
    return node.content.type === 'empty' || node.content.type === 'inline'
  }

  /**
   * 卡片正文预览文本（#984）：只读 inline / empty 的 body，完整正文仍在 Core。
   * 这里不做 trim、不折叠空行；换行和连续空行原样交给 Text。
   */
  private nodePreviewBody(node: StarMapNode): string {
    if (node.content.type === 'inline' || node.content.type === 'empty') {
      return nodeCardPreviewText(node.content.body ?? '')
    }
    return ''
  }

  /**
   * 节点卡片文字的真实排版高度（vp，#984）。
   *
   * 必须和 `StarMapNodeItem` 里的 Text 使用同一套字号 / 行高 / 最大行数 / 字重，
   * 再交给 ArkUI 的 MeasureUtils 排版。布局、命中、边端点、概览都读这份结果，
   * 不再按字符宽度估算行数。
   */
  private nodeTextHeightMeasure(): NodeTextHeightMeasure {
    return starMapCardTextMeasure(this.getUIContext())
  }

  /**
   * 用标题 + 正文构造 inline 内容（#984）。
   *
   * 保留原 summary 与引用字段；type 字段是 Core JSON 的判别式（不是 kind）。
   * body 原样写入，绝不 trim。
   */


  /**
   * 打开节点编辑对话框（#984）：双击节点或节点菜单"编辑节点"进入。
   *
   * 对话框挂在窗口层级，文字控件独占触摸 / 键盘；Scene 里的卡片手势在
   * `inlineEditingKey` 非空时让位，关闭后恢复。
   * chapterRef / entityRef 只显示名称输入，不编辑也不发送 content。
   */
  private openNodeEditDialog(nodeId: string) {
    if (!this.graph) {
      return
    }
    const node: StarMapNode | undefined = this.graph.nodes.find((item: StarMapNode) => item.id === nodeId)
    if (node === undefined) {
      return
    }
    // 从长按菜单进入时，菜单的 nodeMenu 手势直接收掉，避免对话框和菜单抢触摸。
    this.showNodeMenu = false
    if (this.gestureTracker.clearIfOwnedBy('nodeMenu', this.scenePath)) {
      this.gestureMode = 'idle'
    }
    this.inlineEditingKey = this.nodeEditKey(nodeId)
    const canEditBody: boolean = this.canEditNodeBody(node)
    const content: ComponentContent<StarMapNodeEditDialogArgs> = createStarMapNodeEditDialogContent(
      this.getUIContext(),
      {
        initialTitle: node.title,
        initialBody: canEditBody ? (node.content.body ?? '') : '',
        showBody: canEditBody,
        onSave: async (title: string, body: string): Promise<string | null> => {
          // 保存成功由对话框关闭；失败把错误带回对话框，输入草稿保持不变。
          const result: StarMapNodeSaveResult =
            await this.saveNodeEdits(nodeId, title, body, canEditBody)
          return result.success ? null : result.message
        },
        onCancel: () => {
          this.closeNodeEditDialog()
        }
      }
    )
    // 先把新内容登记为当前对话框，再关旧的：旧对话框的 onDidDisappear 看到
    // nodeEditDialogContent 已经不是自己，就不会把新编辑态和 inlineEditingKey 清掉。
    const previous: ComponentContent<StarMapNodeEditDialogArgs> | null = this.nodeEditDialogContent
    this.nodeEditDialogContent = content
    if (previous !== null) {
      this.getUIContext().getPromptAction().closeCustomDialog(previous)
    }
    this.getUIContext().getPromptAction().openCustomDialog(content, {
      alignment: DialogAlignment.Center,
      maskColor: '#80000000',
      // 保存期间不能让点击遮罩把对话框和草稿一起带走；退出必须走取消/保存。
      autoCancel: false,
      onDidDisappear: () => {
        if (this.nodeEditDialogContent === content) {
          this.nodeEditDialogContent = null
          this.inlineEditingKey = ''
        }
      }
    })
  }

  /** 关闭节点编辑对话框并恢复画布手势（#984）。 */
  private closeNodeEditDialog() {
    if (this.nodeEditDialogContent !== null) {
      this.getUIContext().getPromptAction().closeCustomDialog(this.nodeEditDialogContent)
      this.nodeEditDialogContent = null
    }
    this.inlineEditingKey = ''
  }

  /**
   * 保存节点名称 / 正文（#984）。
   *
   * - 名称与正文分别更新：只有正文确实变化才发 `content: { type: 'inline', summary, body }`，
   *   只改名称只发 title；body 不 trim；
   * - chapterRef / entityRef：只发 title，content 字段保持 undefined，
   *   绝不会被覆盖成 inline。
   * 返回 {success,message}：失败由对话框保留草稿并展示 message。
   * 成功后优先采用 Core 返回的更新后节点，更新本地 graph 并重算几何；
   * 卡片高度会随正文行数变化，所以必须重新布局，不能只改文字。
   */
  async saveNodeEdits(
    nodeId: string,
    title: string,
    body: string,
    editContent: boolean
  ): Promise<StarMapNodeSaveResult> {
    const bridge: IWriterCoreBridge | null = this.bridge
    if (!this.graph || !bridge) {
      return { success: false, message: '星图尚未加载，暂时无法保存' }
    }
    const node: StarMapNode | undefined = this.graph.nodes.find((item: StarMapNode) => item.id === nodeId)
    if (node === undefined) {
      return { success: false, message: '节点不存在，保存失败' }
    }
    const trimmedTitle: string = title.trim()
    if (trimmedTitle.length === 0) {
      return { success: false, message: '名称不能为空' }
    }
    const patch: StarMapNodeUpdatePatch | null = makeStarMapNodeEditPatch(node, title, body, editContent)
    if (patch === null) return { success: true, message: '' }
    const nextContent: StarMapNodeContent = patch.content ?? node.content
    const bodyChanged: boolean = patch.content !== undefined
    const result = await this.withPeerWriteBarrier(
      async () => bridge.updateStarMapNodeDefinition(this.starmapId, nodeId, patch))
    if (!result.success) {
      hilog.error(0x0000, 'StarMapScene',
        `saveNodeEdits failed: ${nodeId}, ${result.errorCode ?? ''}, ${result.userMessage}`)
      return {
        success: false,
        message: result.userMessage ?? '保存失败，请重试'
      }
    }
    this.noteStarMapActivity()
    // await 之后重新取图：期间 Scene 可能已经被父层移除 / 换图。
    if (!this.graph) {
      return { success: false, message: '星图已切换，保存未完成' }
    }
    const currentGraph: StarMapGraph = this.graph
    const updated: StarMapNode = result.data !== undefined && result.data !== null
      ? result.data
      : {
        id: node.id,
        assetId: node.assetId,
        title: trimmedTitle,
        kind: node.kind,
        payload: node.payload,
        content: nextContent,
        anchors: node.anchors,
        portal: node.portal,
        position: node.position,
        style: node.style,
        provenance: node.provenance,
        createdAt: node.createdAt,
        updatedAt: node.updatedAt,
        definitionRevision: node.definitionRevision
      }
    const nextNodes: StarMapNode[] = currentGraph.nodes.map((item: StarMapNode) => {
      return item.id === nodeId ? updated : item
    })
    // 本地 graph.nodes 的 position 可能落后于平台布局（移动落盘只更新了平台矩形），
    // 重建布局前先把仍在本 Scene 里的节点位置同步回布局坐标，避免编辑一个节点时
    // 其它刚移动过的卡片被旧 position 拉回去。
    const syncedNodes: StarMapNode[] = nextNodes.map((item: StarMapNode) => {
      const layoutNode: PlatformLayoutNode | undefined =
        this.platformLayoutNodes.find((ln: PlatformLayoutNode) => ln.nodeId === item.id)
      if (layoutNode !== undefined) {
        item.position = { x: layoutNode.x, y: layoutNode.y }
      }
      return item
    })
    this.graph = {
      assetBindings: currentGraph.assetBindings,
      packageRevision: currentGraph.packageRevision,
      schemaVersion: currentGraph.schemaVersion,
      starmapId: currentGraph.starmapId,
      nodes: syncedNodes,
      edges: currentGraph.edges,
      embeds: currentGraph.embeds,
      links: currentGraph.links
    }
    this.platformLayoutNodes = buildFreeformLayout(syncedNodes, this.nodeTextHeightMeasure())
    this.recomputeGeometry()
    // 卡片高度变了：子 Scene 里还要重新塞回父 Embed 的安全区（根 Scene 无局部 fit）。
    this.refitAfterContentAdded()
    hilog.info(0x0000, 'StarMapScene',
      `saveNodeEdits ok: ${nodeId}, title=${trimmedTitle}, content=${bodyChanged ? 'inline' : 'unchanged'}`)
    return { success: true, message: '' }
  }

  /**
   * 保存 Embed 位置：通过 bridge 的 Embed update API 写回。
   * 使用 this.starmapId。
   *
   * #821：布局节点里的 x/y 现在就是 authored position 本身（`buildEmbedLayoutNodes`
   * 直接读 embed.position，尺寸恒为基准直径），所以直接写回，不需要任何反解。
   * 用户捏合相机不会走到这里 —— 缩放只改显示变换，不改这里的任何一个数字。
   */
  async saveEmbedPosition(embedId: string) {
    const ln = this.getPlatformLayoutNode(embedId)
    const bridge: IWriterCoreBridge | null = this.bridge
    if (!ln || !bridge) return
    hilog.info(0x0000, 'StarMapScene',
      `saveEmbedPosition: ${embedId} → authored(${ln.x}, ${ln.y})`)
    const result = await this.withPeerWriteBarrier(
      async () => bridge.updateStarMapEmbed(this.starmapId, embedId,
        { x: ln.x, y: ln.y }))
    if (!result.success) {
      hilog.error(0x0000, 'StarMapScene', `saveEmbedPosition failed: ${result.errorCode ?? ''}, ${result.userMessage}`)
    } else {
      this.noteStarMapActivity()
    }
    this.onMoveEmbed(this.scenePath, this.starmapId, embedId, { x: ln.x, y: ln.y })
  }

  /**
   * 执行新建节点：通过 bridge API 创建，使用 this.starmapId。
   * 标题由窗口层级的对话框通过参数传入。
   *
   * 新建点同样要过安全区（#818 复审）：在子星图边缘长按新建，菜单锚点虽然在圆内，
   * 但整块文字卡片可能已经伸出圆外被 clip 掉；存进 Core 的也必须是夹好的坐标。
   * #984：卡片宽高按标题 / 正文实测，不再用固定 160×80。
   */
  async performCreateNode(title: string) {
    const trimmed: string = title.trim()
    if (trimmed.length === 0) return
    const bridge: IWriterCoreBridge | null = this.bridge
    if (!bridge) return
    const candidate = this.createMenuCanvasPosition
    // #984：新建节点是文字卡片，安全区 clamp 用与布局 / UI 同一份标题 + 正文度量，
    // 不能再拿固定的 DEFAULT_NODE_WIDTH / DEFAULT_NODE_HEIGHT 去夹。
    const cardMetrics: StarMapNodeCardMetrics =
      measureStarMapNodeCardByContent(trimmed, null, this.nodeTextHeightMeasure())
    const clampedNode = this.clampItemToLocalSafeArea(candidate.x, candidate.y,
      cardMetrics.width, cardMetrics.height)
    const position: StarMapPoint = {
      x: clampedNode.x,
      y: clampedNode.y
    }
    const result = await this.withPeerWriteBarrier(
      async () => bridge.addStarMapNode(this.starmapId, trimmed, 'Custom', position))
    if (result.success && result.data) {
      this.noteStarMapActivity()
      if (this.graph) {
        this.graph = {
          assetBindings: this.graph.assetBindings,
          packageRevision: this.graph.packageRevision,
          schemaVersion: this.graph.schemaVersion,
          starmapId: this.graph.starmapId,
          nodes: [...this.graph.nodes, result.data],
          edges: this.graph.edges,
          embeds: this.graph.embeds,
          links: this.graph.links
        }
        this.platformLayoutNodes = buildFreeformLayout(this.graph.nodes, this.nodeTextHeightMeasure())
        this.recomputeGeometry()
        // 子层新增内容后重算 local fit：空子星图首次 fitView 时没有内容，fitScale = 1，
        // 新建的节点 / 子星图会大过当前安全区。全局相机不受影响（#818 复审）
        this.refitAfterContentAdded()
      }
      this.selectItem('node', result.data.id)
      this.onCreateNode(this.scenePath, this.starmapId, trimmed, position)
      logCreateResult('create_node', describeScenePath(this.scenePath), this.starmapId,
        trimmed, position.x, position.y, true, `id=${result.data.id}`)
    } else {
      hilog.error(0x0000, 'StarMapScene', `addStarMapNode failed: ${result.errorCode}, ${result.userMessage}`)
      logCreateResult('create_node', describeScenePath(this.scenePath), this.starmapId,
        trimmed, position.x, position.y, false, `${result.errorCode}, ${result.userMessage}`)
    }
  }

  /**
   * 执行新建子星图：通过 bridge API 创建，使用 this.starmapId。
   * 标题由窗口层级的对话框通过参数传入。
   *
   * 新建点同样要过安全区（#818 复审）：二级子星图直径就是 DEFAULT_EMBED_DIAMETER，
   * 在父圆边缘直接出生会大到顶满父圆甚至被裁掉，必须夹进圆内接正方形并让 local fit 缩小。
   */
  async performCreateEmbed(title: string) {
    const trimmed: string = title.trim()
    if (trimmed.length === 0) return
    const bridge: IWriterCoreBridge | null = this.bridge
    if (!bridge) return
    const candidate = this.createMenuCanvasPosition
    // 新建子星图的位置是 **authored 口径**（Core 的 embed.position 定义就是
    // "DEFAULT_EMBED_DIAMETER 方框的左上角"），而 #821 之后布局矩形和
    // authored position 是同一份坐标（不再有派生显示矩形），所以 clamp 用基准直径即可。
    const clampedEmbed = this.clampItemToLocalSafeArea(candidate.x, candidate.y,
      DEFAULT_EMBED_DIAMETER, DEFAULT_EMBED_DIAMETER)
    const position: StarMapPoint = {
      x: clampedEmbed.x,
      y: clampedEmbed.y
    }
    const result = await this.withPeerWriteBarrier(
      async () => bridge.createStarmapChildEmbed(this.starmapId, trimmed, position))
    if (result.success && result.data) {
      this.noteStarMapActivity()
      if (this.graph) {
        this.graph = {
          assetBindings: this.graph.assetBindings,
          packageRevision: this.graph.packageRevision,
          schemaVersion: this.graph.schemaVersion,
          starmapId: this.graph.starmapId,
          nodes: this.graph.nodes,
          edges: this.graph.edges,
          embeds: [...this.graph.embeds, result.data.embed],
          links: this.graph.links
        }
        this.embedLayoutNodes = buildEmbedLayoutNodes(this.graph.embeds)
        this.recomputeGeometry()
        // 子层新增内容后重算 local fit，让整棵子内容重新塞进父圆的安全区（#818 复审）
        this.refitAfterContentAdded()
      }
      this.onCreateEmbed(this.scenePath, this.starmapId, trimmed, position)
      logCreateResult('create_embed', describeScenePath(this.scenePath), this.starmapId,
        trimmed, position.x, position.y, true, `instanceId=${result.data.embed.instanceId}`)
    } else {
      hilog.error(0x0000, 'StarMapScene', `createStarmapChildEmbed failed: ${result.errorCode ?? 'unknown'}`)
      logCreateResult('create_embed', describeScenePath(this.scenePath), this.starmapId,
        trimmed, position.x, position.y, false, `${result.errorCode ?? 'unknown'}`)
    }
  }

  // ─── 窗口层级对话框 ───

  /**
   * 打开标题输入对话框。
   * 对话框挂在窗口层级（openCustomDialog），所以不会被圆形 Embed 的 clip(true) 裁掉。
   * 连续点击时先关掉旧对话框，避免叠多层。
   */
  private openCreateDialog(args: CreateTitleDialogArgs, isEmbedDialog: boolean) {
    const content: ComponentContent<CreateTitleDialogArgs> = createTitleDialogContent(this.getUIContext(), args)
    if (isEmbedDialog) {
      if (this.createEmbedDialogContent !== null) {
        this.getUIContext().getPromptAction().closeCustomDialog(this.createEmbedDialogContent)
      }
      this.createEmbedDialogContent = content
    } else {
      if (this.createNodeDialogContent !== null) {
        this.getUIContext().getPromptAction().closeCustomDialog(this.createNodeDialogContent)
      }
      this.createNodeDialogContent = content
    }
    // openCustomDialog 的 ComponentContent 版本完全跟随内容样式（等价 customStyle=true），
    // 对话框本身不画背景，遮罩由 maskColor 控制。
    this.getUIContext().getPromptAction().openCustomDialog(content, {
      alignment: DialogAlignment.Center,
      maskColor: '#80000000',
      autoCancel: true,
      onDidDisappear: () => {
        if (this.createNodeDialogContent === content) {
          this.createNodeDialogContent = null
        }
        if (this.createEmbedDialogContent === content) {
          this.createEmbedDialogContent = null
        }
      }
    })
  }

  /** 关闭本 Scene 打开的所有对话框（Scene 消失时也调用）。 */
  private closeCreateDialogs() {
    if (this.createNodeDialogContent !== null) {
      this.getUIContext().getPromptAction().closeCustomDialog(this.createNodeDialogContent)
      this.createNodeDialogContent = null
    }
    if (this.createEmbedDialogContent !== null) {
      this.getUIContext().getPromptAction().closeCustomDialog(this.createEmbedDialogContent)
      this.createEmbedDialogContent = null
    }
  }

  /** 打开新建节点对话框。 */
  private openCreateNodeDialog() {
    this.openCreateDialog({
      title: '新建节点',
      placeholder: '请输入节点名称',
      onConfirm: (title: string) => {
        this.closeCreateDialogs()
        void this.performCreateNode(title)
      },
      onCancel: () => {
        this.closeCreateDialogs()
      }
    }, false)
  }

  /** 打开新建子星图对话框。 */
  private openCreateEmbedDialog() {
    this.openCreateDialog({
      title: '新建子星图',
      placeholder: '请输入子星图名称',
      onConfirm: (title: string) => {
        this.closeCreateDialogs()
        void this.performCreateEmbed(title)
      },
      onCancel: () => {
        this.closeCreateDialogs()
      }
    }, true)
  }

  // ─── 画布绘制 ───

  onThemeChanged(): void {
    this.retainedSurface.setColors(this.themeConfig.colors)
  }

  /** 正式画布和概览共用布局、走线和命中几何。 */
  private updateRetainedScene(renders: PlatformEdgeRender[]): void {
    const selectionId: string = renders.find((edge: PlatformEdgeRender): boolean =>
      this.selectionState.isSelected(this.scenePath, 'edge', edge.edgeId))?.edgeId ?? ''
    const active: boolean = this.isCameraScene()
    const overviewUnit: number = active ? 1 : 1 / this.boxScale()
    const nodes: StarMapNode[] = active ? this.graph?.nodes ?? [] : []
    const nodeSelected: string = nodes.find((node: StarMapNode): boolean => this.isNodeSelected(node.id))?.id ?? ''
    if (renders !== this.retainedRenders || this.nodeRects !== this.retainedRects ||
        selectionId !== this.retainedEdgeSelected || nodeSelected !== this.retainedNodeSelected ||
        this.routedPreviewId !== this.retainedPreview || overviewUnit !== this.retainedOverviewUnit) {
      this.retainedRenders = renders
      this.retainedRects = this.nodeRects
      this.retainedEdgeSelected = selectionId
      this.retainedNodeSelected = nodeSelected
      this.retainedPreview = this.routedPreviewId
      this.retainedOverviewUnit = overviewUnit
      const bounds: ContentBounds | null = computeContentBounds(this.nodeRects)
      // 包含走线的拐点；节点外的路径仍由父入口的圆形 clip 裁剪。
      let left: number = bounds?.minX ?? 0
      let top: number = bounds?.minY ?? 0
      let right: number = left + (bounds?.width ?? 0)
      let bottom: number = top + (bounds?.height ?? 0)
      for (const edge of renders) {
        for (const point of edge.points) {
          left = Math.min(left, point.x)
          top = Math.min(top, point.y)
          right = Math.max(right, point.x)
          bottom = Math.max(bottom, point.y)
        }
        if (active && edge.label !== null && edge.label.length > 0) {
          left = Math.min(left, edge.labelPoint.x - edge.labelWidth / 2 - 4)
          right = Math.max(right, edge.labelPoint.x + edge.labelWidth / 2 + 4)
          top = Math.min(top, edge.labelPoint.y - edge.labelHeight / 2 - 4)
          bottom = Math.max(bottom, edge.labelPoint.y + edge.labelHeight / 2 + 4)
        }
      }
      const origin: PlatformPoint = { x: left - 4 * overviewUnit, y: top - 4 * overviewUnit }
      this.retainedOrigin = origin
      const toLocal = (point: PlatformPoint): RetainedPoint => ({ x: point.x - origin.x, y: point.y - origin.y })
      const edges: RetainedEdge[] = renders.map((edge: PlatformEdgeRender): RetainedEdge => ({
        points: edge.points.map(toLocal),
        dashed: edge.edgeId === this.routedPreviewId || edge.kind === 'DependsOn' || edge.kind === 'ConflictsWith',
        emphasis: edge.edgeId === selectionId || edge.edgeId === this.routedPreviewId
      }))
      const cards: RetainedCard[] = []
      const labels: RetainedLabel[] = []
      if (active) {
        const definitions: Map<string, StarMapNode> = new Map<string, StarMapNode>()
        for (const node of nodes) definitions.set(node.id, node)
        for (const rect of this.nodeRects) {
          const node: StarMapNode | undefined = definitions.get(rect.nodeId)
          if (node === undefined) continue
          cards.push({ id: node.id, x: rect.x - origin.x, y: rect.y - origin.y, width: rect.width,
            height: rect.height, selected: node.id === nodeSelected, accent: starmapNodeColor(node.kind),
            title: nodeCardPreviewText(node.title), body: this.nodePreviewBody(node) })
        }
        for (const edge of renders) {
          if (edge.label === null || edge.label.length === 0) continue
          labels.push({ value: edge.label, at: toLocal(edge.labelPoint), width: edge.labelWidth,
            emphasis: edge.edgeId === selectionId })
        }
      }
      this.retainedSurface.setScene({
        width: right - origin.x + 4 * overviewUnit, height: bottom - origin.y + 4 * overviewUnit,
        cards: cards, labels: labels, edges: edges, overviewUnit: overviewUnit,
        overviewDots: active ? undefined : this.nodeRects.map((rect: PlatformNodeRect): RetainedPoint =>
          toLocal({ x: rect.x + rect.width / 2, y: rect.y + rect.height / 2 }))
      })
    }
    this.moveRetainedCamera()
  }

  private moveRetainedCamera(): void {
    const zoom: number = this.boxScale()
    this.retainedSurface.setLabelVisibility(this.isCameraScene() && edgeLabelWorldFactor(zoom) > 0)
    this.retainedSurface.setCamera({
      zoom: zoom, x: this.boxOffsetX() + this.retainedOrigin.x * zoom,
      y: this.boxOffsetY() + this.retainedOrigin.y * zoom
    })
  }

  private deactivatePreviewCanvas(): void {
    this.previewCanvasReady = false
  }

  /** 正式画布与子图概览均将稳定内容留在 RenderNode，只更新相机变换。 */
  drawEdges(): void {
    if (!this.canvasActive) return
    const renders: PlatformEdgeRender[] = this.routedPreviewRenders === null ?
      this.localEdgeRenders : this.routedPreviewRenders
    this.updateRetainedScene(renders)
  }

  private edgePointInBox(point: PlatformPoint): PlatformPoint {
    return {
      x: finiteAdd(finiteMultiply(point.x, this.boxScale()), this.boxOffsetX()),
      y: finiteAdd(finiteMultiply(point.y, this.boxScale()), this.boxOffsetY())
    }
  }

  private strokeEdgePath(ctx: CanvasRenderingContext2D, points: PlatformPoint[]): void {
    if (points.length < 2) return
    const origin: PlatformPoint = this.edgePointInBox(points[0])
    ctx.beginPath()
    ctx.moveTo(origin.x, origin.y)
    for (let index: number = 1; index < points.length; index += 1) {
      const point: PlatformPoint = this.edgePointInBox(points[index])
      ctx.lineTo(point.x, point.y)
    }
    ctx.stroke()
  }

  /** 悬空预览画在指针所属画布；吸附后由宿主画布绘制同组实际路线。 */
  drawPreviewLine() {
    if (!this.canvasActive || !this.previewCanvasReady) return
    const ctx: CanvasRenderingContext2D = this.previewCanvasCtx
    ctx.clearRect(0, 0, ctx.width, ctx.height)
    ctx.strokeStyle = this.themeConfig.colors.primary
    const unitVp: number = this.boxUnitVp()
    ctx.lineWidth = 2 * unitVp
    ctx.setLineDash([8 * unitVp, 4 * unitVp])
    this.strokeEdgePath(ctx, this.freePreviewPoints)
    ctx.setLineDash([])
  }

  // ─── @Builder：节点组件 ───

  // kind → 颜色的映射不在本地维护：节点卡片、边和入口共用同一份视觉表，
  // 统一读 StarMapVisualTokens.starmapNodeColor（#821 复审第二轮）。

  /**
   * 节点卡片（#984）：上方名称、下方正文预览。
   *
   * 卡片宽高来自 `measureStarMapNodeCard`（与布局 / 命中同一份），position 仍是卡片左上角。
   * 颜色图标降级为左上角小点缀，不再是主体；正文只预览前几行，完整正文保存在 Core，
   * 双击卡片或节点菜单"编辑节点"进入窗口层级编辑器。
   * 所有 `gestureTracker.begin*` 调用传入 this.scenePath 作为 ownerScenePath。
   */
  private isDoubleObjectTap(path: StarMapPathSegment[], kind: 'node' | 'embed', id: string,
    event: GestureEvent): boolean {
    const finger = event.fingerList[0]
    if (finger === undefined) return false
    return this.gestureTracker.registerObjectTap(path, kind, id, Date.now(), {
      x: finger.globalX, y: finger.globalY
    })
  }

  private handleNodeTap(id: string, event: GestureEvent): void {
    if (this.gestureTracker.isPinching() || this.isEditingNode(id)) return
    const open: boolean = this.isDoubleObjectTap(this.scenePath, 'node', id, event)
    this.selectItem('node', id)
    if (open) this.openNodeEditDialog(id)
  }

  @Builder
  StarMapNodeItem(node: StarMapNode) {
    // ArkUI 管理交互与无障碍；可见卡片只由保留图层绘制。
    Column() {}
    .width(this.getPlatformLayoutNode(node.id)?.width ?? 0)
    .height(this.getPlatformLayoutNode(node.id)?.height ?? 0)
    .accessibilityText(node.title)
    .hitTestBehavior(HitTestMode.Default)
    .position({ x: this.getNodeBoxX(node.id), y: this.getNodeBoxY(node.id) })
    .scale({ x: this.boxScale(), y: this.boxScale(), centerX: '0%', centerY: '0%' })
    // 菜单不挂在本 Column 上：bindMenu 按被绑定组件定位，节点本体位置会随节点移动而变化，
    // 而且 Scene 栈里的 1vp 锚点才能让菜单贴着实际长按的手指位置弹出（见 build() 的锚点）。
    // 这里只负责翻转 showNodeMenu 并记下锚点，菜单内容通过 this.nodeMenuNodeId 区分节点 / Embed。
    .gesture(
      GestureGroup(GestureMode.Exclusive,
        // 长按 → 菜单（连线预备态）→ 继续拖动 → connect
        GestureGroup(GestureMode.Sequence,
          LongPressGesture({ repeat: false, duration: 500 })
            .onAction((event: GestureEvent) => {
              if (this.gestureTracker.isPinching()) return
              if (this.isEditingNode(node.id)) return
              if (!this.gestureTracker.isOwnedByScene(this.scenePath) && !this.gestureTracker.isIdle()) return
              const point = this.gestureScreenPoint(event, this.getNodeBoxX(node.id), this.getNodeBoxY(node.id))
              this.gestureTracker.beginNodeMenu(this.scenePath, node.id, point.x, point.y)
              this.gestureMode = 'nodeMenu'
              // 先记录目标再翻显示标记：菜单内容要在 showNodeMenu 变 true 时就读到 nodeMenuNodeId
              this.nodeMenuNodeId = node.id
              // 锚点记手指实际位置，菜单从这儿弹出而不是从节点中心弹出
              this.nodeMenuAnchor = { x: point.x, y: point.y }
              this.showNodeMenu = true
              this.selectItem('node', node.id)
            }),
          PanGesture()
            .onActionStart((event: GestureEvent) => {
              if (this.gestureTracker.isPinching()) return
              if (this.isEditingNode(node.id)) return
              if (!this.gestureTracker.isOwnedByScene(this.scenePath) && !this.gestureTracker.isIdle()) return
              const point = this.gestureScreenPoint(event, this.getNodeBoxX(node.id), this.getNodeBoxY(node.id))
              // 起点存完整路径，跨层连线要靠它和终点求最近公共祖先（#816）
              this.beginConnectFrom(node.id, point)
            })
            .onActionUpdate((event: GestureEvent) => {
              if (this.gestureTracker.isPinching()) return
              if (!this.gestureTracker.isOwnedByScene(this.scenePath)) return
              const state = this.gestureTracker.getState()
              if (state.mode === 'connect') {
                this.updateConnectPreview(this.gestureScreenPoint(event, this.getNodeBoxX(node.id), this.getNodeBoxY(node.id)))
              }
            })
            .onActionEnd(() => {
              // 统一收尾：mode 已经不是 connect（被 pinch 接管）时只清预览，不碰全局 tracker
              this.finishOwnedConnect()
            })
            .onActionCancel(() => {
              // 触摸被系统取消：仍是自己的 connect 就清回 idle，已被 pinch 接管就只清预览（#816）
              this.cancelOwnedConnect()
            })
        ),
        // 没有长按成功时的普通滑动
        PanGesture()
          .onActionStart((event: GestureEvent) => {
            // 双指一旦接管，移动节点和拖画布都要让位（#818 复审）
            if (this.gestureTracker.isPinching()) return
            if (this.isEditingNode(node.id)) return
            const state = this.gestureTracker.getState()
            if (state.mode === 'moveNode' && state.activeItemId === node.id) {
              const ln = this.getPlatformLayoutNode(node.id)
              if (ln) {
                this.moveNodeStartX = ln.x
                this.moveNodeStartY = ln.y
              }
            } else {
              if (!this.gestureTracker.isOwnedByScene(this.scenePath) && !this.gestureTracker.isIdle()) return
              this.panActive = true
              const point = this.gestureScreenPoint(event, 0, 0)
              this.gestureTracker.beginPanCanvas(this.scenePath, point.x, point.y)
              this.gestureMode = 'panCanvas'
              this.capturePanCameraOrigin()
            }
          })
          .onActionUpdate((event: GestureEvent) => {
            if (this.gestureTracker.isPinching()) return
            if (!this.gestureTracker.isOwnedByScene(this.scenePath)) return
            const state = this.gestureTracker.getState()
            if (state.mode === 'moveNode' && state.activeItemId === node.id) {
              const movingNodeSize = this.itemCanvasSize(node.id, 0, 0)
              // #821：event.offset 是屏幕位移，画布坐标要除的是本 Scene 的盒子比例
              const newDx = this.moveNodeStartX + event.offsetX / this.boxScale()
              const newDy = this.moveNodeStartY + event.offsetY / this.boxScale()
              // 子星图里移动节点必须夹在本层圆内接正方形里，否则会被父圆 clip 掉（#818 复审）
              const clamped = this.clampItemToLocalSafeArea(newDx, newDy,
                movingNodeSize.x, movingNodeSize.y)
              const positions = new Map<string, PlatformPoint>()
              positions.set(node.id, { x: clamped.x, y: clamped.y })
              this.platformLayoutNodes = applyFreeformLayout(this.platformLayoutNodes, positions)
              this.requestDragGeometry()
            } else if (state.mode === 'panCanvas' && this.panActive &&
              this.gestureTracker.isPanOwnedByScene(this.scenePath) && this.canMutateViewport()) {
              // 拖的是整张星图的视角；event.offset 是累计位移，所以用起手基准 + 累计值算目标（#818 复审）
              this.applyCameraPanTo(this.panBaseCameraOffsetX + event.offsetX,
                this.panBaseCameraOffsetY + event.offsetY)
            }
          })
          .onActionEnd(() => {
            // 起手可能是移动节点，也可能是拖画布，按本地 gestureMode 分流收尾
            this.finishNodePan(node.id, false)
          })
          .onActionCancel(() => {
            this.finishNodePan(node.id, true)
          })
      )
    )
  }

  // ─── Embed 手势组 ───

  /**
   * Embed 手势组：选中/菜单/连线/移动/画布拖动。
   * title Row 和边框命中条共享此手势组。
   * Pan 手势：moveEmbed 模式时移动 Embed，否则按 #373 规则拖动当前 Scene 画布。
   * innerContent 不挂父手势，由 child Scene 自己处理。
   * 所有 onActionStart 检查 isOwnedByScene，防止别层正在用手势时覆盖 owner。
   *
   * 单击标题/圆环只选中入口；双击标题/圆环作为缩放穿越之外的备用进入方式。
   * 入口和圆内转发的点击由共享状态机识别，不让两个 TapGesture 相互竞争。
   */
  /** 按当前入口实例追加一段 route；A→A 也只会多一段，不走 starmapId 去重。 */
  private enterEmbedByInstance(embed: StarMapEmbed): void {
    const route: StarMapPathSegment[] = this.scenePath.slice()
    route.push({ type: 'enterEmbed', instanceId: embed.instanceId, nodeId: null })
    this.onEnterEmbed(route)
  }

  private embedGestureGroup(embed: StarMapEmbed): GestureGroupInterface {
    return GestureGroup(GestureMode.Exclusive,
      // 长按 → 菜单（连线预备态）→ 继续拖动 → connect
      GestureGroup(GestureMode.Sequence,
        LongPressGesture({ repeat: false, duration: 500 })
          .onAction((event: GestureEvent) => {
            if (this.gestureTracker.isPinching()) return
            if (!this.gestureTracker.isOwnedByScene(this.scenePath) && !this.gestureTracker.isIdle()) return
            const point = this.gestureScreenPoint(event, this.getEmbedBoxX(embed.instanceId), this.getEmbedBoxY(embed.instanceId))
            this.gestureTracker.beginNodeMenu(this.scenePath, embed.instanceId, point.x, point.y)
            this.gestureMode = 'nodeMenu'
            // 菜单内容在 showNodeMenu 翻 true 的同一帧就要读到 nodeMenuNodeId，所以先赋值再翻标记
            this.nodeMenuNodeId = embed.instanceId
            // 和普通节点共用同一个锚点：长按点边框时菜单也从实际按下处弹出
            this.nodeMenuAnchor = { x: point.x, y: point.y }
            this.showNodeMenu = true
          }),
        PanGesture()
          .onActionStart((event: GestureEvent) => {
            if (this.gestureTracker.isPinching()) return
            if (!this.gestureTracker.isOwnedByScene(this.scenePath) && !this.gestureTracker.isIdle()) return
            const point = this.gestureScreenPoint(event, this.getEmbedBoxX(embed.instanceId), this.getEmbedBoxY(embed.instanceId))
            this.beginConnectFrom(embed.instanceId, point)
          })
          .onActionUpdate((event: GestureEvent) => {
            if (this.gestureTracker.isPinching()) return
            if (!this.gestureTracker.isOwnedByScene(this.scenePath)) return
            const state = this.gestureTracker.getState()
            if (state.mode === 'connect') {
              this.updateConnectPreview(this.gestureScreenPoint(event, this.getEmbedBoxX(embed.instanceId), this.getEmbedBoxY(embed.instanceId)))
            }
          })
          .onActionEnd(() => {
            // 与 Node 的 connect 走同一条收尾：被 pinch 接管时只清预览
            this.finishOwnedConnect()
          })
          .onActionCancel(() => {
            // 与 Node 的 connect 走同一条取消收尾
            this.cancelOwnedConnect()
          })
      ),
      // 没有长按成功时的普通滑动（moveEmbed 或画布拖动，与 #373 规则一致）
      PanGesture()
        .onActionStart((event: GestureEvent) => {
          // 双指一旦接管，移动 Embed 和拖画布都要让位（#818 复审）
          if (this.gestureTracker.isPinching()) return
          const state = this.gestureTracker.getState()
          if (state.mode === 'moveEmbed' && state.activeItemId === embed.instanceId) {
            const ln = this.getPlatformLayoutNode(embed.instanceId)
            if (ln) {
              this.moveEmbedStartX = ln.x
              this.moveEmbedStartY = ln.y
            }
          } else {
            if (!this.gestureTracker.isOwnedByScene(this.scenePath) && !this.gestureTracker.isIdle()) return
            this.panActive = true
            const point = this.gestureScreenPoint(event, 0, 0)
            this.gestureTracker.beginPanCanvas(this.scenePath, point.x, point.y)
            this.gestureMode = 'panCanvas'
            this.capturePanCameraOrigin()
          }
        })
        .onActionUpdate((event: GestureEvent) => {
          if (this.gestureTracker.isPinching()) return
          if (!this.gestureTracker.isOwnedByScene(this.scenePath)) return
          const state = this.gestureTracker.getState()
          if (state.mode === 'moveEmbed' && state.activeItemId === embed.instanceId) {
            const movingEmbedSize = this.itemCanvasSize(embed.instanceId,
              DEFAULT_EMBED_DIAMETER, DEFAULT_EMBED_DIAMETER)
            const newDx = this.moveEmbedStartX + event.offsetX / this.boxScale()
            const newDy = this.moveEmbedStartY + event.offsetY / this.boxScale()
            // 子星图里移动 Embed 同样要夹在圆内，否则半个圆壳会被父圆 clip 掉（#818 复审）
            const clamped = this.clampItemToLocalSafeArea(newDx, newDy,
              movingEmbedSize.x, movingEmbedSize.y)
            const positions = new Map<string, PlatformPoint>()
            positions.set(embed.instanceId, { x: clamped.x, y: clamped.y })
            this.embedLayoutNodes = applyFreeformLayout(this.embedLayoutNodes, positions)
            this.requestDragGeometry()
          } else if (state.mode === 'panCanvas' && this.panActive &&
            this.gestureTracker.isPanOwnedByScene(this.scenePath) && this.canMutateViewport()) {
            // 拖的是整张星图的视角；event.offset 是累计位移，所以用起手基准 + 累计值算目标（#818 复审）
            this.applyCameraPanTo(this.panBaseCameraOffsetX + event.offsetX,
              this.panBaseCameraOffsetY + event.offsetY)
          }
        })
        .onActionEnd(() => {
          // 与 Node 同一个分流：起手可能是移动 Embed，也可能是拖画布
          this.finishEmbedPan(embed.instanceId, false)
        })
        .onActionCancel(() => {
          this.finishEmbedPan(embed.instanceId, true)
        })
    )
  }

  // ─── @Builder：Embed 组件 ───

  private embedDisplayTitle(embed: StarMapEmbed): ResourceStr {
    if (embed.label !== null && embed.label.trim().length > 0) {
      return embed.label
    }
    const title: string | undefined = this.embedTargetTitles.get(embed.targetStarmapId)
    return title !== undefined && title.trim().length > 0 ? title : $r('app.string.starmap_sub_starmap')
  }

  /**
   * Embed 的渲染入口：外壳固定为一颗正圆，圆内是目标子图的真实几何投影。
   *
   * 投影里的节点卡片、文字、边和更深入口都按同一套布局/相机比例缩小，
   * 不按缩放或覆盖率切换渲染器，也没有缩略图/圆点档位。双击（或页面级
   * 缩放穿越）追加一条 enterEmbed 路径段；自嵌入、A→B→A 只是不同路径，
   * 不会在这里被拒绝，也不会生成无限 Scene 树。
   */
  @Builder
  StarMapEmbedItem(embed: StarMapEmbed) {
    Stack() {
      // 1. 内部内容区：直接子图的真实投影。节点卡片、文字、边和更深入口
      // 全部按同一套布局/相机几何缩小，不换形状、不做 LOD、不画缩略图。
      // 循环最多再投影一层，由 ancestorStarmapIds + allowCycleProjection 收口。
      Column() {
        StarMapEmbedScene({
          rootStarmapId: this.rootStarmapId,
          scenePath: this.scenePath,
          embed: embed,
          embedTargetTitles: this.embedTargetTitles,
          sceneDepth: this.sceneDepth + 1,
          ancestorStarmapIds: this.ancestorStarmapIds,
          allowCycleProjection: this.allowCycleProjection,
          themeConfig: this.themeConfig,
          bridge: this.bridge,
          gestureTracker: this.gestureTracker,
          selectionState: this.selectionState,
          sceneRegistry: this.sceneRegistry,
          readRootCameraOffset: this.readRootCameraOffset,
          onCameraPanTo: this.onCameraPanTo,
          onEnterEmbed: this.onEnterEmbed,
          readParentScale: (): number => this.viewportScaleValue(),
        })
      }
      .width('100%')
      .height('100%')
      .id(this.embedInputNodeId(embed.instanceId))

      // 2. title 视觉层（纯显示，不挂手势也不挂菜单）
      // 手势统一由外层 Stack 的 embedGestureGroup + onTouchIntercept 分流，
      // 菜单由 Scene 栈里的 1vp 锚点承载（菜单若挂在这个 title 上，
      // 位置会被节点本体绑死，点圆环时菜单不从按下处弹出）。
      Row() {
        Text(this.embedDisplayTitle(embed))
          .fontSize(14)
          .fontWeight(FontWeight.Medium)
          // 跟随主题：外壳底色已经是主题 surfaceContainer，写死白色在浅色主题下会看不清（#818）
          .fontColor(this.themeConfig.colors.onSurface)
          .maxLines(1)
          .textOverflow({ overflow: TextOverflow.Ellipsis })
          // 圆顶部的可见宽度远小于直径：左对齐 + padding 的文字前半截会被圆裁掉，必须居中
          .width(80)
          .textAlign(TextAlign.Center)
      }
      .width('100%')
      .height(EMBED_TITLE_HIT_HEIGHT)
      .justifyContent(FlexAlign.Center)
      .alignItems(VerticalAlign.Center)
      .position({ x: 0, y: 0 })
      .hitTestBehavior(HitTestMode.None)
    }
    // 几何只有一个来源：DEFAULT_EMBED_DIAMETER（#821）。
    // 缩放走 .scale()，不把 boxScale 乘进 width/height——那会让 RenderService
    // 按 200 × boxScale 分配缓冲区，放大后是巨大的离屏纹理。
    .width(DEFAULT_EMBED_DIAMETER)
    .height(DEFAULT_EMBED_DIAMETER)
    .borderRadius(DEFAULT_EMBED_DIAMETER / 2)
    // 跟随主题：写死黑色时浅色主题下整颗子星图是一块黑饼，标题白字也压不出来（#818）
    .backgroundColor(this.themeConfig.colors.surfaceContainer)
    // 未选中也要有一条细描边，否则圆壳在同色底上看不出边界；选中时加粗。
    // 选中描边和普通节点一样，使用系统强调色。
    // 主色跟着配色走，可能和外壳底色接近，选中态就糊了。
    .border({
      width: this.isEmbedSelected(embed.instanceId) ? 3 : 1,
      color: this.isEmbedSelected(embed.instanceId)
        ? $r('sys.color.ohos_id_color_emphasize')
        : this.themeConfig.colors.outlineVariant
    })
    // 圆壳和线条共享左上角坐标，缩放时不重新计算圆框布局尺寸。
    .scale({ x: this.boxScale(), y: this.boxScale(), centerX: '0%', centerY: '0%' })
    .position({
      x: this.getEmbedBoxX(embed.instanceId),
      y: this.getEmbedBoxY(embed.instanceId)
    })
    // 内部必须真正被裁到圆内，否则溢出圆外看起来还是方形
    .clip(true)
    // 圆形热区：ArkUI 组件默认热区是整个矩形，borderRadius + clip 只裁视觉不裁热区，
    // 不显式声明的话圆外四个方角依然可点。切成若干条水平带逼近圆（见 buildCircleResponseBands）。
    .responseRegion(this.buildEmbedCircleResponseRegions())
    .gesture(this.embedGestureGroup(embed))
    // 动态事件分流（坐标是相对本组件的局部坐标，圆心即 直径/2）：
    // - 圆外：不属于 Embed，热区已排除，这里再兜一层，事件落回父星图
    // - title / 圆环：Default，保留外壳的长按与根画布的点按
    // - 内部内容：None，把事件交给圆内真实子 Scene，子节点/连线照常直接命中。
    .onTouchIntercept((event: TouchEvent): HitTestMode => {
      const touch = event.changedTouches[0]
      if (!touch) {
        return HitTestMode.None
      }
      // 相对坐标字段在真机上不总是有值，这里只吃有限数，
      // 缺了就直接放行，不要拿 NaN 去算圆环命中。
      const localX: number = touch.x
      const localY: number = touch.y
      if (!Number.isFinite(localX) || !Number.isFinite(localY)) {
        return HitTestMode.None
      }
      // ArkUI 把屏幕触点换算到**组件布局空间**（#821 复审）：组件布局尺寸恒为
      // DEFAULT_EMBED_DIAMETER，所以圆心就是 直径/2；但 24vp / 12vp 的热区是
      // **屏幕侧**手指尺寸，换到本地坐标必须除一次累计比例，
      // 口径由 embedLocalHitMetrics 统一提供，和递归命中共用同一个函数。
      const radius: number = DEFAULT_EMBED_DIAMETER / 2
      const dx: number = localX - radius
      const dy: number = localY - radius
      const dist: number = Math.sqrt(dx * dx + dy * dy)
      if (dist > radius) {
        return HitTestMode.None
      }
      const metrics: EmbedHitMetrics = this.embedLocalHitMetrics(radius)
      const inTitle: boolean = localY <= metrics.titleHitHeight
      const inBorder: boolean = dist >= radius - metrics.borderHitWidth
      // Block 会连祖先一起截断，统一点按在根画布上就无法命中标题或圆边。
      return (inTitle || inBorder) ? HitTestMode.Default : HitTestMode.None
    })
    // 父子触摸竞争（#818 复审）：
    // 上面 onTouchIntercept 只决定"要不要让 child 参与"，它管不了"深层 child 被 touch-test
    // 分流掉之后，根 Scene 的两指还认不认得到"。ArkUI 是先触摸测试收集响应组件、再分发手势，
    // 嵌套越深这条链越长，根的 priorityGesture 只能决定**已经进同一竞争链**之后的优先级，
    // 不能保证被深层 touch-test 截断的触点回到根 Pinch。
    //
    // 所以这里显式声明：被命中的那个 Embed 输入节点继续参加竞争
    // （FORWARD_COMPETITION = 把事件投给它，同时系统仍决定要不要投给别的兄弟），
    // 根的两指链不被截断；子 Scene 的单指手势也仍然留在竞争里。
    // 注意这只做"事件分发"，不新增任何双指识别器——两指仍然只有画布外壳的一份 PinchGesture。
    .onChildTouchTest((children: TouchTestInfo[]): TouchResult => {
      return this.routeChildTouchTest(children)
    })
  }

  /**
   * 生成 Embed 圆形的真实触摸热区：把圆切成若干条水平矩形带。
   * 几何在 StarMapGeometry.buildCircleResponseBands（纯函数，可测），
   * 这里只负责转成 ArkUI 的 Rectangle。
   *
   * 尺寸恒为本地 DEFAULT_EMBED_DIAMETER（#821）：热区是组件局部坐标，
   * ArkUI 会跟着 .scale() 一起放大缩小，所以这里不该再乘任何缩放因子。
   */
  private buildEmbedCircleResponseRegions(): Rectangle[] {
    const bands = buildCircleResponseBands(DEFAULT_EMBED_DIAMETER)
    const regions: Rectangle[] = []
    for (const band of bands) {
      regions.push({
        x: band.x,
        y: band.y,
        width: band.width,
        height: band.height
      })
    }
    return regions
  }

  // ─── 菜单显示状态回写 ───

  /**
   * 节点/Embed 菜单消失后的状态回写（MenuOptions.onDisappear）。
   *
   * 程序化 bindMenu(isShow, ...) 的 isShow 不会自动双向同步：用户点菜单外部关掉菜单后，
   * showNodeMenu 可能还停在 true。下一次长按同一个对象再赋一次 true，状态没有变化，
   * 菜单就可能不再重新打开。所以必须在这里把状态写回。
   *
   * 不能无脑 reset 手势：长按后继续拖动（进 connect）和点"移动"（进 moveNode/moveEmbed）
   * 也会主动关菜单，这两种情况下 gestureMode 已经不是 nodeMenu，所以只在 nodeMenu 态才 reset。
   */
  private onNodeMenuDisappear() {
    this.showNodeMenu = false
    // 本地 gestureMode 和全局 mode 都得是 nodeMenu 才清全局：
    // 只看本地的话，本地标记还没更新到位就会把别的手势（尤其是刚认领的 pinch）清掉。
    if (this.gestureTracker.clearIfOwnedBy('nodeMenu', this.scenePath)) {
      this.gestureMode = 'idle'
    }
    this.nodeMenuNodeId = ''
  }

  /** 新建菜单消失后的状态回写（MenuOptions.onDisappear）。 */
  private onCreateMenuDisappear() {
    this.showCreateMenu = false
  }

  /** 菜单里的普通节点对应的共享素材 ID；Embed 或图未加载时为空。 */
  private nodeMenuAssetId(): string {
    if (this.graph === null || this.nodeMenuNodeId.length === 0 || this.isEmbed(this.nodeMenuNodeId)) {
      return ''
    }
    for (const node of this.graph.nodes) {
      if (node.id === this.nodeMenuNodeId) {
        return node.assetId.length > 0 ? node.assetId : ''
      }
    }
    return ''
  }

  private nodeMenuIsRegistered(): boolean {
    const assetId: string = this.nodeMenuAssetId()
    return assetId.length > 0 && this.registeredNodeAssetIds.includes(assetId)
  }

  /** 菜单里的 Embed 对应的目标星图素材 ID。 */
  private embedMenuTargetStarmapId(): string {
    if (this.graph === null || this.nodeMenuNodeId.length === 0) {
      return ''
    }
    for (const embed of this.graph.embeds) {
      if (embed.instanceId === this.nodeMenuNodeId) {
        return embed.targetStarmapId.length > 0 ? embed.targetStarmapId : ''
      }
    }
    return ''
  }

  private projectLibraryScopeJson(): string {
    return this.projectId.length > 0
      ? JSON.stringify({ kind: 'project', projectId: this.projectId })
      : ''
  }

  private requestRegisterNode(assetId: string, scopeJson: string): void {
    if (assetId.length > 0 && scopeJson.length > 0) {
      this.onRegisterAsset('node', assetId, scopeJson)
    }
  }

  private requestRegisterEmbed(assetId: string, scopeJson: string): void {
    if (assetId.length > 0 && scopeJson.length > 0) {
      this.onRegisterAsset('starMap', assetId, scopeJson)
    }
  }

  private requestRegisterCurrentStarMap(starmapId: string, scopeJson: string): void {
    if (starmapId.length > 0 && scopeJson.length > 0) {
      this.onRegisterAsset('starMap', starmapId, scopeJson)
    }
  }

  private requestDetachNode(instanceId: string): void {
    if (this.starmapId.length > 0 && instanceId.length > 0) {
      this.onDetachNode(this.starmapId, instanceId)
    }
  }

  // ─── @Builder：节点菜单（bindMenu 内容） ───

  /**
   * 节点/Embed 菜单内容：交给 ArkUI 程序化 bindMenu 渲染。
   * 不再用 Column + Button + .position() 自绘弹层：自绘弹层是递归 Scene 的普通子组件，
   * 会被圆形 Embed 的 clip(true) 裁掉，也会因为用 Scene 局部坐标定位而越出屏幕（Issue #813）。
   * 程序化 bindMenu 由系统定位并自动避让屏幕边缘，菜单挂在哪个组件上就出现在哪附近。
   *
   * bindMenu 只负责"显示"：长按和后续 Pan 仍然由 GestureGroup 状态机负责，
   * 所以 #373 的"长按出菜单、继续移动拉线"不受影响。
   */
  @Builder
  NodeMenuContent() {
    Menu() {
      if (this.isEmbed(this.nodeMenuNodeId)) {
        MenuItem({ content: $r('app.string.move_embed') })
          .onClick(() => {
            this.gestureTracker.beginMoveEmbed(this.scenePath, this.nodeMenuNodeId, 0, 0)
            this.gestureMode = 'moveEmbed'
            this.showNodeMenu = false
          })
        if (this.projectId.length > 0 && this.embedMenuTargetStarmapId().length > 0) {
          MenuItem({ content: '注册为当前作品素材' })
            .onClick(() => {
              const assetId: string = this.embedMenuTargetStarmapId()
              const scopeJson: string = this.projectLibraryScopeJson()
              this.showNodeMenu = false
              this.requestRegisterEmbed(assetId, scopeJson)
            })
        }
        if (this.embedMenuTargetStarmapId().length > 0) {
          MenuItem({ content: '注册为全局素材' })
            .onClick(() => {
              const assetId: string = this.embedMenuTargetStarmapId()
              this.showNodeMenu = false
              this.requestRegisterEmbed(assetId, '{"kind":"global"}')
            })
        }
      } else {
        // #984：普通节点菜单增加"编辑节点"，双击节点也走同一个窗口层级编辑器。
        MenuItem({ content: $r('app.string.edit_node') })
          .onClick(() => {
            const editingNodeId: string = this.nodeMenuNodeId
            this.openNodeEditDialog(editingNodeId)
          })
        MenuItem({ content: $r('app.string.move_node') })
          .onClick(() => {
            this.gestureTracker.beginMoveNode(this.scenePath, this.nodeMenuNodeId, 0, 0)
            this.gestureMode = 'moveNode'
            this.showNodeMenu = false
          })
        if (this.projectId.length > 0 && this.nodeMenuAssetId().length > 0) {
          MenuItem({ content: '注册为当前作品素材' })
            .onClick(() => {
              const assetId: string = this.nodeMenuAssetId()
              const scopeJson: string = this.projectLibraryScopeJson()
              this.showNodeMenu = false
              this.requestRegisterNode(assetId, scopeJson)
            })
        }
        if (this.nodeMenuAssetId().length > 0) {
          MenuItem({ content: '注册为全局素材' })
            .onClick(() => {
              const assetId: string = this.nodeMenuAssetId()
              this.showNodeMenu = false
              this.requestRegisterNode(assetId, '{"kind":"global"}')
            })
        }
        // 只有显式登记过的节点素材才有“取消同步”；普通共享本体不提供。
        if (this.nodeMenuIsRegistered()) {
          MenuItem({ content: '取消同步' })
            .onClick(() => {
              const instanceId: string = this.nodeMenuNodeId
              this.showNodeMenu = false
              this.requestDetachNode(instanceId)
            })
        }
      }
    }
  }

  // ─── @Builder：新建菜单（bindMenu 内容） ───

  /**
   * 空白处菜单：新建节点/子星图，或把当前星图登记成当前作品/全局素材。
   * 点击后先关菜单，再打开窗口层级的对话框（不会被 Embed 的 clip 裁掉）。
   */
  @Builder
  CreateMenuContent() {
    Menu() {
      MenuItem({ content: $r('app.string.create_node') })
        .onClick(() => {
          this.showCreateMenu = false
          this.openCreateNodeDialog()
        })

      MenuItem({ content: $r('app.string.create_embed') })
        .onClick(() => {
          this.showCreateMenu = false
          this.openCreateEmbedDialog()
        })

      if (this.projectId.length > 0 && this.starmapId.length > 0) {
        MenuItem({ content: '注册为当前作品素材' })
          .onClick(() => {
            const starmapId: string = this.starmapId
            const scopeJson: string = this.projectLibraryScopeJson()
            this.showCreateMenu = false
            this.requestRegisterCurrentStarMap(starmapId, scopeJson)
          })
      }
      if (this.starmapId.length > 0) {
        MenuItem({ content: '注册为全局素材' })
          .onClick(() => {
            const starmapId: string = this.starmapId
            this.showCreateMenu = false
            this.requestRegisterCurrentStarMap(starmapId, '{"kind":"global"}')
          })
      }
    }
  }

  // ─── 辅助方法 ───

  /**
   * 获取当前星图所有 Embed 的 instanceId 集合，用于 hitTestWithScene 区分节点和 Embed。
   */
  private getEmbedInstanceIds(): Set<string> {
    if (!this.graph) return new Set()
    const ids = new Set<string>()
    for (const embed of this.graph.embeds) {
      ids.add(embed.instanceId)
    }
    return ids
  }

  // ─── build ───

  /**
   * Scene 尺寸变化时的适配收尾。
   *
   * #821：Scene 的盒子尺寸恒为**本地** DEFAULT_EMBED_DIAMETER（子 Scene）或根视口
   * （根 Scene）——父层缩放走 .scale()，不会改变布局尺寸，所以这里没有"尺寸变了
   * 再同比带一次 fit"的补偿路径，onAreaChange 报出来的就是 fitView 该用的本地尺寸。
   * 当前引擎也不按缩放重算布局或切换画面层级：实时相机比例只作用在显示变换上。
   */
  private handleSceneAreaChange(newArea: Area): void {
    this.sceneWidth = Number(newArea.width)
    this.sceneHeight = Number(newArea.height)
    this.maybeFitView()
  }

  build() {
    // 只有根 Scene 挂高优先级双指缩放（#818 复审）。
    // child Scene 不挂：它不是独立窗口，双指缩的是整棵树的视角，
    // 在每层都挂一份只会让相机被同一双手指改好几次。
    if (this.isCameraScene()) {
      this.RootSceneStack()
    } else {
      this.ChildSceneStack()
    }
  }

  /** 根 Scene 的最外层 Stack：手势由不随 route 更换的画布外壳接收。 */
  @Builder
  RootSceneStack() {
    Stack() {
      this.SceneLayers()
    }
    .width('100%')
    .height('100%')
    .parallelGesture(TapGesture({ count: 1, distanceThreshold: 3 })
      .onAction((event: GestureEvent) => this.handleCanvasTap(event)))
    .onAreaChange((_oldArea: Area, newArea: Area) => {
      this.handleSceneAreaChange(newArea)
    })
    // 本 Scene 自己的稳定输入节点 id（#818 复审）：它是递归链的"子端"名字。
    // 注意和父层那颗 Embed 内壳的 id 不是同一个字符串：父层指名转发用的是
    // embedInputNodeId（starmap_embed_input_<scenePath>_<instanceId>），
    // 这里给的是本 Scene 壳自己的名字（starmap_embed_input_<scenePath>）。
    // 需要的只是"稳定 + 全树不重名"，不是两端字符串相同。
    .id(this.sceneInputNodeId())
  }

  /** 子 Scene 的最外层 Stack：没有独立相机，也没有独立双指缩放（#818 复审）。 */
  @Builder
  ChildSceneStack() {
    Stack() {
      this.SceneLayers()
    }
    .width('100%')
    .height('100%')
    .onAreaChange((_oldArea: Area, newArea: Area) => {
      this.handleSceneAreaChange(newArea)
    })
    .id(this.sceneInputNodeId())
  }

  /** 背景层、画布、节点、Embed、连线预览和菜单锚点，根层与子层完全一致。 */
  @Builder
  SceneLayers() {
      // 保留绘制层必须在透明触摸层下方；在真机上 NodeContainer
      // 即使配置了 HitTestMode.None，放在触摸层上方也会吞掉空白处的单指滑动。
      NodeContainer(this.retainedSurface)
        .width('100%').height('100%')
        .hitTestBehavior(HitTestMode.None)

      // 空白区触摸层在绘制层之上，节点和子图入口之下。
      Column() {}
      .width('100%')
      .height('100%')
      .gesture(
        // 空白区域手势：Pan（画布拖动）+ LongPress（长按新建）
        //
        // Pinch 不在这里（#816/#818 复审）：这个 Column 只是 Stack 里的一个兄弟节点，
        // 手指落在子星图上时根本收不到事件。双指统一走根 Scene 最外层 Stack 的
        // 画布外壳的 PinchGesture，那里才拿得到跨层的双指事件。
        GestureGroup(GestureMode.Parallel,
          PanGesture()
            .onActionStart((event: GestureEvent) => {
              if (this.gestureTracker.isPinching()) return
              if (!this.gestureTracker.isOwnedByScene(this.scenePath) && !this.gestureTracker.isIdle()) return
              this.panActive = true
              const point = this.gestureScreenPoint(event, 0, 0)
              this.gestureTracker.beginPanCanvas(this.scenePath, point.x, point.y)
              this.gestureMode = 'panCanvas'
              this.capturePanCameraOrigin()
            })
            .onActionUpdate((event: GestureEvent) => {
              if (this.gestureTracker.isPinching()) return
              if (!this.gestureTracker.isOwnedByScene(this.scenePath)) return
              if (!this.panActive) return
              if (!this.canMutateViewport()) return
              if (this.gestureMode === 'panCanvas') {
                // 拖的是整张星图的视角；event.offset 是累计位移，根相机整份覆盖而不是叠加（#818 复审）
                this.applyCameraPanTo(this.panBaseCameraOffsetX + event.offsetX,
                  this.panBaseCameraOffsetY + event.offsetY)
              }
            })
            .onActionEnd(() => {
              // mode 还是 panCanvas 且归属本层才清全局；被 pinch 接管时不动它
              this.finishOwnedPan()
            })
            .onActionCancel(() => {
              this.finishOwnedPan()
            }),
          LongPressGesture({ repeat: false, duration: 500 })
            .onAction((event: GestureEvent) => {
              if (this.gestureTracker.isPinching()) return
              if (!this.gestureTracker.isOwnedByScene(this.scenePath) && !this.gestureTracker.isIdle()) return
              const point = this.gestureScreenPoint(event, 0, 0)
              // point 是组件局部（box）坐标（#821）：锚点本来就按 .position() 放在
              // Scene 栈里，所以直接用；换算成画布/累计坐标时才做除乘。
              const canvasPoint = screenToCanvas(point.x, point.y, this.boxScale(), this.boxOffsetX(), this.boxOffsetY())
              // 空白判定和选中/连线共用同一个递归命中：点在子星图内部时父 Scene 不该弹新建菜单
              const context: RecursiveSceneContext | null = this.getRootContext()
              let isBlank: boolean = false
              if (context !== null) {
                const viewportPoint = this.boxPointToViewport(point)
                const rootPoint: PlatformPoint = convertPointToRoot(context, this.scenePath, viewportPoint.x, viewportPoint.y)
                isBlank = resolveRecursiveHit(context, rootPoint.x, rootPoint.y).target === null
              }
              // 空白区域长按 → 弹出新建菜单。
              // 菜单挂在 Scene 栈里的 1vp 锚点上（不挂在本背景层）：
              // bindMenu 按被绑定组件定位，挂全屏背景层会让菜单相对整张 Scene 放，
              // 不再相对手指长按的位置放（Issue #813 复审）。
              if (isBlank) {
                this.createMenuAnchor = { x: point.x, y: point.y }
                this.createMenuCanvasPosition = { x: canvasPoint.x, y: canvasPoint.y }
                this.showCreateMenu = true
              }
            })
        )
      )
      .hitTestBehavior(HitTestMode.Default)

      // 只在当前活动图放置交互热区与子图入口。
      if (this.isCameraScene()) {
        ForEach(this.interactionLayout.nodes, (node: StarMapNode) => {
          this.StarMapNodeItem(node)
        }, (node: StarMapNode) => node.id)

        // 3. Embed 层
        ForEach(this.interactionLayout.embeds, (embed: StarMapEmbed) => {
          this.StarMapEmbedItem(embed)
        }, (embed: StarMapEmbed) => this.embedComponentKey(embed))
      }

      // 4. 预览连线 Canvas（connect 模式，只负责画，不参与触摸测试）
      if (this.gestureMode === 'connect') {
        Canvas(this.previewCanvasCtx)
          .width('100%')
          .height('100%')
          .hitTestBehavior(HitTestMode.None)
          .onReady(() => {
            this.previewCanvasReady = true
            this.drawPreviewLine()
          })
      }

      // 5. 菜单锚点：1vp×1vp 透明锚点，hitTestBehavior(None) 保证它自己不吃事件，
      // 只用来给 bindMenu 提供"贴着手指弹出"的定位基准。
      // 菜单浮层由系统绘制并自动避让屏幕边缘，锚点本身在圆形 Embed 内也不会被 clip(true) 裁掉。
      // onDisappear 必须回写显示标记：程序化 bindMenu 的 isShow 不会自动同步，
      // 不回写的话第二次长按同一对象会因状态没变化而弹不出来（Issue #813 复审）。
      Row() {}
        .width(1)
        .height(1)
        .position({ x: this.nodeMenuAnchor.x, y: this.nodeMenuAnchor.y })
        .hitTestBehavior(HitTestMode.None)
        .bindMenu(this.showNodeMenu, this.NodeMenuContent, {
          onDisappear: () => {
            this.onNodeMenuDisappear()
          }
        })

      Row() {}
        .width(1)
        .height(1)
        .position({ x: this.createMenuAnchor.x, y: this.createMenuAnchor.y })
        .hitTestBehavior(HitTestMode.None)
        .bindMenu(this.showCreateMenu, this.CreateMenuContent, {
          onDisappear: () => {
            this.onCreateMenuDisappear()
          }
        })

      // 对话框不走这里：新建对话框挂在窗口层级（openCustomDialog）。
      // 菜单和对话框本体都不放进 Scene 的 Stack，自绘弹层会被圆形 Embed 的 clip(true) 裁掉（Issue #813）。
  }
}
