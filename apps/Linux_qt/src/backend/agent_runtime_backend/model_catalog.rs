// =============================================================================
// agent_runtime_backend/model_catalog.rs — 模型目录探测与选择
// =============================================================================
//
// 目录探测独立于聊天运行时，结果按“Agent ID + 真实启动路径”缓存；
// 迟到的旧 epoch 结果直接丢弃。
// =============================================================================

use super::*;

impl AgentRuntimeBackendRust {
    pub(super) fn current_model(&self) -> String {
        self.current_model_value().unwrap_or_default().into()
    }

    fn current_model_value(&self) -> Option<String> {
        self.model.clone().or_else(|| {
            self.conversation
                .as_ref()
                .filter(|conversation| self.conversation_matches_current_agent(conversation))
                .and_then(|conversation| conversation.model.clone())
        })
    }

    /// 恢复某个 CLI 自己最后一次确认的模型。原生绑定存在时以绑定为准，
    /// 即使值为空也表示用户明确选择了默认模型，不能再拿旧轮次覆盖。
    pub(super) fn restored_model_for_executor(
        conversation: &AgentConversation,
        agent_id: &str,
        launch_path: &str,
    ) -> Option<String> {
        if let Some(model) = conversation.executor_model(agent_id, launch_path) {
            return model;
        }
        if let Some(binding) = conversation.native_session(agent_id, launch_path) {
            return binding.model.clone();
        }
        if let Some(turn) = conversation
            .turns
            .iter()
            .rev()
            .find(|turn| turn.agent_id == agent_id && turn.launch_path == launch_path)
        {
            return turn.model.clone();
        }
        (conversation.agent_id == agent_id && conversation.launch_path == launch_path)
            .then(|| conversation.model.clone())
            .flatten()
    }

    pub(super) fn models_json(&self) -> String {
        serde_json::to_string(&self.available_models).unwrap_or_else(|_| "[]".to_string())
    }

    pub(super) fn models_state(&self) -> String {
        self.models_state_value.clone()
    }

    pub(super) fn models_error(&self) -> String {
        self.models_error_value.clone()
    }

    pub(super) fn model_cache_key(&self) -> String {
        executor_identity(
            &self.agent_id,
            &self.launch_path,
            &self.protocol,
            &self.launch_args,
        )
    }

    fn set_models_state(&mut self, state: &str) {
        if self.models_state_value == state {
            return;
        }
        self.models_state_value = state.to_string();
        self.models_changed_pending.set(true);
    }

    /// 切换 Agent/会话时先清掉上一个 Agent 的模型，再恢复该 Agent 自己的
    /// 缓存；真正的协议目录由 [`Self::start_model_probe`] 在后台拉取。
    pub(super) fn reset_models_for_agent(&mut self) {
        self.available_models.clear();
        self.models_probed_for.clear();
        self.models_error_value.clear();
        self.model_probe_epoch.fetch_add(1, Ordering::SeqCst);
        if self.agent_id.is_empty() {
            self.models_state_value = "none".to_string();
        } else {
            if let Some(models) = self.model_cache.get(&self.model_cache_key()) {
                self.available_models = models.clone();
            }
            // 没有作品上下文时无法启动探测，先明确显示默认模型；
            // set_project 后会重新进入 loading 并主动探测。
            self.models_state_value = if self.project_id.is_empty() {
                "default".to_string()
            } else {
                "loading".to_string()
            };
        }
        self.models_changed_pending.set(true);
    }

    /// 用各家官方机器接口独立查询模型目录。探测不创建 Core 对话、不启动
    /// MCP，也不占用聊天运行时锁；失败只改变选择器状态，不阻塞发送。
    pub(super) fn start_model_probe(&mut self, refresh: bool) {
        if self.agent_id.is_empty() || self.launch_path.is_empty() {
            return;
        }
        if self.project_id.is_empty() {
            self.set_models_state("default");
            return;
        }
        let key = self.model_cache_key();
        if self.models_probed_for == key && !refresh {
            return;
        }
        self.models_probed_for = key.clone();
        let epoch = self.model_probe_epoch.fetch_add(1, Ordering::SeqCst) + 1;
        self.models_state_value = "loading".to_string();
        self.models_error_value.clear();
        self.models_changed_pending.set(true);

        let ctx = match self.model_probe_context() {
            Ok(ctx) => ctx,
            Err(error) => {
                log::warn!("[agent] 无法准备模型目录探测：{error}");
                self.models_error_value = error;
                if self.available_models.is_empty() {
                    self.models_state_value = "error".to_string();
                } else {
                    self.models_state_value = "ready".to_string();
                }
                self.models_changed_pending.set(true);
                return;
            }
        };

        let Some(dispatcher) = self.dispatcher.clone() else {
            return;
        };
        if let Err(error) = std::thread::Builder::new()
            .name("agent-model-probe".to_string())
            .spawn(move || {
                let result = crate::agent_runtime::model_catalog::query_models(&ctx, refresh);
                dispatcher.model_probe_done(key, epoch, result);
            })
        {
            // 线程创建失败也必须结束 loading，不能让选择器永远转圈。
            self.models_error_value = format!("无法启动模型目录探测：{error}");
            self.models_state_value = if self.available_models.is_empty() {
                "error".to_string()
            } else {
                "ready".to_string()
            };
            self.models_changed_pending.set(true);
        }
    }

