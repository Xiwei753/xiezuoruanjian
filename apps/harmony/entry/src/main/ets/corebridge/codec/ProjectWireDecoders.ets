// ─── Project Wire Decoders ───
// Issue #1077：本文件的 decoder 由 tools/bridge_codegen 从 Rust serde DTO 的
// Schemars 序列化契约生成；块外只保留 Core 契约无法表达的兼容逻辑。
// 不要手改生成块；改 Rust DTO 后运行：
//   cargo run --manifest-path tools/bridge_codegen/Cargo.toml -- --repo .

// <wire-generated>
// 本块由 tools/bridge_codegen 从 Rust serde DTO 的 Schemars 序列化契约生成。
// 不要手改 decoder：新增/修改字段只改 core/writer_core 的 Rust DTO，然后运行
//   cargo run --manifest-path tools/bridge_codegen/Cargo.toml -- --repo .
import { DecodeResult, ok, err, reqStr, optStr, reqNum, optNum, reqBool, optBool, nullStr, nullNum, nullObj, reqObj, optObj, reqArray, optArray, nullArray, reqStrArray, optStrArray, nullStrArray, reqNumArray, optNumArray, nullNumArray, decodeNumberTuple } from './WireDecodeSupport'
import { ChapterContent, ChapterMeta, ChapterSaveReceipt, ChapterVersion, CurrentWritingSpeed, DateRange, MoveChapterOutcome, Project, ProjectStats, ProjectSummary, ProjectTree, ProjectWritingLifetimeStats, SpeedCurve, SpeedCurvePoint, Volume, VolumeTree, WritingStats } from '../dto/ProjectDtos'

export function decodeChapterContent(data: Object): DecodeResult<ChapterContent> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<ChapterContent>('ChapterContent: expected object')
  }
  const contentR = reqStr(data, 'content')
  if (!contentR.ok || contentR.value === undefined) { return err<ChapterContent>(`ChapterContent.content: ${contentR.error ?? 'missing or wrong type'}`) }
  const content: string = contentR.value
  const metaR = reqObj(data, 'meta')
  if (!metaR.ok || metaR.value === undefined) { return err<ChapterContent>(`ChapterContent.meta: ${metaR.error ?? 'missing object'}`) }
  const metaDecoded = decodeChapterMeta(metaR.value)
  if (!metaDecoded.ok || metaDecoded.value === undefined) { return err<ChapterContent>(`ChapterContent.meta: ${metaDecoded.error ?? 'decode failed'}`) }
  const meta: ChapterMeta = metaDecoded.value
  const versionR = reqObj(data, 'version')
  if (!versionR.ok || versionR.value === undefined) { return err<ChapterContent>(`ChapterContent.version: ${versionR.error ?? 'missing object'}`) }
  const versionDecoded = decodeChapterVersion(versionR.value)
  if (!versionDecoded.ok || versionDecoded.value === undefined) { return err<ChapterContent>(`ChapterContent.version: ${versionDecoded.error ?? 'decode failed'}`) }
  const version: ChapterVersion = versionDecoded.value
  const value: ChapterContent = { content: content, meta: meta, version: version }
  return ok<ChapterContent>(value)
}

export function decodeChapterMeta(data: Object): DecodeResult<ChapterMeta> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<ChapterMeta>('ChapterMeta: expected object')
  }
  const createdAtR = reqStr(data, 'createdAt')
  if (!createdAtR.ok || createdAtR.value === undefined) { return err<ChapterMeta>(`ChapterMeta.createdAt: ${createdAtR.error ?? 'missing or wrong type'}`) }
  const createdAt: string = createdAtR.value
  const hashR = reqStr(data, 'hash')
  if (!hashR.ok || hashR.value === undefined) { return err<ChapterMeta>(`ChapterMeta.hash: ${hashR.error ?? 'missing or wrong type'}`) }
  const hash: string = hashR.value
  const idR = reqStr(data, 'id')
  if (!idR.ok || idR.value === undefined) { return err<ChapterMeta>(`ChapterMeta.id: ${idR.error ?? 'missing or wrong type'}`) }
  const id: string = idR.value
  const noteR = nullStr(data, 'note')
  if (!noteR.ok) { return err<ChapterMeta>(`ChapterMeta.note: ${noteR.error ?? 'invalid'}`) }
  const note: string | null = noteR.value ?? null
  const orderR = reqNum(data, 'order')
  if (!orderR.ok || orderR.value === undefined) { return err<ChapterMeta>(`ChapterMeta.order: ${orderR.error ?? 'missing or wrong type'}`) }
  const order: number = orderR.value
  const titleR = reqStr(data, 'title')
  if (!titleR.ok || titleR.value === undefined) { return err<ChapterMeta>(`ChapterMeta.title: ${titleR.error ?? 'missing or wrong type'}`) }
  const title: string = titleR.value
  const updatedAtR = reqStr(data, 'updatedAt')
  if (!updatedAtR.ok || updatedAtR.value === undefined) { return err<ChapterMeta>(`ChapterMeta.updatedAt: ${updatedAtR.error ?? 'missing or wrong type'}`) }
  const updatedAt: string = updatedAtR.value
  const wordCountR = reqNum(data, 'wordCount')
  if (!wordCountR.ok || wordCountR.value === undefined) { return err<ChapterMeta>(`ChapterMeta.wordCount: ${wordCountR.error ?? 'missing or wrong type'}`) }
  const wordCount: number = wordCountR.value
  const value: ChapterMeta = { createdAt: createdAt, hash: hash, id: id, note: note, order: order, title: title, updatedAt: updatedAt, wordCount: wordCount }
  return ok<ChapterMeta>(value)
}

