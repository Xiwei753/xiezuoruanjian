import nativeModule from 'libwriter_core.so'
import { ResultEnvelope, ChangedEntity } from '../dto/ResultEnvelope'
import { DecodeResult } from '../codec/CoreWireDecoders'
import { NativeCoreExports } from './NativeCoreExports.generated'

// Core `core/writer_core/src/api/envelope.rs` 的 ResultEnvelope 实际发出的 JSON 字段。
// Core 使用 camelCase 序列化，包含 messageKey/messageArgs/rawError/warnings/changedPaths/changedEntities。
interface NativeJsonEnvelope {
  success: boolean
  data?: Object
  errorCode?: string
  userMessage?: string
  messageKey?: string
  messageArgs?: Record<string, string>
  rawError?: string
  diagnosticOperationId?: string
  failureStage?: string
  failureCategory?: string
  warnings?: string[]
  changedPaths?: string[]
  changedEntities?: Object[]
}

interface ChapterLocationResult {
  projectId: string
  volumeId: string
}

// Issue #1073：resolveChapterLocation 不再把失败原因吞成 null。
// 保留最后一次解析失败的真实原因（errorCode/messageKey/rawError），
// 供 NativeChapterBridge 区分「位置解析失败」和「章节确实不存在」。
export interface ChapterLocationFailure {
  errorCode: string
  messageKey: string
  rawError: string
}

interface VolumeLocationResult {
  projectId: string
  volumeId: string
}

/**
 * Native Core 公共模块。
 *
 * 提供 getNativeModule、parseRawEnvelope、notImplemented 等公共能力，
 * 供各分域 bridge 复用。
 *
 * Issue #753：envelope 解析只负责搬运，不做 `obj.data as T` 强转。
 * `parseRawEnvelope` 返回的 `data` 是原始未解码 JSON 对象（`Object | undefined`），
 * 各领域 Bridge 调用 `parseRawEnvelope` 后用 CoreWireDecoders 的 decoder 转成强类型。
 * 字段缺失/类型错误时 Bridge 层返回 `SCHEMA_MISMATCH`，不让 undefined 流到 UI。
 */
export class NativeCoreModule {
  private nativeModuleAvailable: boolean = true
  private firstLoadFailureStage: string = ''
  private firstLoadFailureCause: string = ''
  // Issue #1073：最近一次 resolveChapterLocation 的失败原因；成功后清空，未失败时为 null。
  private lastChapterLocationFailure: ChapterLocationFailure | null = null

  getNativeModule(): NativeCoreExports {
    if (!this.nativeModuleAvailable) {
      const detail = this.firstLoadFailureStage.length > 0
        ? `${this.firstLoadFailureStage}: ${this.firstLoadFailureCause}`
        : 'previously failed to load'
      throw new Error(`Native module is not available (${detail})`)
    }
    if (nativeModule === null || nativeModule === undefined) {
      this.markNativeUnavailable('import', 'nativeModule is null or undefined')
      throw new Error(`Native module is not available (import: nativeModule is null or undefined)`)
    }
    return nativeModule as NativeCoreExports
  }

  /**
   * 解析 envelope JSON 字符串，返回原始未解码的 `data`。
   *
   * `data` 类型是 `Object | undefined`（原始 JSON 对象/标量），不做任何 `as T` 强转。
   * 各领域 Bridge 拿到 `ResultEnvelope<Object>` 后，用 CoreWireDecoders 的 decoder
   * 把 `data` 转成强类型对象；decoder 失败时 Bridge 构造 `SCHEMA_MISMATCH` 错误。
   *
   * 这是 Issue #753 收口的核心入口：envelope 只搬运，不解码业务 DTO。
   */
  parseRawEnvelope(jsonStr: string): ResultEnvelope<Object> {
    try {
      const obj: NativeJsonEnvelope = JSON.parse(jsonStr) as NativeJsonEnvelope
      const result: ResultEnvelope<Object> = {
        success: obj.success,
        data: obj.data,
        errorCode: obj.errorCode as string | undefined,
        userMessage: obj.userMessage,
        messageKey: obj.messageKey,
        messageArgs: obj.messageArgs ? new Map(Object.entries(obj.messageArgs)) : undefined,
        rawError: obj.rawError,
        diagnosticOperationId: obj.diagnosticOperationId,
        failureStage: obj.failureStage,
        failureCategory: obj.failureCategory,
        warnings: obj.warnings,
        changedPaths: obj.changedPaths,
        changedEntities: obj.changedEntities?.map((e: Object): ChangedEntity => {
          const entity = e as Record<string, Object>
          const changed: ChangedEntity = {
            entityType: entity['entityType'] as string,
            entityId: entity['entityId'] as string | undefined
          }
          return changed
        })
      }
      return result
    } catch (e) {
      const errResult: ResultEnvelope<Object> = {
        success: false,
        errorCode: 'PARSE_ERROR',
        userMessage: `JSON parse error: ${e}`
      }
      return errResult
    }
  }

