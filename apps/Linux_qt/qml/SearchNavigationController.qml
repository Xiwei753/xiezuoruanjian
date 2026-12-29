// =============================================================================
// SearchNavigationController.qml — 全局搜索/批注/冲突导航事务控制器
// =============================================================================
//
// 层级：Linux_qt UI 层（由 main.qml 实例化）
// 职责：搜索目标校验、工作区/星图/批注/冲突导航的待处理状态机与跳转编排。
// 约束：不渲染界面；所有业务动作仍委托 AppController 与领域 backend。
// =============================================================================

import QtQuick

QtObject {
    id: controller

    property var windowRef: null
    property var appControllerRef: null
    property var starmapBackendRef: null
    property var writingWorkspaceLoaderRef: null
    property var starmapWorkspaceLoaderRef: null
    property var globalSearchOverlayRef: null
    property var settingsDialogLoaderRef: null
    property var errorDialogRef: null
    property var annotationEntryDetailsDialogRef: null
    property var annotationBackendRef: null
    property var workspaceBackendRef: null

    // 待选中的冲突路径先记在这里，等 WritingWorkspace 实例化后再交给它——
    // 用户可能在 hub/设置页触发，此时 writingWorkspaceLoaderRef.item 还不存在。
    // Issue #770 评论 5842877986: 跨作品点冲突时不能只缓存 path，还要缓存 projectId，
    // 否则项目没切到位就消费 pending，会落到错误作品的冲突列表里。
    property string pendingConflictProjectId: ""
    property string pendingConflictPath: ""
    // Issue #902 第二十轮：pending 冲突的 target 类型，只处理 project target。
    property string pendingConflictTargetKind: ""

    // Issue #982：全局搜索浮层与待定位结果。
    property bool globalSearchVisible: false
    property var globalSearchContext: ({})
    property var pendingSearchReveal: null
    property var pendingStarmapSearchTarget: null
    property var pendingAnnotationMapTarget: null
    property var pendingAnnotationChapter: null
    property int searchNavigationSerial: 0

    function projectTitleById(projectId) {
        var treeData = windowRef.appState ? (windowRef.appState.tree || []) : []
        for (var i = 0; i < treeData.length; i++) {
            if (treeData[i].type === "project" && treeData[i].id === projectId) {
                return treeData[i].title || ""
            }
        }
        return ""
    }

    // 路径仅用于定位 Core 对象，不作为标题显示。
    function syncConflictLabel(projectId, path, index) {
        var parts = String(path || "").split("/")
        if (parts[0] === "starmaps")
            return qsTr("星图数据冲突 %1").arg(index)
        if (parts[0] === "project.json")
            return qsTr("作品信息冲突")
        if (parts[0] === "settings.sync.json")
            return qsTr("应用设置冲突")
        if (parts[0] === "volumes" && parts.length >= 3) {
            var tree = windowRef.appState ? (windowRef.appState.tree || []) : []
            var isChapter = parts[2] === "chapters" && parts.length >= 5
            for (var i = 0; i < tree.length; ++i) {
                var node = tree[i]
                if (!node || node.projectId !== projectId || !node.title)
                    continue
                if (isChapter && node.type === "chapter" && node.volumeId === parts[1] && node.id === parts[3])
                    return qsTr("章节「%1」").arg(node.title)
                if (!isChapter && node.type === "volume" && node.id === parts[1])
                    return qsTr("卷「%1」").arg(node.title)
            }
            return isChapter ? qsTr("章节冲突 %1").arg(index) : qsTr("卷冲突 %1").arg(index)
        }
        return qsTr("文件冲突 %1").arg(index)
    }

    function applyPendingConflictPath() {
        if (!pendingConflictPath) return
        var workspace = writingWorkspaceLoaderRef.item
        if (!workspace) return
        // Issue #770 评论 5842877986: 只有项目真正切到位才消费 pending，
        // 否则保留等 projectReady 信号到来再消费。
        if (workspace.workspaceProjectId !== pendingConflictProjectId) return
        workspace.openConflictPath(pendingConflictPath)
        pendingConflictPath = ""
        pendingConflictProjectId = ""
    }

    // ── Issue #982：全局搜索入口与跨页面定位 ──────────────────────────────
    // 搜索本身由常驻 worker 上的 Core 索引完成；这里只负责收集当前页面上下文、
    // 应用保存屏障，以及把点击结果交给现有路由和编辑器定位。

    function openGlobalSearch(context) {
        invalidateSearchNavigation()

        // 打开搜索前先收口当前编辑内容，让 Core 索引包含刚落盘的正文；
        // 保存失败不阻断搜索，只保留后端给出的保存状态。
        // Issue #1062 1.3：保存屏障异步执行，搜索结果浮层不等待它。
        try {
            windowRef.preSyncBarrier(function(ok) {
                if (!ok) {
                    windowRef.debugLog("search", "pre_search_flush_failed",
                                    windowRef.manualSyncBarrierFailureReason || "save_failed")
                }
            })
        } catch (e) {
            windowRef.debugLog("search", "pre_search_flush_failed", String(e))
        }

        var selected = windowRef.appState && windowRef.appState.selected
            ? windowRef.appState.selected : ({})
        var origin = "general"
        if (settingsDialogLoaderRef.item && settingsDialogLoaderRef.item.visible) {
            origin = "settings"
        } else if (appControllerRef.inWriting) {
            origin = "writing"
        } else if (appControllerRef.inStarmap) {
            origin = "starmap"
        } else if (windowRef.rootHasWorkspace) {
            origin = "home"
        }

        var ctx = context || ({})
        if (!ctx.originScreen) ctx.originScreen = origin
        if (!ctx.currentProjectId) {
            ctx.currentProjectId = appControllerRef.writingProjectId
                || selected.projectId || ""
        }
        if (!ctx.currentVolumeId) ctx.currentVolumeId = selected.volumeId || ""
        if (!ctx.currentChapterId) ctx.currentChapterId = selected.chapterId || ""
        if (!ctx.currentStarmapId) ctx.currentStarmapId = appControllerRef.starmapId || ""

        globalSearchContext = ctx
        globalSearchVisible = true
        globalSearchOverlayRef.open(ctx)
        windowRef.debugLog("search", "open", "origin=" + ctx.originScreen)
    }

    function searchTargetExists(result) {
        if (!result || !result.target) return false
        var target = result.target
        // 星图和设置是全局数据，不依赖当前打开的作品树；绑定星图带 projectId
        // 也不能因此被误判为「已删除」。
        if (target.starmapId || target.settingKey || target.settingSection) return true
        if (!target.projectId) return true

        var tree = windowRef.appState && windowRef.appState.tree
            ? windowRef.appState.tree : []
        var projectFound = false
        var volumeFound = !target.volumeId
        var chapterFound = !target.chapterId
        for (var i = 0; i < tree.length; i += 1) {
            var node = tree[i]
            if (!node) continue
            if (node.type === "project" && node.id === target.projectId) {
                projectFound = true
            } else if (node.type === "volume"
                       && node.id === target.volumeId
                       && node.projectId === target.projectId) {
                volumeFound = true
            } else if (node.type === "chapter"
                       && node.id === target.chapterId
                       && node.volumeId === target.volumeId
                       && node.projectId === target.projectId) {
                chapterFound = true
            }
        }
        if (target.chapterId) return projectFound && volumeFound && chapterFound
        if (target.volumeId) return projectFound && volumeFound
        return projectFound
    }

    function searchPathTail(path) {
        var parts = String(path || "").split(" / ")
        return parts.length > 0 ? parts[parts.length - 1] : ""
    }

    function currentWorkspaceGeneration() {
        return workspaceBackendRef ? workspaceBackendRef.workspace_generation_value : 0
    }

    function invalidateSearchNavigation() {
        searchNavigationSerial += 1
        cancelPendingSearchNavigation("")
    }

    function cancelPendingSearchNavigation(message) {
        pendingSearchReveal = null
        pendingStarmapSearchTarget = null
        if (message && globalSearchOverlayRef.visible) {
            globalSearchOverlayRef.showMessage(message)
        }
    }

    function schedulePendingSearchReveal(pId, vId, cId, startByte, endByte, selectText) {
        pendingStarmapSearchTarget = null
        pendingSearchReveal = {
            projectId: pId,
            volumeId: vId,
            chapterId: cId,
            startByte: Number(startByte),
            endByte: Number(endByte),
            selectText: selectText,
            workspaceGeneration: currentWorkspaceGeneration(),
            serial: searchNavigationSerial
        }
        applyPendingSearchReveal()
    }

    function applyPendingSearchReveal() {
        var pending = pendingSearchReveal
        if (!pending) return false
        if (pending.serial !== searchNavigationSerial) {
            pendingSearchReveal = null
            return false
        }
        var workspace = writingWorkspaceLoaderRef.item
        if (!workspace) return false
        var revealed
        if (!pending.chapterId) {
            // 卷标题命中只定位目录中的卷，不主动打开其中的章节。
            // 与批注链接复用同一目录定位入口，等待目标作品切换完成。
            if (workspace.workspaceProjectId !== pending.projectId) return false
            revealed = workspace.revealAnnotationVolume(pending.volumeId)
        } else {
            if (!workspace.requestSearchReveal) return false
            revealed = workspace.requestSearchReveal(
                pending.projectId,
                pending.volumeId,
                pending.chapterId,
                pending.startByte,
                pending.endByte,
                pending.selectText
            )
        }
        if (revealed) {
            pendingSearchReveal = null
            // 卷、章节标题/备注定位完成即可关闭；正文还需要真正选中并滚动。
            if (globalSearchOverlayRef.visible) globalSearchOverlayRef.close()
        }
        return revealed
    }

    function handleWritingWorkspaceReady() {
        var pending = pendingSearchReveal
        if (!pending || pending.serial !== searchNavigationSerial) return
        var workspace = writingWorkspaceLoaderRef.item
        if (!workspace) return
        if (workspace.workspaceProjectId
                && pending.projectId
                && workspace.workspaceProjectId !== pending.projectId) {
            cancelPendingSearchNavigation(qsTr("无法打开目标作品，请重新搜索"))
            return
        }
        // 工作区已切到目标作品，记录新的 generation 后再尝试打开/定位章节。
        pending.workspaceGeneration = currentWorkspaceGeneration()
        if (!applyPendingSearchReveal() && !pending.chapterId) {
            cancelPendingSearchNavigation(qsTr("目标已不存在或已被删除"))
        }
    }

    function handleSearchChapterLoaded(pId, vId, cId) {
        var pending = pendingSearchReveal
        if (!pending || pending.serial !== searchNavigationSerial) return
        if (pending.projectId !== pId
                || pending.volumeId !== vId
                || pending.chapterId !== cId) return
        pending.workspaceGeneration = currentWorkspaceGeneration()
        applyPendingSearchReveal()
    }

    function handleSearchChapterLoadFailed(pId, vId, cId, reason) {
        var pending = pendingSearchReveal
        if (!pending || pending.serial !== searchNavigationSerial) return
        if (pending.projectId !== pId
                || pending.volumeId !== vId
                || pending.chapterId !== cId) return
        cancelPendingSearchNavigation(
            qsTr("无法打开目标章节：%1").arg(String(reason || qsTr("未知错误")))
        )
        windowRef.debugLog("search", "chapter_reveal_failed", String(reason || ""))
    }

    function schedulePendingStarmapSearchTarget(target) {
        pendingSearchReveal = null
        pendingStarmapSearchTarget = {
            target: target || null,
            starmapId: target && target.starmapId ? String(target.starmapId) : "",
            workspaceGeneration: currentWorkspaceGeneration(),
            serial: searchNavigationSerial
        }
        applyPendingStarmapSearchTarget()
    }

    function applyPendingStarmapSearchTarget() {
        var pending = pendingStarmapSearchTarget
        if (!pending || !pending.target) return false
        if (pending.serial !== searchNavigationSerial) {
            pendingStarmapSearchTarget = null
            return false
        }
        var workspace = starmapWorkspaceLoaderRef.item
        if (!workspace || !workspace.revealSearchTarget) return false
        if (workspace.revealSearchTarget(pending.target)) {
            pendingStarmapSearchTarget = null
            // 星图目标真正选中并进入视野后才关闭搜索；只打开星图不算成功。
            if (globalSearchOverlayRef.visible) globalSearchOverlayRef.close()
            return true
        }
        return false
    }

    // 同一个根图 ID 不会触发根图变化信号，显式定位时由画布退出嵌套层。
    function openRootStarmapTarget(id, title) {
        var workspace = starmapWorkspaceLoaderRef.item
        if (appControllerRef.inStarmap && appControllerRef.starmapId === id
                && workspace && !workspace.revealRootStarmap(id))
            return false
        appControllerRef.openRootStarmap(id, title)
        return true
    }

    // 写作区右栏内嵌星图的显式退出：用户主动离开写作区，进入完整星图页面
    // （route=starmap）。先等正文与编辑事实 durable（异步保存屏障），成功后
    // 再切 route；未保存、或等待期间作品/工作区已切换时保留原画面并提示。
    function exitWritingToStarmapPage(starmapId, title) {
        var id = String(starmapId || "")
        if (id === "" || !appControllerRef.inWriting)
            return false
        var projectId = String(appControllerRef.writingProjectId || "")
        var workspaceGeneration = currentWorkspaceGeneration()
        windowRef.preSyncBarrier(function(saved) {
            if (!appControllerRef.inWriting
                    || String(appControllerRef.writingProjectId || "") !== projectId
                    || currentWorkspaceGeneration() !== workspaceGeneration)
                return
            if (!saved) {
                windowRef.showPassiveNotification(
                    qsTr("正文尚未保存，无法退出到星图页面：%1")
                        .arg(windowRef.manualSyncBarrierFailureReason
                             || qsTr("保存当前章节失败")), 6000)
                return
            }
            // 等待保存期间可能又开始节点编辑；切走前再确认提交一次。
            var writing = writingWorkspaceLoaderRef.item
            if (writing && writing.flushEmbeddedStarmapEdit
                    && !writing.flushEmbeddedStarmapEdit())
                return
            appControllerRef.openRootStarmap(id, title)
        })
        return true
    }

    function revealAnnotationMapObject(owner, target) {
        var workspace = starmapWorkspaceLoaderRef.item
        if (appControllerRef.inStarmap && workspace
                && workspace.activeStarmapId === owner.starmapId) {
            // 草稿保存失败时留在原路径，不再把当前子图打开为根图。
            return workspace.revealActiveSceneTarget(target)
        }
        if (!flushStarmapBeforeRouteChange()) return false
        pendingAnnotationMapTarget = {
            starmapId: owner.starmapId,
            target: target
        }
        appControllerRef.openRootStarmap(owner.starmapId, owner.title)
        applyPendingAnnotationMapTarget()
        return true
    }

    function navigateAnnotationTarget(target) {
        if (!target) return false
        var ref = target.objectRef || target
        if (!ref || !ref.kind) return false
        var projectId = String(ref.projectId || "")
        if (ref.kind === "namedEntry") {
            if (!projectId || !ref.objectId || !annotationBackendRef
                    || !annotationBackendRef.list_named_entries_json)
                return false
            var entryEnvelope = null
            try {
                entryEnvelope = JSON.parse(String(annotationBackendRef.list_named_entries_json(projectId) || "{}"))
            } catch (e) {}
            var entries = entryEnvelope && entryEnvelope.success === true
                ? (entryEnvelope.data || []) : []
            for (var e = 0; e < entries.length; ++e) {
                var entry = entries[e]
                if (entry && !entry.deletedAtMs
                        && String(entry.entryId) === String(ref.objectId)) {
                    annotationEntryDetailsDialogRef.entry = entry
                    annotationEntryDetailsDialogRef.open()
                    return true
                }
            }
            errorDialogRef.message = qsTr("登记名称目标已删除或不存在")
            errorDialogRef.open()
            return false
        }
        if (ref.kind === "textAnchor") {
            if (!projectId || !ref.objectId || !annotationBackendRef
                    || !annotationBackendRef.get_text_anchor_json) {
                errorDialogRef.message = qsTr("无法读取正文锚点位置")
                errorDialogRef.open()
                return false
            }
            var anchorEnvelope = null
            try {
                anchorEnvelope = JSON.parse(String(
                    annotationBackendRef.get_text_anchor_json(projectId, String(ref.objectId)) || "{}"))
            } catch (e) {}
            var anchor = anchorEnvelope && anchorEnvelope.success === true
                ? anchorEnvelope.data : null
            if (!anchor || anchor.deletedAtMs || !anchor.chapterId) {
                errorDialogRef.message = qsTr("正文锚点已删除或不存在")
                errorDialogRef.open()
                return false
            }
            if (!flushStarmapBeforeRouteChange()) return false
            pendingAnnotationChapter = {
                projectId: projectId,
                chapterId: String(anchor.chapterId),
                title: "",
                startByte: Number(anchor.startByte),
                endByte: Number(anchor.endByte)
            }
            appControllerRef.openWriting(projectId, projectTitleById(projectId) || qsTr("作品"))
            applyPendingAnnotationChapter()
            return true
        }
        if (ref.kind === "nodeAsset") {
            if (!projectId || !ref.objectId) return false
            // 共享素材在本项目任意星图里的一个实例；标注本身只保存 assetId。
            var assetOwner = findAnnotationStarmapOwner(
                projectId, "nodeAsset", String(ref.objectId))
            if (!assetOwner || !assetOwner.nodeId) {
                // 素材还没有画布实例，没有可定位的画布。
                console.warn("[annotation] nodeAsset has no canvas instance: "
                             + String(ref.objectId))
                return false
            }
            var assetTarget = assetOwner.embedId
                ? { embedId: assetOwner.embedId } : { nodeId: assetOwner.nodeId }
            return revealAnnotationMapObject(assetOwner, assetTarget)
        }
        if (ref.kind === "starMap") {
            if (!flushStarmapBeforeRouteChange()) return false
            var targetId = String(ref.objectId)
            var envelope = appControllerRef.parseJson(starmapBackendRef.get_starmap_json(targetId),
                                                   qsTr("无法读取星图目标"))
            var meta = envelope && envelope.success === true ? envelope.data : null
            return openRootStarmapTarget(targetId, meta ? meta.title : qsTr("星图"))
        }
        if (ref.kind === "nodeInstance" || ref.kind === "embedInstance"
                || ref.kind === "starMapNode" || ref.kind === "starMapEmbed") {
            if (!ref.objectId) return false
            var owner
            if (ref.kind === "nodeInstance" || ref.kind === "embedInstance") {
                // 画布实例用自身所属图定位，不从当前作品或共享素材反查。
                if (!ref.starmapId) return false
                var ownerId = String(ref.starmapId)
                var ownerEnvelope = appControllerRef.parseJson(
                    starmapBackendRef.get_starmap_json(ownerId), qsTr("无法读取星图目标"))
                if (!ownerEnvelope || ownerEnvelope.success !== true || !ownerEnvelope.data)
                    return false
                owner = { starmapId: ownerId, title: ownerEnvelope.data.title || qsTr("星图") }
            } else {
                owner = findAnnotationStarmapOwner(
                    projectId, String(ref.kind), String(ref.objectId))
            }
            if (!owner) return false
            var mapTarget = ref.kind === "nodeInstance" || ref.kind === "starMapNode"
                ? { nodeId: String(ref.objectId) } : { embedId: String(ref.objectId) }
            return revealAnnotationMapObject(owner, mapTarget)
        }
        if (ref.kind === "project" || ref.kind === "volume" || ref.kind === "chapter") {
            if (!projectId) return false
            if (!flushStarmapBeforeRouteChange()) return false
            if (ref.kind === "volume") {
                pendingAnnotationChapter = {
                    projectId: projectId, volumeId: String(ref.objectId), chapterId: ""
                }
            }
            appControllerRef.openWriting(projectId, projectTitleById(projectId) || qsTr("作品"))
            if (ref.kind === "volume")
                applyPendingAnnotationChapter()
            if (ref.kind === "chapter") {
                var chapter = null
                var tree = windowRef.appState && windowRef.appState.tree ? windowRef.appState.tree : []
                for (var i = 0; i < tree.length; ++i) {
                    var node = tree[i]
                    if (node && node.type === "chapter" && String(node.id) === String(ref.objectId)
                            && String(node.projectId) === projectId) {
                        chapter = node
                        break
                    }
                }
                if (!chapter || !chapter.volumeId) return false
                pendingAnnotationChapter = {
                    projectId: projectId,
                    volumeId: String(chapter.volumeId),
                    chapterId: String(chapter.id),
                    title: String(chapter.title || "")
                }
                applyPendingAnnotationChapter()
            }
            return true
        }
        return false
    }

    // Annotation refs keep stable node/embed ids. Resolve the containing map
    // from the current project graph before opening the existing StarMap route.
    // nodeAsset 的 objectId 是共享素材 ID，必须先在 graph.nodes 里找到一个实例；
    // 旧数据（Core 归一成 nodeAsset、objectId 仍是实例 ID）按 node.id 兜底。
    function findAnnotationStarmapOwner(projectId, kind, objectId) {
        if (!starmapBackendRef || !projectId || !objectId) return null
        var mapsEnvelope = appControllerRef.parseJson(
            starmapBackendRef.list_starmaps_for_project_json(String(projectId)),
            qsTr("无法查找星图目标"))
        var maps = mapsEnvelope && mapsEnvelope.success === true
            ? (mapsEnvelope.data || []) : []
        var workspace = starmapWorkspaceLoaderRef.item
        if (appControllerRef.inStarmap && workspace) {
            // 共享素材可放在多张图上，优先查找当前画布中的实例。
            for (var m = 1; m < maps.length; ++m) {
                if (maps[m] && maps[m].starmapId === workspace.activeStarmapId) {
                    maps.unshift(maps.splice(m, 1)[0])
                    break
                }
            }
        }
        for (var i = 0; i < maps.length; ++i) {
            var meta = maps[i]
            if (!meta || !meta.starmapId) continue
            var graphEnvelope = appControllerRef.parseJson(
                starmapBackendRef.get_starmap_graph_json(String(meta.starmapId)),
                qsTr("无法读取星图目标"))
            var graphData = graphEnvelope && graphEnvelope.success === true
                ? graphEnvelope.data : null
            var graph = graphData && graphData.graph ? graphData.graph : null
            if (!graph) continue
            if (kind === "nodeAsset") {
                var nodeInstance = findAnnotationNodeAssetInstance(
                    graph.nodes || [], objectId)
                if (nodeInstance) {
                    return {
                        starmapId: String(meta.starmapId),
                        title: String(meta.title || qsTr("星图")),
                        nodeId: String(nodeInstance.id),
                        embedId: nodeInstance.portal && nodeInstance.portal.destinationStarmapId
                            ? "legacy-portal:" + String(nodeInstance.id) : ""
                    }
                }
                continue
            }
            var objects = kind === "starMapNode" ? (graph.nodes || []) : (graph.embeds || [])
            for (var j = 0; j < objects.length; ++j) {
                var candidateId = kind === "starMapNode"
                    ? objects[j].id : objects[j].instanceId
                if (String(candidateId || "") === String(objectId)) {
                    return {
                        starmapId: String(meta.starmapId),
                        title: String(meta.title || qsTr("星图"))
                    }
                }
            }
        }
        return null
    }

    // 先按共享素材 identity 找实例，再兼容旧数据把 objectId 当实例 ID 的写法。
    function findAnnotationNodeAssetInstance(nodes, objectId) {
        for (var i = 0; i < nodes.length; ++i) {
            if (String(nodes[i].assetId || "") === String(objectId))
                return nodes[i]
        }
        for (var j = 0; j < nodes.length; ++j) {
            if (String(nodes[j].id || "") === String(objectId))
                return nodes[j]
        }
        return null
    }

    function applyPendingAnnotationMapTarget() {
        var pending = pendingAnnotationMapTarget
        var workspace = starmapWorkspaceLoaderRef.item
        if (!pending || !workspace || !workspace.revealSearchTarget
                || String(workspace.starmapId || "") !== pending.starmapId)
            return false
        if (!workspace.revealSearchTarget(pending.target)) return false
        pendingAnnotationMapTarget = null
        return true
    }

    function applyPendingAnnotationChapter() {
        var pending = pendingAnnotationChapter
        var workspace = writingWorkspaceLoaderRef.item
        if (!pending || !workspace || workspace.workspaceProjectId !== pending.projectId) return false
        if (!pending.chapterId) {
            if (!workspace.revealAnnotationVolume(pending.volumeId)) return false
            pendingAnnotationChapter = null
            return true
        }
        if (!pending.volumeId) {
            var tree = windowRef.appState && windowRef.appState.tree ? windowRef.appState.tree : []
            for (var i = 0; i < tree.length; ++i) {
                var node = tree[i]
                if (node && node.type === "chapter"
                        && String(node.id) === pending.chapterId
                        && String(node.projectId) === pending.projectId
                        && node.volumeId) {
                    pending.volumeId = String(node.volumeId)
                    if (!pending.title) pending.title = String(node.title || "")
                    break
                }
            }
            if (!pending.volumeId) return false
        }
        workspace.openChapter(pending.projectId, pending.volumeId, pending.chapterId, pending.title)
        if (pendingAnnotationChapter === pending
                && pending.startByte !== undefined && pending.endByte !== undefined
                && workspace.requestSearchReveal
                && workspace.requestSearchReveal(pending.projectId, pending.volumeId,
                    pending.chapterId, pending.startByte, pending.endByte)) {
            pendingAnnotationChapter = null
        } else if (pending.startByte === undefined || pending.endByte === undefined) {
            pendingAnnotationChapter = null
        }
        return true
    }

    function handleStarmapSceneReady(starmapId, routeKey) {
        var annotationPending = pendingAnnotationMapTarget
        if (annotationPending && annotationPending.starmapId === String(starmapId || "")
                && applyPendingAnnotationMapTarget()) return
        var pending = pendingStarmapSearchTarget
        if (!pending || !pending.target) return
        if (pending.serial !== searchNavigationSerial) return
        if (pending.starmapId && starmapId && pending.starmapId !== starmapId) return
        if (applyPendingStarmapSearchTarget()) return
        cancelPendingSearchNavigation(qsTr("无法定位该星图目标，请重新搜索"))
        windowRef.debugLog("search", "starmap_reveal_unavailable", String(routeKey || ""))
    }

    // Issue #984：窗口级统一离开星图入口。设置切工作区、同步冲突打开作品、
    // 全局搜索跳转等壳层动作都会让 starmapWorkspaceLoaderRef 失活，必须先提交
    // 活动 Scene 的唯一节点编辑会话。失败时保留原图与草稿，由 Canvas 显示错误。
    function flushStarmapBeforeRouteChange() {
        if (!appControllerRef.inStarmap) return true
        var workspace = starmapWorkspaceLoaderRef.item
        if (!workspace || typeof workspace.flushPendingNodeEdit !== "function")
            return true
        try {
            return workspace.flushPendingNodeEdit() === true
        } catch (e) {
            return false
        }
    }

    function navigateToSearchResult(result) {
        if (!result) return false
        invalidateSearchNavigation()
        var navigationSerial = searchNavigationSerial
        var workspaceGeneration = currentWorkspaceGeneration()
        if (!searchTargetExists(result)) {
            globalSearchOverlayRef.showMessage(qsTr("目标已不存在或已被删除"))
            return false
        }

        var target = result.target || ({})
        // Issue #984：从星图跳到章节、根图或工作区前，先提交当前节点编辑。
        // 失败时保留星图与编辑器，搜索浮层不关闭，也不能让 Loader 失活。
        if (!flushStarmapBeforeRouteChange()) {
            globalSearchOverlayRef.showMessage(qsTr("节点正文尚未保存，无法离开星图"))
            return false
        }
        // 离开或定位当前章节前先保存。保存失败时不跳转，搜索浮层保持打开。
        // Issue #1062 1.3：保存屏障异步续接，成功后才执行跳转。
        if (appControllerRef.inWriting) {
            try {
                windowRef.preSyncBarrier(function(saved) {
                    // 保存完成前可能关闭搜索、点另一个结果或切换工作区。
                    if (navigationSerial !== searchNavigationSerial
                            || workspaceGeneration !== currentWorkspaceGeneration())
                        return
                    if (!saved) {
                        var reason = windowRef.manualSyncBarrierFailureReason
                            || qsTr("当前章节尚未保存")
                        globalSearchOverlayRef.showMessage(qsTr("无法离开当前章节：%1").arg(reason))
                        return
                    }
                    performSearchNavigation(result, target)
                })
            } catch (e) {
                var exceptionReason = windowRef.manualSyncBarrierFailureReason
                    || qsTr("当前章节尚未保存")
                globalSearchOverlayRef.showMessage(qsTr("无法离开当前章节：%1").arg(exceptionReason))
                return false
            }
            return true
        }
        return performSearchNavigation(result, target)
    }

    // Issue #1062 1.3：保存屏障通过后的搜索结果跳转。
    function performSearchNavigation(result, target) {
        if (target.chapterId) {
            var projectId = target.projectId || ""
            var volumeId = target.volumeId || ""
            var chapterId = target.chapterId
            appControllerRef.openWriting(
                projectId,
                projectTitleById(projectId) || result.title || qsTr("作品")
            )
            // 标题/备注同样要等目标章节打开，但不选中正文范围。
            schedulePendingSearchReveal(
                projectId,
                volumeId,
                chapterId,
                result.byteStart,
                result.byteEnd,
                result.scope === "chapterBody"
            )
            return true
        }

        if (target.starmapId) {
            var id = String(target.starmapId)
            var title = searchPathTail(result.path) || qsTr("星图")
            if ((target.nodeId || target.edgeId || target.embedId
                    || target.linkId)
                    && result.scope !== "starmapTitle") {
                appControllerRef.openRootStarmap(id, title)
                // 不立即关闭浮层：等目标真正选中并居中后再关闭；
                // 内部链接无法解析 owner 时保留搜索并提示，而不是只打开星图。
                schedulePendingStarmapSearchTarget(target)
            } else {
                if (!openRootStarmapTarget(id, title)) {
                    globalSearchOverlayRef.showMessage(qsTr("无法打开该星图"))
                    return false
                }
                globalSearchOverlayRef.close()
            }
            return true
        }

        if (target.settingKey || target.settingSection) {
            windowRef.openSettingsDialog(target.settingSection || "", target.settingKey || "")
            globalSearchOverlayRef.close()
            return true
        }

        if (target.projectId) {
            appControllerRef.openWriting(
                target.projectId,
                projectTitleById(target.projectId) || result.title || qsTr("作品")
            )
            if (target.volumeId) {
                schedulePendingSearchReveal(
                    target.projectId, target.volumeId, "", 0, 0, false
                )
            } else {
                globalSearchOverlayRef.close()
            }
            return true
        }

        globalSearchOverlayRef.showMessage(qsTr("该结果没有可导航的目标"))
        return false
    }

    function openConflictInProject(targetKind, projectId, path) {
        // Issue #902 第二十轮：App 冲突在 SyncPage 内部处理，不走 openWriting。
        if (targetKind === "app") return
        if (!projectId) return  // project target requires projectId
        // Issue #984：从星图打开冲突前必须先提交节点编辑；失败时不要关设置，
        // 也不要写 pendingConflict，避免污染下一次打开状态。
        if (!flushStarmapBeforeRouteChange()) return
        // 关闭设置页，让写作工作区可见。
        if (settingsDialogLoaderRef.item) settingsDialogLoaderRef.item.close()
        // Issue #770 评论 5842877986: 先写 pending（projectId + path）再切作品，
        // 等 WritingWorkspace projectReady 信号到来且 projectId 匹配时再消费。
        pendingConflictProjectId = projectId
        pendingConflictPath = path || ""
        appControllerRef.openWriting(projectId, projectTitleById(projectId))
        // 不要求这一轮同步先结束；打开作品与同步是否在跑互不影响。
        // 若 Loader 已存在且项目已切到位，立即消费；否则等 projectReady。
        applyPendingConflictPath()
    }

    function openSyncDialog() {
        // Issue #696 评论 5698002089: 不在此处 load_local_settings()。
        // 打开设置/同步界面只负责开窗；本地主题设置只能由工作区初始化
        // internal_open_data_root() -> load_local_settings() 或无工作区的
        // load_app_theme_mode() 加载。UI 打开动作重新加载全局本地设置会触发
        // settings_changed -> themeController.reload()，导致主题异常切换。
        // 同步配置刷新由 SettingsDialog.onOpened 的 syncBackendRef.load_sync_config() 负责。
        windowRef.openSettingsDialog();
    }


}
