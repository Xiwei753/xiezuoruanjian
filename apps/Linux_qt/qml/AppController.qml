// =============================================================================
// AppController.qml — 应用导航薄适配层（业务状态已在 Rust）
// =============================================================================
//
// 层级：Linux_qt UI 层
// 职责：把 Rust 事务层（apps/Linux_qt/src/backend/app_navigation.rs）暴露的
//       WorkspaceBackend 属性/信号/调用，适配成 QML 既有的 appController API。
// 约束：
//   - 不持有路由/选中/工作区状态；属性全部绑定后端
//   - 只保留翻译表、错误发射、JSON 辅助与 100ms 刷新节流
//   - 离开写作区前的同步保存由后端 before_leave_writing_requested 信号触发
// =============================================================================

import QtQuick

QtObject {
    id: controller

    // 事务后端（WorkspaceBackend QObject）；由 main.qml 注入。
    property var backend: null
    // 仅用于启动恢复时查询系统颜色方案。
    property var appBackendRef: null
    // 离开写作路由前的同步回调。main.qml 注入，在 Loader 卸载前抓取视口快照。
    property var beforeLeaveWriting: null

    property string appStateJson: backend ? backend.app_state_json : ""
    property var appState: parseAppState(appStateJson)
    property string route: backend ? backend.route : "hub"
    property string writingProjectId: backend ? backend.writing_project_id : ""
    property string writingProjectTitle: backend ? backend.writing_project_title : ""
    property string starmapId: backend ? backend.starmap_id : ""
    property string starmapTitle: backend ? backend.starmap_title : ""
    // 0=作品, 1=星图, 2=统计
    property int hubTab: backend ? backend.hub_tab : 0

    readonly property bool inWriting: route === "writing"
    readonly property bool inStarmap: route === "starmap"

    signal errorRaised(string message)

    property var refreshDebounceTimer: Timer {
        interval: 100
        repeat: false
        onTriggered: {
            if (controller.backend)
                controller.backend.refresh_state_immediate(qsTr("刷新作品状态失败"))
        }
    }

    property var backendConnections: Connections {
        target: controller.backend
        function onError_raised(message) {
            controller.emitError(message)
        }
        function onBefore_leave_writing_requested() {
            if (controller.beforeLeaveWriting)
                controller.beforeLeaveWriting()
        }
    }

    function defaultAppState() {
        return {
            hasWorkspace: false,
            workspacePath: "",
            saveStatus: "",
            selected: { projectId: "", volumeId: "", chapterId: "" },
            tree: [],
            settings: { fontSize: 16, themeMode: "dark" },
            sync: { status: "not_configured" }
        }
    }

    function parseAppState(raw) {
        if (!raw)
            return defaultAppState()
        try {
            var value = JSON.parse(raw)
            if (value && typeof value === "object")
                return value
        } catch (e) {
        }
        return defaultAppState()
    }

    function generateActionId() {
        return Math.random().toString(36).substring(2, 8);
    }

    function resolveMessageKey(messageKey) {
        switch (messageKey) {
        case "error.io": return qsTr("文件读写失败，请检查工作区权限和磁盘状态");
        case "error.json": return qsTr("数据文件格式异常，请检查工作区文件是否损坏");
        case "error.project_not_found": return qsTr("作品不存在或已被删除");
        case "error.volume_not_found": return qsTr("卷不存在或已被删除");
        case "error.chapter_not_found": return qsTr("章节不存在或已被删除");
        case "error.empty_overwrite_blocked": return qsTr("已阻止空内容覆盖现有章节");
        case "error.not_implemented": return qsTr("该功能尚未实现");
        case "error.refuse_delete_root": return qsTr("拒绝删除根目录");
        case "error.invalid_delete_target": return qsTr("删除目标无效");
        case "error.sync_conflict": return qsTr("同步冲突，请手动处理冲突文件后重试");
        case "error.sync_failed": return qsTr("同步失败，请检查网络和配置");
        case "error.other": return qsTr("操作失败");
        case "error.core_error": return qsTr("核心模块错误");
        case "error.clipboard_unavailable": return qsTr("复制失败：未找到可用的剪贴板后端");
        case "error.json_parse": return qsTr("数据解析失败");
        default: return qsTr("操作失败");
        }
    }

    function emitError(message) {
        if (message && message.startsWith("error.")) {
            message = resolveMessageKey(message);
        }
        errorRaised(message || qsTr("操作失败"));
    }

    function parseJson(raw, fallbackMessage) {
        try {
            return JSON.parse(raw);
        } catch (e) {
            emitError((fallbackMessage || qsTr("解析后端返回数据失败")) + ": " + e);
            return null;
        }
    }

    function refreshState(fallbackMessage) {
        refreshDebounceTimer.restart();
    }

    function refreshStateImmediate(fallbackMessage) {
        if (!backend) return;
        backend.refresh_state_immediate(fallbackMessage || qsTr("刷新作品状态失败"));
    }

    function refreshSelectionState(fallbackMessage) {
        if (!backend) return;
        backend.refresh_selection_state(fallbackMessage || qsTr("刷新当前选择失败"));
    }

    function restoreWorkspace() {
        if (appBackendRef) appBackendRef.query_system_color_scheme();
        if (!backend) return;
        backend.restore_workspace(
            qsTr("恢复工作区失败"),
            qsTr("恢复章节状态失败"),
            qsTr("返回工作台失败")
        );
    }

    function saveNavigationState() {
        if (backend) backend.save_navigation_state();
    }

    function openWriting(projectId, projectTitle) {
        if (!projectId || !backend) return;
        backend.open_writing(projectId, projectTitle || qsTr("作品"), qsTr("切换作品失败"));
    }

    // Issue #796: 保留 openStarmap 兼容旧调用点，统一委托 openRootStarmap。
    function openStarmap(id, title) {
        openRootStarmap(id, title)
    }

    function openRootStarmap(id, title) {
        if (!backend) return;
        backend.open_root_starmap(id || "", title || qsTr("星图编辑器"));
    }

    function openHub(tabIndex) {
        if (!backend) return;
        var tab = (tabIndex !== undefined && tabIndex !== null) ? Number(tabIndex) : -1;
        backend.open_hub(tab, qsTr("返回工作台失败"));
    }

    function switchWorkspace() {
        if (backend) backend.switch_workspace_transaction(qsTr("切换工作区失败"));
    }

    function createWorkspaceWithPath(path, openExisting) {
        if (!backend) return;
        backend.create_or_open_workspace_with_path(path, !!openExisting, qsTr("打开工作区失败"));
    }

    function handleMutationResult(res, fallbackMessage) {
        if (!res) return false;
        if (!backend) return res.success === true;
        var message = fallbackMessage || qsTr("操作失败");
        var ok = backend.apply_mutation_result(JSON.stringify(res), message);
        if (!ok) emitError(message);
        return ok;
    }

    function setHubTab(tabIndex) {
        if (backend) backend.set_hub_tab(Number(tabIndex));
    }

    function updateStarmapTitle(title) {
        if (backend) backend.update_starmap_title(title || "");
    }
}
