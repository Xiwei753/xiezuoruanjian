//! Issue #819 评论 5956495850 第 1 节：正文修改主链统一入口。
//!
//! 把正文修改主链从 `editing.rs` / `transaction.rs` 抽出来。所有普通输入、删除、
//! IME commit/replace 都收口到 [`SujianEditorItem::apply_edit_with_visuals`] 这一个入口。
//!
//! 顺序固定：
//! 1. `ensure_current_canonical_before_edit`
//! 2. 调 Core edit command（由 [`EditOp`] 描述）
//! 3. 记录 `editor.edit.applied`
//! 4. 动画真实开启时调视觉流水线
//! 5. 明确返回 `Created` / `Skipped(reason)` / `AnimationDisabled`
//! 6. 发 content/cursor/selection changed（由调用方决定）
//!
//! Issue #978：普通按键不再保存整章 old/new `EditorSnapshot`。Core edit 结果本身
//! 携带 revision / display_patches / selection，视觉流水线直接消费这些事实。
//!
//! 硬约束：Core Applied + 文字动画请求时不允许返回裸 `None`——
//! 必须有明确的 `Created` 或 `Skipped`。

use super::*;

/// Issue #701 评论 5699573227 第三阶段: 统一编辑操作描述。
///
/// `apply_edit_with_visuals` 内部根据此枚举执行一次 pipeline edit command。
/// 所有普通输入、删除、IME commit/replace 都收口到这同一个入口，
/// 不再各自直接调 `pipeline.insert_text` / `pipeline.replace_range` /
/// `pipeline.delete_range`。
///
/// `pipeline_cause` 是传给 Core pipeline 的事务分类（用于 undo/redo 栈语义），
/// 与 `apply_edit_with_visuals` 的 `visual_cause`（用于视觉事务分类）分离。
/// 多数场景两者相同，但 `clipboard_paste` 走 `insert_text_with_cause` 时
/// `pipeline_cause` 仍是 `Typing`/`TypingCommit`，`visual_cause` 是 `Paste`。
pub(crate) enum EditOp {
    Insert {
        cursor: usize,
        text: String,
        pipeline_cause: EditorTransactionCause,
    },
    Replace {
        start: usize,
        end: usize,
        text: String,
        pipeline_cause: EditorTransactionCause,
    },
    ReplaceAll {
        query: String,
        replacement: String,
    },
    Delete {
        start: usize,
        end: usize,
        pipeline_cause: EditorTransactionCause,
    },
    /// Issue #701 评论 5702675971: IME commit 的 Qt 两步语义。
    ///
    /// 调用一次 Core `ImeCommit` 原子命令（三段语义），在 Core 内部顺序执行两步
    /// 正文修改，只产生一个 Core revision 推进和一个 UndoEntry：
    /// 1. 第一步：删 selection（在 committed text 上），
    ///    `selection_byte_range` 为 `None` 或零长度时跳过（传 (0, 0)）；
    /// 2. 第二步：在删 selection 后的文本（base_text）上做 replacement/insert，
    ///    `replacement_byte_range` 是 base_text 坐标。
    ImeCommit {
        selection_byte_range: Option<(usize, usize)>,
        replacement_byte_range: (usize, usize),
        inserted_text: String,
        pipeline_cause: EditorTransactionCause,
    },
}

/// Issue #701 评论 5699573227 第三阶段: IME composition commit 参数。
///
/// 仅在 `apply_edit_with_visuals` 处理 composition commit/replace 时提供。
/// 普通输入/删除传 `None`，走 `record_transaction` 路径。
/// 带 `Some` 时走 `record_composition_commit_transaction` 路径，处理 preedit
/// 区间收进、candidate 揭示、committed replace range、pending preedit cursor rect
/// 作为 old caret 起点等 composition 专属语义。
///
/// Composition 与普通编辑最终都走同一个局部动画入口；preedit 自身不进入正文过渡。
pub(crate) struct CompositionCommitParams {
    pub preedit_byte_start: usize,
    pub preedit_byte_end: usize,
    pub saved_virtual_text: String,
    pub candidate_byte_start: usize,
    pub candidate_byte_end: usize,
    pub cancel_reason: &'static str,
    pub summary_tag: &'static str,
}

