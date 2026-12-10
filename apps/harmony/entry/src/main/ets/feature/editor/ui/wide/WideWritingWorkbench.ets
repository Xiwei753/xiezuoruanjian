// WideWritingWorkbench — 宽屏写作整页工作台（Issue #972）。
//
// 结构是真实布局流，不是旧宽屏分支的包装：
//
//   ┌──────────────────── 顶部贯通工具条 64vp ────────────────────┐
//   │ 返回 / 撤销 / 重做   字体 / 段落 / 替换   同步 / 搜索 / 设置 │
//   ├──────────┬─┬──────────────────────────────┬─┬──────────┬────┤
//   │ 章节树   │分│        编辑正文纸面          │分│ 工具面板 │工具│
//   │ 320vp    │隔│        （唯一 SujianEditor）  │隔│ 240vp    │轨  │
//   │          │条│                              │条│          │56vp│
//   │          │  │  底部：速度/进度/时间/保存    │  │          │    │
//   └──────────┴─┴──────────────────────────────┴─┴──────────┴────┘
//
// - 编辑正文由 WritingScreen 通过 @BuilderParam 传入现有 EditorBody()，
//   SujianEditor、IME、dispatcher、selection、viewport 全部只有那一份；
//   展开/收起/拖动只改布局宽度，不换编辑会话。
// - 左右面板收起后是同一工作台的两个状态：左栏留下贴边 handle，
//   右栏留下同一条分隔 handle + 最右常驻 rail。
// - 本组件不引入一级导航/底栏，外壳的 showPrimaryNavigation 由 Shell 处理。

import { ActionRole, ActionSlot } from '../../../../app/navigation/ScreenSemantics'
import { VolumeTree } from '../../../../corebridge/dto/ProjectDtos'
import { AnnotationObjectRefDto } from '../../../../corebridge/dto/AnnotationDtos'
import { DesignTokens } from '../../../../ui/theme/DesignTokens'
import { WIDE_TOOL_RAIL_WIDTH_VP } from '../../../../app/navigation/wide/WideLayoutMode'
import { WideChapterTree } from './WideChapterTree'
import { WidePaneDivider } from './WidePaneDivider'
import { WideToolPanel } from './WideToolPanel'
import { WideToolRail } from './WideToolRail'
import { WideWritingStatus } from './WideWritingStatus'
import { WideWritingToolbar } from './WideWritingToolbar'

const TOP_BAR_HANDLE_HEIGHT_VP: number = 28
// 正文纸面直接铺满分隔条之间的区域，参考图没有额外的左右留白。
const EDITOR_PAPER_MARGIN_VP: number = 0

@ComponentV2
export struct WideWritingWorkbench {
  // ── 顶部工具条 ──
  @Param topBarCollapsed: boolean = false
  @Param onToggleTopBar: () => void = () => {}
  @Param safeTopVp: number = 0
  @Param headerActions: ActionSlot[] = []
  @Param lineSpacing: number = 0
  @Param onBack: () => void = () => {}
  @Param onUndo: () => void = () => {}
  @Param onRedo: () => void = () => {}
  @Param onLineSpacingChange: (value: number) => void = () => {}
  @Param onHeaderAction: (role: ActionRole) => void = () => {}
  /** Issue #1017：轻量校对入口及写作操作菜单。 */
  @Param proofingSuggestionCount: number = 0
  @Param isProofing: boolean = false
  @Param onOpenProofing: () => void = () => {}
  @Param onOpenAnnotation: () => void = () => {}
  @Param onOpenProofReplay: () => void = () => {}

