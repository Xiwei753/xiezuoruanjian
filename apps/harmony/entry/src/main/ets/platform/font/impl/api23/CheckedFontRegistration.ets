import { text } from '@kit.ArkGraphics2D'

// The checked loader reports invalid fonts rather than silently falling back.
export async function loadCheckedEditorFont(family: string, path: string): Promise<void> {
  await text.FontCollection.getGlobalInstance().loadFontWithCheck(family, `file://${path}`)
}