  /**
   * 解析 envelope 并把 `data` 当作简单标量（boolean/string/number）或简单内部结构返回。
   *
   * 仅用于 Core 返回标量 data 的场景（save/delete 返回 boolean、getLastError 返回 string 等）。
   * 复杂 DTO（LocalSettings、Project、ChapterContent 等）不得用此方法，
   * 必须用 `parseRawEnvelope` + CoreWireDecoders decoder，否则字段不匹配时
   * `as T` 不会报错但实际字段是 undefined，流到 UI 后访问 undefined 属性会闪退。
   *
   * @deprecated 复杂 DTO 请用 parseRawEnvelope + decoder。仅保留用于标量 data。
   */
  parseEnvelope<T>(jsonStr: string): ResultEnvelope<T> {
    const raw: ResultEnvelope<Object> = this.parseRawEnvelope(jsonStr)
    const result: ResultEnvelope<T> = {
      success: raw.success,
      data: raw.data as T | undefined,
      errorCode: raw.errorCode,
      userMessage: raw.userMessage,
      messageKey: raw.messageKey,
      messageArgs: raw.messageArgs,
      rawError: raw.rawError,
      diagnosticOperationId: raw.diagnosticOperationId,
      failureStage: raw.failureStage,
      failureCategory: raw.failureCategory,
      warnings: raw.warnings,
      changedPaths: raw.changedPaths,
      changedEntities: raw.changedEntities
    }
    return result
  }

  /**
   * 构造 `SCHEMA_MISMATCH` 错误 envelope。
   *
   * 各 Bridge 在 decoder 返回错误时调用此方法，把 decoder 的描述信息包进 rawError，
   * 阻止不一致数据流到 UI。
   */
  schemaMismatch<T>(message: string): ResultEnvelope<T> {
    const result: ResultEnvelope<T> = {
      success: false,
      errorCode: 'SCHEMA_MISMATCH',
      userMessage: `SCHEMA_MISMATCH: ${message}`,
      rawError: message
    }
    return result
  }

  /**
   * 解析 envelope 并用 decoder 把原始 data 转成强类型 T。
   *
   * 流程：parseRawEnvelope → 若 envelope 失败则透传错误 → 若 data 为空则 SCHEMA_MISMATCH →
   * decoder(data) → 若 decoder 失败则 SCHEMA_MISMATCH → 返回强类型 data。
   *
   * 各领域 Bridge 用此方法一行完成"解析 + 解码 + 错误拦截"。
   */
  decodeEnvelope<T>(jsonStr: string, decoder: (data: Object) => DecodeResult<T>): ResultEnvelope<T> {
    const raw: ResultEnvelope<Object> = this.parseRawEnvelope(jsonStr)
    if (!raw.success) {
      const errResult: ResultEnvelope<T> = {
        success: false,
        errorCode: raw.errorCode,
        userMessage: raw.userMessage,
        messageKey: raw.messageKey,
        messageArgs: raw.messageArgs,
        rawError: raw.rawError,
        diagnosticOperationId: raw.diagnosticOperationId,
        failureStage: raw.failureStage,
        failureCategory: raw.failureCategory,
        warnings: raw.warnings,
        changedPaths: raw.changedPaths,
        changedEntities: raw.changedEntities
      }
      return errResult
    }
    if (raw.data === undefined || raw.data === null) {
      return this.schemaMismatch<T>('data is null or undefined')
    }
    const decoded: DecodeResult<T> = decoder(raw.data)
    if (!decoded.ok || decoded.value === undefined) {
      return this.schemaMismatch<T>(decoded.error ?? 'decode failed')
    }
    const result: ResultEnvelope<T> = {
      success: true,
      data: decoded.value,
      diagnosticOperationId: raw.diagnosticOperationId,
      failureStage: raw.failureStage,
      failureCategory: raw.failureCategory
    }
    return result
  }

