import { IWriterCoreBridge } from '../../../main/ets/corebridge/IWriterCoreBridge'
import { EditorTransactionCause } from '../../../main/ets/corebridge/dto/EditorDtos'
import { EditorConflictMaterialRequest, EditorConflictMaterialReceipt } from '../../../main/ets/corebridge/dto/EditorConflictDtos'
import { Project, Volume, ChapterMeta, ChapterContent, ChapterSaveReceipt, ChapterVersion, ProjectTree, VolumeTree, ProjectStats, WritingStats } from '../../../main/ets/corebridge/dto/ProjectDtos'
import { ChapterLocation, AppSummary, ResultEnvelope, RecentEdit, ErrorCode } from '../../../main/ets/corebridge/dto/ResultEnvelope'
import { LocalSettings, LocalSettingsRanges, SyncableSettings, ThemeColorSchemeDto, BuiltinThemeDto } from '../../../main/ets/corebridge/dto/SettingsDtos'
import { StarMapMeta, StarMapGraph, StarMapNode, StarMapEdge, StarMapEmbed, StarMapLink, StarMapPoint, StarMapTargetPath, EdgeKind, NodeType, StarMapPathSegment, StarMapResolvedPath, CreateStarmapChildEmbedResult, StarMapCrossLayerConnectionPlan, StarMapNodeUpdatePatch } from '../../../main/ets/corebridge/dto/StarMapDtos'
import { SyncConfig, SyncResult, SyncDiagnosticsResult, SyncState, SyncConflict, SyncSecrets, FullSyncResult, FullSyncDiagnosticsResult } from '../../../main/ets/corebridge/dto/SyncDtos'

export class MockWriterCoreBridge implements IWriterCoreBridge {
  private mockSyncToken: string = ''
  private mockProjects: Project[] = []

  private mockVolumes: Map<string, Volume[]> = new Map<string, Volume[]>()

  private mockChapters: Map<string, ChapterMeta[]> = new Map<string, ChapterMeta[]>()

  private mockChapterContents: Map<string, string> = new Map<string, string>()

  private mockChapterVersions: Map<string, ChapterVersion> = new Map<string, ChapterVersion>()

  private mockStarMaps: StarMapMeta[] = []

  private mockStarMapGraph: StarMapGraph = {
    schemaVersion: 2,
    starmapId: '',
    nodes: [] as StarMapNode[],
    edges: [] as StarMapEdge[],
    embeds: [] as StarMapEmbed[],
    links: [] as StarMapLink[]
  }

  private mockSettings: LocalSettings = {
    themeMode: 'system',
    appearanceMode: 'system',
    colorSource: 'built_in',
    dynamicColorEnabled: false,
    selectedBuiltinThemeId: '',
    selectedPaletteId: '',
    locale: 'zh-CN',
    autoSaveEnabled: true,
    editorFontSize: 16,
    editorLineSpacingMultiplier: 1.8,
    autoSaveDelayMs: 3000,
    autoIndentEnabled: true,
    autoIndentWidth: 2,
    editorTypingAnimationEnabled: true,
    editorSmoothCursorEnabled: true,
    editorTypingAnimationDurationMs: 100,
    editorSmoothCursorDurationMs: 80,
    aiEnabled: false,
    statsDeviceId: null,
    editorCoordinatedTextCursorAnimationEnabled: false,
    diagnosticsEnabled: false,
    diagnosticsVerbose: false
  }

  private mockSyncConfig: SyncConfig = {
    enabled: false,
    activeProvider: 'github',
    providerConfig: null,
    autoSync: false,
    syncIntervalSeconds: 300,
    hasNetworkPermission: false,
    hasNetworkStatePermission: false
  }

  private delay(ms: number): Promise<void> {
    return new Promise<void>(resolve => setTimeout(resolve, ms))
  }

  private success<T>(data: T): ResultEnvelope<T> {
    const result: ResultEnvelope<T> = {
      success: true,
      data }
    return result
  }

  private error<T>(errorCode: ErrorCode, userMessage: string): ResultEnvelope<T> {
    const result: ResultEnvelope<T> = {
      success: false,
      errorCode: errorCode,
      userMessage: userMessage }
    return result
  }

  // App State 查询方法
  async getAppState(): Promise<ResultEnvelope<AppSummary>> {
    await this.delay(200)
    const summary: AppSummary = {
      projects: this.mockProjects,
      recentEdit: null
    }
    return this.success(summary)
  }

  // Project methods
  async listProjects(): Promise<ResultEnvelope<Project[]>> {
    await this.delay(100)
    return this.success(this.mockProjects)
  }

  async getProjectTree(projectId: string): Promise<ResultEnvelope<ProjectTree>> {
    await this.delay(150)
    const project = this.mockProjects.find(p => p.id === projectId)
    if (!project) {
      return this.error('PROJECT_NOT_FOUND', '项目不存在')
    }

    const volumes = this.mockVolumes.get(projectId) || [] as Volume[]
    const volumeTrees: VolumeTree[] = volumes.map((vol: Volume): VolumeTree => {
      const vt: VolumeTree = {
        volume: vol,
        chapters: this.mockChapters.get(vol.id) || [] as ChapterMeta[]
      }
      return vt
    })

    const stats: ProjectStats = {
      totalWordCount: 0,
      volumeCount: volumes.length,
      chapterCount: volumeTrees.reduce((sum: number, vt: VolumeTree) => sum + vt.chapters.length, 0)
    }
    const tree: ProjectTree = {
      project,
      volumes: volumeTrees,
      stats
    }
    return this.success(tree)
  }

