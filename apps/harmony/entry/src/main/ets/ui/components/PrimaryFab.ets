// PrimaryFab — 全局统一的「主操作」悬浮按钮（圆形 + 号），固定在内容流右下角。
//
// 右下角（或握姿确定的左下角）位置和业务动作由调用方决定。
// 普通内容区 Button 的 systemMaterial 曾在实机被判定 out of scope (#888、#905)。
// API26+ 支持设备按华为《沉浸阅读》用 Toggle(Button) 承载浮层材质；
// Toggle 不承担业务点击，只由内部 Button 执行创建。低版本/不支持设备保留 #937 的玻璃效果。
// 按住时锁住底栏的横向滑动切页，拖过阈值则不触发创建。

import { HanddrawnLiveIcon } from '../../platform/handdrawn/HanddrawnLiveIcon'
import { HanddrawnTheme } from '../../platform/handdrawn/HanddrawnTheme'
import { hdsEffect } from '@kit.UIDesignKit'
import { PRIMARY_FAB_SIZE_VP } from '../theme/LayoutTokens'
import { HarmonyMaterialService } from '../../platform/material/HarmonyMaterialService'
import { PrimaryTabGestureLock } from '../../app/navigation/PrimaryTabGestureLock'
import { HarmonyDiagnosticEvents, DiagnosticField } from '../../platform/diagnostics/HarmonyDiagnosticEvents'

// 判定「按住又拖动」的位移阈值（vp）。低于它算点击，高于它算拖动。
const DRAG_SLOP_VP: number = 8

@ComponentV2
export struct PrimaryFab {
  @Local private inkTheme: HanddrawnTheme = HanddrawnTheme.instance()
  /** 点击回调 */
  @Param onTap: () => void = () => {}
  /**
   * 边缘受光输入：高光峰值方向（圈数，0=3 点钟、顺时针；0.625≈左上 10 点半）
   * 与峰值强度（0..1）。有真实邻近光源时由调用方换算后传入；
   * 没有外部光源时保持静态约定默认值，外观即静态玻璃高光。
   */
  @Param lightDirectionTurns: number = 0.625
  @Param lightIntensity: number = 1
  /** 按住后是否已经拖动过（拖过就吞掉这次点击） */
  @Local dragged: boolean = false
  /** 按下位置（组件内坐标），用于判定是否拖动 */
  @Local downX: number = 0
  @Local downY: number = 0
  /** 按压视效档位：按下点亮，抬起/取消熄灭（默认 NONE 即无按压光） */
  @Local pressShadowType: hdsEffect.PressShadowType = hdsEffect.PressShadowType.NONE
  private readonly immersiveMaterial = HarmonyMaterialService.getInstance().floatingMaterial()
  @Local private carrierOn: boolean = false
  /** 上一次记录的实测尺寸（vp），用于只在真实尺寸变化时上报几何事件 */
  private lastGeometryWidth: number = -1
  private lastGeometryHeight: number = -1
  /** 圆环边缘高光层：独立 Canvas 2D，用 conic 渐变描边画圆周高光 */
  private ringCanvasSettings: RenderingContextSettings = new RenderingContextSettings(true)
  private ringCanvasCtx: CanvasRenderingContext2D = new CanvasRenderingContext2D(this.ringCanvasSettings)
  /** Canvas 是否已就绪（onReady 后才有可绘制的上下文） */
  private ringReady: boolean = false

  // 受光输入变化（真实光源的方向/强度，或调用方恢复静态默认值）时，清理并重画同一个 Canvas：
  // 不重建 Canvas 组件、不触发整页重绘；没有外部光源时入参不变，外观保持静态玻璃高光。
  @Monitor('lightDirectionTurns', 'lightIntensity')
  onLightSourceChanged(): void {
    if (this.ringReady) {
      this.drawEdgeRing()
    }
  }

  // Issue #911：FAB 挂载起点。这是**代码所请求的效果**（透明底 + Thin 模糊 + 圆环边缘高光 +
  // 按压视效），不可命名为"材质渲染成功"——真机渲染结果仍需独立的 hilog.txt 佐证。
  aboutToAppear(): void {
    const fields: DiagnosticField[] = [
      { key: 'source', value: 'content_fab' },
      { key: 'visualStyle', value: this.immersiveMaterial ? 'immersive_toggle_requested' : 'blur_thin_ring_edge_press_shadow' }
    ]
    HarmonyDiagnosticEvents.record('Info', 'App', 'ui.fab_mounted', 'PrimaryFab', fields)
  }

  // Issue #911：只在实测尺寸真正变化时上报几何事件，不在 build 每次重算时写。
  private recordGeometryChange(area: Area): void {
    const width: number = Number(area.width)
    const height: number = Number(area.height)
    if (width === this.lastGeometryWidth && height === this.lastGeometryHeight) {
      return
    }
    this.lastGeometryWidth = width
    this.lastGeometryHeight = height
    const fields: DiagnosticField[] = [
      { key: 'width', value: String(width) },
      { key: 'height', value: String(height) }
    ]
    HarmonyDiagnosticEvents.record('Info', 'App', 'ui.fab_geometry_changed', 'PrimaryFab', fields)
  }

