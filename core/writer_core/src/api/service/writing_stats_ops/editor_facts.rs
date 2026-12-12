//! 编辑事实与写作证明 API。
//!
//! 从 [`super`] 拆出：平台按事务上报统计/证明事实，Core 负责设备身份、
//! 幂等去重与证明链回放；方法仍挂在 `WriterCoreApi` 上，调用路径不变。

use super::*;

impl WriterCoreApi {
    /// Explicit display aliases; read from the workspace on each request so a
    /// downloaded rename/reset is visible without reopening proof playback.
    pub fn proof_device_aliases_json(&self) -> ApiResult<String> {
        Self::json_string(&crate::settings::proof_device_aliases::load(
            &self.app_data_root,
        )?)
    }

    pub fn set_proof_device_alias(&self, device_id: &str, alias: &str) -> ApiResult<()> {
        let _lock = crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)?;
        if let Some(path) =
            crate::settings::proof_device_aliases::set(&self.app_data_root, device_id, alias)?
        {
            let change = crate::storage::workspace_git::WorkspaceChangeSet::new().add_upsert(path);
            let _ = self.record_workspace_change_set_history(&change, "set_proof_device_alias");
        }
        Ok(())
    }

    /// Refresh the local device's display name without changing its ID or custom alias.
    pub fn register_proof_device_system_name(&self, name: &str) -> ApiResult<()> {
        let _lock = crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)?;
        let info = crate::settings::load_device_info(&self.app_data_root)?;
        if let Some(path) = crate::settings::proof_device_aliases::set_system_name(
            &self.app_data_root,
            &info.device_id,
            name,
        )? {
            let change = crate::storage::workspace_git::WorkspaceChangeSet::new().add_upsert(path);
            let _ = self
                .record_workspace_change_set_history(&change, "register_proof_device_system_name");
        }
        Ok(())
    }

    /// 按编辑事务上报写作统计。平台端透传编辑事实，source 分类由 Core 决定。
    ///
    /// `eventId` / `occurredAtMs` 由平台端为事务固定并原样重发；
    /// Core 按 `event_id` 幂等去重，重发不会重复计字。
    pub fn record_editor_change_stats(
        &self,
        input: crate::api::EditorChangeStatsInputDto,
    ) -> ApiResult<()> {
        self.core_write()
            .record_editor_transaction_stats(&input)
            .map_err(WriterError::from)
    }

    /// 构造一次编辑事务的原始证明事实并返回 JSON（Issue #1062 1.2）。
    ///
    /// 与 `record_editor_change_stats` 并行：统计/证明写入仍走各自管线，
    /// 这里只把「可回放的原始事件」交给平台持久化（Qt 的编辑事实/草稿 actor）。
    /// 正式保存时平台把它作为显式批次传回，Core 不再依赖全局 pending map。
    pub fn record_editor_proof_fact(
        &self,
        input: crate::api::EditorChangeStatsInputDto,
    ) -> ApiResult<String> {
        self.core_write()
            .record_editor_proof_fact(&input)
            .map_err(WriterError::from)
    }

    /// 从未提交草稿的原始证明批次 replay 出最终正文（Issue #1062 1.1）。
    ///
    /// 恢复流程先读当前已提交正文作为基线，再用这里的结果作为要保存的
    /// 草稿正文；批次与基线/摘要不一致时返回真实错误，草稿保留不删。
    pub fn replay_editor_proof_batch(
        &self,
        chapter_id: &str,
        baseline: &str,
        proof_batch_json: &str,
    ) -> ApiResult<String> {
        self.core_write()
            .replay_editor_proof_batch(chapter_id, baseline, proof_batch_json)
            .map_err(WriterError::from)
    }

    /// 按章节回放证明事件。`request_json` 为 `ProofReplayRequest` 的 camelCase
    /// JSON；返回目标时刻正文、选区、进度与链校验结果。播放器只渲染本结果，
    /// 不在平台端推演编辑规则。自动前进可额外传 `autoAdvance: true`。
    pub fn replay_chapter_proof_json(&self, request_json: &str) -> ApiResult<String> {
        #[derive(serde::Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Request {
            #[serde(flatten)]
            proof: crate::writing_stats::replay::ProofReplayRequest,
            #[serde(default)]
            auto_advance: bool,
        }
        let request: Request = serde_json::from_str(request_json).map_err(WriterError::from)?;
        let result = self
            .core_write()
            .get_stats_api()
            .replay_chapter_proof_frame(&request.proof, request.auto_advance);
        let value = match result {
            Ok(frame) => frame,
            Err(crate::Error::ProofReplayUnavailable { .. }) => {
                return Ok(r#"{"noProofRecords":true}"#.to_owned());
            }
            Err(error) => return Err(WriterError::from(error)),
        };
        // Alias data is presentation only: never enter the replay cache or the
        // exported proof package, and never make a valid replay unreadable.
        let aliases = crate::settings::proof_device_aliases::load_selected(
            &self.app_data_root,
            std::iter::once(value.device_id.as_str())
                .chain(std::iter::once(value.event_device_id.as_str()))
                .chain(
                    value
                        .branches
                        .iter()
                        .map(|branch| branch.device_id.as_str()),
                ),
        );
        #[derive(serde::Serialize)]
        #[serde(rename_all = "camelCase")]
        struct Response {
            #[serde(flatten)]
            frame: crate::writing_stats::replay::ProofReplayFrame,
            #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
            device_aliases: std::collections::BTreeMap<String, String>,
        }
        Self::json_string(&Response {
            frame: value,
            device_aliases: aliases,
        })
    }

    /// 导出章节证明包。包内包含历史正文，平台 UI 必须先明确提示用户。
    pub fn export_chapter_proof_json(
        &self,
        chapter_id: &str,
        device_id: &str,
    ) -> ApiResult<String> {
        let value = self
            .core_write()
            .export_chapter_proof(chapter_id, device_id)
            .map_err(WriterError::from)?;
        Self::json_string(&value)
    }

    /// 列出某设备/章节的完整正文检查点。
    pub fn list_proof_checkpoints_json(
        &self,
        device_id: &str,
        chapter_id: &str,
    ) -> ApiResult<String> {
        let value = self
            .core_write()
            .list_proof_checkpoints(device_id, chapter_id)
            .map_err(WriterError::from)?;
        Self::json_string(&value)
    }

    /// 上报一段平台已测量的前台写作计时切片。
    ///
    /// 平台端固定 `eventId` 并原样重发；Core 负责设备身份、本地日期切分和
    /// 幂等持久化，重发不会重复计时。
    pub fn record_writing_activity_segment(
        &self,
        input: crate::api::WritingActivitySegmentInputDto,
    ) -> ApiResult<()> {
        self.core_write()
            .record_writing_activity_segment(input)
            .map_err(WriterError::from)
    }
}