  // ── 左侧章节树 ──
  @Param projectTitle: string = ''
  @Param volumeTrees: VolumeTree[] = []
  @Param expandedVolumes: Set<string> = new Set<string>()
  @Param selectedChapterId: string = ''
  @Param isTreeLoading: boolean = false
  @Param projectTreeError: boolean = false
  @Param onToggleVolume: (volumeId: string) => void = () => {}
  @Param onSelectChapter: (chapterId: string, chapterTitle: string, volumeId: string) => void = () => {}
  @Param onCreateVolume: () => void = () => {}
  @Param onCreateChapter: (volumeId: string) => void = () => {}
  @Param onDeleteVolume: (volumeId: string) => void = () => {}
  @Param onDeleteChapter: (chapterId: string) => void = () => {}
  @Param onRetryTree: () => void = () => {}

  // ── 布局状态（全部由 WritingScreen 持有）──
  @Param hasChapter: boolean = false
  @Param leftPaneCollapsed: boolean = false
  @Param rightPaneCollapsed: boolean = false
  @Param toolRailHidden: boolean = false
  @Param chapterNavWidthVp: number = 0
  @Param chapterNavMinWidthVp: number = 0
  @Param chapterNavMaxWidthVp: number = 0
  @Param toolPaneWidthVp: number = 0
  @Param toolPaneMinWidthVp: number = 0
  @Param toolPaneMaxWidthVp: number = 0
  @Param selectedToolKey: string = 'starmap'
  @Param projectId: string = ''
  @Param annotationTarget: AnnotationObjectRefDto | null = null
  @Param onAnnotationChanged: () => void = () => {}
  @Param onOpenStarMap: (starmapId: string, starmapTitle: string) => void =
    (_starmapId: string, _starmapTitle: string): void => {}
  @Param onChapterNavResize: (widthVp: number) => void = () => {}
  @Param onToolPaneResize: (widthVp: number) => void = () => {}
  @Param onCollapseChapterTree: () => void = () => {}
  @Param onExpandChapterTree: () => void = () => {}
  @Param onCollapseToolPane: () => void = () => {}
  @Param onExpandToolPane: () => void = () => {}
  @Param onSelectTool: (key: string) => void = () => {}
  @Param onToolRailHiddenChange: (hidden: boolean) => void = (_hidden: boolean) => {}
  @Param onRowWidthChange: (widthVp: number) => void = () => {}

  // ── 正文列底部状态 ──
  @Param sessionCharsPerHour: number | null = null
  @Param progressCurrent: number = 0
  // Core 没有「目标字数」字段；默认 0 表示未设置，状态栏不伪造分母。
  @Param progressTarget: number = 0
  @Param onSaveDailyGoal: (goal: number) => Promise<boolean> = async (_goal: number): Promise<boolean> => false
  @Param clockText: string = ''
  @Param saveStatus: string = ''
  @Param saveStatusColor: ResourceColor = '#0A59F7'

  /** WritingScreen 唯一的 EditorBody()：内部是唯一 SujianEditor 和编辑会话。 */
  @Builder
  emptyEditor() {}

  @BuilderParam editorContent: () => void = this.emptyEditor

  @Builder
  ChapterTreeSlot() {
    WideChapterTree({
      projectTitle: this.projectTitle,
      volumeTrees: this.volumeTrees,
      expandedVolumes: this.expandedVolumes,
      selectedChapterId: this.selectedChapterId,
      isLoading: this.isTreeLoading,
      loadError: this.projectTreeError,
      onToggleVolume: (volumeId: string): void => {
        this.onToggleVolume(volumeId)
      },
      onSelectChapter: (chapterId: string, chapterTitle: string, volumeId: string): void => {
        this.onSelectChapter(chapterId, chapterTitle, volumeId)
      },
      onCreateVolume: (): void => {
        this.onCreateVolume()
      },
      onCreateChapter: (volumeId: string): void => {
        this.onCreateChapter(volumeId)
      },
      onDeleteVolume: (volumeId: string): void => {
        this.onDeleteVolume(volumeId)
      },
      onDeleteChapter: (chapterId: string): void => {
        this.onDeleteChapter(chapterId)
      },
      onRetry: (): void => {
        this.onRetryTree()
      }
    })
      .width(this.chapterNavWidthVp)
      .height('100%')
  }

