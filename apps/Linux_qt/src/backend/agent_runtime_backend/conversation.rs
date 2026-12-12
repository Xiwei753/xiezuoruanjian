// =============================================================================
// agent_runtime_backend/conversation.rs — 会话列表与当前会话生命周期
// =============================================================================
//
// 当前/历史会话的序列化读取、打开、恢复、删除与新建；切换会话前先放弃
// 未完成轮次并换掉原生进程，Core 对话身份只在真正发送时建立。
// =============================================================================

use super::*;

impl AgentRuntimeBackendRust {
    pub(super) fn conversation_json(&self) -> String {
        serde_json::to_string(&self.conversation).unwrap_or_else(|_| "null".to_string())
    }

    pub(super) fn conversations_json(&self) -> String {
        serde_json::to_string(&self.conversations).unwrap_or_else(|_| "[]".to_string())
    }

    pub(super) fn current_conversation_id(&self) -> String {
        self.conversation
            .as_ref()
            .map(|conversation| conversation.id.clone())
            .unwrap_or_default()
    }

    pub(super) fn conversation_matches_current_agent(
        &self,
        conversation: &AgentConversation,
    ) -> bool {
        conversation.agent_id == self.agent_id
            && conversation.launch_path == self.launch_path
            && conversation.agent_protocol == self.protocol
            && conversation.agent_launch_args == self.launch_args
    }

    /// 只恢复当前 CLI 自己的原生会话。旧会话文件没有映射表时，只有会话
    /// 记录的执行者与当前选择完全一致才允许使用旧字段兜底。
    pub(super) fn resume_session_id_for_current_agent(
        &self,
        conversation: &AgentConversation,
    ) -> Option<String> {
        conversation
            .native_session_for(&self.agent_id, &self.launch_path)
            .map(str::to_string)
            .or_else(|| {
                if self.conversation_matches_current_agent(conversation) {
                    conversation
                        .native_session_id
                        .clone()
                        .filter(|id| !id.is_empty())
                } else {
                    None
                }
            })
    }

    pub(super) fn emit_conversation(&mut self) {
        self.conversation_changed_pending.set(true);
    }

    pub(super) fn refresh_conversations_list(&mut self) {
        let Some(api) = self.core_api() else {
            return;
        };
        match api.list_agent_conversations(Some(self.project_id.as_str())) {
            Ok(conversations) => {
                self.conversations = conversations;
                self.conversations_changed_pending.set(true);
            }
            Err(error) => self.set_error(format!("读取 AI 会话列表失败：{error}")),
        }
    }

    pub(super) fn ensure_conversation(&mut self) -> Result<AgentConversation, String> {
        if let Some(conversation) = self.conversation.clone() {
            return Ok(conversation);
        }
        let Some(api) = self.core_api() else {
            return Err("当前工作区不可用".to_string());
        };
        let conversation = api
            .create_agent_conversation(
                &self.project_id,
                &self.agent_id,
                &self.agent_name,
                &self.launch_path,
                &self.protocol,
                &self.launch_args,
                ADAPTER_VERSION,
                "新会话",
                self.model.clone(),
                now_ms(),
            )
            .map_err(|error| format!("创建 AI 会话失败：{error}"))?;
        self.conversation = Some(conversation.clone());
        self.emit_conversation();
        self.refresh_conversations_list();
        Ok(conversation)
    }

    pub(super) fn new_conversation(&mut self) {
        if self.running_value {
            self.abandon_active_turn();
        }
        // 新会话不能复用上一段原生 session；同时换掉运行中的进程。
        self.cancel_runtime_only(CloseReason::UserSwitch("新建会话".to_string()));
        self.conversation = None;
        self.reset_models_for_agent();
        self.active_turn_id.clear();
        self.ignored_turn_id.clear();
        self.cancelling_turn_id.clear();
        self.permission_json_value = "null".to_string();
        self.permission_changed_pending.set(true);
        self.emit_conversation();
        self.set_running(false, "新会话");
        // 新会话也不提前创建 Core 聊天或原生会话；第一条消息发送时才建立。
        self.start_model_probe(false);
    }

    pub(super) fn refresh_conversations(&mut self) {
        self.refresh_conversations_list();
    }