/// Issue #819 评论 5956495850 第 1 节：视觉事务跳过的具体原因。
///
/// `apply_edit_with_visuals` 在 Core edit 已应用但视觉事务未创建时，
/// 必须返回明确的跳过原因，不再让调用方拿裸 `None`。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum EditVisualSkipReason {
    /// 滚动期间抑制动画（`animations_requested && is_scrolling`）。
    ScrollingSuppressed,
    /// 加载期间抑制动画（`animations_requested && is_loading`）。
    LoadingSuppressed,
    /// 套用格式期间抑制动画（`animations_requested && is_applying_format`）。
    FormatApplyingSuppressed,
    /// builder 跳过了事务创建（空事务 / 无可视单元）。
    BuilderEmptyTransaction,
    /// composition commit 路径的 old/new snapshot 构造失败或不可用。
    CompositionCommitSnapshotUnavailable,
}

/// Issue #819 评论 5956495850 第 1 节：视觉事务的明确结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum EditVisualOutcome {
    /// 正文由唯一的局部动画计划（`text_motion`）创建了视觉过渡。
    ///
    /// 新模型没有 prepared transaction 队列，所以不再携带事务 key。
    Created,
    /// Core edit 已应用但视觉事务未创建，附带具体跳过原因。
    Skipped(EditVisualSkipReason),
    /// 动画未请求（三个开关全关），Core edit 已应用但无视觉事务。
    AnimationDisabled,
}

/// Issue #819 评论 5956495850 第 1 节：`apply_edit_with_visuals` 的完整返回值。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct EditApplyOutcome {
    /// Core edit 是否已应用。`false` 表示 pipeline edit 未应用（如空删除范围）。
    pub applied: bool,
    /// 视觉事务结果。`applied == false` 时为 `AnimationDisabled`（无编辑无动画）。
    pub visual: EditVisualOutcome,
}

impl SujianEditorItem {
    /// Issue #843: 发编辑事实 signal。纯 cursor/selection 移动（content_delta 全 0）不发。
    ///
    /// `apply_edit_with_visuals` 用 visual_cause（当前真实输入语义）调用；
    /// `undo` / `redo` 用 `result.cause`（Undo/Redo）调用，使撤销/重做也上报统计事实。
    pub(crate) fn emit_editor_change_fact(
        &self,
        cause: writer_core::editor::EditorTransactionCause,
        result: &writer_core::editor::EditorEditResult,
    ) {
        if result.content_delta.inserted_chars > 0 || result.content_delta.deleted_chars > 0 {
            let patch_ranges: Vec<[usize; 4]> = result
                .display_patches
                .iter()
                .map(|patch| {
                    [
                        patch.replace_byte_range.start().value(),
                        patch.replace_byte_range.end().value(),
                        patch.inserted_byte_range.start().value(),
                        patch.inserted_byte_range.end().value(),
                    ]
                })
                .collect();
            // Issue #1075：`EditorEditResult.changes` 是 Core 持久化内部枚举，
            // serde tag 是小写 `insert`/`delete`；QML/后端接收的是
            // `EditorChangeDto`（`Insert`/`Delete`）。这里先按 Core 已有
            // `From<EditorChange> for EditorChangeDto` 转成 DTO，再发送 DTO 的 JSON，
            // 不再把内部枚举直接序列化后让接收端猜契约。
            let changes: Vec<writer_core::api::EditorChangeDto> =
                result.changes.iter().cloned().map(Into::into).collect();
            let changes_json = match serde_json::to_string(&changes) {
                Ok(json) => json,
                Err(error) => {
                    // DTO 只含枚举/整数/String，正常不会失败；失败时不能退化成
                    // `[]`（会被接收端当成“没有逐字变更”而静默丢证明），
                    // 发空串让后端明确拒绝并留诊断。
                    writer_diagnostics::record_event(writer_diagnostics::DiagnosticEvent {
                        timestamp_ms: chrono::Utc::now().timestamp_millis(),
                        sequence: 0,
                        session_id: String::new(),
                        level: writer_diagnostics::DiagnosticLevel::Error,
                        origin: writer_diagnostics::DiagnosticOrigin::App,
                        event: "editor.change_fact_encode_failed".to_string(),
                        target: "editor.edit".to_string(),
                        message: Some(error.to_string()),
                        fields: {
                            let mut f = std::collections::BTreeMap::new();
                            f.insert(
                                "changes_count".to_string(),
                                serde_json::json!(changes.len()),
                            );
                            f.insert(
                                "cause".to_string(),
                                serde_json::json!(format!("{:?}", cause)),
                            );
                            f
                        },
                    });
                    String::new()
                }
            };
            self.editor_change_applied(
                QString::from(format!("{:?}", cause)),
                result.content_delta.inserted_chars,
                result.content_delta.deleted_chars,
                result.base_revision.value(),
                result.new_revision.value(),
                QString::from(
                    serde_json::to_string(&patch_ranges).unwrap_or_else(|_| "[]".to_string()),
                ),
                QString::from(changes_json),
                result.old_selection.anchor.index.value() as u64,
                result.old_selection.head.index.value() as u64,
                result.new_selection.anchor.index.value() as u64,
                result.new_selection.head.index.value() as u64,
                QString::from(result.before_text_sha256.clone()),
                QString::from(result.after_text_sha256.clone()),
            );
        }
    }

