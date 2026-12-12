// =============================================================================
// agent_runtime_backend/events.rs — 运行时事件落库与 Qt 回投
// =============================================================================
//
// 校验事件归属（conversation、执行者、generation、core turn）后写入
// Core 会话并记账待发信号；Qt 侧实现把后台结果排队回对象线程。
// =============================================================================

use super::*;

impl AgentRuntimeBackendRust {
    pub(super) fn apply_event(&mut self, event: RuntimeEvent) {
        let Some(mut conversation) = self.conversation.take() else {
            return;
        };
        // 事件必须属于当前 Core 会话。切换会话后旧进程的迟到事件直接丢弃。
        if !event.conversation_id.is_empty() && event.conversation_id != conversation.id {
            self.conversation = Some(conversation);
            return;
        }
        // 切换 CLI 后旧运行时可能还会补发事件；执行者身份不匹配时只能
        // 丢弃，不能把旧 CLI 的模型或原生 session 写进当前会话。
        if !event.agent_identity.is_empty()
            && event.agent_identity != self.current_executor_identity()
        {
            self.conversation = Some(conversation);
            return;
        }
        let session_event = matches!(
            event.event,
            AgentEvent::SessionStarted { .. }
                | AgentEvent::ModelsAvailable { .. }
                | AgentEvent::ModelSwitchFailed { .. }
                | AgentEvent::McpConnectionChanged { .. }
                | AgentEvent::SessionError { .. }
        );
        if event.generation != 0 {
            if self.runtime_generation != 0 && event.generation < self.runtime_generation {
                // 代次只会随进程重建单调递增；旧实例的迟到事件即使先于新
                // SessionStarted 到达，也不能再操作当前会话或覆盖 MCP 状态。
                self.conversation = Some(conversation);
                return;
            }
            if session_event {
                self.runtime_generation = event.generation;
            } else if self.runtime_generation != 0 && event.generation != self.runtime_generation {
                self.conversation = Some(conversation);
                return;
            }
        }
        let core_turn_id = event.core_turn_id.clone();
        if core_turn_id.is_empty() {
            if !session_event {
                // 适配器必须给每个轮次事件绑定不可变的 Core Turn。没有
                // 归属的增量/终态一律丢弃，不能落到“当前轮次”或界面状态。
                self.conversation = Some(conversation);
                return;
            }
        } else {
            let belongs_to_active =
                core_turn_id == self.active_turn_id && core_turn_id != self.ignored_turn_id;
            let still_running = conversation
                .turn_mut(&core_turn_id)
                .is_some_and(|turn| turn.status == writer_core::agent::AgentTurnStatus::Running);
            if !belongs_to_active || !still_running {
                // 完成/取消后的迟到增量、以及旧轮次事件不能修改当前会话。
                self.conversation = Some(conversation);
                return;
            }
        }
        let mut persist = false;
        let mut finished: Option<(bool, String, String)> = None;
        let mut cancelled = false;
        let mut permission: Option<(String, String, Vec<serde_json::Value>)> = None;
        match event.event {
            AgentEvent::SessionStarted {
                native_session_id,
                model,
                resumed,
            } => {
                let at_ms = now_ms();
                let turn_id = if core_turn_id.is_empty() {
                    self.active_turn_id.clone()
                } else {
                    core_turn_id.clone()
                };
                // 优先采用适配器上报的实际模型；没有上报时沿用本轮开始时
                // 记录的选择，避免用户在运行中改选择器影响已完成轮次。
                let turn_model = conversation
                    .turns
                    .iter()
                    .find(|turn| turn.id == turn_id)
                    .and_then(|turn| turn.model.clone());
                // 原生会话上报的是启动时实际模型，可能还不是用户刚选择的
                // 模型；绑定先记录实际值，选择器保留待切换请求，等本轮
                // ModelSwitchApplied/ModelSwitchFailed 再落定。
                let recorded_model = model.clone().or_else(|| turn_model.clone());
                // 恢复失败意味着新原生会话里没有任何旧轮次；游标必须清空，
                // 下一轮提示词才能补全真实历史。
                let synchronized_turn = if resumed {
                    conversation
                        .native_session(&self.agent_id, &self.launch_path)
                        .and_then(|binding| binding.last_synchronized_turn_id.clone())
                } else {
                    None
                };
                conversation.native_session_id = Some(native_session_id.clone());
                conversation.record_native_session(
                    &self.agent_id,
                    &self.launch_path,
                    &native_session_id,
                    recorded_model.clone(),
                    synchronized_turn,
                    at_ms,
                );
                let pending_model_switch = turn_model
                    .as_deref()
                    .zip(model.as_deref())
                    .is_some_and(|(requested, actual)| requested != actual);
                if let Some(turn) = conversation
                    .turns
                    .iter_mut()
                    .find(|turn| turn.id == turn_id)
                {
                    turn.native_session_id = Some(native_session_id);
                    if !pending_model_switch && recorded_model.is_some() {
                        turn.model = recorded_model;
                    }
                }
                conversation.updated_at_ms = at_ms;
                persist = true;
                // 原生会话建立只代表 Agent 已连接；模型目录由独立探测维护，
                // MCP 是否真正连上必须等适配器上报 McpConnectionChanged。
            }
            AgentEvent::McpConnectionChanged {
                server,
                status,
                error,
                tools,
            } => {
                let mut mcp =
                    serde_json::from_str::<serde_json::Value>(&self.mcp_status_json_value)
                        .unwrap_or_else(|_| serde_json::json!({}));
                let connected = status == "connected";
                let display = if connected {
                    if tools.is_empty() {
                        format!("{} 已连接", server)
                    } else {
                        format!("{} 已连接（{} 个工具）", server, tools.len())
                    }
                } else if let Some(error) = error.as_ref() {
                    format!("{} 连接失败：{}", server, error)
                } else if status == "configured" {
                    format!("{} 已配置，等待连接", server)
                } else {
                    format!("{}：{}", server, status)
                };
                mcp["connected"] = serde_json::Value::Bool(connected);
                mcp["status"] = serde_json::Value::String(display);
                mcp["server"] = serde_json::Value::String(server);
                mcp["serverState"] = serde_json::Value::String(status);
                mcp["tools"] = serde_json::json!(tools);
                mcp["error"] = error
                    .map(serde_json::Value::String)
                    .unwrap_or(serde_json::Value::Null);
                self.mcp_status_json_value = mcp.to_string();
                self.mcp_status_changed_pending.set(true);
            }
            AgentEvent::PromptAccepted => {
                // 只有 Agent 正式接口确认接收后才记 Input；启动失败、握手
                // 失败或 HTTP 拒绝都不会走到这里。此刻该轮及其前置历史已
                // 真正送达原生会话，推进同步游标。绑定必须已经由
                // SessionStarted 建立，否则游标没有可写入的原生会话。
                if !core_turn_id.is_empty()
                    && conversation
                        .native_session_for(&self.agent_id, &self.launch_path)
                        .is_some()
                {
                    let at_ms = now_ms();
                    conversation.set_native_session_synchronized_turn(
                        &self.agent_id,
                        &self.launch_path,
                        Some(core_turn_id.clone()),
                        at_ms,
                    );
                    conversation.updated_at_ms = at_ms;
                    persist = true;
                }
                self.record_usage(&conversation, &core_turn_id, false);
            }
            AgentEvent::TextDelta { text } => {
                if let Some(turn) = conversation.turn_mut(&core_turn_id) {
                    turn.append_text(&text);
                }
                self.stream_events_since_persist =
                    self.stream_events_since_persist.saturating_add(1);
                if self.stream_events_since_persist >= 24 {
                    persist = true;
                    self.stream_events_since_persist = 0;
                }
            }
            AgentEvent::ReasoningDelta { text } => {
                if let Some(turn) = conversation.turn_mut(&core_turn_id) {
                    turn.append_reasoning(&text);
                }
                self.stream_events_since_persist =
                    self.stream_events_since_persist.saturating_add(1);
                if self.stream_events_since_persist >= 24 {
                    persist = true;
                    self.stream_events_since_persist = 0;
                }
            }
            AgentEvent::ToolStarted {
                tool_call_id,
                name,
                input_json,
            } => {
                if let Some(turn) = conversation.turn_mut(&core_turn_id) {
                    if let Some(existing) = turn
                        .tool_events
                        .iter_mut()
                        .find(|existing| existing.tool_call_id == tool_call_id)
                    {
                        existing.name = name;
                        if input_json.is_some() {
                            existing.input_json = input_json;
                        }
                        if existing.status == "completed" || existing.status == "failed" {
                            // 迟到的 running 更新不能把已完成的工具改回运行中。
                        } else {
                            existing.status = "running".to_string();
                        }
                    } else {
                        turn.tool_events.push(AgentToolEvent {
                            tool_call_id,
                            name,
                            input_json,
                            output_json: None,
                            status: "running".to_string(),
                            started_at_ms: now_ms(),
                            finished_at_ms: None,
                        });
                    }
                }
            }
            AgentEvent::ToolFinished {
                tool_call_id,
                name,
                output_json,
                success,
            } => {
                if success {
                    self.turn_tool_success = self.turn_tool_success.saturating_add(1);
                } else {
                    self.turn_tool_failure = self.turn_tool_failure.saturating_add(1);
                }
                log::info!(
                    "[agent] 工具结束：{} success={} toolCallId={}",
                    name,
                    success,
                    tool_call_id
                );
                if let Some(turn) = conversation.turn_mut(&core_turn_id) {
                    if let Some(existing) = turn
                        .tool_events
                        .iter_mut()
                        .find(|existing| existing.tool_call_id == tool_call_id)
                    {
                        existing.name = name;
                        existing.output_json = output_json;
                        existing.status = if success {
                            "completed".to_string()
                        } else {
                            "failed".to_string()
                        };
                        existing.finished_at_ms = Some(now_ms());
                    } else {
                        turn.tool_events.push(AgentToolEvent {
                            tool_call_id,
                            name,
                            input_json: None,
                            output_json,
                            status: if success {
                                "completed".to_string()
                            } else {
                                "failed".to_string()
                            },
                            started_at_ms: now_ms(),
                            finished_at_ms: Some(now_ms()),
                        });
                    }
                }
            }
            AgentEvent::PermissionRequested {
                request_id,
                description,
                options,
            } => {
                let options = options
                    .into_iter()
                    .map(|option| {
                        serde_json::json!({
                            "optionId": option.option_id,
                            "name": option.name,
                            "kind": option.kind,
                        })
                    })
                    .collect();
                permission = Some((request_id, description, options));
            }
            AgentEvent::ModelsAvailable { models } => {
                if models.is_empty() {
                    self.available_models.clear();
                    self.models_state_value = "default".to_string();
                } else {
                    self.available_models = models.clone();
                    let cache_key = self.model_cache_key();
                    self.model_cache.insert(cache_key, models);
                    self.models_error_value.clear();
                    self.models_state_value = "ready".to_string();
                }
                self.models_changed_pending.set(true);
            }
            AgentEvent::ModelSwitchApplied { requested, actual } => {
                if let Some(turn) = conversation.turn_mut(&core_turn_id) {
                    turn.model = actual.clone();
                }
                conversation.set_native_session_model(
                    &self.agent_id,
                    &self.launch_path,
                    actual.clone(),
                    now_ms(),
                );
                if requested.is_some() {
                    self.model = actual.clone();
                    if self.conversation_matches_current_agent(&conversation) {
                        conversation.model = actual.clone();
                    }
                    conversation.set_model_preference(
                        &self.agent_id,
                        &self.launch_path,
                        actual,
                        now_ms(),
                    );
                } else {
                    // 用户选的是 CLI 默认模型；原生会话可以报告具体默认值，
                    // 但选择器继续保留“默认”语义，不反向锁定到某个模型。
                    self.model = None;
                    if self.conversation_matches_current_agent(&conversation) {
                        conversation.model = None;
                    }
                    conversation.set_model_preference(
                        &self.agent_id,
                        &self.launch_path,
                        None,
                        now_ms(),
                    );
                }
                conversation.updated_at_ms = now_ms();
                persist = true;
            }
            AgentEvent::ModelSwitchFailed {
                requested,
                actual,
                message,
            } => {
                log::warn!("[agent] 模型切换失败（请求 {requested}）：{message}");
                self.model = actual.clone();
                if let Some(turn) = conversation.turn_mut(&core_turn_id) {
                    turn.model = actual.clone();
                }
                if self.conversation_matches_current_agent(&conversation) {
                    conversation.model = actual.clone();
                }
                // 实际模型未知时按 CLI 默认处理，不能把被拒绝的请求模型
                // 继续当成事实。
                conversation.set_executor_model(
                    &self.agent_id,
                    &self.launch_path,
                    actual,
                    now_ms(),
                );
                conversation.updated_at_ms = now_ms();
                persist = true;
                self.set_error(message.clone());
                self.set_status("模型切换失败，沿用的实际模型已更新");
            }
            AgentEvent::Usage { .. } => {
                // 真实使用量在轮次完成时按消息字符数记录，避免各协议 token
                // 计数单位不同导致统计口径漂移。
            }
            AgentEvent::SessionError { message } => {
                // 会话级错误没有确认的轮次终态，不能据此结束回答；保留
                // running，等 idle/消息历史/重连恢复后再由明确终态结算。
                // 允许用户重新选择同一 CLI 时再次探测模型目录。
                self.models_probed_for.clear();
                if self.models_state_value == "loading" {
                    self.models_state_value = "error".to_string();
                    self.models_changed_pending.set(true);
                }
                self.set_error(format!("Agent 会话错误：{message}"));
                if self.running_value {
                    self.set_status("Agent 连接异常，等待服务端状态");
                } else {
                    self.set_status("Agent 会话异常");
                }
            }
            AgentEvent::TurnCancelled => {
                if let Some(turn) = conversation.turn_mut(&core_turn_id) {
                    turn.cancel(now_ms());
                }
                conversation.status = AgentConversationStatus::Idle;
                conversation.updated_at_ms = now_ms();
                persist = true;
                cancelled = true;
            }
            AgentEvent::TurnCompleted { stop_reason } => {
                if let Some(turn) = conversation.turn_mut(&core_turn_id) {
                    match stop_reason {
                        TurnStopReason::EndTurn => turn.complete(now_ms()),
                        TurnStopReason::MaxTokens => turn.fail(
                            now_ms(),
                            "模型输出达到上限（stopReason=max_tokens），本轮未完成",
                        ),
                        TurnStopReason::MaxTurnRequests => turn.fail(
                            now_ms(),
                            "达到迭代次数上限（stopReason=max_turn_requests），本轮未完成",
                        ),
                        TurnStopReason::Refusal => {
                            turn.fail(now_ms(), "模型拒绝继续（stopReason=refusal），本轮未完成")
                        }
                        TurnStopReason::Unknown => {
                            turn.fail(now_ms(), "Agent 返回未知停止原因，本轮未完成")
                        }
                    }
                }
                conversation.updated_at_ms = now_ms();
                persist = true;
                if stop_reason.is_normal_completion() {
                    conversation.status = AgentConversationStatus::Idle;
                    finished = Some((false, String::new(), "回答完成".to_string()));
                } else {
                    conversation.status = AgentConversationStatus::Failed;
                    let (message, status) = match stop_reason {
                        TurnStopReason::MaxTokens => (
                            "模型输出达到上限（stopReason=max_tokens），本轮未完成".to_string(),
                            "回答未完成：达到模型输出上限".to_string(),
                        ),
                        TurnStopReason::MaxTurnRequests => (
                            "达到迭代次数上限（stopReason=max_turn_requests），本轮未完成"
                                .to_string(),
                            "回答未完成：达到迭代次数限制".to_string(),
                        ),
                        TurnStopReason::Refusal => (
                            "模型拒绝继续（stopReason=refusal），本轮未完成".to_string(),
                            "回答未完成：模型拒绝继续".to_string(),
                        ),
                        TurnStopReason::Unknown => (
                            "Agent 返回未知停止原因，本轮未完成".to_string(),
                            "回答未完成：停止原因未知".to_string(),
                        ),
                        TurnStopReason::EndTurn => unreachable!(),
                    };
                    finished = Some((true, message, status));
                }
            }
            AgentEvent::TurnFailed { message } => {
                log::warn!(
                    "[agent] 轮次失败（{} / {}）：{message}",
                    conversation.agent_id,
                    conversation.launch_path
                );
                if let Some(turn) = conversation.turn_mut(&core_turn_id) {
                    turn.fail(now_ms(), message.clone());
                }
                conversation.status = AgentConversationStatus::Failed;
                conversation.updated_at_ms = now_ms();
                persist = true;
                finished = Some((true, message, "回答失败".to_string()));
            }
        }
        let conversation_id_for_log = conversation.id.clone();
        self.conversation = Some(conversation);
        if persist {
            let api = self.core_api();
            if let Some(api) = api {
                if let Some(conversation) = self.conversation.as_ref() {
                    if let Err(error) = api.save_agent_conversation(conversation) {
                        log::warn!("[agent] 保存会话失败: {error}");
                    }
                }
            }
        }
        if cancelled {
            self.apply_cancelled_turn(&core_turn_id);
            return;
        }
        if let Some((failed, message, status)) = finished {
            // 完成事件可能先于 HTTP/JSON-RPC 的受理回执抵达（尤其 OpenCode
            // 的 SSE 与 POST 回应没有顺序保证）。输入事件使用稳定 ID，重复
            // 补记是幂等的；失败事件只在确实受理后由 PromptAccepted 记录，
            // 避免启动失败被算作用户已发送。
            if !failed {
                if let Some(conversation) = self.conversation.as_ref() {
                    self.record_usage(conversation, &core_turn_id, false);
                }
            }
            let api = self.core_api();
            if let (Some(api), Some(conversation)) = (api, self.conversation.as_ref()) {
                let chars = conversation
                    .turns
                    .iter()
                    .find(|turn| turn.id == core_turn_id)
                    .map(writer_core::agent::AgentTurn::assistant_char_count)
                    .unwrap_or(0);
                let usage = AiUsageEvent::new(
                    stable_event_id(&conversation.id, &core_turn_id, AiUsageDirection::Output),
                    &conversation.project_id,
                    now_ms(),
                    AiUsageDirection::Output,
                    chars,
                )
                .with_conversation_turn(&conversation.id, &core_turn_id);
                if let Err(error) = api.record_ai_usage_event(usage) {
                    log::warn!("[agent] 记录 AI 输出事件失败: {error}");
                }
            }
            self.active_turn_id.clear();
            self.cancelling_turn_id.clear();
            log::info!(
                "[agent] 本轮结束：status={}，工具成功 {}，工具失败 {}，conversation={}，turn={}",
                status,
                self.turn_tool_success,
                self.turn_tool_failure,
                conversation_id_for_log,
                core_turn_id
            );
            self.turn_tool_success = 0;
            self.turn_tool_failure = 0;
            if failed {
                self.set_running(false, &status);
                self.set_error(message);
            } else {
                self.set_running(false, &status);
            }
            self.permission_json_value = "null".to_string();
            self.permission_changed_pending.set(true);
            self.refresh_conversations_list();
        }
        if let Some((request_id, description, options)) = permission {
            self.permission_json_value = serde_json::json!({
                "requestId": request_id,
                "description": description,
                "options": options,
            })
            .to_string();
            self.permission_changed_pending.set(true);
            self.set_status("Agent 等待权限确认");
        }
        self.emit_conversation();
    }
}

