// =============================================================================
// WritingDraftRestoreController.qml - 项目进入时的未提交草稿恢复流程
// =============================================================================
//
// 从 WritingWorkspace.qml 拆出：恢复请求、轮询/退避计时、按章结果收口。
// 草稿扫描与归档规则仍在 Core；恢复状态仍由宿主 WritingWorkspace 持有。
// =============================================================================

import QtQuick

QtObject {
    id: root

    property var host: null

    // Issue #1062 评论 #7214283385 第 3 项：扫描不完整的发现结果不是
    // “没有草稿”。项目级恢复保持未决，按退避重跑完整恢复；只有一次完整
    // 扫描确认后才允许进入编辑。
    property Timer retryTimer: Timer {
        interval: root.host ? root.host.draftRestoreRetryDelay : 1500
        repeat: false
        onTriggered: {
            if (!root.host.draftRestoreProjectId) return
            root.ensureProjectDraftsRestored(root.host.draftRestoreProjectId,
                                             root.host.draftRestoreCallback)
        }
    }

    property Timer pollTimer: Timer {
        interval: 100
        repeat: true
        running: false
        onTriggered: root.pollProjectDraftRestore()
    }

    function logWriterWarning(event, message) {
        if (!root.host.editorBackendRef || !root.host.editorBackendRef.log_qml)
            return
        root.host.editorBackendRef.log_qml("warn", "editor", event, message)
    }

    function ensureProjectDraftsRestored(pId, onReady) {
        var ready = typeof onReady === "function" ? onReady : null
        var pendingCount = 0
        if (pId && root.host.editorBackendRef && root.host.editorBackendRef.restore_project_chapter_drafts) {
            try {
                pendingCount = Number(root.host.editorBackendRef.restore_project_chapter_drafts(pId) || 0)
            } catch (e) {
                pendingCount = 0
                root.logWriterWarning("chapter_draft_restore_request_failed", String(e))
            }
        }
        if (!pId || pendingCount <= 0 || !root.host.editorBackendRef
                || !root.host.editorBackendRef.chapter_draft_restore_status) {
            if (ready) ready()
            return
        }
        root.pollTimer.stop()
        root.host.draftRestoreProjectId = pId
        root.host.draftRestoreCallback = ready
        root.pollTimer.start()
    }

    function pollProjectDraftRestore() {
        var pId = root.host.draftRestoreProjectId
        if (!pId) {
            root.finishProjectDraftRestore(null)
            return
        }
        var status = null
        try {
            status = root.host.editorBackendRef.chapter_draft_restore_status(pId)
        } catch (e) {
            root.logWriterWarning("chapter_draft_restore_status_failed", String(e))
        }
        if (status && status.pending === true) return
        root.finishProjectDraftRestore(status)
    }

    function finishProjectDraftRestore(status) {
        root.pollTimer.stop()
        var ready = root.host.draftRestoreCallback
        var restoredProjectId = root.host.draftRestoreProjectId
        root.host.draftRestoreCallback = null
        root.host.draftRestoreProjectId = ""
        // Issue #1062 评论 7195690539 第 1 项：恢复结果按章收口。
        // - kept/archived：旧草稿已搬进独立归档区，本章可以安全新写；
        // - retry：旧事务在独立槽位等待下次自动重试，新会话写新槽；
        // - blocked：归档失败/新会话冲突，原目录仍可能被覆写，该章必须阻断。
        var keptChapters = (status && status.keptChapters) ? status.keptChapters : []
        var archivedChapters = (status && status.archivedChapters) ? status.archivedChapters : []
        var retryChapters = (status && status.retryChapters) ? status.retryChapters : []
        var blockedChapters = (status && status.blockedChapters) ? status.blockedChapters : []
        root.host.draftKeptChapters = keptChapters
        root.host.draftRetryChapters = retryChapters
        root.host.draftBlockedChapters = blockedChapters
        root.host.draftRestoreStateProjectId = restoredProjectId
        if (keptChapters.length > 0 && root.host.editorBackendRef)
            root.host.editorBackendRef.save_status = qsTranslate("WritingWorkspace", "部分未提交草稿已归档保留；本章编辑将从已保存正文开始")
        if (keptChapters.length > 0) {
            console.warn("chapter drafts archived (kept originals readable, new session uses a fresh slot): "
                         + keptChapters.join(", "))
            console.log("draft.kept", JSON.stringify(keptChapters))
        }
        if (retryChapters.length > 0)
            console.log("draft.retry", JSON.stringify(retryChapters))
        if (blockedChapters.length > 0) {
            console.warn("chapter drafts could not be archived; chapters are blocked: "
                         + blockedChapters.join(", "))
            if (root.host.editorBackendRef)
                root.host.editorBackendRef.save_status = qsTranslate("WritingWorkspace", "部分章节的未提交草稿未能隔离，已阻止打开这些章节，请查看日志与保留目录")
        }
        if (status) {
            var restored = Number(status.restored || 0)
            var failed = Number(status.failed || 0)
            var kept = Number(status.kept || 0)
            // Issue #1062 评论 #7213634487 第 B 项：pending=false 只代表本轮
            // 结束；磁盘上可能仍有未决草稿等待下次入口，不能当成全部恢复完。
            var remaining = Number(status.remaining || 0)
            var deferred = Number(status.deferred || 0)
            var conflicted = Number(status.conflicted || 0)
            console.info("chapter draft restore finished: restored=" + restored
                         + ", failed=" + failed + ", kept=" + kept
                         + ", archived=" + archivedChapters.length
                         + ", retry=" + retryChapters.length
                         + ", blocked=" + blockedChapters.length
                         + ", remaining=" + remaining + ", deferred=" + deferred
                         + ", conflicted=" + conflicted)
            if (remaining > 0 || deferred > 0 || conflicted > 0) {
                root.logWriterWarning("chapter_draft_restore_incomplete",
                    "remaining=" + remaining + ", deferred=" + deferred
                    + ", conflicted=" + conflicted)
                if (root.host.editorBackendRef)
                    root.host.editorBackendRef.save_status = qsTranslate("WritingWorkspace", "仍有未提交草稿待恢复；本次只处理完当前可恢复的一部分")
            }
            if (failed > 0) {
                root.logWriterWarning("chapter_draft_restore_failed",
                    "restored=" + restored + ", failed=" + failed + ", kept=" + kept
                    + ", message=" + String(status.message || ""))
            }
        }
        if (status && status.scanIncomplete === true) {
            root.logWriterWarning("chapter_draft_restore_scan_incomplete",
                "draft discovery incomplete; project recovery stays unresolved: "
                + String(status.message || ""))
            if (root.host.editorBackendRef)
                root.host.editorBackendRef.save_status = qsTranslate("WritingWorkspace", "草稿扫描不完整，正在重试完整恢复；完成前不会打开章节")
            root.host.draftRestoreProjectId = restoredProjectId
            root.host.draftRestoreCallback = ready
            root.logWriterWarning("chapter_draft_restore_rescan",
                "retry in " + root.host.draftRestoreRetryDelay + "ms")
            root.retryTimer.interval = root.host.draftRestoreRetryDelay
            root.host.draftRestoreRetryDelay = Math.min(root.host.draftRestoreRetryDelay * 2, 30000)
            root.retryTimer.start()
            return
        }
        root.host.draftRestoreRetryDelay = 1500
        if (ready) ready()
    }
}
