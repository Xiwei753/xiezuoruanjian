// =============================================================================
// agent_runtime_backend/turn.rs — 对话轮次发送与取消
// =============================================================================
//
// 发送用户消息、结算完成/取消/权限答复与用量事件；停止请求要等原生
// 协议确认后才把 Core Turn 标成 Cancelled。
// =============================================================================

use super::*;

impl AgentRuntimeBackendRust {
    pub(super) fn record_usage(
        &self,
        conversation: &AgentConversation,
        turn_id: &str,
        response: bool,
    ) {
        let Some(api) = self.core_api() else {
            return;
        };
        let chars = if response {
            conversation
                .turns
                .iter()
                .find(|turn| turn.id == turn_id)
                .map(writer_core::agent::AgentTurn::assistant_char_count)
                .unwrap_or(0)
        } else {
            conversation
                .turns
                .iter()
                .find(|turn| turn.id == turn_id)
                .map(|turn| turn_text_chars(&turn.user_message))
                .unwrap_or(0)
        };
        let direction = if response {
            AiUsageDirection::Output
        } else {
            AiUsageDirection::Input
        };
        let event_id = stable_event_id(&conversation.id, turn_id, direction);
        let event = AiUsageEvent::new(
            event_id,
            &conversation.project_id,
            now_ms(),
            direction,
            chars,
        )
        .with_conversation_turn(&conversation.id, turn_id);
        if let Err(error) = api.record_ai_usage_event(event) {
            log::warn!("[agent] 记录 AI 使用事件失败: {error}");
        }
    }

