use crate::api::{
    LocalSettingsDto, LocalSettingsRangesDto, SyncCapabilityDto, SyncConfigDto, SyncSecretsDto,
    SyncStateDto, SyncableSettingsDto, WriterError,
};

impl super::WriterAppService {
    pub fn load_local_settings(&self) -> Result<LocalSettingsDto, WriterError> {
        self.api.load_local_settings()
    }

    pub fn save_local_settings(&self, settings: LocalSettingsDto) -> Result<bool, WriterError> {
        self.api.save_local_settings(settings)
    }

    pub fn get_local_settings_ranges(&self) -> Result<LocalSettingsRangesDto, WriterError> {
        Ok(self.api.get_local_settings_ranges())
    }

    pub fn load_syncable_settings(&self) -> Result<SyncableSettingsDto, WriterError> {
        self.api.load_syncable_settings()
    }

    pub fn save_syncable_settings(
        &self,
        settings: SyncableSettingsDto,
    ) -> Result<bool, WriterError> {
        self.api.save_syncable_settings(settings)
    }

    /// 全局同步配置。
    pub fn load_sync_config(&self) -> Result<SyncConfigDto, WriterError> {
        self.api.load_sync_config()
    }

    pub fn save_sync_config(&self, config: SyncConfigDto) -> Result<bool, WriterError> {
        self.api.save_sync_config(config)
    }

    #[cfg(feature = "harmony-ffi")]
    pub(crate) fn save_sync_profile(
        &self,
        config: SyncConfigDto,
        credential_update: Option<String>,
    ) -> Result<(), crate::api::sync_api::SyncProfileUpdateError> {
        self.api
            .update_sync_profile(|saved| *saved = config, credential_update)
            .map(|_| ())
    }

    /// 全局同步凭据。
    pub fn load_sync_secrets(&self) -> Result<SyncSecretsDto, WriterError> {
        self.api.load_sync_secrets()
    }

    pub fn save_sync_secrets(&self, secrets: SyncSecretsDto) -> Result<bool, WriterError> {
        self.api.save_sync_secrets(secrets)
    }

    /// Project target 同步状态。
    pub fn load_sync_state(&self, project_id: String) -> Result<SyncStateDto, WriterError> {
        self.api.load_sync_state(&project_id)
    }

    /// 检查同步能力——综合全局 config 和 secrets 判断是否可执行全量同步。
    pub fn get_sync_capability(&self) -> Result<SyncCapabilityDto, WriterError> {
        self.api.get_sync_capability()
    }
}
