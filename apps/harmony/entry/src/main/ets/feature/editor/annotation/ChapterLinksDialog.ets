import { ComponentContent, UIContext } from '@kit.ArkUI'
import { Routes, StarMapRouteParams, WorkspaceRouteParams, WritingRouteParams } from '../../../app/navigation/Routes'
import { getBridge } from '../../../app/AppContext'
import { NativeAnnotationBridge } from '../../../corebridge/native/NativeAnnotationBridge'
import { AnnotationObjectLinkDto, AnnotationObjectRefDto, AnnotationTargetDto } from '../../../corebridge/dto/AnnotationDtos'
import { SearchContext } from '../../../corebridge/dto/SearchDtos'
import { AnnotationPanel } from './AnnotationPanel'
import { annotationObjectKey, linkableObjectForSearchResult, linkObjectKindLabel } from './AnnotationLinkTargets'
import { COMPACT_DIALOG_MASK_COLOR } from '../../../ui/components/CompactDialogs'

interface ChapterLinkRoute {
  name: string
  param: StarMapRouteParams | WorkspaceRouteParams | WritingRouteParams
}

interface ChapterLinksDialogArgs {
  source: AnnotationObjectRefDto
  chapterTitle: string
  onOpen: (route: ChapterLinkRoute) => void
  onClose: () => void
}

interface ChapterLinkChoice {
  ref: AnnotationObjectRefDto
  title: string
}

interface ChapterLinkItem {
  link: AnnotationObjectLinkDto
  title: string
}

function starMapIdFor(ref: AnnotationObjectRefDto | undefined): string {
  if (ref?.kind === 'starMap') return ref.objectId
  if (ref?.kind === 'nodeInstance' || ref?.kind === 'embedInstance' || ref?.kind === 'canvasAnchor') {
    return ref.starmapId ?? ''
  }
  return ''
}

@Component
struct ChapterLinksDialog {
  @Prop chapterTitle: string = ''
  source: AnnotationObjectRefDto = { kind: 'chapter', projectId: '', objectId: '' }
  onOpen: (route: ChapterLinkRoute) => void = () => {}
  onClose: () => void = () => {}