    /// 是否已把用户消息保存为 Core Turn；不代表外部 Agent 已受理。
    /// 返回 false 时，调用方应保留输入框中的原文。
    pub(super) fn send_message(&mut self, text: String) -> bool {
        if self.running_value {
            self.set_error("当前轮次尚未结束");
            return false;
        }
        if text.trim().is_empty() {
            return false;
        }
        if self.agent_id.is_empty() || self.launch_path.is_empty() {
            self.set_error("请先在本机 Agent 列表中选择一个 Agent");
            return false;
        }
        if let Err(error) = self.validate_agent_selection(&self.agent_id, &self.launch_path) {
            self.set_error(error);
            return false;
        }
        let Some(dispatcher) = self.dispatcher.clone() else {
            self.set_error("Agent 运行时没有 Qt 线程回投口");
            return false;
        };
        let mut conversation = match self.ensure_conversation() {
            Ok(conversation) => conversation,
            Err(error) => {
                self.set_error(error);
                return false;
            }
        };
        self.turn_tool_success = 0;
        self.turn_tool_failure = 0;
        let resume_native_session_id = self.resume_session_id_for_current_agent(&conversation);
        // 启动前只准备两套候选历史；等原生 restore 的真实结果返回后，
        // 再由发送线程决定补增量还是全量，避免“以为恢复了”导致历史丢失。
        let incremental_history = history_messages(
            &conversation,
            conversation
                .native_session(&self.agent_id, &self.launch_path)
                .and_then(|binding| binding.last_synchronized_turn_id.as_deref()),
        );
        let full_history = history_messages(&conversation, None);
        let ctx = match self.launch_context() {
            Ok(ctx) => ctx,
            Err(error) => {
                self.set_error(error);
                return false;
            }
        };
        let Some(api) = self.core_api() else {
            self.set_error("当前工作区不可用");
            return false;
        };
        // 旧会话只有一个原生 ID 字段。切换执行者前先把它迁入分 CLI 映射，
        // 否则下一次换回旧 CLI 时会丢失它的原生续聊身份。
        if !conversation.agent_id.is_empty() {
            if let Some(native_session_id) = conversation.native_session_id.clone() {
                let previous_agent_id = conversation.agent_id.clone();
                let previous_launch_path = conversation.launch_path.clone();
                if conversation
                    .native_session_for(&previous_agent_id, &previous_launch_path)
                    .is_none()
                {
                    let previous_model = conversation.model.clone();
                    let previous_cursor = conversation
                        .turns
                        .iter()
                        .rev()
                        .find(|turn| {
                            turn.status == AgentTurnStatus::Completed
                                && turn.agent_id == previous_agent_id
                                && turn.launch_path == previous_launch_path
                        })
                        .map(|turn| turn.id.clone());
                    conversation.record_native_session(
                        &previous_agent_id,
                        &previous_launch_path,
                        &native_session_id,
                        previous_model,
                        previous_cursor,
                        now_ms(),
                    );
                }
            }
        }
        // 原生会话身份只在下一轮发送时作为 resume 参数；确保会话文件里的
        // Agent 信息和启动路径与当前选择一致。
        conversation.agent_id = self.agent_id.clone();
        conversation.agent_name = self.agent_name.clone();
        conversation.launch_path = self.launch_path.clone();
        conversation.agent_protocol = self.protocol.clone();
        conversation.agent_launch_args = self.launch_args.clone();
        conversation.agent_adapter_version = ADAPTER_VERSION;
        conversation.model = self.model.clone();
        conversation.native_session_id = resume_native_session_id.clone();
        // 模型偏好独立于原生会话保存：即使这个 CLI 还没成功建过
        // native session，下次切回来也应恢复用户当前选择。
        conversation.set_executor_model(
            &self.agent_id,
            &self.launch_path,
            self.model.clone(),
            now_ms(),
        );
        conversation.begin_turn(text.clone(), now_ms());
        let turn_id_value = {
            let turn = conversation.turns.last_mut().expect("turn just appended");
            turn.agent_id = self.agent_id.clone();
            turn.agent_name = self.agent_name.clone();
            turn.launch_path = self.launch_path.clone();
            turn.agent_protocol = self.protocol.clone();
            turn.agent_launch_args = self.launch_args.clone();
            turn.model = self.model.clone();
            // 真正的原生 ID 以 SessionStarted 为准；恢复失败时它可能与
            // 发送前的 resume 选择不同。
            turn.native_session_id = None;
            turn.id.clone()
        };
        conversation.ensure_title_from_first_turn();
        if let Err(error) = api.save_agent_conversation(&conversation) {
            self.set_error(format!("保存 AI 会话失败：{error}"));
            return false;
        }
        let failure_conversation_id = conversation.id.clone();
        self.conversation = Some(conversation);
        self.active_turn_id = turn_id_value.clone();
        self.turn_owner = self.scope_owner.clone();
        self.ignored_turn_id.clear();
        self.cancelling_turn_id.clear();
        self.stream_events_since_persist = 0;
        self.permission_json_value = "null".to_string();
        self.permission_changed_pending.set(true);
        self.set_running(true, "Agent 正在回答…");
        self.set_error("");
        self.emit_conversation();
        self.refresh_conversations_list();

        let sink: EventSink = Arc::new(move |event: RuntimeEvent| dispatcher.runtime_event(event));
        let runtime = self.runtime.clone();
        let message = text;
        let diagnostic_agent_id = self.agent_id.clone();
        let diagnostic_launch_path = self.launch_path.clone();
        // 新轮次已经获准启动，之前排队的 shutdown 必须失效，否则会关掉
        // 本线程即将创建的新原生会话。epoch 与本次实际进程实例、轮次绑定。
        let runtime_epoch = self.runtime_epoch.clone();
        let turn_epoch = self.runtime_epoch.fetch_add(1, Ordering::SeqCst) + 1;
        // 这个线程只负责组织会话/投递轮次，可以在 manager.prompt() 创建
        // 异步任务后返回；CLI 进程由 process_supervisor 的所有者线程创建
        // 并持有，不能再把它当作 Linux 下的父线程（Issue #1024）。
        let spawn_result = std::thread::Builder::new()
            .name("agent-runtime-prompt".to_string())
            .spawn(move || {
                if runtime_epoch.load(Ordering::SeqCst) != turn_epoch {
                    log::warn!(
                        "[agent] {diagnostic_agent_id}（{diagnostic_launch_path}）轮次已被新的运行实例取代，未发送"
                    );
                    (sink)(RuntimeEvent {
                        conversation_id: failure_conversation_id,
                        generation: 0,
                        agent_identity: String::new(),
                        core_turn_id: turn_id_value,
                        native_turn_id: String::new(),
                        event: AgentEvent::TurnFailed {
                            message: "本轮已被新的运行实例取代（尚未发送给 Agent）".to_string(),
                        },
                    });
                    return;
                }
                let mut failure = None;
                let mut startup_failure = false;
                match runtime.lock() {
                    Ok(mut manager) => match manager.ensure_session(ctx, sink.clone()) {
                        Ok(preparation) => {
                            let history = if preparation.history_restored {
                                incremental_history
                            } else {
                                full_history.clone()
                            };
                            let request = AgentPromptRequest {
                                text: message,
                                history,
                                full_history,
                            };
                            if let Err(error) = manager.prompt(&turn_id_value, &request) {
                                failure = Some(error);
                            }
                        }
                        Err(error) => {
                            failure = Some(error);
                            startup_failure = true;
                        }
                    },
                    Err(_) => {
                        failure = Some("Agent 运行时状态锁已损坏".to_string());
                        startup_failure = true;
                    }
                }
                if let Some(error) = failure {
                    log::warn!(
                        "[agent] {diagnostic_agent_id}（{diagnostic_launch_path}）启动/发送失败：{error}"
                    );
                    let message = if startup_failure {
                        format!("启动 Agent 失败（尚未发送给 Agent）：{error}")
                    } else {
                        format!("尚未发送给 Agent：{error}")
                    };
                    (sink)(RuntimeEvent {
                        conversation_id: failure_conversation_id,
                        generation: 0,
                        agent_identity: String::new(),
                        core_turn_id: turn_id_value,
                        native_turn_id: String::new(),
                        event: AgentEvent::TurnFailed { message },
                    });
                }
            });
        if let Err(error) = spawn_result {
            self.apply_event(RuntimeEvent {
                conversation_id: String::new(),
                generation: 0,
                agent_identity: String::new(),
                core_turn_id: self.active_turn_id.clone(),
                native_turn_id: String::new(),
                event: AgentEvent::TurnFailed {
                    message: format!("无法启动 Agent 请求（尚未发送给 Agent）：{error}"),
                },
            });
        }
        // 即使之后启动或发送失败，原文也已保存在会话中，失败轮次仍可查看。
        true
    }

