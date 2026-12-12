//! # Agent 运行时 QObject 后端
//!
//! Issue #1016：QML 只与本对象交互。会话历史读写走 Core，进程/协议状态由
//! [`AgentSessionManager`] 在后台线程管理。选中 Agent 仍由 `AgentCliBackend`
//! 维护，本对象通过 `set_agent()` 接收同一份选择。
//!
//! 结构（同目录子模块）：
//! - [`state`]：属性读取、状态记账与运行时关闭；
//! - [`conversation`]：会话列表与当前会话生命周期；
//! - [`agent_selection`]：Agent 目录/选择与启动上下文；
//! - [`model_catalog`]：模型目录探测与选择；
//! - [`mcp_scope`]：MCP 作用域、连接状态与接入配置；
//! - [`turn`]：轮次发送、取消、权限答复与用量；
//! - [`events`]：运行时事件落库、Qt 线程回投与 `new_backend` 的线程接线；
//! - [`qml_api`]：QML 属性/可调用方法包装与 pending 信号 flush。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use core::pin::Pin;
use cxx_qt::CxxQtType;

use crate::agent_cli::{AgentInstallation, AgentInventory};
use crate::agent_runtime::events::executor_identity;
use crate::agent_runtime::model_catalog::ModelProbeResult;
use crate::agent_runtime::{
    agent_working_dir, bind_current_project, AgentEvent, AgentHistoryMessage, AgentLaunchContext,
    AgentModelInfo, AgentPromptRequest, AgentSessionManager, CancelOutcome, CloseReason, EventSink,
    McpScope, McpServerLaunch, RuntimeEvent, TurnStopReason, ADAPTER_VERSION,
};
use crate::backend::AppRef;
use writer_core::agent::{
    AgentConversation, AgentConversationStatus, AgentMessagePart, AgentToolEvent, AgentTurnStatus,
};
use writer_core::writing_stats::{stable_event_id, AiUsageDirection, AiUsageEvent};

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn turn_text_chars(text: &str) -> u32 {
    u32::try_from(text.chars().count()).unwrap_or(u32::MAX)
}

fn assistant_visible_text(turn: &writer_core::agent::AgentTurn) -> String {
    turn.assistant_parts
        .iter()
        .filter_map(|part| match part {
            AgentMessagePart::Text { text } => Some(text.as_str()),
            AgentMessagePart::Reasoning { .. } => None,
        })
        .collect::<Vec<_>>()
        .join("")
}

