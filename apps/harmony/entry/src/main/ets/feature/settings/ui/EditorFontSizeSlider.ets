const MIN_FONT_SIZE: number = 12
const MAX_FONT_SIZE: number = 72

@ComponentV2
export struct EditorFontSizeSlider {
  @Param value: number = 16
  @Param wideLayout: boolean = false
  @Param onValueChange: (value: number) => void = (_value: number): void => {}
  @Local draftValue: number | null = null

  private sizeLabel(): string {
    return `${this.draftValue ?? this.value}px`
  }

  @Builder
  SizeSlider(width: number | string) {
    Slider({ value: this.value, min: MIN_FONT_SIZE, max: MAX_FONT_SIZE, step: 1 })
      .width(width)
      .accessibilityText($r('app.string.font_size'))
      .showTips(true, this.sizeLabel())
      .onChange((value: number, mode: SliderChangeMode): void => {
        if (mode === SliderChangeMode.End || mode === SliderChangeMode.Click) {
          this.onValueChange(value)
          this.draftValue = null
        } else {
          this.draftValue = value
        }
      })
  }

  build() {
    Row({ space: this.wideLayout ? 12 : 0 }) {
      if (this.wideLayout) {
        Column({ space: 2 }) {
          Text($r('app.string.font_size'))
            .fontSize(15)
          Text(this.sizeLabel())
            .fontSize(11)
            .fontColor($r('sys.color.font_tertiary'))
        }
        .layoutWeight(1)
        .alignItems(HorizontalAlign.Start)
        this.SizeSlider('42%')
      } else {
        Text($r('app.string.font_size'))
          .fontSize(16)
          .layoutWeight(1)
        Text(this.sizeLabel())
          .fontSize(14)
          .margin({ right: 16 })
        this.SizeSlider(120)
      }
    }
    .width('100%')
    .alignItems(VerticalAlign.Center)
  }
}