export function decodeChapterSaveReceipt(data: Object): DecodeResult<ChapterSaveReceipt> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<ChapterSaveReceipt>('ChapterSaveReceipt: expected object')
  }
  const chapterRelativePathR = reqStr(data, 'chapterRelativePath')
  if (!chapterRelativePathR.ok || chapterRelativePathR.value === undefined) { return err<ChapterSaveReceipt>(`ChapterSaveReceipt.chapterRelativePath: ${chapterRelativePathR.error ?? 'missing or wrong type'}`) }
  const chapterRelativePath: string = chapterRelativePathR.value
  const commitSequenceR = reqNum(data, 'commitSequence')
  if (!commitSequenceR.ok || commitSequenceR.value === undefined) { return err<ChapterSaveReceipt>(`ChapterSaveReceipt.commitSequence: ${commitSequenceR.error ?? 'missing or wrong type'}`) }
  const commitSequence: number = commitSequenceR.value
  const contentHashR = reqStr(data, 'contentHash')
  if (!contentHashR.ok || contentHashR.value === undefined) { return err<ChapterSaveReceipt>(`ChapterSaveReceipt.contentHash: ${contentHashR.error ?? 'missing or wrong type'}`) }
  const contentHash: string = contentHashR.value
  const contentLenR = reqNum(data, 'contentLen')
  if (!contentLenR.ok || contentLenR.value === undefined) { return err<ChapterSaveReceipt>(`ChapterSaveReceipt.contentLen: ${contentLenR.error ?? 'missing or wrong type'}`) }
  const contentLen: number = contentLenR.value
  const metaHashR = reqStr(data, 'metaHash')
  if (!metaHashR.ok || metaHashR.value === undefined) { return err<ChapterSaveReceipt>(`ChapterSaveReceipt.metaHash: ${metaHashR.error ?? 'missing or wrong type'}`) }
  const metaHash: string = metaHashR.value
  const pendingProjectionsR = reqArray(data, 'pendingProjections')
  if (!pendingProjectionsR.ok) { return err<ChapterSaveReceipt>(`ChapterSaveReceipt.pendingProjections: ${pendingProjectionsR.error ?? 'invalid'}`) }
  const pendingProjectionsSrc: Object[] = pendingProjectionsR.value ?? []
  const pendingProjections: string[] = []
  {
    for (let i = 0; i < pendingProjectionsSrc.length; i++) {
      const item: Object = pendingProjectionsSrc[i]
      if (typeof item !== 'string') { return err<ChapterSaveReceipt>(`ChapterSaveReceipt.pendingProjections: item ${i} is not string`) }
      pendingProjections.push(item as string)
    }
  }
  const transactionIdR = reqStr(data, 'transactionId')
  if (!transactionIdR.ok || transactionIdR.value === undefined) { return err<ChapterSaveReceipt>(`ChapterSaveReceipt.transactionId: ${transactionIdR.error ?? 'missing or wrong type'}`) }
  const transactionId: string = transactionIdR.value
  const updatedAtR = reqStr(data, 'updatedAt')
  if (!updatedAtR.ok || updatedAtR.value === undefined) { return err<ChapterSaveReceipt>(`ChapterSaveReceipt.updatedAt: ${updatedAtR.error ?? 'missing or wrong type'}`) }
  const updatedAt: string = updatedAtR.value
  const versionR = reqObj(data, 'version')
  if (!versionR.ok || versionR.value === undefined) { return err<ChapterSaveReceipt>(`ChapterSaveReceipt.version: ${versionR.error ?? 'missing object'}`) }
  const versionDecoded = decodeChapterVersion(versionR.value)
  if (!versionDecoded.ok || versionDecoded.value === undefined) { return err<ChapterSaveReceipt>(`ChapterSaveReceipt.version: ${versionDecoded.error ?? 'decode failed'}`) }
  const version: ChapterVersion = versionDecoded.value
  const wordCountR = reqNum(data, 'wordCount')
  if (!wordCountR.ok || wordCountR.value === undefined) { return err<ChapterSaveReceipt>(`ChapterSaveReceipt.wordCount: ${wordCountR.error ?? 'missing or wrong type'}`) }
  const wordCount: number = wordCountR.value
  const value: ChapterSaveReceipt = { chapterRelativePath: chapterRelativePath, commitSequence: commitSequence, contentHash: contentHash, contentLen: contentLen, metaHash: metaHash, pendingProjections: pendingProjections, transactionId: transactionId, updatedAt: updatedAt, version: version, wordCount: wordCount }
  return ok<ChapterSaveReceipt>(value)
}