  async createProject(name: string): Promise<ResultEnvelope<Project>> {
    await this.delay(200)
    const newProject: Project = {
      id: `proj-${Date.now()}`,
      title: name,
      createdAt: new Date().toISOString(),
      updatedAt: new Date().toISOString()
    }
    this.mockProjects.push(newProject)
    this.mockVolumes.set(newProject.id, [] as Volume[])
    return this.success(newProject)
  }

  async renameProject(projectId: string, newName: string): Promise<ResultEnvelope<boolean>> {
    await this.delay(150)
    const project = this.mockProjects.find(p => p.id === projectId)
    if (!project) {
      return this.error('PROJECT_NOT_FOUND', '项目不存在')
    }
    project.title = newName
    project.updatedAt = new Date().toISOString()
    return this.success(true)
  }

  async deleteProject(projectId: string): Promise<ResultEnvelope<boolean>> {
    await this.delay(150)
    const index = this.mockProjects.findIndex(p => p.id === projectId)
    if (index === -1) {
      return this.error('PROJECT_NOT_FOUND', '项目不存在')
    }
    this.mockProjects.splice(index, 1)
    this.mockVolumes.delete(projectId)
    return this.success(true)
  }

  async getProjectStats(projectId: string): Promise<ResultEnvelope<ProjectStats>> {
    await this.delay(100)
    const stats: ProjectStats = {
      totalWordCount: 25600,
      volumeCount: 3,
      chapterCount: 8
    }
    return this.success(stats)
  }

  // Volume methods
  async listVolumes(projectId: string): Promise<ResultEnvelope<Volume[]>> {
    await this.delay(100)
    return this.success(this.mockVolumes.get(projectId) || [] as Volume[])
  }

  async createVolume(projectId: string, name: string): Promise<ResultEnvelope<Volume>> {
    await this.delay(150)
    const volumes = this.mockVolumes.get(projectId) || [] as Volume[]
    const newVolume: Volume = {
      id: `vol-${Date.now()}`,
      title: name,
      order: volumes.length + 1,
      createdAt: new Date().toISOString(),
      updatedAt: new Date().toISOString()
    }
    volumes.push(newVolume)
    this.mockVolumes.set(projectId, volumes)
    return this.success(newVolume)
  }

  async renameVolume(projectId: string, volumeId: string, newName: string): Promise<ResultEnvelope<boolean>> {
    await this.delay(150)
    const volumes = this.mockVolumes.get(projectId) || [] as Volume[]
    const volume = volumes.find(v => v.id === volumeId)
    if (!volume) {
      return this.error('VOLUME_NOT_FOUND', '卷不存在')
    }
    volume.title = newName
    volume.updatedAt = new Date().toISOString()
    return this.success(true)
  }

  async deleteVolume(projectId: string, volumeId: string): Promise<ResultEnvelope<boolean>> {
    await this.delay(150)
    const volumes = this.mockVolumes.get(projectId) || [] as Volume[]
    const index = volumes.findIndex(v => v.id === volumeId)
    if (index === -1) {
      return this.error('VOLUME_NOT_FOUND', '卷不存在')
    }
    volumes.splice(index, 1)
    this.mockChapters.delete(volumeId)
    return this.success(true)
  }

  async reorderVolumes(projectId: string, orderedVolumeIds: string[]): Promise<ResultEnvelope<boolean>> {
    await this.delay(150)
    const volumes = this.mockVolumes.get(projectId) || [] as Volume[]
    orderedVolumeIds.forEach((id, index) => {
      const volume = volumes.find(v => v.id === id)
      if (volume) {
        volume.order = index + 1
      }
    })
    return this.success(true)
  }

  // Chapter methods
  async listChapters(volumeId: string): Promise<ResultEnvelope<ChapterMeta[]>> {
    await this.delay(100)
    return this.success(this.mockChapters.get(volumeId) || [] as ChapterMeta[])
  }