  notImplemented<T>(): ResultEnvelope<T> {
    const result: ResultEnvelope<T> = {
      success: false,
      errorCode: 'NOT_IMPLEMENTED',
      userMessage: 'Native bridge not implemented yet'
    }
    return result
  }

  async resolveChapterLocation(chapterId: string): Promise<ChapterLocationResult | null> {
    this.lastChapterLocationFailure = null
    try {
      const jsonStr: string = this.getNativeModule().nativeResolveChapterLocation(chapterId)
      const raw = this.parseRawEnvelope(jsonStr)
      if (!raw.success) {
        // Core 明确返回失败：保留真实 errorCode/messageKey/rawError，不吞成 null。
        const failure: ChapterLocationFailure = {
          errorCode: raw.errorCode ?? '',
          messageKey: raw.messageKey ?? '',
          rawError: raw.rawError ?? ''
        }
        this.lastChapterLocationFailure = failure
        return null
      }
      if (raw.data === undefined || raw.data === null) {
        const missingData: ChapterLocationFailure = {
          errorCode: 'SCHEMA_MISMATCH',
          messageKey: '',
          rawError: 'resolveChapterLocation: data is null or undefined'
        }
        this.lastChapterLocationFailure = missingData
        return null
      }
      const data = raw.data as Record<string, Object>
      const projectId: Object | undefined = data['projectId']
      const volumeId: Object | undefined = data['volumeId']
      if (typeof projectId === 'string' && typeof volumeId === 'string') {
        const loc: ChapterLocationResult = {
          projectId: projectId,
          volumeId: volumeId
        }
        return loc
      }
      // envelope 成功但缺 projectId/volumeId：契约不符，同样不能当成"章节不存在"。
      const mismatch: ChapterLocationFailure = {
        errorCode: 'SCHEMA_MISMATCH',
        messageKey: '',
        rawError: 'resolveChapterLocation: projectId/volumeId missing in data'
      }
      this.lastChapterLocationFailure = mismatch
      return null
    } catch (e) {
      const failure: ChapterLocationFailure = {
        errorCode: 'NATIVE_ERROR',
        messageKey: '',
        rawError: e instanceof Error ? `${e.name}: ${e.message}` : String(e)
      }
      this.lastChapterLocationFailure = failure
      return null
    }
  }

  /** Issue #1073：最近一次 resolveChapterLocation 失败的真实原因；null 表示没有失败记录。 */
  getLastChapterLocationFailure(): ChapterLocationFailure | null {
    return this.lastChapterLocationFailure
  }

  async resolveVolumeProjectId(volumeId: string): Promise<string | null> {
    try {
      const jsonStr: string = this.getNativeModule().nativeResolveVolumeLocation(volumeId)
      const raw = this.parseRawEnvelope(jsonStr)
      if (raw.success && raw.data !== undefined && raw.data !== null) {
        const data = raw.data as Record<string, Object>
        const projectId: Object | undefined = data['projectId']
        if (typeof projectId === 'string') {
          return projectId
        }
      }
      return null
    } catch (e) {
      return null
    }
  }

  markNativeUnavailable(stage: string = '', cause: string = ''): void {
    if (this.nativeModuleAvailable) {
      this.nativeModuleAvailable = false
      this.firstLoadFailureStage = stage
      this.firstLoadFailureCause = cause
    }
  }

  getFirstLoadFailureDetail(): string {
    if (this.firstLoadFailureStage.length > 0) {
      return `${this.firstLoadFailureStage}: ${this.firstLoadFailureCause}`
    }
    return ''
  }

  isNativeModuleAvailable(): boolean {
    return this.nativeModuleAvailable
  }
}