export function decodeChapterVersion(data: Object): DecodeResult<ChapterVersion> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<ChapterVersion>('ChapterVersion: expected object')
  }
  const contentSha256R = reqStr(data, 'contentSha256')
  if (!contentSha256R.ok || contentSha256R.value === undefined) { return err<ChapterVersion>(`ChapterVersion.contentSha256: ${contentSha256R.error ?? 'missing or wrong type'}`) }
  const contentSha256: string = contentSha256R.value
  const objectGenerationR = reqStr(data, 'objectGeneration')
  if (!objectGenerationR.ok || objectGenerationR.value === undefined) { return err<ChapterVersion>(`ChapterVersion.objectGeneration: ${objectGenerationR.error ?? 'missing or wrong type'}`) }
  const objectGeneration: string = objectGenerationR.value
  const revisionR = reqNum(data, 'revision')
  if (!revisionR.ok || revisionR.value === undefined) { return err<ChapterVersion>(`ChapterVersion.revision: ${revisionR.error ?? 'missing or wrong type'}`) }
  const revision: number = revisionR.value
  const value: ChapterVersion = { contentSha256: contentSha256, objectGeneration: objectGeneration, revision: revision }
  return ok<ChapterVersion>(value)
}

export function decodeCurrentWritingSpeed(data: Object): DecodeResult<CurrentWritingSpeed> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<CurrentWritingSpeed>('CurrentWritingSpeed: expected object')
  }
  const charsPerMinuteR = reqNum(data, 'charsPerMinute')
  if (!charsPerMinuteR.ok || charsPerMinuteR.value === undefined) { return err<CurrentWritingSpeed>(`CurrentWritingSpeed.charsPerMinute: ${charsPerMinuteR.error ?? 'missing or wrong type'}`) }
  const charsPerMinute: number = charsPerMinuteR.value
  const charsTypedR = reqNum(data, 'charsTyped')
  if (!charsTypedR.ok || charsTypedR.value === undefined) { return err<CurrentWritingSpeed>(`CurrentWritingSpeed.charsTyped: ${charsTypedR.error ?? 'missing or wrong type'}`) }
  const charsTyped: number = charsTypedR.value
  const sampledAtMsR = reqNum(data, 'sampledAtMs')
  if (!sampledAtMsR.ok || sampledAtMsR.value === undefined) { return err<CurrentWritingSpeed>(`CurrentWritingSpeed.sampledAtMs: ${sampledAtMsR.error ?? 'missing or wrong type'}`) }
  const sampledAtMs: number = sampledAtMsR.value
  const windowSecondsR = reqNum(data, 'windowSeconds')
  if (!windowSecondsR.ok || windowSecondsR.value === undefined) { return err<CurrentWritingSpeed>(`CurrentWritingSpeed.windowSeconds: ${windowSecondsR.error ?? 'missing or wrong type'}`) }
  const windowSeconds: number = windowSecondsR.value
  const value: CurrentWritingSpeed = { charsPerMinute: charsPerMinute, charsTyped: charsTyped, sampledAtMs: sampledAtMs, windowSeconds: windowSeconds }
  return ok<CurrentWritingSpeed>(value)
}

export function decodeDateRange(data: Object): DecodeResult<DateRange> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<DateRange>('DateRange: expected object')
  }
  const endDateR = reqStr(data, 'endDate')
  if (!endDateR.ok || endDateR.value === undefined) { return err<DateRange>(`DateRange.endDate: ${endDateR.error ?? 'missing or wrong type'}`) }
  const endDate: string = endDateR.value
  const startDateR = reqStr(data, 'startDate')
  if (!startDateR.ok || startDateR.value === undefined) { return err<DateRange>(`DateRange.startDate: ${startDateR.error ?? 'missing or wrong type'}`) }
  const startDate: string = startDateR.value
  const value: DateRange = { endDate: endDate, startDate: startDate }
  return ok<DateRange>(value)
}

