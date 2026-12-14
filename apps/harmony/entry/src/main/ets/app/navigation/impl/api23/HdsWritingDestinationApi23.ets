// HdsWritingDestinationApi23 — API23+ 写作页 NavDestination 壳层。
// Issue #768 评论5835958606：把 HdsNavDestination + HdsNavigationTitleBarOptions
// 收进 impl/api23 组件，共享页面 WritingScreen 不再直接 import @kit.UIDesignKit，
// 避免高版本模块引用进入所有版本都会加载的共享页面，破坏版本隔离。
//
// Issue #783 评论5856245403：分离"标题栏返回"和"系统返回手势"。
// - onTitleBack：标题栏 backIcon 点击，始终走 requestLeave（退出页面）。
// - onSystemBack：系统返回手势（全面屏侧滑返回），IME 打开时先收键盘，再次手势才退出页面。
// - HDS 标题栏使用原生 backIcon.action 绑定返回按钮，不再使用不存在的 customizedArea。
// - .onBackPressed 只调用 onSystemBack 并消费本次系统返回（return true）。
//
// Issue #784 评论5857397503：移除硬编码的三个 menu item（同步/搜索/设置），
// 改为由平台动作表解析出的 ActionSlot[] 交给 HeaderTitleBarStack 自绘标题 +
// 页头动作胶囊。
//
// Issue #825 复核第2项：ActionSlot[] 不再由本壳层自己解析，改由 WritingScreen
// 统一解析后透传进来（Issue #920 D：动作表在平台 UI 层）。
// Issue #825 复核第1项：这组动作是工作台顶栏的尾部组，窄屏宽屏都在
// 顶部显示，右侧 ToolPane 不再重复它们，所以胶囊没有开关、恒显示。

import { HdsNavDestination, HdsNavigationTitleBarOptions, hdsMaterial, ScrollEffectType } from '@kit.UIDesignKit'
import { HeaderTitleBarStack } from './HeaderTitleBarStack'
import { ActionSlot } from '../../ScreenSemantics'

@ComponentV2
export struct HdsWritingDestinationApi23 {
  @BuilderParam contentBuilder: () => void
  @BuilderParam writingActionBuilder: () => void
  // Issue #783 评论5855754605：分离两个返回意图。
  @Param onTitleBack: (() => void) | null = null
  @Param onSystemBack: (() => void) | null = null
  @Param onShown: (() => void) | null = null
  // Issue #784 评论5857397503：动作表解析结果由 WritingScreen 统一持有并透传。
  @Param headerActions: ActionSlot[] = []
  // Issue #825 复核第 3 项：宽屏由 WideWritingToolbar 画整条工具条带
  // （返回归左组、HeaderTrailing 归右组），HDS 标题栏必须整条让位——它只有章节
  // 标题 + 尾部胶囊，高度也不等于工作台工具条，两者并存就会出现两套返回、
  // 两套尾部动作和两条工具条带。Issue #920 D：这条工具条带由 ArkUI 自适应布局决定。
  @Param showTitleBar: boolean = true
  @Param bodyScrolled: boolean = false

  // stackBuilder 是 CustomBuilder，组件调用必须写在 @Builder 里。
  // 直接在箭头函数体里写 HeaderTitleBarStack({...}) 会被当普通函数调用，运行时崩：
  // TypeError: class constructor cannot called without 'new'。
  @Builder
  headerTitleBar() {
    HeaderTitleBarStack({
      headerActions: this.headerActions,
      hasExtraAction: true,
      extraActionBuilder: (): void => { this.writingActionBuilder() },
      showBackButton: true
    })
  }

