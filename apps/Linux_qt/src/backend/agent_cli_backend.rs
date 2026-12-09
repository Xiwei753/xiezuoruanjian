// =============================================================================
// agent_cli_backend.rs — Agent CLI 管理的 QObject 后端
// =============================================================================
//
// Issue #1014：扫描在后台 worker 线程进行，一次扫描只发布一个带 generation
// 的快照；旧扫描迟到的结果不能覆盖新扫描。QML 只读取 JSON 快照并通过显式
// 方法选择 Agent / 导入路径 / 打开文档与登录。
//
// Issue #1072：本对象已迁到 CXX-Qt。属性用 `#[qproperty]` 声明，QML 里的
// 属性名保持原来的 snake_case（`inventory_json` 等），通知信号随之变成
// `<属性名>Changed`（如 `inventory_jsonChanged`）。
// =============================================================================

use core::pin::Pin;
use cxx_qt::{CxxQtType, Threading};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};

use crate::agent_cli::{self, AgentCliPreferences, AgentInstallation, AgentInventory, ScanOutcome};

struct ScanResult {
    generation: u64,
    outcome: Option<ScanOutcome>,
    error: Option<String>,
}

enum ScanCommand {
    Refresh {
        generation: u64,
        reply: Box<dyn FnOnce(ScanResult) + Send>,
    },
    Shutdown,
}

/// 手动添加的 CLI 路径是否可执行。
///
/// Windows 的 npm/pipx shim 是 `.cmd` / `.bat`，没有 Unix 执行位；
/// 只看文件存在，真正的启动由 `Command`/PATHEXT 处理。
fn is_executable_path(path: &std::path::Path) -> bool {
    if !path.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        path.metadata()
            .map(|metadata| metadata.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        true
    }
}

struct AgentCliBridge {
    tx: Mutex<Option<Sender<ScanCommand>>>,
    generation: Arc<AtomicU64>,
}

impl AgentCliBridge {
    fn new() -> Self {
        let (tx, rx) = mpsc::channel::<ScanCommand>();
        let spawn_result = std::thread::Builder::new()
            .name("linux-qt-agent-cli-scan".to_string())
            .spawn(move || worker_loop(rx));
        if let Err(error) = spawn_result {
            log::error!("failed to start Agent CLI scan worker: {error}");
        }
        Self {
            tx: Mutex::new(Some(tx)),
            generation: Arc::new(AtomicU64::new(0)),
        }
    }

    fn begin_scan(
        &self,
        reply: Box<dyn FnOnce(ScanResult) + Send>,
    ) -> Option<(u64, Result<(), String>)> {
        let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        let send_result = match self.tx.lock() {
            Ok(guard) => guard
                .as_ref()
                .ok_or_else(|| "Agent CLI 扫描线程已退出".to_string())
                .and_then(|tx| {
                    tx.send(ScanCommand::Refresh { generation, reply })
                        .map_err(|_| "Agent CLI 扫描线程已退出".to_string())
                }),
            Err(poisoned) => poisoned
                .into_inner()
                .as_ref()
                .ok_or_else(|| "Agent CLI 扫描线程已退出".to_string())
                .and_then(|tx| {
                    tx.send(ScanCommand::Refresh { generation, reply })
                        .map_err(|_| "Agent CLI 扫描线程已退出".to_string())
                }),
        };
        Some((generation, send_result))
    }

    fn is_current(&self, generation: u64) -> bool {
        self.generation.load(Ordering::SeqCst) == generation
    }
}

impl Drop for AgentCliBridge {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.tx.lock() {
            if let Some(tx) = guard.take() {
                let _ = tx.send(ScanCommand::Shutdown);
            }
        }
    }
}