export function decodeMoveChapterOutcome(data: Object): DecodeResult<MoveChapterOutcome> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<MoveChapterOutcome>('MoveChapterOutcome: expected object')
  }
  const historyPendingR = reqBool(data, 'historyPending')
  if (!historyPendingR.ok || historyPendingR.value === undefined) { return err<MoveChapterOutcome>(`MoveChapterOutcome.historyPending: ${historyPendingR.error ?? 'missing or wrong type'}`) }
  const historyPending: boolean = historyPendingR.value
  const journalTokenR = reqStr(data, 'journalToken')
  if (!journalTokenR.ok || journalTokenR.value === undefined) { return err<MoveChapterOutcome>(`MoveChapterOutcome.journalToken: ${journalTokenR.error ?? 'missing or wrong type'}`) }
  const journalToken: string = journalTokenR.value
  const movedR = reqBool(data, 'moved')
  if (!movedR.ok || movedR.value === undefined) { return err<MoveChapterOutcome>(`MoveChapterOutcome.moved: ${movedR.error ?? 'missing or wrong type'}`) }
  const moved: boolean = movedR.value
  const value: MoveChapterOutcome = { historyPending: historyPending, journalToken: journalToken, moved: moved }
  return ok<MoveChapterOutcome>(value)
}

export function decodeProject(data: Object): DecodeResult<Project> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<Project>('Project: expected object')
  }
  const createdAtR = reqStr(data, 'createdAt')
  if (!createdAtR.ok || createdAtR.value === undefined) { return err<Project>(`Project.createdAt: ${createdAtR.error ?? 'missing or wrong type'}`) }
  const createdAt: string = createdAtR.value
  const idR = reqStr(data, 'id')
  if (!idR.ok || idR.value === undefined) { return err<Project>(`Project.id: ${idR.error ?? 'missing or wrong type'}`) }
  const id: string = idR.value
  const titleR = reqStr(data, 'title')
  if (!titleR.ok || titleR.value === undefined) { return err<Project>(`Project.title: ${titleR.error ?? 'missing or wrong type'}`) }
  const title: string = titleR.value
  const updatedAtR = reqStr(data, 'updatedAt')
  if (!updatedAtR.ok || updatedAtR.value === undefined) { return err<Project>(`Project.updatedAt: ${updatedAtR.error ?? 'missing or wrong type'}`) }
  const updatedAt: string = updatedAtR.value
  const value: Project = { createdAt: createdAt, id: id, title: title, updatedAt: updatedAt }
  return ok<Project>(value)
}

export function decodeProjectStats(data: Object): DecodeResult<ProjectStats> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<ProjectStats>('ProjectStats: expected object')
  }
  const chapterCountR = reqNum(data, 'chapterCount')
  if (!chapterCountR.ok || chapterCountR.value === undefined) { return err<ProjectStats>(`ProjectStats.chapterCount: ${chapterCountR.error ?? 'missing or wrong type'}`) }
  const chapterCount: number = chapterCountR.value
  const totalWordCountR = reqNum(data, 'totalWordCount')
  if (!totalWordCountR.ok || totalWordCountR.value === undefined) { return err<ProjectStats>(`ProjectStats.totalWordCount: ${totalWordCountR.error ?? 'missing or wrong type'}`) }
  const totalWordCount: number = totalWordCountR.value
  const volumeCountR = reqNum(data, 'volumeCount')
  if (!volumeCountR.ok || volumeCountR.value === undefined) { return err<ProjectStats>(`ProjectStats.volumeCount: ${volumeCountR.error ?? 'missing or wrong type'}`) }
  const volumeCount: number = volumeCountR.value
  const value: ProjectStats = { chapterCount: chapterCount, totalWordCount: totalWordCount, volumeCount: volumeCount }
  return ok<ProjectStats>(value)
}

