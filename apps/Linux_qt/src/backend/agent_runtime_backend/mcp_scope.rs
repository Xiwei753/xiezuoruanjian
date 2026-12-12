// =============================================================================
// agent_runtime_backend/mcp_scope.rs — MCP 作用域与接入配置
// =============================================================================
//
// 固定本轮 MCP 读写范围，维护连接状态，并导出外部 TUI 可用的
// sujian-mcp 接入信息。
// =============================================================================

use super::*;

impl AgentRuntimeBackendRust {
    fn update_mcp_status(&mut self) {
        let Some((app_data_root, projects_root, project_id)) = self
            .app_ref
            .with_app(|app| app.agent_project_context())
            .ok()
            .flatten()
        else {
            self.mcp_status_json_value = serde_json::json!({
                "status": "没有已打开的作品",
                "available": false
            })
            .to_string();
            self.mcp_status_changed_pending.set(true);
            return;
        };
        let scope = self.mcp_scope_for(&project_id);
        let binding = bind_current_project(&app_data_root, &projects_root, &scope);
        let working_dir = agent_working_dir(Path::new(&app_data_root), &self.agent_id);
        self.mcp_status_json_value = serde_json::json!({
            "status": binding.status,
            "available": binding.launch.is_some(),
            "command": binding.command,
            "projectId": scope.project_id,
            "rootStarmapId": scope.root_starmap_id,
            "activeStarmapId": scope.active_starmap_id,
            "routeKey": scope.route_key,
            "workingDir": working_dir.to_string_lossy(),
        })
        .to_string();
        self.mcp_status_changed_pending.set(true);
    }

    /// 复制当前作品可用的 sujian-mcp 接入信息。外部 TUI 各家的 MCP 配置
    /// 外壳不同，这里只提供通用的 `command` / `args` / `env`，由用户按
    /// 对应 TUI 的语法接入；终端工作目录仍是用户 HOME。
    pub(super) fn copy_mcp_config(&mut self) {
        let Some((app_data_root, projects_root, actual_project_id)) = self
            .app_ref
            .with_app(|app| app.agent_project_context())
            .ok()
            .flatten()
        else {
            self.set_error("没有已打开的作品，无法生成 MCP 配置".to_string());
            return;
        };
        let scope = self.mcp_scope_for(&actual_project_id);
        let binding = bind_current_project(&app_data_root, &projects_root, &scope);
        let Some(launch) = binding.launch else {
            self.set_error(binding.status);
            return;
        };
        let env: serde_json::Map<String, serde_json::Value> = launch
            .env
            .iter()
            .map(|(key, value)| (key.clone(), serde_json::Value::String(value.clone())))
            .collect();
        let config = serde_json::json!({
            "command": launch.command,
            "args": launch.args,
            "env": env,
        });
        let text = serde_json::to_string_pretty(&config).unwrap_or_else(|_| "{}".to_string());
        match arboard::Clipboard::new().and_then(|mut clipboard| clipboard.set_text(text)) {
            Ok(_) => {
                self.set_error(String::new());
                self.set_status("MCP 接入信息已复制，请按外部 TUI 的 MCP 配置语法填入");
            }
            Err(error) => self.set_error(format!("复制 MCP 接入信息失败：{error}")),
        }
    }

    pub(super) fn launch_roots(&self) -> Result<(String, String, String), String> {
        if self.agent_id.is_empty() || self.launch_path.is_empty() {
            return Err("请先在 AI 面板中选择本机 Agent".to_string());
        }
        let (app_data_root, projects_root, actual_project_id) = self
            .app_ref
            .with_app(|app| app.agent_project_context())
            .map_err(|error| error.to_string())?
            .ok_or_else(|| "请先打开工作区".to_string())?;
        Ok((app_data_root, projects_root, actual_project_id))
    }

    /// 读取根星图在 Core 中真实的作品归属。根图有 `projectId` 时以它为准；
    /// 未绑定或读取失败都返回空，宁可缩小范围也不回填当前选中作品。
    fn root_starmap_project_id(&self, root_starmap_id: &str) -> String {
        let Some(api) = self.core_api() else {
            return String::new();
        };
        match api.get_starmap(root_starmap_id) {
            Ok(meta) => meta.project_id.unwrap_or_default(),
            Err(error) => {
                log::warn!(
                    "[agent] 无法读取根星图 {} 的作品归属：{}",
                    root_starmap_id,
                    error
                );
                String::new()
            }
        }
    }

