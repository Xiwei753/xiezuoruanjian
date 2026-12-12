import test from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'

const source = path => readFileSync(new URL(path, import.meta.url), 'utf8')
const button = source('../WritingOperationsButton.ets')
const screen = source('../WritingScreen.ets')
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
  assert.match(capsule, /Row\(\) \{[\s\S]*?ForEach\(sortedHeaderTrailingActions[\s\S]*?this\.extraActionBuilder\(\)\s*\}[\s\S]*?\.systemMaterial\(/)
})

test('fallback and wide layouts group more with existing top-right actions', () => {
  assert.match(screen, /ForEach\(sortedHeaderTrailingActions\(this\.headerActions\)[\s\S]*?this\.CompactOperationsButton\(\)\s*\}\s*\.height\(44\)/)
  assert.match(wide, /ForEach\(sortedHeaderTrailingActions\(this\.headerActions\)[\s\S]*?WritingOperationsButton\(\{[\s\S]*?hasChapter: this\.hasChapter,[\s\S]*?\.borderRadius\(DesignTokens\.radiusPill\)/)
  assert.match(workbench, /WideWritingToolbar\(\{[\s\S]*?hasChapter: this\.hasChapter/)
})
