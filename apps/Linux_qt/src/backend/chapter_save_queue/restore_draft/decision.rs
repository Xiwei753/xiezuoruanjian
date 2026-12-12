//! 单份活动草稿的恢复决议。
//!
//! 从 `restore_draft.rs` 按职责拆分：本模块只处理这一章自己的事务内容
//! （pending-input 重试 → 重读磁盘 → replay/提交），Core ack 对账与归档事务
//! 消费在兄弟模块，进入项目的入口在父文件。

use std::path::Path;

use writer_core::api::types::ChapterVersionDto;
use writer_core::api::WriterCoreApi;

use super::super::super::chapter_draft;
use super::super::draft_jobs::retry_pending_inputs;
use super::super::kept_draft::{KeptDisposition, RestoreCounters};
use super::{
    base_matches_plan, batch_json_through_revision, draft_dir_is_empty, original_base_text,
    proof_before_text_sha256, restore_commit_revision, unchanged_baseline, version_display,
    ActiveDraft, ChapterRestoreCommand,
};

/// 项目级 Core 对账失败：本章不得 replay，按可重试保留（原语义）。
pub(super) fn keep_unreconciled_draft(
    projects_root: &Path,
    project_id: &str,
    draft: &ActiveDraft,
    counters: &mut RestoreCounters,
) {
    counters.failed += 1;
    counters.kept += 1;
    counters.note(
        &draft.chapter_id,
        "core_draft_ack_reconcile_failed kept (retryable)",
    );
    counters.keep(
        projects_root,
        project_id,
        &draft.chapter_id,
        KeptDisposition::Retry {
            volume_id: draft.volume_id.clone(),
            reason: "core_draft_ack_reconcile_failed".to_string(),
            attempts: 0,
        },
    );
}