fn worker_loop(receiver: mpsc::Receiver<ScanCommand>) {
    while let Ok(command) = receiver.recv() {
        match command {
            ScanCommand::Refresh { generation, reply } => {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    agent_cli::scan(generation)
                }));
                let reply_result = match result {
                    Ok(outcome) => ScanResult {
                        generation,
                        outcome: Some(outcome),
                        error: None,
                    },
                    Err(_) => ScanResult {
                        generation,
                        outcome: None,
                        error: Some("Agent CLI 扫描异常终止".to_string()),
                    },
                };
                reply(reply_result);
            }
            ScanCommand::Shutdown => break,
        }
    }
}

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    #[namespace = "rust::cxxqtlib1"]
    unsafe extern "C++" {
        include!("cxx-qt-lib/common.h");
        #[rust_name = "agent_cli_backend_new"]
        fn make_unique() -> UniquePtr<AgentCliBackend>;
    }

    extern "RustQt" {
        #[qobject]
        // Issue #1072 评论 B6：通知信号固定成迁移前的名字，QML 的
        // `onInventory_changed` 等 handler 保持原样。自定义 READ/NOTIFY 时
        // 必须同时声明 READ 函数，getter 直接返回属性字段。
        #[qproperty(QString, inventory_json, READ = inventory_json, WRITE = set_inventory_json, NOTIFY = inventory_changed)]
        #[qproperty(bool, scanning, READ = scanning, WRITE = set_scanning, NOTIFY = scanning_changed)]
        #[qproperty(QString, selected_agent_id, READ = selected_agent_id, WRITE = set_selected_agent_id, NOTIFY = selected_agent_changed)]
        #[qproperty(QString, selected_launch_path, READ = selected_launch_path, WRITE = set_selected_launch_path, NOTIFY = selected_agent_changed)]
        #[qproperty(QString, last_error, READ = last_error, WRITE = set_last_error, NOTIFY = last_error_changed)]
        type AgentCliBackend = super::AgentCliBackendRust;

        fn inventory_json(self: &AgentCliBackend) -> QString;

        fn scanning(self: &AgentCliBackend) -> bool;

        fn selected_agent_id(self: &AgentCliBackend) -> QString;

        fn selected_launch_path(self: &AgentCliBackend) -> QString;

        fn last_error(self: &AgentCliBackend) -> QString;

        fn set_inventory_json(self: Pin<&mut AgentCliBackend>, value: QString);

        fn set_scanning(self: Pin<&mut AgentCliBackend>, value: bool);

        fn set_selected_agent_id(self: Pin<&mut AgentCliBackend>, value: QString);

        fn set_selected_launch_path(self: Pin<&mut AgentCliBackend>, value: QString);

        fn set_last_error(self: Pin<&mut AgentCliBackend>, value: QString);

        #[qsignal]
        #[cxx_name = "inventory_changed"]
        fn inventory_changed(self: Pin<&mut AgentCliBackend>);

        #[qsignal]
        #[cxx_name = "scanning_changed"]
        fn scanning_changed(self: Pin<&mut AgentCliBackend>);

        #[qsignal]
        #[cxx_name = "selected_agent_changed"]
        fn selected_agent_changed(self: Pin<&mut AgentCliBackend>);

        #[qsignal]
        #[cxx_name = "last_error_changed"]
        fn last_error_changed(self: Pin<&mut AgentCliBackend>);

        #[qinvokable]
        fn refresh_inventory(self: Pin<&mut AgentCliBackend>);

        #[qinvokable]
        fn select_agent(self: Pin<&mut AgentCliBackend>, agent_id: QString, launch_path: QString);

        #[qinvokable]
        fn add_custom_executable(self: Pin<&mut AgentCliBackend>, path: QString);

        #[qinvokable]
        fn open_terminal(self: Pin<&mut AgentCliBackend>);

        #[qinvokable]
        fn open_agent_docs(self: Pin<&mut AgentCliBackend>, agent_id: QString);

        #[qinvokable]
        fn open_agent_login(self: Pin<&mut AgentCliBackend>, agent_id: QString);
    }

    impl cxx_qt::Threading for AgentCliBackend {}
}

/// QML 可见的 Agent CLI 后端在 Rust 侧的状态。
///
/// 五个 `#[qproperty]` 字段既是属性存储也是 Rust 读入口；读属性用
/// `self.rust().xxx`，改属性一律走生成的 `set_xxx`，否则 QML 收不到通知。
pub struct AgentCliBackendRust {
    inventory_json: qobject::QString,
    scanning: bool,
    selected_agent_id: qobject::QString,
    selected_launch_path: qobject::QString,
    last_error: qobject::QString,
    bridge: Arc<AgentCliBridge>,
    inventory: AgentInventory,
    preferences: AgentCliPreferences,
}

