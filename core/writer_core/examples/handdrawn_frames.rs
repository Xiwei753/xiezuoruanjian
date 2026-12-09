//! Dump real Core frames for the isolated Qt render smoke test.
use std::path::PathBuf;
use std::{env, io};

use writer_core::handdrawn::ThemeStore;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let source = env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .ok_or_else(|| io::Error::other("pass a .sjart sample path"))?;
    let temp = tempfile::tempdir()?;
    let mut store = ThemeStore::open(temp.path())?;
    let state = store.import(source)?;
    store.set_animations_enabled(true)?;
    let duration = state
        .resources
        .iter()
        .find(|resource| resource.id == "icon.search" && resource.animated)
        .map(|resource| resource.duration_ms)
        .ok_or_else(|| io::Error::other("sample needs animated icon.search"))?;
    let frame = |time| store.frame("icon.search", time, false);
    let data = serde_json::json!({
        "initial": frame(Some(-1.0)),
        "mid": frame(Some(duration * 0.4)),
        "final": frame(Some(duration)),
        "static": frame(None),
        "accent": store.frame("icon.add", None, false),
        "missing": store.frame("icon.unknown", None, false)
    });
    println!("{}", serde_json::to_string(&data)?);
    Ok(())
}