  /** 共享触摸处理：按下点亮按压光并锁切页、移动判拖动、抬起/取消熄灭并解锁 */
  private handleTouch(event: TouchEvent): void {
    const touch = event.touches[0]
    if (event.type === TouchType.Down) {
      this.dragged = false
      this.downX = touch.x
      this.downY = touch.y
      if (!this.immersiveMaterial) {
        this.pressShadowType = hdsEffect.PressShadowType.BLEND_WHITE
      }
      PrimaryTabGestureLock.getInstance().setLocked(true)
      // Issue #911：按压进入预期状态（点亮 BLEND_WHITE）。Move 不记录。
      const downFields: DiagnosticField[] = [
        { key: 'state', value: 'down' },
        { key: 'effect', value: this.immersiveMaterial ? 'immersive_material_requested' : 'blend_white' }
      ]
      HarmonyDiagnosticEvents.record('Info', 'App', 'ui.fab_press_state', 'PrimaryFab', downFields)
      event.stopPropagation()
      return
    }
    if (event.type === TouchType.Move) {
      if (Math.abs(touch.x - this.downX) > DRAG_SLOP_VP ||
        Math.abs(touch.y - this.downY) > DRAG_SLOP_VP) {
        this.dragged = true
      }
      return
    }
    // Up 与 Cancel 都走这里：发光和手势锁必须一起解除，否则手指移出后会残留高光。
    this.pressShadowType = hdsEffect.PressShadowType.NONE
    PrimaryTabGestureLock.getInstance().setLocked(false)
    const upState: string = event.type === TouchType.Cancel ? 'cancel' : 'up'
    const upFields: DiagnosticField[] = [
      { key: 'state', value: upState },
      { key: 'effect', value: 'none' }
    ]
    HarmonyDiagnosticEvents.record('Info', 'App', 'ui.fab_press_state', 'PrimaryFab', upFields)
  }

  /** 共享点击处理：拖动过则吞掉，否则执行 onTap */
  private handleClick(): void {
    if (this.dragged) {
      this.dragged = false
      return
    }
    if (this.onTap) {
      // Issue #906：主操作「请求」事件记录在唯一真实点击入口（原 MiniBar 通道已撤销）。
      // 只在未拖动且确实调用 onTap 时记录；只记请求不记完成，业务成功与否由页面创建入口决定。
      const fields: DiagnosticField[] = [{ key: 'source', value: 'content_fab' }]
      HarmonyDiagnosticEvents.record('Info', 'User', 'ui.primary_action_requested', 'PrimaryFab', fields)
      this.onTap()
    }
  }

  // 圆环边缘高光：整圈用 conic 渐变描边一次性画出，不叠第二套边框。
  // 峰值方向与强度由 lightDirectionTurns / lightIntensity 入参驱动（真实光源换算结果）；
  // 没有外部光源时用静态约定默认值（左上 0.625 圈），外观与固定写死的静态版一致。
  // createConicGradient 角度从中心右侧（3 点钟）起算、顺时针，1 = 一整圈。
  private drawEdgeRing(): void {
    const size: number = PRIMARY_FAB_SIZE_VP
    const strokeWidth: number = 1
    const radius: number = size / 2 - strokeWidth / 2
    const center: number = size / 2
    const ctx: CanvasRenderingContext2D = this.ringCanvasCtx
    ctx.clearRect(0, 0, size, size)

    // 方向归一化到 [0,1)；强度限幅到 [0,1]。
    const peakTurns: number = ((this.lightDirectionTurns % 1) + 1) % 1
    const intensity: number = Math.min(1, Math.max(0, this.lightIntensity))
    // 基础轮廓与峰值 alpha：沿用已确认的静态外观（基础约 18%、峰值约 60%）。
    const baseAlpha: number = 0.18
    const peakAlpha: number = baseAlpha + (0.6 - baseAlpha) * intensity
    // 高光带：距峰值约 0.1875 圈（67.5°）以外回到基础轮廓，带内平滑过渡。
    const highlightSpan: number = 0.1875

    const alphaAt = (offset: number): number => {
      const raw: number = Math.abs(offset - peakTurns)
      const distance: number = Math.min(raw, 1 - raw)
      if (distance >= highlightSpan) {
        return baseAlpha
      }
      const t: number = 1 - distance / highlightSpan
      const smooth: number = t * t * (3 - 2 * t)
      return baseAlpha + (peakAlpha - baseAlpha) * smooth
    }

    const edgeGradient: CanvasGradient = ctx.createConicGradient(0, center, center)
    // 16 步/圈；终点重复起点处的颜色，保证渐变接缝一致。
    const stepCount: number = 16
    for (let i = 0; i <= stepCount; i++) {
      const offset: number = i / stepCount
      edgeGradient.addColorStop(offset, `rgba(255,255,255,${alphaAt(offset).toFixed(3)})`)
    }
    ctx.strokeStyle = edgeGradient
    ctx.lineWidth = strokeWidth
    ctx.beginPath()
    ctx.arc(center, center, radius, 0, Math.PI * 2)
    ctx.stroke()
  }