/// 单份活动草稿的恢复决议：pending-input 重试 → 重读磁盘 → replay/提交。
///
/// 调用方已经完成 Core ack 对账（对账失败的章节不会走到这里），本函数只
/// 处理这一章自己的事务内容；所有 keep/block 分支保持原语义。
pub(super) fn restore_draft_decision(
    api: &WriterCoreApi,
    projects_root: &Path,
    command: &ChapterRestoreCommand,
    draft: &ActiveDraft,
    counters: &mut RestoreCounters,
) {
    let chapter_id = draft.chapter_id.clone();
    // 先把 Core 投影构造失败的原始命令重试掉；仍失败就保留草稿，
    // 不能带着缺失事件把正文提交成“完整”状态。
    if let Err(error) = retry_pending_inputs(
        api,
        projects_root,
        &command.project_id,
        &chapter_id,
        &draft.volume_id,
        draft.session_id,
        &draft.generation,
    ) {
        counters.failed += 1;
        counters.kept += 1;
        counters.note(
            &chapter_id,
            format!("pending_fact_retry_failed kept (retryable): {error}"),
        );
        counters.keep(
            projects_root,
            &command.project_id,
            &chapter_id,
            KeptDisposition::Retry {
                volume_id: draft.volume_id.clone(),
                reason: format!("pending_fact_retry_failed: {error}"),
                attempts: 0,
            },
        );
        return;
    }
    // Issue #1062 复审 P0：重试可能刚刚写出事实文件，不能用重试前的
    // draft.fact_count 判断清理；重试后重新读取磁盘对象。
    let pending_after =
        match chapter_draft::pending_inputs(projects_root, &command.project_id, &chapter_id) {
            Ok(inputs) => inputs,
            Err(error) => {
                counters.failed += 1;
                counters.kept += 1;
                counters.note(
                    &chapter_id,
                    format!("pending_inputs_unreadable kept (retryable): {error}"),
                );
                counters.keep(
                    projects_root,
                    &command.project_id,
                    &chapter_id,
                    KeptDisposition::Retry {
                        volume_id: draft.volume_id.clone(),
                        reason: format!("pending_inputs_unreadable: {error}"),
                        attempts: 0,
                    },
                );
                return;
            }
        };
    // 读取失败必须显式保留；只有 Ok(Some(plan)) 且证明为空才允许清理，
    // Ok(None) 表示磁盘上本来就没有草稿，也不能据此删除任何东西。
    let plan =
        match chapter_draft::restore_plan_strict(projects_root, &command.project_id, &chapter_id) {
            Ok(Some(plan)) => plan,
            Ok(None) => {
                // meta 缺失/不可读但有磁盘内容时，必须作为“未决”报告，
                // 不能像“项目本来没有草稿”一样静默跳过。
                if let Some(error) = draft.draft_error.as_deref() {
                    counters.failed += 1;
                    counters.kept += 1;
                    counters.note(&chapter_id, format!("draft_unreadable kept: {error}"));
                    counters.keep(
                        projects_root,
                        &command.project_id,
                        &chapter_id,
                        KeptDisposition::Archive,
                    );
                }
                return;
            }
            Err(error) => {
                counters.failed += 1;
                counters.kept += 1;
                // Issue #1062 评论 #7209683560 第 2 项：pending-inputs spool
                // 损坏仍然代表未转换的原始编辑事实，必须保留原件等待重试，
                // 不能按“永久不可恢复”归档。
                let pending_retry = error.contains(chapter_draft::PENDING_INPUTS_UNREADABLE);
                counters.note(
                    &chapter_id,
                    if pending_retry {
                        format!("pending_inputs_unreadable kept (retryable): {error}")
                    } else {
                        format!("draft_unreadable kept: {error}")
                    },
                );
                counters.keep(
                    projects_root,
                    &command.project_id,
                    &chapter_id,
                    if pending_retry {
                        KeptDisposition::Retry {
                            volume_id: draft.volume_id.clone(),
                            reason: "pending_inputs_unreadable".to_string(),
                            attempts: 0,
                        }
                    } else {
                        KeptDisposition::Archive
                    },
                );
                return;
            }
        };
    if draft_dir_is_empty(pending_after.len(), plan.fact_count, plan.text.is_some()) {
        // 只有 meta 事务头的空壳草稿：无 pending、无事实、无正文。
        counters.settle_removed(projects_root, &command.project_id, &chapter_id);
        return;
    }
    let opened = match api.open_chapter(&command.project_id, &plan.volume_id, &plan.chapter_id) {
        Ok(content) => content,
        Err(error) => {
            counters.failed += 1;
            counters.kept += 1;
            counters.note(
                &chapter_id,
                format!("cannot read committed chapter kept (retryable): {error}"),
            );
            counters.keep(
                projects_root,
                &command.project_id,
                &chapter_id,
                KeptDisposition::Retry {
                    volume_id: plan.volume_id.clone(),
                    reason: format!("cannot read committed chapter: {error}"),
                    attempts: 0,
                },
            );
            return;
        }
    };
    // Issue #1062 评论 7191076411 第 4 项：草稿 base 是编辑器载入时的
    // 持久化版本，不是刚读到的磁盘版本。必须在任何 replay / 保存之前
    // 先判定外部更新，否则旧事实第一条 before 摘要不匹配会先报
    // replay_failed，永远走不到冲突材料路径。
    let draft_base = ChapterVersionDto {
        object_generation: plan.base_generation.clone(),
        revision: plan.base_revision,
        content_sha256: plan.base_sha256.clone(),
    };
    let base_known = !plan.base_generation.is_empty() || plan.base_revision > 0;
    let base_matches = base_matches_plan(&plan, &opened.version);
    // Issue #1069：同机保存回执可能已推进磁盘版本，而草稿 meta 的 base 还是
    // QML 未应用回执时的旧版本。只有当第一条事实的 before 摘要按证明格式对应
    // 当前磁盘正文时，才能证明草稿事实接在已提交正文之后，属于本机回执造成
    // 的旧 base，而不是外部改写；否则仍按外部冲突保留草稿。
    // 注意两套摘要不同源：事实里是 `content-v1:` / `sha256:v1:`，磁盘版本的
    // content_sha256 是普通十六进制 SHA-256，必须用正文重新生成证明摘要比较。
    let draft_starts_at_disk = plan.facts.first().is_some_and(|fact| {
        proof_before_text_sha256(&fact.projection_json).is_some_and(|digest| {
            writer_core::writing_stats::proof::text_summary_matches(&digest, &opened.content)
        })
    });
    if !base_matches && draft_starts_at_disk {
        log::info!(
            "restore draft rebased onto committed receipt: chapter={} draft_base={} disk_version={}",
            plan.chapter_id,
            version_display(&draft_base),
            version_display(&opened.version)
        );
    }
    let commit_revision = restore_commit_revision(&plan);
    // Issue #1062 评论 7193847871 第 3 项：无事实草稿只要正文已经等于
    // 当前 live 正文（Core 原始 SHA-256 协议）或 meta 已记录为确认快照，
    // 就是已提交内容的残留；stale base 不能把这种情况判成外部冲突。
    if plan.fact_count == 0 {
        let committed_live = plan.text.as_ref().is_some_and(|text| {
            writer_core::chapter::content_sha256(text) == opened.version.content_sha256
        });
        let committed_record = plan.text.is_some()
            && !plan.committed_text_sha256.is_empty()
            && plan.text_revision == plan.committed_text_revision
            && plan.text_sha256 == plan.committed_text_sha256;
        if committed_live || committed_record {
            counters.settle_removed(projects_root, &command.project_id, &plan.chapter_id);
            return;
        }
    }
    // 有任何未确认事实来自别的会话/generation 时，绝不能把混合会话
    // 提交成“已完成”：既不 replay 也不保存，全部原件原样保留。
    if plan.mixed_sessions {
        counters.kept += 1;
        counters.note(
            &plan.chapter_id,
            format!(
                "external_change_kept (mixed_sessions) draft_base={} disk_version={} {}",
                version_display(&draft_base),
                version_display(&opened.version),
                plan.session_summary()
            ),
        );
        counters.keep(
            projects_root,
            &command.project_id,
            &plan.chapter_id,
            KeptDisposition::Archive,
        );
        return;
    }
    // 草稿没有记录可校验的 base：沿用既有行为，不 replay、不保存。
    if !base_known {
        counters.kept += 1;
        counters.note(
            &plan.chapter_id,
            format!(
                "external_change_kept (base_unverifiable) draft_base={} disk_version={} {}",
                version_display(&draft_base),
                version_display(&opened.version),
                plan.session_summary()
            ),
        );
        counters.keep(
            projects_root,
            &command.project_id,
            &plan.chapter_id,
            KeptDisposition::Archive,
        );
        return;
    }
    // 外部同步/MCP 改过正文：用事件链第一条事实携带的原始基线 replay 出
    // 草稿终态，再以草稿原始 base 为 expected、原始基线为 base_content
    // 调一次保存，让 Core 落出 base.md=旧基线、local.md=外部版本、
    // incoming.md=草稿终态的冲突材料；草稿本身原样保留。
    // Issue #1069：草稿事实起点等于当前磁盘正文时不是外部冲突，而是同机
    // 回执造成的旧 base，继续走下面的 replay/提交路径，不归档。
    if !base_matches && !draft_starts_at_disk {
        let origin = match original_base_text(&plan) {
            Some(origin) => origin,
            None => {
                counters.kept += 1;
                counters.note(
                    &plan.chapter_id,
                    format!(
                        "base_unrecoverable kept (draft_base={} disk_version={})",
                        version_display(&draft_base),
                        version_display(&opened.version)
                    ),
                );
                counters.keep(
                    projects_root,
                    &command.project_id,
                    &plan.chapter_id,
                    KeptDisposition::Archive,
                );
                return;
            }
        };
        let incoming =
            match api.replay_editor_proof_batch(&plan.chapter_id, &origin, &plan.batch_json) {
                Ok(text) => text,
                Err(error) => {
                    counters.kept += 1;
                    counters.note(
                        &plan.chapter_id,
                        format!("original_base_replay_failed kept (retryable): {error}"),
                    );
                    counters.keep(
                        projects_root,
                        &command.project_id,
                        &plan.chapter_id,
                        KeptDisposition::Retry {
                            volume_id: plan.volume_id.clone(),
                            reason: format!("original_base_replay_failed: {error}"),
                            attempts: 0,
                        },
                    );
                    return;
                }
            };
        let result = api.save_chapter_content_versioned_with_proof_batch(
            &command.project_id,
            &plan.volume_id,
            &plan.chapter_id,
            &incoming,
            Some(draft_base.clone()),
            Some(origin),
            commit_revision,
            &plan.batch_json,
            true,
            // Issue #1069：冲突材料保存同样保留 Qt 的 draft ack 语义。
            true,
        );
        match result {
            Ok(_receipt) => crate::backend::app_backend::debug_error_static(
                "chapter_draft",
                "restore_conflict_save_unexpected_ok",
                &format!(
                    "project={} chapter={}: draft base was unexpectedly accepted",
                    command.project_id, plan.chapter_id
                ),
            ),
            Err(error) if error.code() == "CHAPTER_VERSION_CONFLICT" => {}
            Err(error) => crate::backend::app_backend::debug_error_static(
                "chapter_draft",
                "restore_conflict_save_failed",
                &format!(
                    "project={} chapter={}: {error}",
                    command.project_id, plan.chapter_id
                ),
            ),
        }
        counters.kept += 1;
        counters.note(
            &plan.chapter_id,
            format!(
                "external_change_kept (external_change) draft_base={} disk_version={} incoming_len={} {}",
                version_display(&draft_base),
                version_display(&opened.version),
                incoming.len(),
                plan.session_summary()
            ),
        );
        counters.keep(
            projects_root,
            &command.project_id,
            &plan.chapter_id,
            KeptDisposition::Archive,
        );
        return;
    }
    // Issue #1062 复审第 1 项：事实落盘与正文草稿落盘是两条独立节流，
    // 退出/崩溃时 facts 可能已经包含最后几次输入，而 text.txt 还是较早
    // 的 revision。这属于正常状态，不能一律判成 replay_text_mismatch。
    let content = if plan.fact_count == 0 {
        let Some(text) = plan.text.clone() else {
            counters.settle_removed(projects_root, &command.project_id, &plan.chapter_id);
            return;
        };
        // Issue #1062 评论 7193130307 第 1 项：没有逐字事实时不能再用
        // “编辑器 revision > 章节 revision”判断；先看草稿正文是否已经
        // 就是当前 Core 版本（原始 SHA-256 协议），是则幂等清理。
        if writer_core::chapter::content_sha256(&text) == opened.version.content_sha256 {
            counters.settle_removed(projects_root, &command.project_id, &plan.chapter_id);
            return;
        }
        // 回执已确认收口过这份正文（meta 记录了编辑器 revision+摘要）：
        // 即使 live 随后被同步改过，也不能把已提交正文当未证明新编辑。
        let committed_snapshot = !plan.committed_text_sha256.is_empty()
            && plan.text_revision == plan.committed_text_revision
            && plan.text_sha256 == plan.committed_text_sha256;
        if committed_snapshot {
            counters.settle_removed(projects_root, &command.project_id, &plan.chapter_id);
            return;
        }
        // 不是 live 正文：只有仍是本次文档加载基线（同一编辑器会话、
        // revision 未变、摘要一致）才说明“没有新输入”；即使如此也与
        // live 不一致，属于外部更改，保留草稿等待人工/后续同步处理。
        if unchanged_baseline(&plan) {
            counters.failed += 1;
            counters.kept += 1;
            counters.note(
                &plan.chapter_id,
                format!(
                    "external_change_without_proof kept (textRevision={} editorBase={})",
                    plan.text_revision, plan.editor_base_revision
                ),
            );
            counters.keep(
                projects_root,
                &command.project_id,
                &plan.chapter_id,
                KeptDisposition::Archive,
            );
            return;
        }
        counters.failed += 1;
        counters.kept += 1;
        counters.note(
            &plan.chapter_id,
            format!(
                "draft_text_without_proof kept (textRevision={} editorBase={} textSha={})",
                plan.text_revision, plan.editor_base_revision, plan.text_sha256
            ),
        );
        counters.keep(
            projects_root,
            &command.project_id,
            &plan.chapter_id,
            KeptDisposition::Archive,
        );
        return;
    } else {
        if plan.text_revision > plan.event_end_revision {
            // 正文比完整事件链还新：说明有编辑事件没落盘，保留草稿等
            // 下一次重试，不能用“缺少事实”的正文覆盖。
            counters.failed += 1;
            counters.kept += 1;
            counters.note(
                &plan.chapter_id,
                format!(
                    "text_ahead_of_events kept (retryable, textRevision={} eventEnd={})",
                    plan.text_revision, plan.event_end_revision
                ),
            );
            counters.keep(
                projects_root,
                &command.project_id,
                &plan.chapter_id,
                KeptDisposition::Retry {
                    volume_id: plan.volume_id.clone(),
                    reason: "text_ahead_of_events".to_string(),
                    attempts: 0,
                },
            );
            return;
        }
        if let Some(draft_text) = plan.text.as_ref() {
            if plan.text_revision < plan.event_end_revision {
                // 正文落后于事件链：先核对正文确实等于事件链在
                // text_revision 的中间态，再继续 replay 后续事件。
                let prefix = match batch_json_through_revision(&plan, plan.text_revision) {
                    Ok(json) if !json.is_empty() => json,
                    Ok(_) => {
                        counters.failed += 1;
                        counters.kept += 1;
                        counters.note(
                            &plan.chapter_id,
                            format!(
                                "draft_text_precedes_events kept (textRevision={} firstEvent={})",
                                plan.text_revision,
                                plan.facts.first().map_or(0, |fact| fact.revision)
                            ),
                        );
                        counters.keep(
                            projects_root,
                            &command.project_id,
                            &plan.chapter_id,
                            KeptDisposition::Archive,
                        );
                        return;
                    }
                    Err(error) => {
                        counters.failed += 1;
                        counters.kept += 1;
                        counters.note(
                            &plan.chapter_id,
                            format!("draft_prefix_encode_failed kept: {error}"),
                        );
                        counters.keep(
                            projects_root,
                            &command.project_id,
                            &plan.chapter_id,
                            KeptDisposition::Archive,
                        );
                        return;
                    }
                };
                match api.replay_editor_proof_batch(&plan.chapter_id, &opened.content, &prefix) {
                    Ok(mid) if mid == *draft_text => {}
                    Ok(_) => {
                        counters.failed += 1;
                        counters.kept += 1;
                        counters.note(
                            &plan.chapter_id,
                            format!(
                                "draft_text_mismatch_at_revision kept (textRevision={})",
                                plan.text_revision
                            ),
                        );
                        counters.keep(
                            projects_root,
                            &command.project_id,
                            &plan.chapter_id,
                            KeptDisposition::Archive,
                        );
                        return;
                    }
                    Err(error) => {
                        counters.failed += 1;
                        counters.kept += 1;
                        counters.note(
                            &plan.chapter_id,
                            format!("draft_prefix_replay_failed kept (retryable): {error}"),
                        );
                        counters.keep(
                            projects_root,
                            &command.project_id,
                            &plan.chapter_id,
                            KeptDisposition::Retry {
                                volume_id: plan.volume_id.clone(),
                                reason: format!("draft_prefix_replay_failed: {error}"),
                                attempts: 0,
                            },
                        );
                        return;
                    }
                }
            }
        }
        match api.replay_editor_proof_batch(&plan.chapter_id, &opened.content, &plan.batch_json) {
            Ok(text) => {
                if plan.text_revision == plan.event_end_revision {
                    if let Some(draft_text) = plan.text.as_ref() {
                        if text != *draft_text {
                            counters.failed += 1;
                            counters.kept += 1;
                            counters.note(
                                &plan.chapter_id,
                                format!(
                                    "replay_text_mismatch failed kept (replayed_len={} draft_len={})",
                                    text.len(),
                                    draft_text.len()
                                ),
                            );
                            counters.keep(
                                projects_root,
                                &command.project_id,
                                &plan.chapter_id,
                                KeptDisposition::Archive,
                            );
                            return;
                        }
                    }
                }
                text
            }
            Err(error) => {
                counters.failed += 1;
                counters.kept += 1;
                counters.note(
                    &plan.chapter_id,
                    format!("replay_failed kept (retryable): {error}"),
                );
                counters.keep(
                    projects_root,
                    &command.project_id,
                    &plan.chapter_id,
                    KeptDisposition::Retry {
                        volume_id: plan.volume_id.clone(),
                        reason: format!("replay_failed: {error}"),
                        attempts: 0,
                    },
                );
                return;
            }
        }
    };
    // 全链 replay 成功后提交的正文是事件终态，proof snapshot revision
    // 已在上面按 event_end_revision 计算；base 已校验一致，磁盘正文就是
    // 草稿基线，可以安全提交成新版本，成功才删草稿。
    let result = api.save_chapter_content_versioned_with_proof_batch(
        &command.project_id,
        &plan.volume_id,
        &plan.chapter_id,
        &content,
        Some(opened.version),
        Some(opened.content),
        commit_revision,
        &plan.batch_json,
        true,
        // Issue #1069：Qt 的持久化草稿仍需 Core journal 保留 draft ack。
        true,
    );
    match result {
        Ok(_receipt) => {
            counters.settle_removed(projects_root, &command.project_id, &plan.chapter_id);
            counters.restored += 1;
        }
        Err(error) => {
            counters.failed += 1;
            counters.kept += 1;
            counters.note(
                &plan.chapter_id,
                format!("save_draft_failed kept (retryable): {error}"),
            );
            counters.keep(
                projects_root,
                &command.project_id,
                &plan.chapter_id,
                KeptDisposition::Retry {
                    volume_id: plan.volume_id.clone(),
                    reason: format!("save_draft_failed: {error}"),
                    attempts: 0,
                },
            );
        }
    }
}