  @Builder
  ToolRailSlot() {
    WideToolRail({
      selectedToolKey: this.selectedToolKey,
      onSelectTool: (key: string): void => {
        this.onSelectTool(key)
      }
    })
      .width(WIDE_TOOL_RAIL_WIDTH_VP)
      .height('100%')
  }

  @Builder
  WritingColumns() {
    Row() {
      // 左：章节树 / 收起后的贴边 handle
      if (this.leftPaneCollapsed) {
        WidePaneDivider({
          side: 'left',
          collapsed: true,
          minWidthVp: this.chapterNavMinWidthVp,
          maxWidthVp: this.chapterNavMaxWidthVp,
          onExpand: (): void => {
            this.onExpandChapterTree()
          }
        })
      } else {
        this.ChapterTreeSlot()

        WidePaneDivider({
          side: 'left',
          collapsed: false,
          widthVp: this.chapterNavWidthVp,
          minWidthVp: this.chapterNavMinWidthVp,
          maxWidthVp: this.chapterNavMaxWidthVp,
          onResize: (widthVp: number): void => {
            this.onChapterNavResize(widthVp)
          },
          onCollapse: (): void => {
            this.onCollapseChapterTree()
          }
        })
      }

      // 中：正文列（纸张面 + 底部状态）。editorContent 是页面唯一的 EditorBody。
      Column() {
        // 纸张感正文面：折叠/拖拽只改变这里的可用宽度，不重建编辑会话。
        Column() {
          if (this.hasChapter) {
            this.editorContent()
          } else {
            Column() {
              Text('从左侧选择或新建章节')
                .fontSize(16)
                .fontColor($r('sys.color.font_secondary'))
            }
            .width('100%')
            .height('100%')
            .justifyContent(FlexAlign.Center)
            .alignItems(HorizontalAlign.Center)
          }
        }
        .width('100%')
        .layoutWeight(1)
        .margin({
          left: EDITOR_PAPER_MARGIN_VP,
          right: EDITOR_PAPER_MARGIN_VP,
          bottom: EDITOR_PAPER_MARGIN_VP
        })
        .borderRadius(DesignTokens.radiusLg)
        .clip(true)
        .backgroundColor($r('sys.color.ohos_id_color_card_bg'))
        .shadow({
          radius: DesignTokens.shadowLight.radius,
          color: DesignTokens.shadowLight.color,
          offsetY: DesignTokens.shadowLight.offsetY
        })

        WideWritingStatus({
          sessionCharsPerHour: this.sessionCharsPerHour,
          progressCurrent: this.progressCurrent,
          progressTarget: this.progressTarget,
          onSaveDailyGoal: this.onSaveDailyGoal,
          toolRailHidden: this.toolRailHidden,
          clockText: this.clockText,
          saveStatus: this.saveStatus,
          saveStatusColor: this.saveStatusColor
        })
          .width('100%')
      }
      .layoutWeight(1)
      .height('100%')
      .backgroundColor($r('sys.color.background_secondary'))

      if (!this.toolRailHidden) {
        // 分隔线只控制面板展开状态；隐藏右侧时保留这个状态。
        if (this.rightPaneCollapsed) {
          WidePaneDivider({
            side: 'right',
            collapsed: true,
            minWidthVp: this.toolPaneMinWidthVp,
            maxWidthVp: this.toolPaneMaxWidthVp,
            onExpand: (): void => {
              this.onExpandToolPane()
            }
          })
        } else {
          WidePaneDivider({
            side: 'right',
            collapsed: false,
            widthVp: this.toolPaneWidthVp,
            minWidthVp: this.toolPaneMinWidthVp,
            maxWidthVp: this.toolPaneMaxWidthVp,
            onResize: (widthVp: number): void => {
              this.onToolPaneResize(widthVp)
            },
            onCollapse: (): void => {
              this.onCollapseToolPane()
            }
          })

          WideToolPanel({
            toolKey: this.selectedToolKey,
            projectId: this.projectId,
            annotationTarget: this.annotationTarget,
            onAnnotationChanged: (): void => {
              this.onAnnotationChanged()
            },
            onClose: (): void => {
              this.onCollapseToolPane()
            },
            onOpenStarMap: (starmapId: string, starmapTitle: string): void => {
              this.onOpenStarMap(starmapId, starmapTitle)
            }
          })
            .width(this.toolPaneWidthVp)
            .height('100%')
        }

        this.ToolRailSlot()
      }
    }
    .width('100%')
    .height('100%')
    .onAreaChange((_oldArea: Area, newArea: Area): void => {
      this.onRowWidthChange(Number(newArea.width))
    })
  }