  @Builder
  private PlusGlyph() {
    if (this.inkTheme.add !== null) {
      HanddrawnLiveIcon({ resourceId: 'icon.add', restFrame: this.inkTheme.add,
        animate: this.inkTheme.selection?.animationsEnabled ?? false, iconSize: 28 })
    } else {
      SymbolGlyph($r('sys.symbol.plus'))
        .fontSize(28)
        .fontColor([$r('sys.color.icon_primary')])
        .hitTestBehavior(HitTestMode.None)
        .accessibilityLevel('no')
    }
  }

  @Builder
  private ImmersiveButton() {
    // 与华为浮层工具栏示例相同：真实操作控件位于 Toggle 里面，避免同级透明覆盖层拦截材质触摸。
    Toggle({ type: ToggleType.Button, isOn: $$this.carrierOn }) {
      Button({ type: ButtonType.Circle, stateEffect: false }) {
        this.PlusGlyph()
      }
      .width(PRIMARY_FAB_SIZE_VP)
      .height(PRIMARY_FAB_SIZE_VP)
      .backgroundColor(Color.Transparent)
      .accessibilityText($r('app.string.click_to_create'))
      .onClick(() => { this.handleClick() })
    }
    .width(PRIMARY_FAB_SIZE_VP)
    .height(PRIMARY_FAB_SIZE_VP)
    .padding(0)
    .borderRadius(PRIMARY_FAB_SIZE_VP / 2)
    .selectedColor(Color.Transparent)
    .systemMaterial(this.immersiveMaterial)
    .accessibilityLevel('no')
    .onChange((isOn: boolean) => {
      if (isOn) {
        this.carrierOn = false
      }
    })
    // 触摸冒泡至材质载体后再锁切页，不在子 Button 截断按压。
    .onTouch((event: TouchEvent) => { this.handleTouch(event) })
  }

  @Builder
  private GlassFallback() {
    // 绘制顺序（Stack 后声明者在上）：毛玻璃 Button（唯一可点击）→ 体积感表面层 →
    // 圆环边缘高光层 →「+」符号（最上层，不受任何玻璃装饰层覆盖）。
    // stateEffect 置 false：按压反馈交给 pressShadow，避免系统内建按压态与它互相叠加。
    Stack({ alignContent: Alignment.Center }) {
      Button({ type: ButtonType.Circle, stateEffect: false })
        .width(PRIMARY_FAB_SIZE_VP)
        .height(PRIMARY_FAB_SIZE_VP)
        .borderRadius(PRIMARY_FAB_SIZE_VP / 2)
        // 透明底色是毛玻璃的前提：实心色会盖在模糊层之上，模糊就看不见了。
        .backgroundColor(Color.Transparent)
        .backgroundBlurStyle(BlurStyle.Thin)
        // 阴影档位沿用实机校准结果（OUTER_DEFAULT_XS = 3 级灰度落差，与底栏胶囊一致）。
        .shadow(ShadowStyle.OUTER_DEFAULT_XS)
        .visualEffect(
          new hdsEffect.HdsEffectBuilder()
            .pressShadow(this.pressShadowType)
            .buildEffect()
        )
        .onTouch((event: TouchEvent) => { this.handleTouch(event) })
        .accessibilityText($r('app.string.click_to_create'))
        .onClick(() => { this.handleClick() })

      // 体积感表面层：极低不透明度系统色，让浅/深/纯色背景下都有稳定可见的玻璃体积感；
      // 透明度很低，不构成实心底色，不遮毛玻璃；不拦触摸，可点击的始终只有 Button。
      Circle()
        .width(PRIMARY_FAB_SIZE_VP)
        .height(PRIMARY_FAB_SIZE_VP)
        .fill($r('sys.color.font_primary'))
        .opacity(0.06)
        .hitTestBehavior(HitTestMode.None)

      // 圆环边缘高光层：Canvas 在圆周描 1vp 圆环，颜色用 conic 渐变——峰值方向/强度由
      // lightDirectionTurns/lightIntensity 入参驱动，无外部光源时为静态约定方向；不拦触摸。
      Canvas(this.ringCanvasCtx)
        .width(PRIMARY_FAB_SIZE_VP)
        .height(PRIMARY_FAB_SIZE_VP)
        .onReady(() => {
          this.ringReady = true
          this.drawEdgeRing()
        })
        .hitTestBehavior(HitTestMode.None)

      // 「+」符号最后画：位于所有玻璃装饰层之上，只显示不抢点击。
      // 保持原字号与系统自适应颜色；点击/按压仍只由下面的 Button 处理。
      this.PlusGlyph()
    }
  }

  build() {
    Stack({ alignContent: Alignment.Center }) {
      if (this.immersiveMaterial) {
        this.ImmersiveButton()
      } else {
        this.GlassFallback()
      }
    }
    .width(PRIMARY_FAB_SIZE_VP)
    .height(PRIMARY_FAB_SIZE_VP)
    // Issue #911：根 Stack 实测尺寸变化时记录几何事件（只在真正变化时写）。
    .onAreaChange((oldArea: Area, newArea: Area) => { this.recordGeometryChange(newArea) })
  }
}
