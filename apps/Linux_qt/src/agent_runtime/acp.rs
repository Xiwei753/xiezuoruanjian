//! ACP (Agent Client Protocol) stdio 适配器。
//!
//! 只按握手结果调用真实存在的能力：`initialize` 协商版本与认证方式，
//! `session/new` / `session/load` 建立或恢复会话，`session/prompt` 发送请求，
//! `session/update` 通知转成统一事件。MCP 作为 stdio server 配置随会话传递。
//!
//! ## 模块划分
//! 本文件保留会话建立（[`AcpAdapter::start`]）和轮次状态；模型配置的解析与
//! 发布在 [session_config](acp/session_config.rs)，`AgentAdapter` 的按轮次
//! 协议实现在 [adapter_impl](acp/adapter_impl.rs)。

use std::collections::{HashMap, HashSet};
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use serde_json::{json, Value};

use super::events::{
    json_text, json_value_text, AgentEvent, AgentLaunchContext, EventSink, PermissionOption,
    RuntimeEvent,
};
use super::rpc::{CloseReason, RpcClient};
use super::workspace_access::WorkspaceAccess;

mod adapter_impl;
mod session_config;

use self::session_config::{
    models_from_session, publish_model_options, redact_session_id, AcpSessionConfig,
};

/// ACP v1: a session permits only one foreground prompt. All cancellation and
/// permission state is protected by one lock so cancelling and permissions cannot race.
#[derive(Default)]
struct AcpTurnState {
    active_turn: String,
    queued_turns: HashSet<String>,
    skipped_turns: HashSet<String>,
    prompt_written: bool,
    cancel_requested: bool,
    cancel_notified: bool,
    pending_permissions: HashMap<String, i64>,
}

pub struct AcpAdapter {
    client: Arc<RpcClient>,
    session_id: Arc<Mutex<Option<String>>>,
    emit: EventSink,
    state: Arc<Mutex<AcpTurnState>>,
    agent_id: String,
    agent_name: String,
    /// 下一轮要使用的模型。模型切换不重建会话，只在 prompt 前同步给运行时。
    model: Option<String>,
    applied_model: Arc<Mutex<Option<String>>>,
    /// 原生会话声明的 model、effort、mode 配置快照；仅由会话协议更新。
    session_config: Arc<Mutex<Option<AcpSessionConfig>>>,
    /// 每次收到 config_option_update 的 currentValue 时递增，供切换请求
    /// 在响应缺少 currentValue 时等待真实确认。
    model_update_generation: Arc<AtomicU64>,
    history_restored: bool,
    /// Only one session/prompt at a time. This lock belongs to prompt workers,
    /// never to the AgentSessionManager lock, so cancel can run immediately.
    dispatch_lock: Arc<Mutex<()>>,
}