    pub(super) fn open_conversation(&mut self, conversation_id: String) {
        let conversation_id = conversation_id.to_string();
        if self
            .conversation
            .as_ref()
            .is_some_and(|conversation| conversation.id == conversation_id)
        {
            // 重复打开同一会话不能重建原生进程；发送消息仍复用现有实例。
            self.set_status("已打开会话");
            return;
        }
        let Some(api) = self.core_api() else {
            self.set_error("当前工作区不可用");
            return;
        };
        match api.load_agent_conversation(&conversation_id) {
            Ok(Some(mut conversation)) => {
                if conversation.project_id != self.project_id {
                    self.set_error("该会话不属于当前作品");
                    return;
                }
                if conversation.status == AgentConversationStatus::Running {
                    conversation.status = AgentConversationStatus::Idle;
                    let _ = api.save_agent_conversation(&conversation);
                }
                if self.running_value {
                    self.abandon_active_turn();
                }
                self.cancel_runtime_only(CloseReason::UserSwitch("打开其他会话".to_string()));
                self.agent_id = conversation.agent_id.clone();
                self.agent_name = conversation.agent_name.clone();
                self.launch_path = conversation.launch_path.clone();
                // 先使用会话持久化的启动描述，避免混入上一个 Agent 的参数；
                // 再从当前安装清单按真实路径重新解析并覆盖。
                self.protocol = conversation.agent_protocol.clone();
                self.launch_args = conversation.agent_launch_args.clone();
                if let Some((protocol, launch_args, agent_name)) =
                    self.resolve_descriptor(&conversation.agent_id, &conversation.launch_path)
                {
                    self.protocol = protocol.clone();
                    self.launch_args = launch_args.clone();
                    self.agent_name = agent_name.clone();
                    conversation.agent_protocol = protocol;
                    conversation.agent_launch_args = launch_args;
                    conversation.agent_name = agent_name;
                    conversation.agent_adapter_version = ADAPTER_VERSION;
                    let _ = api.save_agent_conversation(&conversation);
                } else {
                    if conversation.agent_id == "opencode" {
                        // 旧会话可能绑定到 OpenCode 1.x 或已失效路径。保留 Core
                        // 聊天内容，但不把旧路径交给 ACP；用户可切换到已发现的
                        // OpenCode 2.x 后继续。
                        self.set_error(
                            "该会话使用的 OpenCode 安装不兼容或已不存在：需要 OpenCode 2.x。请在 AI 面板重新选择已发现的 OpenCode 2.x；素笺聊天记录已保留",
                        );
                        self.launch_path.clear();
                    } else {
                        self.set_error(
                            "该会话使用的 Agent 安装已不存在，请重新选择 Agent 后再发送消息",
                        );
                    }
                }
                self.model = Self::restored_model_for_executor(
                    &conversation,
                    &self.agent_id,
                    &self.launch_path,
                );
                self.conversation = Some(conversation);
                self.reset_models_for_agent();
                self.active_turn_id.clear();
                self.cancelling_turn_id.clear();
                self.set_running(false, "已打开会话");
                self.permission_json_value = "null".to_string();
                self.permission_changed_pending.set(true);
                self.emit_conversation();
                self.agent_changed_pending.set(true);
                // 只有显式打开历史会话才允许界面反向同步 CLI/模型选择。
                self.conversation_opened_pending.set(true);
                self.start_model_probe(false);
            }
            Ok(None) => self.set_error("AI 会话不存在"),
            Err(error) => self.set_error(format!("读取 AI 会话失败：{error}")),
        }
    }

    pub(super) fn resume_conversation(&mut self, conversation_id: String) {
        self.open_conversation(conversation_id);
        self.set_status("已恢复会话，发送消息时继续使用原生 session");
    }

    pub(super) fn delete_conversation(&mut self, conversation_id: String) {
        let conversation_id = conversation_id.to_string();
        let Some(api) = self.core_api() else {
            return;
        };
        match api.delete_agent_conversation(&conversation_id) {
            Ok(()) => {
                if self
                    .conversation
                    .as_ref()
                    .is_some_and(|conversation| conversation.id == conversation_id)
                {
                    self.new_conversation();
                }
                self.refresh_conversations_list();
            }
            Err(error) => self.set_error(format!("删除 AI 会话失败：{error}")),
        }
    }
}
