// The same chapter actions are used in the HDS capsule and both ArkUI layouts.
@ComponentV2
export struct WritingOperationsButton {
  @Param sizeVp: number = 40
  @Param hasChapter: boolean = false
  @Param suggestionCount: number = 0
  @Param isChecking: boolean = false
  @Param onProofing: () => void = () => {}
  @Param onAnnotation: () => void = () => {}
  @Param onReplay: () => void = () => {}

  private proofingLabel(): string {
    if (this.isChecking) {
      return '校对中'
    }
    return this.suggestionCount > 0 ? `校对 ${this.suggestionCount}` : '校对'
  }

  @Builder
  WritingOperationsMenu() {
    Menu() {
      MenuItem({ content: this.proofingLabel() })
        .enabled(this.hasChapter)
        .onClick(() => { this.onProofing() })
      MenuItem({ content: '标注' })
        .onClick(() => { this.onAnnotation() })
      MenuItem({ content: '写作回放' })
        .onClick(() => { this.onReplay() })
    }
  }

  build() {
    Button({ type: ButtonType.Normal, stateEffect: true }) {
      Text('⋯')
        .fontSize(20)
        .fontColor($r('sys.color.icon_primary'))
    }
    .width(this.sizeVp)
    .height(this.sizeVp)
    .borderRadius(this.sizeVp / 2)
    .backgroundColor(Color.Transparent)
    .accessibilityText('更多写作操作')
    .bindMenu(this.WritingOperationsMenu)
  }
}
