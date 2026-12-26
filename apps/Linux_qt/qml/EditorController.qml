// =============================================================================
// EditorController.qml — 编辑器逻辑控制器
// =============================================================================
//
// 层级：Linux_qt UI 层（QML 逻辑控制器）
// 职责：章节打开/保存、自动保存、格式应用、保存守卫（防误触）
// 约束：
//   - 不包含 UI 渲染，只管理编辑器状态
//   - 通过 editorBackendRef 调用 AppBackend (Rust QObject)
//   - 唯一编辑器路径：SujianEditorItem + QTextLayout + Rust Coordinator → Scene Graph
//
// 关键流程：
//   openChapter() → read_chapter → SujianEditorItem setText
//   saveCurrentChapter() → readCommittedEditorSnapshot（一次取得同一 Core 已提交
//   版本的正文 + revision + 内容摘要）→ save_chapter；切章前先保存当前章节。
//
// 防死循环机制：
//   isLoadingChapter 标记防止 chapter_path_changed 信号重入
// =============================================================================

import QtQuick
import QtQuick.Controls

QtObject {
    id: controller
    // 拆分出的内部逻辑控制器；对外属性/方法/信号仍由本文件保留。
    property EditorCorrectionController _correctionController: EditorCorrectionController {
        id: correctionLogic
        host: controller
    }
    property EditorSaveController _saveController: EditorSaveController {
        id: saveLogic
        host: controller
    }

    // 公开状态别名：实际状态分别由 EditorCorrectionController / EditorSaveController 持有。
    readonly property bool correctionScanRunning: correctionLogic.correctionScanRunning
    readonly property int chapterSaveReceiptTimeoutMs: saveLogic.chapterSaveReceiptTimeoutMs
    property alias correctionSuggestions: correctionLogic.correctionSuggestions
    property alias proofreadingDecorations: correctionLogic.proofreadingDecorations
    property alias annotationDecorations: correctionLogic.annotationDecorations
    property alias referenceDecorations: correctionLogic.referenceDecorations
    property alias referenceSelectionRefs: correctionLogic.referenceSelectionRefs
    property alias annotationNavigationSnapshot: correctionLogic.annotationNavigationSnapshot
    property alias annotationBaselineRevision: correctionLogic.annotationBaselineRevision
    property alias annotationError: correctionLogic.annotationError
    property alias annotationTrackedProjectId: correctionLogic.annotationTrackedProjectId
    property alias annotationTrackedChapterId: correctionLogic.annotationTrackedChapterId
    property alias annotationTrackedRevision: correctionLogic.annotationTrackedRevision
    property alias correctionError: correctionLogic.correctionError
    property alias correctionStatus: correctionLogic.correctionStatus
    property alias correctionDictionaryError: correctionLogic.correctionDictionaryError
    property alias correctionDictionaryResources: correctionLogic.correctionDictionaryResources
    property alias correctionEntityNames: correctionLogic.correctionEntityNames
    property alias correctionCheckPending: correctionLogic.correctionCheckPending
    property alias correctionDirty: correctionLogic.correctionDirty
    property alias correctionSnapshotKnown: correctionLogic.correctionSnapshotKnown
    property alias correctionCheckedRangeCount: correctionLogic.correctionCheckedRangeCount
    property alias correctionLastCheckAtMs: correctionLogic.correctionLastCheckAtMs
    property alias correctionRequestSerial: correctionLogic.correctionRequestSerial
    property alias pendingCorrectionRequestId: correctionLogic.pendingCorrectionRequestId
    property alias pendingCorrectionRevision: correctionLogic.pendingCorrectionRevision
    property alias pendingCorrectionProjectId: correctionLogic.pendingCorrectionProjectId
    property alias pendingCorrectionChapterId: correctionLogic.pendingCorrectionChapterId
    property alias pendingCorrectionText: correctionLogic.pendingCorrectionText
    property alias pendingCorrectionSilent: correctionLogic.pendingCorrectionSilent
    property alias correctionInFlightScanId: correctionLogic.correctionInFlightScanId
    property alias correctionPeriodicScanQueued: correctionLogic.correctionPeriodicScanQueued
    property alias correctionManualScanQueued: correctionLogic.correctionManualScanQueued
    property alias correctionTrackedRevision: correctionLogic.correctionTrackedRevision
    property alias correctionTrackedProjectId: correctionLogic.correctionTrackedProjectId
    property alias correctionTrackedChapterId: correctionLogic.correctionTrackedChapterId
    property alias correctionDocumentEpoch: correctionLogic.correctionDocumentEpoch
    property alias correctionRequests: correctionLogic.correctionRequests
    property alias correctionIgnoreRevision: correctionLogic.correctionIgnoreRevision
    property alias annotationRequestSerial: correctionLogic.annotationRequestSerial
    property alias annotationDocumentSessionId: correctionLogic.annotationDocumentSessionId
    property alias annotationApplyRequests: correctionLogic.annotationApplyRequests
    property alias annotationRefreshRequests: correctionLogic.annotationRefreshRequests
    property alias correctionApplyRequestSerial: correctionLogic.correctionApplyRequestSerial
    property alias correctionApplyRequests: correctionLogic.correctionApplyRequests
    property alias lastAppliedDecorationJson: correctionLogic.lastAppliedDecorationJson
    property alias lastAppliedDecorationRevision: correctionLogic.lastAppliedDecorationRevision
    property alias syncFlushFailureReason: saveLogic.syncFlushFailureReason
    property alias isLoadingChapter: saveLogic.isLoadingChapter
    property alias isApplyingFormat: saveLogic.isApplyingFormat
    property alias formatTextInFlight: saveLogic.formatTextInFlight
    property alias settingsSaveGuardActive: saveLogic.settingsSaveGuardActive
    property alias pendingAutoSaveAfterGuard: saveLogic.pendingAutoSaveAfterGuard
    property alias explicitEmptySavePending: saveLogic.explicitEmptySavePending
    property alias lastPotentialExplicitClearAtMs: saveLogic.lastPotentialExplicitClearAtMs
    property alias previousEditorText: saveLogic.previousEditorText
    property alias lastSavedEditorText: saveLogic.lastSavedEditorText
    property alias editorDocumentProjectId: saveLogic.editorDocumentProjectId
    property alias editorDocumentVolumeId: saveLogic.editorDocumentVolumeId
    property alias editorDocumentChapterId: saveLogic.editorDocumentChapterId
    property alias committedEditorRevision: saveLogic.committedEditorRevision
    property alias lastSavedEditorRevision: saveLogic.lastSavedEditorRevision
    property alias committedChapterGeneration: saveLogic.committedChapterGeneration
    property alias committedChapterRevision: saveLogic.committedChapterRevision
    property alias committedChapterSha256: saveLogic.committedChapterSha256
    property alias chapterVersionInstalled: saveLogic.chapterVersionInstalled
    property alias chapterSaveSession: saveLogic.chapterSaveSession
    property alias pendingChapterSaves: saveLogic.pendingChapterSaves
    property alias pendingChapterSaveIds: saveLogic.pendingChapterSaveIds
    property alias pendingChapterSwitchCallbacks: saveLogic.pendingChapterSwitchCallbacks
    property alias chapterSwitchRequestSerial: saveLogic.chapterSwitchRequestSerial
    property alias chapterSaveContinuations: saveLogic.chapterSaveContinuations
    property alias cachedDraftText: saveLogic.cachedDraftText
    property alias cachedDraftRevision: saveLogic.cachedDraftRevision
    property alias cachedDraftSha256: saveLogic.cachedDraftSha256
    property alias cachedDraftAvailable: saveLogic.cachedDraftAvailable
    property alias chapterSaveConflictNotified: saveLogic.chapterSaveConflictNotified
    property alias pendingSyncFlushContinuation: saveLogic.pendingSyncFlushContinuation
    property alias proofBaselineSent: saveLogic.proofBaselineSent
    property alias proofBaselineText: saveLogic.proofBaselineText
    property alias chapterEditorBaseRevision: saveLogic.chapterEditorBaseRevision


    signal emptySaveBlocked(string message)
    signal chapterSaveConflict(string message)
    signal chapterLoaded(string projectId, string volumeId, string chapterId)
    signal chapterLoadFailed(string projectId, string volumeId, string chapterId, string reason)
    signal annotationTargetActivated(var target)
    signal annotationLinkChoicesRequested(var choices)
    signal annotationLinkActivationFailed(string message)
    signal referenceSelectionChanged(var references)

    // Target UI bindings
    property var targetEditorItem: null
    property var editorBackendRef: null
    property var annotationBackendRef: null
    required property var dt
    // Issue #709 评论 issue-body-709: 主题诊断需要读取 ThemeController runtime state
    //（appearance_mode/is_dark/color_source），由 WritingWorkspace 注入。
    property var themeControllerRef: null

    // Issue #933：设置后端由 WritingWorkspace 显式注入，不再依赖全局 context property。
    property var settingsBackendRef: null

    // Chapter state — single source of truth, updated only after successful load
    property string projectId: ""
    property string volumeId: ""
    property string chapterId: ""
    property string chapterTitle: ""
    readonly property bool hasUnsavedEdits: chapterId !== "" && lastSavedEditorRevision >= 0
        && committedEditorRevision > lastSavedEditorRevision
    readonly property string saveStatus: {
        var status = editorBackendRef ? editorBackendRef.save_status : ""
        // 后端文案记录上一次保存结果；新编辑以已提交事务和落盘回执的 revision 为准。
        if (hasUnsavedEdits && (!status || status === QT_TR_NOOP("已保存") || status === QT_TR_NOOP("已清空")))
            return qsTr("未保存")
        return status
    }
    // 打开／重载时直接统计 Core 返回的正文，后续输入由 statsTimer 防抖。
    readonly property int chapterWordCount: chapterId && editorBackendRef ? editorBackendRef.word_count : 0


    property var referenceNeighbors: []
    // Issue #1064：纠错调度只认「应用前台 + 已打开活动章节」。前台状态由
    // WritingWorkspace 从 main.qml 的写作会话前台定义注入；退后台只停表，
    // 不清任何待检查脏区。
    property bool applicationForeground: false
    readonly property int correctionPeriodicIntervalMs: 60000
    // Issue #1055：同一事件循环只排一次高度刷新；逐键各排一次会把
    // flush_content_height 和布局/绑定更新叠成多份。
    property bool contentHeightFlushScheduled: false
    property var editorViewportRef: null


    property var annotationRefreshTimer: Timer {
        interval: 120
        repeat: false
        onTriggered: controller.refreshChapterAnnotations()
    }

    // 切章稳定后再做标注/纠错整章快照和实体名读取；连续点章时只在最后一章
    // 停稳后执行一次，避免每点一章都在 GUI 线程复制整章正文。
    property var chapterPostLoadRefreshTimer: Timer {
        interval: 320
        repeat: false
        onTriggered: controller.runChapterPostLoadRefresh()
    }

    // Issue #1064：删除 250ms 输入停顿防抖。纠错扫描改为手动触发 + 前台
    // 活动章节每 60s 周期检查；连续输入、纯选区变化都不重置周期。定时器
    // 只在 chapterId 提交、回到前台时启动，切章/退后台/关闭时停止。
    property var correctionPeriodicTimer: Timer {
        interval: controller.correctionPeriodicIntervalMs
        repeat: true
        running: false
        onTriggered: controller.onCorrectionPeriodicTick()
    }

    // 章节身份提交（开章 / 清空）后本章重新起算首轮 60s；旧章的补跑标记
    // 属于旧文档，直接丢弃。
    onChapterIdChanged: {
        controller.correctionPeriodicScanQueued = false;
        controller.correctionManualScanQueued = false;
        controller.syncCorrectionPeriodicTimer(true);
    }

    // Issue #1064：回到前台只恢复 Core 缓存中的有效结果并重新起算周期，
    // 不立即跑模型；退后台停止本章定时器，待检查脏区保持原样。
    onApplicationForegroundChanged: {
        if (controller.applicationForeground) {
            controller.syncCorrectionPeriodicTimer(true);
            controller.requestCorrectionSnapshot();
        } else {
            controller.correctionPeriodicTimer.stop();
        }
    }

    // Autosave timer
    property var autoSaveTimer: Timer {
        interval: controller.settingsBackendRef ? controller.settingsBackendRef.setting_auto_save_delay_ms : 1500
        repeat: false
        onTriggered: {
            if (!editorBackendRef || !controller.chapterId || !controller.projectId || !controller.volumeId) return;
            if (!controller.settingsBackendRef || !controller.settingsBackendRef.setting_auto_save_enabled) return;
            if (controller.saveGuardActive()) {
                controller.pendingAutoSaveAfterGuard = true;
                return;
            }
            controller.queueCurrentChapterSave();
        }
    }

    // Issue #1059：后台保存回执轮询。worker 串行执行，QML 按 request id
    // 顺序应用回执；同一章节后一笔请求的 base 已由 Rust 队列用前一回执推进，
    // QML 不在这里改写 committedChapter*。
    property var chapterSavePollTimer: Timer {
        interval: 40
        repeat: true
        running: false
        onTriggered: controller.pollChapterSaveResults()
    }


    property var syncFlushGuardTimer: Timer {
        interval: 50
        repeat: true
        running: false
        onTriggered: controller.pollPendingSyncFlush()
    }

    property var settingsGuardTimer: Timer {
        interval: 300
        repeat: false
        onTriggered: {
            controller.settingsSaveGuardActive = false;
            controller.syncEditorSessionToBackend();
            if (!controller.pendingAutoSaveAfterGuard) return;
            controller.pendingAutoSaveAfterGuard = false;
            if (!controller.settingsBackendRef || !controller.settingsBackendRef.setting_auto_save_enabled) return;
            if (!controller.chapterId || !controller.projectId || !controller.volumeId) return;

            var read = controller.readEditorPlainText();
            if (read.suspiciousEmpty) {
                controller.blockUnsafeEmptySave("settings_guard_autosave", read);
                return;
            }
            if (read.text === controller.lastSavedEditorText) return;
            controller.autoSaveTimer.restart();
        }
    }

    function colorToHex(colorValue, fallback) {
        if (colorValue === undefined || colorValue === null) return fallback;
        if (typeof colorValue === "string") return colorValue;
        var r = Math.round(Math.max(0, Math.min(1, colorValue.r)) * 255);
        var g = Math.round(Math.max(0, Math.min(1, colorValue.g)) * 255);
        var b = Math.round(Math.max(0, Math.min(1, colorValue.b)) * 255);
        function componentHex(value) {
            var hex = value.toString(16).toUpperCase();
            return hex.length === 1 ? "0" + hex : hex;
        }
        return "#" + componentHex(r) + componentHex(g) + componentHex(b);
    }

    function logRenderColorProbe(reason) {
        // Issue #709 评论 issue-body-709: 不再读旧 appState.settings.themeMode。
        // 只读 ThemeController runtime state 和 designTokens。同一条诊断写出
        // appearance_mode/is_dark/color_source/primary/surface/on_surface/
        // on_surface_variant，便于定位深色模式文字仍为黑色的问题。
        if (!editorBackendRef || !editorBackendRef.log_qml) return;
        var tc = themeControllerRef ? themeControllerRef : null;
        var appearanceMode = tc ? tc.appearance_mode : "<null>";
        var isDark = dt ? dt.isDark : "<no-dt>";
        var colorSource = tc ? tc.color_source : "<null>";
        var editorText = dt ? String(dt.editorText) : "<no-dt>";
        var convertedEditorText = dt ? controller.colorToHex(dt.editorText, dt.textPrimary) : "<no-dt>";
        var primary = dt ? String(dt.primary) : "<no-dt>";
        var surface = dt ? String(dt.surface) : "<no-dt>";
        var onSurface = dt ? String(dt.onSurface) : "<no-dt>";
        var onSurfaceVariant = dt ? String(dt.onSurfaceVariant) : "<no-dt>";
        editorBackendRef.log_qml("info", "editor", "theme_color_probe",
                           "reason=" + reason
                           + " appearance_mode=" + appearanceMode
                           + " isDark=" + isDark
                           + " color_source=" + colorSource
                           + " primary=" + primary
                           + " surface=" + surface
                           + " on_surface=" + onSurface
                           + " on_surface_variant=" + onSurfaceVariant
                           + " designTokens.editorText=" + editorText
                           + " colorToHex(editorText)=" + convertedEditorText);
    }

    // Stats + word count debounce timer — batches per-keystroke FFI calls.
    // Issue #843: statsTimer 只负责 calculate_word_count（全文扫描）。
    // 编辑事务统计（cause + inserted/deleted）由 editor_change_applied signal
    // 直接从 Rust EditorEditResult 发出，不再走 300ms 文本 diff。
    property var statsTimer: Timer {
        interval: 300
        repeat: false
        onTriggered: {
            if (!controller.chapterId || !controller.editorBackendRef) return;
            // Issue #1062 1.3：一次 Core 快照同时供字数统计与可恢复草稿使用，
            // 草稿正文摘要直接取快照里的 contentSha256，不在 QML 自己算。
            var snapshot = controller.readCommittedEditorSnapshot("draft_autosave");
            if (snapshot.ok && snapshot.wordCount >= 0) {
                // 快照里已带同次算好的字数，不再把整章正文传回 Rust 重算。
                if (Number(controller.editorBackendRef.word_count) !== snapshot.wordCount)
                    controller.editorBackendRef.word_count = snapshot.wordCount;
            } else {
                // 兼容没有 wordCount 的旧快照/旧 Item：仍按原口径用快照正文重算。
                var plainText = snapshot.ok ? snapshot.text : controller.getEditorPlainText();
                controller.editorBackendRef.calculate_word_count(plainText);
            }
            if (snapshot.ok && !controller.saveGuardActive())
                controller.updateActiveChapterDraft(snapshot, false);
        }
    }


    // NOTE: sync is NOT triggered by save. Auto-sync has been removed
    // (Issue #729). This is intentional: save ≠ sync.

    property var editorItemConnections: Connections {
        target: targetEditorItem ? targetEditorItem : null
        function onText_changed() {
            controller.handlePlainTextChanged();
            controller.scheduleContentHeightFlush();
        }
        function onSelection_changed() {
            controller.updateReferenceSelection();
        }
        // Issue #843: 编辑事务事实从 Rust EditorEditResult 直接传来，
        // cause + inserted/deleted 不再在 QML 中用文本长度 diff 猜。
        function onEditor_change_applied(cause, insertedChars, deletedChars,
                                         baseRevision, newRevision, editRangesJson,
                                         changesJson, oldSelectionAnchor, oldSelectionHead,
                                         newSelectionAnchor, newSelectionHead,
                                         beforeTextSha256, afterTextSha256) {
            // Issue #1069：切章/开章屏障期间不再把迟到编辑事实交给旧章 actor。
            // 屏障前的编辑已在 requestChapterSave 的快照里，并已按发生顺序
            // 同步投递；这里到达的事实只可能是旧文档禁用输入后的残余。
            if (controller.isLoadingChapter) {
                controller.logWriterWarning("editor_change_during_load_barrier",
                    "cause=" + cause + ", newRevision=" + Number(newRevision));
                return;
            }
            // Issue #1052：只记录已提交 Core revision，用于保存快照的单调性校验。
            // 不再按删除字符数累计"删了多少"，保存合法性完全由同一时点快照
            // （正文 + revision + 内容摘要）证明，不做长度猜测。
            var appliedRevision = Number(newRevision)
            if (isFinite(appliedRevision)) {
                controller.committedEditorRevision = appliedRevision
                controller.syncEditorSessionToBackend()
            }
            controller.submitAnnotationEditFact({
                projectId: controller.projectId,
                chapterId: controller.chapterId,
                cause: cause,
                baseRevision: Number(baseRevision),
                newRevision: Number(newRevision),
                editRangesJson: String(editRangesJson || "[]")
            });
            if (controller.chapterId && controller.editorBackendRef) {
                // Issue #1062 1.3：编辑事实由后端同时持久化为可恢复草稿，
                // QML 不再维护待提交证明事件批次。
                var acceptedEventId = controller.editorBackendRef.record_editor_change_stats(
                    controller.projectId, controller.volumeId, controller.chapterId,
                    cause, insertedChars, deletedChars, changesJson,
                    baseRevision, newRevision, oldSelectionAnchor, oldSelectionHead,
                    newSelectionAnchor, newSelectionHead,
                    controller.proofBaselineSent ? "" : controller.proofBaselineText,
                    !controller.proofBaselineSent,
                    beforeTextSha256, afterTextSha256,
                    Number(controller.chapterSaveSession), controller.committedChapterGeneration,
                    Number(controller.committedChapterRevision), controller.committedChapterSha256);
                // Issue #1075：只有后端确实接受事实（返回稳定 event ID）后才认为
                // 证明基线已发送；编码失败/空批次返回空串，下一笔继续带基线。
                if (String(acceptedEventId || "") !== "") {
                    controller.proofBaselineSent = true;
                }
            }
        }
    }

    property var annotationBackendConnections: Connections {
        target: annotationBackendRef ? annotationBackendRef : null
        function onAnnotation_chapter_ready(requestId, documentSessionId,
                                            projectId, chapterId,
                                            textRevision, snapshotJson) {
            controller.receiveAnnotationSnapshot(
                requestId, documentSessionId, projectId, chapterId,
                textRevision, snapshotJson)
        }
        function onAnnotation_chapter_failed(requestId, documentSessionId,
                                             projectId, chapterId,
                                             textRevision, message) {
            controller.receiveAnnotationFailure(
                requestId, documentSessionId, projectId, chapterId,
                textRevision, message)
        }
        function onAnnotation_edits_applied(requestId, documentSessionId,
                                            projectId, chapterId,
                                            baseRevision, textRevision,
                                            success, message) {
            controller.receiveAnnotationEditsApplied(
                requestId, documentSessionId, projectId, chapterId,
                baseRevision, textRevision, success, message)
        }
    }

    property var correctionBackendConnections: Connections {
        target: editorBackendRef ? editorBackendRef : null
        function onCorrection_check_ready(requestId, textRevision, snapshotJson) {
            controller.receiveCorrectionSuggestions(requestId, textRevision, snapshotJson);
        }
        function onCorrection_check_failed(requestId, textRevision, message) {
            controller.receiveCorrectionFailure(requestId, textRevision, message);
        }
        function onCorrection_edits_applied(requestId, projectId, chapterId,
                                            textRevision, success, message) {
            controller.receiveCorrectionEditsApplied(
                requestId, projectId, chapterId, textRevision, success, message);
        }
    }

    property var chapterSwitchBackendConnections: Connections {
        target: editorBackendRef ? editorBackendRef : null
        function onChapter_switch_ready(requestId, resultJson) {
            controller.receiveChapterSwitchReady(requestId, resultJson);
        }
        function onChapter_switch_failed(requestId, reason) {
            controller.receiveChapterSwitchFailed(requestId, reason);
        }
    }

    // Safe plain text extraction via SujianEditorItem in Rust.
    // Never returns HTML regardless of textFormat setting.
    function getEditorPlainText() {
        return readEditorPlainText().text;
    }

    function normalizePlainText(text) {
        if (text === undefined || text === null) return "";
        return String(text).replace(/\u2029/g, "\n").replace(/\r\n/g, "\n").replace(/\r/g, "\n");
    }

    // Issue #1055：一次事件循环里的多次 text_changed 合并为一次高度刷新。
    // 逐键各排一次会让高度信号、绑定求值和布局在同一个事件循环里重复执行。
    function scheduleContentHeightFlush() {
        if (contentHeightFlushScheduled) return;
        contentHeightFlushScheduled = true;
        Qt.callLater(controller.flushContentHeightAfterEdit);
    }

    function flushContentHeightAfterEdit() {
        contentHeightFlushScheduled = false;
        if (!targetEditorItem || !targetEditorItem.flush_content_height) return;
        var startedAt = Date.now();
        targetEditorItem.flush_content_height();
        var elapsedMs = Date.now() - startedAt;
        if (elapsedMs >= 4) {
            logWriterInfo("editor.ui.content_height",
                "reason=text_changed, flush_ms=" + elapsedMs
                + ", revision=" + Number(targetEditorItem.text_revision));
        }
    }

    function applyTextDecorations() {
        if (!targetEditorItem || !targetEditorItem.set_text_decorations_json) return;
        var revision = Number(targetEditorItem.text_revision);
        // Native rejects an entire batch if even one span is from an old revision.
        var spans = proofreadingDecorations.concat(annotationDecorations)
                .concat(referenceDecorations).filter(function(span) {
            return Number(span.textRevision) === revision;
        });
        var decorationsJson = JSON.stringify(spans);
        // 标注与校对可能为同一 revision 连续要求刷新；native 几何已经一致时
        // 不再全量重建。
        if (decorationsJson === lastAppliedDecorationJson
                && revision === lastAppliedDecorationRevision) return;
        lastAppliedDecorationJson = decorationsJson;
        lastAppliedDecorationRevision = revision;
        var startedAt = Date.now();
        targetEditorItem.set_text_decorations_json(decorationsJson);
        var elapsedMs = Date.now() - startedAt;
        if (elapsedMs >= 2) {
            logWriterInfo("editor.ui.decorations",
                "reason=refresh, apply_ms=" + elapsedMs
                + ", spans=" + spans.length + ", revision=" + revision);
        }
    }

    // 切章稳定后的统一刷新入口：章节身份、编辑器正文和 revision 都就绪后，
    // 再恢复纠错快照、实体名和标注，避免连续切章时每章都做整章文本复制。
    function runChapterPostLoadRefresh() {
        if (isLoadingChapter || !projectId || !chapterId || !targetEditorItem) return;
        if (loadedEditorDocumentIdentity() !== editorDocumentIdentity()) return;
        refreshCorrectionEntityNames(projectId);
        // 纠错快照与标注快照都需要整章正文；同一轮刷新只从编辑器读一次，
        // 避免切章后连续两次全文跨桥拷贝与归一化。
        var chapterText = getEditorPlainText();
        requestCorrectionSnapshot(chapterText);
        annotationRefreshTimer.stop();
        refreshChapterAnnotations(chapterText);
    }

    onReferenceNeighborsChanged: {
        rebuildReferenceDecorations()
        applyTextDecorations()
    }

    // Issue #982：把 Core 搜索结果中的原始 UTF-8 字节范围映射为编辑器选区。
    // 使用与校对跳转相同的字节校验路径，不依赖 QML 自行换算正文位置。
    function revealSearchRange(startByte, endByte) {
        if (!targetEditorItem || !targetEditorItem.reveal_text_match) return false;
        var start = Number(startByte);
        var end = Number(endByte);
        if (!isFinite(start) || !isFinite(end) || start < 0 || end < start) return false;
        var text = getEditorPlainText();
        try {
            var positions = correctionPositionsForBytes(text, [start, end]);
            var startUtf16 = positions[0].utf16;
            var endUtf16 = positions[1].utf16;
            if (endUtf16 <= startUtf16) return false;
            var original = text.slice(startUtf16, endUtf16);
            var revision = Number(targetEditorItem.text_revision);
            if (!isFinite(revision) || revision < 0) return false;
            var revealed = targetEditorItem.reveal_text_match(
                start,
                end,
                original,
                revision
            );
            if (revealed && editorViewportRef && editorViewportRef.revealCurrentCaret) {
                editorViewportRef.revealCurrentCaret();
            }
            return revealed;
        } catch (e) {
            return false;
        }
    }

    function readEditorItemPlainText() {
        if (!targetEditorItem) return "";
        try {
            if (targetEditorItem.get_plain_text) {
                return normalizePlainText(targetEditorItem.get_plain_text());
            }
            if (targetEditorItem.plain_text !== undefined) {
                return normalizePlainText(targetEditorItem.plain_text);
            }
        } catch (e) {
            logWriterWarning("editor_item_get_plain_text_failed", "error=" + e);
        }
        return "";
    }

    function readEditorPlainText() {
        var editorItemText = readEditorItemPlainText();
        // The guard protects persisted content. Transient text that was never
        // saved must not make undo-back-to-empty look like a destructive save.
        var hadKnownEditorItemContent = lastSavedEditorText.length > 0;
        if (editorItemText.length === 0 && hadKnownEditorItemContent && hasRecentExplicitClearCandidate(true)) {
            explicitEmptySavePending = true;
        }
        return {
            "text": editorItemText,
            "editorItemLength": editorItemText.length,
            "suspiciousEmpty": editorItemText.length === 0 && hadKnownEditorItemContent && !explicitEmptySavePending
        };
    }

    function saveGuardActive() {
        return isLoadingChapter || isApplyingFormat || settingsSaveGuardActive;
    }

    // ── Issue #1052：保存与已提交事务 revision/章节身份配对 ──────────────────

    function editorDocumentIdentity() {
        return projectId + "|" + volumeId + "|" + chapterId;
    }

    function loadedEditorDocumentIdentity() {
        return editorDocumentProjectId + "|" + editorDocumentVolumeId + "|" + editorDocumentChapterId;
    }

    // 只上报编辑器会话事实（身份/revision/保存态/阻塞态），不在 QML 做切章决策。
    function syncEditorSessionToBackend() {
        if (!editorBackendRef || !editorBackendRef.sync_editor_session_state) return;
        editorBackendRef.sync_editor_session_state(
            String(editorDocumentProjectId || ""),
            String(editorDocumentVolumeId || ""),
            String(editorDocumentChapterId || ""),
            Number(committedEditorRevision),
            Number(lastSavedEditorRevision),
            chapterVersionInstalled === true,
            Number(pendingChapterSaveIds.length),
            formatTextInFlight || isApplyingFormat || settingsSaveGuardActive
                || explicitEmptySavePending
                || (targetEditorItem
                    && Number(targetEditorItem.text_revision) !== Number(committedEditorRevision)));
    }

    // 编辑器每次真正载入正文（load_document_text / reload_plain_text / 清空）后
    // 调用：把文档身份和 Core revision 基线绑定到同一份已提交正文。
    //
    // Issue #1059：同时开启新的保存会话并丢弃上一会话的待应用回执。旧请求的
    // 写盘仍由 Rust 队列完成（不会丢数据），但它不能再改写新文档的 base/buffer。
    // Issue #1062 1.3：上一会话仍在等待的 continuation 以失败回执收口，
    // 不能让调用方永久挂起。
    function markEditorDocumentLoaded(pId, vId, cId) {
        // Issue #1062 评论 #7187981523：版本与文档身份的原子性由开章结果应用入口
        // 负责——它先校验并安装完整 version，再由后端切章队列回投后调用本函数。
        // 格式化/重载走的是同一章节的持久版本，不重新安装 version，
        // 因此这里不能以 chapterVersionInstalled 拒绝，否则会跳过会话重置。
        editorDocumentProjectId = pId || "";
        editorDocumentVolumeId = vId || "";
        editorDocumentChapterId = cId || "";
        var revision = targetEditorItem ? Number(targetEditorItem.text_revision) : -1;
        committedEditorRevision = revision;
        lastSavedEditorRevision = revision;
        // Issue #1069：旧 chapterSaveSession 的结果不再交付 UI，但已开始的
        // Core 写盘不取消；Rust 侧只放弃结果订阅并回收正文副本。
        var previousSession = Number(chapterSaveSession);
        if (editorBackendRef && editorBackendRef.abandon_chapter_save_session) {
            editorBackendRef.abandon_chapter_save_session(previousSession);
        }
        chapterSaveSession += 1;
        chapterSaveConflictNotified = false;
        pendingChapterSaves = ({});
        pendingChapterSaveIds = [];
        abandonChapterSaveContinuations("editor_document_loaded");
        cachedDraftText = "";
        cachedDraftRevision = 0;
        cachedDraftSha256 = "";
        cachedDraftAvailable = false;
        chapterSavePollTimer.stop();
        statsTimer.stop();
        syncEditorSessionToBackend();
        return true;
    }

    // Issue #1051：跨卷移动了当前正在编辑的章节时，只迁移文档身份（卷 ID），
    // 不重载正文、不重置 revision 基线。否则保存快照的身份校验会拒绝落盘，
    // 且用旧卷 ID 保存会写到已不存在的路径。
    function rebindEditorVolume(pId, newVolumeId, cId) {
        editorDocumentProjectId = pId || "";
        editorDocumentVolumeId = newVolumeId || "";
        editorDocumentChapterId = cId || "";
        syncEditorSessionToBackend();
    }

    function clearEditorDocumentIdentity() {
        editorDocumentProjectId = "";
        editorDocumentVolumeId = "";
        editorDocumentChapterId = "";
        committedEditorRevision = -1;
        lastSavedEditorRevision = -1;
        syncEditorSessionToBackend();
    }

    function logWriterInfo(event, message) {
        var msg = message || "";
        if (editorBackendRef && editorBackendRef.log_qml) {
            editorBackendRef.log_qml("info", "editor", event, msg);
        }
    }

    // Issue #1052：调用方已在同一份快照里知道正文是否为空，这里不再重读整章
    // 正文（保存快照只允许做一次全章读取）。只判断"刚发生显式清空候选"。
    function hasRecentExplicitClearCandidate(editorTextEmpty) {
        if (!targetEditorItem) return false;
        return editorTextEmpty === true && (Date.now() - lastPotentialExplicitClearAtMs) < 2000;
    }

    function markPotentialExplicitClear() {
        if (!targetEditorItem || saveGuardActive()) return;
        // Issue #1052：该函数在每个破坏性按键（Backspace/Delete/Ctrl+X）上调用。
        // 旧实现用 get_plain_text() 复制整章正文只为判断"是否接近空"，大章节
        // 连续删除会造成明显卡顿。改用 O(1) 的 plain_text_length / content_empty。
        var editorTextBytes = -1;
        if (targetEditorItem.plain_text_length !== undefined) {
            editorTextBytes = Number(targetEditorItem.plain_text_length);
        } else if (targetEditorItem.content_empty !== undefined) {
            editorTextBytes = targetEditorItem.content_empty === true ? 0 : 1;
        } else {
            editorTextBytes = readEditorItemPlainText().length;
        }
        // <=4 bytes 覆盖最多一个非 ASCII 字符（CJK 3 bytes / emoji 4 bytes），
        // 保持旧语义"只剩 <=1 个字符时视为显式清空候选"。
        var nearEmpty = editorTextBytes >= 0 && editorTextBytes <= 4;
        var hasSelection = targetEditorItem.has_selection === true;
        if (nearEmpty || hasSelection) {
            lastPotentialExplicitClearAtMs = Date.now();
        }
    }

    function logWriterWarning(event, message) {
        var msg = message || "";
        if (editorBackendRef && editorBackendRef.log_qml) {
            editorBackendRef.log_qml("warn", "editor", event, msg);
        }
    }

    function blockUnsafeEmptySave(reason, read) {
        var details = "reason=" + reason
                + ", previousLen=" + previousEditorText.length
                + ", lastSavedLen=" + lastSavedEditorText.length
                + ", editorItemLen=" + (read ? read.editorItemLength : -1);
        logWriterWarning("empty_save_blocked", details);
        if (editorBackendRef) {
            editorBackendRef.save_status = qsTr("已阻止空内容保存");
        }
        autoSaveTimer.stop();
        pendingAutoSaveAfterGuard = false;
        return false;
    }

    // Issue #1062 1.3：同步前的正文 durable 落盘改为异步续接。
    // 成功 / 失败都通过 onDone(ok) 通知；失败原因写入 syncFlushFailureReason。
    function flushActiveEditorBeforeSync(onDone) {
        syncFlushFailureReason = ""
        var finished = typeof onDone === "function" ? onDone : null;
        if (!editorBackendRef || !chapterId || !projectId || !volumeId) {
            if (finished) finished(true);
            return;
        }
        if (saveGuardActive()) {
            // Issue #1062 评论 #7187981523：guard 期间没有 durable 回执，
            // 不能直接 finished(true)。保留 continuation，guard 解除后
            // 重新走快照 + 入队 + 回执；被新调用覆盖时旧的以失败收口。
            if (typeof pendingSyncFlushContinuation === "function") {
                var supersededContinuation = pendingSyncFlushContinuation;
                pendingSyncFlushContinuation = null;
                logWriterWarning("flush_before_sync_guard_superseded",
                    "reason=guard_active_new_request, identity=" + editorDocumentIdentity());
                supersededContinuation(false);
            }
            pendingSyncFlushContinuation = function(ok) {
                if (finished) finished(ok);
            };
            syncFlushGuardTimer.running = true;
            return;
        }
        // Issue #1052：同步前的落盘同样只消费同一时点的完整 Core 快照。
        var snapshot = readCommittedEditorSnapshot("flush_before_sync");
        if (!snapshot.ok) {
            syncFlushFailureReason = qsTr("编辑器正文快照与已提交版本不一致，已阻止保存")
            logWriterWarning("flush_before_sync_snapshot_rejected",
                "reason=" + snapshot.reason
                + ", identity=" + editorDocumentIdentity())
            if (finished) finished(false);
            return;
        }
        if (snapshot.suspiciousEmpty) {
            syncFlushFailureReason = qsTr("检测到可疑空正文，已阻止保存")
            logWriterWarning("flush_before_sync_blocked_empty", "blocked suspicious empty save before sync");
            if (finished) finished(false);
            return;
        }
        // Issue #1059：同步前必须有已落盘回执；“已入队”不等于已保存。
        var requestId = enqueueChapterSaveSnapshot(snapshot, "flush_before_sync",
            function(result) {
                var status = String(result && result.status ? result.status : "");
                if (status === "ok") {
                    if (finished) finished(true);
                    return;
                }
                // 不新增未翻译文案：pending/timeout 只在等不到回执时出现，细节进日志。
                if (status === "pending" || (result && result.timedOut === true)) {
                    syncFlushFailureReason = qsTr("保存当前章节失败")
                    logWriterWarning("flush_before_sync_pending",
                        "chapter save receipt timed out before sync")
                } else {
                    syncFlushFailureReason = result
                        ? (result.rawError || result.messageKey || result.errorCode
                           || qsTr("保存当前章节失败"))
                        : qsTr("保存当前章节失败")
                }
                logWriterWarning("flush_before_sync_failed", "save failed before sync, blocking sync");
                if (finished) finished(false);
            });
        if (requestId <= 0) {
            if (!syncFlushFailureReason) syncFlushFailureReason = qsTr("保存当前章节失败")
            logWriterWarning("flush_before_sync_failed", "save queue rejected snapshot");
            if (finished) finished(false);
        }
    }

    // Issue #1062 评论 #7187981523：保存 base 只能来自完整的持久化版本。
    // objectGeneration 允许任意非空字符串（不做格式判断）；revision 必须是
    // 合法非负整数，0 是合法版本；contentSha256 必须是字符串。
    function isCompleteChapterVersion(version) {
        if (!version || typeof version !== "object") return false;
        if (typeof version.objectGeneration !== "string") return false;
        if (typeof version.revision !== "number" || !Number.isInteger(version.revision)
                || version.revision < 0) return false;
        if (typeof version.contentSha256 !== "string") return false;
        return true;
    }

    // 只有完整版本才能写入 committedChapter*；返回值表示是否安装成功。
    function applyCommittedChapterVersion(version) {
        if (!isCompleteChapterVersion(version)) return false;
        committedChapterGeneration = version.objectGeneration;
        committedChapterRevision = version.revision;
        committedChapterSha256 = version.contentSha256;
        return true;
    }

    function committedChapterVersionMatches(version) {
        if (!version) return false;
        return String(version.objectGeneration || "") === committedChapterGeneration
                && Number(version.revision || 0) === committedChapterRevision
                && String(version.contentSha256 || "") === committedChapterSha256;
    }

    // Issue #1062 1.3：把正文快照交给章节 actor 维护可恢复草稿。
    // force=true 只用于保存 / 切章 / 离开作品 / 关窗等边界。
    // 内容摘要取 Core 快照的 contentSha256，不在 QML 侧重新计算。
    function updateActiveChapterDraft(snapshot, force) {
        if (!editorBackendRef || !editorBackendRef.update_chapter_draft_text) return false;
        if (!snapshot || snapshot.ok !== true) return false;
        if (!projectId || !chapterId) return false;
        if (loadedEditorDocumentIdentity() !== editorDocumentIdentity()) return false;
        editorBackendRef.update_chapter_draft_text(
            projectId, volumeId, chapterId, Number(chapterSaveSession),
            snapshot.text, Number(snapshot.revision), String(snapshot.contentSha256 || ""),
            committedChapterGeneration, Number(committedChapterRevision), committedChapterSha256,
            Number(chapterEditorBaseRevision), force === true);
        cacheChapterDraftSnapshot(snapshot);
        return true;
    }

    // Issue #1062 1.3：离开作品 / 切路由前用当前 Core 快照 force 刷新草稿。
    // update_chapter_draft_text 只向章节 actor 投递命令，不做 GUI 线程磁盘 I/O。
    function flushActiveChapterDraftNow() {
        var snapshot = readCommittedEditorSnapshot("leave_writing");
        if (!snapshot.ok) {
            logWriterWarning("chapter_draft_leave_skipped", "reason=" + snapshot.reason);
            return false;
        }
        return updateActiveChapterDraft(snapshot, true);
    }

    function cacheChapterDraftSnapshot(snapshot) {
        if (!snapshot || snapshot.ok !== true) return;
        cachedDraftText = snapshot.text;
        cachedDraftRevision = Number(snapshot.revision);
        cachedDraftSha256 = String(snapshot.contentSha256 || "");
        cachedDraftAvailable = true;
    }

    // Issue #1062 1.3：编辑器销毁 / 离开作品时只能读缓存值，不再访问
    // 可能已销毁的 SujianEditorItem；读不到就跳过并记日志。
    function flushCachedDraftBeforeUnload() {
        if (!editorBackendRef || !editorBackendRef.update_chapter_draft_text) return false;
        if (!projectId || !chapterId || !cachedDraftAvailable) {
            logWriterWarning("chapter_draft_unload_skipped",
                "reason=no_cached_draft, identity=" + editorDocumentIdentity());
            return false;
        }
        editorBackendRef.update_chapter_draft_text(
            projectId, volumeId, chapterId, Number(chapterSaveSession),
            cachedDraftText, Number(cachedDraftRevision),
            cachedDraftSha256, committedChapterGeneration,
            Number(committedChapterRevision), committedChapterSha256,
            Number(chapterEditorBaseRevision), true);
        return true;
    }

    // 保存成功后只清除 receipt 已确认的这批编辑，不清除随后输入的内容。
    function finishEditorSave(plainText, snapshotRevision, reason, snapshotSha) {
        lastSavedEditorText = plainText;
        previousEditorText = plainText;
        lastSavedEditorRevision = snapshotRevision;
        syncEditorSessionToBackend();
        logWriterInfo("editor_save_committed",
            "reason=" + reason + ", revision=" + snapshotRevision
            + ", contentSha256=" + snapshotSha
            + ", len=" + plainText.length + ", identity=" + editorDocumentIdentity());
        if (plainText.length === 0) {
            explicitEmptySavePending = false;
            lastPotentialExplicitClearAtMs = 0;
        }
    }

    // Issue #1069：切章/开章/清空屏障的统一入口。开始屏障前先提交正在进行的
    // IME composition，再通过 isLoadingChapter 关闭 editor_enabled；否则
    // composition 的 commit 会迟到，落到新文档或形成旧文档的残余编辑事实。
    function commitActiveImeComposition(reason) {
        if (Qt && Qt.inputMethod && typeof Qt.inputMethod.commit === "function") {
            Qt.inputMethod.commit();
        } else {
            logWriterWarning("chapter_barrier_ime_unavailable", "reason=" + reason);
        }
    }

    function beginChapterLoadBarrier(reason) {
        commitActiveImeComposition(reason);
        isLoadingChapter = true;
    }

    function restoreChapterSubmittedVersion(previousVersion, previousInstalled) {
        committedChapterGeneration = String((previousVersion && previousVersion.objectGeneration) || "");
        committedChapterRevision = Number((previousVersion && previousVersion.revision) || 0);
        committedChapterSha256 = String((previousVersion && previousVersion.contentSha256) || "");
        chapterVersionInstalled = previousInstalled === true;
    }

    function applyCurrentSettings() {
        // Issue #721: applyCurrentSettings() 只启动/刷新保存 guard，
        // 不再影响编辑器渲染。主题切换走 text_color/selection_color 等
        // 绑定自动下发，不进入此函数。
        settingsSaveGuardActive = true;
        syncEditorSessionToBackend();
        if (autoSaveTimer.running) {
            pendingAutoSaveAfterGuard = true;
            autoSaveTimer.stop();
        }
        settingsGuardTimer.restart();
    }

    // ── 拆分后公开方法转发（签名与返回值保持原样） ──
    function beginAnnotationDocumentSession() { return correctionLogic.beginAnnotationDocumentSession() }
    function submitAnnotationEditFact(fact) { return correctionLogic.submitAnnotationEditFact(fact) }
    function clearAnnotationDisplayRequests() { return correctionLogic.clearAnnotationDisplayRequests() }
    function cancelPendingCorrectionRequest() { return correctionLogic.cancelPendingCorrectionRequest() }
    function registerCorrectionRequest(requestId) { return correctionLogic.registerCorrectionRequest(requestId) }
    function takeCorrectionResponse(requestId) { return correctionLogic.takeCorrectionResponse(requestId) }
    function updateCorrectionSuggestions(suggestions) { return correctionLogic.updateCorrectionSuggestions(suggestions) }
    function refreshChapterAnnotations(knownText) { return correctionLogic.refreshChapterAnnotations(knownText) }
    function receiveAnnotationSnapshot(requestId, documentSessionId, projectId, chapterId, textRevision, snapshotJson) { return correctionLogic.receiveAnnotationSnapshot(requestId, documentSessionId, projectId, chapterId, textRevision, snapshotJson) }
    function updateReferenceSelection() { return correctionLogic.updateReferenceSelection() }
    function rebuildReferenceDecorations() { return correctionLogic.rebuildReferenceDecorations() }
    function receiveAnnotationFailure(requestId, documentSessionId, projectId, chapterId, textRevision, message) { return correctionLogic.receiveAnnotationFailure(requestId, documentSessionId, projectId, chapterId, textRevision, message) }
    function receiveAnnotationEditsApplied(requestId, documentSessionId, projectId, chapterId, baseRevision, textRevision, success, message) { return correctionLogic.receiveAnnotationEditsApplied(requestId, documentSessionId, projectId, chapterId, baseRevision, textRevision, success, message) }
    function annotationTargetLabel(target, namedEntries, matchedText) { return correctionLogic.annotationTargetLabel(target, namedEntries, matchedText) }
    function resolvedAnnotationLinkChoice(target, namedEntries, matchedText, origin) { return correctionLogic.resolvedAnnotationLinkChoice(target, namedEntries, matchedText, origin) }
    function annotationLinkChoicesAtByte(byteOffset) { return correctionLogic.annotationLinkChoicesAtByte(byteOffset) }
    function activateAnnotationLinkAtByte(byteOffset) { return correctionLogic.activateAnnotationLinkAtByte(byteOffset) }
    function activateAnnotationLinkChoice(choice) { return correctionLogic.activateAnnotationLinkChoice(choice) }
    function clearCorrectionAnnotations() { return correctionLogic.clearCorrectionAnnotations() }
    function releaseCorrectionSession(releaseProjectId, releaseChapterId) { return correctionLogic.releaseCorrectionSession(releaseProjectId, releaseChapterId) }
    function invalidateCorrectionResults(markDirty) { return correctionLogic.invalidateCorrectionResults(markDirty) }
    function syncCorrectionTracking(revision, trackedProjectId, trackedChapterId) { return correctionLogic.syncCorrectionTracking(revision, trackedProjectId, trackedChapterId) }
    function ensureCorrectionTracking(revision) { return correctionLogic.ensureCorrectionTracking(revision) }
    function requestCorrectionChapter() { return correctionLogic.requestCorrectionChapter() }
    function onCorrectionPeriodicTick() { return correctionLogic.onCorrectionPeriodicTick() }
    function syncCorrectionPeriodicTimer(restartFirstRound) { return correctionLogic.syncCorrectionPeriodicTimer(restartFirstRound) }
    function submitCorrectionScan(origin) { return correctionLogic.submitCorrectionScan(origin) }
    function runQueuedCorrectionScan() { return correctionLogic.runQueuedCorrectionScan() }
    function requestCorrectionSnapshot(knownText) { return correctionLogic.requestCorrectionSnapshot(knownText) }
    function correctionPositionsForBytes(text, byteOffsets) { return correctionLogic.correctionPositionsForBytes(text, byteOffsets) }
    function annotateCorrectionPositions(text, suggestions) { return correctionLogic.annotateCorrectionPositions(text, suggestions) }
    function mapCorrectionSuggestionRange(start, end, edits) { return correctionLogic.mapCorrectionSuggestionRange(start, end, edits) }
    function remapVisibleCorrections(base, next, patchRangesJson) { return correctionLogic.remapVisibleCorrections(base, next, patchRangesJson) }
    function reconcileCorrectionEdit(baseRevision, newRevision, patchRangesJson) { return correctionLogic.reconcileCorrectionEdit(baseRevision, newRevision, patchRangesJson) }
    function receiveCorrectionEditsApplied(requestId, projectId, chapterId, textRevision, success, errorMessage) { return correctionLogic.receiveCorrectionEditsApplied(requestId, projectId, chapterId, textRevision, success, errorMessage) }
    function receiveCorrectionSuggestions(requestId, textRevision, snapshotJson) { return correctionLogic.receiveCorrectionSuggestions(requestId, textRevision, snapshotJson) }
    function receiveCorrectionFailure(requestId, textRevision, message) { return correctionLogic.receiveCorrectionFailure(requestId, textRevision, message) }
    function suggestionIsCurrent(suggestion) { return correctionLogic.suggestionIsCurrent(suggestion) }
    function correctionDictionaryEntryDraft(suggestion) { return correctionLogic.correctionDictionaryEntryDraft(suggestion) }
    function jumpToCorrection(suggestion) { return correctionLogic.jumpToCorrection(suggestion) }
    function acceptCorrection(suggestion) { return correctionLogic.acceptCorrection(suggestion) }
    function ignoreCorrection(suggestion, scope) { return correctionLogic.ignoreCorrection(suggestion, scope) }
    function listCorrectionIgnores() { return correctionLogic.listCorrectionIgnores() }
    function removeCorrectionIgnore(scope, entry) { return correctionLogic.removeCorrectionIgnore(scope, entry) }
    function correctionEntityWrittenDraft(suggestion) { return correctionLogic.correctionEntityWrittenDraft(suggestion) }
    function refreshCorrectionEntityNames(projectIdOverride) { return correctionLogic.refreshCorrectionEntityNames(projectIdOverride) }
    function removeCorrectionEntityName(canonical, name) { return correctionLogic.removeCorrectionEntityName(canonical, name) }
    function addCorrectionEntityName(canonical, name, kind) { return correctionLogic.addCorrectionEntityName(canonical, name, kind) }
    function addCorrectionWord(entry, kind) { return correctionLogic.addCorrectionWord(entry, kind) }
    function setCorrectionModelPath(path) { return correctionLogic.setCorrectionModelPath(path) }
    function chooseCorrectionModelPath() { return correctionLogic.chooseCorrectionModelPath() }
    function refreshCorrectionDictionaryStatus() { return correctionLogic.refreshCorrectionDictionaryStatus() }
    function importCorrectionDictionary() { return correctionLogic.importCorrectionDictionary() }

    function readCommittedEditorSnapshot(reason) { return saveLogic.readCommittedEditorSnapshot(reason) }
    function handlePlainTextChanged() { return saveLogic.handlePlainTextChanged() }
    function pollPendingSyncFlush() { return saveLogic.pollPendingSyncFlush() }
    function saveEditorSnapshotVersioned(plainText, allowEmptyOverwrite, reason, snapshotRevision, snapshotSha) { return saveLogic.saveEditorSnapshotVersioned(plainText, allowEmptyOverwrite, reason, snapshotRevision, snapshotSha) }
    function chapterSaveResultMatchesDocument(expected, result) { return saveLogic.chapterSaveResultMatchesDocument(expected, result) }
    function takePendingChapterSave(requestId) { return saveLogic.takePendingChapterSave(requestId) }
    function appendChapterSaveContinuation(requestId, callback) { return saveLogic.appendChapterSaveContinuation(requestId, callback) }
    function consumeChapterSaveReceipt(requestId, result) { return saveLogic.consumeChapterSaveReceipt(requestId, result) }
    function abandonChapterSaveContinuations(reason) { return saveLogic.abandonChapterSaveContinuations(reason) }
    function applyChapterSaveResult(requestId, expected, result) { return saveLogic.applyChapterSaveResult(requestId, expected, result) }
    function pollChapterSaveResults() { return saveLogic.pollChapterSaveResults() }
    function reconcileChapterVersion(receipt) { return saveLogic.reconcileChapterVersion(receipt) }
    function reconcileActiveChapterVersion() { return saveLogic.reconcileActiveChapterVersion() }
    function requestChapterSave(reason, callback) { return saveLogic.requestChapterSave(reason, callback) }
    function enqueueChapterSaveSnapshot(snapshot, reason, callback) { return saveLogic.enqueueChapterSaveSnapshot(snapshot, reason, callback) }
    function saveCurrentChapter(onDone) { return saveLogic.saveCurrentChapter(onDone) }
    function queueCurrentChapterSave() { return saveLogic.queueCurrentChapterSave() }
    function loadChapterContentWithIds(pId, vId, cId, onLoaded) { return saveLogic.loadChapterContentWithIds(pId, vId, cId, onLoaded) }
    function finishChapterOpenFailure(pId, vId, cId, reason, previousVersion, previousInstalled) { return saveLogic.finishChapterOpenFailure(pId, vId, cId, reason, previousVersion, previousInstalled) }
    function receiveChapterSwitchReady(requestId, rawResultJson) { return saveLogic.receiveChapterSwitchReady(requestId, rawResultJson) }
    function receiveChapterSwitchFailed(requestId, reason) { return saveLogic.receiveChapterSwitchFailed(requestId, reason) }
    function applyOpenChapterResult(rawOpenResult, pId, vId, cId, previousVersion, previousInstalled) { return saveLogic.applyOpenChapterResult(rawOpenResult, pId, vId, cId, previousVersion, previousInstalled) }
    function clearActiveChapter() { return saveLogic.clearActiveChapter() }
    function formatText() { return saveLogic.formatText() }
}
