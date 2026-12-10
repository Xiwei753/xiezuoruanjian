import { ComponentContent, UIContext } from '@kit.ArkUI'
import { StarMapRouteParams } from '../../../app/navigation/Routes'
import { getBridge } from '../../../app/AppContext'
import { NativeAnnotationBridge } from '../../../corebridge/native/NativeAnnotationBridge'
import { AnnotationObjectLinkDto, AnnotationObjectRefDto } from '../../../corebridge/dto/AnnotationDtos'
import { SearchContext, SearchResult } from '../../../corebridge/dto/SearchDtos'
import { COMPACT_DIALOG_MASK_COLOR } from '../../../ui/components/CompactDialogs'

interface ChapterLinksDialogArgs {
  source: AnnotationObjectRefDto
  chapterTitle: string
  onOpen: (route: StarMapRouteParams) => void
  onClose: () => void
}

interface ChapterLinkItem {
  link: AnnotationObjectLinkDto
  title: string
}

function starMapIdFor(ref: AnnotationObjectRefDto | undefined): string {
  if (ref?.kind === 'starMap') return ref.objectId
  if (ref?.kind === 'nodeInstance') return ref.starmapId ?? ''
  return ''
}

@Component
struct ChapterLinksDialog {
  @Prop chapterTitle: string = ''
  source: AnnotationObjectRefDto = { kind: 'chapter', projectId: '', objectId: '' }
  onOpen: (route: StarMapRouteParams) => void = () => {}
  onClose: () => void = () => {}

  @State private links: ChapterLinkItem[] = []
  @State private matches: SearchResult[] = []
  @State private query: string = ''
  @State private picking: boolean = false
  @State private busy: boolean = true
  @State private errorMessage: string = ''
  private annotationBridge: NativeAnnotationBridge = new NativeAnnotationBridge()

  async aboutToAppear(): Promise<void> {
    await this.refresh()
    this.picking = this.links.length === 0 && this.errorMessage.length === 0
    this.busy = false
  }

  private async describe(link: AnnotationObjectLinkDto): Promise<ChapterLinkItem> {
    const ref = link.target.objectRef
    const mapId = starMapIdFor(ref)
    if (mapId.length === 0 || ref === undefined) {
      return { link: link, title: link.label ?? '其他链接' }
    }
    if (ref.kind === 'nodeInstance') {
      const graph = await getBridge().getStarMapGraph(mapId)
      const node = graph.data?.nodes.find((item) => item.id === ref.objectId)
      return { link: link, title: `星图节点：${link.label ?? node?.title ?? '目标不可用'}` }
    }
    const map = await getBridge().getStarMap(mapId)
    return { link: link, title: `星图：${link.label ?? map.data?.title ?? '目标不可用'}` }
  }

  private async refresh(): Promise<void> {
    const result = await this.annotationBridge.listLinksForSource(this.source)
    if (!result.success || result.data === undefined) {
      this.errorMessage = result.userMessage ?? '无法读取章节链接'
      return
    }
    this.links = await Promise.all(result.data.map((link) => this.describe(link)))
  }

  private async search(): Promise<void> {
    const query = this.query.trim()
    this.errorMessage = ''
    this.matches = []
    if (query.length === 0) return
    this.busy = true
    const context: SearchContext = { originScreen: 'writing', currentProjectId: this.source.projectId }
    const searches = await Promise.all([
      getBridge().globalSearchPage(query, 'starmapTitle', 25, null, context),
      getBridge().globalSearchPage(query, 'starmapNode', 25, null, context)
    ])
    const maps = searches[0]
    const nodes = searches[1]
    this.matches = (maps.data?.items ?? []).concat(nodes.data?.items ?? [])
    if (!maps.success || !nodes.success) this.errorMessage = '部分星图搜索未完成，请重试'
    if (this.matches.length === 0 && this.errorMessage.length === 0) this.errorMessage = '没找到星图或节点'
    this.busy = false
  }

  private async add(item: SearchResult): Promise<void> {
    const mapId = item.target.starmapId
    if (mapId === null) return
    const projectId = item.target.projectId ?? ''
    const nodeId = item.target.nodeId
    const ref: AnnotationObjectRefDto = nodeId === null
      ? { kind: 'starMap', projectId: projectId, objectId: mapId }
      : { kind: 'nodeInstance', projectId: projectId, starmapId: mapId, objectId: nodeId }
    const alreadyLinked = this.links.some((item) => {
      const existing = item.link.target.objectRef
      return existing?.kind === ref.kind && existing.objectId === ref.objectId &&
        starMapIdFor(existing) === mapId
    })
    if (alreadyLinked) {
      this.errorMessage = '这个目标已添加'
      return
    }
    this.busy = true
    this.errorMessage = ''
    const result = await this.annotationBridge.createLink(this.source, { objectRef: ref })
    if (result.success && result.data !== undefined) {
      this.links = this.links.concat(await this.describe(result.data))
    } else {
      this.errorMessage = result.userMessage ?? '无法添加链接'
    }
    this.busy = false
  }

