// =============================================================================
// agent_runtime_backend/qml_api.rs — QML 可见属性与方法包装
// =============================================================================
//
// 全部属性 READ 与 Q_INVOKABLE 在本文件转发到业务方法，并在末尾
// flush_pending() 一次发出业务层记账的 NOTIFY 信号。
// =============================================================================

use super::*;

impl super::qobject::AgentRuntimeBackend {
    /// 把业务层记账的 pending 信号一次性发出去。
    pub(super) fn flush_pending(mut self: Pin<&mut Self>) {
        let rust = self.rust();
        let conversation = rust.conversation_changed_pending.replace(false);
        let conversations = rust.conversations_changed_pending.replace(false);
        let opened = rust.conversation_opened_pending.replace(false);
        let agent = rust.agent_changed_pending.replace(false);
        let models = rust.models_changed_pending.replace(false);
        let running = rust.running_changed_pending.replace(false);
        let status = rust.status_changed_pending.replace(false);
        let last_error = rust.last_error_changed_pending.replace(false);
        let permission = rust.permission_changed_pending.replace(false);
        let mcp_status = rust.mcp_status_changed_pending.replace(false);
        if conversation {
            self.as_mut().conversation_changed();
        }
        if conversations {
            self.as_mut().conversations_changed();
        }
        if opened {
            self.as_mut().conversation_opened();
        }
        if agent {
            self.as_mut().agent_changed();
        }
        if models {
            self.as_mut().models_changed();
        }
        if running {
            self.as_mut().running_changed();
        }
        if status {
            self.as_mut().status_changed();
        }
        if last_error {
            self.as_mut().last_error_changed();
        }
        if permission {
            self.as_mut().permission_changed();
        }
        if mcp_status {
            self.as_mut().mcp_status_changed();
        }
    }

    pub(super) fn conversation_json(&self) -> qobject::QString {
        self.rust().conversation_json().into()
    }

    pub(super) fn conversations_json(&self) -> qobject::QString {
        self.rust().conversations_json().into()
    }

    pub(super) fn current_conversation_id(&self) -> qobject::QString {
        self.rust().current_conversation_id().into()
    }

    pub(super) fn current_agent_id(&self) -> qobject::QString {
        self.rust().current_agent_id().into()
    }

    pub(super) fn current_model(&self) -> qobject::QString {
        self.rust().current_model().into()
    }

    pub(super) fn models_json(&self) -> qobject::QString {
        self.rust().models_json().into()
    }

    pub(super) fn models_state(&self) -> qobject::QString {
        self.rust().models_state().into()
    }

    pub(super) fn models_error(&self) -> qobject::QString {
        self.rust().models_error().into()
    }

    pub(super) fn running(&self) -> bool {
        self.rust().running()
    }

    pub(super) fn status_text(&self) -> qobject::QString {
        self.rust().status_text().into()
    }

    pub(super) fn last_error(&self) -> qobject::QString {
        self.rust().last_error().into()
    }

    pub(super) fn permission_json(&self) -> qobject::QString {
        self.rust().permission_json().into()
    }

    pub(super) fn mcp_status_json(&self) -> qobject::QString {
        self.rust().mcp_status_json().into()
    }

    pub(super) fn set_project(
        mut self: Pin<&mut Self>,
        project_id: qobject::QString,
        project_title: qobject::QString,
    ) {
        self.as_mut()
            .rust_mut()
            .set_project(project_id.into(), project_title.into());
        self.as_mut().flush_pending();
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn set_scope(
        mut self: Pin<&mut Self>,
        owner: qobject::QString,
        project_id: qobject::QString,
        project_title: qobject::QString,
        root_starmap_id: qobject::QString,
        active_starmap_id: qobject::QString,
        path_segments_json: qobject::QString,
        route_key: qobject::QString,
    ) {
        self.as_mut().rust_mut().set_scope(
            owner.into(),
            project_id.into(),
            project_title.into(),
            root_starmap_id.into(),
            active_starmap_id.into(),
            path_segments_json.into(),
            route_key.into(),
        );
        self.as_mut().flush_pending();
    }

    pub(super) fn set_agent_catalog(mut self: Pin<&mut Self>, inventory_json: qobject::QString) {
        self.as_mut()
            .rust_mut()
            .set_agent_catalog(inventory_json.into());
        self.as_mut().flush_pending();
    }

    pub(super) fn set_agent(
        mut self: Pin<&mut Self>,
        agent_id: qobject::QString,
        agent_name: qobject::QString,
        launch_path: qobject::QString,
        protocol: qobject::QString,
        launch_args_json: qobject::QString,
    ) {
        self.as_mut().rust_mut().set_agent(
            agent_id.into(),
            agent_name.into(),
            launch_path.into(),
            protocol.into(),
            launch_args_json.into(),
        );
        self.as_mut().flush_pending();
    }

    pub(super) fn switch_agent(
        mut self: Pin<&mut Self>,
        agent_id: qobject::QString,
        agent_name: qobject::QString,
        launch_path: qobject::QString,
        protocol: qobject::QString,
        launch_args_json: qobject::QString,
    ) {
        self.as_mut().rust_mut().switch_agent(
            agent_id.into(),
            agent_name.into(),
            launch_path.into(),
            protocol.into(),
            launch_args_json.into(),
        );
        self.as_mut().flush_pending();
    }

    pub(super) fn new_conversation(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().new_conversation();
        self.as_mut().flush_pending();
    }

    pub(super) fn refresh_conversations(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().refresh_conversations();
        self.as_mut().flush_pending();
    }

    pub(super) fn open_conversation(mut self: Pin<&mut Self>, conversation_id: qobject::QString) {
        self.as_mut()
            .rust_mut()
            .open_conversation(conversation_id.into());
        self.as_mut().flush_pending();
    }

    pub(super) fn resume_conversation(mut self: Pin<&mut Self>, conversation_id: qobject::QString) {
        self.as_mut()
            .rust_mut()
            .resume_conversation(conversation_id.into());
        self.as_mut().flush_pending();
    }

    pub(super) fn delete_conversation(mut self: Pin<&mut Self>, conversation_id: qobject::QString) {
        self.as_mut()
            .rust_mut()
            .delete_conversation(conversation_id.into());
        self.as_mut().flush_pending();
    }

    pub(super) fn send_message(mut self: Pin<&mut Self>, text: qobject::QString) -> bool {
        let accepted = self.as_mut().rust_mut().send_message(text.into());
        self.as_mut().flush_pending();
        accepted
    }

    pub(super) fn cancel_turn(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().cancel_turn();
        self.as_mut().flush_pending();
    }

    pub(super) fn choose_model(mut self: Pin<&mut Self>, model: qobject::QString) {
        self.as_mut().rust_mut().choose_model(model.into());
        self.as_mut().flush_pending();
    }

    pub(super) fn refresh_models(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().refresh_models();
        self.as_mut().flush_pending();
    }

    pub(super) fn respond_to_permission(
        mut self: Pin<&mut Self>,
        request_id: qobject::QString,
        option_id: qobject::QString,
    ) {
        self.as_mut()
            .rust_mut()
            .respond_to_permission(request_id.into(), option_id.into());
        self.as_mut().flush_pending();
    }

    pub(super) fn copy_mcp_config(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().copy_mcp_config();
        self.as_mut().flush_pending();
    }

    pub(super) fn clear_error(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().clear_error();
        self.as_mut().flush_pending();
    }
}