export function decodeProjectSummary(data: Object): DecodeResult<ProjectSummary> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<ProjectSummary>('ProjectSummary: expected object')
  }
  const chapterCountR = reqNum(data, 'chapterCount')
  if (!chapterCountR.ok || chapterCountR.value === undefined) { return err<ProjectSummary>(`ProjectSummary.chapterCount: ${chapterCountR.error ?? 'missing or wrong type'}`) }
  const chapterCount: number = chapterCountR.value
  const createdAtR = reqStr(data, 'createdAt')
  if (!createdAtR.ok || createdAtR.value === undefined) { return err<ProjectSummary>(`ProjectSummary.createdAt: ${createdAtR.error ?? 'missing or wrong type'}`) }
  const createdAt: string = createdAtR.value
  const idR = reqStr(data, 'id')
  if (!idR.ok || idR.value === undefined) { return err<ProjectSummary>(`ProjectSummary.id: ${idR.error ?? 'missing or wrong type'}`) }
  const id: string = idR.value
  const titleR = reqStr(data, 'title')
  if (!titleR.ok || titleR.value === undefined) { return err<ProjectSummary>(`ProjectSummary.title: ${titleR.error ?? 'missing or wrong type'}`) }
  const title: string = titleR.value
  const totalWordCountR = reqNum(data, 'totalWordCount')
  if (!totalWordCountR.ok || totalWordCountR.value === undefined) { return err<ProjectSummary>(`ProjectSummary.totalWordCount: ${totalWordCountR.error ?? 'missing or wrong type'}`) }
  const totalWordCount: number = totalWordCountR.value
  const updatedAtR = reqStr(data, 'updatedAt')
  if (!updatedAtR.ok || updatedAtR.value === undefined) { return err<ProjectSummary>(`ProjectSummary.updatedAt: ${updatedAtR.error ?? 'missing or wrong type'}`) }
  const updatedAt: string = updatedAtR.value
  const volumeCountR = reqNum(data, 'volumeCount')
  if (!volumeCountR.ok || volumeCountR.value === undefined) { return err<ProjectSummary>(`ProjectSummary.volumeCount: ${volumeCountR.error ?? 'missing or wrong type'}`) }
  const volumeCount: number = volumeCountR.value
  const value: ProjectSummary = { chapterCount: chapterCount, createdAt: createdAt, id: id, title: title, totalWordCount: totalWordCount, updatedAt: updatedAt, volumeCount: volumeCount }
  return ok<ProjectSummary>(value)
}