impl Default for AgentCliBackendRust {
    fn default() -> Self {
        let preferences = agent_cli::preferences::load();
        let inventory = AgentInventory::empty(0);
        let inventory_json = serde_json::to_string(&inventory).unwrap_or_else(|_| "{}".to_string());
        Self {
            inventory_json: inventory_json.into(),
            scanning: false,
            selected_agent_id: preferences.selected_agent_id.clone().into(),
            selected_launch_path: preferences.selected_launch_path.clone().into(),
            last_error: qobject::QString::default(),
            bridge: Arc::new(AgentCliBridge::new()),
            inventory,
            preferences,
        }
    }
}

/// 构造 QML 上下文属性用的后端实例。
pub(crate) fn new_backend() -> cxx::UniquePtr<qobject::AgentCliBackend> {
    qobject::agent_cli_backend_new()
}

impl qobject::AgentCliBackend {
    // Issue #1072 评论 B6：属性的 READ 直读字段，属性值仍由生成的 setter
    // 写入并发 old-name 通知信号。
    fn inventory_json(&self) -> qobject::QString {
        self.rust().inventory_json.clone()
    }

    fn scanning(&self) -> bool {
        self.rust().scanning
    }

    fn selected_agent_id(&self) -> qobject::QString {
        self.rust().selected_agent_id.clone()
    }

    fn selected_launch_path(&self) -> qobject::QString {
        self.rust().selected_launch_path.clone()
    }

    fn last_error(&self) -> qobject::QString {
        self.rust().last_error.clone()
    }

    /// 属性的 WRITE 端：写字段后发 old-name 通知信号（自定义 WRITE 时
    /// cxx-qt 不生成 setter，通知要自己发）。
    fn set_inventory_json(mut self: Pin<&mut Self>, value: qobject::QString) {
        self.as_mut().rust_mut().inventory_json = value;
        self.as_mut().inventory_changed();
    }

    fn set_scanning(mut self: Pin<&mut Self>, value: bool) {
        self.as_mut().rust_mut().scanning = value;
        self.as_mut().scanning_changed();
    }

    fn set_selected_agent_id(mut self: Pin<&mut Self>, value: qobject::QString) {
        self.as_mut().rust_mut().selected_agent_id = value;
        self.as_mut().selected_agent_changed();
    }

    fn set_selected_launch_path(mut self: Pin<&mut Self>, value: qobject::QString) {
        self.as_mut().rust_mut().selected_launch_path = value;
        self.as_mut().selected_agent_changed();
    }

    fn set_last_error(mut self: Pin<&mut Self>, value: qobject::QString) {
        self.as_mut().rust_mut().last_error = value;
        self.as_mut().last_error_changed();
    }

    /// 改 last_error 属性；空串与相同值不重复发通知。
    fn update_last_error(mut self: Pin<&mut Self>, message: String) {
        if String::from(self.rust().last_error.clone()) == message {
            return;
        }
        self.as_mut().set_last_error(message.into());
    }

    fn set_scanning_property(mut self: Pin<&mut Self>, scanning: bool) {
        if self.rust().scanning == scanning {
            return;
        }
        self.as_mut().set_scanning(scanning);
    }

    fn refresh_inventory(mut self: Pin<&mut Self>) {
        let qt_thread = self.qt_thread();
        let callback = move |result: ScanResult| {
            // QObject 已销毁时 queue() 返回错误，直接丢弃。
            // Issue #1072 评论 C9：QObject 已销毁时 queue() 返回 Err，记录后丢弃。
            if qt_thread
                .queue(move |mut obj| obj.apply_scan(result))
                .is_err()
            {
                log::debug!("agent cli scan result dropped: QObject already destroyed");
            }
        };
        self.as_mut().set_scanning_property(true);
        let scan_result = { self.rust().bridge.begin_scan(Box::new(callback)) };
        match scan_result {
            Some((_generation, Ok(()))) => {}
            Some((_generation, Err(error))) => {
                self.as_mut().set_scanning_property(false);
                self.as_mut().update_last_error(error);
            }
            None => {
                self.as_mut().set_scanning_property(false);
                self.as_mut()
                    .update_last_error("Agent CLI 扫描线程不可用".to_string());
            }
        }
    }