  async loadChapter(chapterId: string): Promise<ResultEnvelope<ChapterContent>> {
    await this.delay(200)
    const content = this.mockChapterContents.get(chapterId)
    if (content !== undefined) {
      const meta: ChapterMeta = {
        id: chapterId,
        title: '第一章 初遇',
        createdAt: new Date().toISOString(),
        updatedAt: new Date().toISOString(),
        order: 1,
        wordCount: content.replace(/\s/g, '').length,
        hash: 'mock-hash-' + chapterId,
        note: null
      }
      const data: ChapterContent = {
        meta,
        content,
        version: this.mockChapterVersions.get(chapterId) || {
          objectGeneration: `mock-generation-${chapterId}`,
          revision: 0,
          contentSha256: `mock-sha-${content.length}`
        }
      }
      return this.success(data)
    }

    const volKeys: string[] = Array.from(this.mockChapters.keys())
    for (let i = 0; i < volKeys.length; i++) {
      const volId: string = volKeys[i]
      const chapters: ChapterMeta[] = this.mockChapters.get(volId) || [] as ChapterMeta[]
      const chapter = chapters.find(ch => ch.id === chapterId)
      if (chapter) {
        const sampleContent = `这是《${chapter.title}》的示例内容。\n\n在此处开始写作...\n\n鸿蒙端当前使用 mock 数据，后续将对接真实 Rust Core。`
        const data: ChapterContent = {
          meta: chapter,
          content: sampleContent,
          version: this.mockChapterVersions.get(chapterId) || {
            objectGeneration: `mock-generation-${chapterId}`,
            revision: 0,
            contentSha256: `mock-sha-${sampleContent.length}`
          }
        }
        return this.success(data)
      }
    }

    return this.error('CHAPTER_NOT_FOUND', '章节不存在')
  }

  private nextChapterVersion(chapterId: string, text: string): ChapterVersion {
    const previous = this.mockChapterVersions.get(chapterId)
    return {
      objectGeneration: previous?.objectGeneration || `mock-generation-${chapterId}`,
      revision: (previous?.revision || 0) + 1,
      contentSha256: `mock-sha-${text.length}-${Date.now()}`
    }
  }

  async saveChapterVersioned(location: ChapterLocation, text: string, expected: ChapterVersion,
    baseContent: string, allowEmptyOverwrite: boolean,
    proofSnapshotRevision: number, proofBatchJson: string): Promise<ResultEnvelope<ChapterSaveReceipt>> {
    const chapterId = location.chapterId
    await this.delay(300)
    if ((!text || text.trim().length === 0) && !allowEmptyOverwrite) {
      return this.error('EMPTY_OVERWRITE_BLOCKED', 'Cannot save empty content')
    }
    const current = this.mockChapterVersions.get(chapterId)
    if (current !== undefined &&
      (current.objectGeneration !== expected.objectGeneration ||
        current.revision !== expected.revision ||
        current.contentSha256 !== expected.contentSha256)) {
      return this.error('CHAPTER_VERSION_CONFLICT', '章节已在其他窗口更新')
    }
    const version = this.nextChapterVersion(chapterId, text)
    this.mockChapterContents.set(chapterId, text)
    this.mockChapterVersions.set(chapterId, version)
    const receipt: ChapterSaveReceipt = {
      chapterRelativePath: `volumes/${location.volumeId}/chapters/${chapterId}/chapter.md`,
      contentLen: text.length,
      contentHash: version.contentSha256,
      metaHash: 'mock-hash-meta-' + Date.now(),
      updatedAt: new Date().toISOString(),
      wordCount: text.replace(/\s/g, '').length,
      version,
      transactionId: 'mock-tx-' + Date.now(),
      pendingProjections: [] as string[]
    }
    return this.success(receipt)
  }

  // Issue #1063：冲突材料专用入口的 mock —— 不碰 mockChapterContents/Versions，
  // 保持"只写材料、不发布正文"的语义。
  async writeEditorConflictMaterial(
    request: EditorConflictMaterialRequest): Promise<ResultEnvelope<EditorConflictMaterialReceipt>> {
    await this.delay(10)
    return this.success<EditorConflictMaterialReceipt>({
      transactionId: 'mock-conflict-tx',
      conflictDir: '/tmp/mock-conflict',
      coreContentSha256: 'mock-core',
      nativeContentSha256: 'mock-native'
    })
  }

  async clearChapterVersioned(location: ChapterLocation, expected: ChapterVersion,
    baseContent: string, proofSnapshotRevision: number,
    proofBatchJson: string): Promise<ResultEnvelope<ChapterSaveReceipt>> {
    return this.saveChapterVersioned(
      location, '', expected, baseContent, true, proofSnapshotRevision, proofBatchJson)
  }

  async readChapterVersion(chapterId: string): Promise<ResultEnvelope<ChapterVersion>> {
    const chapter = await this.loadChapter(chapterId)
    if (!chapter.success || !chapter.data) {
      return { success: false, errorCode: chapter.errorCode, userMessage: chapter.userMessage }
    }
    return this.success(chapter.data.version)
  }

  async saveChapter(chapterId: string, text: string): Promise<ResultEnvelope<ChapterSaveReceipt>> {
    await this.delay(300)
    if (!text || text.trim().length === 0) {
      const result: ResultEnvelope<ChapterSaveReceipt> = {
        success: false,
        errorCode: 'EMPTY_OVERWRITE_BLOCKED',
        userMessage: 'Cannot save empty content' }
      return result
    }

    this.mockChapterContents.set(chapterId, text)
    const version = this.nextChapterVersion(chapterId, text)
    this.mockChapterVersions.set(chapterId, version)
    const receipt: ChapterSaveReceipt = {
      chapterRelativePath: `chapters/${chapterId}.md`,
      contentLen: text.length,
      contentHash: version.contentSha256,
      metaHash: 'mock-hash-meta-' + Date.now(),
      updatedAt: new Date().toISOString(),
      wordCount: text.replace(/\s/g, '').length,
      version,
      transactionId: 'mock-tx-' + Date.now(),
      pendingProjections: [] as string[]
    }
    return this.success(receipt)
  }