  @State private links: ChapterLinkItem[] = []
  @State private matches: ChapterLinkChoice[] = []
  @State private focusedEntry: AnnotationObjectRefDto | null = null
  @State private query: string = ''
  @State private staged: AnnotationObjectRefDto[] = []
  @State private nextCursor: string | null = null
  private submittedQuery: string = ''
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
    if (ref === undefined) return { link: link, title: link.label ?? '星图内跳转' }
    let title = link.label ?? ''
    if (title.length === 0) {
      const mapId = starMapIdFor(ref)
      if (ref.kind === 'starMap') {
        title = (await getBridge().getStarMap(ref.objectId)).data?.title ?? ''
      } else if (ref.kind === 'nodeInstance' || ref.kind === 'embedInstance') {
        const graph = (await getBridge().getStarMapGraph(mapId)).data
        title = ref.kind === 'nodeInstance' ? graph?.nodes.find((node) => node.id === ref.objectId)?.title ?? ''
          : graph?.embeds.find((embed) => embed.instanceId === ref.objectId)?.label ?? ''
      } else if (ref.kind === 'namedEntry') {
        const entries = await this.annotationBridge.listNamedEntries(ref.projectId)
        title = entries.data?.find((entry) => entry.entryId === ref.objectId)?.canonicalName ?? ''
      } else if (ref.kind === 'project' || ref.kind === 'volume' || ref.kind === 'chapter') {
        const tree = (await getBridge().getProjectTree(ref.projectId)).data
        if (ref.kind === 'project') title = tree?.project.title ?? ''
        if (ref.kind === 'volume') {
          title = tree?.volumes.find((volume) => volume.volume.id === ref.objectId)?.volume.title ?? ''
        }
        if (ref.kind === 'chapter') {
          for (const volume of tree?.volumes ?? []) {
            const chapter = volume.chapters.find((item) => item.id === ref.objectId)
            if (chapter !== undefined) { title = chapter.title; break }
          }
        }
      }
    }
    const kind = linkObjectKindLabel(ref)
    return { link: link, title: title.length > 0 ? `${kind}：${title}` : kind }
  }

  private async refresh(): Promise<void> {
    const result = await this.annotationBridge.listLinksForSource(this.source)
    if (!result.success || result.data === undefined) {
      this.errorMessage = result.userMessage ?? '无法读取章节链接'
      return
    }
    this.links = await Promise.all(result.data.map((link) => this.describe(link)))
  }

  private async search(more: boolean = false): Promise<void> {
    if (!more) {
      this.submittedQuery = this.query.trim()
      this.matches = []
      this.nextCursor = null
    }
    this.errorMessage = ''
    if (this.submittedQuery.length === 0) return
    this.busy = true
    const context: SearchContext = { originScreen: 'writing', currentProjectId: this.source.projectId }
    const result = await getBridge().globalSearchPage(this.submittedQuery, 'all', 50, this.nextCursor, context)
    const choices: ChapterLinkChoice[] = this.matches.slice()
    const seen: Set<string> = new Set(this.matches.map((choice) => annotationObjectKey(choice.ref)))
    for (const item of result.data?.items ?? []) {
      const ref = linkableObjectForSearchResult(item, this.source.projectId)
      if (ref === null) continue
      const key = annotationObjectKey(ref)
      if (key === annotationObjectKey(this.source) || seen.has(key)) continue
      seen.add(key)
      choices.push({ ref: ref, title: item.title })
    }
    this.matches = choices
    if (result.success) this.nextCursor = result.data?.nextCursor ?? null
    if (!result.success) this.errorMessage = result.userMessage ?? '搜索失败，请重试'
    if (choices.length === 0 && this.errorMessage.length === 0) this.errorMessage = '没找到可链接的对象'
    this.busy = false
  }

  private isLinked(ref: AnnotationObjectRefDto): boolean {
    const key = annotationObjectKey(ref)
    return this.links.some((item) => {
      const existing = item.link.target.objectRef
      return existing !== undefined && annotationObjectKey(existing) === key
    })
  }

  private isStaged(ref: AnnotationObjectRefDto): boolean {
    const key = annotationObjectKey(ref)
    return this.staged.some((item) => annotationObjectKey(item) === key)
  }

  private toggleChoice(ref: AnnotationObjectRefDto): void {
    const key = annotationObjectKey(ref)
    this.staged = this.isStaged(ref) ? this.staged.filter((item) => annotationObjectKey(item) !== key)
      : this.staged.concat(ref)
  }

  private async addSelected(): Promise<void> {
    this.busy = true
    this.errorMessage = ''
    const failed: AnnotationObjectRefDto[] = []
    for (const ref of this.staged) {
      const result = await this.annotationBridge.createLink(this.source, { objectRef: ref })
      if (result.success && result.data !== undefined) {
        this.links = this.links.concat(await this.describe(result.data))
      } else {
        failed.push(ref)
        this.errorMessage = result.userMessage ?? '部分链接未能添加，可以重试'
      }
    }
    this.staged = failed
    this.picking = failed.length > 0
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
    if (result.data?.state !== 'exists') {
      this.busy = false
      this.errorMessage = result.userMessage ?? (result.data?.state === 'projectNotDownloaded'
        ? '目标作品尚未下载' : '链接目标不存在')
      return
    }
    const ref = result.data.target.objectRef
    if (ref?.kind === 'namedEntry') {
      this.focusedEntry = ref
      this.busy = false
      return
    }
    const route = await this.routeFor(result.data.target)
    if (route !== null) {
      this.onOpen(route)
    } else {
      this.busy = false
      this.errorMessage = '无法打开链接目标'
    }
  }

  private async routeFor(target: AnnotationTargetDto): Promise<ChapterLinkRoute | null> {
    const ref = target.objectRef
    if (ref === undefined) {
      const canvas = target.canvasRoute
      if (canvas === undefined) return null
      const located = await getBridge().resolveStarMapPath(canvas.starmapId, canvas.segments)
      if (located.data === undefined) return null
      return this.starMapRoute(located.data.finalStarmapId, canvas.target.nodeId ?? '')
    }
    const mapId = starMapIdFor(ref)
    if (mapId.length > 0) {
      return this.starMapRoute(mapId, ref.kind === 'starMap' ? '' : ref.objectId, ref.kind === 'embedInstance')
    }
    if (ref.kind === 'nodeAsset') {
      const asset = await getBridge().listStarMapAssetReferences(JSON.stringify({ kind: 'node', assetId: ref.objectId }))
      const instance = asset.data?.[0]
      return instance === undefined ? null : this.starMapRoute(instance.starmapId, instance.instanceId)
    }
    if (ref.kind === 'textAnchor') {
      const result = await this.annotationBridge.getTextAnchor(ref.projectId, ref.objectId)
      const anchor = result.data
      if (anchor === undefined || anchor === null) return null
      const param: WritingRouteParams = {
        projectId: anchor.projectId, chapterId: anchor.chapterId, searchByteStart: anchor.startByte,
        searchByteEnd: anchor.endByte, searchField: 'body'
      }
      return { name: Routes.Writing, param: param }
    }
    const tree = (await getBridge().getProjectTree(ref.projectId)).data
    if (tree === undefined) return null
    if (ref.kind === 'project' || ref.kind === 'volume') {
      const param: WorkspaceRouteParams = {
        projectId: ref.projectId, projectName: tree.project.title,
        focusVolumeId: ref.kind === 'volume' ? ref.objectId : undefined
      }
      return { name: Routes.Workspace, param: param }
    }
    if (ref.kind === 'chapter') {
      for (const volume of tree.volumes) {
        const chapter = volume.chapters.find((item) => item.id === ref.objectId)
        if (chapter === undefined) continue
        const param: WritingRouteParams = {
          projectId: ref.projectId, chapterId: chapter.id, chapterTitle: chapter.title, volumeId: volume.volume.id
        }
        return { name: Routes.Writing, param: param }
      }
    }
    return null
  }

  private async starMapRoute(mapId: string, focusId: string, embed: boolean = false): Promise<ChapterLinkRoute | null> {
    const meta = await getBridge().getStarMap(mapId)
    if (!meta.success || meta.data === undefined) return null
    const param: StarMapRouteParams = {
      starmapId: mapId, starmapTitle: meta.data.title,
      focusKind: focusId.length > 0 ? (embed ? 'embed' : 'node') : undefined,
      focusId: focusId.length > 0 ? focusId : undefined
    }
    return { name: Routes.StarMap, param: param }
  }

  build() {
    Column({ space: 12 }) {
      if (this.focusedEntry !== null) {
        AnnotationPanel({ projectId: this.focusedEntry.projectId, target: this.focusedEntry }).layoutWeight(1)
        Button('关闭').onClick(() => { this.onClose() })
      } else {
        this.LinksContent()
      }
    }
    .width('90%').height('70%')
    .constraintSize({ maxWidth: 620, maxHeight: 560 })
    .padding(20).borderRadius(24).backgroundColor($r('sys.color.background_primary'))
  }

  @Builder
  LinksContent() {
    Text(`超链接：${this.chapterTitle}`).fontSize(20).fontWeight(FontWeight.Medium).maxLines(1)
    if (this.picking) {
      Row({ space: 8 }) {
        TextInput({ text: this.query, placeholder: '搜索全库可链接对象' })
          .layoutWeight(1)
          .onChange((value: string) => { this.query = value })
          .onSubmit(() => { if (!this.busy) void this.search() })
        Button('搜索').enabled(!this.busy).onClick(() => { void this.search() })
      }.width('100%')
    }
    Scroll() {
      Column({ space: 6 }) {
        if (this.picking) {
          ForEach(this.matches, (item: ChapterLinkChoice) => {
            Button(`${this.isLinked(item.ref) ? '已添加 · ' : (this.isStaged(item.ref) ? '✓ ' : '')}${linkObjectKindLabel(item.ref)}：${item.title}`)
              .width('100%').enabled(!this.busy && !this.isLinked(item.ref))
              .onClick(() => { this.toggleChoice(item.ref) })
          }, (item: ChapterLinkChoice) => annotationObjectKey(item.ref))
        }
        if (this.picking && this.nextCursor !== null) {
          Button('更多结果').enabled(!this.busy).onClick(() => { void this.search(true) })
        }
        if (this.links.length === 0 && !this.picking && !this.busy) {
          Text('本章还没有链接')
        }
        if (!this.picking) {
          ForEach(this.links, (item: ChapterLinkItem) => {
            Row({ space: 8 }) {
            Button(item.title).layoutWeight(1)
              .enabled(!this.busy)
              .onClick(() => { void this.follow(item.link) })
            Button('移除').enabled(!this.busy).onClick(() => { void this.remove(item.link) })
          }.width('100%')
          }, (item: ChapterLinkItem) => item.link.linkId)
        }
      }.width('100%')
    }.layoutWeight(1).width('100%')
    if (this.busy) {
      LoadingProgress().width(24).height(24)
    }
    if (this.errorMessage.length > 0) {
      Text(this.errorMessage).fontColor($r('sys.color.font_secondary'))
    }
    Row({ space: 8 }) {
      if (this.picking) {
        Button(`添加（${this.staged.length}）`).enabled(!this.busy && this.staged.length > 0)
          .onClick(() => { void this.addSelected() })
      } else {
        Button('添加链接').enabled(!this.busy)
          .onClick(() => { this.picking = true; this.errorMessage = '' })
      }
      Button(this.picking ? '取消' : '关闭').onClick(() => { this.onClose() })
    }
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
  chapterTitle: string, stack: NavPathStack): void {
  const prompt = ui.getPromptAction()
  let content: ComponentContent<ChapterLinksDialogArgs> | null = null
  const args: ChapterLinksDialogArgs = {
    source: { kind: 'chapter', projectId: projectId, objectId: chapterId },
    chapterTitle: chapterTitle,
    onOpen: (route: ChapterLinkRoute): void => {
      if (content !== null) {
        prompt.closeCustomDialog(content).then(() => { stack.pushPath({ name: route.name, param: route.param }) })
      }
    },
    onClose: (): void => { if (content !== null) prompt.closeCustomDialog(content) }
  }
  content = new ComponentContent<ChapterLinksDialogArgs>(ui, wrapBuilder(buildChapterLinksDialog), args)
  prompt.openCustomDialog(content, { alignment: DialogAlignment.Center, maskColor: COMPACT_DIALOG_MASK_COLOR })
}
