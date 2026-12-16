import { ChapterMeta, ChapterContent, ChapterSaveReceipt, ChapterVersion } from '../dto/ProjectDtos'
import { EditorConflictMaterialRequest, EditorConflictMaterialReceipt } from '../dto/EditorConflictDtos'
import { ChapterLocation, ResultEnvelope } from '../dto/ResultEnvelope'
import { NativeCoreModule, ChapterLocationFailure } from './NativeCoreModule'
import { decodeArray } from '../codec/WireDecodeSupport'
import { decodeChapterMeta, decodeChapterContent, decodeChapterSaveReceipt, decodeChapterVersion } from '../codec/ProjectWireDecoders'
import { decodeEditorConflictMaterialReceipt } from '../codec/EditorConflictWireDecoders'

function nativeError<T>(e: Object): ResultEnvelope<T> {
  return { success: false, errorCode: 'NATIVE_ERROR', userMessage: String(e)}
}

// Issue #1073：resolveChapterLocation 返回 null 时不能一律报 'Chapter ... not found'。
// 读 NativeCoreModule 保留的最后失败原因：Core 明确回 CHAPTER_NOT_FOUND 才是章节不存在；
// 其它（NATIVE_ERROR / SCHEMA_MISMATCH / 空错误码）都是「位置解析失败」，
// 用 CHAPTER_LOCATION_UNRESOLVED 区分，并把真实原因放进 rawError，不再吞掉。
function chapterLocationError<T>(core: NativeCoreModule, chapterId: string): ResultEnvelope<T> {
  const failure: ChapterLocationFailure | null = core.getLastChapterLocationFailure()
  const coreErrorCode: string = failure !== null ? failure.errorCode : ''
  const messageKey: string | undefined = failure !== null && failure.messageKey.length > 0
    ? failure.messageKey
    : undefined
  const rawError: string = failure !== null && failure.rawError.length > 0
    ? failure.rawError
    : (coreErrorCode.length > 0
      ? `resolveChapterLocation failed: ${coreErrorCode}`
      : 'resolveChapterLocation returned null without failure detail')
  if (coreErrorCode === 'CHAPTER_NOT_FOUND') {
    const notFound: ResultEnvelope<T> = {
      success: false,
      errorCode: 'CHAPTER_NOT_FOUND',
      userMessage: `Chapter ${chapterId} not found`,
      messageKey: messageKey,
      rawError: rawError
    }
    return notFound
  }
  const detailCode: string = coreErrorCode.length > 0 ? coreErrorCode : 'NATIVE_ERROR'
  const unresolved: ResultEnvelope<T> = {
    success: false,
    errorCode: 'CHAPTER_LOCATION_UNRESOLVED',
    userMessage: `Chapter ${chapterId} location unresolved (${detailCode})`,
    messageKey: messageKey,
    rawError: rawError,
    failureStage: 'resolve_chapter_location'
  }
  return unresolved
}

export class NativeChapterBridge {
  private core: NativeCoreModule

  constructor(core: NativeCoreModule) {
    this.core = core
  }

  async listChapters(volumeId: string): Promise<ResultEnvelope<ChapterMeta[]>> {
    const projectId = await this.core.resolveVolumeProjectId(volumeId)
    if (!projectId) {
      return { success: false, errorCode: 'VOLUME_NOT_FOUND', userMessage: `Volume ${volumeId} not found in any project`}
    }
    try {
      const jsonStr: string = this.core.getNativeModule().nativeListChapters(projectId, volumeId)
      return this.core.decodeEnvelope<ChapterMeta[]>(jsonStr,
        (d: Object) => decodeArray<ChapterMeta>(d, decodeChapterMeta, 'ChapterMeta'))
    } catch (e) { return nativeError<ChapterMeta[]>(e) }
  }

  async loadChapter(chapterId: string): Promise<ResultEnvelope<ChapterContent>> {
    const loc = await this.core.resolveChapterLocation(chapterId)
    if (!loc) {
      return chapterLocationError<ChapterContent>(this.core, chapterId)
    }
    try {
      const jsonStr: string = this.core.getNativeModule().nativeOpenChapter(loc.projectId, loc.volumeId, chapterId)
      return this.core.decodeEnvelope<ChapterContent>(jsonStr, decodeChapterContent)
    } catch (e) { return nativeError<ChapterContent>(e) }
  }