  async clearChapter(chapterId: string): Promise<ResultEnvelope<ChapterSaveReceipt>> {
    await this.delay(200)
    this.mockChapterContents.set(chapterId, '')
    const version: ChapterVersion = {
      objectGeneration: `mock-generation-${chapterId}`,
      revision: 0,
      contentSha256: 'mock-hash-empty'
    }
    this.mockChapterVersions.set(chapterId, version)
    const receipt: ChapterSaveReceipt = {
      chapterRelativePath: `chapters/${chapterId}.md`,
      contentLen: 0,
      contentHash: 'mock-hash-empty',
      metaHash: 'mock-hash-meta-' + Date.now(),
      updatedAt: new Date().toISOString(),
      wordCount: 0,
      version,
      transactionId: 'mock-tx-' + Date.now(),
      pendingProjections: [] as string[]
    }
    return this.success(receipt)
  }

  async createChapter(volumeId: string, name: string): Promise<ResultEnvelope<ChapterMeta>> {
    await this.delay(150)
    const chapters = this.mockChapters.get(volumeId) || [] as ChapterMeta[]
    const newChapter: ChapterMeta = {
      id: `ch-${Date.now()}`,
      title: name,
      wordCount: 0,
      order: chapters.length + 1,
      updatedAt: new Date().toISOString(),
      createdAt: new Date().toISOString(),
      hash: 'mock-hash-new',
      note: null
    }
    chapters.push(newChapter)
    this.mockChapters.set(volumeId, chapters)
    return this.success(newChapter)
  }

  async renameChapter(chapterId: string, newName: string): Promise<ResultEnvelope<boolean>> {
    await this.delay(150)
    const volKeys: string[] = Array.from(this.mockChapters.keys())
    for (let i = 0; i < volKeys.length; i++) {
      const volId: string = volKeys[i]
      const chapters: ChapterMeta[] = this.mockChapters.get(volId) || [] as ChapterMeta[]
      const chapter = chapters.find(ch => ch.id === chapterId)
      if (chapter) {
        chapter.title = newName
        chapter.updatedAt = new Date().toISOString()
        return this.success(true)
      }
    }
    return this.error('CHAPTER_NOT_FOUND', '章节不存在')
  }

  async deleteChapter(chapterId: string): Promise<ResultEnvelope<boolean>> {
    await this.delay(150)
    const volKeys: string[] = Array.from(this.mockChapters.keys())
    for (let i = 0; i < volKeys.length; i++) {
      const volId: string = volKeys[i]
      const chapters: ChapterMeta[] = this.mockChapters.get(volId) || [] as ChapterMeta[]
      const index = chapters.findIndex(ch => ch.id === chapterId)
      if (index !== -1) {
        chapters.splice(index, 1)
        this.mockChapterContents.delete(chapterId)
        return this.success(true)
      }
    }
    return this.error('CHAPTER_NOT_FOUND', '章节不存在')
  }

  async reorderChapters(volumeId: string, orderedChapterIds: string[]): Promise<ResultEnvelope<boolean>> {
    await this.delay(150)
    const chapters = this.mockChapters.get(volumeId) || [] as ChapterMeta[]
    orderedChapterIds.forEach((id, index) => {
      const chapter = chapters.find(ch => ch.id === id)
      if (chapter) {
        chapter.order = index + 1
      }
    })
    return this.success(true)
  }

  // StarMap methods
  async listStarMaps(): Promise<ResultEnvelope<StarMapMeta[]>> {
    await this.delay(100)
    return this.success(this.mockStarMaps)
  }

  async listRootStarMaps(): Promise<ResultEnvelope<StarMapMeta[]>> {
    await this.delay(100)
    return this.success(this.mockStarMaps)
  }

  async listStarMapsForProject(projectId: string): Promise<ResultEnvelope<StarMapMeta[]>> {
    await this.delay(100)
    // StarMapMeta 当前无 projectId 字段，mock 暂返回全部
    return this.success(this.mockStarMaps)
  }

  async getStarMap(starmapId: string): Promise<ResultEnvelope<StarMapMeta>> {
    await this.delay(100)
    const starmap = this.mockStarMaps.find(sm => sm.starmapId === starmapId)
    if (!starmap) {
      return this.error('STARMAP_NOT_FOUND', '星图不存在')
    }
    return this.success(starmap)
  }

  async starmapObjectExists(starmapId: string, kind: string, objectId: string): Promise<ResultEnvelope<boolean>> {
    const graph = this.mockStarMapGraph
    if (graph.starmapId !== starmapId) {
      return this.error('STARMAP_NOT_FOUND', '星图不存在')
    }
    switch (kind) {
      case 'node': return this.success(graph.nodes.some(node => node.id === objectId))
      case 'edge': return this.success(graph.edges.some(edge => edge.id === objectId))
      case 'embed': return this.success(graph.embeds.some(embed => embed.instanceId === objectId))
      case 'link': return this.success(graph.links.some(link => link.linkId === objectId))
      default: return this.error('INVALID_ARGUMENT', '未知星图对象类型')
    }
  }

