// SearchOverlayController — 窗口内搜索浮层的生命周期。
//
// 与 SettingsOverlayController 同一模式：窗口级 custom dialog 打开在现有页面之上，
// 关闭只 dismiss 对话框，不触碰底层 NavPathStack / 页面滚动位置。
// UIContext 由 AppNavigation 在根导航宿主注册一次。

import hilog from '@ohos.hilog'
import { UIContext, ComponentContent } from '@kit.ArkUI'
import { SearchContext } from '../../../corebridge/dto/SearchDtos'
import { NavigationTransactionCoordinator } from '../../../app/navigation/NavigationTransactionCoordinator'
import { WideLayoutMode, getWideLayoutState } from '../../../app/navigation/wide/WideLayoutMode'
import { SearchScreen } from '../ui/SearchScreen'
import { AppContinuationService } from '../../../platform/continuity/AppContinuationService'
import { ContinuationPayload } from '../../../platform/continuity/ContinuationPayload'

const TAG = 'SearchOverlayController'
const DOMAIN = 0x0000

export interface SearchOverlayArgs {
  context: SearchContext
  compact: boolean
  initialQuery: string
  navPathStack: NavPathStack
  screenTabIndex: number
  onRequestClose: () => void
  onNavigateAway: () => void
}

@Builder
function SearchOverlayBuilder(args: SearchOverlayArgs) {
  SearchScreen({
    navPathStack: args.navPathStack,
    screenTabIndex: args.screenTabIndex,
    overlayLayout: true,
    compactOverlay: args.compact,
    originContext: args.context,
    initialQuery: args.initialQuery,
    onRequestClose: args.onRequestClose,
    onNavigateAway: args.onNavigateAway
  })
}

export class SearchOverlayController {
  private static instance: SearchOverlayController | null = null
  private uiContext: UIContext | null = null
  private dialogContent: ComponentContent<SearchOverlayArgs> | null = null
  private closing: boolean = false
  private underlyingSnapshot: ContinuationPayload | null = null

  static getInstance(): SearchOverlayController {
    if (!SearchOverlayController.instance) {
      SearchOverlayController.instance = new SearchOverlayController()
    }
    return SearchOverlayController.instance
  }

  attachUIContext(uiContext: UIContext): void {
    this.uiContext = uiContext
  }

  isOpen(): boolean {
    return this.dialogContent !== null || this.closing
  }

  /** 设置入口也搜全局；当前分类只参与 Core 排序。 */
  openFromSettings(section: string, onNavigateAway?: () => void): void {
    const context: SearchContext = { originScreen: 'settings' }
    if (section.length > 0) {
      context.currentSettingsSection = section
    }
    this.open(context, '', onNavigateAway)
  }

  open(context: SearchContext, initialQuery: string = '', onNavigateAway: () => void = (): void => {}): void {
    if (this.dialogContent !== null || this.closing) {
      return
    }
    if (!this.uiContext) {
      hilog.error(DOMAIN, TAG, 'UIContext is not attached; cannot open search overlay')
      return
    }
    const coordinator: NavigationTransactionCoordinator = NavigationTransactionCoordinator.getInstance()
    const stack: NavPathStack | null = coordinator.getNavPathStack()
    if (stack === null) {
      hilog.error(DOMAIN, TAG, 'active NavPathStack is null; cannot open search overlay')
      return
    }

    const compact: boolean = getWideLayoutState().current() !== WideLayoutMode.Wide
    const args: SearchOverlayArgs = {
      context: context,
      compact: compact,
      initialQuery: initialQuery,
      navPathStack: stack,
      screenTabIndex: coordinator.getActiveTabIndex(),
      onRequestClose: (): void => { this.close() },
      onNavigateAway: onNavigateAway
    }
    const content = new ComponentContent<SearchOverlayArgs>(
      this.uiContext, wrapBuilder(SearchOverlayBuilder), args)
    this.underlyingSnapshot = AppContinuationService.getInstance().getCurrentPayload()
    this.dialogContent = content

    this.uiContext.getPromptAction().openCustomDialog(content, {
      alignment: DialogAlignment.Center,
      maskColor: compact ? '#40000000' : '#80000000',
      autoCancel: true,
      onDidDisappear: (): void => { this.releaseDialog(content) }
    }).catch((e: Error) => {
      this.releaseDialog(content)
      hilog.error(DOMAIN, TAG, 'openCustomDialog failed: %{public}s', String(e))
    })
  }

  close(): void {
    if (this.dialogContent === null || this.closing || !this.uiContext) {
      return
    }
    const content = this.dialogContent
    this.closing = true
    this.uiContext.getPromptAction().closeCustomDialog(content).catch((e: Error) => {
      this.closing = false
      hilog.error(DOMAIN, TAG, 'closeCustomDialog failed: %{public}s', String(e))
    })
  }

  detachUIContext(uiContext: UIContext): void {
    if (this.uiContext !== uiContext) {
      return
    }
    this.close()
    this.uiContext = null
  }

  private releaseDialog(content: ComponentContent<SearchOverlayArgs>): void {
    if (this.dialogContent !== content) {
      return
    }
    this.dialogContent = null
    this.closing = false
    content.dispose()
    // 底层页面没有离开，不会靠 onShown 恢复接续快照。只有搜索仍拥有快照时才回正。
    const continuation = AppContinuationService.getInstance()
    if (continuation.getCurrentPayload()?.screen === 'search' && this.underlyingSnapshot?.screen !== 'search') {
      if (this.underlyingSnapshot !== null) {
        continuation.updateCurrentScreen(this.underlyingSnapshot)
      } else {
        continuation.clearForScreen('search')
      }
    }
    this.underlyingSnapshot = null
  }
}
