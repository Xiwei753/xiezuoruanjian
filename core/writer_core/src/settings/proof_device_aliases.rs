//! User-supplied proof display names, independent of device identity and proof facts.

use std::{
    collections::BTreeMap,
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::{Error, Result};

pub(crate) const DIRECTORY: &str = "settings/proof-device-aliases";

#[derive(Serialize, Deserialize, PartialEq, Eq)]
struct AliasRecord {
    // A null record synchronizes a reset, including from a device that has not
    // yet seen another device's previous name. It is not a proof tombstone.
    name: Option<String>,
}

fn valid_device_id(device_id: &str) -> bool {
    !device_id.is_empty()
        && device_id.len() <= 128
        && device_id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
}

fn device_id_from_filename(name: &str) -> Option<&str> {
    let id = name.strip_prefix("device-")?.strip_suffix(".json")?;
    valid_device_id(id).then_some(id)
}

pub(crate) fn is_record_path(path: &str) -> bool {
    path.strip_prefix(DIRECTORY)
        .and_then(|path| path.strip_prefix('/'))
        .and_then(device_id_from_filename)
        .is_some()
}

fn record_path(device_id: &str) -> PathBuf {
    PathBuf::from(DIRECTORY).join(format!("device-{device_id}.json"))
}

fn read_record(path: &Path) -> Result<Option<AliasRecord>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(serde_json::from_slice(&bytes)?)),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err.into()),
    }
}

/// Replay only consults its originating devices; an unreadable display name
/// leaves that device unnamed without affecting proof playback.
pub(crate) fn load_selected<'a>(
    root: &Path,
    ids: impl Iterator<Item = &'a str>,
) -> BTreeMap<String, String> {
    let mut aliases = BTreeMap::new();
    for id in ids
        .filter(|id| valid_device_id(id))
        .collect::<std::collections::BTreeSet<_>>()
    {
        match read_record(&root.join(record_path(id))) {
            Ok(Some(AliasRecord { name: Some(name) })) => {
                aliases.insert(id.to_owned(), name);
            }
            Ok(_) => {}
            Err(err) => log::warn!("could not read proof device display alias: {err}"),
        }
    }
    aliases
}

pub(crate) fn load(root: &Path) -> Result<BTreeMap<String, String>> {
    let dir = root.join(DIRECTORY);
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(BTreeMap::new()),
        Err(err) => return Err(err.into()),
    };
    let mut aliases = BTreeMap::new();
    for entry in entries {
        let entry = entry?;
        let filename = entry.file_name();
        let Some(id) = filename.to_str().and_then(device_id_from_filename) else {
            continue;
        };
        if !entry.file_type()?.is_file() {
            continue;
        }
        let record: AliasRecord = serde_json::from_slice(&fs::read(entry.path())?)?;
        if let Some(name) = record.name {
            aliases.insert(id.to_owned(), name);
        }
    }
    Ok(aliases)
}

/// Called while the workspace write lock is held, returning only durable changes.
pub(crate) fn set(root: &Path, device_id: &str, alias: &str) -> Result<Option<PathBuf>> {
    if !valid_device_id(device_id) {
        return Err(Error::Other("Invalid proof device ID".into()));
    }
    let alias = alias.trim();
    let record = AliasRecord {
        name: (!alias.is_empty()).then(|| alias.to_owned()),
    };
    let rel = record_path(device_id);
    let path = root.join(&rel);
    match fs::read(&path) {
        Ok(bytes)
            if serde_json::from_slice::<AliasRecord>(&bytes).is_ok_and(|old| old == record) =>
        {
            return Ok(None);
        }
        Ok(_) => {}
        Err(err) if err.kind() == ErrorKind::NotFound => {}
        Err(err) => return Err(err.into()),
    }
    crate::storage::atomic_write_string(&path, &serde_json::to_string(&record)?)?;
    Ok(Some(rel))
}