    /// 组装本次请求固定的 MCP 作用域。有根图时作品归属必须来自 Core 的根图
    /// meta，UI 传入的旧作品 ID 即使非空也不能把独立星图重新贴回作品；无根图
    /// 且 UI 从未下发范围时才允许回退到当前选中作品。
    pub(super) fn mcp_scope_for(&self, actual_project_id: &str) -> McpScope {
        let root_starmap_id = self.mcp_scope.root_starmap_id.clone();
        let project_id = if !root_starmap_id.is_empty() {
            self.root_starmap_project_id(&root_starmap_id)
        } else if self.mcp_scope_explicit {
            // 明确没有作品时保持为空，不把上次选中的作品带进来。
            self.mcp_scope.project_id.clone()
        } else {
            actual_project_id.to_string()
        };
        McpScope {
            project_id,
            root_starmap_id,
            active_starmap_id: self.mcp_scope.active_starmap_id.clone(),
            path_segments_json: if self.mcp_scope.path_segments_json.trim().is_empty() {
                "[]".to_string()
            } else {
                self.mcp_scope.path_segments_json.clone()
            },
            route_key: self.mcp_scope.route_key.clone(),
            executor: if self.agent_id.is_empty() {
                String::new()
            } else {
                format!("{}|{}", self.agent_id, self.launch_path)
            },
        }
    }

    pub(super) fn set_scope(
        &mut self,
        owner: String,
        project_id: String,
        project_title: String,
        root_starmap_id: String,
        active_starmap_id: String,
        path_segments_json: String,
        route_key: String,
    ) {
        let owner = owner.to_string();
        let project_id = project_id.to_string();
        let project_title = project_title.to_string();
        let root_starmap_id = root_starmap_id.to_string();
        let active_starmap_id = active_starmap_id.to_string();
        let path_segments_json = path_segments_json.to_string();
        let route_key = route_key.to_string();
        let next_scope = McpScope {
            project_id: project_id.clone(),
            root_starmap_id,
            active_starmap_id,
            path_segments_json: if path_segments_json.trim().is_empty() {
                "[]".to_string()
            } else {
                path_segments_json
            },
            route_key,
            // 执行者身份在 launch_context 中按当前 Agent 重新填入，存储的
            // scope 只比较作品/画布身份，避免切换 CLI 后误判为换图。
            executor: String::new(),
        };
        self.mcp_scope_explicit = true;

        // 正在执行的轮次可能属于另一个 AI 工作区。此时只记录下一次发送要
        // 用的 scope，不关闭原生进程，也不把不属于调用方的轮次标成取消。
        let turn_belongs_to_owner =
            !self.running_value || self.turn_owner.is_empty() || self.turn_owner == owner;

        if self.project_id == project_id {
            self.project_title = project_title;
            if self.mcp_scope == next_scope {
                self.scope_owner = owner;
                return;
            }
            if self.running_value && !turn_belongs_to_owner {
                self.mcp_scope = next_scope;
                self.scope_owner = owner;
                self.update_mcp_status();
                return;
            }
            // 换星图只换 MCP 作用域和原生 broker；Core 会话、历史与模型都原位
            // 保留，下一次发送会在同一 Core 对话里用新范围重建原生会话。
            if self.running_value {
                self.abandon_active_turn();
            }
            self.cancel_runtime_only(CloseReason::UserSwitch("切换星图".to_string()));
            self.mcp_scope = next_scope;
            self.scope_owner = owner;
            self.active_turn_id.clear();
            self.ignored_turn_id.clear();
            self.cancelling_turn_id.clear();
            self.turn_owner.clear();
            self.permission_json_value = "null".to_string();
            self.permission_changed_pending.set(true);
            let status = if self.conversation.is_some() {
                "已切换到当前星图，下一次请求继续当前对话"
            } else {
                "未开始会话"
            };
            self.set_running(false, status);
            self.update_mcp_status();
            return;
        }

        if self.running_value && !turn_belongs_to_owner {
            // 作品切换会清空 Core 会话，不能覆盖另一工作区仍在执行的轮次；
            // 先只更新 MCP scope，等该轮结束后的下一次发送再完成作品切换。
            self.mcp_scope = next_scope;
            self.scope_owner = owner;
            self.update_mcp_status();
            return;
        }

        if self.running_value {
            self.abandon_active_turn();
        }
        self.cancel_runtime_only(CloseReason::UserSwitch("切换作品".to_string()));
        self.project_id = project_id;
        self.project_title = project_title;
        self.mcp_scope = next_scope;
        self.scope_owner = owner;
        self.conversation = None;
        self.model = None;
        self.reset_models_for_agent();
        self.active_turn_id.clear();
        self.ignored_turn_id.clear();
        self.cancelling_turn_id.clear();
        self.turn_owner.clear();
        self.set_running(false, "未开始会话");
        self.permission_json_value = "null".to_string();
        self.permission_changed_pending.set(true);
        self.emit_conversation();
        self.update_mcp_status();
        self.refresh_conversations_list();
        self.start_model_probe(false);
    }
}