  async getStarMapGraph(starmapId: string): Promise<ResultEnvelope<StarMapGraph>> {
    await this.delay(200)
    if (this.mockStarMapGraph.starmapId === starmapId) {
      return this.success(this.mockStarMapGraph)
    }
    return this.error('STARMAP_NOT_FOUND', '星图不存在')
  }

  async createStarMap(title: string, description: string): Promise<ResultEnvelope<StarMapMeta>> {
    await this.delay(200)
    const newStarMap: StarMapMeta = {
      starmapId: `starmap-${Date.now()}`,
      title,
      description,
      projectId: null,
      accentColor: '#4A90D9',
      createdAt: Date.now(),
      updatedAt: Date.now()
    }
    this.mockStarMaps.push(newStarMap)
    return this.success(newStarMap)
  }

  async deleteStarMap(starmapId: string): Promise<ResultEnvelope<boolean>> {
    await this.delay(150)
    const index = this.mockStarMaps.findIndex(sm => sm.starmapId === starmapId)
    if (index === -1) {
      return this.error('STARMAP_NOT_FOUND', '星图不存在')
    }
    this.mockStarMaps.splice(index, 1)
    return this.success(true)
  }

  async renameStarMap(starmapId: string, newTitle: string): Promise<ResultEnvelope<boolean>> {
    await this.delay(150)
    const starmap = this.mockStarMaps.find(sm => sm.starmapId === starmapId)
    if (!starmap) {
      return this.error('STARMAP_NOT_FOUND', '星图不存在')
    }
    starmap.title = newTitle
    starmap.updatedAt = Date.now()
    return this.success(true)
  }

  // #1060：内容编辑只动共享素材本体，校验 expectedDefinitionRevision。
  async updateStarMapNodeDefinition(starmapId: string, nodeId: string,
    patch: StarMapNodeUpdatePatch): Promise<ResultEnvelope<StarMapNode>> {
    await this.delay(100)
    const node = this.mockStarMapGraph.nodes.find(n => n.id === nodeId)
    if (!node) {
      return this.error('STARMAP_NOT_FOUND', '节点不存在')
    }
    if (patch.expectedDefinitionRevision !== undefined &&
      patch.expectedDefinitionRevision !== node.definitionRevision) {
      return this.error('STARMAP_ERROR', '节点内容已被修改，请重新读取')
    }
    if (patch.title !== undefined) {
      node.title = patch.title
    }
    if (patch.content !== undefined) {
      node.content = patch.content
    }
    node.definitionRevision = Date.now()
    return this.success(node)
  }

  // #1060：只移动画布实例，校验 expectedInstanceRevision（node.updatedAt）。
  async moveStarMapNode(starmapId: string, nodeId: string, position: StarMapPoint,
    expectedInstanceRevision: number): Promise<ResultEnvelope<StarMapNode>> {
    await this.delay(100)
    const node = this.mockStarMapGraph.nodes.find(n => n.id === nodeId)
    if (!node) {
      return this.error('STARMAP_NOT_FOUND', '节点不存在')
    }
    if (expectedInstanceRevision !== node.updatedAt) {
      return this.error('STARMAP_ERROR', '节点位置已被修改，请重新读取')
    }
    node.position = { x: position.x, y: position.y }
    node.updatedAt = Date.now()
    return this.success(node)
  }

  async updateStarMapEmbed(starmapId: string, instanceId: string,
    position: { x: number, y: number }): Promise<ResultEnvelope<StarMapEmbed>> {
    await this.delay(100)
    const embed = this.mockStarMapGraph.embeds.find(e => e.instanceId === instanceId)
    if (!embed) {
      return this.error('STARMAP_NOT_FOUND', '子星图不存在')
    }
    embed.position = { x: position.x, y: position.y }
    embed.updatedAt = Date.now()
    return this.success(embed)
  }

  async addStarMapEdge(starmapId: string, from: StarMapTargetPath, to: StarMapTargetPath, kind: string,
    label: string | null): Promise<ResultEnvelope<StarMapEdge>> {
    await this.delay(150)
    const now = Date.now()
    const edge: StarMapEdge = {
      id: `edge-${now}`,
      from: from,
      to: to,
      kind: kind as EdgeKind,
      label: label,
      payload: null,
      createdAt: now,
      updatedAt: now
    }
    this.mockStarMapGraph.edges.push(edge)
    return this.success(edge)
  }

  async addStarMapNode(starmapId: string, title: string, kind: string,
    position: { x: number, y: number }): Promise<ResultEnvelope<StarMapNode>> {
    await this.delay(200)
    const now = Date.now()
    const node: StarMapNode = {
      id: `n_${now}`,
      assetId: `n_${now}`,
      title: title,
      kind: kind as NodeType,
      payload: null,
      content: { type: 'empty', summary: null, body: null, projectId: null, volumeId: null, chapterId: null, rangeStart: null, rangeEnd: null, entityType: null, entityId: null },
      anchors: [],
      portal: null,
      position: { x: position.x, y: position.y },
      style: { fillColor: null },
      provenance: { source: 'Human', sourceId: null, generatedBy: null, promptId: null, reviewStatus: 'Accepted', createdFromAnchor: null },
      createdAt: now,
      updatedAt: now,
      definitionRevision: now
    }
    this.mockStarMapGraph.nodes.push(node)
    return this.success(node)
  }

