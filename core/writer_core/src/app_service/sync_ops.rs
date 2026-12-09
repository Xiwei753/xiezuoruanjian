use crate::api::{
    AllSyncConflictEntryDto, FullSyncDiagnosticsResultDto, FullSyncDryRunResultDto,
    FullSyncReportDto, FullSyncResultDto, FullSyncStateDto, LegacyMigrationOutcomeDto,
    LegacyProfileMetadataDto, SyncConfigDto, SyncConflictDto, SyncConflictPreviewDto,
    SyncSecretsDto, SyncStateDto, WriterError,
};
use crate::sync::{SyncConfig, SyncSecrets};

impl super::WriterAppService {
    /// 旧→新同步 profile 一次性迁移。
    ///
    /// 详见 `crate::storage::migration`。失败返回 `WriterError`；
    /// 冲突返回 `NeedsReconfigure`（非 Err），由 UI 引导用户重选全局仓库。
    pub fn migrate_legacy_sync_profile(&self) -> Result<LegacyMigrationOutcomeDto, WriterError> {
        self.api.migrate_legacy_sync_profile()
    }

    /// 旧→新同步 profile 一次性迁移，接受精确 generation metadata。
    pub fn migrate_legacy_sync_profile_with_metadata(
        &self,
        metadata: Vec<LegacyProfileMetadataDto>,
    ) -> Result<LegacyMigrationOutcomeDto, WriterError> {
        self.api.migrate_legacy_sync_profile_with_metadata(metadata)
    }

    /**
     * secrets override 只在该进程尚未显式设置时从磁盘填充。
     * 同步启动前 Android 层会把 snapshot 的凭据显式写入 override，
     * 使整个操作只使用同一份 snapshot，不再从磁盘二次读取。
     *
     * 新架构：override 唯一存在于 API 层 Mutex。refresh 调用
     * [crate::api::service::WriterCoreApi::secrets_override_snapshot] 取当前应使用的凭据，
     * 若 override 未显式设置则把 snapshot 写入 API override，后续 sync 全程复用。
     */
    pub(crate) fn refresh_secrets_override(&self) -> Result<(), WriterError> {
        if !self.api.has_secrets_override() {
            let secrets = self.api.load_sync_secrets()?;
            self.api.set_secrets_override(Some(secrets.into()));
        }
        Ok(())
    }

    /** 显式设置进程级 secrets override（同步启动前由平台层调用）。 */
    pub fn set_sync_secrets_override(&self, secrets: SyncSecretsDto) -> Result<(), WriterError> {
        self.api.set_secrets_override(Some(secrets.into()));
        Ok(())
    }

    /** 清除进程级 secrets override（同步操作结束后由平台层调用）。 */
    pub fn clear_sync_secrets_override(&self) -> Result<(), WriterError> {
        self.api.set_secrets_override(None);
        Ok(())
    }

    /** 按 generation 保存凭据到安全存储。 */
    pub fn save_sync_secrets_for_generation(
        &self,
        generation: u64,
        secrets: SyncSecretsDto,
    ) -> Result<bool, WriterError> {
        self.api
            .save_sync_secrets_for_generation(generation, secrets)
    }

    /// 读取指定 generation 的安全存储凭据；缺失返回 None。
    pub fn load_sync_secrets_for_generation(
        &self,
        generation: u64,
    ) -> Result<Option<SyncSecretsDto>, WriterError> {
        self.api.load_sync_secrets_for_generation(generation)
    }

    /// 删除指定 generation 的安全存储凭据（旧版本清理）。
    pub fn delete_sync_secrets_for_generation(&self, generation: u64) -> Result<(), WriterError> {
        self.api.delete_sync_secrets_for_generation(generation)
    }

    /// 全量同步诊断。
    pub fn perform_full_sync_diagnostics(
        &self,
        config: SyncConfigDto,
    ) -> Result<FullSyncDiagnosticsResultDto, WriterError> {
        self.refresh_secrets_override()?;
        self.api.perform_full_sync_diagnostics(config)
    }

    /// 全量同步 dry-run。
    pub fn perform_full_sync_dry_run(
        &self,
        config: SyncConfigDto,
    ) -> Result<FullSyncDryRunResultDto, WriterError> {
        self.refresh_secrets_override()?;
        self.api.perform_full_sync_dry_run(config)
    }

