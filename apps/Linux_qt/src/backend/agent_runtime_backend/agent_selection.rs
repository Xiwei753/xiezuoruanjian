// =============================================================================
// agent_runtime_backend/agent_selection.rs — Agent 选择与启动上下文
// =============================================================================
//
// 按已安装清单解析可恢复的协议描述，校验执行者选择，并组装本轮
// `AgentLaunchContext`（工作目录、原生 resume 身份、MCP 范围）。
// =============================================================================

use super::*;

impl AgentRuntimeBackendRust {
    pub(super) fn current_agent_id(&self) -> String {
        self.agent_id.clone().into()
    }

    pub(super) fn current_executor_identity(&self) -> String {
        executor_identity(
            &self.agent_id,
            &self.launch_path,
            &self.protocol,
            &self.launch_args,
        )
    }

    pub(super) fn set_agent_catalog(&mut self, inventory_json: String) {
        let text = inventory_json.to_string();
        if let Ok(inventory) = serde_json::from_str::<AgentInventory>(&text) {
            self.agent_catalog = inventory.installed;
        }
    }

    /// 历史会话只能按“同一 Agent ID + 同一真实启动路径”恢复协议描述。
    /// 找不到时返回 `None`，由调用方明确提示用户重新选择，而不是沿用上一个
    /// Agent 的参数。
    pub(super) fn resolve_descriptor(
        &self,
        agent_id: &str,
        launch_path: &str,
    ) -> Option<(String, Vec<String>, String)> {
        let installation = self.agent_catalog.iter().find(|installation| {
            installation.descriptor.id == agent_id
                && installation.candidates.iter().any(|candidate| {
                    (candidate.executable.launch_path == launch_path
                        || candidate.executable.canonical_path.as_deref() == Some(launch_path))
                        && (agent_id != "opencode" || candidate.probe.is_supported())
                })
        })?;
        let descriptor = &installation.descriptor;
        Some((
            descriptor.protocol.clone(),
            descriptor.launch.args.clone(),
            descriptor.name.clone(),
        ))
    }

    /// OpenCode 的实际启动选择必须来自已确认 major=2 的候选；不能只相信
    /// QML 传来的路径字符串。Codex 继续使用原有选择规则。
    pub(super) fn validate_agent_selection(
        &self,
        agent_id: &str,
        launch_path: &str,
    ) -> Result<(), String> {
        if agent_id != "opencode" {
            return Ok(());
        }
        let installation = self
            .agent_catalog
            .iter()
            .find(|installation| installation.descriptor.id == agent_id)
            .ok_or_else(|| {
                "需要 OpenCode 2.x：当前安装清单中没有与 OpenCode 2.x 兼容的安装，请先安装或选择 OpenCode 2.x"
                    .to_string()
            })?;
        let candidate = installation
            .candidates
            .iter()
            .find(|candidate| {
                candidate.executable.launch_path == launch_path
                    || candidate.executable.canonical_path.as_deref() == Some(launch_path)
            })
            .ok_or_else(|| {
                format!(
                    "需要 OpenCode 2.x：{launch_path} 不是当前已发现的兼容安装，请重新选择 OpenCode 2.x"
                )
            })?;
        if !candidate.probe.is_supported() {
            return Err(candidate
                .probe
                .error
                .clone()
                .unwrap_or_else(|| format!("需要 OpenCode 2.x：{launch_path} 的版本不兼容")));
        }
        Ok(())
    }

    pub(super) fn set_project(&mut self, project_id: String, project_title: String) {
        self.set_scope(
            "project".into(),
            project_id,
            project_title,
            "".into(),
            "".into(),
            "[]".into(),
            "".into(),
        );
    }

