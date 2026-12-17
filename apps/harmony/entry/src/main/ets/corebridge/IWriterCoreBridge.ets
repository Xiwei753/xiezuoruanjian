import { EditorTransactionCause, EditorChangeStatsInput } from './dto/EditorDtos'
import { EditorConflictMaterialRequest, EditorConflictMaterialReceipt } from './dto/EditorConflictDtos'
import { Project, Volume, ChapterMeta, ChapterContent, ChapterSaveReceipt, ChapterVersion, ProjectTree, ProjectStats, ProjectWritingLifetimeStats, WritingStats, SpeedCurve, WritingSessionPace } from './dto/ProjectDtos'
import { ChapterLocation, AppSummary, ResultEnvelope, RecentEdit } from './dto/ResultEnvelope'
import { LocalSettings, LocalSettingsRanges, SyncableSettings, BuiltinThemeDto } from './dto/SettingsDtos'
import { StarMapMeta, StarMapGraph, StarMapNode, StarMapEdge, StarMapEmbed, StarMapPoint, StarMapTargetPath, StarMapPathSegment, StarMapResolvedPath, CreateStarmapChildEmbedResult, StarMapCrossLayerConnectionPlan, StarMapNodeUpdatePatch, StarMapLibraryView, StarMapLibraryFolder, StarMapLibraryEntry, StarMapAssetReference } from './dto/StarMapDtos'
import { SyncConfig, SyncSecrets, FullSyncResult, FullSyncDiagnosticsResult, SyncState } from './dto/SyncDtos'
import { SearchContext, SearchResultPage } from './dto/SearchDtos'
import { WritingActivitySegmentInput } from './dto/StatsDtos'
import { StarMapEdgeRoutingInput, StarMapEdgeRoute } from './dto/StarMapDtos'

export interface IWriterCoreBridge {
  // App State 查询
  getAppState(): Promise<ResultEnvelope<AppSummary>>

  // Project
  listProjects(): Promise<ResultEnvelope<Project[]>>
  getProjectTree(projectId: string): Promise<ResultEnvelope<ProjectTree>>
  createProject(name: string): Promise<ResultEnvelope<Project>>
  renameProject(projectId: string, newName: string): Promise<ResultEnvelope<boolean>>
  deleteProject(projectId: string): Promise<ResultEnvelope<boolean>>
  getProjectStats(projectId: string): Promise<ResultEnvelope<ProjectStats>>
  getProjectWritingLifetimeStats(projectId: string): Promise<ResultEnvelope<ProjectWritingLifetimeStats>>

  // Volume
  listVolumes(projectId: string): Promise<ResultEnvelope<Volume[]>>
  createVolume(projectId: string, name: string): Promise<ResultEnvelope<Volume>>
  renameVolume(projectId: string, volumeId: string, newName: string): Promise<ResultEnvelope<boolean>>
  deleteVolume(projectId: string, volumeId: string): Promise<ResultEnvelope<boolean>>
  reorderVolumes(projectId: string, orderedVolumeIds: string[]): Promise<ResultEnvelope<boolean>>

  // Chapter
  listChapters(volumeId: string): Promise<ResultEnvelope<ChapterMeta[]>>
  loadChapter(chapterId: string): Promise<ResultEnvelope<ChapterContent>>
  readChapterVersion(chapterId: string): Promise<ResultEnvelope<ChapterVersion>>
  saveChapter(chapterId: string, text: string): Promise<ResultEnvelope<ChapterSaveReceipt>>
  // Issue #1054：显式空覆盖意图。只有编辑器确认“用户删除事务把非空正文变空”且匹配
  // 精确 sessionId/revision 时才传 true；普通 saveChapter 仍拒绝意外空覆盖。
  saveChapterWithOptions(chapterId: string, text: string, allowEmptyOverwrite: boolean): Promise<ResultEnvelope<ChapterSaveReceipt>>
  // Issue #1059：完整版本 CAS；expected 来自最近一次 open/save receipt。
  // Issue #1069：proofBatchJson 是 Core 生成的显式证明批次（JSON 数组字符串），
  // 正文与这批证明一次提交；空串只用于确实没有编辑事实的保存。
  saveChapterVersioned(location: ChapterLocation, text: string, expected: ChapterVersion,
    baseContent: string, allowEmptyOverwrite: boolean,
    proofSnapshotRevision: number, proofBatchJson: string): Promise<ResultEnvelope<ChapterSaveReceipt>>
  // Issue #1063：只写冲突材料，不发布正文、不做版本 CAS；由编辑会话冲突状态机调用。
  writeEditorConflictMaterial(request: EditorConflictMaterialRequest): Promise<ResultEnvelope<EditorConflictMaterialReceipt>>
  clearChapterVersioned(location: ChapterLocation, expected: ChapterVersion,
    baseContent: string, proofSnapshotRevision: number,
    proofBatchJson: string): Promise<ResultEnvelope<ChapterSaveReceipt>>
  clearChapter(chapterId: string): Promise<ResultEnvelope<ChapterSaveReceipt>>
  createChapter(volumeId: string, name: string): Promise<ResultEnvelope<ChapterMeta>>
  renameChapter(chapterId: string, newName: string): Promise<ResultEnvelope<boolean>>
  deleteChapter(chapterId: string): Promise<ResultEnvelope<boolean>>
  reorderChapters(volumeId: string, orderedChapterIds: string[]): Promise<ResultEnvelope<boolean>>