/// 取出已完成轮次中真实的用户/助手消息。`after_turn_id` 是上一轮已经
/// 同步进当前原生会话的位置；只有原生恢复失败时才从零开始补全。
fn history_messages(
    conversation: &AgentConversation,
    after_turn_id: Option<&str>,
) -> Vec<AgentHistoryMessage> {
    let start = after_turn_id
        .and_then(|turn_id| {
            conversation
                .turns
                .iter()
                .position(|turn| turn.id == turn_id)
        })
        .map(|index| index + 1)
        .unwrap_or(0);
    let mut messages = Vec::new();
    for turn in conversation.turns.iter().skip(start) {
        if turn.status != AgentTurnStatus::Completed || turn.user_message.trim().is_empty() {
            continue;
        }
        let assistant = assistant_visible_text(turn);
        if assistant.trim().is_empty() {
            continue;
        }
        messages.push(AgentHistoryMessage {
            role: "user".to_string(),
            text: turn.user_message.clone(),
        });
        messages.push(AgentHistoryMessage {
            role: "assistant".to_string(),
            text: assistant,
        });
    }
    messages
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
        #[rust_name = "agent_runtime_backend_new"]
        fn make_unique() -> UniquePtr<AgentRuntimeBackend>;
    }

    extern "RustQt" {
        // Issue #1072：13 个属性全部只读（QML 不写），用自定义 READ 直接从
        // 业务状态算，不再缓存一份 _value；信号名沿用迁移前的 snake_case。
        #[qobject]
        #[qproperty(QString, conversation_json, READ = conversation_json, NOTIFY = conversation_changed)]
        #[qproperty(QString, conversations_json, READ = conversations_json, NOTIFY = conversations_changed)]
        #[qproperty(QString, current_conversation_id, READ = current_conversation_id, NOTIFY = conversation_changed)]
        #[qproperty(QString, current_agent_id, READ = current_agent_id, NOTIFY = agent_changed)]
        #[qproperty(QString, current_model, READ = current_model, NOTIFY = models_changed)]
        #[qproperty(QString, models_json, READ = models_json, NOTIFY = models_changed)]
        #[qproperty(QString, models_state, READ = models_state, NOTIFY = models_changed)]
        #[qproperty(QString, models_error, READ = models_error, NOTIFY = models_changed)]
        #[qproperty(bool, running, READ = running, NOTIFY = running_changed)]
        #[qproperty(QString, status_text, READ = status_text, NOTIFY = status_changed)]
        #[qproperty(QString, last_error, READ = last_error, NOTIFY = last_error_changed)]
        #[qproperty(QString, permission_json, READ = permission_json, NOTIFY = permission_changed)]
        #[qproperty(QString, mcp_status_json, READ = mcp_status_json, NOTIFY = mcp_status_changed)]
        type AgentRuntimeBackend = super::AgentRuntimeBackendRust;

        fn conversation_json(self: &AgentRuntimeBackend) -> QString;
        fn conversations_json(self: &AgentRuntimeBackend) -> QString;
        fn current_conversation_id(self: &AgentRuntimeBackend) -> QString;
        fn current_agent_id(self: &AgentRuntimeBackend) -> QString;
        fn current_model(self: &AgentRuntimeBackend) -> QString;
        fn models_json(self: &AgentRuntimeBackend) -> QString;
        fn models_state(self: &AgentRuntimeBackend) -> QString;
        fn models_error(self: &AgentRuntimeBackend) -> QString;
        fn running(self: &AgentRuntimeBackend) -> bool;
        fn status_text(self: &AgentRuntimeBackend) -> QString;
        fn last_error(self: &AgentRuntimeBackend) -> QString;
        fn permission_json(self: &AgentRuntimeBackend) -> QString;
        fn mcp_status_json(self: &AgentRuntimeBackend) -> QString;

        #[qsignal]
        fn conversation_changed(self: Pin<&mut AgentRuntimeBackend>);
        #[qsignal]
        fn conversations_changed(self: Pin<&mut AgentRuntimeBackend>);
        /// 用户显式打开历史会话后发出；界面只在这时把 CLI 选择同步为会话
        /// 最后执行者，日常切换 CLI 不得被反向拉回。
        #[qsignal]
        fn conversation_opened(self: Pin<&mut AgentRuntimeBackend>);
        #[qsignal]
        fn agent_changed(self: Pin<&mut AgentRuntimeBackend>);
        #[qsignal]
        fn models_changed(self: Pin<&mut AgentRuntimeBackend>);
        #[qsignal]
        fn running_changed(self: Pin<&mut AgentRuntimeBackend>);
        #[qsignal]
        fn status_changed(self: Pin<&mut AgentRuntimeBackend>);
        #[qsignal]
        fn last_error_changed(self: Pin<&mut AgentRuntimeBackend>);
        #[qsignal]
        fn permission_changed(self: Pin<&mut AgentRuntimeBackend>);
        #[qsignal]
        fn mcp_status_changed(self: Pin<&mut AgentRuntimeBackend>);

        #[qinvokable]
        fn set_project(
            self: Pin<&mut AgentRuntimeBackend>,
            project_id: QString,
            project_title: QString,
        );

        #[qinvokable]
        fn set_scope(
            self: Pin<&mut AgentRuntimeBackend>,
            owner: QString,
            project_id: QString,
            project_title: QString,
            root_starmap_id: QString,
            active_starmap_id: QString,
            path_segments_json: QString,
            route_key: QString,
        );

        #[qinvokable]
        fn set_agent_catalog(self: Pin<&mut AgentRuntimeBackend>, inventory_json: QString);

        #[qinvokable]
        fn set_agent(
            self: Pin<&mut AgentRuntimeBackend>,
            agent_id: QString,
            agent_name: QString,
            launch_path: QString,
            protocol: QString,
            launch_args_json: QString,
        );

        #[qinvokable]
        fn switch_agent(
            self: Pin<&mut AgentRuntimeBackend>,
            agent_id: QString,
            agent_name: QString,
            launch_path: QString,
            protocol: QString,
            launch_args_json: QString,
        );

        #[qinvokable]
        fn new_conversation(self: Pin<&mut AgentRuntimeBackend>);

        #[qinvokable]
        fn refresh_conversations(self: Pin<&mut AgentRuntimeBackend>);

        #[qinvokable]
        fn open_conversation(self: Pin<&mut AgentRuntimeBackend>, conversation_id: QString);

        #[qinvokable]
        fn resume_conversation(self: Pin<&mut AgentRuntimeBackend>, conversation_id: QString);

        #[qinvokable]
        fn delete_conversation(self: Pin<&mut AgentRuntimeBackend>, conversation_id: QString);

        #[qinvokable]
        fn send_message(self: Pin<&mut AgentRuntimeBackend>, text: QString) -> bool;

        #[qinvokable]
        fn cancel_turn(self: Pin<&mut AgentRuntimeBackend>);

        #[qinvokable]
        fn choose_model(self: Pin<&mut AgentRuntimeBackend>, model: QString);

        #[qinvokable]
        fn refresh_models(self: Pin<&mut AgentRuntimeBackend>);

        #[qinvokable]
        fn respond_to_permission(
            self: Pin<&mut AgentRuntimeBackend>,
            request_id: QString,
            option_id: QString,
        );

        #[qinvokable]
        fn copy_mcp_config(self: Pin<&mut AgentRuntimeBackend>);

        #[qinvokable]
        fn clear_error(self: Pin<&mut AgentRuntimeBackend>);
    }

    impl cxx_qt::Threading for AgentRuntimeBackend {}
}