    /// 协议确认取消后统一结算：Core Turn 失败为 Cancelled、会话回到 Idle，
    /// 并忽略旧进程随后补发的完成/增量事件。
    pub(super) fn apply_cancelled_turn(&mut self, turn_id: &str) {
        self.ignored_turn_id = turn_id.to_string();
        self.cancelling_turn_id.clear();
        self.running_value = false;
        self.running_changed_pending.set(true);
        self.set_status("已取消");
        let api = self.core_api();
        if let Some(conversation) = self.conversation.as_mut() {
            if let Some(turn) = conversation.turn_mut(turn_id) {
                turn.cancel(now_ms());
            }
            conversation.status = AgentConversationStatus::Idle;
            conversation.updated_at_ms = now_ms();
            if let Some(api) = api {
                let _ = api.save_agent_conversation(conversation);
            }
        }
        self.active_turn_id.clear();
        self.permission_json_value = "null".to_string();
        self.permission_changed_pending.set(true);
        self.emit_conversation();
    }

    /// 切换项目/Agent/会话时直接放弃当前轮次：随后一定会销毁原生进程，
    /// 不需要等待协议确认。用户点击“停止”则走 [`Self::cancel_turn`] 的真实
    /// 确认流程，不能把两者混为一谈。
    pub(super) fn abandon_active_turn(&mut self) {
        if !self.running_value {
            return;
        }
        let turn_id = self.active_turn_id.clone();
        self.ignored_turn_id = turn_id.clone();
        self.cancelling_turn_id.clear();
        self.running_value = false;
        self.running_changed_pending.set(true);
        self.set_status("已停止");
        let api = self.core_api();
        if let Some(conversation) = self.conversation.as_mut() {
            if let Some(turn) = conversation.turn_mut(&turn_id) {
                turn.cancel(now_ms());
            }
            conversation.status = AgentConversationStatus::Idle;
            conversation.updated_at_ms = now_ms();
            if let Some(api) = api {
                let _ = api.save_agent_conversation(conversation);
            }
        }
        self.emit_conversation();
    }