    pub(super) fn set_agent(
        &mut self,
        agent_id: String,
        agent_name: String,
        launch_path: String,
        protocol: String,
        launch_args_json: String,
    ) {
        let agent_id = agent_id.to_string();
        let launch_path = launch_path.to_string();
        let protocol = protocol.to_string();
        let launch_args: Vec<String> =
            serde_json::from_str(&launch_args_json.to_string()).unwrap_or_default();
        if let Err(error) = self.validate_agent_selection(&agent_id, &launch_path) {
            self.set_error(error);
            return;
        }
        if self.agent_id == agent_id
            && self.launch_path == launch_path
            && self.protocol == protocol
            && self.launch_args == launch_args
        {
            // 同一选择被 QML 重复同步时不再重建进程；但如果模型探测尚未
            // 开始（例如先 set_agent、后 set_project），补一次启动。
            self.start_model_probe(false);
            return;
        }
        if self.running_value {
            self.abandon_active_turn();
        }
        self.cancel_runtime_only(CloseReason::UserSwitch("切换 CLI".to_string()));
        // 模型选择独立于原生会话保存；即使这个 CLI 还没发送过消息，
        // 切换回来也要恢复用户上次的选择（包括明确选择默认模型）。
        let target_key = executor_identity(&agent_id, &launch_path, &protocol, &launch_args);
        let restored_model = match self.model_preferences.get(&target_key) {
            Some(model) => model.clone(),
            None => self.conversation.as_ref().and_then(|conversation| {
                Self::restored_model_for_executor(conversation, &agent_id, &launch_path)
            }),
        };
        self.agent_id = agent_id;
        self.agent_name = agent_name.to_string();
        self.launch_path = launch_path;
        self.protocol = protocol;
        self.launch_args = launch_args;
        // 切换 CLI 只改变下一轮执行者，当前素笺会话、历史与列表都保留。
        // 原生 session 身份按 CLI 分桶，旧执行者的 ID 不会传给新执行者。
        self.active_turn_id.clear();
        self.ignored_turn_id.clear();
        self.cancelling_turn_id.clear();
        // 旧 CLI 的权限请求不能留到新执行者界面上。
        self.permission_json_value = "null".to_string();
        self.permission_changed_pending.set(true);
        self.model = restored_model;
        self.reset_models_for_agent();
        self.agent_changed_pending.set(true);
        if self.agent_id.is_empty() {
            self.set_status("请在 AI 面板中选择本机已安装的 CLI");
        } else {
            self.set_status(format!("已选择 {}", self.agent_name));
        }
        self.start_model_probe(false);
    }

    #[allow(dead_code)]
    pub(super) fn switch_agent(
        &mut self,
        agent_id: String,
        agent_name: String,
        launch_path: String,
        protocol: String,
        launch_args_json: String,
    ) {
        self.set_agent(
            agent_id,
            agent_name,
            launch_path,
            protocol,
            launch_args_json,
        );
    }

    pub(super) fn ensure_working_dir(&self, app_data_root: &str) -> Result<PathBuf, String> {
        let working_dir = agent_working_dir(Path::new(app_data_root), &self.agent_id);
        std::fs::create_dir_all(&working_dir).map_err(|error| {
            format!(
                "无法创建 Agent 独立工作目录 {}：{error}",
                working_dir.display()
            )
        })?;
        Ok(working_dir)
    }

    pub(super) fn base_launch_context(
        &self,
        app_data_root: String,
        projects_root: String,
        actual_project_id: String,
        conversation_id: String,
        resume_native_session_id: Option<String>,
        model: Option<String>,
        mcp_servers: Vec<McpServerLaunch>,
        mcp_scope: McpScope,
        working_dir: PathBuf,
    ) -> AgentLaunchContext {
        let conversation_project_id = if self.project_id.is_empty() {
            actual_project_id
        } else {
            self.project_id.clone()
        };
        AgentLaunchContext {
            agent_id: self.agent_id.clone(),
            agent_name: self.agent_name.clone(),
            protocol: self.protocol.clone(),
            launch_path: self.launch_path.clone(),
            launch_args: self.launch_args.clone(),
            working_dir,
            app_data_root: PathBuf::from(app_data_root),
            projects_root: PathBuf::from(projects_root),
            mcp_socket_dir: None,
            conversation_id,
            project_id: conversation_project_id,
            project_title: self.project_title.clone(),
            mcp_scope,
            resume_native_session_id,
            model,
            mcp_servers,
        }
    }

    pub(super) fn launch_context(&self) -> Result<AgentLaunchContext, String> {
        let (conversation_id, resume_native_session_id) = self
            .conversation
            .as_ref()
            .map(|conversation| {
                (
                    conversation.id.clone(),
                    self.resume_session_id_for_current_agent(conversation),
                )
            })
            .ok_or_else(|| "AI 会话尚未创建".to_string())?;
        let (app_data_root, projects_root, actual_project_id) = self.launch_roots()?;
        let mcp_scope = self.mcp_scope_for(&actual_project_id);
        let binding = bind_current_project(&app_data_root, &projects_root, &mcp_scope);
        let mcp_servers = binding.launch.clone().into_iter().collect();
        let working_dir = self.ensure_working_dir(&app_data_root)?;
        Ok(self.base_launch_context(
            app_data_root,
            projects_root,
            actual_project_id,
            conversation_id,
            resume_native_session_id,
            self.model.clone(),
            mcp_servers,
            mcp_scope,
            working_dir,
        ))
    }
}
