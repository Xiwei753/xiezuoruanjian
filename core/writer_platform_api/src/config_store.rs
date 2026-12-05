pub trait ConfigStore: Send + Sync {
    fn load(&self) -> Result<Option<Vec<u8>>, String>;
    fn save(&self, bytes: &[u8]) -> Result<(), String>;
}

use std::fs;
use std::io::{ErrorKind, Write};
use std::path::PathBuf;

const CONFIG_FILE_NAME: &str = "app_config.json";

/// 文件后端在同目录同步临时文件，再原子替换配置，读者只会看到完整版本。
pub struct FileConfigStore {
    config_dir: PathBuf,
}

impl FileConfigStore {
    pub fn new(config_dir: PathBuf) -> Self {
        Self { config_dir }
    }

    pub fn config_file_path(&self) -> PathBuf {
        self.config_dir.join(CONFIG_FILE_NAME)
    }
}

impl ConfigStore for FileConfigStore {
    fn load(&self) -> Result<Option<Vec<u8>>, String> {
        match fs::read(self.config_file_path()) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.to_string()),
        }
    }

    fn save(&self, bytes: &[u8]) -> Result<(), String> {
        fs::create_dir_all(&self.config_dir).map_err(|e| e.to_string())?;
        let mut file = tempfile::Builder::new()
            .prefix("app_config-")
            .suffix(".tmp")
            .tempfile_in(&self.config_dir)
            .map_err(|e| e.to_string())?;
        file.write_all(bytes).map_err(|e| e.to_string())?;
        file.as_file().sync_all().map_err(|e| e.to_string())?;
        file.persist(self.config_file_path())
            .map_err(|e| e.error.to_string())?;
        Ok(())
    }
}
