// 宽屏工作台右侧工具轨。

import { DesignTokens } from '../../../../ui/theme/DesignTokens'

interface ToolRailEntry {
  key: string
  label: string
}

@ComponentV2
export struct WideToolRail {
  @Param selectedToolKey: string = 'starmap'
  @Param onSelectTool: (key: string) => void = () => {}

  private tools: ToolRailEntry[] = [
    { key: 'starmap', label: '星图' },
    { key: 'ai', label: 'AI' },
    { key: 'tags', label: '标签' }
  ]

  @Builder
  ToolButton(entry: ToolRailEntry) {
    Column() {
      Text(entry.label)
        .fontSize(entry.key === 'ai' ? 12 : 11)
        .fontWeight(this.selectedToolKey === entry.key ? FontWeight.Bold : FontWeight.Normal)
        .fontColor($r('sys.color.font_primary'))
        .maxLines(1)
        .textOverflow({ overflow: TextOverflow.Ellipsis })
    }
    .width('100%')
    .height(52)
    .justifyContent(FlexAlign.Center)
    .borderRadius(DesignTokens.radiusSm)
    .backgroundColor(this.selectedToolKey === entry.key
      ? $r('sys.color.comp_background_gray')
      : Color.Transparent)
    .onClick(() => {
      this.onSelectTool(entry.key)
    })
  }

  build() {
    Column() {
      ForEach(this.tools, (entry: ToolRailEntry) => {
        this.ToolButton(entry)
      }, (entry: ToolRailEntry) => entry.key)

    }
    .width('100%')
    .height('100%')
    .padding({ top: 8, bottom: 8 })
    .alignItems(HorizontalAlign.Center)
    .border({ width: { left: 1 }, color: $r('sys.color.comp_divider') })
    .backgroundColor($r('sys.color.background_secondary'))
  }
}