  async readChapterVersion(chapterId: string): Promise<ResultEnvelope<ChapterVersion>> {
    const loc = await this.core.resolveChapterLocation(chapterId)
    if (!loc) {
      return chapterLocationError<ChapterVersion>(this.core, chapterId)
    }
    try {
      const jsonStr: string = await this.core.getNativeModule()
        .nativeReadChapterVersion(loc.projectId, loc.volumeId, chapterId)
      return this.core.decodeEnvelope<ChapterVersion>(jsonStr, decodeChapterVersion)
    } catch (e) { return nativeError<ChapterVersion>(e) }
  }

  async saveChapter(chapterId: string, text: string): Promise<ResultEnvelope<ChapterSaveReceipt>> {
    const loc = await this.core.resolveChapterLocation(chapterId)
    if (!loc) {
      return chapterLocationError<ChapterSaveReceipt>(this.core, chapterId)
    }
    try {
      const jsonStr: string = this.core.getNativeModule().nativeSaveChapter(loc.projectId, loc.volumeId, chapterId, text)
      return this.core.decodeEnvelope<ChapterSaveReceipt>(jsonStr, decodeChapterSaveReceipt)
    } catch (e) { return nativeError<ChapterSaveReceipt>(e) }
  }

  // Issue #1054：空正文保存必须由调用方显式声明意图；普通 saveChapter 仍走安全接口。
  async saveChapterWithOptions(chapterId: string, text: string,
    allowEmptyOverwrite: boolean): Promise<ResultEnvelope<ChapterSaveReceipt>> {
    const loc = await this.core.resolveChapterLocation(chapterId)
    if (!loc) {
      return chapterLocationError<ChapterSaveReceipt>(this.core, chapterId)
    }
    try {
      const jsonStr: string = this.core.getNativeModule().nativeSaveChapterWithOptions(
        loc.projectId, loc.volumeId, chapterId, text, allowEmptyOverwrite)
      return this.core.decodeEnvelope<ChapterSaveReceipt>(jsonStr, decodeChapterSaveReceipt)
    } catch (e) { return nativeError<ChapterSaveReceipt>(e) }
  }

  // Issue #1059：完整版本 CAS 的保存/清空。expected 必须来自最近一次 open/save。
  // Issue #1069：proofBatchJson 是 Core 生成的显式证明批次（JSON 数组字符串），
  // 正文与证明一次提交；空串只用于确实没有编辑事实的保存。
  async saveChapterVersioned(location: ChapterLocation, text: string, expected: ChapterVersion,
    baseContent: string, allowEmptyOverwrite: boolean,
    proofSnapshotRevision: number, proofBatchJson: string): Promise<ResultEnvelope<ChapterSaveReceipt>> {
    try {
      const payload: string = JSON.stringify({
        projectId: location.projectId,
        volumeId: location.volumeId,
        chapterId: location.chapterId,
        content: text,
        generation: expected.objectGeneration,
        revision: expected.revision,
        sha256: expected.contentSha256,
        baseContent: baseContent,
        allowEmptyOverwrite: allowEmptyOverwrite,
        proofSnapshotRevision: proofSnapshotRevision,
        proofBatchJson: proofBatchJson,
        clear: false
      })
      const jsonStr: string = await this.core.getNativeModule().nativeSaveChapterVersioned(payload)
      return this.core.decodeEnvelope<ChapterSaveReceipt>(jsonStr, decodeChapterSaveReceipt)
    } catch (e) { return nativeError<ChapterSaveReceipt>(e) }
  }

  // Issue #1063：编辑会话冲突材料专用入口。只写 base/local/incoming 与 editor-session.json，
  // 不发布正文、不做版本 CAS；返回冲突事务 id 与冲突目录供状态机后续处理。
  async writeEditorConflictMaterial(
    request: EditorConflictMaterialRequest): Promise<ResultEnvelope<EditorConflictMaterialReceipt>> {
    const loc = await this.core.resolveChapterLocation(request.chapterId)
    if (!loc) {
      return { success: false, errorCode: 'CHAPTER_NOT_FOUND', userMessage: `Chapter ${request.chapterId} not found`}
    }
    try {
      const payload: string = JSON.stringify({
        projectId: loc.projectId,
        volumeId: loc.volumeId,
        chapterId: request.chapterId,
        baseContent: request.baseContent,
        coreContent: request.coreContent,
        nativeContent: request.nativeContent,
        coreVersion: request.coreVersion,
        localVersion: request.localVersion,
        coreSessionId: request.coreSessionId,
        localSessionId: request.localSessionId,
        coreRevision: request.coreRevision,
        baseRevision: request.baseRevision,
        changeSequence: request.changeSequence,
        detail: request.detail
      })
      const jsonStr: string = await this.core.getNativeModule().nativeWriteEditorConflictMaterial(payload)
      return this.core.decodeEnvelope<EditorConflictMaterialReceipt>(jsonStr, decodeEditorConflictMaterialReceipt)
    } catch (e) { return nativeError<EditorConflictMaterialReceipt>(e) }
  }