  // StarMap
  listStarMaps(): Promise<ResultEnvelope<StarMapMeta[]>>
  listRootStarMaps(): Promise<ResultEnvelope<StarMapMeta[]>>
  listStarMapsForProject(projectId: string): Promise<ResultEnvelope<StarMapMeta[]>>
  getStarMap(starmapId: string): Promise<ResultEnvelope<StarMapMeta>>
  starmapObjectExists(starmapId: string, kind: string, objectId: string): Promise<ResultEnvelope<boolean>>
  getStarMapGraph(starmapId: string): Promise<ResultEnvelope<StarMapGraph>>
  closeStarMapStore(starmapId: string): Promise<ResultEnvelope<boolean>>
  createStarMap(title: string, description: string): Promise<ResultEnvelope<StarMapMeta>>
  deleteStarMap(starmapId: string): Promise<ResultEnvelope<boolean>>
  renameStarMap(starmapId: string, newTitle: string): Promise<ResultEnvelope<boolean>>

  // StarMap Node/Edge/Embed mutations（领域数据写入，不属于显示层回流）
  // #1060：内容编辑与只移动是两个命令 —— 共享素材本体带 expectedDefinitionRevision，
  // 画布实例移动带 expectedRevision，不共用一份 patch。
  updateStarMapNodeDefinition(starmapId: string, nodeId: string, patch: StarMapNodeUpdatePatch): Promise<ResultEnvelope<StarMapNode>>
  moveStarMapNode(starmapId: string, nodeId: string, position: StarMapPoint, expectedInstanceRevision: number): Promise<ResultEnvelope<StarMapNode>>
  addStarMapEdge(starmapId: string, from: StarMapTargetPath, to: StarMapTargetPath, kind: string, label: string | null, edgeId?: string): Promise<ResultEnvelope<StarMapEdge>>
  routeStarMapEdges(input: StarMapEdgeRoutingInput): ResultEnvelope<StarMapEdgeRoute[]>
  updateStarMapEmbed(starmapId: string, instanceId: string, position: StarMapPoint): Promise<ResultEnvelope<StarMapEmbed>>
  addStarMapNode(starmapId: string, title: string, kind: string, position: StarMapPoint): Promise<ResultEnvelope<StarMapNode>>
  addStarMapEmbed(starmapId: string, targetStarmapId: string, label: string, position: StarMapPoint): Promise<ResultEnvelope<StarMapEmbed>>
  createStarmapChildEmbed(hostStarmapId: string, title: string, position: StarMapPoint): Promise<ResultEnvelope<CreateStarmapChildEmbedResult>>
  resolveStarMapPath(rootStarmapId: string, segments: StarMapPathSegment[]): Promise<ResultEnvelope<StarMapResolvedPath>>
  // 跨层连线宿主规划：Core 决定 Edge/Link 落在哪张图（自环/不可解析/不同根会被拒绝）。
  planStarMapCrossLayerConnection(from: StarMapTargetPath, to: StarMapTargetPath): ResultEnvelope<StarMapCrossLayerConnectionPlan>

  // StarMap 素材库（#1037）：库目录保存归属，画布保存引用实例。
  // listStarMapLibrary 只返回显式登记的可复用素材；自动归属由 Core 过滤。
  listStarMapLibrary(scopeJson: string): Promise<ResultEnvelope<StarMapLibraryView>>
  showStarMapLibraryAsset(targetJson: string): Promise<ResultEnvelope<StarMapLibraryEntry>>
  createStarMapLibraryFolder(scopeJson: string, parentFolderId: string, name: string): Promise<ResultEnvelope<StarMapLibraryFolder>>
  moveStarMapLibraryEntry(entryId: string, scopeJson: string, parentFolderId: string): Promise<ResultEnvelope<StarMapLibraryEntry>>
  addStarMapNodeReference(starmapId: string, assetId: string, position: StarMapPoint): Promise<ResultEnvelope<StarMapNode>>
  addStarMapReference(hostStarmapId: string, targetStarmapId: string, position: StarMapPoint): Promise<ResultEnvelope<StarMapEmbed>>
  copyStarMapLibraryAsset(targetJson: string, scopeJson: string, title: string): Promise<ResultEnvelope<string>>
  listStarMapAssetReferences(targetJson: string): Promise<ResultEnvelope<StarMapAssetReference[]>>
  deleteStarMapLibraryAsset(targetJson: string): Promise<ResultEnvelope<boolean>>
  releaseStarMapLibraryAsset(targetJson: string): Promise<ResultEnvelope<boolean>>
  detachStarMapNodeInstance(starmapId: string, instanceId: string): Promise<ResultEnvelope<StarMapNode>>
  removeStarMapInstance(starmapId: string, instanceId: string, isEmbed: boolean): Promise<ResultEnvelope<boolean>>

