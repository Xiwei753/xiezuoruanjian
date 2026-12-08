// NativeDiagnosticsBridge — 诊断 NAPI 桥接层。
//
// 封装诊断 NAPI handler：
//   nativeFlushDiagnostics()                    → int32
//   nativeRecordDiagnosticEvent(payloadJson)    → int32
//   nativeGetHilogSnapshot()                    → string
//   nativeGetHilogCaptureStats()                → string
//
// 诊断写入与 flush 返回 int32 状态码；应用归档由诊断 Worker 处理。
//
// 脱敏由 Rust 层 redact 模块统一处理，ArkTS 层不做脱敏。

import { NativeCoreModule } from './NativeCoreModule'

export class NativeDiagnosticsBridge {
  private core: NativeCoreModule

  constructor(core: NativeCoreModule) {
    this.core = core
  }

  // flush 日志落盘。
  // 返回 0 表示成功，-1 表示 flush 失败。
  flushDiagnostics(): number {
    return this.core.getNativeModule().nativeFlushDiagnostics() as number
  }

  // 上报一条结构化诊断事件（JSON 字符串）。
  // payloadJson 形如 {"level":"Info","origin":"App","event":"...","target":"...",
  //                   "message":"...","fields":[{"key":"...","value":"..."}]}，
  // message 可缺省；level/origin 使用 Rust enum 变体名。
  // 返回 0 成功；-1/-2/-3 表示空指针/UTF-8/JSON 解析失败，-4 表示 Core 记录失败。
  // 脱敏与落盘统一由 writer_diagnostics 处理，ArkTS 层不写第二套日志。
  recordDiagnosticEvent(payloadJson: string): number {
    return this.core.getNativeModule().nativeRecordDiagnosticEvent(payloadJson) as number
  }

  // 获取 HiLog 系统日志快照。
  // 返回当前环形缓冲中的 HiLog 内容字符串；如果 callback 未注册或无日志，返回空字符串。
  getHilogSnapshot(): string {
    return this.core.getNativeModule().nativeGetHilogSnapshot() as string
  }

  // 获取 HiLog 采集统计 JSON（registered/capturedRecords/overwrittenRecords/
  // truncatedRecords/capturedStartMs/capturedEndMs）。
  // 用于解释 hilog.txt 为空的原因。
  getHilogCaptureStats(): string {
    return this.core.getNativeModule().nativeGetHilogCaptureStats() as string
  }
}
