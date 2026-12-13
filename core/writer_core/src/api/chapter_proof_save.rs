//! 正文保存的显式证明批次入口（Issue #1062 1.2）。
//!
//! 平台把随快照冻结的原始编辑事实（`ChapterProofProjection` JSON 数组）
//! 直接交给 Core；Core 逐条 replay 校验，再把正文、版本、meta、annotation
//! 与证明一起写进同一个 durable journal。这里不查询全局 pending map，也不
//! 用正文摘要猜批次 —— 批次是请求的一部分。

use super::chapter_api::get_chapter_title;
use super::service::{ApiResult, WriterCoreApi};
use super::types::*;
use crate::api::error::WriterError;

impl WriterCoreApi {
    /// 保存正文并携带平台冻结的原始证明批次（Issue #1062 1.2）。
    ///
    /// 与 `_with_batch` 的区别：不再按 event ID 去全局 pending map 取证明，
    /// 也不按正文摘要猜批次；`proof_batch_json` 是平台随快照冻结的原始事实
    /// （`ChapterProofProjection` JSON 数组），Core 逐条 replay 校验后与正文、
    /// 版本、meta、annotation 一起进入同一 durable journal。
    #[allow(clippy::too_many_arguments)]
    pub fn save_chapter_content_versioned_with_proof_batch(
        &self,
        project_id: &str,
        volume_id: &str,
        chapter_id: &str,
        content: &str,
        expected_version: Option<ChapterVersionDto>,
        base_content: Option<String>,
        proof_snapshot_revision: u64,
        proof_batch_json: &str,
        allow_empty_overwrite: bool,
        draft_ack_required: bool,
    ) -> ApiResult<ChapterSaveReceiptDto> {
        self.save_chapter_content_with_proof_batch_internal(
            project_id,
            volume_id,
            chapter_id,
            content,
            allow_empty_overwrite,
            false,
            expected_version,
            base_content.as_deref(),
            proof_snapshot_revision,
            proof_batch_json,
            draft_ack_required,
        )
        .map(|(dto, _)| dto)
    }

    /// 清空正文并携带平台冻结的原始证明批次；清空使用同一批次协议。
    ///
    /// 该入口只被 Harmony FFI 使用：Harmony 没有平台持久草稿，固定
    /// `draft_ack_required = false`，由 Core 完成投影后自行清理 journal。
    pub fn clear_chapter_content_versioned_with_proof_batch(
        &self,
        project_id: &str,
        volume_id: &str,
        chapter_id: &str,
        expected_version: Option<ChapterVersionDto>,
        base_content: Option<String>,
        proof_snapshot_revision: u64,
        proof_batch_json: &str,
    ) -> ApiResult<ChapterSaveReceiptDto> {
        self.save_chapter_content_with_proof_batch_internal(
            project_id,
            volume_id,
            chapter_id,
            "",
            true,
            true,
            expected_version,
            base_content.as_deref(),
            proof_snapshot_revision,
            proof_batch_json,
            false,
        )
        .map(|(dto, _)| dto)
    }

