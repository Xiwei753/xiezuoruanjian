//! `AgentAdapter` trait 的 ACP 实现：prompt、cancel、权限答复与关闭。
//!
//! 从 `acp.rs` 按职责拆分：会话建立与轮次状态定义留在父文件，本模块只放
//! 按轮次驱动协议的方法，以及它们共用的等待/失败收尾助手。

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::json;

use super::super::adapter::{AgentAdapter, CancelOutcome};
use super::super::events::{
    json_text, AgentEvent, AgentPromptRequest, EventSink, RuntimeEvent, TurnStopReason,
};
use super::super::rpc::CloseReason;
use super::session_config::{
    model_option, option_current_value, publish_model_options, redact_session_id,
};
use super::{AcpAdapter, AcpTurnState};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(300);
/// `session/set_config_option` 响应缺少 currentValue 时，等待
/// `config_option_update` 确认实际模型的时间。不能用请求值假装确认成功。
const MODEL_UPDATE_TIMEOUT: Duration = Duration::from_secs(5);

fn wait_for_model_confirmation(
    applied_model: &Arc<Mutex<Option<String>>>,
    generation: &Arc<AtomicU64>,
    generation_before: u64,
    timeout: Duration,
) -> Option<String> {
    let deadline = Instant::now() + timeout;
    loop {
        if generation.load(Ordering::SeqCst) != generation_before {
            return applied_model.lock().ok().and_then(|guard| guard.clone());
        }
        if Instant::now() >= deadline {
            return None;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// 在 prompt 写入之前失败时，清掉活动轮次并投递明确错误。调用方需保证
/// 该错误文案已经区分“模型切换失败”和“prompt 发送失败”。
fn fail_turn_before_prompt(
    state: &Arc<Mutex<AcpTurnState>>,
    emit: &EventSink,
    round_id: &str,
    message: String,
) {
    if let Ok(mut guard) = state.lock() {
        if guard.active_turn == round_id {
            guard.active_turn.clear();
            guard.prompt_written = false;
            guard.cancel_requested = false;
            guard.cancel_notified = false;
            guard.pending_permissions.clear();
        }
    }
    (emit)(RuntimeEvent::turn(
        round_id.to_string(),
        "",
        AgentEvent::TurnFailed { message },
    ));
}

impl AgentAdapter for AcpAdapter {
    fn prompt(&mut self, core_turn_id: &str, request: &AgentPromptRequest) -> Result<(), String> {
        let session_id = self
            .session_id
            .lock()
            .ok()
            .and_then(|guard| guard.clone())
            .ok_or_else(|| "ACP 会话尚未建立".to_string())?;
        {
            let mut state = self.state.lock().map_err(|_| "ACP 轮次状态锁损坏")?;
            state.queued_turns.insert(core_turn_id.to_string());
        }
        let client = self.client.clone();
        let emit = self.emit.clone();
        let state = self.state.clone();
        let dispatch = self.dispatch_lock.clone();
        let agent_id = self.agent_id.clone();
        let agent_name = self.agent_name.clone();
        let selected_model = self.model.clone();
        let applied_model = self.applied_model.clone();
        let session_config = self.session_config.clone();
        let model_update_generation = self.model_update_generation.clone();
        let round_id = core_turn_id.to_string();
        let message = request.text_with_history_context();
        let task = std::thread::Builder::new()
            .name("agent-acp-prompt".to_string())
            .spawn(move || {
                // Never wait for an earlier turn while holding AgentSessionManager's lock.
                let _dispatch_guard = match dispatch.lock() {
                    Ok(guard) => guard,
                    Err(_) => {
                        (emit)(RuntimeEvent::turn(
                            round_id,
                            "",
                            AgentEvent::TurnFailed {
                                message: "ACP 派发锁损坏".to_string(),
                            },
                        ));
                        return;
                    }
                };
                let skipped = match state.lock() {
                    Ok(mut guard) => {
                        guard.queued_turns.remove(&round_id);
                        if guard.skipped_turns.remove(&round_id) {
                            true
                        } else {
                            guard.active_turn = round_id.clone();
                            guard.prompt_written = false;
                            guard.cancel_requested = false;
                            guard.cancel_notified = false;
                            guard.pending_permissions.clear();
                            false
                        }
                    }
                    Err(_) => {
                        (emit)(RuntimeEvent::turn(
                            round_id,
                            "",
                            AgentEvent::TurnFailed {
                                message: "ACP 轮次状态锁损坏".to_string(),
                            },
                        ));
                        return;
                    }
                };
                if skipped {
                    (emit)(RuntimeEvent::turn(round_id, "", AgentEvent::TurnCancelled));
                    return;
                }

                // OpenCode 通过官方 configOptions 暴露模型。用户切换后必须
                // 先让 session/set_config_option 成功并确认 currentValue，
                // 再发送本轮 prompt；不能用请求值假装确认成功。
                if let Some(model) = selected_model.as_ref() {
                    let needs_switch = applied_model
                        .lock()
                        .map(|guard| guard.as_deref() != Some(model.as_str()))
                        .unwrap_or(true);
                    if needs_switch {
                        let Some(config) = session_config
                            .lock()
                            .ok()
                            .and_then(|guard| guard.as_ref().and_then(|config| config.model.clone()))
                        else {
                            fail_turn_before_prompt(
                                &state,
                                &emit,
                                &round_id,
                                format!(
                                    "OpenCode ACP 未声明模型配置项，无法确认并切换到 {model}；尚未发送给 Agent"
                                ),
                            );
                            return;
                        };
                        if config.allowed.is_empty() {
                            fail_turn_before_prompt(
                                &state,
                                &emit,
                                &round_id,
                                format!(
                                    "当前 ACP 会话未返回可选模型值，无法确认 {model} 是否可用；尚未发送给 Agent"
                                ),
                            );
                            return;
                        }
                        if !config.allowed.contains(model) {
                            fail_turn_before_prompt(
                                &state,
                                &emit,
                                &round_id,
                                format!(
                                    "所选模型 {model} 不在当前 ACP 会话的可选模型列表中（会话可选 {} 个）；为避免使用错误模型，尚未发送给 Agent",
                                    config.allowed.len()
                                ),
                            );
                            return;
                        }
                        let generation_before = model_update_generation.load(Ordering::SeqCst);
                        let switch_started = Instant::now();
                        log::info!(
                            "[agent] ACP 切换模型：实例 {}，核心轮次 {}，原生会话 {}，configId={}，请求={}（会话可选 {} 个）",
                            client.instance_id(),
                            round_id,
                            redact_session_id(&session_id),
                            config.config_id,
                            model,
                            config.allowed.len()
                        );
                        match client.request(
                            "session/set_config_option",
                            json!({
                                "sessionId": session_id,
                                "configId": config.config_id,
                                "value": model,
                            }),
                            Duration::from_secs(30),
                        ) {
                            Ok(result) => {
                                // 官方 response 携带的是最新完整 configOptions；
                                // 先整体替换模型配置/当前值/可选列表，再做本轮确认。
                                publish_model_options(
                                    &result,
                                    &agent_id,
                                    &agent_name,
                                    &emit,
                                    &applied_model,
                                    &session_config,
                                    &model_update_generation,
                                );
                                let response_confirmed = model_option(&result)
                                    .and_then(option_current_value);
                                let actual = match response_confirmed {
                                    Some(value) => Some(value),
                                    None => wait_for_model_confirmation(
                                        &applied_model,
                                        &model_update_generation,
                                        generation_before,
                                        MODEL_UPDATE_TIMEOUT,
                                    ),
                                };
                                match actual {
                                    Some(actual) if actual == *model => {
                                        if let Ok(mut guard) = applied_model.lock() {
                                            *guard = Some(actual.clone());
                                        }
                                        log::info!(
                                            "[agent] ACP 模型切换确认：请求={}，实际={}，耗时={}ms，方法=session/set_config_option",
                                            model,
                                            actual,
                                            switch_started.elapsed().as_millis()
                                        );
                                        (emit)(RuntimeEvent::turn(
                                            round_id.clone(),
                                            "",
                                            AgentEvent::ModelSwitchApplied {
                                                requested: Some(model.clone()),
                                                actual: Some(actual),
                                            },
                                        ));
                                    }
                                    Some(actual) => {
                                        let message = format!(
                                            "模型切换未生效：请求 {model}，原生会话实际为 {actual}；尚未发送给 Agent"
                                        );
                                        log::warn!(
                                            "[agent] {message}（实例 {}，核心轮次 {}，方法 session/set_config_option，耗时 {}ms）",
                                            client.instance_id(),
                                            round_id,
                                            switch_started.elapsed().as_millis()
                                        );
                                        (emit)(RuntimeEvent::turn(
                                            round_id.clone(),
                                            "",
                                            AgentEvent::ModelSwitchFailed {
                                                requested: model.clone(),
                                                actual: Some(actual.clone()),
                                                message: message.clone(),
                                            },
                                        ));
                                        fail_turn_before_prompt(&state, &emit, &round_id, message);
                                        return;
                                    }
                                    None => {
                                        let actual = applied_model
                                            .lock()
                                            .ok()
                                            .and_then(|guard| guard.clone());
                                        let message = format!(
                                            "session/set_config_option 未确认模型切换：请求 {model}，响应缺少 currentValue，且 {}ms 内未收到 config_option_update；尚未发送给 Agent",
                                            MODEL_UPDATE_TIMEOUT.as_millis()
                                        );
                                        log::warn!(
                                            "[agent] {message}（实例 {}，核心轮次 {}，实际={}，耗时 {}ms）",
                                            client.instance_id(),
                                            round_id,
                                            actual.as_deref().unwrap_or("<未知>"),
                                            switch_started.elapsed().as_millis()
                                        );
                                        (emit)(RuntimeEvent::turn(
                                            round_id.clone(),
                                            "",
                                            AgentEvent::ModelSwitchFailed {
                                                requested: model.clone(),
                                                actual,
                                                message: message.clone(),
                                            },
                                        ));
                                        fail_turn_before_prompt(&state, &emit, &round_id, message);
                                        return;
                                    }
                                }
                            }
                            Err(error) => {
                                let actual = applied_model
                                    .lock()
                                    .ok()
                                    .and_then(|guard| guard.clone());
                                let message = format!(
                                    "模型切换请求失败（session/set_config_option，请求 {model}）：{error}；尚未发送给 Agent"
                                );
                                log::warn!(
                                    "[agent] {message}（实例 {}，核心轮次 {}，配置项 {}，耗时 {}ms）",
                                    client.instance_id(),
                                    round_id,
                                    agent_id,
                                    switch_started.elapsed().as_millis()
                                );
                                (emit)(RuntimeEvent::turn(
                                    round_id.clone(),
                                    "",
                                    AgentEvent::ModelSwitchFailed {
                                        requested: model.clone(),
                                        actual,
                                        message: message.clone(),
                                    },
                                ));
                                fail_turn_before_prompt(&state, &emit, &round_id, message);
                                return;
                            }
                        }
                    }
                }

                log::info!(
                    "[agent] ACP 发送 session/prompt：实例 {}，核心轮次 {}，原生会话 {}，模型={}",
                    client.instance_id(),
                    round_id,
                    redact_session_id(&session_id),
                    selected_model.as_deref().unwrap_or("<会话默认>")
                );
                let prompt_started = Instant::now();

                let accepted_state = state.clone();
                let accepted_emit = emit.clone();
                let accepted_client = client.clone();
                let accepted_session = session_id.clone();
                let accepted_id = round_id.clone();
                let result = client.request_observed(
                    "session/prompt",
                    json!({
                        "sessionId": session_id,
                        "prompt": [{ "type": "text", "text": message }],
                    }),
                    REQUEST_TIMEOUT,
                    move || {
                        let cancel_now = match accepted_state.lock() {
                            Ok(mut guard) if guard.active_turn == accepted_id => {
                                guard.prompt_written = true;
                                if guard.cancel_requested && !guard.cancel_notified {
                                    guard.cancel_notified = true;
                                    true
                                } else {
                                    false
                                }
                            }
                            _ => false,
                        };
                        (accepted_emit)(RuntimeEvent::turn(
                            accepted_id.clone(),
                            "",
                            AgentEvent::PromptAccepted,
                        ));
                        if cancel_now {
                            if let Err(error) = accepted_client
                                .notify("session/cancel", json!({ "sessionId": accepted_session }))
                            {
                                if let Ok(mut guard) = accepted_state.lock() {
                                    if guard.active_turn == accepted_id {
                                        guard.cancel_notified = false;
                                    }
                                }
                                (accepted_emit)(RuntimeEvent::session(AgentEvent::SessionError {
                                    message: format!("ACP 发送取消通知失败：{error}"),
                                }));
                            }
                        }
                    },
                );
                // ACP guarantees the prompt response follows all final updates.
                // Close the current identity before releasing the dispatch lock.
                let orphaned_permissions = match state.lock() {
                    Ok(mut guard) if guard.active_turn == round_id => {
                        guard.active_turn.clear();
                        guard.prompt_written = false;
                        guard.cancel_requested = false;
                        guard.cancel_notified = false;
                        std::mem::take(&mut guard.pending_permissions)
                            .into_values()
                            .collect::<Vec<_>>()
                    }
                    _ => Vec::new(),
                };
                for request_id in orphaned_permissions {
                    let _ = client
                        .respond(request_id, json!({ "outcome": { "outcome": "cancelled" } }));
                }
                let elapsed_ms = prompt_started.elapsed().as_millis();
                let event = match result {
                    Ok(value) => {
                        let stop_reason = json_text(&value, &["stopReason"]);
                        match stop_reason.as_deref() {
                            Some("cancelled") => {
                                log::info!(
                                    "[agent] ACP session/prompt 结束：stopReason=cancelled，实例 {}，核心轮次 {}，耗时 {}ms",
                                    client.instance_id(),
                                    round_id,
                                    elapsed_ms
                                );
                                AgentEvent::TurnCancelled
                            }
                            Some(reason) => {
                                let raw_reason = reason.to_string();
                                let reason = TurnStopReason::from_acp(reason);
                                log::info!(
                                    "[agent] ACP session/prompt 结束：stopReason={}，实例 {}，核心轮次 {}，耗时 {}ms",
                                    raw_reason,
                                    client.instance_id(),
                                    round_id,
                                    elapsed_ms
                                );
                                if reason == TurnStopReason::Unknown {
                                    AgentEvent::TurnFailed {
                                        message: format!("ACP 未知停止原因：{raw_reason}"),
                                    }
                                } else {
                                    AgentEvent::TurnCompleted {
                                        stop_reason: reason,
                                    }
                                }
                            }
                            None => {
                                log::warn!(
                                    "[agent] ACP session/prompt 未返回 stopReason，实例 {}，核心轮次 {}，耗时 {}ms",
                                    client.instance_id(),
                                    round_id,
                                    elapsed_ms
                                );
                                AgentEvent::TurnFailed {
                                    message: "ACP session/prompt 未返回 stopReason".to_string(),
                                }
                            }
                        }
                    }
                    Err(error) => {
                        log::warn!(
                            "[agent] ACP session/prompt 失败：实例 {}，核心轮次 {}，耗时 {}ms，错误={error}",
                            client.instance_id(),
                            round_id,
                            elapsed_ms
                        );
                        AgentEvent::TurnFailed { message: error }
                    }
                };
                (emit)(RuntimeEvent::turn(round_id, "", event));
            });
        if let Err(error) = task {
            if let Ok(mut guard) = self.state.lock() {
                guard.queued_turns.remove(core_turn_id);
            }
            return Err(format!("无法启动 ACP 请求线程：{error}"));
        }
        Ok(())
    }

    fn native_session_id(&self) -> Option<String> {
        self.session_id.lock().ok().and_then(|guard| guard.clone())
    }

    fn set_model(&mut self, model: Option<String>) {
        self.model = model;
    }

    fn history_restored(&self) -> bool {
        self.history_restored
    }

    fn cancel(&mut self, core_turn_id: &str) -> Result<CancelOutcome, String> {
        let (send_cancel, permissions) = {
            let mut guard = self.state.lock().map_err(|_| "ACP 轮次状态锁损坏")?;
            if guard.active_turn != core_turn_id {
                if guard.queued_turns.contains(core_turn_id) {
                    guard.skipped_turns.insert(core_turn_id.to_string());
                    return Ok(CancelOutcome::Cancelled);
                }
                return Ok(CancelOutcome::AlreadyFinished);
            }
            guard.cancel_requested = true;
            let send_cancel = guard.prompt_written && !guard.cancel_notified;
            if send_cancel {
                guard.cancel_notified = true;
            }
            let permissions = std::mem::take(&mut guard.pending_permissions)
                .into_values()
                .collect::<Vec<_>>();
            (send_cancel, permissions)
        };
        // session/cancel is a one-way notification, NOT proof of cancellation.
        // The original session/prompt reply must carry stopReason=cancelled.
        let mut first_error: Option<String> = None;
        if send_cancel {
            let session_id = self
                .session_id
                .lock()
                .ok()
                .and_then(|guard| guard.clone())
                .ok_or_else(|| "ACP 会话尚未建立".to_string())?;
            if let Err(error) = self
                .client
                .notify("session/cancel", json!({ "sessionId": session_id }))
            {
                if let Ok(mut guard) = self.state.lock() {
                    if guard.active_turn == core_turn_id {
                        guard.cancel_notified = false;
                    }
                }
                first_error = Some(error);
            }
        }
        // ACP requires replies for *all* outstanding permission requests.
        // Requests arriving after cancel_requested are auto-rejected by the handler.
        for request_id in permissions {
            if let Err(error) = self
                .client
                .respond(request_id, json!({ "outcome": { "outcome": "cancelled" } }))
            {
                if first_error.is_none() {
                    first_error = Some(error);
                }
            }
        }
        if let Some(error) = first_error {
            Err(error)
        } else {
            Ok(CancelOutcome::Pending)
        }
    }

    fn respond_permission(&mut self, request_id: &str, option_id: &str) -> Result<(), String> {
        // Keep the state mutex while writing the reply: cancel cannot race in and
        // accidentally let a late "allow" through after cancellation.
        let mut state = self.state.lock().map_err(|_| "ACP 轮次状态锁损坏")?;
        if state.cancel_requested {
            return Err("本轮正在取消，权限请求已失效".to_string());
        }
        let rpc_id = *state
            .pending_permissions
            .get(request_id)
            .ok_or_else(|| "权限请求已失效".to_string())?;
        let result = if option_id.is_empty() {
            json!({ "outcome": { "outcome": "cancelled" } })
        } else {
            json!({ "outcome": { "outcome": "selected", "optionId": option_id } })
        };
        self.client.respond(rpc_id, result)?;
        state.pending_permissions.remove(request_id);
        Ok(())
    }

    fn close(&mut self, reason: CloseReason) {
        self.client.close(reason);
    }
}