    /// 全量同步。
    ///
    /// UniFFI 导出接口保持 2 参数签名不变。cancellation_token / progress 在此层固定为 None，
    /// 因为 UniFFI 调用方（Android）不传取消令牌和进度 sink。Linux_Qt 后台线程直接调
    /// `WriterCoreApi::perform_full_sync` 传入 token / progress，不经此方法。
    pub fn perform_full_sync(
        &self,
        config: SyncConfigDto,
        force_sync: bool,
    ) -> Result<FullSyncResultDto, WriterError> {
        self.refresh_secrets_override()?;
        self.api
            .perform_full_sync(config, force_sync, None, None, None)
    }

    #[cfg(feature = "harmony-ffi")]
    pub(crate) fn load_sync_run_profile(
        &self,
    ) -> Result<crate::api::sync_api::SyncRunProfile, crate::api::sync_api::SyncProfileReadError>
    {
        self.api.load_sync_run_profile()
    }

    #[cfg(feature = "harmony-ffi")]
    pub(crate) fn perform_saved_full_sync_diagnostics(
        &self,
    ) -> Result<FullSyncDiagnosticsResultDto, WriterError> {
        self.api
            .perform_full_sync_diagnostics_with_profile(self.load_sync_run_profile()?)
    }

    #[cfg(feature = "harmony-ffi")]
    pub(crate) fn perform_saved_full_sync_dry_run(
        &self,
    ) -> Result<FullSyncDryRunResultDto, WriterError> {
        self.api
            .perform_full_sync_dry_run_with_profile(self.load_sync_run_profile()?)
    }

    /// Full-sync entry for the Harmony FFI after it has recorded config/secrets preflight.
    /// Core phases reuse the same operation id for cross-log correlation.
    ///
    /// `force_sync` only bypasses Core's periodic-interval debounce; it does not change
    /// LWW conflict resolution. `trigger` is the caller-reported reason (e.g. `manual`,
    /// `auto_timer`, `foreground_handoff`) and is carried into diagnostics only.
    #[cfg(feature = "harmony-ffi")]
    pub(crate) fn perform_full_sync_after_preflight(
        &self,
        profile: crate::api::sync_api::SyncRunProfile,
        force_sync: bool,
        operation_id: String,
        trigger: String,
    ) -> Result<FullSyncResultDto, WriterError> {
        self.api
            .perform_full_sync_for_operation_id(profile, force_sync, operation_id, &trigger)
    }

    pub fn resolve_conflict_keep_local(
        &self,
        target_kind: String,
        project_id: Option<String>,
        path: String,
    ) -> Result<bool, WriterError> {
        self.api
            .resolve_conflict_keep_local(&target_kind, project_id.as_deref(), &path)
    }

    pub fn resolve_conflict_take_remote(
        &self,
        target_kind: String,
        project_id: Option<String>,
        path: String,
    ) -> Result<bool, WriterError> {
        self.api
            .resolve_conflict_take_remote(&target_kind, project_id.as_deref(), &path)
    }

    pub fn resolve_conflict_mark_merged(
        &self,
        target_kind: String,
        project_id: Option<String>,
        path: String,
    ) -> Result<bool, WriterError> {
        self.api
            .resolve_conflict_mark_merged(&target_kind, project_id.as_deref(), &path)
    }

    #[cfg(feature = "harmony-ffi")]
    pub(crate) fn merge_sync_chapter_conflict(
        &self,
        project_id: &str,
        path: &str,
        expected_token: &str,
        content: &str,
    ) -> Result<bool, WriterError> {
        self.api
            .merge_sync_chapter_conflict(project_id, path, expected_token, content)
    }

    /// 加载冲突预览 — 返回本地/远端内容供平台层展示。
    pub fn load_sync_conflict_preview(
        &self,
        target_kind: String,
        project_id: Option<String>,
        path: String,
    ) -> Result<SyncConflictPreviewDto, WriterError> {
        self.api
            .load_sync_conflict_preview(&target_kind, project_id.as_deref(), &path)
    }

    /// 列出指定 target 的所有冲突记录。
    pub fn list_sync_conflicts(
        &self,
        target_kind: String,
        project_id: Option<String>,
    ) -> Result<Vec<SyncConflictDto>, WriterError> {
        self.api
            .list_sync_conflicts(&target_kind, project_id.as_deref())
    }

    /// 列出所有项目的所有冲突（聚合），只返回摘要条目，不含正文/快照。
    ///
    /// 诊断包用（Issue #763）。委托给 api 层。
    pub fn list_all_sync_conflicts(&self) -> Result<Vec<AllSyncConflictEntryDto>, WriterError> {
        self.api.list_all_sync_conflicts()
    }

    /// Core 裁决并提交单个附近设备对象。
    pub fn commit_peer_object(
        &self,
        request: &crate::sync::peer::PeerCommitRequest,
    ) -> Result<crate::sync::peer::PeerCommitOutcome, WriterError> {
        self.api.commit_peer_object(request)
    }

