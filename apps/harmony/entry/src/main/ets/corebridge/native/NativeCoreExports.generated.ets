/**
 * 素笺 Core 原生模块（libwriter_core.so）的 ArkTS 声明。
 *
 * 由 tools/bridge_codegen 从 Rust C ABI 导出签名生成；不要手工修改。
 *
 * 重新生成：
 *   cargo run --manifest-path tools/bridge_codegen/Cargo.toml -- --repo .
 *
 * 返回 JSON 的方法给的是 `ResultEnvelope` 字符串，字段解码仍在各领域 bridge
 * （领域 WireDecoders）里完成；异步方法在 Node-API 线程池执行，返回 Promise。
 */
export interface NativeCoreExports {
  nativeAddStarMapEdge(starmapId: string | null, edgeJson: string | null): string
  nativeAddStarMapEmbed(starmapId: string | null, embedJson: string | null): string
  nativeAddStarMapNode(starmapId: string | null, nodeJson: string | null, x: number, y: number): string
  nativeAddStarMapNodeReference(starmapId: string | null, assetId: string | null, x: number, y: number): string
  nativeAddStarMapReference(hostStarmapId: string | null, targetStarmapId: string | null, x: number, y: number): string
  nativeAnnotationCall(operation: string | null, argsJson: string | null): string
  nativeBuildEditorProofBatch(eventsJson: string | null): Promise<string>
  nativeCalculateWordCount(text: string | null): number
  nativeClearChapter(projectId: string | null, volumeId: string | null, chapterId: string | null): string
  nativeClearChapterVersioned(payload: string | null): Promise<string>
  nativeCloseStarMapStore(starmapIdPtr: string | null): string
  nativeCommitPeerObject(requestJson: string | null): Promise<string>
  nativeConfirmPeerAgreement(requestJson: string | null): string
  nativeCopyStarMapLibraryAsset(targetJson: string | null, scopeJson: string | null, title: string | null): string
  nativeCorrectionAddDictionaryEntry(projectId: string | null, entry: string | null): Promise<string>
  nativeCorrectionApply(sessionId: number, projectId: string | null, chapterId: string | null, textRevision: number, startByte: number, endByte: number, original: string | null, replacement: string | null): Promise<string>
  nativeCorrectionApplyEdits(sessionId: number, projectId: string | null, chapterId: string | null, textRevision: number, baseRevision: number, editsJson: string | null): Promise<string>
  nativeCorrectionCheckChapter(sessionId: number, projectId: string | null, chapterId: string | null, textRevision: number): Promise<string>
  nativeCorrectionCheckEdits(sessionId: number, projectId: string | null, chapterId: string | null, textRevision: number, baseRevision: number, text: string | null, editsJson: string | null): Promise<string>
  nativeCorrectionCheckSegment(sessionId: number, projectId: string | null, chapterId: string | null, textRevision: number, startByte: number, endByte: number): Promise<string>
  nativeCorrectionGetChapterSnapshot(sessionId: number, projectId: string | null, chapterId: string | null, textRevision: number): Promise<string>
  nativeCorrectionGetModelPathStatus(path: string | null): Promise<string>
  nativeCorrectionGetResourceStatus(): Promise<string>
  nativeCorrectionIgnore(projectId: string | null, chapterId: string | null, ruleId: string | null, original: string | null, scope: string | null, textRevision: number, startByte: number, endByte: number): Promise<string>
  nativeCorrectionListIgnores(projectId: string | null): Promise<string>
  nativeCorrectionPrepareBundledModel(resourceManager: Object, rawFileName: string, destinationPath: string, expectedSize: number, expectedSha256: string): Promise<string>
  nativeCorrectionRemoveIgnore(projectId: string | null, scope: string | null, ruleId: string | null, original: string | null): Promise<string>
  nativeCorrectionScanPending(sessionId: number, projectId: string | null, chapterId: string | null, textRevision: number, text: string | null): Promise<string>
  nativeCorrectionSetModelPath(path: string | null): Promise<string>
  nativeCreateChapter(projectId: string | null, volumeId: string | null, name: string | null): string
  nativeCreateProject(name: string | null): string
  nativeCreateStarMap(title: string | null, description: string | null): string
  nativeCreateStarMapChildEmbed(hostStarmapId: string | null, title: string | null, positionJson: string | null): string
  nativeCreateStarMapLibraryFolder(scopeJson: string | null, parentFolderId: string | null, name: string | null): string
  nativeCreateVolume(projectId: string | null, name: string | null): string
  nativeDeleteChapter(projectId: string | null, volumeId: string | null, chapterId: string | null): string
  nativeDeleteProject(projectId: string | null): string
  nativeDeleteStarMap(starmapId: string | null): string
  nativeDeleteStarMapLibraryAsset(targetJson: string | null): string
  nativeDeleteVolume(projectId: string | null, volumeId: string | null): string
  nativeDetachStarMapNodeInstance(starmapId: string | null, instanceId: string | null): string
  nativeEditorSessionBeginComposition(sessionId: number, replaceStart: number, replaceEndExclusive: number, expectedRevision: number): string
  nativeEditorSessionCancelComposition(sessionId: number, compositionSessionId: number, compositionGeneration: number, expectedRevision: number): string
  nativeEditorSessionClose(sessionId: number): string
  nativeEditorSessionCommitText(sessionId: number, byteStart: number, byteEndExclusive: number, replacementText: string | null, resultingSelectionAnchor: number, resultingSelectionHead: number, compositionSessionId: number, compositionBaseRevision: number, compositionGeneration: number, cause: string | null, expectedRevision: number): string
  nativeEditorSessionCompositionDeleteGraphemeBackward(sessionId: number, compositionSessionId: number, compositionGeneration: number, expectedRevision: number): string
  nativeEditorSessionCompositionDeleteGraphemeForward(sessionId: number, compositionSessionId: number, compositionGeneration: number, expectedRevision: number): string
  nativeEditorSessionCompositionMoveGraphemeLeft(sessionId: number, compositionSessionId: number, compositionGeneration: number, expectedRevision: number): string
  nativeEditorSessionCompositionMoveGraphemeRight(sessionId: number, compositionSessionId: number, compositionGeneration: number, expectedRevision: number): string
  nativeEditorSessionCreate(targetId: string | null, initialText: string | null, initialCursorByteOffset: number): string
  nativeEditorSessionDelete(sessionId: number, byteStart: number, byteEndExclusive: number, cause: string | null, expectedRevision: number): string
  nativeEditorSessionDeleteSurrounding(sessionId: number, beforeByteStart: number, beforeByteEndExclusive: number, afterByteStart: number, afterByteEndExclusive: number, cause: string | null, expectedRevision: number): string
  nativeEditorSessionFinishComposition(sessionId: number, compositionSessionId: number, compositionGeneration: number, expectedRevision: number): string
  nativeEditorSessionGetRevision(sessionId: number): string
  nativeEditorSessionGetText(sessionId: number): string
  nativeEditorSessionInsert(sessionId: number, byteOffset: number, text: string | null, cause: string | null, expectedRevision: number): string
  nativeEditorSessionNextGraphemeBoundary(sessionId: number, byteOffset: number): string
  nativeEditorSessionPreviousGraphemeBoundary(sessionId: number, byteOffset: number): string
  nativeEditorSessionRedo(sessionId: number, expectedRevision: number): string
  nativeEditorSessionReplace(sessionId: number, byteStart: number, byteEndExclusive: number, replacementText: string | null, originalText: string | null, cause: string | null, expectedRevision: number): string
  nativeEditorSessionSetSelection(sessionId: number, anchorByteOffset: number, headByteOffset: number, expectedRevision: number): string
  nativeEditorSessionSnapshot(sessionId: number): string
  nativeEditorSessionUndo(sessionId: number, expectedRevision: number): string
  nativeEditorSessionUpdateComposition(sessionId: number, compositionSessionId: number, compositionGeneration: number, newPreeditText: string | null, newPreeditCursorOffset: number, expectedRevision: number): string
  nativeExportChapterProof(chapterId: string | null, deviceId: string | null): Promise<string>
  nativeExportStarMapProof(starmapId: string | null, deviceId: string | null): Promise<string>
  nativeFlushDiagnostics(): number
  nativeGetAppState(): string
  nativeGetHilogCaptureStats(): string
  nativeGetHilogSnapshot(): string
  nativeGetLastError(): string
  nativeGetLoadStatus(): string
  nativeGetLocalSettingsRanges(): string
  nativeGetProjectDailyWritingGoal(projectId: string | null): Promise<string>
  nativeGetProjectStats(projectId: string | null): string
  nativeGetProjectTree(projectId: string | null): string
  nativeGetProjectWritingLifetimeStats(projectId: string | null): string
  nativeGetRecentEdits(): string
  nativeGetStarMap(starmapId: string | null): string
  nativeGetStarMapGraph(starmapId: string | null): string
  nativeGetStarMapStats(startDate: string | null, endDate: string | null, projectId: string | null): string
  nativeGetTodayProjectWritingStatsSummary(projectId: string | null): Promise<string>
  nativeGetWritingSpeedCurve(startDate: string | null, endDate: string | null, bucketMinutes: number): string
  nativeGetWritingStats(): string
  nativeGetWritingStatsExplorer(preset: string | null, customStart: string | null, customEnd: string | null): Promise<string>
  nativeGetWritingStatsHeatmap(year: number): Promise<string>
  nativeGetWritingStatsSummary(startDate: string | null, endDate: string | null): string
  nativeGlobalSearchPage(query: string | null, scope: string | null, limit: number, cursor: string | null, contextJson: string | null): Promise<string>
  nativeHanddrawnThemeAnimation(root: string | null, enabled: boolean): Promise<string>
  nativeHanddrawnThemeEnable(root: string | null, enabled: boolean): Promise<string>
  nativeHanddrawnThemeFrame(root: string | null, id: string | null, timeMs: number, preview: boolean): Promise<string>
  nativeHanddrawnThemeImport(root: string | null, source: string | null): Promise<string>
  nativeHanddrawnThemeReset(root: string | null): Promise<string>
  nativeHanddrawnThemeState(root: string | null): Promise<string>
  nativeHandwritingFontAvailable(path: string | null, family: string | null): Promise<string>
  nativeHandwritingReveal(path: string | null, family: string | null, scalar: number): Promise<string>
  nativeInit(appDataRoot: string | null, filesDir: string | null, cacheDir: string | null, deviceId: string | null, appVersion: string | null, locale: string | null, timezone: string | null, isConnected: number, isMetered: number): number
  nativeInitDiagnostics(logDir: string | null, appDataRoot: string | null, deviceId: string | null, appVersion: string | null, buildKey: string | null, locale: string | null, timezone: string | null): number
  nativeIsAiAvailable(): number
  nativeListAllSyncConflicts(): Promise<string>
  nativeListBuiltinThemes(): string
  nativeListChapters(projectId: string | null, volumeId: string | null): string
  nativeListProjects(): string
  nativeListRootStarMaps(): Promise<string>
  nativeListStarMapAssetReferences(targetJson: string | null): string
  nativeListStarMapLibrary(scopeJson: string | null): string
  nativeListStarMapLibraryForReuse(scopeJson: string | null): string
  nativeListStarMaps(): string
  nativeListStarMapsForProject(projectId: string | null): string
  nativeListVolumes(projectId: string | null): string
  nativeLoadAppSyncState(): Promise<string>
  nativeLoadFullSyncState(): Promise<string>
  nativeLoadLatestFullSyncReport(): Promise<string>
  nativeLoadLocalSettings(): Promise<string>
  nativeLoadSyncConfig(): Promise<string>
  nativeLoadSyncConflictPreview(targetKind: string | null, projectId: string | null, path: string | null): Promise<string>
  nativeLoadSyncSecrets(): Promise<string>
  nativeLoadSyncableSettings(): Promise<string>
  nativeMoveStarMapLibraryEntry(entryId: string | null, scopeJson: string | null, parentFolderId: string | null): string
  nativeMoveStarMapNode(starmapId: string | null, nodeId: string | null, positionJson: string | null, expectedInstanceRevision: string | null): string
  nativeOpenChapter(projectId: string | null, volumeId: string | null, chapterId: string | null): string
  nativePerformSync(trigger: string | null, forceSync: boolean): Promise<string>
  nativePlanCrossLayerConnection(json: string | null): string
  nativeReadChapterVersion(projectId: string | null, volumeId: string | null, chapterId: string | null): Promise<string>
  nativeRecordDiagnosticEvent(payload: string | null): number
  nativeRecordEditorChangeStats(eventJson: string | null): Promise<boolean>
  nativeRecordWritingActivitySegment(segmentJson: string | null): Promise<boolean>
  nativeRegisterProofDeviceSystemName(name: string | null): boolean
  nativeReleaseStarMapLibraryAsset(targetJson: string | null): string
  nativeRemoveStarMapInstance(starmapId: string | null, instanceId: string | null, isEmbed: boolean): string
  nativeRenameChapter(projectId: string | null, volumeId: string | null, chapterId: string | null, newName: string | null): string
  nativeRenameProject(projectId: string | null, newName: string | null): string
  nativeRenameStarMap(starmapId: string | null, newTitle: string | null): string
  nativeRenameVolume(projectId: string | null, volumeId: string | null, newName: string | null): string
  nativeReorderChapters(projectId: string | null, volumeId: string | null, orderedIdsJson: string | null): string
  nativeReorderVolumes(projectId: string | null, orderedIdsJson: string | null): string
  nativeReplayChapterProof(requestJson: string | null): Promise<string>
  nativeReplayStarMapProof(requestJson: string | null): Promise<string>
  nativeResolveChapterLocation(chapterId: string | null): string
  nativeResolveStarMapPath(rootStarmapId: string | null, segmentsJson: string | null): string
  nativeResolveSyncConflict(targetKind: string | null, projectId: string | null, path: string | null, decision: string | null): Promise<string>
  nativeResolveVolumeLocation(volumeId: string | null): string
  nativeRouteStarMapEdges(json: string | null): string
  nativeSampleWritingSessionPace(launchedAtMs: number): Promise<string>
  nativeSaveAppSyncState(stateJson: string | null): Promise<string>
  nativeSaveChapter(projectId: string | null, volumeId: string | null, chapterId: string | null, content: string | null): string
  nativeSaveChapterVersioned(payload: string | null): Promise<string>
  nativeSaveChapterWithOptions(projectId: string | null, volumeId: string | null, chapterId: string | null, content: string | null, allowEmptyOverwrite: boolean): string
  nativeSaveLocalSettings(settingsJson: string | null): Promise<string>
  nativeSaveProjectDailyWritingGoal(projectId: string | null, goal: number): Promise<string>
  nativeSaveSyncConfig(configJson: string | null): Promise<string>
  nativeSaveSyncableSettings(settingsJson: string | null): Promise<string>
  nativeShowStarMapLibraryAsset(targetJson: string | null): string
  nativeStarMapObjectExists(starmapId: string | null, kind: string | null, objectId: string | null): string
  nativeSyncDiagnostics(): Promise<string>
  nativeSyncDryRun(): Promise<string>
  nativeSyncHasPendingMutations(): Promise<string>
  nativeSyncPhaseProgress(): string
  nativeUpdateNetworkState(isConnected: number, isMetered: number): number
  nativeUpdateStarMapEmbed(starmapId: string | null, instanceId: string | null, patchJson: string | null): string
  nativeUpdateStarMapNodeDefinition(starmapId: string | null, nodeId: string | null, patchJson: string | null): string
  nativeWriteEditorConflictMaterial(payload: string | null): Promise<string>
}