  async addStarMapEmbed(starmapId: string, targetStarmapId: string, label: string,
    position: { x: number, y: number }): Promise<ResultEnvelope<StarMapEmbed>> {
    await this.delay(200)
    const now = Date.now()
    const embed: StarMapEmbed = {
      instanceId: `em_${now}`,
      targetStarmapId: targetStarmapId,
      label: label,
      position: { x: position.x, y: position.y },
      hostPath: {
        starmapId: starmapId,
        segments: [],
        target: { type: 'starmap', nodeId: null, anchorId: null, projectId: null, volumeId: null, chapterId: null, rangeStart: null, rangeEnd: null, entityType: null, entityId: null }
      },
      provenance: { source: 'Human', sourceId: null, generatedBy: null, promptId: null, reviewStatus: 'Accepted', createdFromAnchor: null },
      createdAt: now,
      updatedAt: now
    }
    this.mockStarMapGraph.embeds.push(embed)
    return this.success(embed)
  }

  async createStarmapChildEmbed(hostStarmapId: string, title: string,
    position: { x: number, y: number }): Promise<ResultEnvelope<CreateStarmapChildEmbedResult>> {
    await this.delay(200)
    const now = Date.now()
    const newStarmapId = `starmap-child-${now}`
    const newStarMap: StarMapMeta = {
      starmapId: newStarmapId,
      title: title,
      description: '',
      projectId: null,
      accentColor: '#4A90D9',
      createdAt: now,
      updatedAt: now
    }
    this.mockStarMaps.push(newStarMap)
    const embed: StarMapEmbed = {
      instanceId: `em_${now}`,
      targetStarmapId: newStarmapId,
      label: title,
      position: { x: position.x, y: position.y },
      hostPath: {
        starmapId: hostStarmapId,
        segments: [],
        target: { type: 'starmap', nodeId: null, anchorId: null, projectId: null, volumeId: null, chapterId: null, rangeStart: null, rangeEnd: null, entityType: null, entityId: null }
      },
      provenance: { source: 'Human', sourceId: null, generatedBy: null, promptId: null, reviewStatus: 'Accepted', createdFromAnchor: null },
      createdAt: now,
      updatedAt: now
    }
    this.mockStarMapGraph.embeds.push(embed)
    const result: CreateStarmapChildEmbedResult = {
      starmap: newStarMap,
      embed: embed,
      pending: false
    }
    return this.success(result)
  }

  async resolveStarMapPath(rootStarmapId: string,
    segments: StarMapPathSegment[]): Promise<ResultEnvelope<StarMapResolvedPath>> {
    await this.delay(100)
    // 逐段按 enterEmbed.instanceId 查当前 graph/embed 并返回最终 finalStarmapId
    let currentStarmapId: string = rootStarmapId
    for (const segment of segments) {
      if (segment.type === 'enterEmbed' && segment.instanceId !== null) {
        // 在当前 graph 的 embeds 中查找匹配的 instanceId
        const embed = this.mockStarMapGraph.embeds.find(e => e.instanceId === segment.instanceId)
        if (!embed) {
          return this.error('STARMAP_NOT_FOUND', 'Embed 不存在: ' + segment.instanceId)
        }
        currentStarmapId = embed.targetStarmapId
      }
    }
    const resolved: StarMapResolvedPath = {
      finalStarmapId: currentStarmapId
    }
    return this.success(resolved)
  }

  async planStarMapCrossLayerConnection(from: StarMapTargetPath,
    to: StarMapTargetPath): Promise<ResultEnvelope<StarMapCrossLayerConnectionPlan>> {
    await this.delay(100)
    // mock：宿主固定为起点根星图，不做 LCA（真实宿主由 Core 决定）。
    const plan: StarMapCrossLayerConnectionPlan = {
      hostStarmapId: from.starmapId,
      hostSegments: [],
      from: from,
      to: to
    }
    return this.success(plan)
  }

