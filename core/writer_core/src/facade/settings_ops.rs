use crate::error::Result;
use crate::settings::{self, DeviceInfo, LocalSettings, SyncableSettings};
use crate::storage::workspace_git::WorkspaceChangeSet;

impl super::WriterCore {
    pub fn load_local_settings(&self) -> Result<LocalSettings> {
        settings::load_local_settings(&self.app_data_root)
    }

    pub fn save_local_settings(&self, settings: &LocalSettings) -> Result<()> {
        settings::save_local_settings(&self.app_data_root, settings)
    }

    pub fn load_syncable_settings(&self) -> Result<SyncableSettings> {
        settings::load_syncable_settings(&self.app_data_root)
    }

    pub fn save_syncable_settings(&self, settings: &SyncableSettings) -> Result<()> {
        settings::save_syncable_settings(&self.app_data_root, settings)
    }

    //   settings 的 *_with_changes 转发，
    // 返回 WorkspaceChangeSet 供 API 层记录本地历史。

    /// 保存本地设置并返回变更集。
    pub fn save_local_settings_with_changes(
        &self,
        settings: &LocalSettings,
    ) -> Result<WorkspaceChangeSet> {
        settings::save_local_settings_with_changes(&self.app_data_root, settings)
    }

    /// 保存旧同步设置兼容文件并返回变更集；该文件不再进入同步扫描。
    pub fn save_syncable_settings_with_changes(
        &self,
        settings: &SyncableSettings,
    ) -> Result<WorkspaceChangeSet> {
        settings::save_syncable_settings_with_changes(&self.app_data_root, settings)
    }

    pub fn load_device_info(&self) -> Result<DeviceInfo> {
        settings::load_device_info(&self.app_data_root)
    }

    pub fn save_device_info(&self, info: &DeviceInfo) -> Result<()> {
        settings::save_device_info(&self.app_data_root, info)
    }

    pub fn ensure_device_info(
        &self,
        platform: &str,
        device_class: &str,
        preferred_device_id: Option<&str>,
    ) -> Result<DeviceInfo> {
        settings::ensure_device_info(
            &self.app_data_root,
            platform,
            device_class,
            preferred_device_id,
        )
    }

    pub fn list_registered_settings(&self) -> crate::settings_registry::SettingsRegistry {
        crate::settings_registry::SettingsRegistry::default_registry()
    }

    pub fn list_builtin_themes(&self) -> Vec<crate::settings::BuiltinTheme> {
        crate::settings::list_builtin_themes()
    }
}