    #[allow(clippy::too_many_arguments, clippy::too_many_lines)]
    fn save_chapter_content_with_proof_batch_internal(
        &self,
        project_id: &str,
        volume_id: &str,
        chapter_id: &str,
        content: &str,
        allow_empty_overwrite: bool,
        clear_content: bool,
        expected_version: Option<ChapterVersionDto>,
        base_content: Option<&str>,
        proof_snapshot_revision: u64,
        proof_batch_json: &str,
        draft_ack_required: bool,
    ) -> ApiResult<(ChapterSaveReceiptDto, crate::chapter::ChapterSaveReceipt)> {
        let proof_events: Vec<crate::chapter::ChapterProofProjection> =
            if proof_batch_json.trim().is_empty() {
                Vec::new()
            } else {
                serde_json::from_str(proof_batch_json).map_err(WriterError::from)?
            };
        let workspace_lock = crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)
            .map_err(WriterError::from)?;
        let pending_annotations =
            self.prepare_annotation_edit_save(project_id, chapter_id, content)?;
        let additional_files = pending_annotations
            .as_ref()
            .map(|pending| pending.prepared.files.clone())
            .unwrap_or_default();
        let expected_version = expected_version.map(ChapterVersionDto::into_core);
        let (receipt, change_set) = self
            .core_write()
            .save_chapter_verified_with_proof_batch(
                project_id,
                volume_id,
                chapter_id,
                content,
                allow_empty_overwrite,
                &additional_files,
                expected_version,
                base_content,
                proof_snapshot_revision,
                &proof_events,
                Some(&workspace_lock),
                draft_ack_required,
            )
            .map_err(WriterError::from)?;
        Ok(self.finalize_chapter_content_save(
            project_id,
            volume_id,
            chapter_id,
            content,
            clear_content,
            pending_annotations,
            &change_set,
            receipt,
        ))
    }

    /// 正文已 durable 后的收尾。派生索引、会话缓存或贡献记录失败不可撤销提交，
    /// 也不可让平台误判失败、用已过期的 base 重试。
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn finalize_chapter_content_save(
        &self,
        project_id: &str,
        volume_id: &str,
        chapter_id: &str,
        content: &str,
        clear_content: bool,
        pending_annotations: Option<crate::api::service::PreparedAnnotationEditSave>,
        change_set: &crate::storage::workspace_git::WorkspaceChangeSet,
        receipt: crate::chapter::ChapterSaveReceipt,
    ) -> (ChapterSaveReceiptDto, crate::chapter::ChapterSaveReceipt) {
        if clear_content {
            self.enqueue_search_index_update(crate::search::SearchIndexUpdate {
                action: crate::search::SearchIndexAction::Delete,
                object_id: format!("chapter_body:{}:{}:{}", project_id, volume_id, chapter_id),
                scope: crate::search::SearchScope::All,
                title: String::new(),
                body: String::new(),
                target: None,
            });
        } else {
            let ch_title = get_chapter_title(self, project_id, volume_id, chapter_id);
            let entry = crate::search::extractor::extract_chapter_body_entry(
                project_id, volume_id, chapter_id, &ch_title, content,
            );
            self.enqueue_search_index_update(crate::search::SearchIndexUpdate {
                action: crate::search::SearchIndexAction::Upsert,
                object_id: entry.object_id.clone(),
                scope: entry.scope,
                title: entry.title.clone(),
                body: entry.body.clone(),
                target: Some(entry.target.clone()),
            });
        }
        if let Some(pending) = pending_annotations {
            if let Err(error) = self.finish_annotation_edit_save(&pending) {
                log::warn!(
                    "chapter annotation post-commit bookkeeping failed: code={}",
                    error.code()
                );
            }
            self.refresh_annotation_search_index(project_id, "save_chapter_content");
        }
        // 空 change set 表示正文、元数据和附加文件都没有实质变化：
        // 不写新的 workspace history / 对象 mutation，也不刷新版本事实。
        if !change_set.is_empty() {
            let _ = self.record_workspace_change_set_history(
                change_set,
                if clear_content {
                    "clear_chapter_content"
                } else {
                    "save_chapter_content"
                },
            );
        }
        (receipt.clone().into(), receipt)
    }

    /// 列出 Core journal 中仍需平台草稿确认的提交（Issue #1062）。
    pub fn list_pending_chapter_draft_acks(
        &self,
        project_id: String,
    ) -> ApiResult<Vec<ChapterDraftAckDto>> {
        let project_root = self.projects_root.join(&project_id);
        let acks = crate::chapter::commit::pending_chapter_draft_acks(&project_root)
            .map_err(WriterError::from)?;
        Ok(acks.into_iter().map(Into::into).collect())
    }

    /// 确认平台草稿已完成某笔提交的精确 ack。
    ///
    /// 传入空 `event_ids` 时不清除任何 ID，但仍会推进 `transaction_id` 的现有
    /// 状态（清空后的 journal 在这里收口/清理），返回 0；非空时每清除一个
    /// 事件 ID 返回计数。
    ///
    /// 整个“读取 manifest → 清除 ack → Decided 发布 → 写回/清理”都在工作区
    /// 写锁内完成，且同一调用多个 eventId 只读一次、写回一次 manifest。
    pub fn acknowledge_chapter_commit_draft(
        &self,
        project_id: String,
        volume_id: String,
        chapter_id: String,
        transaction_id: String,
        event_ids: Vec<String>,
    ) -> ApiResult<u32> {
        let project_root = self.projects_root.join(&project_id);
        let key = crate::chapter::ChapterKey::new(project_id, volume_id, chapter_id);
        let event_ids: Vec<&str> = event_ids
            .iter()
            .map(String::as_str)
            .filter(|event_id| !event_id.is_empty())
            .collect();
        // 与同文件 proof-batch 保存使用同一把工作区写锁；不能在无锁状态下
        // 读取 manifest 后直接覆盖。空 ID 列表也要取锁并走同一收口路径。
        let workspace_lock = crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)
            .map_err(WriterError::from)?;
        let (acknowledged, _finished) = crate::chapter::commit::mark_chapter_commit_draft_acks(
            &project_root,
            &workspace_lock,
            &key,
            &transaction_id,
            &event_ids,
        )
        .map_err(WriterError::from)?;
        Ok(acknowledged)
    }
}