    /// Issue #819 评论 5956495850 第 1 节：正文修改主链唯一入口。
    ///
    /// `insert_text_with_cause` / `delete_backward` / `delete_forward` /
    /// `ime_replace_and_insert` / `delete_selection` 全部收口到这一个 helper。
    /// 固定顺序：
    /// 1. `ensure_current_canonical_before_edit`；
    /// 2. 调一次 pipeline edit command（由 `op` 描述）；
    /// 3. 记录 `editor.edit.applied`；
    /// 4. 文字动画真实开启时调视觉流水线；
    /// 5. 明确返回 `Created` / `Skipped(reason)` / `AnimationDisabled`。
    ///
    /// - `composition` 不带 composition commit 参数（`None`）时走
    ///   `record_transaction`，由 `text_motion` 内部排版 old/new 并建立局部动画计划。
    /// - 带 `Some` 时走 `record_composition_commit_transaction`，
    ///   处理 preedit 区间收进、candidate 提示、committed replace range 等
    ///   composition 专属语义。
    ///
    /// 硬约束：Core Applied + 文字动画请求时不允许返回裸 `None`——
    /// 必须有明确的 `Created` 或 `Skipped`。
    pub(crate) fn apply_edit_with_visuals(
        &mut self,
        op: EditOp,
        visual_cause: EditorTransactionCause,
        composition: Option<CompositionCommitParams>,
    ) -> EditApplyOutcome {
        // Issue #1032：记录 Core edit 与首帧提交各段耗时，定位剩余 GUI 阻塞点。
        let edit_started = std::time::Instant::now();
        // 1. 在 Core edit command 之前保证 old/current canonical 已建立且属于当前 text revision。
        self.ensure_current_canonical_before_edit();
        let canonical_ready_elapsed = edit_started.elapsed();

        // 2. 调 Core edit command
        // Issue #819 评论 5967250411 问题 3：pipeline edit 方法现在返回 PipelineEditOutcome，
        // 保留 Core EditorEditOutcome 的完整分类。只有 Applied / AppliedWithAdjustedSelection
        // 才算真正应用了编辑，NoChange/StaleRevision/InvalidOffset/InvalidRange 都是 NotApplied。
        // 不再用 `is_some()` 判 Applied——那会把 NoChange/StaleRevision 误判成 Applied。

        // 先从 &op 提取诊断标签（op 后面会被 match 消费）。
        // Issue #819 评论 5968240881 问题 3：不再从 &op 提取 inserted_range/deleted_range，
        // 改成从 EditorEditResult.display_patches 提取（见下方 Applied 路径）。
        let op_kind_label = match &op {
            EditOp::Insert { .. } => "Insert",
            EditOp::Replace { .. } => "Replace",
            EditOp::ReplaceAll { .. } => "ReplaceAll",
            EditOp::Delete { .. } => "Delete",
            EditOp::ImeCommit { .. } => "ImeCommit",
        };

        let edit_outcome: super::pipeline::PipelineEditOutcome = match op {
            EditOp::Insert {
                cursor,
                text,
                pipeline_cause,
            } => self.pipeline.insert_text(cursor, &text, pipeline_cause),
            EditOp::Replace {
                start,
                end,
                text,
                pipeline_cause,
            } => self
                .pipeline
                .replace_range(start, end, &text, pipeline_cause),
            EditOp::ReplaceAll { query, replacement } => {
                self.pipeline.replace_all(query, replacement)
            }
            EditOp::Delete {
                start,
                end,
                pipeline_cause,
            } => self.pipeline.delete_range(start, end, pipeline_cause),
            EditOp::ImeCommit {
                selection_byte_range,
                replacement_byte_range,
                inserted_text,
                pipeline_cause,
            } => {
                let (sel_start, sel_end) = selection_byte_range.unwrap_or((0, 0));
                let (rep_start, rep_end) = replacement_byte_range;
                self.pipeline.ime_commit(
                    sel_start,
                    sel_end,
                    rep_start,
                    rep_end,
                    &inserted_text,
                    pipeline_cause,
                )
            }
        };

        // Issue #819 评论 5967250411 问题 3：只有 PipelineEditOutcome::Applied 才进视觉流水线。
        // NotApplied 时不进视觉流水线，返回 applied: false。
        let (applied, edit_result): (bool, Option<&writer_core::editor::EditorEditResult>) =
            match &edit_outcome {
                super::pipeline::PipelineEditOutcome::Applied(result) => (true, Some(result)),
                super::pipeline::PipelineEditOutcome::NotApplied { kind, result } => {
                    // Issue #819 评论 5968240881 问题 3：NotApplied 单独记 editor.edit.not_applied 事件，
                    // 不再混进 editor.edit.applied。old_revision 用 Core base_revision 而非平台
                    // text_revision()——后者在 NotApplied 时没有推进，拿它当 old_revision 会和
                    // Core 的 base_revision 不一致。
                    let kind_label = match kind {
                        super::pipeline::PipelineEditOutcomeKind::NoChange => "NoChange",
                        super::pipeline::PipelineEditOutcomeKind::StaleRevision => "StaleRevision",
                        super::pipeline::PipelineEditOutcomeKind::InvalidOffset => "InvalidOffset",
                        super::pipeline::PipelineEditOutcomeKind::InvalidRange => "InvalidRange",
                    };
                    writer_diagnostics::record_event(writer_diagnostics::DiagnosticEvent {
                        timestamp_ms: chrono::Utc::now().timestamp_millis(),
                        sequence: 0,
                        session_id: String::new(),
                        level: writer_diagnostics::DiagnosticLevel::Info,
                        origin: writer_diagnostics::DiagnosticOrigin::App,
                        event: "editor.edit.not_applied".to_string(),
                        target: "editor.edit".to_string(),
                        message: None,
                        fields: {
                            let mut f = std::collections::BTreeMap::new();
                            f.insert(
                                "not_applied_kind".to_string(),
                                serde_json::json!(kind_label),
                            );
                            f.insert(
                                "operation_kind".to_string(),
                                serde_json::json!(op_kind_label),
                            );
                            f.insert(
                                "visual_cause".to_string(),
                                serde_json::json!(format!("{:?}", visual_cause)),
                            );
                            f.insert(
                                "base_revision".to_string(),
                                serde_json::json!(result.base_revision.value()),
                            );
                            f.insert(
                                "new_revision".to_string(),
                                serde_json::json!(result.new_revision.value()),
                            );
                            f
                        },
                    });
                    (false, None)
                }
            };
        if !applied {
            // Core edit 未应用（NoChange/StaleRevision/InvalidOffset/InvalidRange），无编辑无动画。
            return EditApplyOutcome {
                applied: false,
                visual: EditVisualOutcome::AnimationDisabled,
            };
        }
        let core_edit_elapsed = edit_started.elapsed();
        if self.current_is_loading || self.current_is_applying_format {
            self.handwriting.clear();
        } else if let Some(result) = &edit_result {
            self.handwriting.edit(visual_cause, result);
        }

        // Issue #978 新评论: 在发出 `editor_change_applied` 之前先把 pipeline 的
        // text_revision 推进到 Core 的 new_revision。QML 的同步 signal handler
        // 会立即读取 targetEditorItem.text_revision 判断校对事务连续性；若等到
        // record_transaction 才推进，这里必然读到旧 revision，退回整章快照。
        // 普通输入与 IME commit 都走这个唯一入口；undo/redo 自己在下文推进。
        self.pipeline.set_text_revision(
            edit_result
                .as_ref()
                .expect("edit_result is Some when applied is true")
                .new_revision
                .value(),
        );

        // 4. 记录 editor.edit.applied 诊断事件（Applied 路径）。
        // Issue #819 评论 5968240881 问题 3：诊断字段全部来自 Core EditorEditResult，
        // 不再从平台 EditOp 猜 inserted_range/deleted_range。
        // - old_revision 用 Core base_revision（编辑前的 revision），而非平台 text_revision()
        //   （后者在 Core edit 之后已经推进到 new_revision，拿它当 old_revision 是错的）。
        // - inserted_range / deleted_range 从 display_patches 提取：
        //   每个 DisplayPatch 的 replace_byte_range 是被替换（删除）的旧文本范围，
        //   inserted_byte_range 是新插入文本在 **final new 坐标**里的准确范围。
        //   Issue #826 评论 10 阻塞 4.5：不要再用
        //   replace_byte_range.start + inserted_text.len() 推算 inserted 位置，
        //   一笔 batch 里前一处变长后后一处已右移，推算会把中间正文算成 inserted。
        // - IME/Replace 多 patch 时记 ranges 数组，单 patch 时记单个 range。
        {
            let result = edit_result
                .as_ref()
                .expect("edit_result is Some when applied is true");
            // Issue #819 评论 5968931455 问题 3: 诊断字段全部来自 Core EditorEditResult，
            // 不再从平台 EditOp 猜 operation_kind/cause。
            // - operation_kind 用 Core 的 result.operation_kind（经 editor_operation_kind_label 转短名）。
            // - cause 用 Core 的 result.cause（Debug 格式）。
            // - 另加 visual_cause 字段记录平台视觉原因。
            let core_op_kind_label =
                super::transaction::editor_operation_kind_label(result.operation_kind);
            // Issue #819 评论 5968931455 问题 3（多 patch）: 诊断不伪造 final new range，
            // 直接记录 Core 已经明确给出的 patch 事实：old_replace_range + inserted_bytes。
            // deleted_ranges 仍用 old 坐标（正确）。
            let mut deleted_ranges: Vec<[usize; 2]> =
                Vec::with_capacity(result.display_patches.len());
            let mut display_patches: Vec<serde_json::Value> =
                Vec::with_capacity(result.display_patches.len());
            for patch in &result.display_patches {
                let del_start = patch.replace_byte_range.start().value();
                let del_end = patch.replace_byte_range.end().value();
                deleted_ranges.push([del_start, del_end]);
                display_patches.push(serde_json::json!({
                    "old_replace_range": [del_start, del_end],
                    "inserted_bytes": patch.inserted_text.len(),
                }));
            }
            writer_diagnostics::record_event(writer_diagnostics::DiagnosticEvent {
                timestamp_ms: chrono::Utc::now().timestamp_millis(),
                sequence: 0,
                session_id: String::new(),
                level: writer_diagnostics::DiagnosticLevel::Info,
                origin: writer_diagnostics::DiagnosticOrigin::App,
                event: "editor.edit.applied".to_string(),
                target: "editor.edit".to_string(),
                message: None,
                fields: {
                    let mut f = std::collections::BTreeMap::new();
                    f.insert("applied".to_string(), serde_json::json!(true));
                    f.insert(
                        "transaction_id".to_string(),
                        serde_json::json!(result.transaction_id),
                    );
                    // Issue #819 评论 5968931455 问题 3: operation_kind 来自 Core 真相。
                    f.insert(
                        "operation_kind".to_string(),
                        serde_json::json!(core_op_kind_label),
                    );
                    // Issue #819 评论 5968931455 问题 3: cause 来自 Core 真相，
                    // 另加 visual_cause 记录平台视觉原因。
                    f.insert(
                        "cause".to_string(),
                        serde_json::json!(format!("{:?}", result.cause)),
                    );
                    f.insert(
                        "visual_cause".to_string(),
                        serde_json::json!(format!("{:?}", visual_cause)),
                    );
                    f.insert(
                        "old_revision".to_string(),
                        serde_json::json!(result.base_revision.value()),
                    );
                    f.insert(
                        "new_revision".to_string(),
                        serde_json::json!(result.new_revision.value()),
                    );
                    // content_delta：Core 统计的字符增量（inserted/deleted chars）。
                    f.insert(
                        "inserted_chars".to_string(),
                        serde_json::json!(result.content_delta.inserted_chars),
                    );
                    f.insert(
                        "deleted_chars".to_string(),
                        serde_json::json!(result.content_delta.deleted_chars),
                    );
                    // 多 patch 时记数组，单 patch 时也记数组（统一格式，便于消费方解析）。
                    f.insert(
                        "deleted_ranges".to_string(),
                        serde_json::json!(deleted_ranges),
                    );
                    // Issue #819 评论 5968931455 问题 3: display_patches 记录 Core 给出的
                    // patch 事实（old_replace_range + inserted_bytes），不伪造 final new range。
                    f.insert(
                        "display_patches".to_string(),
                        serde_json::json!(display_patches),
                    );
                    f
                },
            });
        }
        editor_animation_debug_log(&format!(
            "apply_edit_with_visuals: core edit applied, visual_cause={:?}",
            visual_cause
        ));

        // 4. 文字动画是否真实生效（不受协调模式/独立开关表面值影响）。
        // Issue #978: 使用 effective_animation().text 而不是 animation_requested()；
        // 后者包含光标动画，仅光标动画时不应把普通编辑误报为文字动画跳过。
        let text_animation_requested = self.effective_animation().text;

        // 5. 调视觉流水线，构造明确的 visual outcome。
        // Issue #1032：先提交本笔 canonical 布局、光标目标与局部动画计划，再发
        // `editor_change_applied`。QML 的同线程槽函数会同步执行，只有先完成视觉
        // 事务才能保证正文跟手，不让标注/纠错映射抢在首帧之前占用 GUI 线程。
        let visual_started = std::time::Instant::now();
        let visual = if let Some(params) = composition {
            // composition commit 路径 — record_composition_commit_transaction
            // 内部自己处理动画开关和跳过事件，返回 VisualPrepareOutcome。
            // Issue #826: 直接透传 outcome，不再猜。
            let outcome = self.record_composition_commit_transaction(
                edit_result.expect("edit_result is Some when applied is true"),
                visual_cause,
                params.preedit_byte_start,
                params.preedit_byte_end,
                &params.saved_virtual_text,
                params.candidate_byte_start,
                params.candidate_byte_end,
                params.cancel_reason,
                params.summary_tag,
            );
            if !text_animation_requested {
                EditVisualOutcome::AnimationDisabled
            } else {
                match outcome {
                    super::pipeline::VisualPrepareOutcome::Created => EditVisualOutcome::Created,
                    super::pipeline::VisualPrepareOutcome::Skipped(reason) => {
                        EditVisualOutcome::Skipped(reason)
                    }
                    super::pipeline::VisualPrepareOutcome::AnimationDisabled => {
                        EditVisualOutcome::AnimationDisabled
                    }
                }
            }
        } else {
            // 普通路径 — record_transaction 总是被调用（做 summary/log/transaction_created）。
            // Issue #819 评论 5968240881 问题 2：record_transaction 返回 VisualPrepareOutcome，
            // 直接透传，不再用 self.current_is_scrolling 猜 ScrollingSuppressed、
            // 不再把 None 猜成 BuilderEmptyTransaction。
            let outcome = self.record_transaction(
                edit_result.expect("edit_result is Some when applied is true"),
                true,
            );
            if !text_animation_requested {
                EditVisualOutcome::AnimationDisabled
            } else {
                match outcome {
                    super::pipeline::VisualPrepareOutcome::Created => EditVisualOutcome::Created,
                    super::pipeline::VisualPrepareOutcome::Skipped(reason) => {
                        EditVisualOutcome::Skipped(reason)
                    }
                    super::pipeline::VisualPrepareOutcome::AnimationDisabled => {
                        // 文字动画已请求但 record_transaction 返回 AnimationDisabled，
                        // 只可能是动画状态在两步之间变化；按空事务保守处理。
                        EditVisualOutcome::Skipped(EditVisualSkipReason::BuilderEmptyTransaction)
                    }
                }
            }
        };

        let visual_elapsed = visual_started.elapsed();

        // Issue #1032：视觉事务提交后再发编辑事实。该 signal 的 QML 槽函数与
        // 当前调用同线程，emit 返回时同步回调已经执行完毕，因此这段时间就是
        // GUI 同步回调的实际占用；后续标注/纠错映射必须异步化。
        let signal_started = std::time::Instant::now();
        {
            let result = edit_result
                .as_ref()
                .expect("edit_result is Some when applied is true");
            // cause 用 visual_cause（当前真实输入语义），不用 result.cause（pipeline cause）。
            // 粘贴时 pipeline_cause 仍是 Typing/TypingCommit，但 visual_cause 是 Paste；
            // 透传 visual_cause 才能让 Core 把粘贴记进 Pasted 而非 HumanTyped。
            self.emit_editor_change_fact(visual_cause, result);
        }
        let signal_elapsed = signal_started.elapsed();

        // Issue #1061 第 1 项：把本笔 canonical 布局的增量指标和纹理缓存规模
        // 带进已有的 segments 事件，不新增每键其它日志。
        let layout_stats = self.editor_layout.last_build_stats();
        let texture_bytes = self.pipeline.texture_cache().byte_len();
        let texture_lines = self.pipeline.texture_cache().line_count();

        writer_diagnostics::record_event(writer_diagnostics::DiagnosticEvent {
            timestamp_ms: chrono::Utc::now().timestamp_millis(),
            sequence: 0,
            session_id: String::new(),
            level: writer_diagnostics::DiagnosticLevel::Info,
            origin: writer_diagnostics::DiagnosticOrigin::App,
            event: "editor.edit.segments".to_string(),
            target: "editor.edit".to_string(),
            message: None,
            fields: {
                let mut f = std::collections::BTreeMap::new();
                f.insert(
                    "canonical_ready_ms".to_string(),
                    serde_json::json!(canonical_ready_elapsed.as_secs_f64() * 1000.0),
                );
                f.insert(
                    "core_edit_ms".to_string(),
                    serde_json::json!(core_edit_elapsed.as_secs_f64() * 1000.0),
                );
                f.insert(
                    "visual_transaction_ms".to_string(),
                    serde_json::json!(visual_elapsed.as_secs_f64() * 1000.0),
                );
                f.insert(
                    "change_signal_ms".to_string(),
                    serde_json::json!(signal_elapsed.as_secs_f64() * 1000.0),
                );
                f.insert(
                    "total_ms".to_string(),
                    serde_json::json!(edit_started.elapsed().as_secs_f64() * 1000.0),
                );
                // Issue #1061 第 1 项：正文增量布局指标（与 editor.layout.edit
                // 同源，便于把布局耗时和正文首帧提交分段对齐）。
                f.insert(
                    "layout_full_relayout".to_string(),
                    serde_json::json!(layout_stats.full_relayout),
                );
                f.insert(
                    "layout_paragraphs_reflowed".to_string(),
                    serde_json::json!(layout_stats.paragraphs_reflowed),
                );
                f.insert(
                    "layout_total_paragraphs".to_string(),
                    serde_json::json!(layout_stats.total_paragraphs),
                );
                f.insert(
                    "layout_build_ms".to_string(),
                    serde_json::json!(layout_stats.duration_ms),
                );
                f.insert(
                    "texture_bytes".to_string(),
                    serde_json::json!(texture_bytes),
                );
                f.insert(
                    "texture_lines".to_string(),
                    serde_json::json!(texture_lines),
                );
                f
            },
        });

        EditApplyOutcome {
            applied: true,
            visual,
        }
    }
}