  // Settings methods
  async getLocalSettings(): Promise<ResultEnvelope<LocalSettings>> {
    await this.delay(100)
    const copy: LocalSettings = {
      themeMode: this.mockSettings.themeMode,
      appearanceMode: this.mockSettings.appearanceMode,
      colorSource: this.mockSettings.colorSource,
      dynamicColorEnabled: this.mockSettings.dynamicColorEnabled,
      selectedBuiltinThemeId: this.mockSettings.selectedBuiltinThemeId,
      selectedPaletteId: this.mockSettings.selectedPaletteId,
      locale: this.mockSettings.locale,
      autoSaveEnabled: this.mockSettings.autoSaveEnabled,
      editorFontSize: this.mockSettings.editorFontSize,
      editorLineSpacingMultiplier: this.mockSettings.editorLineSpacingMultiplier,
      autoSaveDelayMs: this.mockSettings.autoSaveDelayMs,
      autoIndentEnabled: this.mockSettings.autoIndentEnabled,
      autoIndentWidth: this.mockSettings.autoIndentWidth,
      editorTypingAnimationEnabled: this.mockSettings.editorTypingAnimationEnabled,
      editorSmoothCursorEnabled: this.mockSettings.editorSmoothCursorEnabled,
      editorTypingAnimationDurationMs: this.mockSettings.editorTypingAnimationDurationMs,
      editorSmoothCursorDurationMs: this.mockSettings.editorSmoothCursorDurationMs,
      aiEnabled: this.mockSettings.aiEnabled,
      statsDeviceId: this.mockSettings.statsDeviceId,
      editorCoordinatedTextCursorAnimationEnabled: this.mockSettings.editorCoordinatedTextCursorAnimationEnabled,
      diagnosticsEnabled: this.mockSettings.diagnosticsEnabled,
      diagnosticsVerbose: this.mockSettings.diagnosticsVerbose
    }
    return this.success(copy)
  }

  async getLocalSettingsRanges(): Promise<ResultEnvelope<LocalSettingsRanges>> {
    await this.delay(50)
    return this.success({
      fontSize: { min: 12, max: 72, step: 1 },
      lineSpacing: { min: 1, max: 3, step: 0.1 },
      autoIndentWidth: { min: 0, max: 8, step: 0.5 },
      animationDurationMs: { min: 30, max: 1000, step: 10 },
      autoSaveDelayMs: { min: 1000, max: 10000, step: 1000 }
    })
  }

  async saveLocalSettings(settings: LocalSettings): Promise<ResultEnvelope<boolean>> {
    await this.delay(200)
    this.mockSettings = {
      themeMode: settings.themeMode,
      appearanceMode: settings.appearanceMode,
      colorSource: settings.colorSource,
      dynamicColorEnabled: settings.dynamicColorEnabled,
      selectedBuiltinThemeId: settings.selectedBuiltinThemeId,
      selectedPaletteId: settings.selectedPaletteId,
      locale: settings.locale,
      autoSaveEnabled: settings.autoSaveEnabled,
      editorFontSize: settings.editorFontSize,
      editorLineSpacingMultiplier: settings.editorLineSpacingMultiplier,
      autoSaveDelayMs: settings.autoSaveDelayMs,
      autoIndentEnabled: settings.autoIndentEnabled,
      autoIndentWidth: settings.autoIndentWidth,
      editorTypingAnimationEnabled: settings.editorTypingAnimationEnabled,
      editorSmoothCursorEnabled: settings.editorSmoothCursorEnabled,
      editorTypingAnimationDurationMs: settings.editorTypingAnimationDurationMs,
      editorSmoothCursorDurationMs: settings.editorSmoothCursorDurationMs,
      aiEnabled: settings.aiEnabled,
      statsDeviceId: settings.statsDeviceId,
      editorCoordinatedTextCursorAnimationEnabled: settings.editorCoordinatedTextCursorAnimationEnabled,
      diagnosticsEnabled: settings.diagnosticsEnabled,
      diagnosticsVerbose: settings.diagnosticsVerbose
    }
    return this.success(true)
  }

  async updateLocalSettings(
    mutator: (settings: LocalSettings) => LocalSettings
  ): Promise<ResultEnvelope<LocalSettings>> {
    const saved = await this.saveLocalSettings(mutator(this.mockSettings))
    if (!saved.success) {
      return { success: false, errorCode: saved.errorCode, userMessage: saved.userMessage }
    }
    return this.getLocalSettings()
  }

  async getSyncableSettings(): Promise<ResultEnvelope<SyncableSettings>> {
    await this.delay(100)
    const result: SyncableSettings = {
      fontSize: this.mockSettings.editorFontSize,
      themeMode: this.mockSettings.themeMode || 'system'
    }
    return this.success(result)
  }

  async saveSyncableSettings(settings: SyncableSettings): Promise<ResultEnvelope<boolean>> {
    await this.delay(200)
    if (settings.fontSize !== undefined) this.mockSettings.editorFontSize = settings.fontSize
    if (settings.themeMode !== undefined) this.mockSettings.themeMode = settings.themeMode
    return this.success(true)
  }

  async listBuiltinThemes(): Promise<ResultEnvelope<BuiltinThemeDto[]>> {
    await this.delay(100)
    return this.success([{
      theme_id: 'sujian_default',
      name: '素笺默认',
      light_scheme: {} as ThemeColorSchemeDto,
      dark_scheme: {} as ThemeColorSchemeDto
    }] as BuiltinThemeDto[])
  }