  // Settings
  getLocalSettings(): Promise<ResultEnvelope<LocalSettings>>
  /** 设置 UI 的数值范围（min/max/step），由 Core 统一下发。 */
  getLocalSettingsRanges(): Promise<ResultEnvelope<LocalSettingsRanges>>
  saveLocalSettings(settings: LocalSettings): Promise<ResultEnvelope<boolean>>
  /** 在全局 LocalSettings 写入序列内读-改-写，避免跨页面用旧快照覆盖新字段。 */
  updateLocalSettings(mutator: (settings: LocalSettings) => LocalSettings): Promise<ResultEnvelope<LocalSettings>>
  getSyncableSettings(): Promise<ResultEnvelope<SyncableSettings>>
  saveSyncableSettings(settings: SyncableSettings): Promise<ResultEnvelope<boolean>>

  // Theme
  listBuiltinThemes(): Promise<ResultEnvelope<BuiltinThemeDto[]>>

  // Sync（全量同步统一入口，Issue #630）
  // 一个全局 SyncConfig + 一份全局凭据，App target + 所有 Project target 一次同步。
  loadSyncConfig(): Promise<ResultEnvelope<SyncConfig>>
  saveSyncProfile(config: SyncConfig, credentialUpdate: string | null): Promise<ResultEnvelope<boolean>>
  loadSyncSecrets(): Promise<ResultEnvelope<SyncSecrets>>
  performSync(): Promise<ResultEnvelope<FullSyncResult>>
  syncDiagnostics(): Promise<ResultEnvelope<FullSyncDiagnosticsResult>>

  // App target 同步状态（per-target 状态查询）
  loadAppSyncState(): Promise<ResultEnvelope<SyncState>>
  saveAppSyncState(state: SyncState): Promise<ResultEnvelope<boolean>>

  // Stats
  getWritingStats(): Promise<ResultEnvelope<WritingStats>>
  // Issue #829：带区间的汇总 / 速度曲线，供写作页状态栏读当日口径。
  getWritingStatsSummary(startDate: string, endDate: string): Promise<ResultEnvelope<WritingStats>>
  // Issue #829 评论10：「今天」由 Core 本地日历口径决定，端侧不传日期字符串。
  getProjectDailyWritingGoal(projectId: string): Promise<ResultEnvelope<number>>
  saveProjectDailyWritingGoal(projectId: string, goal: number): Promise<ResultEnvelope<boolean>>
  getTodayProjectWritingStatsSummary(projectId: string): Promise<ResultEnvelope<WritingStats>>
  getWritingSpeedCurve(startDate: string, endDate: string, bucketMinutes: number): Promise<ResultEnvelope<SpeedCurve>>
  // Issue #829：实时写作速度（最近 windowSeconds 秒），状态栏左段「字/时」由其折算。
  getWritingSessionPace(): Promise<ResultEnvelope<WritingSessionPace>>
  // Issue #829 评论5：按编辑事务上报写作统计。透传 cause + contentDelta，
  // source 分类由 Core 决定，端侧不要自己拼 source 字符串。
  recordEditorChangeStats(input: EditorChangeStatsInput): Promise<ResultEnvelope<boolean>>
  // Issue #1069：把冻结的编辑事实批次投影成 Core 定义的证明批次。
  // data 是 `[ChapterProofProjection]` JSON 字符串；保存执行时把同一 proofBarrier
  // 重新冻结的输入交给这里重建批次，与正文一次提交。
  // 设备身份与投影都在 Core 生成，端侧不手拼证明。
  buildEditorProofBatch(inputs: EditorChangeStatsInput[]): Promise<ResultEnvelope<string>>
  // Issue #981：上报已由平台单调时钟测量完成的前台写作切片。
  recordWritingActivitySegment(input: WritingActivitySegmentInput): Promise<ResultEnvelope<boolean>>
  replayChapterProof(requestJson: string): Promise<ResultEnvelope<Object>>
  exportChapterProof(chapterId: string, deviceId: string): Promise<ResultEnvelope<Object>>
  // Issue #1036：星图统计与手写证明回放。
  getStarMapStats(startDate: string, endDate: string, projectId: string | null): Promise<ResultEnvelope<Object>>
  replayStarMapProof(requestJson: string): Promise<ResultEnvelope<Object>>
  exportStarMapProof(starMapId: string, deviceId: string): Promise<ResultEnvelope<Object>>
  calculateWordCount(text: string): Promise<number>
  getRecentEdits(): Promise<ResultEnvelope<RecentEdit[]>>

  // Global search（Issue #982）：分页、排序与命中范围全部由 Core 计算。
  globalSearchPage(
    query: string,
    scope: string,
    limit: number,
    cursor: string | null,
    context: SearchContext
  ): Promise<ResultEnvelope<SearchResultPage>>

  // Native Status
  getNativeLoadStatus(): Promise<ResultEnvelope<string>>
  isAiAvailable(): Promise<ResultEnvelope<boolean>>
}
