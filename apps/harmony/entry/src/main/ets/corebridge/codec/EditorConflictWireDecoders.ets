// ─── EditorConflict Wire Decoders ───
// Issue #1077：本文件的 decoder 由 tools/bridge_codegen 从 Rust serde DTO 的
// Schemars 序列化契约生成；块外只保留 Core 契约无法表达的兼容逻辑。
// 不要手改生成块；改 Rust DTO 后运行：
//   cargo run --manifest-path tools/bridge_codegen/Cargo.toml -- --repo .

// <wire-generated>
// 本块由 tools/bridge_codegen 从 Rust serde DTO 的 Schemars 序列化契约生成。
// 不要手改 decoder：新增/修改字段只改 core/writer_core 的 Rust DTO，然后运行
//   cargo run --manifest-path tools/bridge_codegen/Cargo.toml -- --repo .
import { DecodeResult, ok, err, reqStr, optStr, reqNum, optNum, reqBool, optBool, nullStr, nullNum, nullObj, reqObj, optObj, reqArray, optArray, nullArray, reqStrArray, optStrArray, nullStrArray, reqNumArray, optNumArray, nullNumArray, decodeNumberTuple } from './WireDecodeSupport'
import { EditorConflictMaterialReceipt } from '../dto/EditorConflictDtos'

export function decodeEditorConflictMaterialReceipt(data: Object): DecodeResult<EditorConflictMaterialReceipt> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<EditorConflictMaterialReceipt>('EditorConflictMaterialReceipt: expected object')
  }
  const conflictDirR = reqStr(data, 'conflictDir')
  if (!conflictDirR.ok || conflictDirR.value === undefined) { return err<EditorConflictMaterialReceipt>(`EditorConflictMaterialReceipt.conflictDir: ${conflictDirR.error ?? 'missing or wrong type'}`) }
  const conflictDir: string = conflictDirR.value
  const coreContentSha256R = reqStr(data, 'coreContentSha256')
  if (!coreContentSha256R.ok || coreContentSha256R.value === undefined) { return err<EditorConflictMaterialReceipt>(`EditorConflictMaterialReceipt.coreContentSha256: ${coreContentSha256R.error ?? 'missing or wrong type'}`) }
  const coreContentSha256: string = coreContentSha256R.value
  const nativeContentSha256R = reqStr(data, 'nativeContentSha256')
  if (!nativeContentSha256R.ok || nativeContentSha256R.value === undefined) { return err<EditorConflictMaterialReceipt>(`EditorConflictMaterialReceipt.nativeContentSha256: ${nativeContentSha256R.error ?? 'missing or wrong type'}`) }
  const nativeContentSha256: string = nativeContentSha256R.value
  const transactionIdR = reqStr(data, 'transactionId')
  if (!transactionIdR.ok || transactionIdR.value === undefined) { return err<EditorConflictMaterialReceipt>(`EditorConflictMaterialReceipt.transactionId: ${transactionIdR.error ?? 'missing or wrong type'}`) }
  const transactionId: string = transactionIdR.value
  const value: EditorConflictMaterialReceipt = { conflictDir: conflictDir, coreContentSha256: coreContentSha256, nativeContentSha256: nativeContentSha256, transactionId: transactionId }
  return ok<EditorConflictMaterialReceipt>(value)
}

// </wire-generated>
