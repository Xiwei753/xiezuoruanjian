// KeyboardAvoidService — 写作页的键盘避让模式。
//
// 实机现象（LEM-AL00 / API 26，2026-12-14 抓的 AceKeyboard 日志）：
// 键盘抬起时 ArkUI 只把页面根节点压矮（2690→1708px，kh=981），
// `DoKeyboardAvoid ... posY=1168 textH=148 rootH=2690 adjust=0 offset=0` 之后
// 不再按光标位置补一次避让。写作页的滚动体是 RichEditor 自己，光标落在键盘后面时
// 框架不会替它再滚一次，所以表现为「有时候正文不往上弹」。
//
// 官方文档（《TextInput·光标避让》）原文：keyBoardAvoidMode 枚举中的 OFFSET 和 RESIZE
// 在键盘抬起后不支持二次避让；需要光标位置变化后再避让时改用 OFFSET_WITH_CARET /
// RESIZE_WITH_CARET，且「对于滚动容器更推荐使用 RESIZE_WITH_CARET」。
// 写作页就是滚动容器结构，因此进入写作页时显式切到 RESIZE_WITH_CARET，
// 离开时还原进入前的模式，不改设置页、搜索页等其他页面的既有避让行为。
//
// 官方参考：
// - UIContext.setKeyboardAvoidMode / KeyboardAvoidMode：
//   https://developer.huawei.com/consumer/cn/doc/harmonyos-references/arkts-apis-uicontext-uicontext
// - TextInput「光标避让」：
//   https://developer.huawei.com/consumer/cn/doc/harmonyos-references/arkts-common-components-text-input
// SDK 声明：$DEVECO_SDK_HOME/default/openharmony/ets/api/@ohos.arkui.UIContext.d.ts
// （RESIZE_WITH_CARET 自 API 14 起，setKeyboardAvoidMode 自 API 11 起）。
import { KeyboardAvoidMode, UIContext } from '@kit.ArkUI'
import hilog from '@ohos.hilog'
import { PlatformApiResolver } from '../version/PlatformApiResolver'

const TAG = 'KeyboardAvoidService'
const DOMAIN = 0x0000

// KeyboardAvoidMode.RESIZE_WITH_CARET 自 API 14 起。低版本没有该枚举值，
// 保持系统默认模式（写作页另按 RichEditorController.scrollToVisible 补偿光标，
// 见 feature/editor/ui/SujianEditor.ets）。
const CARET_AWARE_RESIZE_MIN_API: number = 14

/**
 * 写作页的键盘避让模式（进程内单例）。
 *
 * `apply()` 在写作页出现时切到 `RESIZE_WITH_CARET`，`restore()` 在页面销毁时还原
 * 进入前的模式。重复 `apply()` 不会覆盖已经保存的旧模式，页面重建（切章）也安全。
 */
export class KeyboardAvoidService {
  private static instance: KeyboardAvoidService
  private previousMode: KeyboardAvoidMode | null = null
  private applied: boolean = false

  static getInstance(): KeyboardAvoidService {
    if (!KeyboardAvoidService.instance) {
      KeyboardAvoidService.instance = new KeyboardAvoidService()
    }
    return KeyboardAvoidService.instance
  }

  /** 进入写作页：页面按键盘压缩，并在光标位置变化后再次避让。 */
  apply(uiContext: UIContext): void {
    if (this.applied) {
      return
    }
    if (!PlatformApiResolver.getInstance().isApiAtLeast(CARET_AWARE_RESIZE_MIN_API)) {
      hilog.info(DOMAIN, TAG,
        `skip RESIZE_WITH_CARET: requires API ${CARET_AWARE_RESIZE_MIN_API}`)
      return
    }
    try {
      const current: KeyboardAvoidMode = uiContext.getKeyboardAvoidMode()
      this.previousMode = current
      if (current !== KeyboardAvoidMode.RESIZE_WITH_CARET) {
        uiContext.setKeyboardAvoidMode(KeyboardAvoidMode.RESIZE_WITH_CARET)
      }
      this.applied = true
      hilog.info(DOMAIN, TAG,
        `keyboard avoid mode: ${current} -> ${KeyboardAvoidMode.RESIZE_WITH_CARET}`)
    } catch (err) {
      // 平台不支持或 UIContext 已失效：保持原模式，不伪造已应用状态。
      this.previousMode = null
      this.applied = false
      hilog.error(DOMAIN, TAG, `apply failed: ${JSON.stringify(err)}`)
    }
  }

  /** 离开写作页：还原进入前的避让模式（没成功切换过时什么也不做）。 */
  restore(uiContext: UIContext): void {
    const previous: KeyboardAvoidMode | null = this.previousMode
    this.previousMode = null
    this.applied = false
    if (previous === null) {
      return
    }
    try {
      uiContext.setKeyboardAvoidMode(previous)
      hilog.info(DOMAIN, TAG, `keyboard avoid mode restored: ${previous}`)
    } catch (err) {
      hilog.error(DOMAIN, TAG, `restore failed: ${JSON.stringify(err)}`)
    }
  }
}