    fn apply_scan(mut self: Pin<&mut Self>, result: ScanResult) {
        if !self.rust().bridge.is_current(result.generation) {
            // 更新的扫描已经开始；这次结果不能覆盖它。
            return;
        }
        let Some(outcome) = result.outcome else {
            if let Some(error) = result.error {
                self.as_mut().set_scanning_property(false);
                self.as_mut().update_last_error(error);
            }
            return;
        };

        let ScanOutcome {
            inventory,
            preferences: _,
        } = outcome;
        let selected = choose_selection(
            &inventory,
            &String::from(self.rust().selected_agent_id.clone()),
            &String::from(self.rust().selected_launch_path.clone()),
            &self.rust().preferences.selected_agent_id,
            &self.rust().preferences.selected_launch_path,
        );
        let mut error = String::new();
        let selection_changed = String::from(self.rust().selected_agent_id.clone()) != selected.0
            || String::from(self.rust().selected_launch_path.clone()) != selected.1;
        if selection_changed {
            self.as_mut()
                .set_selected_agent_id(selected.0.clone().into());
            self.as_mut()
                .set_selected_launch_path(selected.1.clone().into());
            {
                let mut rust = self.as_mut().rust_mut();
                rust.preferences.selected_agent_id = selected.0;
                rust.preferences.selected_launch_path = selected.1;
                if let Err(save_error) = agent_cli::preferences::save(&rust.preferences) {
                    error = save_error;
                }
            }
        }

        let inventory_json = serde_json::to_string(&inventory).unwrap_or_else(|_| "{}".to_string());
        {
            let mut rust = self.as_mut().rust_mut();
            rust.inventory = inventory;
        }
        self.as_mut().set_inventory_json(inventory_json.into());
        self.as_mut().update_last_error(error);
        self.as_mut().set_scanning_property(false);
    }

    fn select_agent(
        mut self: Pin<&mut Self>,
        agent_id: qobject::QString,
        launch_path: qobject::QString,
    ) {
        let agent_id = String::from(agent_id);
        let launch_path = String::from(launch_path);
        let Some(installation) = self.rust().inventory.find_installation(&agent_id) else {
            self.as_mut()
                .update_last_error("只能选择本机已经检测到的 Agent".to_string());
            return;
        };
        let Some(candidate) = installation
            .candidates
            .iter()
            .find(|candidate| candidate.executable.launch_path == launch_path)
        else {
            self.as_mut()
                .update_last_error("所选启动路径不属于该 Agent 的本机安装".to_string());
            return;
        };
        if !candidate.probe.is_supported() {
            let message = candidate
                .probe
                .error
                .clone()
                .unwrap_or_else(|| "该 Agent 安装的版本不兼容".to_string());
            self.as_mut().update_last_error(message);
            return;
        }
        if String::from(self.rust().selected_agent_id.clone()) == agent_id
            && String::from(self.rust().selected_launch_path.clone()) == launch_path
        {
            return;
        }
        let selected_id = agent_id.clone();
        self.as_mut().set_selected_agent_id(agent_id.clone().into());
        self.as_mut()
            .set_selected_launch_path(launch_path.clone().into());
        let error = {
            let mut rust = self.as_mut().rust_mut();
            rust.preferences.selected_agent_id = agent_id;
            rust.preferences.selected_launch_path = launch_path.clone();
            if let Some(installation) = rust
                .inventory
                .installed
                .iter_mut()
                .find(|installation| installation.descriptor.id == selected_id)
            {
                installation.selected_launch_path = launch_path;
            }
            let inventory_json =
                serde_json::to_string(&rust.inventory).unwrap_or_else(|_| "{}".to_string());
            (
                inventory_json,
                agent_cli::preferences::save(&rust.preferences),
            )
        };
        self.as_mut().set_inventory_json(error.0.into());
        match error.1 {
            Err(save_error) => self.as_mut().update_last_error(save_error),
            Ok(()) => self.as_mut().update_last_error(String::new()),
        }
    }

    fn add_custom_executable(mut self: Pin<&mut Self>, path: qobject::QString) {
        let path = String::from(path);
        if path.is_empty() {
            self.as_mut()
                .update_last_error("可执行文件路径为空".to_string());
            return;
        }
        // 只规范化为绝对路径，不解析符号链接：npm/pipx/cargo 的 shim 往往
        // 必须通过自身路径启动，canonical target 只应在发现阶段用于去重。
        let path = std::path::absolute(&path).unwrap_or_else(|_| std::path::PathBuf::from(&path));
        if !is_executable_path(&path) {
            self.as_mut()
                .update_last_error(format!("可执行文件不存在或不可执行：{}", path.display()));
            return;
        }
        let path = path.to_string_lossy().into_owned();
        let save_error = {
            let mut rust = self.as_mut().rust_mut();
            if rust.preferences.custom_executables.contains(&path) {
                None
            } else {
                rust.preferences.custom_executables.push(path);
                agent_cli::preferences::save(&rust.preferences).err()
            }
        };
        if let Some(error) = save_error {
            self.as_mut().update_last_error(error);
            return;
        }
        self.as_mut().update_last_error(String::new());
        self.refresh_inventory();
    }

