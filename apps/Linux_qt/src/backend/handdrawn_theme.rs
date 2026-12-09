//! Device-private handdrawn theme storage for both shared Qt entry points.
use std::{
    path::PathBuf,
    pin::Pin,
    sync::{Mutex, OnceLock},
};

use cxx_qt::Threading;
use writer_core::handdrawn::ThemeStore;

use super::qobject::{QString, QUrl, SettingsBackend};

static THEME: OnceLock<Mutex<ThemeStore>> = OnceLock::new();

fn theme() -> &'static Mutex<ThemeStore> {
    THEME.get_or_init(|| {
        let root = writer_platform_linux::xdg_config_dir();
        Mutex::new(ThemeStore::open(&root).unwrap_or_else(|_| ThemeStore::empty(&root)))
    })
}

enum Operation {
    Import(PathBuf),
    Enable(bool),
    Animate(bool),
    Reset,
}

impl Operation {
    fn run(self) -> Result<(), String> {
        let mut store = theme()
            .lock()
            .map_err(|_| "Handdrawn theme unavailable".to_owned())?;
        match self {
            Self::Import(source) => store.import(source),
            Self::Enable(enabled) => store.set_enabled(enabled),
            Self::Animate(enabled) => store.set_animations_enabled(enabled),
            Self::Reset => store.reset(),
        }
        .map(|_| ())
        .map_err(|error| error.to_string())
    }
}

impl SettingsBackend {
    pub(super) fn handdrawn_state_json(&self) -> QString {
        theme()
            .lock()
            .ok()
            .and_then(|theme| serde_json::to_string(&theme.state()).ok())
            .unwrap_or_default()
            .into()
    }

    pub(super) fn handdrawn_frame_json(&self, id: QString, time_ms: f64, preview: bool) -> QString {
        let id = String::from(&id);
        let elapsed = (time_ms.is_finite() && time_ms >= 0.0).then_some(time_ms as f32);
        // A preview never stalls the GUI behind a package write.
        theme()
            .try_lock()
            .ok()
            .and_then(|theme| theme.frame(&id, elapsed, preview))
            .and_then(|frame| serde_json::to_string(&frame).ok())
            .unwrap_or_default()
            .into()
    }

    pub(super) fn update_handdrawn(
        mut self: Pin<&mut Self>,
        operation: QString,
        source: QUrl,
        enabled: bool,
    ) {
        let operation = match String::from(&operation).as_str() {
            "import" => source
                .to_local_file()
                .map(|path| Operation::Import(PathBuf::from(String::from(&path)))),
            "enable" => Some(Operation::Enable(enabled)),
            "animate" => Some(Operation::Animate(enabled)),
            "reset" => Some(Operation::Reset),
            _ => None,
        };
        let Some(operation) = operation else {
            self.as_mut()
                .handdrawn_updated("Invalid handdrawn theme request".into());
            return;
        };
        let thread = self.qt_thread();
        if let Err(error) = std::thread::Builder::new()
            .name("handdrawn-theme".into())
            .spawn(move || {
                let error = operation.run().err().unwrap_or_default();
                let _ = thread.queue(move |mut backend| {
                    backend.as_mut().handdrawn_updated(error.into());
                });
            })
        {
            self.as_mut().handdrawn_updated(error.to_string().into());
        }
    }
}