/// Issue #1072 C9：后台线程回投 Qt 主线程的出口。
///
/// CXX-Qt 下没有 `QPointer`；业务层只依赖这个 trait，Qt 侧实现用
/// `CxxQtThread::queue` 排队回主线程。单元测试等没有 Qt 线程的场合
/// dispatcher 为 None，后台结果直接丢弃。
pub(crate) trait AgentRuntimeDispatcher: Send + Sync {
    fn model_probe_done(&self, key: String, epoch: u64, result: Result<ModelProbeResult, String>);
    fn cancel_done(&self, turn_id: String, result: Result<CancelOutcome, String>);
    fn permission_done(&self, message: String);
    fn runtime_event(&self, event: RuntimeEvent);
}

/// 业务状态。QObject 层的属性和方法都是薄包装，读/写都落在这里。
pub struct AgentRuntimeBackendRust {
    app_ref: AppRef,
    runtime: Arc<Mutex<AgentSessionManager>>,
    /// 每次切换项目/Agent/会话或发送新轮次都递增；异步 shutdown 线程只有
    /// 在仍持有旧 epoch 时才允许关闭运行时，避免误杀随后新建的会话。
    runtime_epoch: Arc<AtomicU64>,
    /// 当前原生运行实例代次；只有最新代次的事件可以改动会话。
    runtime_generation: u64,

    project_id: String,
    project_title: String,
    /// 当前 AI 面板固定的 MCP 读写范围；换图后重建 broker，但 Core 对话不变。
    mcp_scope: McpScope,
    /// UI 是否显式下发过 MCP 范围。用于区分“尚未设置范围”和“明确没有作品”：
    /// 后者不能再用当前选中作品回填。
    mcp_scope_explicit: bool,
    /// 最近一次真正激活的 AI 工作区；后台实例不能冒充它改 scope。
    scope_owner: String,
    /// 当前正在执行的轮次属于哪个 AI 工作区；跨面板 scope 更新不得取消它。
    turn_owner: String,
    /// 本轮工具成功/失败计数，仅用于轮次结束日志汇总。
    turn_tool_success: u32,
    turn_tool_failure: u32,
    agent_id: String,
    agent_name: String,
    launch_path: String,
    protocol: String,
    launch_args: Vec<String>,
    /// AgentCliBackend 最近一次扫描结果；恢复历史会话时按真实安装重新解析协议。
    agent_catalog: Vec<AgentInstallation>,
    model: Option<String>,
    /// 尚无 Core 会话可保存时，也按执行者记住用户刚选的模型。
    model_preferences: HashMap<String, Option<String>>,
    available_models: Vec<AgentModelInfo>,
    /// 按“Agent ID + 真实启动路径”缓存协议返回过的模型目录。切换回来时
    /// 先显示缓存，再在后台刷新，绝不把上一个 Agent 的列表留在界面上。
    model_cache: HashMap<String, Vec<AgentModelInfo>>,
    models_state_value: String,
    models_error_value: String,
    /// 已为哪一份 Agent 选择完成过独立模型目录探测。
    models_probed_for: String,
    /// 只允许最新一次模型探测更新选择器；旧探测的迟到结果直接丢弃。
    model_probe_epoch: Arc<AtomicU64>,
    conversation: Option<AgentConversation>,
    conversations: Vec<AgentConversation>,
    active_turn_id: String,
    ignored_turn_id: String,
    /// 用户已请求停止、正在等待 Agent 原生协议确认的 Core Turn。确认前
    /// 不得把轮次标成 Cancelled，也不得把 running 置 false。
    cancelling_turn_id: String,
    /// 流式增量累计到一定数量才落盘一次，避免每个 token 写盘。
    stream_events_since_persist: u32,
    running_value: bool,
    status_text_value: String,
    last_error_value: String,
    permission_json_value: String,
    mcp_status_json_value: String,
    // Issue #1072：CXX-Qt 生成的 setter 不在我们的控制范围，业务层直接发信号
    // 拿不到 Pin，统一记账成 pending，由包装层在方法末尾 flush。
    conversation_changed_pending: std::cell::Cell<bool>,
    conversations_changed_pending: std::cell::Cell<bool>,
    conversation_opened_pending: std::cell::Cell<bool>,
    agent_changed_pending: std::cell::Cell<bool>,
    models_changed_pending: std::cell::Cell<bool>,
    running_changed_pending: std::cell::Cell<bool>,
    status_changed_pending: std::cell::Cell<bool>,
    last_error_changed_pending: std::cell::Cell<bool>,
    permission_changed_pending: std::cell::Cell<bool>,
    mcp_status_changed_pending: std::cell::Cell<bool>,
    /// Qt 线程回投口；没有 Qt（单元测试）时为 None，后台结果直接丢弃。
    dispatcher: Option<std::sync::Arc<dyn AgentRuntimeDispatcher>>,
}

