// =============================================================================
// app_navigation.rs — Qt 客户端的应用导航事务层
// =============================================================================
//
// 引用了什么：
// - crate::backend::AppRef：共享的平台后端状态。
// - qmetaobject::QString：AppBackend 领域方法使用的字符串类型。
// - serde_json：解析 Core 返回的 JSON envelope。
//
// 干什么的：
// - 持有 Qt 专属的路由、上次导航与 appState 快照状态（不进入 writer_core）。
// - 提供打开写作区 / 星图 / 工作台、恢复与切换工作区、刷新 appState 与
//   应用变更结果的事务方法；只调用平台侧 AppBackend。
// - 错误以字符串返回给 QObject 门面，由门面发 `error_raised` 信号；
//   参数里的 fallback_message 由 QML 适配层传入 qsTr 结果，翻译仍留在界面层。
//
// 被什么引用：
// - apps/Linux_qt/src/backend/workspace_backend.rs 的 QObject 门面，
//   经 QML 适配层 AppController.qml 提供给界面。

use crate::backend::AppRef;
use qmetaobject::QString;
use serde_json::Value;

/// Qt 平台侧的应用导航事务状态。
///
/// 由 WorkspaceBackendRust 持有；QML 只绑定快照属性，不保存这些状态机字段。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AppTransactionState {
    pub(crate) route: String,
    pub(crate) writing_project_id: String,
    pub(crate) writing_project_title: String,
    pub(crate) starmap_id: String,
    pub(crate) starmap_title: String,
    pub(crate) hub_tab: i32,
    pub(crate) app_state_json: String,
}

impl Default for AppTransactionState {
    fn default() -> Self {
        Self {
            route: "hub".to_string(),
            writing_project_id: String::new(),
            writing_project_title: String::new(),
            starmap_id: String::new(),
            starmap_title: String::new(),
            hub_tab: 0,
            app_state_json: String::new(),
        }
    }
}

fn qstring_into_string(value: QString) -> String {
    value.into()
}

fn borrow_conflict_json() -> String {
    crate::backend::json_utils::borrow_conflict_error_json()
}

fn raw_app_state_json(app: &AppRef) -> String {
    app.with_app(|backend| backend.get_app_state_json())
        .map(qstring_into_string)
        .unwrap_or_else(|_| borrow_conflict_json())
}

fn parse_api_envelope(raw: &str, fallback_message: &str) -> Result<Value, String> {
    serde_json::from_str::<Value>(raw).map_err(|error| format!("{fallback_message}: {error}"))
}

/// 把 get_app_state_json() 的返回体转换成错误文本（rawError > messageKey > fallback）。
///
/// `success == false` 与缺少 tree 数组都视为失败，避免 QML 把残缺树当成功快照。
fn state_envelope_error(state: &Value, fallback_message: &str) -> Option<String> {
    if state.get("success").and_then(Value::as_bool) == Some(false) {
        let raw_error = state
            .get("rawError")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let message_key = state
            .get("messageKey")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let message = if !raw_error.is_empty() {
            raw_error.to_string()
        } else if !message_key.is_empty() {
            message_key.to_string()
        } else {
            fallback_message.to_string()
        };
        return Some(message);
    }
    if !state.get("tree").map(Value::is_array).unwrap_or(false) {
        let error_code = state
            .get("errorCode")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let detail = if error_code.is_empty() {
            ": missing tree".to_string()
        } else {
            format!(" ({error_code})")
        };
        return Some(format!("{fallback_message}{detail}"));
    }
    None
}

fn merge_selection_into_cached_state(cached: &str, selected: &Value) -> Option<String> {
    let mut state = match serde_json::from_str::<Value>(cached) {
        Ok(Value::Object(map)) => Value::Object(map),
        _ => serde_json::json!({}),
    };
    let selected_value = serde_json::json!({
        "projectId": selected.get("projectId").and_then(Value::as_str).unwrap_or_default(),
        "volumeId": selected.get("volumeId").and_then(Value::as_str).unwrap_or_default(),
        "chapterId": selected.get("chapterId").and_then(Value::as_str).unwrap_or_default(),
    });
    state
        .as_object_mut()?
        .insert("selected".to_string(), selected_value);
    serde_json::to_string(&state).ok()
}