impl AcpAdapter {
    pub fn start(ctx: &AgentLaunchContext, emit: EventSink) -> Result<Self, String> {
        let session_id: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
        let state: Arc<Mutex<AcpTurnState>> = Arc::new(Mutex::new(AcpTurnState::default()));
        let applied_model: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
        let session_config: Arc<Mutex<Option<AcpSessionConfig>>> = Arc::new(Mutex::new(None));
        let model_update_generation: Arc<AtomicU64> = Arc::new(AtomicU64::new(0));
        // A Weak client avoids a cycle: RpcClient owns the reader handler.
        let handler_client: Arc<Mutex<Option<Weak<RpcClient>>>> = Arc::new(Mutex::new(None));
        let handler_emit = emit.clone();
        let handler_session = session_id.clone();
        let handler_state = state.clone();
        let handler_rpc = handler_client.clone();
        let handler_applied_model = applied_model.clone();
        let handler_session_config = session_config.clone();
        let handler_model_generation = model_update_generation.clone();
        let handler_provider_id = ctx.agent_id.clone();
        let handler_provider_name = ctx.agent_name.clone();
        let handler: Arc<dyn Fn(&str, Value) + Send + Sync> =
            Arc::new(move |method: &str, message: Value| {
                let params = message.get("params").cloned().unwrap_or_default();
                let core_turn_id = handler_state
                    .lock()
                    .map(|guard| guard.active_turn.clone())
                    .unwrap_or_default();
                match method {
                    "session/update" => {
                        let Some(update) = params.get("update") else {
                            return;
                        };
                        let update_kind = update
                            .get("sessionUpdate")
                            .and_then(Value::as_str)
                            .unwrap_or_default();
                        match update_kind {
                            "agent_message_chunk" => {
                                if let Some(text) = update
                                    .get("content")
                                    .and_then(|content| json_text(content, &["text"]))
                                {
                                    (handler_emit)(RuntimeEvent::turn(
                                        core_turn_id.clone(),
                                        "",
                                        AgentEvent::TextDelta { text },
                                    ));
                                }
                            }
                            "agent_thought_chunk" => {
                                if let Some(text) = update
                                    .get("content")
                                    .and_then(|content| json_text(content, &["text"]))
                                {
                                    (handler_emit)(RuntimeEvent::turn(
                                        core_turn_id.clone(),
                                        "",
                                        AgentEvent::ReasoningDelta { text },
                                    ));
                                }
                            }
                            "tool_call" => {
                                let tool_call_id = json_text(update, &["toolCallId"])
                                    .unwrap_or_else(|| "tool".to_string());
                                let name = json_text(update, &["title"])
                                    .or_else(|| json_text(update, &["kind"]))
                                    .unwrap_or_else(|| "tool".to_string());
                                (handler_emit)(RuntimeEvent::turn(
                                    core_turn_id.clone(),
                                    "",
                                    AgentEvent::ToolStarted {
                                        tool_call_id,
                                        name,
                                        input_json: json_value_text(update.get("rawInput")),
                                    },
                                ));
                            }
                            "tool_call_update" => {
                                let tool_call_id = json_text(update, &["toolCallId"])
                                    .unwrap_or_else(|| "tool".to_string());
                                let name = json_text(update, &["title"])
                                    .unwrap_or_else(|| "tool".to_string());
                                let status = json_text(update, &["status"]).unwrap_or_default();
                                if matches!(status.as_str(), "completed" | "failed") {
                                    log::info!(
                                        "[agent] ACP 工具结束：{} status={} toolCallId={}",
                                        name,
                                        status,
                                        tool_call_id
                                    );
                                    (handler_emit)(RuntimeEvent::turn(
                                        core_turn_id.clone(),
                                        "",
                                        AgentEvent::ToolFinished {
                                            tool_call_id,
                                            name,
                                            output_json: json_value_text(update.get("rawOutput"))
                                                .or_else(|| json_value_text(update.get("content"))),
                                            success: status == "completed",
                                        },
                                    ));
                                }
                            }
                            "config_option_update" => {
                                let options = update
                                    .get("configOptions")
                                    .cloned()
                                    .or_else(|| params.get("configOptions").cloned())
                                    .or_else(|| update.get("configOption").cloned())
                                    .unwrap_or_else(|| update.clone());
                                publish_model_options(
                                    &options,
                                    &handler_provider_id,
                                    &handler_provider_name,
                                    &handler_emit,
                                    &handler_applied_model,
                                    &handler_session_config,
                                    &handler_model_generation,
                                );
                            }
                            _ => {}
                        }
                    }
                    "config_option_update" => {
                        let options = params
                            .get("configOptions")
                            .cloned()
                            .or_else(|| params.get("configOption").cloned())
                            .unwrap_or_else(|| params.clone());
                        publish_model_options(
                            &options,
                            &handler_provider_id,
                            &handler_provider_name,
                            &handler_emit,
                            &handler_applied_model,
                            &handler_session_config,
                            &handler_model_generation,
                        );
                    }
                    "session/request_permission" => {
                        let Some(request_id) = message.get("id").and_then(Value::as_i64) else {
                            return;
                        };
                        let tool = params
                            .get("toolCall")
                            .and_then(|tool| json_text(tool, &["title"]))
                            .unwrap_or_else(|| "工具调用".to_string());
                        let options: Vec<PermissionOption> = params
                            .get("options")
                            .and_then(Value::as_array)
                            .map(|options| {
                                options
                                    .iter()
                                    .filter_map(|option| {
                                        Some(PermissionOption {
                                            option_id: json_text(option, &["optionId"])?,
                                            name: json_text(option, &["name"])
                                                .unwrap_or_else(|| "允许".to_string()),
                                            kind: json_text(option, &["kind"]).unwrap_or_default(),
                                        })
                                    })
                                    .collect()
                            })
                            .unwrap_or_default();
                        let permission_key = request_id.to_string();
                        // Register the permission under the same mutex as cancel_requested.
                        // A request arriving *after* cancel is answered immediately.
                        let reject = match handler_state.lock() {
                            Ok(mut guard) => {
                                if guard.active_turn.is_empty() || guard.cancel_requested {
                                    true
                                } else {
                                    guard
                                        .pending_permissions
                                        .insert(permission_key.clone(), request_id);
                                    false
                                }
                            }
                            Err(_) => true,
                        };
                        if reject {
                            let client = handler_rpc
                                .lock()
                                .ok()
                                .and_then(|guard| guard.as_ref().and_then(Weak::upgrade));
                            if let Some(client) = client {
                                if let Err(error) = client.respond(
                                    request_id,
                                    json!({ "outcome": { "outcome": "cancelled" } }),
                                ) {
                                    log::warn!("[agent] ACP 自动拒绝权限失败: {error}");
                                }
                            }
                            return;
                        }
                        (handler_emit)(RuntimeEvent::turn(
                            core_turn_id.clone(),
                            "",
                            AgentEvent::PermissionRequested {
                                request_id: permission_key,
                                description: format!("Agent 请求执行：{tool}"),
                                options,
                            },
                        ));
                    }
                    _ => {}
                }
                // 会话 ID 来自 session/new 或 session/load 的响应；通知里也带，
                // 作为恢复时的补充事实。
                if let Some(id) = params.get("sessionId").and_then(Value::as_str) {
                    if let Ok(mut guard) = handler_session.lock() {
                        if guard.is_none() {
                            *guard = Some(id.to_string());
                        }
                    }
                }
            });

        let args = ctx.launch_args.clone();
        let command = WorkspaceAccess::for_context(ctx)?.command(&ctx.launch_path, &args)?;
        let client = Arc::new(RpcClient::spawn(
            "OpenCode ACP",
            command,
            &ctx.working_dir,
            &[],
            handler,
        )?);
        if let Ok(mut guard) = handler_client.lock() {
            *guard = Some(Arc::downgrade(&client));
        }

        let start_client = client.clone();
        let started = (|| -> Result<Self, String> {
            let init = client.request(
                "initialize",
                json!({
                    "protocolVersion": 1,
                    "clientCapabilities": {
                        "fs": { "readTextFile": false, "writeTextFile": false },
                        "terminal": false
                    },
                    "clientInfo": {
                        "name": "sujian",
                        "title": "素笺",
                        "version": env!("CARGO_PKG_VERSION")
                    }
                }),
                Duration::from_secs(30),
            )?;
            if let Some(version) = init.get("protocolVersion").and_then(Value::as_i64) {
                if version < 1 {
                    return Err(format!("ACP 协议版本不受支持：{version}"));
                }
            }

            let mcp_servers: Vec<Value> = ctx
                .mcp_servers
                .iter()
                .map(|server| {
                    json!({
                        "name": server.name,
                        "command": server.command,
                        "args": server.args,
                        "env": server.env.iter().map(|(name, value)| json!({
                            "name": name,
                            "value": value,
                        })).collect::<Vec<_>>()
                    })
                })
                .collect();
            let session_params = json!({
                "cwd": ctx.working_dir.to_string_lossy(),
                "mcpServers": mcp_servers,
            });
            let resume_id = ctx
                .resume_native_session_id
                .clone()
                .filter(|id| !id.is_empty());
            let (session_result, resumed) = match resume_id {
                Some(id) => {
                    let mut params = session_params.clone();
                    params["sessionId"] = Value::String(id);
                    match client.request("session/load", params, Duration::from_secs(60)) {
                        Ok(result) => (result, true),
                        Err(error) => {
                            // v2 的 session/load 要求 cwd 与原生会话目录完全一致。
                            // 存档目录或执行者变化时不能静默换目录恢复，否则可能
                            // 恢复到错误的工作区；明确告知后按 Core 历史新建会话。
                            let message = format!(
                                "无法恢复 OpenCode 原生会话（当前目录与原会话目录不一致或会话已失效）：{error}；素笺将根据 Core 历史创建新会话"
                            );
                            log::warn!("[agent] {message}");
                            (emit)(RuntimeEvent::session(AgentEvent::SessionError { message }));
                            (
                                client.request(
                                    "session/new",
                                    session_params,
                                    Duration::from_secs(60),
                                )?,
                                false,
                            )
                        }
                    }
                }
                None => (
                    client.request("session/new", session_params, Duration::from_secs(60))?,
                    false,
                ),
            };
            let native_session_id = json_text(&session_result, &["sessionId"])
                .ok_or_else(|| "OpenCode ACP 未返回 sessionId".to_string())?;
            // currentModelId / configOptions.model.currentValue 是原生会话实际模型；
            // ctx.model 是用户本轮的请求模型。两者不能合并，否则启动默认值会把
            // 用户选择覆盖掉，后续也不再切换。
            let (models, actual_model) =
                models_from_session(&session_result, &ctx.agent_id, &ctx.agent_name);
            let session_config_value = AcpSessionConfig::from_options(&session_result);
            if let Ok(mut guard) = session_id.lock() {
                *guard = Some(native_session_id.clone());
            }
            if let Ok(mut guard) = applied_model.lock() {
                *guard = actual_model.clone();
            }
            if let Ok(mut guard) = session_config.lock() {
                *guard = session_config_value.clone();
            }
            let session_config_detail = session_config_value
                .as_ref()
                .map(AcpSessionConfig::detail)
                .unwrap_or_else(|| "未声明 model/effort/mode 配置项".to_string());
            log::info!(
                "[agent] ACP 会话建立：实例 {}，原生会话 {}，{}，会话层可选模型 {} 个（层：session-selectable）",
                client.instance_id(),
                redact_session_id(&native_session_id),
                session_config_detail,
                models.len()
            );
            if !models.is_empty() {
                (emit)(RuntimeEvent::session(AgentEvent::ModelsAvailable {
                    models: models.clone(),
                }));
            }
            (emit)(RuntimeEvent::session(AgentEvent::SessionStarted {
                native_session_id,
                model: actual_model.clone(),
                resumed,
            }));
            if resumed {
                log::info!("[agent] OpenCode ACP session resumed");
            }

            Ok(Self {
                client,
                session_id,
                emit,
                state,
                agent_id: ctx.agent_id.clone(),
                agent_name: ctx.agent_name.clone(),
                model: ctx.model.clone(),
                applied_model,
                session_config,
                model_update_generation,
                history_restored: resumed,
                dispatch_lock: Arc::new(Mutex::new(())),
            })
        })();
        match started {
            Ok(adapter) => Ok(adapter),
            Err(error) => {
                start_client.close(CloseReason::ChannelError(error.clone()));
                Err(error)
            }
        }
    }
}
