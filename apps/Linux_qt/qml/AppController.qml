// =============================================================================
// AppController.qml — 应用状态控制器
// =============================================================================
//
// 层级：Linux_qt UI 层（QML 逻辑控制器）
// 职责：管理全局路由状态、工作区状态、JSON 解析、错误处理
// 约束：
//   - 纯状态管理，不包含 UI 渲染
//   - 不直接调用 Core 层，通过领域 backendRef 委托
//   - route 状态驱动页面切换（hub / writing / starmap）
//
// 状态流：领域 backendRef → appState → 各页面绑定
// =============================================================================

import QtQuick

QtObject {
    id: controller

    property var workspaceBackendRef: null
    property var projectBackendRef: null
    property var appBackendRef: null
    property var starmapBackendRef: null
    property var appState: ({
        hasWorkspace: false,
        workspacePath: "",
        saveStatus: "",
        selected: { projectId: "", volumeId: "", chapterId: "" },
        tree: [],
        settings: { fontSize: 16, themeMode: "dark" },
        sync: { status: "not_configured" }
    })
    property string route: "hub"
    property string writingProjectId: ""
    property string writingProjectTitle: ""
    property string starmapId: ""
    property string starmapTitle: ""
    property string errorMessage: ""
    // Issue #796 评论 5886483653: 持久的 hubTab 属性，记录 Hub 一级页要回到哪个 tab。
    // 0=作品, 1=星图, 2=统计。Loader 重建后不会丢，避免永远回默认 0。
    property int hubTab: 0
    // Issue #1047 复审：离开写作路由前的同步回调。由 main.qml 注入，
    // 在 route 真正改变、WritingWorkspace Loader 卸载之前即时抓取视口快照。
    property var beforeLeaveWriting: null

    readonly property bool inWriting: route === "writing"
    readonly property bool inStarmap: route === "starmap"

    function notifyLeaveWriting() {
        if (controller.route === "writing" && controller.beforeLeaveWriting)
            controller.beforeLeaveWriting();
    }

    signal errorRaised(string message)
    signal stateChanged(var state)

    property var refreshDebounceTimer: Timer {
        interval: 100
        repeat: false
        onTriggered: {
            // Issue #765：debounced refresh 只读 cached snapshot，不触发全量 Core 树扫描。
            // Issue #1073：debounce 与 immediate 必须走同一个解析入口，不能一个
            // JSON.parse、一个把 QString 直接赋给 appState。
            var state = controller.readCachedAppState(qsTr("刷新作品状态失败"));
            if (state) controller.applyState(state);
        }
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
        errorMessage = message || qsTr("操作失败");
        errorRaised(errorMessage);
    }

    function parseJson(raw, fallbackMessage) {
        try {
            return JSON.parse(raw);
        } catch (e) {
            emitError((fallbackMessage || qsTr("解析后端返回数据失败")) + ": " + e);
            return null;
        }
    }

    function applyState(state) {
        if (!state) return;
        appState = state;
        stateChanged(appState);
    }

    // Issue #1073：读取 cached app state 的唯一入口。成功快照必须是带
    // `tree`/`selected` 的对象；Core 失败 envelope（success=false）必须把真实
    // errorCode/rawError 报给用户并保留上一份权威状态，绝不能再把 QString
    // 直接写进 appState（那样 tree 会变成字符串，作品页整页消失）。
    function readCachedAppState(fallbackMessage) {
        var projectApi = projectBackendRef;
        if (!projectApi) return null;
        // Issue #765：普通 UI 读取 appState 只拿现有 cached snapshot，不触发全量 Core 树扫描。
        var state = parseJson(projectApi.get_app_state(), fallbackMessage || qsTr("读取作品状态失败"));
        if (!state) return null;
        if (state.success === false) {
            var message = state.rawError
                    || (state.messageKey ? resolveMessageKey(state.messageKey) : "")
                    || fallbackMessage
                    || qsTr("读取作品状态失败");
            emitError(message);
            return null;
        }
        if (!Array.isArray(state.tree)) {
            emitError((fallbackMessage || qsTr("作品状态格式异常"))
                + (state.errorCode ? " (" + state.errorCode + ")" : ": missing tree"));
            return null;
        }
        return state;
    }

    function refreshState(fallbackMessage) {
        refreshDebounceTimer.restart();
    }

    function refreshStateImmediate(fallbackMessage) {
        var state = readCachedAppState(fallbackMessage);
        if (state) applyState(state);
    }

    // 选中项变化（切章/切卷/选作品）只刷新 appState.selected：树内容没有变，
    // 没必要重新序列化并解析整棵树。新增的轻量入口不可用时退回整状态刷新。
    function refreshSelectionState(fallbackMessage) {
        var projectApi = projectBackendRef;
        if (!projectApi) return;
        if (!projectApi.get_selected_state) {
            refreshStateImmediate(fallbackMessage);
            return;
        }
        var selected = parseJson(projectApi.get_selected_state(),
                                 fallbackMessage || qsTr("刷新当前选择失败"));
        if (!selected) return;
        var next = Object.assign({}, controller.appState);
        next.selected = {
            projectId: String(selected.projectId || ""),
            volumeId: String(selected.volumeId || ""),
            chapterId: String(selected.chapterId || "")
        };
        controller.applyState(next);
    }

    function restoreWorkspace() {
        var workspaceApi = workspaceBackendRef;
        var appApi = appBackendRef;
        if (!workspaceApi) return;
        if (appApi) appApi.query_system_color_scheme();
        workspaceApi.try_restore_last_workspace();
        // Issue #765 评论 5832424693：try_restore_last_workspace 内部已通过
        // internal_open_data_root 调用 reload_tree 更新缓存，这里只读 snapshot 即可。
        refreshStateImmediate(qsTr("恢复工作区失败"));

        // 恢复上次导航状态
        if (workspaceApi.has_workspace) {
            var navState = JSON.parse(workspaceApi.get_last_navigation_state());
            if (navState && navState.route) {
                var route = navState.route;
                if (route === "writing" && navState.projectId) {
                    // 验证 project 仍存在
                    var found = false;
                    if (appState && appState.tree) {
                        for (var i = 0; i < appState.tree.length; i++) {
                            if (appState.tree[i].id === navState.projectId) {
                                found = true;
                                break;
                            }
                        }
                    }
                    if (found) {
                        writingProjectId = navState.projectId;
                        writingProjectTitle = "";
                        starmapId = "";
                        starmapTitle = "";
                        controller.route = "writing";
                        // 如果有章节信息，设置选中章节
                        if (navState.volumeId && navState.chapterId && projectBackendRef) {
                            projectBackendRef.select_chapter(navState.projectId, navState.volumeId, navState.chapterId);
                            refreshStateImmediate(qsTr("恢复章节状态失败"));
                        }
                    } else {
                        // 章节不存在，退回 hub
                        controller.route = "hub";
                    }
                } else if (route === "starmap" && navState.starmapId) {
                    var result = starmapBackendRef
                        ? JSON.parse(starmapBackendRef.get_starmap_json(navState.starmapId))
                        : null;
                    if (result && result.success === true && result.data) {
                        controller.openRootStarmap(navState.starmapId, result.data.title);
                    } else {
                        // 上次的位置已无法打开，回星图列表，只更新界面导航。
                        controller.openHub(1);
                    }
                } else {
                    controller.route = "hub";
                }
            }
        }
    }

    function saveNavigationState() {
        var workspaceApi = workspaceBackendRef;
        if (!workspaceApi) return;
        var projectId = writingProjectId || "";
        var sel = (appState && appState.selected) ? appState.selected : {};
        var volumeId = sel.volumeId || "";
        var chapterId = sel.chapterId || "";
        var smId = starmapId || "";
        workspaceApi.save_last_navigation_state(route, projectId, volumeId, chapterId, smId);
    }

    function openWriting(projectId, projectTitle) {
        if (!projectId || !projectBackendRef) return
        // 已在写作区切换作品时，先让仍存活的 EditorViewport 保存当前章节视口。
        if (route === "writing")
            controller.notifyLeaveWriting();

        projectBackendRef.select_project(projectId)
        refreshSelectionState(qsTr("切换作品失败"))

        writingProjectId = projectId
        writingProjectTitle = projectTitle || qsTr("作品")
        starmapId = ""
        starmapTitle = ""
        route = "writing"
        saveNavigationState()
    }

    // Issue #796 评论 5887280405: 保留 openStarmap 兼容旧调用点，
    // 内部委托 openRootStarmap 统一行为（进入根星图）。
    function openStarmap(id, title) {
        openRootStarmap(id, title)
    }

    // Issue #801: 从 Hub 星图列表点卡片进入根星图。
    // 星图内部层级由 StarMapWorkspace/Canvas 自己维护，AppController 只管 route。
    function openRootStarmap(id, title) {
        // 作品写作区 → 星图：Loader 即将卸载，先即时保存阅读位置。
        controller.notifyLeaveWriting();
        starmapId = id || ""
        starmapTitle = title || qsTr("星图编辑器")
        writingProjectId = ""
        writingProjectTitle = ""
        route = "starmap"
        saveNavigationState()
    }

    // Issue #796 评论 5886483653: openHub(tabIndex) 可指定要回到作品/星图/统计哪个一级页。
    // 不传参数时保持现有行为（回到 hub，tab 由 hubTab 属性驱动）。
    function openHub(tabIndex) {
        if (tabIndex !== undefined && tabIndex !== null) {
            hubTab = tabIndex;
        }
        // 写作 → Hub：保存当前章节视口后再让 Loader 卸载。
        controller.notifyLeaveWriting();
        resetHubNavigation();
        saveNavigationState();
        refreshStateImmediate(qsTr("返回工作台失败"));
    }

    function resetHubNavigation() {
        route = "hub";
        writingProjectId = "";
        writingProjectTitle = "";
        starmapId = "";
        starmapTitle = "";
    }

    function switchWorkspace() {
        var workspaceApi = workspaceBackendRef;
        if (!workspaceApi) return;
        // 关闭/切换工作区前保存写作区阅读位置。
        controller.notifyLeaveWriting();
        workspaceApi.switch_workspace();
        resetHubNavigation();
        workspaceApi.clear_last_navigation_state();
        // Issue #765 评论 5832424693：switch_workspace 内部 reset_workspace_state
        // 已清空树缓存为空数组，这里只读 snapshot 即可得到空工作区状态。
        refreshStateImmediate(qsTr("切换工作区失败"));
    }

    function createWorkspaceWithPath(path, openExisting) {
        var workspaceApi = workspaceBackendRef;
        if (!workspaceApi) return;
        var res = null;
        if (openExisting) {
            res = JSON.parse(workspaceApi.open_workspace_with_path(path));
        } else {
            res = JSON.parse(workspaceApi.create_workspace_with_path(path));
        }
        if (!res) { 
            refreshStateImmediate(qsTr("解析结果失败")); 
            return; 
        }
        if (res.success) {
            // Issue #765 评论 5832424693：internal_open_data_root 成功后已 reload_tree，
            // 这里只读 cached snapshot，不再重复全量扫描 Core 树。
            refreshStateImmediate(qsTr("打开工作区成功"));
        } else {
            emitError(qsTr("打开工作区失败"));
            refreshStateImmediate(qsTr("打开工作区失败"));
        }
    }

    function handleMutationResult(res, fallbackMessage) {
        if (!res) return false;
        if (res.success) {
            if (res.state) applyState(res.state);
            else refreshStateImmediate(qsTr("刷新操作结果失败"));
            return true;
        }
        emitError(fallbackMessage || qsTr("操作失败"));
        return false;
    }

}