fn selected_ids_from_cached_state(cached: &str) -> (String, String) {
    let value = match serde_json::from_str::<Value>(cached) {
        Ok(value) => value,
        Err(_) => return (String::new(), String::new()),
    };
    let selected = value.get("selected");
    let read = |key: &str| {
        selected
            .and_then(|item| item.get(key))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    (read("volumeId"), read("chapterId"))
}

fn project_exists_in_cached_tree(cached: &str, project_id: &str) -> bool {
    let value = match serde_json::from_str::<Value>(cached) {
        Ok(value) => value,
        Err(_) => return false,
    };
    let tree = match value.get("tree").and_then(Value::as_array) {
        Some(tree) => tree,
        None => return false,
    };
    tree.iter()
        .any(|node| node.get("id").and_then(Value::as_str) == Some(project_id))
}

/// 回到 Hub 并清空写作/星图导航目标（保留 hub_tab）。
pub(crate) fn reset_to_hub(state: &mut AppTransactionState) {
    state.route = "hub".to_string();
    state.writing_project_id.clear();
    state.writing_project_title.clear();
    state.starmap_id.clear();
    state.starmap_title.clear();
}

/// 读取 Core 的 appState 快照并校验 envelope。
///
/// 成功时更新缓存的 app_state_json 并返回 None；失败返回要显示的错误文本。
pub(crate) fn refresh_state_immediate(
    state: &mut AppTransactionState,
    app: &AppRef,
    fallback_message: &str,
) -> Option<String> {
    let raw = raw_app_state_json(app);
    let value = match parse_api_envelope(&raw, fallback_message) {
        Ok(value) => value,
        Err(message) => return Some(message),
    };
    if let Some(message) = state_envelope_error(&value, fallback_message) {
        return Some(message);
    }
    state.app_state_json = raw;
    None
}

/// 轻量刷新选中项：只改缓存 appState 的 selected，不重新序列化整棵树。
pub(crate) fn refresh_selection_state(
    state: &mut AppTransactionState,
    app: &AppRef,
    fallback_message: &str,
) -> Option<String> {
    let raw = app
        .with_app(|backend| backend.get_selected_state_json())
        .map(qstring_into_string)
        .unwrap_or_else(|_| borrow_conflict_json());
    let selected = match parse_api_envelope(&raw, fallback_message) {
        Ok(value) => value,
        Err(message) => return Some(message),
    };
    if let Some(merged) = merge_selection_into_cached_state(&state.app_state_json, &selected) {
        state.app_state_json = merged;
    }
    None
}

/// 把当前导航状态写回平台配置（后台队列，不阻塞 GUI 线程）。
pub(crate) fn save_navigation_state(state: &AppTransactionState, _app: &AppRef) {
    let (volume_id, chapter_id) = selected_ids_from_cached_state(&state.app_state_json);
    crate::backend::app_backend::workspace_backend::save_last_navigation_state_async(
        &state.route,
        &state.writing_project_id,
        &volume_id,
        &chapter_id,
        &state.starmap_id,
    );
}

/// 进入写作区：选择作品、刷新选中态、更新路由并持久化导航。
pub(crate) fn open_writing(
    state: &mut AppTransactionState,
    app: &AppRef,
    project_id: &str,
    project_title: &str,
    fallback_message: &str,
) -> Option<String> {
    if project_id.is_empty() {
        return None;
    }
    let project_id_q: QString = project_id.to_string().into();
    let _ = app.with_app_mut(|backend| backend.select_project(project_id_q));
    let error = refresh_selection_state(state, app, fallback_message);
    state.writing_project_id = project_id.to_string();
    state.writing_project_title = project_title.to_string();
    state.starmap_id.clear();
    state.starmap_title.clear();
    state.route = "writing".to_string();
    save_navigation_state(state, app);
    error
}

/// 进入根星图：更新路由并持久化导航。
pub(crate) fn open_root_starmap(
    state: &mut AppTransactionState,
    app: &AppRef,
    starmap_id: &str,
    starmap_title: &str,
) {
    state.starmap_id = starmap_id.to_string();
    state.starmap_title = starmap_title.to_string();
    state.writing_project_id.clear();
    state.writing_project_title.clear();
    state.route = "starmap".to_string();
    save_navigation_state(state, app);
}

/// 回到 Hub：可选切换一级页签，清空当前打开目标并刷新 appState。
pub(crate) fn open_hub(
    state: &mut AppTransactionState,
    app: &AppRef,
    tab_index: Option<i32>,
    fallback_message: &str,
) -> Option<String> {
    if let Some(tab) = tab_index {
        state.hub_tab = tab;
    }
    reset_to_hub(state);
    save_navigation_state(state, app);
    refresh_state_immediate(state, app, fallback_message)
}

/// 工作区恢复完成后的导航与 appState 收口。
///
/// `WorkspaceBackendRust` 先恢复工作区，再调用本函数；基于缓存树校验上次位置，
/// 上次项目/星图已无法打开时回到对应列表。
pub(crate) fn restore_workspace_after_open(
    state: &mut AppTransactionState,
    app: &AppRef,
    fallback_workspace: &str,
    fallback_chapter: &str,
    fallback_workbench: &str,
) -> Option<String> {
    let mut first_error = refresh_state_immediate(state, app, fallback_workspace);
    if !app.with_app(|backend| backend.has_workspace()).unwrap_or(false) {
        return first_error;
    }
    let nav = writer_core::app_config::get_last_navigation_state();
    let route = nav.route.unwrap_or_default();
    if route.is_empty() {
        return first_error;
    }
    let project_id = nav.project_id.unwrap_or_default();
    let starmap_id = nav.starmap_id.unwrap_or_default();
    if route == "writing" && !project_id.is_empty() {
        if project_exists_in_cached_tree(&state.app_state_json, &project_id) {
            state.writing_project_id = project_id.clone();
            state.writing_project_title.clear();
            state.starmap_id.clear();
            state.starmap_title.clear();
            state.route = "writing".to_string();
            let volume_id = nav.volume_id.unwrap_or_default();
            let chapter_id = nav.chapter_id.unwrap_or_default();
            if !volume_id.is_empty() && !chapter_id.is_empty() {
                let _ = app.with_app_mut(|backend| {
                    backend.select_chapter(
                        project_id.clone().into(),
                        volume_id.clone().into(),
                        chapter_id.clone().into(),
                    )
                });
                let chapter_error = refresh_state_immediate(state, app, fallback_chapter);
                if first_error.is_none() {
                    first_error = chapter_error;
                }
            }
        } else {
            state.route = "hub".to_string();
        }
    } else if route == "starmap" && !starmap_id.is_empty() {
        let raw = app
            .with_app(|backend| backend.get_starmap_json(starmap_id.clone().into()))
            .map(qstring_into_string)
            .unwrap_or_else(|_| borrow_conflict_json());
        let opened = serde_json::from_str::<Value>(&raw)
            .ok()
            .filter(|value| value.get("success").and_then(Value::as_bool) == Some(true))
            .and_then(|value| value.get("data").cloned());
        if let Some(data) = opened {
            let title = data
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            open_root_starmap(state, app, &starmap_id, &title);
        } else {
            let hub_error = open_hub(state, app, Some(1), fallback_workbench);
            if first_error.is_none() {
                first_error = hub_error;
            }
        }
    } else {
        state.route = "hub".to_string();
    }
    first_error
}

/// 切换工作区：重置导航、清掉持久化的上次导航并刷新 appState。
pub(crate) fn switch_workspace_after_reset(
    state: &mut AppTransactionState,
    app: &AppRef,
    fallback_message: &str,
) -> Option<String> {
    reset_to_hub(state);
    let _ = writer_core::app_config::clear_last_navigation_state();
    refresh_state_immediate(state, app, fallback_message)
}

/// 应用一次变更结果 envelope（success / state / error）。
///
/// 成功时优先采用 envelope 里的 state 快照；没有 state 时重新读取 appState。
/// 失败时只返回 fallback_message，与 QML 旧 handleMutationResult 的行为一致。
pub(crate) fn apply_mutation_result(
    state: &mut AppTransactionState,
    app: &AppRef,
    raw_json: &str,
    fallback_message: &str,
) -> (bool, Option<String>) {
    let value = match parse_api_envelope(raw_json, fallback_message) {
        Ok(value) => value,
        Err(message) => return (false, Some(message)),
    };
    if value.get("success").and_then(Value::as_bool) != Some(true) {
        return (false, Some(fallback_message.to_string()));
    }
    if let Some(next_state) = value.get("state").filter(|value| value.is_object()) {
        if let Ok(text) = serde_json::to_string(next_state) {
            state.app_state_json = text;
            return (true, None);
        }
    }
    let error = refresh_state_immediate(state, app, fallback_message);
    (true, error)
}

/// 检查错误 envelope 是否带 errorCode（供测试与调用方复用的判断入口）。
#[allow(dead_code)]
pub(crate) fn envelope_has_error_code(raw_json: &str) -> bool {
    serde_json::from_str::<Value>(raw_json)
        .ok()
        .and_then(|value| value.get("errorCode").cloned())
        .and_then(|value| value.as_str().map(|text| !text.is_empty()))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reset_to_hub_clears_open_targets_but_keeps_tab() {
        let mut state = AppTransactionState {
            route: "writing".to_string(),
            writing_project_id: "p1".to_string(),
            writing_project_title: "作品".to_string(),
            starmap_id: "s1".to_string(),
            starmap_title: "星图".to_string(),
            hub_tab: 2,
            app_state_json: "{}".to_string(),
        };
        reset_to_hub(&mut state);
        assert_eq!(state.route, "hub");
        assert!(state.writing_project_id.is_empty());
        assert!(state.writing_project_title.is_empty());
        assert!(state.starmap_id.is_empty());
        assert!(state.starmap_title.is_empty());
        assert_eq!(state.hub_tab, 2);
    }

    #[test]
    fn state_envelope_error_reports_failure_with_priority() {
        let failed = json!({
            "success": false,
            "messageKey": "error.io",
            "rawError": "disk full",
        });
        assert_eq!(
            state_envelope_error(&failed, "fallback"),
            Some("disk full".to_string())
        );
        let only_key = json!({ "success": false, "messageKey": "error.io" });
        assert_eq!(
            state_envelope_error(&only_key, "fallback"),
            Some("error.io".to_string())
        );
        let fallback = json!({ "success": false });
        assert_eq!(
            state_envelope_error(&fallback, "fallback"),
            Some("fallback".to_string())
        );
    }

    #[test]
    fn state_envelope_error_requires_tree_array() {
        let missing_tree = json!({ "success": true, "errorCode": "TREE_FAILED" });
        assert_eq!(
            state_envelope_error(&missing_tree, "刷新失败"),
            Some("刷新失败 (TREE_FAILED)".to_string())
        );
        let ok = json!({ "success": true, "tree": [] });
        assert_eq!(state_envelope_error(&ok, "刷新失败"), None);
    }

    #[test]
    fn merge_selection_keeps_tree_and_replaces_selected() {
        let cached = json!({
            "tree": [{ "id": "p1" }],
            "selected": { "projectId": "old", "volumeId": "", "chapterId": "" }
        })
        .to_string();
        let selected = json!({ "projectId": "p1", "volumeId": "v1", "chapterId": "c1" });
        let merged = merge_selection_into_cached_state(&cached, &selected).unwrap();
        let value: Value = serde_json::from_str(&merged).unwrap();
        assert_eq!(value["tree"][0]["id"], "p1");
        assert_eq!(value["selected"]["projectId"], "p1");
        assert_eq!(value["selected"]["volumeId"], "v1");
        assert_eq!(value["selected"]["chapterId"], "c1");
    }

    #[test]
    fn selected_ids_and_project_lookup_read_cached_state() {
        let cached = json!({
            "tree": [{ "id": "p1", "type": "project" }],
            "selected": { "projectId": "p1", "volumeId": "v1", "chapterId": "c1" }
        })
        .to_string();
        assert_eq!(
            selected_ids_from_cached_state(&cached),
            ("v1".to_string(), "c1".to_string())
        );
        assert!(project_exists_in_cached_tree(&cached, "p1"));
        assert!(!project_exists_in_cached_tree(&cached, "p2"));
    }
}
