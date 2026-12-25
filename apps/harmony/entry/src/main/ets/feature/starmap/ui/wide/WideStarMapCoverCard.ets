// WideStarMapCoverCard — 宽屏星图页的单张竖向封面卡片。
//
// 与 WideProjectCoverCard 共用同一套网格尺寸与视觉结构（宽:高 = 0.72）：
// 顶部书名区、折角、分隔线、正文、右下打开入口、左下更新时间。
// 本组件只负责一张星图卡的视觉与点击 / 长按菜单，不读取 ViewModel、不调用 Core。

import { StarMapMeta } from '../../../../corebridge/dto/StarMapDtos'
import { DesignTokens } from '../../../../ui/theme/DesignTokens'

// 与作品封面相同的竖向比例（宽:高 = 0.72），卡片宽度由父级网格列宽决定。
const COVER_ASPECT_RATIO: number = 0.72
const COVER_FOLD_SIZE_PERCENT: string = '12.6%'
const COVER_HORIZONTAL_PADDING_PERCENT: string = '8.9%'
const COVER_HEADER_RIGHT_PADDING_PERCENT: string = '17.8%'
const COVER_HEADER_VERTICAL_PADDING_PERCENT: string = '5.5%'
const COVER_BODY_BOTTOM_PADDING_PERCENT: string = '6.7%'

@ComponentV2
export struct WideStarMapCoverCard {
  @Param starmap: StarMapMeta = {
    accentColor: '',
    createdAt: 0,
    description: '',
    projectId: null,
    starmapId: '',
    title: '',
    updatedAt: 0
  }
  /** 点击卡片：打开星图。 */
  @Param onOpen: (starmapId: string, starmapTitle: string) => void =
    (_starmapId: string, _starmapTitle: string): void => {}
  /** 长按菜单：重命名当前星图。 */
  @Param onRename: (starmap: StarMapMeta) => void = (_starmap: StarMapMeta): void => {}
  /** 长按菜单：删除当前星图。 */
  @Param onDelete: (starmap: StarMapMeta) => void = (_starmap: StarMapMeta): void => {}

  // 封面上的更新时间使用绝对时间，与宽屏作品书封和 Qt 端一致。
  private formatEditedAt(timestamp: number): string {
    if (!timestamp || timestamp <= 0) {
      return ''
    }
    const date = new Date(timestamp)
    if (isNaN(date.getTime())) {
      return ''
    }
    const year = String(date.getFullYear()).slice(-2)
    const month = date.getMonth() + 1
    const day = date.getDate()
    const hour = String(date.getHours()).padStart(2, '0')
    const minute = String(date.getMinutes()).padStart(2, '0')
    return `${year}/${month}/${day} ${hour}:${minute}`
  }

  // 长按菜单：重命名 / 删除都只派发当前星图，处理入口在页面。
  @Builder
  CoverMenu() {
    Menu() {
      MenuItem({ content: '重命名' })
        .onClick(() => {
          this.onRename(this.starmap)
        })
      MenuItem({ content: '删除' })
        .onClick(() => {
          this.onDelete(this.starmap)
        })
    }
  }

  build() {
    Stack({ alignContent: Alignment.TopEnd }) {
      Column() {
        // 封面标题区：与作品书封相同的行高和内边距。
        Row() {
          Text(this.starmap.title)
            .fontSize(15)
            .fontWeight(FontWeight.Medium)
            .fontColor($r('sys.color.font_primary'))
            .maxLines(2)
            .textOverflow({ overflow: TextOverflow.Ellipsis })
            .width('100%')
            .textAlign(TextAlign.Start)
        }
        .width('100%')
        .padding({
          left: COVER_HORIZONTAL_PADDING_PERCENT,
          right: COVER_HEADER_RIGHT_PADDING_PERCENT,
          top: COVER_HEADER_VERTICAL_PADDING_PERCENT,
          bottom: COVER_HEADER_VERTICAL_PADDING_PERCENT
        })
        .alignItems(VerticalAlign.Center)

        Divider()
          .width('100%')
          .color($r('sys.color.comp_background_gray'))

        Column() {
          if (this.starmap.description.length > 0) {
            Text(this.starmap.description)
              .fontSize(12)
              .fontColor($r('sys.color.font_secondary'))
              .maxLines(2)
              .textOverflow({ overflow: TextOverflow.Ellipsis })
              .width('100%')
              .textAlign(TextAlign.Start)
          }

          Blank()

          Text('打开')
            .fontSize(13)
            .fontWeight(FontWeight.Medium)
            .fontColor($r('sys.color.font_primary'))
            .width('100%')
            .textAlign(TextAlign.End)

          Text(this.formatEditedAt(this.starmap.updatedAt))
            .fontSize(11)
            .fontColor($r('sys.color.font_secondary'))
            .maxLines(1)
            .textOverflow({ overflow: TextOverflow.Ellipsis })
            .width('100%')
            .textAlign(TextAlign.Start)
            .margin({ top: 4 })
        }
        .width('100%')
        .layoutWeight(1)
        .padding({
          left: COVER_HORIZONTAL_PADDING_PERCENT,
          right: COVER_HORIZONTAL_PADDING_PERCENT,
          top: COVER_HEADER_VERTICAL_PADDING_PERCENT,
          bottom: COVER_BODY_BOTTOM_PADDING_PERCENT
        })
        .alignItems(HorizontalAlign.Start)
      }
      .width('100%')
      .height('100%')

      // 右上折角：与作品封面相同。
      Row()
        .width(COVER_FOLD_SIZE_PERCENT)
        .aspectRatio(1)
        .backgroundColor($r('sys.color.comp_background_gray'))
        .rotate({ angle: 45 })
        .translate({ x: '50%', y: '-50%' })
    }
    .width('100%')
    .aspectRatio(COVER_ASPECT_RATIO)
    .borderRadius(DesignTokens.cardRadius)
    .backgroundColor($r('sys.color.ohos_id_color_card_bg'))
    .clip(true)
    .shadow({
      radius: DesignTokens.shadowLight.radius,
      color: DesignTokens.shadowLight.color,
      offsetY: DesignTokens.shadowLight.offsetY
    })
    .onClick(() => {
      this.onOpen(this.starmap.starmapId, this.starmap.title)
    })
    .bindContextMenu(this.CoverMenu, ResponseType.LongPress)
    .accessibilityText(this.starmap.title)
  }
}