/// Qt 侧实现：把后台结果排队回主线程，落地后再 flush 待发信号。
pub(super) struct QtAgentRuntimeDispatcher {
    thread: cxx_qt::CxxQtThread<qobject::AgentRuntimeBackend>,
}

impl QtAgentRuntimeDispatcher {
    pub(super) fn new(thread: cxx_qt::CxxQtThread<qobject::AgentRuntimeBackend>) -> Self {
        Self { thread }
    }
}

impl AgentRuntimeDispatcher for QtAgentRuntimeDispatcher {
    fn model_probe_done(&self, key: String, epoch: u64, result: Result<ModelProbeResult, String>) {
        if let Err(error) = self.thread.queue(move |mut object| {
            object
                .as_mut()
                .rust_mut()
                .apply_model_probe(&key, epoch, result);
            object.as_mut().flush_pending();
        }) {
            log::debug!("[agent] 模型探测结果回投失败：{error}");
        }
    }

    fn cancel_done(&self, turn_id: String, result: Result<CancelOutcome, String>) {
        if let Err(error) = self.thread.queue(move |mut object| {
            object
                .as_mut()
                .rust_mut()
                .apply_cancel_outcome(&turn_id, result);
            object.as_mut().flush_pending();
        }) {
            log::debug!("[agent] 停止结果回投失败：{error}");
        }
    }

    fn permission_done(&self, message: String) {
        if let Err(error) = self.thread.queue(move |mut object| {
            object.as_mut().rust_mut().apply_permission_result(message);
            object.as_mut().flush_pending();
        }) {
            log::debug!("[agent] 权限结果回投失败：{error}");
        }
    }

    fn runtime_event(&self, event: RuntimeEvent) {
        if let Err(error) = self.thread.queue(move |mut object| {
            object.as_mut().rust_mut().apply_event(event);
            object.as_mut().flush_pending();
        }) {
            log::debug!("[agent] 运行时事件回投失败：{error}");
        }
    }
}
