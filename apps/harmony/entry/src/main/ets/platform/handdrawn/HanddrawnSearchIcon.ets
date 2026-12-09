import { HanddrawnLiveIcon } from './HanddrawnLiveIcon'
import { HanddrawnTheme } from './HanddrawnTheme'

@ComponentV2
export struct HanddrawnSearchIcon {
  @Param iconSize: number = 24
  @Param nativeColor: ResourceColor = $r('sys.color.icon_primary')
  @Local private theme: HanddrawnTheme = HanddrawnTheme.instance()

  build() {
    if (this.theme.search !== null) {
      HanddrawnLiveIcon({ resourceId: 'icon.search', restFrame: this.theme.search,
        animate: this.theme.selection?.animationsEnabled ?? false, iconSize: this.iconSize })
    } else {
      Image($r('app.media.ic_search'))
        .width(this.iconSize)
        .height(this.iconSize)
        .fillColor(this.nativeColor)
    }
  }
}
