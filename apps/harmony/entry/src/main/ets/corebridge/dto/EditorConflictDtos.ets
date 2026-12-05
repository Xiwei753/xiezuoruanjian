// 编辑会话冲突材料线路 DTO
//
// Issue #1077：本文件的线路类型由 core/writer_core 的 Rust serde DTO 通过
// tools/bridge_codegen 生成（Schemars 序列化契约）。新增/修改字段只改 Rust DTO，
// 然后运行：
//   cargo run --manifest-path tools/bridge_codegen/Cargo.toml -- --repo .
// 生成块之外只保留平台本地语义（UI 输入类型、错误码、Map 适配等）。
//
// 平台 UI 的冲突材料入参不含 projectId/volumeId：桥接层用 chapterId 解析位置后
// 再补成 Core 的 EditorConflictMaterialWireRequest。

// <wire-generated>
// 本块由 tools/bridge_codegen 从 Rust serde DTO 的 Schemars 序列化契约生成。
// 不要手改字段：新增/修改字段只改 core/writer_core 的 Rust DTO，然后运行
//   cargo run --manifest-path tools/bridge_codegen/Cargo.toml -- --repo .
import { ChapterVersion } from './ProjectDtos'


export interface EditorConflictMaterialReceipt {
  conflictDir: string
  coreContentSha256: string
  nativeContentSha256: string
  transactionId: string
}


export interface EditorConflictMaterialWireRequest {
  baseContent?: string | null
  baseRevision?: number | null
  changeSequence?: number | null
  chapterId: string
  coreContent: string
  coreRevision?: number | null
  coreSessionId?: number | null
  coreVersion?: ChapterVersion | null
  detail?: string | null
  localSessionId?: number | null
  localVersion?: ChapterVersion | null
  nativeContent: string
  projectId: string
  volumeId: string
}

// </wire-generated>



// ─── 平台 UI 入参（不是 Core 线路类型） ───
//
// projectId/volumeId 由 NativeChapterBridge 从 chapterId 解析后补齐。
export interface EditorConflictMaterialRequest {
  chapterId: string
  /** null = 无基线（Core 不写 base.md）；'' = 合法空基线。 */
  baseContent: string | null
  coreContent: string
  nativeContent: string
  coreVersion: ChapterVersion | null
  localVersion: ChapterVersion | null
  coreSessionId: number | null
  localSessionId: number | null
  coreRevision: number | null
  baseRevision: number | null
  changeSequence: number | null
  detail: string
}