    /// 模型目录探测结果回到主线程后落地。
    pub(super) fn apply_model_probe(
        &mut self,
        key: &str,
        epoch: u64,
        result: Result<ModelProbeResult, String>,
    ) {
        if self.models_probed_for != key || self.model_probe_epoch.load(Ordering::SeqCst) != epoch {
            return;
        }
        match result {
            Ok(ModelProbeResult::Models {
                mut models,
                default_model,
            }) => {
                if let Some(default_model) = default_model.as_ref() {
                    for model in models.iter_mut() {
                        model.is_default = model.id == *default_model;
                    }
                }
                self.models_error_value.clear();
                if models.is_empty() {
                    self.available_models.clear();
                    self.models_state_value = "default".to_string();
                } else {
                    self.available_models = models.clone();
                    self.model_cache.insert(key.to_string(), models);
                    self.models_state_value = "ready".to_string();
                }
            }
            Ok(ModelProbeResult::Unsupported { message }) => {
                log::warn!("[agent] 该 Agent 不提供模型目录：{message}");
                self.available_models.clear();
                self.model_cache.remove(key);
                self.models_error_value = message;
                self.models_state_value = "unsupported".to_string();
            }
            Err(error) => {
                log::warn!("[agent] 模型目录探测失败：{error}");
                self.models_state_value = if self.available_models.is_empty() {
                    "error".to_string()
                } else {
                    "ready".to_string()
                };
                self.models_error_value = error;
            }
        }
        self.models_changed_pending.set(true);
    }

    /// 探测上下文没有 Core 会话、原生 resume 身份和 MCP；它只借用当前 CLI
    /// 的安装路径与独立工作目录去查询官方模型目录。
    fn model_probe_context(&self) -> Result<AgentLaunchContext, String> {
        let (app_data_root, projects_root, actual_project_id) = self.launch_roots()?;
        let working_dir = self.ensure_working_dir(&app_data_root)?;
        Ok(self.base_launch_context(
            app_data_root,
            projects_root,
            actual_project_id,
            String::new(),
            None,
            None,
            Vec::new(),
            McpScope::default(),
            working_dir,
        ))
    }

    pub(super) fn choose_model(&mut self, model: String) {
        let model = model.to_string();
        self.model = if model.is_empty() { None } else { Some(model) };
        self.model_preferences
            .insert(self.model_cache_key(), self.model.clone());
        let api = self.core_api();
        let matches_current = self
            .conversation
            .as_ref()
            .is_some_and(|conversation| self.conversation_matches_current_agent(conversation));
        if let (Some(conversation), Some(api)) = (self.conversation.as_mut(), api) {
            // 模型偏好按 agentId + launchPath 独立保存，不要求该 CLI 已有
            // native session；这样从未发送过的新 CLI 也能记住选择。
            conversation.set_executor_model(
                &self.agent_id,
                &self.launch_path,
                self.model.clone(),
                now_ms(),
            );
            if matches_current {
                conversation.model = self.model.clone();
            }
            conversation.updated_at_ms = now_ms();
            if let Err(error) = api.save_agent_conversation(conversation) {
                self.set_error(format!("保存模型选择失败：{error}"));
            }
        }
        self.models_state_value = if self.model.is_some() {
            "ready".to_string()
        } else {
            "default".to_string()
        };
        self.models_changed_pending.set(true);
        self.emit_conversation();
    }

    pub(super) fn refresh_models(&mut self) {
        self.models_probed_for.clear();
        self.model_probe_epoch.fetch_add(1, Ordering::SeqCst);
        self.start_model_probe(true);
    }
}