  @Builder
  WorkbenchContent() {
    Column() {
      if (!this.topBarCollapsed) {
        WideWritingToolbar({
          safeTopVp: this.safeTopVp,
          leadingWidthVp: this.leftPaneCollapsed ? 0 : this.chapterNavWidthVp,
          headerActions: this.headerActions,
          lineSpacing: this.lineSpacing,
          onBack: (): void => {
            this.onBack()
          },
          onUndo: (): void => {
            this.onUndo()
          },
          onRedo: (): void => {
            this.onRedo()
          },
          onLineSpacingChange: (value: number): void => {
            this.onLineSpacingChange(value)
          },
          onHeaderAction: (role: ActionRole): void => {
            this.onHeaderAction(role)
          },
          proofingSuggestionCount: this.proofingSuggestionCount,
          isProofing: this.isProofing,
          onOpenProofing: (): void => {
            this.onOpenProofing()
          },
          onOpenAnnotation: (): void => {
            this.onOpenAnnotation()
          },
          onOpenProofReplay: (): void => {
            this.onOpenProofReplay()
          }
        })
          .width('100%')
      }

      Stack({ alignContent: Alignment.Top }) {
        this.WritingColumns()

        Button({ type: ButtonType.Normal, stateEffect: true }) {
          SymbolGlyph(this.topBarCollapsed ? $r('sys.symbol.chevron_down') : $r('sys.symbol.chevron_up'))
            .fontSize(14)
            .fontColor([$r('sys.color.icon_secondary')])
        }
        .width(48)
        .height(TOP_BAR_HANDLE_HEIGHT_VP)
        .margin({ top: this.topBarCollapsed ? this.safeTopVp + 4 : 4 })
        .borderRadius(DesignTokens.radiusPill)
        .backgroundColor($r('sys.color.comp_background_gray'))
        .accessibilityText(this.topBarCollapsed ? '展开写作顶栏' : '收起写作顶栏')
        .onClick(() => { this.onToggleTopBar() })
      }
      .width('100%')
      .layoutWeight(1)
    }
    .width('100%')
    .height('100%')
    .backgroundColor($r('sys.color.background_secondary'))
  }
  build() {
    Stack({ alignContent: Alignment.BottomEnd }) {
      this.WorkbenchContent()
      Button({ type: ButtonType.Normal, stateEffect: true }) {
        SymbolGlyph(this.toolRailHidden ? $r('sys.symbol.chevron_left') : $r('sys.symbol.chevron_right'))
          .fontSize(16)
          .fontColor([$r('sys.color.icon_primary')])
      }
      .width(32)
      .height(32)
      .margin({ right: 8, bottom: 8 })
      .borderRadius(DesignTokens.radiusPill)
      .backgroundColor($r('sys.color.background_secondary'))
      .border({ width: 1, color: $r('sys.color.comp_divider') })
      .zIndex(10)
      .accessibilityText(this.toolRailHidden ? '显示右侧工具栏' : '隐藏右侧工具栏')
      .onClick(() => { this.onToolRailHiddenChange(!this.toolRailHidden) })
    }
    .width('100%')
    .height('100%')
  }

}