  // Sync methods — 全量同步统一入口（Issue #630）
  // 一个全局 SyncConfig + 一份全局凭据，App target + 所有 Project target 一次同步。
  async loadSyncConfig(): Promise<ResultEnvelope<SyncConfig>> {
    await this.delay(100)
    const copy: SyncConfig = {
      enabled: this.mockSyncConfig.enabled,
      activeProvider: this.mockSyncConfig.activeProvider,
      providerConfig: this.mockSyncConfig.providerConfig,
      autoSync: this.mockSyncConfig.autoSync,
      syncIntervalSeconds: this.mockSyncConfig.syncIntervalSeconds,
      hasNetworkPermission: this.mockSyncConfig.hasNetworkPermission,
      hasNetworkStatePermission: this.mockSyncConfig.hasNetworkStatePermission
    }
    return this.success(copy)
  }

  async saveSyncProfile(config: SyncConfig, credentialUpdate: string | null): Promise<ResultEnvelope<boolean>> {
    await this.delay(200)
    if (credentialUpdate !== null) {
      this.mockSyncToken = credentialUpdate
    }
    this.mockSyncConfig = {
      enabled: config.enabled,
      activeProvider: config.activeProvider,
      providerConfig: config.providerConfig,
      autoSync: config.autoSync,
      syncIntervalSeconds: config.syncIntervalSeconds,
      hasNetworkPermission: config.hasNetworkPermission,
      hasNetworkStatePermission: config.hasNetworkStatePermission
    }
    return this.success(true)
  }

  async loadSyncSecrets(): Promise<ResultEnvelope<SyncSecrets>> {
    const secrets: SyncSecrets = {
      providerSecrets: this.mockSyncToken.length > 0
        ? { type: 'git_https', token: null, secret: this.mockSyncToken }
        : null
    }
    return this.success(secrets)
  }

  async performSync(): Promise<ResultEnvelope<FullSyncResult>> {
    await this.delay(1000)
    const result: FullSyncResult = {
      overallStatus: 'success',
      targets: [{
        targetKind: 'app',
        remotePrefix: 'app',
        result: {
          status: 'success',
          uploadedFiles: [] as string[],
          downloadedFiles: [] as string[],
          localDeletes: [] as string[],
          remoteDeletes: [] as string[],
          overwrittenFiles: [] as string[],
          ignoredFiles: [] as string[],
          conflicts: [] as SyncConflict[],
          commitHash: 'abc123',
          firstSyncMode: 'none'
        } as SyncResult
      }],
      totalUploaded: 0,
      totalDownloaded: 0,
      totalLocalDeletes: 0,
      totalRemoteDeletes: 0,
      totalOverwritten: 0,
      totalIgnored: 0,
      totalConflicts: 0
    }
    return this.success(result)
  }

  async syncDiagnostics(): Promise<ResultEnvelope<FullSyncDiagnosticsResult>> {
    await this.delay(500)
    const diagnostics: SyncDiagnosticsResult = {
      success: true,
      backendType: this.mockSyncConfig.activeProvider,
      androidHasInternetPermission: true,
      androidHasAccessNetworkStatePermission: true,
      androidNetworkState: 'connected',
      tcpProbeOk: true,
      tcpProbeStatus: 'ok',
      httpConnectProbeOk: true,
      httpConnectProbeStatus: 'ok',
      libgit2ProbeOk: true,
      libgit2ProbeStatus: 'ok',
      networkOk: true,
      authOk: true,
      repoOk: true,
      branchOk: true,
      networkStatus: 'connected',
      authStatus: 'authenticated',
      repoStatus: 'valid',
      branchStatus: 'synced',
      remoteUrlSanitized: 'https://github.com/***',
      transport: 'https',
      errorCategory: '',
      userMessage: undefined,
      userMessage: undefined,
      chosenNetworkMode: undefined,
      networkProbeSummary: undefined
    }
    const result: FullSyncDiagnosticsResult = {
      diagnostics
    }
    return this.success(result)
  }

  // App target 同步状态（per-target 状态查询）
  async loadAppSyncState(): Promise<ResultEnvelope<SyncState>> {
    await this.delay(100)
    const state: SyncState = {
      status: 'idle',
      remoteUrl: this.mockSyncConfig.providerConfig?.remoteUrl ?? '',
      backendType: this.mockSyncConfig.activeProvider,
      transport: this.mockSyncConfig.providerConfig?.transport ?? '',
      conflicts: [] as SyncConflict[]
    }
    return this.success(state)
  }

  async saveAppSyncState(state: SyncState): Promise<ResultEnvelope<boolean>> {
    await this.delay(100)
    return this.success(true)
  }

  // Stats methods
  async getWritingStats(): Promise<ResultEnvelope<WritingStats>> {
    await this.delay(150)
    const stats: WritingStats = {
      totalChars: 25600,
      totalWords: 18200,
      totalChapters: 8,
      todayChars: 1200,
      todayDuration: 45,
      averageSpeed: 800
    }
    return this.success(stats)
  }

  async calculateWordCount(text: string): Promise<number> {
    return text.replace(/\s/g, '').length
  }

  async getRecentEdits(): Promise<ResultEnvelope<RecentEdit[]>> {
    await this.delay(100)
    return this.success([] as RecentEdit[])
  }

  // Native Status methods
  async getNativeLoadStatus(): Promise<ResultEnvelope<string>> {
    return this.success('mock')
  }

  async isAiAvailable(): Promise<ResultEnvelope<boolean>> {
    return this.success(false)
  }
}