export function decodeProjectTree(data: Object): DecodeResult<ProjectTree> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<ProjectTree>('ProjectTree: expected object')
  }
  const projectR = reqObj(data, 'project')
  if (!projectR.ok || projectR.value === undefined) { return err<ProjectTree>(`ProjectTree.project: ${projectR.error ?? 'missing object'}`) }
  const projectDecoded = decodeProject(projectR.value)
  if (!projectDecoded.ok || projectDecoded.value === undefined) { return err<ProjectTree>(`ProjectTree.project: ${projectDecoded.error ?? 'decode failed'}`) }
  const project: Project = projectDecoded.value
  const statsR = reqObj(data, 'stats')
  if (!statsR.ok || statsR.value === undefined) { return err<ProjectTree>(`ProjectTree.stats: ${statsR.error ?? 'missing object'}`) }
  const statsDecoded = decodeProjectStats(statsR.value)
  if (!statsDecoded.ok || statsDecoded.value === undefined) { return err<ProjectTree>(`ProjectTree.stats: ${statsDecoded.error ?? 'decode failed'}`) }
  const stats: ProjectStats = statsDecoded.value
  const volumesR = reqArray(data, 'volumes')
  if (!volumesR.ok) { return err<ProjectTree>(`ProjectTree.volumes: ${volumesR.error ?? 'invalid'}`) }
  const volumesSrc: Object[] = volumesR.value ?? []
  const volumes: VolumeTree[] = []
  {
    for (let i = 0; i < volumesSrc.length; i++) {
      const item: Object = volumesSrc[i]
      const itemR = decodeVolumeTree(item)
      if (!itemR.ok || itemR.value === undefined) { return err<ProjectTree>(`ProjectTree.volumes: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      volumes.push(itemR.value)
    }
  }
  const value: ProjectTree = { project: project, stats: stats, volumes: volumes }
  return ok<ProjectTree>(value)
}

export function decodeProjectWritingLifetimeStats(data: Object): DecodeResult<ProjectWritingLifetimeStats> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<ProjectWritingLifetimeStats>('ProjectWritingLifetimeStats: expected object')
  }
  const bestWritingDayR = nullStr(data, 'bestWritingDay')
  if (!bestWritingDayR.ok) { return err<ProjectWritingLifetimeStats>(`ProjectWritingLifetimeStats.bestWritingDay: ${bestWritingDayR.error ?? 'invalid'}`) }
  const bestWritingDay: string | null = bestWritingDayR.value ?? null
  const bestWritingDayCharsR = reqNum(data, 'bestWritingDayChars')
  if (!bestWritingDayCharsR.ok || bestWritingDayCharsR.value === undefined) { return err<ProjectWritingLifetimeStats>(`ProjectWritingLifetimeStats.bestWritingDayChars: ${bestWritingDayCharsR.error ?? 'missing or wrong type'}`) }
  const bestWritingDayChars: number = bestWritingDayCharsR.value
  const createdAtR = reqStr(data, 'createdAt')
  if (!createdAtR.ok || createdAtR.value === undefined) { return err<ProjectWritingLifetimeStats>(`ProjectWritingLifetimeStats.createdAt: ${createdAtR.error ?? 'missing or wrong type'}`) }
  const createdAt: string = createdAtR.value
  const currentWordCountR = reqNum(data, 'currentWordCount')
  if (!currentWordCountR.ok || currentWordCountR.value === undefined) { return err<ProjectWritingLifetimeStats>(`ProjectWritingLifetimeStats.currentWordCount: ${currentWordCountR.error ?? 'missing or wrong type'}`) }
  const currentWordCount: number = currentWordCountR.value
  const firstWrittenAtR = nullStr(data, 'firstWrittenAt')
  if (!firstWrittenAtR.ok) { return err<ProjectWritingLifetimeStats>(`ProjectWritingLifetimeStats.firstWrittenAt: ${firstWrittenAtR.error ?? 'invalid'}`) }
  const firstWrittenAt: string | null = firstWrittenAtR.value ?? null
  const historyScopeR = reqStr(data, 'historyScope')
  if (!historyScopeR.ok || historyScopeR.value === undefined) { return err<ProjectWritingLifetimeStats>(`ProjectWritingLifetimeStats.historyScope: ${historyScopeR.error ?? 'missing or wrong type'}`) }
  const historyScope: string = historyScopeR.value
  const projectIdR = reqStr(data, 'projectId')
  if (!projectIdR.ok || projectIdR.value === undefined) { return err<ProjectWritingLifetimeStats>(`ProjectWritingLifetimeStats.projectId: ${projectIdR.error ?? 'missing or wrong type'}`) }
  const projectId: string = projectIdR.value
  const totalHumanTypedCharsR = reqNum(data, 'totalHumanTypedChars')
  if (!totalHumanTypedCharsR.ok || totalHumanTypedCharsR.value === undefined) { return err<ProjectWritingLifetimeStats>(`ProjectWritingLifetimeStats.totalHumanTypedChars: ${totalHumanTypedCharsR.error ?? 'missing or wrong type'}`) }
  const totalHumanTypedChars: number = totalHumanTypedCharsR.value
  const writingDaysR = reqNum(data, 'writingDays')
  if (!writingDaysR.ok || writingDaysR.value === undefined) { return err<ProjectWritingLifetimeStats>(`ProjectWritingLifetimeStats.writingDays: ${writingDaysR.error ?? 'missing or wrong type'}`) }
  const writingDays: number = writingDaysR.value
  const value: ProjectWritingLifetimeStats = { bestWritingDay: bestWritingDay, bestWritingDayChars: bestWritingDayChars, createdAt: createdAt, currentWordCount: currentWordCount, firstWrittenAt: firstWrittenAt, historyScope: historyScope, projectId: projectId, totalHumanTypedChars: totalHumanTypedChars, writingDays: writingDays }
  return ok<ProjectWritingLifetimeStats>(value)
}

export function decodeSpeedCurve(data: Object): DecodeResult<SpeedCurve> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<SpeedCurve>('SpeedCurve: expected object')
  }
  const bucketMinutesR = reqNum(data, 'bucketMinutes')
  if (!bucketMinutesR.ok || bucketMinutesR.value === undefined) { return err<SpeedCurve>(`SpeedCurve.bucketMinutes: ${bucketMinutesR.error ?? 'missing or wrong type'}`) }
  const bucketMinutes: number = bucketMinutesR.value
  const bucketsR = reqArray(data, 'buckets')
  if (!bucketsR.ok) { return err<SpeedCurve>(`SpeedCurve.buckets: ${bucketsR.error ?? 'invalid'}`) }
  const bucketsSrc: Object[] = bucketsR.value ?? []
  const buckets: SpeedCurvePoint[] = []
  {
    for (let i = 0; i < bucketsSrc.length; i++) {
      const item: Object = bucketsSrc[i]
      const itemR = decodeSpeedCurvePoint(item)
      if (!itemR.ok || itemR.value === undefined) { return err<SpeedCurve>(`SpeedCurve.buckets: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      buckets.push(itemR.value)
    }
  }
  const rangeR = reqObj(data, 'range')
  if (!rangeR.ok || rangeR.value === undefined) { return err<SpeedCurve>(`SpeedCurve.range: ${rangeR.error ?? 'missing object'}`) }
  const rangeDecoded = decodeDateRange(rangeR.value)
  if (!rangeDecoded.ok || rangeDecoded.value === undefined) { return err<SpeedCurve>(`SpeedCurve.range: ${rangeDecoded.error ?? 'decode failed'}`) }
  const range: DateRange = rangeDecoded.value
  const value: SpeedCurve = { bucketMinutes: bucketMinutes, buckets: buckets, range: range }
  return ok<SpeedCurve>(value)
}

export function decodeSpeedCurvePoint(data: Object): DecodeResult<SpeedCurvePoint> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<SpeedCurvePoint>('SpeedCurvePoint: expected object')
  }
  const charsPerMinuteR = reqNum(data, 'charsPerMinute')
  if (!charsPerMinuteR.ok || charsPerMinuteR.value === undefined) { return err<SpeedCurvePoint>(`SpeedCurvePoint.charsPerMinute: ${charsPerMinuteR.error ?? 'missing or wrong type'}`) }
  const charsPerMinute: number = charsPerMinuteR.value
  const charsTypedR = reqNum(data, 'charsTyped')
  if (!charsTypedR.ok || charsTypedR.value === undefined) { return err<SpeedCurvePoint>(`SpeedCurvePoint.charsTyped: ${charsTypedR.error ?? 'missing or wrong type'}`) }
  const charsTyped: number = charsTypedR.value
  const endMsR = reqNum(data, 'endMs')
  if (!endMsR.ok || endMsR.value === undefined) { return err<SpeedCurvePoint>(`SpeedCurvePoint.endMs: ${endMsR.error ?? 'missing or wrong type'}`) }
  const endMs: number = endMsR.value
  const startMsR = reqNum(data, 'startMs')
  if (!startMsR.ok || startMsR.value === undefined) { return err<SpeedCurvePoint>(`SpeedCurvePoint.startMs: ${startMsR.error ?? 'missing or wrong type'}`) }
  const startMs: number = startMsR.value
  const value: SpeedCurvePoint = { charsPerMinute: charsPerMinute, charsTyped: charsTyped, endMs: endMs, startMs: startMs }
  return ok<SpeedCurvePoint>(value)
}