    /// 打开一个位于用户 HOME 的普通终端。外部 TUI 由用户自行启动，
    /// 素笺不注入工作区路径、不执行 OpenCode/Codex，也不创建新会话。
    fn open_terminal(mut self: Pin<&mut Self>) {
        match super::desktop_integration::open_terminal() {
            Ok(()) => self.as_mut().update_last_error(String::new()),
            Err(error) => self.as_mut().update_last_error(error),
        }
    }

    fn open_agent_docs(mut self: Pin<&mut Self>, agent_id: qobject::QString) {
        let agent_id = String::from(agent_id);
        let url = self
            .rust()
            .inventory
            .find_installation(&agent_id)
            .map(|installation| &installation.descriptor)
            .and_then(|descriptor| {
                descriptor
                    .docs_url
                    .clone()
                    .or_else(|| descriptor.website.clone())
                    .or_else(|| descriptor.repository.clone())
            });
        let Some(url) = url else {
            self.as_mut()
                .update_last_error("该 Agent 没有声明文档地址".to_string());
            return;
        };
        match super::desktop_integration::open_url(&url) {
            Ok(()) => self.as_mut().update_last_error(String::new()),
            Err(error) => self.as_mut().update_last_error(error),
        }
    }

    fn open_agent_login(mut self: Pin<&mut Self>, agent_id: qobject::QString) {
        let agent_id = String::from(agent_id);
        let Some(installation) = self.rust().inventory.find_installation(&agent_id) else {
            self.as_mut()
                .update_last_error("该 Agent 尚未安装到本机".to_string());
            return;
        };
        let launch_path = if installation.selected_launch_path.is_empty() {
            installation
                .candidates
                .first()
                .map(|candidate| candidate.executable.launch_path.clone())
                .unwrap_or_default()
        } else {
            installation.selected_launch_path.clone()
        };
        if launch_path.is_empty() {
            self.as_mut()
                .update_last_error("该 Agent 没有可用的启动路径".to_string());
            return;
        }
        let login_args = installation.descriptor.login_args.clone();
        match super::desktop_integration::open_agent_login(&launch_path, &login_args) {
            Ok(()) => self.as_mut().update_last_error(String::new()),
            Err(error) => self.as_mut().update_last_error(error),
        }
    }
}

fn choose_selection(
    inventory: &AgentInventory,
    current_id: &str,
    current_path: &str,
    preferred_id: &str,
    preferred_path: &str,
) -> (String, String) {
    for (agent_id, launch_path) in [(current_id, current_path), (preferred_id, preferred_path)] {
        if agent_id.is_empty() {
            continue;
        }
        let Some(installation) = inventory.find_installation(agent_id) else {
            continue;
        };
        // 只有探测确认兼容的候选才能成为实际选择；OpenCode 的 1.x/未确认
        // 版本在 inventory 中已进入 rejected，这里仍防御性过滤一次。
        let path = if installation.candidates.iter().any(|candidate| {
            candidate.executable.launch_path == launch_path && candidate.probe.is_supported()
        }) {
            launch_path.to_string()
        } else {
            installation
                .candidates
                .iter()
                .find(|candidate| candidate.probe.is_supported())
                .map(|candidate| candidate.executable.launch_path.clone())
                .unwrap_or_default()
        };
        if !path.is_empty() {
            return (agent_id.to_string(), path);
        }
    }
    inventory
        .installed
        .iter()
        .find_map(|installation: &AgentInstallation| {
            installation
                .candidates
                .iter()
                .find(|candidate| candidate.probe.is_supported())
                .map(|candidate| {
                    (
                        installation.descriptor.id.clone(),
                        candidate.executable.launch_path.clone(),
                    )
                })
        })
        .unwrap_or_default()
}