  private async remove(link: AnnotationObjectLinkDto): Promise<void> {
    this.busy = true
    this.errorMessage = ''
    const result = await this.annotationBridge.deleteLink(this.source.projectId, link.linkId)
    if (result.success && result.data === true) {
      this.links = this.links.filter((item) => item.link.linkId !== link.linkId)
    } else {
      this.errorMessage = result.userMessage ?? '无法移除链接'
    }
    this.busy = false
  }

  private async follow(link: AnnotationObjectLinkDto): Promise<void> {
    this.busy = true
    this.errorMessage = ''
    const result = await this.annotationBridge.resolveLink(link.target)
    const ref = result.data?.target.objectRef
    const mapId = starMapIdFor(ref)
    if (result.data?.state !== 'exists' || mapId.length === 0) {
      this.busy = false
      this.errorMessage = result.userMessage ?? (result.data?.state === 'projectNotDownloaded'
        ? '目标作品尚未下载' : '链接目标不存在或不能打开')
      return
    }
    const meta = await getBridge().getStarMap(mapId)
    const route: StarMapRouteParams = {
      starmapId: mapId, starmapTitle: meta.data?.title ?? '',
      focusKind: ref?.kind === 'nodeInstance' ? 'node' : undefined,
      focusId: ref?.kind === 'nodeInstance' ? ref.objectId : undefined
    }
    this.onOpen(route)
  }

  build() {
    Column({ space: 12 }) {
      Text(`超链接：${this.chapterTitle}`).fontSize(20).fontWeight(FontWeight.Medium).maxLines(1)
      if (this.picking) {
        Row({ space: 8 }) {
          TextInput({ text: this.query, placeholder: '搜索星图或节点' })
            .layoutWeight(1)
            .onChange((value: string) => { this.query = value })
            .onSubmit(() => { if (!this.busy) void this.search() })
          Button('搜索').enabled(!this.busy).onClick(() => { void this.search() })
        }.width('100%')
      }
      Scroll() {
        Column({ space: 6 }) {
          if (this.picking) {
            ForEach(this.matches, (item: SearchResult) => {
              Button(`${item.scope === 'starmapNode' ? '节点' : '星图'}：${item.title}`)
                .width('100%').enabled(!this.busy).onClick(() => { void this.add(item) })
            }, (item: SearchResult) => `${item.scope}:${item.objectId}`)
          }
          if (this.links.length === 0 && !this.picking && !this.busy) {
            Text('本章还没有链接')
          }
          ForEach(this.links, (item: ChapterLinkItem) => {
            Row({ space: 8 }) {
              Button(item.title).layoutWeight(1)
                .enabled(!this.busy && starMapIdFor(item.link.target.objectRef).length > 0)
                .onClick(() => { void this.follow(item.link) })
              Button('移除').enabled(!this.busy).onClick(() => { void this.remove(item.link) })
            }.width('100%')
          }, (item: ChapterLinkItem) => item.link.linkId)
        }.width('100%')
      }.layoutWeight(1).width('100%')
      if (this.busy) {
        LoadingProgress().width(24).height(24)
      }
      if (this.errorMessage.length > 0) {
        Text(this.errorMessage).fontColor($r('sys.color.font_secondary'))
      }
      Row({ space: 8 }) {
        Button(this.picking ? '完成添加' : '添加链接').enabled(!this.busy)
          .onClick(() => { this.picking = !this.picking; this.errorMessage = '' })
        Button('关闭').onClick(() => { this.onClose() })
      }
    }
    .width('90%').height('70%')
    .constraintSize({ maxWidth: 620, maxHeight: 560 })
    .padding(20).borderRadius(24).backgroundColor($r('sys.color.background_primary'))
  }
}

@Builder
function buildChapterLinksDialog(args: ChapterLinksDialogArgs) {
  ChapterLinksDialog({
    source: args.source, chapterTitle: args.chapterTitle,
    onOpen: args.onOpen, onClose: args.onClose
  })
}

export function openChapterLinksDialog(ui: UIContext, projectId: string, chapterId: string,
  chapterTitle: string, onOpen: (route: StarMapRouteParams) => void): void {
  const prompt = ui.getPromptAction()
  let content: ComponentContent<ChapterLinksDialogArgs> | null = null
  const args: ChapterLinksDialogArgs = {
    source: { kind: 'chapter', projectId: projectId, objectId: chapterId },
    chapterTitle: chapterTitle,
    onOpen: (route: StarMapRouteParams): void => {
      if (content !== null) {
        prompt.closeCustomDialog(content).then(() => { onOpen(route) })
      }
    },
    onClose: (): void => { if (content !== null) prompt.closeCustomDialog(content) }
  }
  content = new ComponentContent<ChapterLinksDialogArgs>(ui, wrapBuilder(buildChapterLinksDialog), args)
  prompt.openCustomDialog(content, { alignment: DialogAlignment.Center, maskColor: COMPACT_DIALOG_MASK_COLOR })
}