    /// 附近设备 ACK 后确认共同基线。
    pub fn confirm_peer_agreement(
        &self,
        request: &crate::sync::peer::PeerAgreementRequest,
    ) -> Result<(), WriterError> {
        self.api.confirm_peer_agreement(request)
    }

    pub fn load_sync_token_from_secure_storage(&self) -> Option<String> {
        const GLOBAL_KEY: &str = "sync_token_global";
        let core = self.api.core_read();
        core.secure_storage.as_ref().and_then(|storage| {
            storage
                .get_secret(GLOBAL_KEY)
                .ok()
                .flatten()
                .and_then(|bytes| String::from_utf8(bytes).ok())
        })
    }

    pub fn save_sync_token_to_secure_storage(&self, token: &str) -> Result<(), WriterError> {
        const GLOBAL_KEY: &str = "sync_token_global";
        let core = self.api.core_read();
        if let Some(storage) = &core.secure_storage {
            storage
                .set_secret(GLOBAL_KEY, token.as_bytes())
                .map_err(WriterError::Other)?;
        }
        Ok(())
    }

    pub fn delete_sync_token_from_secure_storage(&self) -> Result<(), WriterError> {
        const GLOBAL_KEY: &str = "sync_token_global";
        let core = self.api.core_read();
        if let Some(storage) = &core.secure_storage {
            storage
                .delete_secret(GLOBAL_KEY)
                .map_err(WriterError::Other)?;
        }
        Ok(())
    }

    pub fn load_sync_secrets_with_secure_storage(&self) -> SyncSecrets {
        self.api.core_read().load_sync_secrets().unwrap_or_default()
    }

    pub fn load_sync_config_core(&self) -> Result<SyncConfig, WriterError> {
        self.api
            .core_read()
            .load_sync_config()
            .map_err(WriterError::from)
    }

    pub fn save_sync_config_core(&self, config: &SyncConfig) -> Result<(), WriterError> {
        self.api
            .core_write()
            .save_sync_config(config)
            .map_err(WriterError::from)
    }

    pub fn save_sync_secrets_via_secure_storage(
        &self,
        secrets: &SyncSecrets,
    ) -> Result<(), WriterError> {
        self.api
            .core_write()
            .save_sync_secrets(secrets)
            .map_err(WriterError::from)
    }

    /// App target 同步状态。
    pub fn load_app_sync_state(&self) -> Result<SyncStateDto, WriterError> {
        self.api.load_app_sync_state()
    }

    pub fn save_app_sync_state(&self, state: SyncStateDto) -> Result<(), WriterError> {
        self.api.save_app_sync_state(state)
    }

    /// 全量同步持久状态。
    pub fn load_full_sync_state(&self) -> Result<Option<FullSyncStateDto>, WriterError> {
        self.api.load_full_sync_state()
    }

    /// 是否还有未确认的本地业务变更（只读 mutation 账本）。
    ///
    /// Issue #1065：平台端用它区分"空闲只做轻量探测"和"有待上传需要先保存"。
    pub fn sync_has_pending_mutations(&self) -> bool {
        self.api.sync_has_pending_mutations()
    }

    /// 读取最近一次持久化的完整同步报告。
    pub fn load_latest_full_sync_report(&self) -> Result<Option<FullSyncReportDto>, WriterError> {
        self.api.load_latest_full_sync_report()
    }

    /// 冷启动恢复中断的 Syncing 状态。
    ///
    /// 只能在新 WriterAppService 实例启动时执行一次。委托给 api 层。
    pub fn recover_interrupted_full_sync_state(&self) -> Result<bool, WriterError> {
        self.api.recover_interrupted_full_sync_state()
    }

    /// 平台预处理失败写同一份 Core FullSyncState 的窄接口。
    ///
    /// `status` 为线格式状态码（与 `FullSyncStateDto.overall_status` 同一映射）；
    /// `failed_target` 传 `"preflight"`。只更新同一个 `full_state.local.json`。
    pub fn record_full_sync_preflight_failure(
        &self,
        status: String,
        failed_target: String,
    ) -> Result<(), WriterError> {
        self.api
            .record_full_sync_preflight_failure(status, failed_target)
    }

    /// 保留真实错误分类与失败阶段的窄接口。
    pub fn record_full_sync_preflight_failure_typed(
        &self,
        status: String,
        failed_target: String,
        error_category: String,
        phase: String,
        detail: String,
    ) -> Result<(), WriterError> {
        self.api.record_full_sync_preflight_failure_typed(
            status,
            failed_target,
            error_category,
            phase,
            detail,
        )
    }
}