    pub(super) fn cancel_turn(&mut self) {
        if !self.running_value || !self.cancelling_turn_id.is_empty() {
            if self.running_value {
                self.set_status("正在停止…");
            }
            return;
        }
        let turn_id = self.active_turn_id.clone();
        if turn_id.is_empty() {
            return;
        }
        self.cancelling_turn_id = turn_id.clone();
        self.set_status("正在停止…");
        let runtime = self.runtime.clone();
        let Some(dispatcher) = self.dispatcher.clone() else {
            return;
        };
        std::thread::Builder::new()
            .name("agent-runtime-cancel".to_string())
            .spawn(move || {
                let result = match runtime.lock() {
                    Ok(mut manager) => manager.cancel_turn(&turn_id),
                    Err(_) => Err("Agent 运行时状态锁已损坏".to_string()),
                };
                dispatcher.cancel_done(turn_id, result);
            })
            .ok();
    }

    /// 停止请求的结果回到主线程后结算。
    pub(super) fn apply_cancel_outcome(
        &mut self,
        turn_id: &str,
        result: Result<CancelOutcome, String>,
    ) {
        if self.cancelling_turn_id != turn_id {
            return;
        }
        self.cancelling_turn_id.clear();
        if self.active_turn_id != turn_id {
            // 停止请求发出后，Agent 已经先一步完成/失败；以后者为准。
            return;
        }
        match result {
            Ok(CancelOutcome::Cancelled) => {
                self.apply_cancelled_turn(turn_id);
            }
            Ok(CancelOutcome::Pending) => {
                // ACP v1 confirms cancellation with the original
                // session/prompt response, not the session/cancel notification.
                self.cancelling_turn_id = turn_id.to_string();
                self.set_status("正在停止，等待 Agent 确认…");
            }
            Ok(CancelOutcome::AlreadyFinished) => {
                // 取消请求与自然完成交错：原生完成事件仍然有效，
                // 由它按真实状态结算，不能改写成用户取消。
                self.set_status("本轮已结束，等待 Agent 结算");
            }
            Err(error) => {
                self.set_status("停止失败，Agent 仍在运行");
                self.set_error(format!("停止失败：{error}"));
            }
        }
    }

    pub(super) fn respond_to_permission(&mut self, request_id: String, option_id: String) {
        let request_id = request_id.to_string();
        let option_id = option_id.to_string();
        let runtime = self.runtime.clone();
        let Some(dispatcher) = self.dispatcher.clone() else {
            return;
        };
        std::thread::Builder::new()
            .name("agent-runtime-permission".to_string())
            .spawn(move || {
                let message = match runtime.lock() {
                    Ok(mut manager) => manager
                        .respond_permission(&request_id, &option_id)
                        .err()
                        .unwrap_or_default(),
                    Err(_) => "Agent 运行时状态锁已损坏".to_string(),
                };
                dispatcher.permission_done(message);
            })
            .ok();
    }

    /// 权限回复结果回到主线程后落地。
    pub(super) fn apply_permission_result(&mut self, message: String) {
        if message.is_empty() {
            self.permission_json_value = "null".to_string();
            self.permission_changed_pending.set(true);
            self.set_status("已回复权限请求");
        } else {
            self.set_error(message);
        }
    }
}
