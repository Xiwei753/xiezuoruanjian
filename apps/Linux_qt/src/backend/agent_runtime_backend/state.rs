// =============================================================================
// agent_runtime_backend/state.rs — 属性读取与运行时状态记账
// =============================================================================
//
// QML 属性 getter 直接读取业务状态，set_* 统一记账 pending NOTIFY；
// 运行时关闭把可能阻塞的 shutdown 放到独立线程，并用 epoch 防止误杀新会话。
// =============================================================================

use super::*;

impl AgentRuntimeBackendRust {
    pub(super) fn running(&self) -> bool {
        self.running_value
    }

    pub(super) fn status_text(&self) -> String {
        self.status_text_value.clone()
    }

    pub(super) fn last_error(&self) -> String {
        self.last_error_value.clone()
    }

    pub(super) fn permission_json(&self) -> String {
        self.permission_json_value.clone()
    }

    pub(super) fn mcp_status_json(&self) -> String {
        self.mcp_status_json_value.clone()
    }

    pub(super) fn core_api(&self) -> Option<writer_core::api::service::WriterCoreApi> {
        self.app_ref.with_app(|app| app.core_api()).ok().flatten()
    }

    pub(super) fn set_error(&mut self, message: impl Into<String>) {
        let message = message.into();
        if self.last_error_value == message {
            return;
        }
        self.last_error_value = message;
        self.last_error_changed_pending.set(true);
    }

    pub(super) fn set_status(&mut self, message: impl Into<String>) {
        let message = message.into();
        if self.status_text_value == message {
            return;
        }
        self.status_text_value = message;
        self.status_changed_pending.set(true);
    }

    pub(super) fn set_running(&mut self, running: bool, status: &str) {
        if self.running_value != running {
            self.running_value = running;
            self.running_changed_pending.set(true);
        }
        self.set_status(status);
    }

    pub(super) fn clear_error(&mut self) {
        self.set_error("");
    }

    pub(super) fn cancel_runtime_only(&self, reason: CloseReason) {
        // 关闭进程可能等待子进程退出，不能在 UI 线程同步做；epoch 用来防止
        // 延迟执行的 shutdown 把用户随后启动的新会话一并关掉。
        let epoch = self.runtime_epoch.fetch_add(1, Ordering::SeqCst) + 1;
        let runtime = self.runtime.clone();
        let runtime_epoch = self.runtime_epoch.clone();
        std::thread::Builder::new()
            .name("agent-runtime-shutdown".to_string())
            .spawn(move || {
                if runtime_epoch.load(Ordering::SeqCst) != epoch {
                    return;
                }
                if let Ok(mut manager) = runtime.lock() {
                    if runtime_epoch.load(Ordering::SeqCst) == epoch {
                        manager.shutdown(reason);
                    }
                }
            })
            .ok();
    }
}

impl Default for AgentRuntimeBackendRust {
    fn default() -> Self {
        Self::new(AppRef::default())
    }
}