impl AgentRuntimeBackendRust {
    pub fn new(app_ref: AppRef) -> Self {
        Self {
            app_ref,
            runtime: Arc::new(Mutex::new(AgentSessionManager::new())),
            runtime_epoch: Arc::new(AtomicU64::new(0)),
            runtime_generation: 0,
            project_id: String::new(),
            project_title: String::new(),
            mcp_scope: McpScope::default(),
            mcp_scope_explicit: false,
            scope_owner: String::new(),
            turn_owner: String::new(),
            turn_tool_success: 0,
            turn_tool_failure: 0,
            agent_id: String::new(),
            agent_name: String::new(),
            launch_path: String::new(),
            protocol: String::new(),
            launch_args: Vec::new(),
            agent_catalog: Vec::new(),
            model: None,
            model_preferences: HashMap::new(),
            available_models: Vec::new(),
            model_cache: HashMap::new(),
            models_state_value: "none".to_string(),
            models_error_value: String::new(),
            models_probed_for: String::new(),
            model_probe_epoch: Arc::new(AtomicU64::new(0)),
            conversation: None,
            conversations: Vec::new(),
            active_turn_id: String::new(),
            ignored_turn_id: String::new(),
            cancelling_turn_id: String::new(),
            stream_events_since_persist: 0,
            running_value: false,
            status_text_value: "未开始会话".to_string(),
            last_error_value: String::new(),
            permission_json_value: "null".to_string(),
            mcp_status_json_value: "{}".to_string(),
            conversation_changed_pending: std::cell::Cell::new(false),
            conversations_changed_pending: std::cell::Cell::new(false),
            conversation_opened_pending: std::cell::Cell::new(false),
            agent_changed_pending: std::cell::Cell::new(false),
            models_changed_pending: std::cell::Cell::new(false),
            running_changed_pending: std::cell::Cell::new(false),
            status_changed_pending: std::cell::Cell::new(false),
            last_error_changed_pending: std::cell::Cell::new(false),
            permission_changed_pending: std::cell::Cell::new(false),
            mcp_status_changed_pending: std::cell::Cell::new(false),
            dispatcher: None,
        }
    }
}

/// 从 Rust 侧创建 QObject 并接上 Qt 线程回投口。
pub(crate) fn new_backend(app_ref: AppRef) -> cxx::UniquePtr<qobject::AgentRuntimeBackend> {
    let mut backend = qobject::agent_runtime_backend_new();
    {
        let mut pin = backend.pin_mut();
        let thread = cxx_qt::Threading::qt_thread(&*pin);
        pin.as_mut().rust_mut().app_ref = app_ref;
        pin.as_mut().rust_mut().dispatcher = Some(std::sync::Arc::new(
            events::QtAgentRuntimeDispatcher::new(thread),
        ));
    }
    backend
}

// 业务职责按同目录子模块拆分；桥接声明、业务状态结构与 QObject 创建保留在本文件。
mod agent_selection;
mod conversation;
mod events;
mod mcp_scope;
mod model_catalog;
mod qml_api;
mod state;
mod turn;