  async clearChapterVersioned(location: ChapterLocation, expected: ChapterVersion,
    baseContent: string, proofSnapshotRevision: number,
    proofBatchJson: string): Promise<ResultEnvelope<ChapterSaveReceipt>> {
    try {
      const payload: string = JSON.stringify({
        projectId: location.projectId,
        volumeId: location.volumeId,
        chapterId: location.chapterId,
        generation: expected.objectGeneration,
        revision: expected.revision,
        sha256: expected.contentSha256,
        baseContent: baseContent,
        allowEmptyOverwrite: true,
        proofSnapshotRevision: proofSnapshotRevision,
        proofBatchJson: proofBatchJson,
        clear: true
      })
      const jsonStr: string = await this.core.getNativeModule().nativeClearChapterVersioned(payload)
      return this.core.decodeEnvelope<ChapterSaveReceipt>(jsonStr, decodeChapterSaveReceipt)
    } catch (e) { return nativeError<ChapterSaveReceipt>(e) }
  }

  async clearChapter(chapterId: string): Promise<ResultEnvelope<ChapterSaveReceipt>> {
    const loc = await this.core.resolveChapterLocation(chapterId)
    if (!loc) {
      return { success: false, errorCode: 'CHAPTER_NOT_FOUND', userMessage: `Chapter ${chapterId} not found`}
    }
    try {
      const jsonStr: string = this.core.getNativeModule().nativeClearChapter(loc.projectId, loc.volumeId, chapterId)
      return this.core.decodeEnvelope<ChapterSaveReceipt>(jsonStr, decodeChapterSaveReceipt)
    } catch (e) { return nativeError<ChapterSaveReceipt>(e) }
  }

  async createChapter(volumeId: string, name: string): Promise<ResultEnvelope<ChapterMeta>> {
    const projectId = await this.core.resolveVolumeProjectId(volumeId)
    if (!projectId) {
      return { success: false, errorCode: 'VOLUME_NOT_FOUND', userMessage: `Volume ${volumeId} not found in any project`}
    }
    try {
      const jsonStr: string = this.core.getNativeModule().nativeCreateChapter(projectId, volumeId, name)
      return this.core.decodeEnvelope<ChapterMeta>(jsonStr, decodeChapterMeta)
    } catch (e) { return nativeError<ChapterMeta>(e) }
  }

  async renameChapter(chapterId: string, newName: string): Promise<ResultEnvelope<boolean>> {
    const loc = await this.core.resolveChapterLocation(chapterId)
    if (!loc) {
      return { success: false, errorCode: 'CHAPTER_NOT_FOUND', userMessage: `Chapter ${chapterId} not found`}
    }
    try {
      const jsonStr: string = this.core.getNativeModule().nativeRenameChapter(loc.projectId, loc.volumeId, chapterId, newName)
      return this.core.parseEnvelope<boolean>(jsonStr)
    } catch (e) { return nativeError<boolean>(e) }
  }

  async deleteChapter(chapterId: string): Promise<ResultEnvelope<boolean>> {
    const loc = await this.core.resolveChapterLocation(chapterId)
    if (!loc) {
      return { success: false, errorCode: 'CHAPTER_NOT_FOUND', userMessage: `Chapter ${chapterId} not found`}
    }
    try {
      const jsonStr: string = this.core.getNativeModule().nativeDeleteChapter(loc.projectId, loc.volumeId, chapterId)
      return this.core.parseEnvelope<boolean>(jsonStr)
    } catch (e) { return nativeError<boolean>(e) }
  }

  async reorderChapters(volumeId: string, orderedChapterIds: string[]): Promise<ResultEnvelope<boolean>> {
    const projectId = await this.core.resolveVolumeProjectId(volumeId)
    if (!projectId) {
      return { success: false, errorCode: 'VOLUME_NOT_FOUND', userMessage: `Volume ${volumeId} not found in any project`}
    }
    try {
      const jsonStr: string = this.core.getNativeModule().nativeReorderChapters(projectId, volumeId, JSON.stringify(orderedChapterIds))
      return this.core.parseEnvelope<boolean>(jsonStr)
    } catch (e) { return nativeError<boolean>(e) }
  }
}
