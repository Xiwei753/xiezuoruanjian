use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::package::{Frame, Package, ResourceInfo, ThemeError, MAX_BYTES};
use crate::storage::atomic_write_bytes;

const FILE_NAME: &str = "sujian-handdrawn-theme.json";
const MAX_STATE_BYTES: u64 = 2 * MAX_BYTES;

#[derive(Clone, Debug, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ThemeState {
    pub enabled: bool,
    pub animations_enabled: bool,
    pub name: Option<String>,
    pub resources: Vec<ResourceInfo>,
}

#[derive(Deserialize, Serialize)]
struct SavedTheme {
    enabled: bool,
    #[serde(default)]
    animations_enabled: bool,
    package: Option<Package>,
}

/// One app-private theme slot. The active package and its semantic-ID index
/// are decoded once; failed replacements leave both memory and disk intact.
pub struct ThemeStore {
    path: PathBuf,
    saved: SavedTheme,
    index: HashMap<String, usize>,
}

impl ThemeStore {
    /// Starts a new in-memory session without deleting anything on disk.
    pub fn empty(root: impl AsRef<Path>) -> Self {
        Self {
            path: root.as_ref().join(FILE_NAME),
            saved: SavedTheme {
                enabled: false,
                animations_enabled: false,
                package: None,
            },
            index: HashMap::new(),
        }
    }

    /// Opens the active theme, returning an empty slot on first use.
    pub fn open(root: impl AsRef<Path>) -> Result<Self, ThemeError> {
        let mut store = Self::empty(root);
        let file = match File::open(&store.path) {
            Ok(file) => file,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(store),
            Err(error) => return Err(error.into()),
        };
        let saved: SavedTheme = json_from_file(file, MAX_STATE_BYTES)?;
        if let Some(package) = &saved.package {
            store.index = package.validate()?;
        }
        store.saved = saved;
        Ok(store)
    }

    /// Copies a fully validated external package into app-private storage.
    pub fn import(&mut self, source: impl AsRef<Path>) -> Result<ThemeState, ThemeError> {
        let package: Package = json_from_file(File::open(source)?, MAX_BYTES)?;
        let index = package.validate()?;
        let candidate = SavedTheme {
            enabled: true,
            animations_enabled: self.saved.animations_enabled,
            package: Some(package),
        };
        write_theme(&self.path, &candidate)?;
        self.saved = candidate;
        self.index = index;
        Ok(self.state())
    }

    pub fn set_enabled(&mut self, enabled: bool) -> Result<ThemeState, ThemeError> {
        self.set_preferences(enabled, self.saved.animations_enabled)
    }

    /// Controls motion in live UI, independently of explicit settings preview.
    pub fn set_animations_enabled(&mut self, enabled: bool) -> Result<ThemeState, ThemeError> {
        self.set_preferences(self.saved.enabled, enabled)
    }

    fn set_preferences(
        &mut self,
        enabled: bool,
        animations_enabled: bool,
    ) -> Result<ThemeState, ThemeError> {
        let installed = self.saved.package.is_some();
        let requested = (enabled && installed, animations_enabled && installed);
        let previous = (self.saved.enabled, self.saved.animations_enabled);
        if requested != previous {
            (self.saved.enabled, self.saved.animations_enabled) = requested;
            if let Err(error) = write_theme(&self.path, &self.saved) {
                (self.saved.enabled, self.saved.animations_enabled) = previous;
                return Err(error);
            }
        }
        Ok(self.state())
    }

    /// Removes the installed theme and restores native rendering.
    pub fn reset(&mut self) -> Result<ThemeState, ThemeError> {
        match fs::remove_file(&self.path) {
            Ok(()) => (),
            Err(error) if error.kind() == ErrorKind::NotFound => (),
            Err(error) => return Err(error.into()),
        }
        self.saved = SavedTheme {
            enabled: false,
            animations_enabled: false,
            package: None,
        };
        self.index.clear();
        Ok(self.state())
    }

    pub fn state(&self) -> ThemeState {
        let Some(package) = &self.saved.package else {
            return ThemeState::default();
        };
        ThemeState {
            enabled: self.saved.enabled,
            animations_enabled: self.saved.animations_enabled,
            name: Some(package.name.clone()),
            resources: package
                .resources
                .iter()
                .map(super::package::Resource::info)
                .collect(),
        }
    }

    /// If no resource renders for this semantic ID, use the platform fallback.
    /// A preview bypasses disable without changing persistent state.
    pub fn frame(&self, id: &str, time_ms: Option<f32>, preview: bool) -> Option<Frame> {
        if !preview && !self.saved.enabled {
            return None;
        }
        let package = self.saved.package.as_ref()?;
        let &position = self.index.get(id)?;
        let time_ms = time_ms.filter(|_| preview || self.saved.animations_enabled);
        Some(package.resources.get(position)?.frame(time_ms))
    }
}

fn write_theme(path: &Path, state: &SavedTheme) -> Result<(), ThemeError> {
    let data = serde_json::to_vec(state)?;
    atomic_write_bytes(path, &data)?;
    Ok(())
}

fn json_from_file<T: serde::de::DeserializeOwned>(file: File, max: u64) -> Result<T, ThemeError> {
    let mut data = Vec::new();
    file.take(max + 1).read_to_end(&mut data)?;
    if u64::try_from(data.len()).unwrap_or(u64::MAX) > max {
        return Err(ThemeError::Invalid("theme file exceeds size limit"));
    }
    Ok(serde_json::from_slice(&data)?)
}