export function decodeVolume(data: Object): DecodeResult<Volume> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<Volume>('Volume: expected object')
  }
  const createdAtR = reqStr(data, 'createdAt')
  if (!createdAtR.ok || createdAtR.value === undefined) { return err<Volume>(`Volume.createdAt: ${createdAtR.error ?? 'missing or wrong type'}`) }
  const createdAt: string = createdAtR.value
  const idR = reqStr(data, 'id')
  if (!idR.ok || idR.value === undefined) { return err<Volume>(`Volume.id: ${idR.error ?? 'missing or wrong type'}`) }
  const id: string = idR.value
  const orderR = reqNum(data, 'order')
  if (!orderR.ok || orderR.value === undefined) { return err<Volume>(`Volume.order: ${orderR.error ?? 'missing or wrong type'}`) }
  const order: number = orderR.value
  const titleR = reqStr(data, 'title')
  if (!titleR.ok || titleR.value === undefined) { return err<Volume>(`Volume.title: ${titleR.error ?? 'missing or wrong type'}`) }
  const title: string = titleR.value
  const updatedAtR = reqStr(data, 'updatedAt')
  if (!updatedAtR.ok || updatedAtR.value === undefined) { return err<Volume>(`Volume.updatedAt: ${updatedAtR.error ?? 'missing or wrong type'}`) }
  const updatedAt: string = updatedAtR.value
  const value: Volume = { createdAt: createdAt, id: id, order: order, title: title, updatedAt: updatedAt }
  return ok<Volume>(value)
}

export function decodeVolumeTree(data: Object): DecodeResult<VolumeTree> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<VolumeTree>('VolumeTree: expected object')
  }
  const chaptersR = reqArray(data, 'chapters')
  if (!chaptersR.ok) { return err<VolumeTree>(`VolumeTree.chapters: ${chaptersR.error ?? 'invalid'}`) }
  const chaptersSrc: Object[] = chaptersR.value ?? []
  const chapters: ChapterMeta[] = []
  {
    for (let i = 0; i < chaptersSrc.length; i++) {
      const item: Object = chaptersSrc[i]
      const itemR = decodeChapterMeta(item)
      if (!itemR.ok || itemR.value === undefined) { return err<VolumeTree>(`VolumeTree.chapters: item ${i}: ${itemR.error ?? 'decode failed'}`) }
      chapters.push(itemR.value)
    }
  }
  const volumeR = reqObj(data, 'volume')
  if (!volumeR.ok || volumeR.value === undefined) { return err<VolumeTree>(`VolumeTree.volume: ${volumeR.error ?? 'missing object'}`) }
  const volumeDecoded = decodeVolume(volumeR.value)
  if (!volumeDecoded.ok || volumeDecoded.value === undefined) { return err<VolumeTree>(`VolumeTree.volume: ${volumeDecoded.error ?? 'decode failed'}`) }
  const volume: Volume = volumeDecoded.value
  const value: VolumeTree = { chapters: chapters, volume: volume }
  return ok<VolumeTree>(value)
}

