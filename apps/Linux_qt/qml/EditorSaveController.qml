// =============================================================================
// EditorSaveController.qml — 编辑器保存与章节载入逻辑控制器
// =============================================================================
//
// 层级：Linux_qt UI 层（EditorController.qml 的内部拆分组件）
// 职责：已提交正文快照、章节保存入队与回执、可恢复草稿、章节切换/载入屏障。
// 约束：不渲染界面；共享状态由 EditorController 通过属性别名公开，宿主经 host 注入。
//       外部调用仍走 EditorController.qml 保留的公开方法。
// =============================================================================

import QtQuick

QtObject {
    id: save

    // 宿主 EditorController：跨子系统调用与共享状态全部经此转发。
    property var host: null
    // 原文件函数体中的 controller.xxx 仍指向宿主，保持拆分前语义。
    property var controller: host

    // 宿主共享状态（只读代理）
    property var targetEditorItem: host ? host.targetEditorItem : null
    property var editorBackendRef: host ? host.editorBackendRef : null
    property var settingsBackendRef: host ? host.settingsBackendRef : null
    property string projectId: host ? host.projectId : ""
    property string volumeId: host ? host.volumeId : ""
    property string chapterId: host ? host.chapterId : ""
    property string chapterTitle: host ? host.chapterTitle : ""
    property var annotationRefreshTimer: host ? host.annotationRefreshTimer : null
    property var chapterPostLoadRefreshTimer: host ? host.chapterPostLoadRefreshTimer : null
    property var autoSaveTimer: host ? host.autoSaveTimer : null
    property var chapterSavePollTimer: host ? host.chapterSavePollTimer : null
    property var statsTimer: host ? host.statsTimer : null
    property var syncFlushGuardTimer: host ? host.syncFlushGuardTimer : null

    // 宿主函数转发
    function applyCommittedChapterVersion(version) { return host ? host.applyCommittedChapterVersion(version) : false }
    function beginAnnotationDocumentSession() { return host ? host.beginAnnotationDocumentSession() : 0 }
    function beginChapterLoadBarrier(reason) { if (host) host.beginChapterLoadBarrier(reason) }
    function blockUnsafeEmptySave(reason, read) { return host ? host.blockUnsafeEmptySave(reason, read) : false }
    function clearEditorDocumentIdentity() { if (host) host.clearEditorDocumentIdentity() }
    function commitActiveImeComposition(reason) { if (host) host.commitActiveImeComposition(reason) }
    function committedChapterVersionMatches(version) { return host ? host.committedChapterVersionMatches(version) : false }
    function editorDocumentIdentity() { return host ? host.editorDocumentIdentity() : "" }
    function finishEditorSave(plainText, snapshotRevision, reason, snapshotSha) { if (host) host.finishEditorSave(plainText, snapshotRevision, reason, snapshotSha) }
    function flushActiveEditorBeforeSync(onDone) { if (host) host.flushActiveEditorBeforeSync(onDone) }
    function hasRecentExplicitClearCandidate(editorTextEmpty) { return host ? host.hasRecentExplicitClearCandidate(editorTextEmpty) : false }
    function invalidateCorrectionResults(markDirty) { if (host) host.invalidateCorrectionResults(markDirty) }
    function isCompleteChapterVersion(version) { return host ? host.isCompleteChapterVersion(version) : false }
    function loadedEditorDocumentIdentity() { return host ? host.loadedEditorDocumentIdentity() : "" }
    function logWriterInfo(event, message) { if (host) host.logWriterInfo(event, message) }
    function logWriterWarning(event, message) { if (host) host.logWriterWarning(event, message) }
    function markEditorDocumentLoaded(pId, vId, cId) { return host ? host.markEditorDocumentLoaded(pId, vId, cId) : false }
    function readEditorPlainText() { return host ? host.readEditorPlainText() : ({"text": "", "suspiciousEmpty": false}) }
    function releaseCorrectionSession(releaseProjectId, releaseChapterId) { if (host) host.releaseCorrectionSession(releaseProjectId, releaseChapterId) }
    function requestCorrectionSnapshot(knownText) { if (host) host.requestCorrectionSnapshot(knownText) }
    function restoreChapterSubmittedVersion(previousVersion, previousInstalled) { if (host) host.restoreChapterSubmittedVersion(previousVersion, previousInstalled) }
    function saveGuardActive() { return host ? host.saveGuardActive() : false }
    function syncCorrectionTracking(revision, trackedProjectId, trackedChapterId) { if (host) host.syncCorrectionTracking(revision, trackedProjectId, trackedChapterId) }
    function syncEditorSessionToBackend() { if (host) host.syncEditorSessionToBackend() }
    function updateActiveChapterDraft(snapshot, force) { return host ? host.updateActiveChapterDraft(snapshot, force) : false }

    // 宿主信号转发（信号本身仍由 EditorController.qml 声明给外部连接）
    function chapterLoadFailed(projectId, volumeId, chapterId, reason) { if (host) host.chapterLoadFailed(projectId, volumeId, chapterId, reason) }
    function chapterSaveConflict(message) { if (host) host.chapterSaveConflict(message) }
    function emptySaveBlocked(message) { if (host) host.emptySaveBlocked(message) }

    property string syncFlushFailureReason: ""
    // Internal state
    property bool isLoadingChapter: false
    property bool isApplyingFormat: false
    // Issue #1069：格式化等待在途保存回执期间禁止再次进入格式化，但不进入
    // saveGuardActive()，否则这次格式化请求会被自己的 guard 拦住。
    property bool formatTextInFlight: false
    // Issue #721: 改名为 settingsSaveGuardActive，收窄语义为纯保存 guard。
    // 不再传成 SujianEditorItem.is_applying_settings 的编辑器视觉抑制状态。
    property bool settingsSaveGuardActive: false
    property bool pendingAutoSaveAfterGuard: false
    property bool explicitEmptySavePending: false
    property double lastPotentialExplicitClearAtMs: 0
    property string previousEditorText: ""
    property string lastSavedEditorText: ""
    // Issue #1052：保存必须与"编辑器实际载入的章节 + 同一 Core 已提交 revision"
    // 配对。旧实现只用 controller 的章节 ID 读即时正文；章节切换窗口里的旧
    // snapshot 可能被写进另一个章节，或把过期正文覆盖回当前章节。
    property string editorDocumentProjectId: ""
    property string editorDocumentVolumeId: ""
    property string editorDocumentChapterId: ""
    // 最近一笔编辑事务 signal 报告的 Core revision。保存快照的 revision 不得
    // 早于它，否则说明拿到的是旧版本正文。
    property double committedEditorRevision: -1
    // 最近一次成功落盘时对应的编辑器快照 revision。
    property double lastSavedEditorRevision: -1
    // Issue #1059：当前编辑器已提交的章节持久化版本。保存时把它作为 base
    // 交给 Core；Core 发现磁盘版本已前进时返回 CHAPTER_VERSION_CONFLICT，
    // 不再用旧 buffer 无条件覆盖新正文。
    property string committedChapterGeneration: ""
    property double committedChapterRevision: 0
    property string committedChapterSha256: ""
    // Issue #1062 评论 #7187981523：本次文档正文是否已和一份完整的三元组
    // 同时安装。开章前先置 false，只有开章成功并写入 version 后才与
    // markEditorDocumentLoaded 同一时刻置 true。
    property bool chapterVersionInstalled: false
    // Issue #1059 评论 7160801242 第 4 项：正文保存不再同步阻塞 GUI。
    //
    // saveEditorSnapshotVersioned 只把不可变快照交给 Rust 单一后台队列并立刻
    // 返回 requestId；所有回执带 `文档身份 + 保存会话 + 快照 revision/sha256`，
    // 只有仍匹配当前文档时才应用。每次真正载入/清空正文都会开启新的保存会话，
    // 旧会话回执只能被丢弃，不能改写新会话的 base 或 buffer。
    property double chapterSaveSession: 0
    property var pendingChapterSaves: ({})
    property var pendingChapterSaveIds: []
    // 切章请求只发后端；这里只保留请求回调与目标的展示身份，用于前端渲染。
    // 是否保存、排哪个目标、丢弃哪份旧结果都由 Rust EditorBackend 裁决。
    property var pendingChapterSwitchCallbacks: ({})
    property double chapterSwitchRequestSerial: 0
    // Issue #1062 1.3：保存回执续接。requestId -> 回调；终态回执到达后由
    // consumeChapterSaveReceipt 取走并只调用一次，pending 不回调。
    property var chapterSaveContinuations: ({})
    // 切章 / 同步 / 关窗等边界的等待上限；超时只通知等待方失败，
    // 回执仍继续轮询并应用，避免旧 base 被永久丢掉。
    readonly property int chapterSaveReceiptTimeoutMs: 3000
    // 最近一次交给章节 actor 的草稿正文缓存：编辑器销毁后只能读这份值。
    property string cachedDraftText: ""
    property double cachedDraftRevision: 0
    property string cachedDraftSha256: ""
    property bool cachedDraftAvailable: false
    property bool chapterSaveConflictNotified: false
    // Issue #1062 评论 #7187981523：保存 guard 活跃时同步前的 durable 落盘
    // 不再假装成功。等 guard 解除后重新走完整保存路径，期间只保留一个
    // continuation，避免调用方永久挂起。
    property var pendingSyncFlushContinuation: null
    // 手写证明链起点：章节加载时的完整正文。只在本次加载后的第一条编辑事务上报一次；
    // 后续事件由 Core 用链式 hash 承接，不重复传整章。
    property bool proofBaselineSent: false
    property string proofBaselineText: ""
    // 本次文档加载时的编辑器 revision（编辑器坐标，不是章节持久化 revision）；
    // 草稿证明水位只用编辑器坐标比较（Issue #1062 评论 7192111899 第 1 项）。
    property int chapterEditorBaseRevision: 0


    // Issue #1052：保存边界唯一允许的正文来源。
    //
    // 只调用 targetEditorItem.get_save_snapshot() 一次：Rust 在同一次读取内
    // 给出同一 Core 已提交版本的正文、revision 和内容摘要（并已按 Core 权威
    // 摘要校验镜像正文，不一致时从 kernel 重建）。QML 不再分两次 get_plain_text
    // 拼快照，也不根据长度变化猜测正文是否缺失。
    //
    // 校验项：文档身份 = 编辑器实际载入章节；revision 与
    // authoritativeRevision 指向同一 Core 版本且不早于最近一笔编辑事务；
    // contentSha256 为 Core `content-v1:` 摘要。任何一项不成立即 ok=false，
    // 调用方必须拒绝保存并记录具体原因。
    // 返回 { ok, text, revision, contentSha256, suspiciousEmpty, reason }。
    function readCommittedEditorSnapshot(reason) {
        var snapshot = {
            "ok": false,
            "text": "",
            "revision": -1,
            "contentSha256": "",
            "wordCount": -1,
            "suspiciousEmpty": false,
            "reason": String(reason || "")
        };
        if (!targetEditorItem) return snapshot;
        if (loadedEditorDocumentIdentity() !== editorDocumentIdentity()) {
            logWriterWarning("editor_snapshot_identity_mismatch",
                "reason=" + snapshot.reason
                + ", loaded=" + loadedEditorDocumentIdentity()
                + ", expected=" + editorDocumentIdentity());
            return snapshot;
        }
        if (!targetEditorItem.get_save_snapshot) {
            logWriterWarning("editor_snapshot_unavailable",
                "reason=" + snapshot.reason + ", missing=get_save_snapshot");
            return snapshot;
        }
        var raw = null;
        try {
            raw = targetEditorItem.get_save_snapshot();
        } catch (e) {
            logWriterWarning("editor_snapshot_read_failed",
                "reason=" + snapshot.reason + ", error=" + e);
            return snapshot;
        }
        var payload = null;
        try {
            payload = JSON.parse(String(raw === undefined || raw === null ? "" : raw));
        } catch (e) {
            logWriterWarning("editor_snapshot_parse_failed",
                "reason=" + snapshot.reason
                + ", rawLength=" + String(raw === undefined || raw === null ? "" : raw).length);
            return snapshot;
        }
        if (!payload || typeof payload.content !== "string"
                || typeof payload.textRevision !== "number"
                || typeof payload.authoritativeRevision !== "number"
                || typeof payload.contentSha256 !== "string") {
            logWriterWarning("editor_snapshot_invalid", "reason=" + snapshot.reason);
            return snapshot;
        }
        var revision = Number(payload.textRevision);
        var authoritativeRevision = Number(payload.authoritativeRevision);
        var contentSha256 = String(payload.contentSha256);
        if (!isFinite(revision) || revision < 0
                || !isFinite(authoritativeRevision) || authoritativeRevision < 0) {
            logWriterWarning("editor_snapshot_invalid",
                "reason=" + snapshot.reason
                + ", revision=" + payload.textRevision
                + ", authoritativeRevision=" + payload.authoritativeRevision);
            return snapshot;
        }
        if (revision !== authoritativeRevision) {
            logWriterWarning("editor_snapshot_revision_mismatch",
                "reason=" + snapshot.reason
                + ", revision=" + revision
                + ", authoritativeRevision=" + authoritativeRevision);
            return snapshot;
        }
        if (!/^content-v1:[0-9a-f]{64}$/.test(contentSha256)) {
            logWriterWarning("editor_snapshot_hash_invalid",
                "reason=" + snapshot.reason + ", revision=" + revision);
            return snapshot;
        }
        if (committedEditorRevision >= 0 && revision < committedEditorRevision) {
            logWriterWarning("editor_snapshot_stale",
                "reason=" + snapshot.reason
                + ", snapshotRevision=" + revision
                + ", committedRevision=" + committedEditorRevision);
            return snapshot;
        }
        var text = payload.content;
        snapshot.text = text;
        snapshot.revision = revision;
        snapshot.contentSha256 = contentSha256;
        var wordCount = Number(payload.wordCount);
        if (isFinite(wordCount) && wordCount >= 0)
            snapshot.wordCount = Math.floor(wordCount);
        snapshot.ok = true;
        var hadKnownEditorItemContent = lastSavedEditorText.length > 0;
        if (text.length === 0 && hadKnownEditorItemContent && hasRecentExplicitClearCandidate(true)) {
            explicitEmptySavePending = true;
        }
        snapshot.suspiciousEmpty = text.length === 0 && hadKnownEditorItemContent
                && !explicitEmptySavePending;
        return snapshot;
    }

    function handlePlainTextChanged() {
        // Issue #1069：切章/开章屏障期间编辑器已禁用输入。若仍有迟到的
        // text_changed，它属于旧文档且不在本次保存快照里，不能更新统计/自动
        // 保存计时，否则会和新文档正文互相覆盖。
        if (controller.isLoadingChapter) {
            logWriterWarning("text_changed_during_load_barrier",
                "identity=" + editorDocumentIdentity());
            return;
        }
        // 设置保存守卫不能冻住纯显示字数；重载和格式化走自己的已提交正文。
        if (controller.isApplyingFormat) return;
        controller.statsTimer.restart();
        if (controller.settingsSaveGuardActive) return;

        // Issue #978: 每键只更新轻量事实并重启防抖计时器，不读取整章正文。
        // 空正文保护在 saveCurrentChapter / flushActiveEditorBeforeSync 等保存边界执行。
        var editorItemLength = -1;
        if (targetEditorItem) {
            if (targetEditorItem.plain_text_length !== undefined) {
                editorItemLength = Number(targetEditorItem.plain_text_length);
            } else if (targetEditorItem.content_empty !== undefined) {
                editorItemLength = targetEditorItem.content_empty === true ? 0 : 1;
            }
        }
        if (isFinite(editorItemLength) && editorItemLength > 0) {
            controller.explicitEmptySavePending = false;
        }
        if (controller.chapterId && controller.editorBackendRef) {
            if (controller.settingsBackendRef && controller.settingsBackendRef.setting_auto_save_enabled) {
                controller.autoSaveTimer.restart();
            }
        }
    }

    // Issue #1062 评论 #7187981523：guard 解除后重走一次完整 flush。
    // 没有 continuation 时停止轮询；guard 仍活跃则继续等。
    function pollPendingSyncFlush() {
        if (typeof pendingSyncFlushContinuation !== "function") {
            syncFlushGuardTimer.stop();
            return;
        }
        if (saveGuardActive()) return;
        syncFlushGuardTimer.stop();
        var continuation = pendingSyncFlushContinuation;
        pendingSyncFlushContinuation = null;
        flushActiveEditorBeforeSync(continuation);
    }

    // Issue #1059：把不可变保存快照交给 Rust 后台有序提交队列，立刻返回。
    //
    // 不再同步调用 backend.save_chapter_versioned，也不读取 Core 回执：
    // 返回对象只表示“已入队”，committedChapter* 绝不在入队时改写。结果由
    // pollChapterSaveResults 通过回执应用。Issue #1062 1.3：证明事实由后端随
    // 编辑事实持久化，快照元数据不再携带证明事件批次。
    function saveEditorSnapshotVersioned(plainText, allowEmptyOverwrite, reason, snapshotRevision, snapshotSha) {
        if (!editorBackendRef || !editorBackendRef.enqueue_chapter_save_versioned) {
            return {"success": false, "queued": false, "errorCode": "SAVE_QUEUE_UNAVAILABLE"};
        }
        // 不可变快照元数据（正文 / base 正文单独传，避免整章 JSON 转义）。
        var meta = {
            "sessionId": Number(chapterSaveSession),
            "projectId": String(projectId),
            "volumeId": String(volumeId),
            "chapterId": String(chapterId),
            "allowEmptyOverwrite": allowEmptyOverwrite === true,
            "expectedGeneration": committedChapterGeneration,
            "expectedRevision": Number(committedChapterRevision),
            "expectedContentSha256": committedChapterSha256,
            "snapshotRevision": Number(snapshotRevision),
            "snapshotSha256": String(snapshotSha)
        };
        var requestId = Number(editorBackendRef.enqueue_chapter_save_versioned(
            JSON.stringify(meta), plainText, lastSavedEditorText));
        if (!isFinite(requestId) || requestId <= 0) {
            logWriterWarning("editor_save_queue_rejected",
                "reason=" + reason + ", requestId=" + requestId
                + ", identity=" + editorDocumentIdentity());
            return {"success": false, "queued": false, "errorCode": "SAVE_QUEUE_REJECTED"};
        }
        pendingChapterSaveIds.push(requestId);
        pendingChapterSaves[requestId] = {
            "projectId": String(projectId),
            "volumeId": String(volumeId),
            "chapterId": String(chapterId),
            "session": Number(chapterSaveSession),
            "snapshotRevision": Number(snapshotRevision),
            "snapshotSha256": String(snapshotSha),
            "text": plainText,
            "reason": String(reason || ""),
            "enqueuedAtMs": Date.now(),
            "timedOutNotified": false,
            "allowEmptyOverwrite": allowEmptyOverwrite === true,
            "baseGeneration": committedChapterGeneration,
            "baseRevision": committedChapterRevision,
            "baseSha256": committedChapterSha256
        };
        syncEditorSessionToBackend();
        chapterSavePollTimer.running = true;
        logWriterInfo("editor_save_enqueued",
            "requestId=" + requestId + ", reason=" + reason
            + ", revision=" + Number(snapshotRevision)
            + ", baseRevision=" + committedChapterRevision
            + ", identity=" + editorDocumentIdentity()
            + ", session=" + chapterSaveSession);
        // changedEntities 仍表示“本次保存最终会影响的实体”，真实回执另行返回。
        return {"success": true, "queued": true, "pending": true,
                "requestId": requestId, "changedEntities": ["ChapterContent"]};
    }

    // 回执必须同时匹配“原请求”和“当前文档 + 当前保存会话”。切章、重载、
    // 格式化、清空以及新的打开会话都会让旧回执失效；旧结果只能丢弃。
    // Issue #1062 1.3：整数回执字段用显式存在性 + 整数检查，0 是合法值，
    // 不能再用 `|| -1` 把 0 当缺失。
    function chapterSaveResultMatchesDocument(expected, result) {
        if (!expected || !result) return false;
        if (String(result.projectId || "") !== String(expected.projectId)
                || String(result.volumeId || "") !== String(expected.volumeId)
                || String(result.chapterId || "") !== String(expected.chapterId)) {
            return false;
        }
        if (typeof result.sessionId !== "number"
                || !Number.isInteger(result.sessionId)
                || result.sessionId < 0
                || result.sessionId !== Number(expected.session)) {
            return false;
        }
        if (typeof result.snapshotRevision !== "number"
                || !Number.isInteger(result.snapshotRevision)
                || result.snapshotRevision < 0
                || result.snapshotRevision !== Number(expected.snapshotRevision)) {
            return false;
        }
        if (String(result.snapshotSha256 || "") !== String(expected.snapshotSha256)) return false;
        // 当前 controller 文档身份与保存会话必须仍是同一个，且编辑器实际载入
        // 的章节没有被外层切换窗口改掉（Issue #1052 的身份校验继续生效）。
        if (Number(chapterSaveSession) !== Number(expected.session)) return false;
        if (String(expected.projectId) !== String(projectId)
                || String(expected.volumeId) !== String(volumeId)
                || String(expected.chapterId) !== String(chapterId)) {
            return false;
        }
        if (loadedEditorDocumentIdentity() !== editorDocumentIdentity()) return false;
        return true;
    }

    function takePendingChapterSave(requestId) {
        var index = pendingChapterSaveIds.indexOf(requestId);
        if (index >= 0) pendingChapterSaveIds.splice(index, 1);
        delete pendingChapterSaves[requestId];
        syncEditorSessionToBackend();
    }

    function appendChapterSaveContinuation(requestId, callback) {
        if (typeof callback !== "function") return;
        const key = String(requestId);
        const previous = chapterSaveContinuations[key];
        chapterSaveContinuations[key] = typeof previous === "function"
            ? function(result) { previous(result); callback(result); }
            : callback;
    }

    // Issue #1062 1.3：保存回执的唯一收口。终态时先取走 continuation 再调用，
    // pending 不回调；重复调用或迟到回执不会二次触发。
    function consumeChapterSaveReceipt(requestId, result) {
        if (!result) return false;
        if (String(result.status || "") === "pending") return false;
        var key = String(requestId);
        var callback = chapterSaveContinuations[key];
        if (typeof callback !== "function") {
            delete chapterSaveContinuations[key];
            return false;
        }
        delete chapterSaveContinuations[key];
        callback(result);
        return true;
    }

    // 会话被重建 / 清空时，等待中的调用方必须收到失败回执而不能永久挂起。
    // 延迟到下一事件循环，避免在打开章节的调用栈里重入保存。
    function abandonChapterSaveContinuations(reason) {
        var keys = [];
        for (var key in chapterSaveContinuations) keys.push(String(key));
        for (var i = 0; i < keys.length; i += 1) {
            var requestKey = keys[i];
            var callback = chapterSaveContinuations[requestKey];
            delete chapterSaveContinuations[requestKey];
            if (typeof callback !== "function") continue;
            logWriterWarning("editor_save_continuation_abandoned",
                "requestId=" + requestKey + ", reason=" + reason);
            var abandonedResult = {
                "status": "error",
                "success": false,
                "terminal": true,
                "timedOut": false,
                "errorCode": "SAVE_SUPERSEDED",
                "requestId": Number(requestKey)
            };
            var invoke = (function(cb, value) {
                return function() { cb(value); };
            })(callback, abandonedResult);
            Qt.callLater(invoke);
        }
    }

    // 应用一条终态回执。只有文档/会话/快照全部匹配才推进 base 与
    // lastSavedEditorText；冲突与失败都不覆盖 buffer。
    function applyChapterSaveResult(requestId, expected, result) {
        var status = String(result.status || "error");
        if (status === "ok") {
            if (!host.chapterSaveResultMatchesDocument(expected, result)) {
                logWriterWarning("editor_save_receipt_dropped",
                    "requestId=" + requestId + ", reason=stale_document"
                    + ", expected=" + (expected
                        ? expected.projectId + "|" + expected.volumeId + "|" + expected.chapterId
                          + "|" + expected.session : "none")
                    + ", current=" + editorDocumentIdentity() + "|" + chapterSaveSession);
                return false;
            }
            var version = result.data ? result.data.version : null;
            if (version) {
                var nextGeneration = String(version.objectGeneration || "");
                var nextRevision = Number(version.revision || 0);
                // 同一 generation 只允许单调前进；generation 变化（迁移/重建）
                // 则以回执为准。
                if (nextGeneration !== committedChapterGeneration
                        || nextRevision >= committedChapterRevision) {
                    applyCommittedChapterVersion(version);
                }
            }
            chapterSaveConflictNotified = false;
            if (expected.snapshotRevision >= lastSavedEditorRevision) {
                finishEditorSave(expected.text, expected.snapshotRevision,
                    expected.reason, expected.snapshotSha256);
            }
            logWriterInfo("editor_save_committed_async",
                "requestId=" + requestId + ", reason=" + expected.reason
                + ", chained=" + (result.chained === true)
                + ", revision=" + committedChapterRevision
                + ", contentSha256=" + committedChapterSha256
                + ", len=" + expected.text.length
                + ", identity=" + editorDocumentIdentity()
                + ", session=" + chapterSaveSession);
            return true;
        }
        if (status === "pending") return false;
        var errorCode = String(result.errorCode || result.messageKey || "SAVE_ERROR");
        if (!host.chapterSaveResultMatchesDocument(expected, result)) {
            logWriterWarning("editor_save_result_dropped",
                "requestId=" + requestId + ", status=" + status
                + ", errorCode=" + errorCode + ", reason=stale_document");
            return false;
        }
        // CHAPTER_VERSION_CONFLICT：Core 不发布正文，本次快照正文已作为
        // app-meta/chapter-commits/conflicts/<tx>/incoming.md 持久化；这里
        // 保留编辑 buffer、不推进 base，只提示用户。
        if (errorCode === "CHAPTER_VERSION_CONFLICT") {
            logWriterWarning("editor_save_conflict_async",
                "requestId=" + requestId + ", reason=" + expected.reason
                + ", expectedRevision=" + committedChapterRevision
                + ", expectedSha256=" + committedChapterSha256
                + ", conflictPersisted=" + (result.conflictPersisted === true)
                + ", conflictDraftPath=" + String(result.conflictDraftPath || "")
                + ", identity=" + editorDocumentIdentity());
            if (!chapterSaveConflictNotified) {
                chapterSaveConflictNotified = true;
                controller.chapterSaveConflict(qsTr("磁盘上的章节已被更新，当前编辑未覆盖新版本。"));
            }
        } else if (errorCode === "EMPTY_OVERWRITE_BLOCKED") {
            logWriterWarning("empty_save_blocked", "blocked by core: " + errorCode);
            controller.emptySaveBlocked(qsTr("检测到异常空内容覆盖，已阻止保存。"));
        } else {
            logWriterWarning("editor_save_failed_async",
                "requestId=" + requestId + ", errorCode=" + errorCode
                + ", rawError=" + String(result.rawError || ""));
        }
        return false;
    }

    // 按入队顺序消费已完成的回执；未完成返回 pending 继续等下一轮。
    // Issue #1062 1.3：终态回执应用后交给 consumeChapterSaveReceipt 唤醒等待方。
    function pollChapterSaveResults() {
        if (!editorBackendRef || !editorBackendRef.poll_chapter_save_result) {
            chapterSavePollTimer.stop();
            host.abandonChapterSaveContinuations("save_poll_unavailable");
            return 0;
        }
        var applied = 0;
        var now = Date.now();
        var ids = pendingChapterSaveIds.slice(0);
        for (var i = 0; i < ids.length; i += 1) {
            var requestId = Number(ids[i]);
            var expected = pendingChapterSaves[requestId];
            if (!expected) {
                host.takePendingChapterSave(requestId);
                host.consumeChapterSaveReceipt(requestId, {
                    "status": "error", "success": false, "terminal": true,
                    "timedOut": false, "errorCode": "SAVE_STATE_LOST",
                    "requestId": requestId
                });
                continue;
            }
            var result = JSON.parse(editorBackendRef.poll_chapter_save_result(
                requestId, projectId, volumeId, chapterId, chapterSaveSession));
            if (!result) continue;
            var status = String(result.status || "");
            if (status === "pending" || result.timedOut === true) {
                // 轮询本身不阻塞；超时只通知等待方失败，回执仍继续应用，
                // 后续请求的 base 仍由 Rust 队列推进。
                if (!expected.timedOutNotified
                        && typeof chapterSaveContinuations[String(requestId)] === "function"
                        && now - Number(expected.enqueuedAtMs || now)
                            >= chapterSaveReceiptTimeoutMs) {
                    expected.timedOutNotified = true;
                    logWriterWarning("editor_save_receipt_timeout",
                        "requestId=" + requestId + ", reason=" + expected.reason
                        + ", identity=" + editorDocumentIdentity());
                    host.consumeChapterSaveReceipt(requestId, {
                        "status": "error", "success": false, "terminal": true,
                        "timedOut": true, "errorCode": "SAVE_RECEIPT_TIMEOUT",
                        "requestId": requestId
                    });
                }
                continue;
            }
            if (status === "superseded") {
                // Issue #1062 1.1：同一会话更新的快照接替了本请求，正文与
                // 证明由接替者的回执落盘。把等待方续接到接替者；接替者已
                // 被消费时用显式失败让调用方重试，不能假装成功。
                var supersededBy = Number(result.supersededBy || 0);
                var supersededKey = String(requestId);
                var supersededCallback = chapterSaveContinuations[supersededKey];
                delete chapterSaveContinuations[supersededKey];
                host.takePendingChapterSave(requestId);
                applied += 1;
                logWriterInfo("editor_save_superseded",
                    "requestId=" + requestId + ", by=" + supersededBy
                    + ", reason=" + expected.reason);
                if (typeof supersededCallback === "function") {
                    if (supersededBy > 0 && pendingChapterSaves[supersededBy]) {
                        host.appendChapterSaveContinuation(supersededBy, supersededCallback);
                    } else {
                        var supersededResult = {
                            "status": "error", "success": false, "terminal": true,
                            "timedOut": false, "errorCode": "SAVE_SUPERSEDED",
                            "requestId": requestId, "supersededBy": supersededBy
                        };
                        var invokeSuperseded = (function(cb, value) {
                            return function() { cb(value); };
                        })(supersededCallback, supersededResult);
                        Qt.callLater(invokeSuperseded);
                    }
                }
                continue;
            }
            host.takePendingChapterSave(requestId);
            applied += 1;
            host.applyChapterSaveResult(requestId, expected, result);
            host.consumeChapterSaveReceipt(requestId, result);
        }
        if (pendingChapterSaveIds.length === 0) chapterSavePollTimer.stop();
        return applied;
    }

    // Issue #1059：同步/外部写入后的按章版本协调。只有同一章节、本地没有
    // 未保存编辑且远端版本确实前进时才重载；dirty 时保留 buffer，交给用户
    // 或下一次保存按版本冲突处理。
    function reconcileChapterVersion(receipt) {
        if (!receipt || !receipt.chapterId) return false;
        if (receipt.projectId !== projectId
                || receipt.volumeId !== volumeId
                || receipt.chapterId !== chapterId) {
            return false;
        }
        if (!receipt.contentChanged && !receipt.deleted) return false;
        if (receipt.deleted) {
            var deletedRead = readEditorPlainText();
            var deletedText = deletedRead ? String(deletedRead.text || "") : "";
            if (deletedText !== lastSavedEditorText) {
                logWriterWarning("chapter_deleted_while_dirty",
                    "chapter=" + chapterId + ", kept_buffer=true");
                chapterSaveConflict(qsTr("当前章节已被删除，未保存的编辑已保留。"));
                return false;
            }
            host.clearActiveChapter();
            return true;
        }
        if (receipt.after && committedChapterVersionMatches(receipt.after)) {
            return false;
        }
        if (isLoadingChapter || saveGuardActive()) return false;
        var read = readEditorPlainText();
        var currentText = read ? String(read.text || "") : "";
        if (currentText !== lastSavedEditorText) {
            logWriterWarning("chapter_external_change_deferred",
                "reason=dirty_buffer, chapter=" + chapterId
                + ", committedSha256=" + committedChapterSha256
                + ", incomingSha256=" + (receipt.after ? receipt.after.contentSha256 : ""));
            return false;
        }
        return host.loadChapterContentWithIds(projectId, volumeId, chapterId) !== null;
    }

    // 没有逐章 receipt 的旧同步结果：先探版本，只有 clean 且版本前进才重载。
    function reconcileActiveChapterVersion() {
        if (!editorBackendRef || !projectId || !volumeId || !chapterId) return false;
        if (isLoadingChapter || saveGuardActive()) return false;
        var read = readEditorPlainText();
        var currentText = read ? String(read.text || "") : "";
        if (currentText !== lastSavedEditorText) return false;
        var result = JSON.parse(editorBackendRef.read_chapter_version(projectId, volumeId, chapterId));
        if (!result || !result.success || !result.data || !result.data.version) return false;
        if (committedChapterVersionMatches(result.data.version)) return false;
        return host.loadChapterContentWithIds(projectId, volumeId, chapterId) !== null;
    }

    // Unified save entry — always writes the validated Core snapshot content.
    //
    // Issue #1052：保存正文必须来自同一时点的完整 Core 快照：
    // 1. 快照的文档身份必须等于编辑器实际载入的章节；
    // 2. 正文、revision、内容摘要来自同一次 get_save_snapshot，且 revision
    //    不早于最近一笔编辑事务；
    // 3. 不再根据正文长度变化猜测"丢字"——保存是否合法只由快照本身证明。
    //
    // Issue #1059：普通保存只入队，不阻塞 GUI。
    // Issue #1062 1.3：requestChapterSave 读快照、入队并登记 continuation，
    // 立即返回 requestId（0 表示未入队）；结果由轮询回执经
    // consumeChapterSaveReceipt 唤醒。durable 语义通过 onDone(ok, result)
    // 异步续接，GUI 线程不再同步等待。
    function requestChapterSave(reason, callback) {
        if (!editorBackendRef || !chapterId || !projectId || !volumeId) return 0;
        if (saveGuardActive()) {
            pendingAutoSaveAfterGuard = true;
            return 0;
        }

        var snapshot = host.readCommittedEditorSnapshot(reason);
        if (!snapshot.ok) {
            logWriterWarning("save_current_chapter_snapshot_rejected",
                "reason=" + snapshot.reason
                + ", identity=" + editorDocumentIdentity());
            return 0;
        }
        if (snapshot.suspiciousEmpty) {
            blockUnsafeEmptySave("save_current_chapter", {
                "editorItemLength": snapshot.text.length
            });
            return 0;
        }
        return host.enqueueChapterSaveSnapshot(snapshot, reason, callback);
    }

    // 快照入队 + continuation 登记的唯一实现。保存前先用 force=true 把
    // 最新正文写进可恢复草稿（保存 / 切章 / 同步 / 关窗边界）。
    function enqueueChapterSaveSnapshot(snapshot, reason, callback) {
        if (!snapshot || snapshot.ok !== true) return 0;
        var plainText = snapshot.text;
        var allowEmptyOverwrite = plainText.length === 0 && explicitEmptySavePending;
        if (reason === "chapter_switch" || reason === "save_current_chapter"
                || reason === "flush_before_sync") {
            // 同一快照可能已落盘，只是 GUI 尚未消费回执。切章、显式保存
            // 和关窗/同步前的保存屏障都等这一笔，避免用旧 base 重复提交。
            const id = pendingChapterSaveIds[pendingChapterSaveIds.length - 1];
            const pending = pendingChapterSaves[id];
            if (pending && !pending.timedOutNotified
                    && (pending.reason === "autosave_queue" || pending.reason === "save_current_chapter"
                        || pending.reason === "flush_before_sync")
                    && pending.session === chapterSaveSession
                    && pending.projectId === projectId && pending.volumeId === volumeId
                    && pending.chapterId === chapterId
                    && pending.baseGeneration === committedChapterGeneration
                    && pending.baseRevision === committedChapterRevision
                    && pending.baseSha256 === committedChapterSha256
                    && pending.snapshotRevision === snapshot.revision
                    && pending.snapshotSha256 === snapshot.contentSha256
                    && pending.allowEmptyOverwrite === allowEmptyOverwrite) {
                host.appendChapterSaveContinuation(id, callback);
                return id;
            }
        }
        updateActiveChapterDraft(snapshot, true);
        // 不能仅凭全文相等跳过：输入后还原会留下待提交编辑事实，正文相同
        // 仍需让 Core 建仅事件 journal 并确认事件 durable。
        var enqueued = host.saveEditorSnapshotVersioned(plainText, allowEmptyOverwrite,
            reason, snapshot.revision, snapshot.contentSha256);
        if (!enqueued || enqueued.queued !== true) return 0;
        var requestId = Number(enqueued.requestId);
        host.appendChapterSaveContinuation(requestId, callback);
        return requestId;
    }

    // 显式保存入口：onDone(ok, result) 一定会被调用一次；立即失败时延后到
    // 下一事件循环，避免在调用栈里重入保存。
    function saveCurrentChapter(onDone) {
        var finished = typeof onDone === "function" ? onDone : null;
        var completed = false;
        var complete = function(ok, result) {
            if (completed) return;
            completed = true;
            if (finished) finished(ok, result);
        };
        var requestId = host.requestChapterSave("save_current_chapter", function(result) {
            complete(String(result && result.status ? result.status : "") === "ok", result);
        });
        if (requestId <= 0) {
            Qt.callLater(function() { complete(false, null); });
        }
        return requestId;
    }

    // 自动保存路径：只投递快照并立刻返回，结果由轮询回执应用。
    function queueCurrentChapterSave() {
        return host.requestChapterSave("autosave_queue");
    }

    // 切章只发意图给 Rust EditorBackend：后端裁决是否先保存、保留最新目标、
    // 丢弃过期结果；QML 只做 IME 提交边界、记录渲染回调并设置加载屏障。
    // 返回：已交给后端时返回 {queued:true, requestId}；直接拒绝返回 null。
    function loadChapterContentWithIds(pId, vId, cId, onLoaded) {
        var notify = typeof onLoaded === "function" ? onLoaded : null;
        if (!cId || !pId || !vId || !editorBackendRef) return null;
        if (!targetEditorItem) return null;
        if (!editorBackendRef.begin_chapter_switch) {
            logWriterWarning("chapter_switch_backend_unavailable",
                "identity=" + pId + "|" + vId + "|" + cId);
            if (notify) notify(null);
            return null;
        }
        // IME 提交属于输入边界；提交后再把最新会话事实同步给后端裁决。
        commitActiveImeComposition("chapter_switch");
        syncEditorSessionToBackend();
        chapterSwitchRequestSerial += 1;
        if (chapterSwitchRequestSerial > 2147483000) chapterSwitchRequestSerial = 1;
        var requestId = chapterSwitchRequestSerial;
        var key = String(requestId);
        pendingChapterSwitchCallbacks[key] = {
            "onLoaded": notify,
            "projectId": pId,
            "volumeId": vId,
            "chapterId": cId
        };
        var status = Number(editorBackendRef.begin_chapter_switch(requestId, pId, vId, cId));
        if (!isFinite(status) || status <= 0) {
            delete pendingChapterSwitchCallbacks[key];
            if (notify) notify(null);
            return null;
        }
        if (status === 1) {
            // 后端上下文不可用等同步失败会在 begin 调用内直接回投并删掉回调。
            if (!pendingChapterSwitchCallbacks[key]) return null;
            beginChapterLoadBarrier("chapter_switch_open");
            return {"queued": true, "requestId": requestId, "opening": true};
        }
        if (status === 2) {
            var saveRequestId = host.requestChapterSave("chapter_switch", function(result) {
                var ok = String(result && result.status ? result.status : "") === "ok";
                if (!ok) {
                    logWriterWarning("chapter_switch_save_blocked",
                        "from=" + editorDocumentIdentity()
                        + ", status=" + String(result && result.status ? result.status : "")
                        + ", errorCode=" + String(result
                            && (result.errorCode || result.messageKey) || ""));
                    if (editorBackendRef) {
                        editorBackendRef.save_status = qsTr("当前章节尚未成功保存，已阻止切换");
                    }
                }
                if (editorBackendRef && editorBackendRef.complete_chapter_switch_save)
                    editorBackendRef.complete_chapter_switch_save(ok);
            });
            if (saveRequestId <= 0) {
                logWriterWarning("chapter_switch_save_blocked",
                    "from=" + editorDocumentIdentity()
                    + ", to=" + pId + "|" + vId + "|" + cId
                    + ", saveQueueRejected=true");
                if (editorBackendRef) {
                    editorBackendRef.save_status = qsTr("当前章节尚未成功保存，已阻止切换");
                }
                if (editorBackendRef && editorBackendRef.complete_chapter_switch_save)
                    editorBackendRef.complete_chapter_switch_save(false);
                if (pendingChapterSwitchCallbacks[key]) {
                    delete pendingChapterSwitchCallbacks[key];
                    if (notify) notify(null);
                }
                return null;
            } else {
                beginChapterLoadBarrier("chapter_switch_wait_save");
            }
            return {"queued": true, "requestId": requestId,
                    "waitingSave": saveRequestId > 0};
        }
        // status === 3：后端已将最新目标排在在途切章之后，不需要重复保存。
        if (!isLoadingChapter) beginChapterLoadBarrier("chapter_switch_queued");
        return {"queued": true, "requestId": requestId, "queuedBehind": true};
    }

    function finishChapterOpenFailure(pId, vId, cId, reason, previousVersion, previousInstalled) {
        restoreChapterSubmittedVersion(previousVersion, previousInstalled);
        isLoadingChapter = false;
        chapterLoadFailed(pId, vId, cId, String(reason || "open_failed"));
        return null;
    }

    function receiveChapterSwitchReady(requestId, rawResultJson) {
        var key = String(requestId);
        var entry = pendingChapterSwitchCallbacks[key];
        if (!entry) {
            logWriterWarning("chapter_switch_ready_unknown",
                "requestId=" + requestId);
            return;
        }
        delete pendingChapterSwitchCallbacks[key];
        var previousVersion = {
            "objectGeneration": committedChapterGeneration,
            "revision": committedChapterRevision,
            "contentSha256": committedChapterSha256
        };
        var previousInstalled = chapterVersionInstalled;
        var loaded = host.applyOpenChapterResult(rawResultJson,
            entry.projectId, entry.volumeId, entry.chapterId,
            previousVersion, previousInstalled);
        if (typeof entry.onLoaded === "function") entry.onLoaded(loaded);
    }

    function receiveChapterSwitchFailed(requestId, reason) {
        var key = String(requestId);
        var entry = pendingChapterSwitchCallbacks[key];
        if (!entry) return;
        delete pendingChapterSwitchCallbacks[key];
        var reasonText = String(reason || "");
        if (reasonText !== "superseded") {
            isLoadingChapter = false;
            logWriterWarning("chapter_switch_failed",
                "requestId=" + requestId + ", reason=" + reasonText
                + ", target=" + entry.projectId + "|" + entry.volumeId + "|" + entry.chapterId);
        }
        if (typeof entry.onLoaded === "function") entry.onLoaded(null);
    }

    // 把后端切章队列回投的 Core DTO 应用到编辑器；渲染由 GUI 线程负责。
    function applyOpenChapterResult(rawOpenResult, pId, vId, cId, previousVersion, previousInstalled) {
        // 同步测试桩也会在 begin_chapter_switch 调用栈内直接回投 ready，
        // 统一在这里保持屏障，避免 load_document_text 的通知被当成用户编辑。
        beginChapterLoadBarrier("apply_open_chapter");
        var result = null;
        try {
            result = JSON.parse(rawOpenResult);
        } catch (e) {
            logWriterWarning("chapter_open_parse_failed",
                "projectId=" + pId + ", volumeId=" + vId + ", chapterId=" + cId
                + ", error=" + String(e) + ", raw=" + String(rawOpenResult).substring(0, 300));
            return host.finishChapterOpenFailure(pId, vId, cId, "open_parse_failed",
                previousVersion, previousInstalled);
        }

        if (!result || !result.success) {
            logWriterWarning("chapter_open_failed",
                "projectId=" + pId + ", volumeId=" + vId + ", chapterId=" + cId
                + ", errorCode=" + String(result && result.errorCode || "")
                + ", messageKey=" + String(result && result.messageKey || "")
                + ", rawError=" + String(result && result.rawError || ""));
            return host.finishChapterOpenFailure(pId, vId, cId,
                result && (result.rawError || result.errorCode) || "open_failed",
                previousVersion, previousInstalled);
        }

        var loadedData = result.data || {};
        // Issue #1062 评论 #7187981523：版本必须在 load_document_text /
        // reload_plain_text 之前校验。缺字段时先失败，不能留下"新正文 + 空 base"。
        if (!isCompleteChapterVersion(loadedData.version)) {
            logWriterWarning("chapter_open_version_missing",
                "projectId=" + pId + ", volumeId=" + vId + ", chapterId=" + cId
                + ", version=" + JSON.stringify(loadedData.version || null));
            return host.finishChapterOpenFailure(pId, vId, cId, "version_missing", previousVersion, previousInstalled);
        }

        // 打开文档绝不隐式改写正文：直接使用 Core 返回的纯文本。
        var content = result.data ? String(result.data.content || "") : "";

        // Document identity is the complete project/volume/chapter tuple. A
        // different chapter can have the same canonical text (including empty).
        var isReload = (pId === controller.projectId
                && vId === controller.volumeId
                && cId === controller.chapterId);
        if (isReload) {
            targetEditorItem.reload_plain_text(content);
        } else {
            targetEditorItem.load_document_text(content);
            targetEditorItem.clear_undo_stack();
        }
        // Issue #1052：正文载入后立刻把"编辑器实际载入的章节身份 + Core
        // revision"绑定成同一份已提交快照；外层 WritingWorkspace 稍后才更新
        // controller 的章节 ID，这段窗口内绝不允许旧快照落盘。
        // 身份取 Core 返回的权威 data.projectId/volumeId/chapterId（与
        // WritingWorkspace 提交给 controller 的值同源），避免请求参数与
        // authoritative 身份不一致导致所有保存被误判为过期快照。
        // Issue #1062 评论 #7187981523：先安装版本，再置 installed，最后与
        // markEditorDocumentLoaded 同一时刻完成，二者不可分开。
        if (!applyCommittedChapterVersion(loadedData.version)) {
            return host.finishChapterOpenFailure(pId, vId, cId, "version_missing", previousVersion, previousInstalled);
        }
        chapterVersionInstalled = true;
        var loadedProjectId = String(loadedData.projectId || pId);
        var loadedVolumeId = String(loadedData.volumeId || vId);
        var loadedChapterId = String(loadedData.chapterId || cId);
        if (!markEditorDocumentLoaded(loadedProjectId, loadedVolumeId, loadedChapterId)) {
            chapterVersionInstalled = false;
            return host.finishChapterOpenFailure(pId, vId, cId, "version_not_installed", previousVersion, previousInstalled);
        }
        // 即使同一章节文本相同，新页面 / 新 EditorKernel 也是新的 Core
        // 标注会话；必须领取进程级唯一 ID，不能沿用旧页面的数字 epoch。
        host.beginAnnotationDocumentSession();

        previousEditorText = content;
        lastSavedEditorText = content;
        proofBaselineText = content;
        proofBaselineSent = false;
        chapterEditorBaseRevision = 0;
        explicitEmptySavePending = false;
        lastPotentialExplicitClearAtMs = 0;
        host.releaseCorrectionSession(controller.projectId, controller.chapterId);
        host.invalidateCorrectionResults();
        // invalidateCorrectionResults 会重启 120ms 的标注刷新；切章期间它会在
        // 稳定计时器之前先发一次旧/重复请求，这里统一留给切章稳定后的刷新入口。
        annotationRefreshTimer.stop();
        host.syncCorrectionTracking(Number(targetEditorItem.text_revision),
            loadedProjectId, loadedChapterId);
        // load_document_text/reload_plain_text 在加载屏障内发出通知，不会启动统计表。
        // 开章 DTO 已带同次算好的字数，不再把整章正文传回 Rust 重算。
        var loadedWordCount = Number(loadedData.wordCount);
        if (isFinite(loadedWordCount) && loadedWordCount >= 0) {
            if (Number(editorBackendRef.word_count) !== loadedWordCount)
                editorBackendRef.word_count = Math.floor(loadedWordCount);
        } else {
            editorBackendRef.calculate_word_count(content);
        }
        isLoadingChapter = false;
        // Issue #1064：标注/纠错整章快照与实体名延后到切章稳定后统一刷新，
        // 连续点章只在最后一章停稳后执行一次，避免每切一章都复制整章正文。
        chapterPostLoadRefreshTimer.restart();

        // 成功信号由外层 WritingWorkspace 在章节身份、选中状态和视口都提交后发出。
        // 这里只负责载入正文，避免搜索定位回调在身份尚未更新时重入 openChapter。

        // Return full result so caller updates chapter state from authoritative source
        return result;
    }

    // Issue #754 评论 5815901258: 清空当前章节编辑器状态。
    // 用 isLoadingChapter 包住清理，避免清空正文被当成用户编辑触发保存。
    // 同步删除当前章节/分卷/作品后调用，使编辑器退回"请选择或新建章节"。
    function clearActiveChapter() {
        // Issue #1069：清空前的 IME composition 必须先提交，否则会被当成
        // 新文档输入或留在旧文档的草稿里。
        commitActiveImeComposition("clear_active_chapter");
        // Issue #1062 1.3：清空身份前把最新正文 force 写进可恢复草稿。
        var unloadSnapshot = host.readCommittedEditorSnapshot("clear_active_chapter");
        if (unloadSnapshot.ok) {
            updateActiveChapterDraft(unloadSnapshot, true);
        } else {
            logWriterWarning("chapter_draft_clear_skipped",
                "reason=" + unloadSnapshot.reason
                + ", identity=" + editorDocumentIdentity());
        }
        beginChapterLoadBarrier("clear_active_chapter");
        try {
            pendingChapterSwitchCallbacks = ({});
            chapterPostLoadRefreshTimer.stop();
            annotationRefreshTimer.stop();
            host.releaseCorrectionSession(projectId, chapterId);
            if (targetEditorItem) {
                targetEditorItem.load_document_text("");
                host.beginAnnotationDocumentSession();
                targetEditorItem.clear_undo_stack();
            }
            host.projectId = "";
            host.volumeId = "";
            host.chapterId = "";
            host.chapterTitle = "";
            previousEditorText = "";
            lastSavedEditorText = "";
            committedChapterGeneration = "";
            committedChapterRevision = 0;
            committedChapterSha256 = "";
            chapterVersionInstalled = false;
            explicitEmptySavePending = false;
            lastPotentialExplicitClearAtMs = 0;
            // Issue #1059：清空文档即开启新的保存会话；未完成回执不再应用到
            // 空文档，旧请求的写盘仍由 Rust 队列完成。
            // Issue #1069：递增前先通知 Rust 放弃旧会话的结果订阅，只释放
            // 正文副本，不取消已经开始的 Core 写盘。
            var clearedSession = Number(chapterSaveSession);
            if (editorBackendRef && editorBackendRef.abandon_chapter_save_session) {
                editorBackendRef.abandon_chapter_save_session(clearedSession);
            }
            chapterSaveSession += 1;
            chapterSaveConflictNotified = false;
            pendingChapterSaves = ({});
            pendingChapterSaveIds = [];
            pendingChapterSwitchCallbacks = ({});
            host.abandonChapterSaveContinuations("clear_active_chapter");
            cachedDraftText = "";
            cachedDraftRevision = 0;
            cachedDraftSha256 = "";
            cachedDraftAvailable = false;
            chapterSavePollTimer.stop();
            statsTimer.stop();
            clearEditorDocumentIdentity();
            host.correctionEntityNames = [];
            host.invalidateCorrectionResults();
            host.syncCorrectionTracking(targetEditorItem ? Number(targetEditorItem.text_revision) : -1, "", "");
        } finally {
            isLoadingChapter = false;
        }
    }

    // Issue #1069：格式化必须以已提交事务版本为基线。
    // 1) 先让当前版本的在途保存完成并应用回执；失败则不覆盖正文、不换会话。
    // 2) 成功后才重新读取最新快照（等待期间的新输入以回调时快照为准）并格式化。
    // 3) 格式化重建文档后再以新 revision 提交保存。
    function formatText() {
        if (!targetEditorItem) return;
        if (formatTextInFlight || isApplyingFormat) return;
        if (!editorBackendRef || !editorBackendRef.format_plain_text) return;
        // Issue #1069：格式化前的保存快照必须包含正在进行的 IME composition。
        commitActiveImeComposition("format_text");
        // Issue #1052：格式化读入的正文同样必须与已提交事务版本配对。
        var snapshot = host.readCommittedEditorSnapshot("format_text_read");
        if (!snapshot.ok) return;
        if (snapshot.suspiciousEmpty) {
            blockUnsafeEmptySave("format_text_read", {
                "editorItemLength": snapshot.text.length
            });
            return;
        }
        if (!snapshot.text) return;

        formatTextInFlight = true;
        syncEditorSessionToBackend();
        autoSaveTimer.stop();
        var requestId = host.requestChapterSave("format_text_flush", function(result) {
            // Issue #1069：续接回执可能是被后续快照接替后的最终回执（superseded
            // 链会把等待方挂到最后一个请求上），因此这里看到的是已应用的基线。
            formatTextInFlight = false;
            syncEditorSessionToBackend();
            if (String(result && result.status ? result.status : "") !== "ok") {
                // 保存失败：保留原编辑器正文和旧会话，不开始格式化覆盖。
                logWriterWarning("format_text_save_blocked",
                    "status=" + String(result && result.status ? result.status : "")
                    + ", errorCode=" + String(result
                        && (result.errorCode || result.messageKey) || "")
                    + ", identity=" + editorDocumentIdentity());
                if (editorBackendRef) {
                    editorBackendRef.save_status = qsTr("格式化前保存失败，未改动正文");
                }
                return;
            }
            // 等待期间可能继续输入：重新读回调时最新快照，避免用过期文本覆盖。
            var latest = host.readCommittedEditorSnapshot("format_text_after_save");
            if (!latest.ok) return;
            if (latest.suspiciousEmpty) {
                blockUnsafeEmptySave("format_text_after_save", {
                    "editorItemLength": latest.text.length
                });
                return;
            }
            var raw = latest.text;
            if (!raw) return;
            // 正文格式化规则归 Core：这里只触发后端业务操作、刷新编辑器快照并保存。
            var plain = editorBackendRef.format_plain_text(raw);
            // Identical output leaves the editor session and undo history intact.
            if (plain === raw) return;
            isApplyingFormat = true;
            syncEditorSessionToBackend();
            try {
                targetEditorItem.reload_plain_text(plain);
                host.beginAnnotationDocumentSession();
                targetEditorItem.clear_undo_stack();
                // reload 建立新 EditorKernel，revision 从新文档起点重新开始；重新
                // 绑定文档身份与已提交基线，避免旧 revision 被当成过期快照。
                markEditorDocumentLoaded(projectId, volumeId, chapterId);
                editorBackendRef.calculate_word_count(plain);
            } finally {
                isApplyingFormat = false;
                syncEditorSessionToBackend();
            }
            // 格式化重建了正文与 revision：旧结果失效并重新标脏，先恢复缓存显示，
            // 实际扫描等下一个周期或手动请求。
            host.invalidateCorrectionResults(true);
            host.syncCorrectionTracking(Number(targetEditorItem.text_revision));
            host.requestCorrectionSnapshot();
            host.saveCurrentChapter();
        });
        if (requestId <= 0) {
            formatTextInFlight = false;
            syncEditorSessionToBackend();
            logWriterWarning("format_text_flush_rejected",
                "identity=" + editorDocumentIdentity());
        }
    }
}