  build() {
    HdsNavDestination() {
      Stack() {
        if (this.showTitleBar) {
          // 给渐变采样层铺同一页底色；只扩展背景，不移正文或操作按钮。
          Column()
            .width(LayoutPolicy.matchParent)
            .height(LayoutPolicy.matchParent)
            .ignoreLayoutSafeArea([LayoutSafeAreaType.SYSTEM], [LayoutSafeAreaEdge.TOP])
            .backgroundColor($r('sys.color.background_secondary'))
            .hitTestBehavior(HitTestMode.None)
        }
        this.contentBuilder()
      }
      .width('100%')
      .height('100%')
    }
    .hideTitleBar(!this.showTitleBar)
    .titleBar({
      // 顶栏不再作为组件安全区：启用时 HDS 会把正文容器压到标题栏下沿
      // （实机 dump：NavDestinationContent 内首个 Stack 从 y=281 起），而顶栏的渐变模糊
      // 只采样内容区，滚上来的正文只能"淡出"、进不了模糊层——于是顶栏的模糊只在键盘
      // 触发重排、内容偶然铺到顶栏下时才出现。
      // 置 false 后正文容器贴到页面顶（y=106），顶栏照旧盖在上面并持续采样正文，
      // 键盘开不开都是同一层模糊；首行改由编辑器顶部内边距挡回顶栏下沿
      // （见 SujianEditor 的 HDS_WRITING_TITLE_BAR_HEIGHT_VP）。
      enableComponentSafeArea: false,
      // 窗口开了 setWindowLayoutFullScreen 之后，标题栏必须显式继续避让顶部状态栏，
      // 否则「素笺」这类标题会被压到 18px 高（实测 [200,157][325,230] → [200,106][325,124]）。
      // 本文件只在 API >= 23 渲染（见各 Screen 的 useHdsNav 判定），该字段 API 20+ 恒可用。
      avoidLayoutSafeArea: true,
      content: {
        // 标题与页头动作胶囊改由 stackBuilder 自绘，与根页面壳和工作区壳同一观感。
        // 原因见 HeaderTitleBarStack 顶部注释：HDS 的 menu.value 每项都是独立圆面，
        // 渲染不出「一个胶囊包住三个动作」。
        title: { mainTitle: '' },
        // Issue #783 评论5856245403：使用 HDS 标题栏原生 backIcon，
        // 点击只调用 onTitleBack（退出页面），不和系统返回手势共用回调。
        // label 置空：HDS 会把文案画进返回按钮的圆形里，标题栏里已有自绘标题。
        backIcon: {
          label: '',
          icon: $r('sys.symbol.chevron_left'),
          isEnabled: true,
          action: () => {
            if (this.onTitleBack) {
              this.onTitleBack()
            }
          }
        },
        stackBuilder: (): void => {
          this.headerTitleBar()
        }
      },
      style: {
        // HDS 在背景层整宽采样正文，下沿渐退；原生返回键和胶囊在上方。
        // 顶栏不铺底色，也不叠加模糊层；只对身后的页面做原生渐变模糊。
        scrollEffectOpts: {
          enableScrollEffect: false,
          scrollEffectType: ScrollEffectType.GRADIENT_BLUR
        },
        originalStyle: {
          // maskExtraHeight 从标题栏下沿扩展；页首时不让它盖到第一行。
          backgroundStyle: {
            backgroundColor: Color.Transparent, blurRadius: 20, maskExtraHeight: this.bodyScrolled ? 32 : 0
          }
        },
        // ADAPTIVE 是官方《沉浸光感》示例里的值，标题栏的按压光要靠它。
        systemMaterialEffect: {
          materialType: hdsMaterial.MaterialType.ADAPTIVE,
          materialLevel: hdsMaterial.MaterialLevel.ADAPTIVE
        }
      }
    } as HdsNavigationTitleBarOptions)
    .onBackPressed(() => {
      // Issue #783 评论5855754605：.onBackPressed 只处理系统返回手势（全面屏侧滑返回），
      // 不再让默认 HDS 返回按钮和系统手势共用一个回调。
      if (this.onSystemBack) {
        this.onSystemBack()
      }
      return true
    })
    .onShown(() => {
      if (this.onShown) {
        this.onShown()
      }
    })
  }
}