export function decodeWritingStats(data: Object): DecodeResult<WritingStats> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<WritingStats>('WritingStats: expected object')
  }
  const daysCountR = reqNum(data, 'daysCount')
  if (!daysCountR.ok || daysCountR.value === undefined) { return err<WritingStats>(`WritingStats.daysCount: ${daysCountR.error ?? 'missing or wrong type'}`) }
  const daysCount: number = daysCountR.value
  const rangeR = reqObj(data, 'range')
  if (!rangeR.ok || rangeR.value === undefined) { return err<WritingStats>(`WritingStats.range: ${rangeR.error ?? 'missing object'}`) }
  const rangeDecoded = decodeDateRange(rangeR.value)
  if (!rangeDecoded.ok || rangeDecoded.value === undefined) { return err<WritingStats>(`WritingStats.range: ${rangeDecoded.error ?? 'decode failed'}`) }
  const range: DateRange = rangeDecoded.value
  const totalActiveSecondsR = reqNum(data, 'totalActiveSeconds')
  if (!totalActiveSecondsR.ok || totalActiveSecondsR.value === undefined) { return err<WritingStats>(`WritingStats.totalActiveSeconds: ${totalActiveSecondsR.error ?? 'missing or wrong type'}`) }
  const totalActiveSeconds: number = totalActiveSecondsR.value
  const totalAiInsertedCharsR = reqNum(data, 'totalAiInsertedChars')
  if (!totalAiInsertedCharsR.ok || totalAiInsertedCharsR.value === undefined) { return err<WritingStats>(`WritingStats.totalAiInsertedChars: ${totalAiInsertedCharsR.error ?? 'missing or wrong type'}`) }
  const totalAiInsertedChars: number = totalAiInsertedCharsR.value
  const totalDeletedCharsR = reqNum(data, 'totalDeletedChars')
  if (!totalDeletedCharsR.ok || totalDeletedCharsR.value === undefined) { return err<WritingStats>(`WritingStats.totalDeletedChars: ${totalDeletedCharsR.error ?? 'missing or wrong type'}`) }
  const totalDeletedChars: number = totalDeletedCharsR.value
  const totalHumanTypedCharsR = reqNum(data, 'totalHumanTypedChars')
  if (!totalHumanTypedCharsR.ok || totalHumanTypedCharsR.value === undefined) { return err<WritingStats>(`WritingStats.totalHumanTypedChars: ${totalHumanTypedCharsR.error ?? 'missing or wrong type'}`) }
  const totalHumanTypedChars: number = totalHumanTypedCharsR.value
  const totalNetDeltaCharsR = reqNum(data, 'totalNetDeltaChars')
  if (!totalNetDeltaCharsR.ok || totalNetDeltaCharsR.value === undefined) { return err<WritingStats>(`WritingStats.totalNetDeltaChars: ${totalNetDeltaCharsR.error ?? 'missing or wrong type'}`) }
  const totalNetDeltaChars: number = totalNetDeltaCharsR.value
  const totalPastedCharsR = reqNum(data, 'totalPastedChars')
  if (!totalPastedCharsR.ok || totalPastedCharsR.value === undefined) { return err<WritingStats>(`WritingStats.totalPastedChars: ${totalPastedCharsR.error ?? 'missing or wrong type'}`) }
  const totalPastedChars: number = totalPastedCharsR.value
  const totalSessionsR = reqNum(data, 'totalSessions')
  if (!totalSessionsR.ok || totalSessionsR.value === undefined) { return err<WritingStats>(`WritingStats.totalSessions: ${totalSessionsR.error ?? 'missing or wrong type'}`) }
  const totalSessions: number = totalSessionsR.value
  const totalVerifiedTypedCharsR = reqNum(data, 'totalVerifiedTypedChars')
  if (!totalVerifiedTypedCharsR.ok || totalVerifiedTypedCharsR.value === undefined) { return err<WritingStats>(`WritingStats.totalVerifiedTypedChars: ${totalVerifiedTypedCharsR.error ?? 'missing or wrong type'}`) }
  const totalVerifiedTypedChars: number = totalVerifiedTypedCharsR.value
  const value: WritingStats = { daysCount: daysCount, range: range, totalActiveSeconds: totalActiveSeconds, totalAiInsertedChars: totalAiInsertedChars, totalDeletedChars: totalDeletedChars, totalHumanTypedChars: totalHumanTypedChars, totalNetDeltaChars: totalNetDeltaChars, totalPastedChars: totalPastedChars, totalSessions: totalSessions, totalVerifiedTypedChars: totalVerifiedTypedChars }
  return ok<WritingStats>(value)
}

// </wire-generated>
