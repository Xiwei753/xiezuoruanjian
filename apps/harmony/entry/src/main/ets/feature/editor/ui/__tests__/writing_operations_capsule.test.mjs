import test from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'

const source = path => readFileSync(new URL(path, import.meta.url), 'utf8')
const button = source('../WritingOperationsButton.ets')
const screen = source('../WritingScreen.ets')
const editor = source('../SujianEditor.ets')
const wide = source('../wide/WideWritingToolbar.ets')
const workbench = source('../wide/WideWritingWorkbench.ets')
const hds = source('../../../../app/navigation/impl/api23/HdsWritingDestinationApi23.ets')
const stack = source('../../../../app/navigation/impl/api23/HeaderTitleBarStack.ets')
const capsule = source('../../../../app/navigation/impl/api23/HeaderActionCapsule.ets')

test('proofing, annotation and replay share a single menu', () => {
  assert.match(button, /MenuItem\(\{ content: this\.proofingLabel\(\) \}\)\s*\.enabled\(this\.hasChapter\)\s*\.onClick\(\(\) => \{ this\.onProofing\(\) \}\)/)
  assert.match(button, /MenuItem\(\{ content: '标注' \}\)\s*\.onClick\(\(\) => \{ this\.onAnnotation\(\) \}\)/)
  assert.match(button, /MenuItem\(\{ content: '写作回放' \}\)\s*\.onClick\(\(\) => \{ this\.onReplay\(\) \}\)/)
  assert.match(button, /\.bindMenu\(this\.WritingOperationsMenu\)/)
  assert.match(screen, /private openProofingSheet\(\): void \{[\s\S]*?this\.correctionCoordinator\.refreshResourceState\(\)[\s\S]*?this\.correctionSheetOpen = true/)
  assert.doesNotMatch(screen + wide, /(?:Compact)?ProofingButton\(|WritingOperationsMenu\(/)
})

test('the extra HDS action renders inside the existing capsule only on the writing destination', () => {
  assert.match(screen, /writingActionBuilder: \(\): void => \{ this\.CompactOperationsButton\(\) \}/)
  assert.match(hds, /hasExtraAction: true,\s*extraActionBuilder: \(\): void => \{ this\.writingActionBuilder\(\) \}/)
  assert.match(stack, /hasExtraAction: boolean = false/)
  assert.match(stack, /HeaderActionCapsule\(\{[\s\S]*?extraActionBuilder: \(\): void => \{ this\.extraActionBuilder\(\) \}/)
  assert.match(capsule, /Row\(\) \{[\s\S]*?this\.extraActionBuilder\(\)\s*ForEach\(sortedHeaderTrailingActions[\s\S]*?\.systemMaterial\(/)
})

test('fallback and wide layouts group more with existing top-right actions', () => {
  assert.match(screen, /this\.CompactOperationsButton\(\)\s*ForEach\(sortedHeaderTrailingActions\(this\.headerActions\)[\s\S]*?\.height\(44\)/)
  assert.match(wide, /WritingOperationsButton\(\{[\s\S]*?hasChapter: this\.hasChapter,[\s\S]*?ForEach\(sortedHeaderTrailingActions\(this\.headerActions\)[\s\S]*?\.borderRadius\(DesignTokens\.radiusPill\)/)
  assert.match(workbench, /WideWritingToolbar\(\{[\s\S]*?hasChapter: this\.hasChapter/)
})

test('the compact HDS title bar uses a native gradient with the page tint and no unused scroller', () => {
  assert.match(hds, /enableComponentSafeArea: true/)
  assert.match(hds, /avoidLayoutSafeArea: true/)
  assert.match(hds, /enableScrollEffect: false,\s*scrollEffectType: ScrollEffectType\.GRADIENT_BLUR/)
  assert.match(hds, /backgroundStyle: \{ backgroundColor: \$r\('sys\.color\.background_secondary'\), blurRadius: \d+, maskExtraHeight: \d+ \}/)
  assert.doesNotMatch(hds, /bindToScrollable/)
  assert.match(screen, /EditorPane\(\) \{[\s\S]*?\.clip\(false\)[\s\S]*?sys\.color\.background_secondary/)
})

test('only compact HDS writing uses a reduced top inset and unclipped editor edge', () => {
  assert.match(screen, /immersiveTopEdge: this\.useHdsNav && this\.layoutMode !== WideLayoutMode\.Wide/)
  assert.match(editor, /RichEditor\([\s\S]*?\.clip\(this\.immersiveTopEdge \? false : undefined\)/)
  assert.match(editor, /top: this\.immersiveTopEdge \? 8 : EDITOR_TOP_PADDING_VP/)
  assert.match(hds, /if \(this\.showTitleBar\) \{[\s\S]*?\.ignoreLayoutSafeArea\(\[LayoutSafeAreaType\.SYSTEM\], \[LayoutSafeAreaEdge\.TOP\]\)[\s\S]*?\.hitTestBehavior\(HitTestMode\.None\)/)
})

test('compact writing owns full-width backdrop blur and does not draw a chapter title', () => {
  assert.match(hds, /HeaderTitleBarStack\(\{\s*backgroundBlurRadiusVp: 24,/)
  assert.doesNotMatch(hds, /@Param title:|title: this\.title/)
  assert.doesNotMatch(screen, /Text\(this\.chapterTitle\)|HdsWritingDestinationApi23\(\{\s*title:/)
  assert.match(stack, /if \(this\.title === ''\) \{\s*Blank\(\)\.layoutWeight\(1\)/)
  assert.match(stack, /\.width\('100%'\)\s*(?:\/\/[^\n]*\n\s*)*\.height\(this\.backgroundBlurRadiusVp > 0 \? '100%' : undefined\)\s*\.backdropBlur\(this\.backgroundBlurRadiusVp > 0 \? this\.backgroundBlurRadiusVp : undefined\)/)
})
