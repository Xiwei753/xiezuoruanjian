// =============================================================================
// EditorCorrectionController.qml — 编辑器标注与校对逻辑控制器
// =============================================================================
//
// 层级：Linux_qt UI 层（EditorController.qml 的内部拆分组件）
// 职责：正文标注/引用关系高亮、校对快照与异步回执、编辑位置映射、词典与忽略规则。
// 约束：不渲染界面；共享状态由 EditorController 通过属性别名公开，宿主经 host 注入。
//       外部调用仍走 EditorController.qml 保留的公开方法。
// =============================================================================

import QtQuick

QtObject {
    id: correction

    // 宿主 EditorController：跨子系统调用与共享状态全部经此转发。
    property var host: null
    // 原文件函数体中的 controller.xxx 仍指向宿主，保持拆分前语义。
    property var controller: host

    // 宿主共享状态（只读代理）
    property var targetEditorItem: host ? host.targetEditorItem : null
    property var editorBackendRef: host ? host.editorBackendRef : null
    property var annotationBackendRef: host ? host.annotationBackendRef : null
    property string projectId: host ? host.projectId : ""
    property string chapterId: host ? host.chapterId : ""
    property bool isLoadingChapter: host ? host.isLoadingChapter : false
    property bool isApplyingFormat: host ? host.isApplyingFormat : false
    property bool applicationForeground: host ? host.applicationForeground : false
    property var editorViewportRef: host ? host.editorViewportRef : null
    property var referenceNeighbors: host ? host.referenceNeighbors : []
    property var annotationRefreshTimer: host ? host.annotationRefreshTimer : null
    property var correctionPeriodicTimer: host ? host.correctionPeriodicTimer : null

    // 宿主函数转发
    function applyTextDecorations() { if (host) host.applyTextDecorations() }
    function saveGuardActive() { return host ? host.saveGuardActive() : false }
    function editorDocumentIdentity() { return host ? host.editorDocumentIdentity() : "" }
    function loadedEditorDocumentIdentity() { return host ? host.loadedEditorDocumentIdentity() : "" }
    function getEditorPlainText() { return host ? host.getEditorPlainText() : "" }
    function logWriterInfo(event, message) { if (host) host.logWriterInfo(event, message) }
    function logWriterWarning(event, message) { if (host) host.logWriterWarning(event, message) }

    // 宿主信号转发（信号本身仍由 EditorController.qml 声明给外部连接）
    function annotationTargetActivated(target) { if (host) host.annotationTargetActivated(target) }
    function annotationLinkChoicesRequested(choices) { if (host) host.annotationLinkChoicesRequested(choices) }
    function annotationLinkActivationFailed(message) { if (host) host.annotationLinkActivationFailed(message) }
    function referenceSelectionChanged(references) { if (host) host.referenceSelectionChanged(references) }

    // Issue #943：proofreading results are revision-scoped annotations only.
    // The editor item remains the sole owner of editable text and transactions.
    property var correctionSuggestions: []
    property var proofreadingDecorations: []
    property var annotationDecorations: []
    property var referenceDecorations: []
    property var referenceSelectionRefs: []
    property var annotationNavigationSnapshot: null
    property double annotationBaselineRevision: -1
    property string annotationError: ""
    property string annotationTrackedProjectId: ""
    property string annotationTrackedChapterId: ""
    property double annotationTrackedRevision: -1
    property string correctionError: ""
    property string correctionStatus: ""
    property string correctionDictionaryError: ""
    property var correctionDictionaryResources: []
    property var correctionEntityNames: []
    property bool correctionCheckPending: false
    // 当前章节是否仍有待检查区间。编辑事务只标脏，词典/规则变化重新标脏；
    // 只有一次真实扫描明确报告没有未检查段时才清零。
    property bool correctionDirty: false
    // 是否已经收到当前文档的有效快照。冷启动已全部有效时不得为一次空检查
    // 初始化模型。
    property bool correctionSnapshotKnown: false
    // 最近一次快照覆盖的区间数，仅用于面板进度展示。
    property int correctionCheckedRangeCount: 0
    // 最近一次真实扫描（restore-only 显示恢复不算）的完成时间。
    property double correctionLastCheckAtMs: 0
    property int correctionRequestSerial: 0
    property int pendingCorrectionRequestId: 0
    property double pendingCorrectionRevision: -1
    property string pendingCorrectionProjectId: ""
    property string pendingCorrectionChapterId: ""
    property string pendingCorrectionText: ""
    property bool pendingCorrectionSilent: false
    readonly property bool correctionScanRunning: correctionInFlightScanId > 0
    // Issue #1064：手动检查与 60s 周期检查共用 #1062 的单飞执行队列。
    // 扫描进行中只记录补跑标记，绝不并行提交第二笔模型任务。
    property int correctionInFlightScanId: 0
    property bool correctionPeriodicScanQueued: false
    property bool correctionManualScanQueued: false
    property double correctionTrackedRevision: -1
    property string correctionTrackedProjectId: ""
    property string correctionTrackedChapterId: ""
    // Identifies one opened editor document inside Core's per-chapter cache.
    // It is a backend identity only; request IDs above remain UI-only.
    property int correctionDocumentEpoch: 1
    // Epoch attached to every in-flight request, so a delayed response from a
    // previous document cannot overwrite the current chapter's annotations.
    property var correctionRequests: ({})
    property double correctionIgnoreRevision: 0
    // Issue #1032 复审：标注映射也进入 Rust 后台固定队列，QML 只投递轻量
    // 编辑事实并接收按章节 + revision 返回的异步结果。这里只保存展示侧的
    // 请求标识；切章 / 重置时丢弃旧页面回调，但不会删除已提交的后台事实。
    property int annotationRequestSerial: 0
    property double annotationDocumentSessionId: 0
    property var annotationApplyRequests: ({})
    property var annotationRefreshRequests: ({})
    property int correctionApplyRequestSerial: 0
    property var correctionApplyRequests: ({})
    // 同一正文 revision 已下发的装饰 JSON。标注与校对回调可能连续要求
    // 刷新同一份装饰，重复全量重建 native 几何只会拖慢光标反馈。
    property string lastAppliedDecorationJson: ""
    property double lastAppliedDecorationRevision: -1


    // Issue #1032 复审：每次加载 / 重建正文 EditorKernel 都从 Rust 全局
    // 生成器领取新的 documentSessionId。不能复用 QML 页面内的数字 epoch，
    // 因为 Loader 销毁重建后计数会从头开始。
    function beginAnnotationDocumentSession() {
        var next = 0
        if (annotationBackendRef && annotationBackendRef.begin_annotation_document_session)
            next = Number(annotationBackendRef.begin_annotation_document_session())
        annotationDocumentSessionId = next
        host.clearAnnotationDisplayRequests()
        return next
    }

    // Issue #1032 复审：onEditor_change_applied 只投递不可变事实。标注更新
    // 进入 Rust 单线程业务队列，按项目 + 章节 + base/new revision 顺序消费；
    // 纠错 patch 继续进入现有 correction FIFO。这里不再用 Qt.callLater 代替
    // 业务队列，也不在 GUI 线程执行任何 annotation Core 调用。
    function submitAnnotationEditFact(fact) {
        if (!fact || !fact.projectId || !fact.chapterId) return;
        if (annotationBackendRef && annotationBackendRef.queue_annotation_edits
                && annotationDocumentSessionId > 0) {
            annotationRequestSerial += 1;
            if (annotationRequestSerial > 2147483000) annotationRequestSerial = 1;
            var requestId = annotationRequestSerial;
            annotationApplyRequests[requestId] = {
                sessionId: Number(annotationDocumentSessionId),
                projectId: String(fact.projectId),
                chapterId: String(fact.chapterId),
                baseRevision: Number(fact.baseRevision),
                revision: Number(fact.newRevision),
                epoch: correctionDocumentEpoch
            };
            annotationBackendRef.queue_annotation_edits(
                requestId,
                Number(annotationDocumentSessionId),
                String(fact.projectId),
                String(fact.chapterId),
                Number(fact.baseRevision),
                Number(fact.newRevision),
                String(fact.cause || "Typing"),
                String(fact.editRangesJson || "[]"));
        }
        // 纠错 apply 已是后台 FIFO；这里只负责投递 patch 事实。
        if (fact.projectId === controller.projectId
                && fact.chapterId === controller.chapterId) {
            host.reconcileCorrectionEdit(
                fact.baseRevision, fact.newRevision, fact.editRangesJson);
        }
    }

    function clearAnnotationDisplayRequests() {
        annotationApplyRequests = ({});
        annotationRefreshRequests = ({});
    }

    function cancelPendingCorrectionRequest() {
        correctionInFlightScanId = 0;
        correctionPeriodicScanQueued = false;
        correctionManualScanQueued = false;
        correctionRequestSerial += 1;
        if (correctionRequestSerial > 2147483000) correctionRequestSerial = 1;
        pendingCorrectionRequestId = correctionRequestSerial;
        correctionCheckPending = false;
    }

    function registerCorrectionRequest(requestId) {
        correctionRequests[requestId] = {
            documentEpoch: correctionDocumentEpoch,
            ignoreRevision: correctionIgnoreRevision
        };
    }

    function takeCorrectionResponse(requestId) {
        var request = correctionRequests[requestId];
        delete correctionRequests[requestId];
        var scanFinished = requestId === correctionInFlightScanId;
        if (scanFinished) correctionInFlightScanId = 0;
        if (!request || request.documentEpoch !== correctionDocumentEpoch) {
            if (scanFinished) host.runQueuedCorrectionScan();
            return null;
        }

        var isPending = requestId === pendingCorrectionRequestId;
        if (isPending || scanFinished) correctionCheckPending = false;
        // 忽略设置更改不改变正文 revision。旧回执不能重新展示已经忽略的建议，
        // 或把过期错误盖到当前状态；只补读缓存，不为此启动模型。
        if (request.ignoreRevision !== correctionIgnoreRevision) {
            if (scanFinished) host.runQueuedCorrectionScan();
            if ((isPending || scanFinished) && !correctionCheckPending)
                host.requestCorrectionSnapshot();
            return null;
        }
        return { isPending: isPending, scanFinished: scanFinished };
    }

    function updateCorrectionSuggestions(suggestions) {
        correctionSuggestions = suggestions;
        proofreadingDecorations = [];
        for (var i = 0; i < suggestions.length; i += 1) {
            var suggestion = suggestions[i];
            proofreadingDecorations.push({
                startByte: suggestion.startByte,
                endByte: suggestion.endByte,
                severity: suggestion.severity,
                textRevision: suggestion.textRevision
            });
        }
        applyTextDecorations();
    }

    // Issue #1032 复审：标注快照也由后台 API 生成。请求带当前章节、正文
    // revision 和文档 epoch；返回后只有仍匹配当前文档的最新请求才更新显示。
    function refreshChapterAnnotations(knownText) {
        if (isLoadingChapter) return;
        if (!annotationBackendRef || !targetEditorItem || !projectId || !chapterId) {
            annotationDecorations = []
            referenceDecorations = []
            annotationNavigationSnapshot = null
            annotationBaselineRevision = -1
            annotationTrackedProjectId = ""
            annotationTrackedChapterId = ""
            annotationTrackedRevision = -1
            applyTextDecorations()
            host.updateReferenceSelection()
            return
        }
        if (annotationDocumentSessionId <= 0)
            host.beginAnnotationDocumentSession()
        var revision = Number(targetEditorItem.text_revision)
        var text = typeof knownText === "string" ? knownText : getEditorPlainText()
        annotationRequestSerial += 1
        if (annotationRequestSerial > 2147483000) annotationRequestSerial = 1
        var requestId = annotationRequestSerial
        annotationRefreshRequests = ({})
        annotationRefreshRequests[requestId] = {
            sessionId: Number(annotationDocumentSessionId),
            projectId: String(projectId),
            chapterId: String(chapterId),
            revision: revision,
            epoch: correctionDocumentEpoch
        }
        annotationBackendRef.request_chapter_annotations(
            requestId, Number(annotationDocumentSessionId),
            String(projectId), String(chapterId), revision, text)
    }

    function receiveAnnotationSnapshot(requestId, documentSessionId,
                                       projectId, chapterId,
                                       textRevision, snapshotJson) {
        var expected = annotationRefreshRequests[requestId]
        delete annotationRefreshRequests[requestId]
        if (!expected) return
        if (Number(expected.sessionId) !== Number(documentSessionId)
                || Number(annotationDocumentSessionId) !== Number(documentSessionId))
            return
        if (expected.projectId !== projectId || expected.chapterId !== chapterId
                || Number(expected.revision) !== Number(textRevision)
                || expected.epoch !== correctionDocumentEpoch
                || projectId !== controller.projectId
                || chapterId !== controller.chapterId)
            return
        var snapshot = null
        try { snapshot = JSON.parse(String(snapshotJson || "{}")) } catch (e) {}
        if (!snapshot) {
            annotationError = qsTr("正文标记响应无法读取")
            return
        }
        var revision = Number(snapshot.textRevision)
        if (revision !== Number(textRevision)
                || revision !== Number(targetEditorItem.text_revision)) {
            annotationRefreshTimer.restart()
            return
        }
        var spans = []
        var anchors = snapshot.anchors || []
        var bindings = snapshot.bindings || []
        for (var a = 0; a < anchors.length; ++a) {
            var anchor = anchors[a]
            for (var b = 0; b < bindings.length; ++b) {
                var binding = bindings[b]
                if (binding && binding.target && binding.target.kind === "textAnchor"
                        && String(binding.target.objectId) === String(anchor.anchorId)
                        && !binding.deletedAtMs) {
                    spans.push({ startByte: anchor.startByte, endByte: anchor.endByte,
                        severity: "highlight", textRevision: revision })
                    break
                }
            }
        }
        var links = snapshot.links || []
        for (var l = 0; l < links.length; ++l) {
            var source = links[l] ? links[l].source : null
            if (!source || source.kind !== "textAnchor") continue
            for (var ai = 0; ai < anchors.length; ++ai) {
                if (String(anchors[ai].anchorId) !== String(source.objectId)) continue
                spans.push({ startByte: anchors[ai].startByte, endByte: anchors[ai].endByte,
                    severity: "manualLink", textRevision: revision })
                break
            }
        }
        var autoMatches = snapshot.autoMatches || []
        for (var m = 0; m < autoMatches.length; ++m) {
            spans.push({ startByte: autoMatches[m].startByte, endByte: autoMatches[m].endByte,
                severity: "autoName", textRevision: revision })
        }
        annotationDecorations = spans
        annotationNavigationSnapshot = snapshot
        annotationBaselineRevision = revision
        annotationTrackedProjectId = projectId
        annotationTrackedChapterId = chapterId
        annotationTrackedRevision = revision
        annotationError = ""
        host.rebuildReferenceDecorations()
        applyTextDecorations()
        host.updateReferenceSelection()
    }

    // 选中正文范围时，把该范围覆盖的正文锚点/自动登记名称当作被选对象；
    // 这对上层只暴露引用列表，不把链接逻辑写进编辑器事务。
    function updateReferenceSelection() {
        var refs = []
        var snapshot = annotationNavigationSnapshot
        if (snapshot && targetEditorItem && targetEditorItem.has_selection === true
                && String(snapshot.projectId) === String(projectId)
                && String(snapshot.chapterId) === String(chapterId)
                && Number(snapshot.textRevision) === Number(targetEditorItem.text_revision)) {
            var start = Number(targetEditorItem.selection_start_byte)
            var end = Number(targetEditorItem.selection_end_byte)
            if (isFinite(start) && isFinite(end) && end > start) {
                var seen = ({})
                var pushRef = function(ref) {
                    if (!ref || !ref.kind || !ref.objectId) return
                    var key = JSON.stringify(ref)
                    if (seen[key]) return
                    seen[key] = true
                    refs.push(ref)
                }
                var anchors = snapshot.anchors || []
                for (var a = 0; a < anchors.length; ++a) {
                    var anchor = anchors[a]
                    if (!anchor || anchor.deletedAtMs) continue
                    if (Number(anchor.endByte) <= start || Number(anchor.startByte) >= end) continue
                    pushRef({ kind: "textAnchor", projectId: projectId,
                        objectId: String(anchor.anchorId) })
                }
                var matches = snapshot.autoMatches || []
                for (var m = 0; m < matches.length; ++m) {
                    var match = matches[m]
                    if (!match || Number(match.endByte) <= start || Number(match.startByte) >= end)
                        continue
                    var candidates = match.candidates || []
                    for (var c = 0; c < candidates.length; ++c) {
                        var raw = candidates[c]
                        var target = raw && raw.objectRef !== undefined ? raw.objectRef : raw
                        if (target && target.kind === "namedEntry")
                            pushRef({ kind: "namedEntry", projectId: projectId,
                                objectId: String(target.objectId) })
                    }
                }
            }
        }
        var next = JSON.stringify(refs)
        if (next === JSON.stringify(referenceSelectionRefs)) return
        referenceSelectionRefs = refs
        referenceSelectionChanged(refs)
    }

    // 引用关系查询返回的对象若在当前章节快照里，追加高亮但不改动链接事实。
    function rebuildReferenceDecorations() {
        var spans = []
        var snapshot = annotationNavigationSnapshot
        var neighbors = referenceNeighbors || []
        if (snapshot && targetEditorItem
                && String(snapshot.projectId) === String(projectId)
                && String(snapshot.chapterId) === String(chapterId)
                && Number(snapshot.textRevision) === Number(targetEditorItem.text_revision)) {
            var revision = Number(snapshot.textRevision)
            var anchorIds = ({})
            var entryIds = ({})
            for (var i = 0; i < neighbors.length; ++i) {
                var row = neighbors[i]
                var ref = row && row.reference ? row.reference : row
                if (!ref || !ref.kind) continue
                if (String(ref.projectId || projectId) !== String(projectId)) continue
                if (ref.kind === "textAnchor")
                    anchorIds[String(ref.objectId)] = true
                else if (ref.kind === "namedEntry")
                    entryIds[String(ref.objectId)] = true
            }
            var anchors = snapshot.anchors || []
            for (var a = 0; a < anchors.length; ++a) {
                var anchor = anchors[a]
                if (!anchor || anchor.deletedAtMs
                        || !anchorIds[String(anchor.anchorId)]) continue
                spans.push({ startByte: anchor.startByte, endByte: anchor.endByte,
                    severity: "highlight", textRevision: revision })
            }
            var matches = snapshot.autoMatches || []
            for (var m = 0; m < matches.length; ++m) {
                var match = matches[m]
                var candidates = match ? (match.candidates || []) : []
                var hit = false
                for (var c = 0; c < candidates.length; ++c) {
                    var raw = candidates[c]
                    var target = raw && raw.objectRef !== undefined ? raw.objectRef : raw
                    if (target && target.kind === "namedEntry"
                            && entryIds[String(target.objectId)]) {
                        hit = true
                        break
                    }
                }
                if (hit)
                    spans.push({ startByte: match.startByte, endByte: match.endByte,
                        severity: "highlight", textRevision: revision })
            }
            // 标签/手动链接已经高亮同一段时只保留一份，避免叠加深色。
            var existing = ({})
            for (var e = 0; e < annotationDecorations.length; ++e) {
                var span = annotationDecorations[e]
                if (span && span.severity === "highlight") {
                    existing[String(span.startByte) + ":" + String(span.endByte)] = true
                }
            }
            spans = spans.filter(function(span) {
                return !existing[String(span.startByte) + ":" + String(span.endByte)]
            })
        }
        referenceDecorations = spans
    }

    function receiveAnnotationFailure(requestId, documentSessionId,
                                      projectId, chapterId,
                                      textRevision, message) {
        var expected = annotationRefreshRequests[requestId]
        delete annotationRefreshRequests[requestId]
        if (!expected) return
        if (Number(expected.sessionId) !== Number(documentSessionId)
                || Number(annotationDocumentSessionId) !== Number(documentSessionId))
            return
        if (expected.projectId !== projectId
                || expected.chapterId !== chapterId
                || Number(expected.revision) !== Number(textRevision)
                || expected.epoch !== correctionDocumentEpoch
                || projectId !== controller.projectId
                || chapterId !== controller.chapterId)
            return
        annotationError = String(message || qsTr("正文标记暂不可用"))
        if (annotationNavigationSnapshot === null)
            applyTextDecorations()
    }

    function receiveAnnotationEditsApplied(requestId, documentSessionId,
                                          projectId, chapterId,
                                          baseRevision, textRevision,
                                          success, message) {
        var expected = annotationApplyRequests[requestId]
        delete annotationApplyRequests[requestId]
        if (!expected) return
        // 后台事实已经按章节完成；这里只决定是否更新当前页面的展示状态。
        if (Number(expected.sessionId) !== Number(documentSessionId)
                || Number(annotationDocumentSessionId) !== Number(documentSessionId))
            return
        if (expected.projectId !== projectId
                || expected.chapterId !== chapterId
                || Number(expected.baseRevision) !== Number(baseRevision)
                || expected.epoch !== correctionDocumentEpoch
                || projectId !== controller.projectId
                || chapterId !== controller.chapterId)
            return
        if (!success) {
            annotationError = String(message || qsTr("正文标记未能更新"))
            annotationRefreshTimer.restart()
            return
        }
        annotationError = ""
        annotationBaselineRevision = Math.max(
            Number(annotationBaselineRevision), Number(textRevision))
        annotationRefreshTimer.restart()
    }

    function annotationTargetLabel(target, namedEntries, matchedText) {
        if (!target) return qsTr("链接目标")
        var ref = target.objectRef || target
        if (!ref || !ref.kind) return qsTr("链接目标")
        if (ref.kind === "namedEntry") {
            for (var i = 0; i < namedEntries.length; ++i) {
                var entry = namedEntries[i]
                if (entry && !entry.deletedAtMs
                        && String(entry.entryId) === String(ref.objectId))
                    return String(entry.canonicalName || matchedText || ref.objectId)
                        + " · " + String(ref.objectId).slice(0, 8)
            }
            return String(matchedText || qsTr("登记名称"))
                + " · " + String(ref.objectId || "").slice(0, 8)
        }
        var labels = ({ project: qsTr("作品"), volume: qsTr("分卷"), chapter: qsTr("章节"),
            textAnchor: qsTr("正文位置"), starMap: qsTr("星图"),
            starMapNode: qsTr("星图节点"), starMapEmbed: qsTr("星图嵌入"),
            nodeAsset: qsTr("星图节点"), nodeInstance: qsTr("星图节点实例"),
            embedInstance: qsTr("子星图") })
        return (labels[ref.kind] || String(ref.kind)) + " · " + String(ref.objectId || "")
    }

    function resolvedAnnotationLinkChoice(target, namedEntries, matchedText, origin) {
        var choice = {
            target: target,
            label: host.annotationTargetLabel(target, namedEntries, matchedText),
            matchedText: String(matchedText || ""),
            origin: String(origin || "manual"),
            state: "unavailable"
        }
        if (!annotationBackendRef || !annotationBackendRef.resolve_link_json) return choice
        var raw = annotationBackendRef.resolve_link_json(JSON.stringify(target))
        var envelope = null
        try { envelope = JSON.parse(String(raw || "{}")) } catch (e) {}
        if (envelope && envelope.success === true && envelope.data) {
            choice.state = String(envelope.data.state || "unavailable")
            choice.target = envelope.data.target || target
        }
        return choice
    }

    function annotationLinkChoicesAtByte(byteOffset) {
        var snapshot = annotationNavigationSnapshot
        if (!snapshot || !targetEditorItem || String(snapshot.projectId) !== String(projectId)
                || String(snapshot.chapterId) !== String(chapterId)
                || Number(snapshot.textRevision) !== Number(targetEditorItem.text_revision))
            return []
        var offset = Number(byteOffset)
        if (!isFinite(offset) || offset < 0) return []

        var anchorsById = ({})
        var anchors = snapshot.anchors || []
        for (var a = 0; a < anchors.length; ++a) {
            var anchor = anchors[a]
            if (anchor && !anchor.deletedAtMs)
                anchorsById[String(anchor.anchorId)] = anchor
        }

        // A manually created link always wins over an automatic name match at
        // the same text position. Multiple manual links on one anchor remain
        // separate choices.
        var manualTargets = []
        var links = snapshot.links || []
        for (var l = 0; l < links.length; ++l) {
            var link = links[l]
            if (!link || link.deletedAtMs || !link.source || link.source.kind !== "textAnchor") continue
            var linkedAnchor = anchorsById[String(link.source.objectId)]
            if (!linkedAnchor) continue
            var start = Number(linkedAnchor.startByte)
            var end = Number(linkedAnchor.endByte)
            if (offset < start || offset >= end) continue
            manualTargets.push(link.target)
        }

        var targets = []
        var matchedText = ""
        var origin = "manual"
        if (manualTargets.length > 0) {
            targets = manualTargets
        } else {
            origin = "auto"
            var matches = snapshot.autoMatches || []
            for (var m = 0; m < matches.length; ++m) {
                var match = matches[m]
                if (!match || offset < Number(match.startByte) || offset >= Number(match.endByte)) continue
                matchedText = String(match.matchedText || "")
                targets = match.candidates || []
                break
            }
        }

        if (targets.length === 0) return []
        var namedEntries = []
        if (annotationBackendRef && annotationBackendRef.list_named_entries_json) {
            var entriesEnvelope = null
            try { entriesEnvelope = JSON.parse(String(annotationBackendRef.list_named_entries_json(projectId) || "{}")) } catch (e) {}
            if (entriesEnvelope && entriesEnvelope.success === true && entriesEnvelope.data)
                namedEntries = entriesEnvelope.data
        }

        var choices = []
        var seen = ({})
        for (var t = 0; t < targets.length; ++t) {
            var rawTarget = targets[t]
            var target = rawTarget && rawTarget.objectRef !== undefined
                ? rawTarget : { objectRef: rawTarget }
            var key = JSON.stringify(target)
            if (seen[key]) continue
            seen[key] = true
            choices.push(host.resolvedAnnotationLinkChoice(target, namedEntries, matchedText, origin))
        }
        return choices
    }

    function activateAnnotationLinkAtByte(byteOffset) {
        var choices = host.annotationLinkChoicesAtByte(byteOffset)
        if (choices.length === 0) return false
        if (choices.length > 1) {
            annotationLinkChoicesRequested(choices)
            return true
        }
        host.activateAnnotationLinkChoice(choices[0])
        return true
    }

    function activateAnnotationLinkChoice(choice) {
        if (!choice) return false
        var state = String(choice.state || "unavailable")
        if (state === "projectNotDownloaded") {
            annotationLinkActivationFailed(qsTr("目标作品尚未下载"))
            return false
        }
        if (state === "missing") {
            annotationLinkActivationFailed(qsTr("链接目标已删除或不存在"))
            return false
        }
        if (state !== "exists") {
            annotationLinkActivationFailed(qsTr("无法解析链接目标"))
            return false
        }
        var target = choice.target
        var ref = target ? (target.objectRef || target) : null
        if (!ref || !ref.kind) return false
        if (ref.kind === "textAnchor") {
            annotationTargetActivated(target)
            return true
        }
        annotationTargetActivated(target)
        return true
    }

    // Clears the visible marks without changing the document identity. In-flight
    // responses are rejected by dropping their request epochs; the Core cache
    // stays valid so later edits remain incremental.
    function clearCorrectionAnnotations() {
        host.cancelPendingCorrectionRequest();
        host.clearAnnotationDisplayRequests();
        correctionApplyRequests = ({});
        correctionRequests = ({});
        pendingCorrectionRevision = -1;
        pendingCorrectionProjectId = "";
        pendingCorrectionChapterId = "";
        pendingCorrectionText = "";
        pendingCorrectionSilent = false;
        host.updateCorrectionSuggestions([]);
        correctionError = "";
        correctionStatus = "";
    }

    function releaseCorrectionSession(releaseProjectId, releaseChapterId) {
        if (!releaseProjectId || !releaseChapterId) return;
        if (!editorBackendRef || !editorBackendRef.release_correction_session) return;
        editorBackendRef.release_correction_session(releaseProjectId, releaseChapterId);
    }

    // markDirty=true 用于正文/词典/规则/模型已经变化的调用点：旧结果不能
    // 再当作当前文档的已校对状态，等待下一个周期或手动请求重新扫描。
    function invalidateCorrectionResults(markDirty) {
        host.cancelPendingCorrectionRequest();
        host.clearAnnotationDisplayRequests();
        correctionApplyRequests = ({});
        correctionDocumentEpoch += 1;
        if (correctionDocumentEpoch > 2147483000) correctionDocumentEpoch = 1;
        correctionRequests = ({});
        correctionDirty = markDirty === true;
        correctionSnapshotKnown = markDirty === true;
        correctionCheckedRangeCount = 0;
        correctionLastCheckAtMs = 0;
        pendingCorrectionRevision = -1;
        pendingCorrectionProjectId = "";
        pendingCorrectionChapterId = "";
        pendingCorrectionText = "";
        pendingCorrectionSilent = false;
        host.updateCorrectionSuggestions([]);
        // 文档 identity / epoch 已变，旧的标注展示快照不能再挂在新正文上。
        annotationDecorations = [];
        referenceDecorations = [];
        annotationNavigationSnapshot = null;
        annotationBaselineRevision = -1;
        // native 装饰已随新文档清空，同一 JSON/revision 的短路缓存也必须失效。
        lastAppliedDecorationJson = "";
        lastAppliedDecorationRevision = -1;
        applyTextDecorations();
        host.updateReferenceSelection();
        // 新 documentEpoch 必须由后台重新建立 baseline；不能让旧周期的
        // revision 或 pending patch 被当成当前文档已应用。
        if (annotationBackendRef && targetEditorItem && projectId && chapterId)
            annotationRefreshTimer.restart();
        correctionError = "";
        correctionStatus = "";
    }

    function syncCorrectionTracking(revision, trackedProjectId, trackedChapterId) {
        correctionTrackedRevision = Number(revision);
        correctionTrackedProjectId = trackedProjectId === undefined ? projectId : trackedProjectId;
        correctionTrackedChapterId = trackedChapterId === undefined ? chapterId : trackedChapterId;
    }

    function ensureCorrectionTracking(revision) {
        if (correctionTrackedRevision === Number(revision)
                && correctionTrackedProjectId === projectId
                && correctionTrackedChapterId === chapterId) return true;
        host.updateCorrectionSuggestions([]);
        host.syncCorrectionTracking(revision);
        return false;
    }

    // Issue #1064：手动校对入口。复用 #1062 的单飞校对队列，立即提交一次
    // 当前已结算正文的检查；Core 只扫描脏区与尚未检查的段。正在扫描时
    // 不并行提交，只记下补跑请求，本轮终态回执后再跑一次。
    function requestCorrectionChapter() {
        return host.submitCorrectionScan("manual");
    }

    // 周期到点：仅前台活动章节计时；有待检查区间才提交，扫描进行中只置
    // pending 标记，不新开并行扫描。
    function onCorrectionPeriodicTick() {
        if (!applicationForeground || !chapterId) {
            correctionPeriodicTimer.stop();
            return;
        }
        if (correctionInFlightScanId > 0) {
            correctionPeriodicScanQueued = true;
            return;
        }
        // 进度未知（刚开章、恢复快照还没回来）时不能因为 dirty=false 就跳过：
        // 首次周期仍要提交，由 Core 判断是否真的没有待检查区间。
        if (correctionSnapshotKnown && !correctionDirty) return;
        host.submitCorrectionScan("periodic");
    }

    function syncCorrectionPeriodicTimer(restartFirstRound) {
        if (!applicationForeground || !chapterId) {
            correctionPeriodicTimer.stop();
            return;
        }
        if (restartFirstRound === true) correctionPeriodicTimer.restart();
        else if (!correctionPeriodicTimer.running) correctionPeriodicTimer.start();
    }

    function submitCorrectionScan(origin) {
        if (!projectId || !chapterId) {
            if (origin === "manual") correctionError = qsTr("请先打开一个章节。");
            return false;
        }
        if (!editorBackendRef || !targetEditorItem
                || !editorBackendRef.request_correction_pending) {
            if (origin === "manual") correctionError = qsTr("当前版本不支持校对。");
            return false;
        }
        if (!applicationForeground) return false;
        if (isLoadingChapter || isApplyingFormat || saveGuardActive()) return false;
        if (loadedEditorDocumentIdentity() !== editorDocumentIdentity()) return false;

        if (correctionInFlightScanId > 0) {
            if (origin === "manual") {
                correctionManualScanQueued = true;
                correctionStatus = qsTr("当前检查完成后将继续检查待校对区间…");
            } else {
                correctionPeriodicScanQueued = true;
            }
            return false;
        }

        // 冷启动已全部有效（或刚完成扫描且没有新脏区）时，不为一次空检查
        // 初始化模型。
        if (correctionSnapshotKnown && !correctionDirty) {
            if (origin === "manual") correctionStatus = qsTr("本章已全部校对。");
            return false;
        }

        var revision = Number(targetEditorItem.text_revision);
        if (!isFinite(revision) || revision < 0) {
            correctionError = qsTr("无法读取正文版本。");
            return false;
        }
        var snapshotText = getEditorPlainText();
        host.ensureCorrectionTracking(revision);

        correctionRequestSerial += 1;
        if (correctionRequestSerial > 2147483000) correctionRequestSerial = 1;
        var requestId = correctionRequestSerial;
        pendingCorrectionRequestId = requestId;
        host.registerCorrectionRequest(requestId);
        pendingCorrectionRevision = revision;
        pendingCorrectionProjectId = projectId;
        pendingCorrectionChapterId = chapterId;
        pendingCorrectionText = snapshotText;
        pendingCorrectionSilent = false;
        correctionError = "";
        correctionStatus = origin === "manual"
                ? qsTr("正在检查待校对区间…")
                : qsTr("正在后台检查待校对区间…");
        correctionCheckPending = true;
        correctionInFlightScanId = requestId;
        editorBackendRef.request_correction_pending(
            requestId,
            projectId,
            chapterId,
            correctionDocumentEpoch,
            revision,
            snapshotText);
        return true;
    }

    // 扫描终态后消费补跑标记：手动请求立即补跑一次；周期请求只在仍有
    // 脏区时补跑一次，正文移动过快时不追着连续扫。
    function runQueuedCorrectionScan() {
        if (correctionInFlightScanId > 0) return;
        if (!applicationForeground || !chapterId) return;
        if (correctionManualScanQueued) {
            correctionManualScanQueued = false;
            correctionPeriodicScanQueued = false;
            host.submitCorrectionScan("manual");
            return;
        }
        if (!correctionPeriodicScanQueued) return;
        correctionPeriodicScanQueued = false;
        if (correctionDirty) host.submitCorrectionScan("periodic");
    }

    // Issue #954/#1064：从 Core 缓存读取当前章节仍有效的校对结果，不重跑
    // 模型。开章、回前台、同步回流都只走这条 restore-only 路径；编辑事务
    // 连续性丢失时也只恢复显示，扫描交给周期或手动入口。
    function requestCorrectionSnapshot(knownText) {
        if (!editorBackendRef || !targetEditorItem || !projectId || !chapterId) return;
        if (!editorBackendRef.request_correction_snapshot) return;
        if (isLoadingChapter || isApplyingFormat || saveGuardActive()) return;
        // 已有真实扫描在途时，它的整章快照会覆盖显示，不再排一次 restore。
        if (correctionInFlightScanId > 0) return;
        // Issue #1055 复审：编辑事务连续性重建也会走到这里。编辑器实际载入的
        // 文档与 controller 当前身份不一致时，读到的正文可能已属于另一章，
        // 绝不能用旧 ID 投递。
        if (loadedEditorDocumentIdentity() !== editorDocumentIdentity()) {
            logWriterWarning("correction_snapshot_identity_mismatch",
                "loaded=" + loadedEditorDocumentIdentity()
                + ", current=" + editorDocumentIdentity());
            return;
        }

        var snapshotText = typeof knownText === "string" ? knownText : getEditorPlainText();
        var revision = Number(targetEditorItem.text_revision);
        if (!isFinite(revision) || revision < 0) return;
        host.ensureCorrectionTracking(revision);
        // Issue #1055：空白章节没有任何可恢复的波线，不必为它排一次后台
        // 校对任务；Core 的空章快照本来也是空建议。
        if (snapshotText.length === 0) {
            correctionCheckPending = false;
            pendingCorrectionRequestId = 0;
            pendingCorrectionRevision = -1;
            pendingCorrectionProjectId = "";
            pendingCorrectionChapterId = "";
            pendingCorrectionText = "";
            pendingCorrectionSilent = false;
            correctionSnapshotKnown = true;
            correctionDirty = false;
            correctionCheckedRangeCount = 0;
            host.updateCorrectionSuggestions([]);
            return;
        }

        correctionRequestSerial += 1;
        if (correctionRequestSerial > 2147483000) correctionRequestSerial = 1;
        pendingCorrectionRequestId = correctionRequestSerial;
        host.registerCorrectionRequest(pendingCorrectionRequestId);
        pendingCorrectionRevision = revision;
        pendingCorrectionProjectId = projectId;
        pendingCorrectionChapterId = chapterId;
        pendingCorrectionText = snapshotText;
        pendingCorrectionSilent = true;
        // 快照请求本身也要标记在途，避免连续性丢失时连续按键反复触发整章读取。
        correctionCheckPending = true;
        editorBackendRef.request_correction_snapshot(
            pendingCorrectionRequestId,
            projectId,
            chapterId,
            correctionDocumentEpoch,
            revision,
            snapshotText);
    }

    // Map the requested UTF-8 byte boundaries with one forward walk. QML text
    // positions are UTF-16 units; char offsets count Unicode scalar values.
    function correctionPositionsForBytes(text, byteOffsets) {
        var endpoints = [];
        for (var index = 0; index < byteOffsets.length; index += 1) {
            var requestedByte = Number(byteOffsets[index]);
            if (!isFinite(requestedByte) || Math.floor(requestedByte) !== requestedByte || requestedByte < 0) {
                throw new Error("invalid proofreading byte range");
            }
            endpoints.push({ byte: requestedByte, index: index });
        }
        endpoints.sort(function(a, b) { return a.byte - b.byte || a.index - b.index; });
        var positions = new Array(byteOffsets.length);
        var textIndex = 0;
        var byteOffset = 0;
        var utf16Offset = 0;
        var charOffset = 0;
        for (var endpointIndex = 0; endpointIndex < endpoints.length; endpointIndex += 1) {
            var endpoint = endpoints[endpointIndex];
            while (byteOffset < endpoint.byte) {
                if (textIndex >= text.length) throw new Error("proofreading byte range exceeds text");
                var first = text.charCodeAt(textIndex);
                var codePoint = first;
                var units = 1;
                if (first >= 0xD800 && first <= 0xDBFF) {
                    if (textIndex + 1 >= text.length) throw new Error("text contains invalid UTF-16 surrogate");
                    var second = text.charCodeAt(textIndex + 1);
                    if (second < 0xDC00 || second > 0xDFFF) throw new Error("text contains invalid UTF-16 surrogate");
                    codePoint = 0x10000 + ((first - 0xD800) << 10) + (second - 0xDC00);
                    units = 2;
                } else if (first >= 0xDC00 && first <= 0xDFFF) {
                    throw new Error("text contains invalid UTF-16 surrogate");
                }
                var utf8Bytes = codePoint <= 0x7F ? 1
                              : codePoint <= 0x7FF ? 2
                              : codePoint <= 0xFFFF ? 3 : 4;
                byteOffset += utf8Bytes;
                utf16Offset += units;
                charOffset += 1;
                textIndex += units;
            }
            if (byteOffset !== endpoint.byte) throw new Error("proofreading position not on UTF-8 boundary");
            positions[endpoint.index] = { utf16: utf16Offset, char: charOffset };
        }
        return positions;
    }

    function annotateCorrectionPositions(text, suggestions) {
        var endpoints = [];
        for (var index = 0; index < suggestions.length; index += 1) {
            var startByte = Number(suggestions[index].startByte);
            var endByte = Number(suggestions[index].endByte);
            if (!isFinite(startByte) || !isFinite(endByte)
                    || Math.floor(startByte) !== startByte
                    || Math.floor(endByte) !== endByte
                    || startByte < 0 || endByte <= startByte) {
                throw new Error("invalid proofreading byte range");
            }
            endpoints.push(startByte, endByte);
        }
        var positions = host.correctionPositionsForBytes(text, endpoints);
        for (var i = 0; i < suggestions.length; i += 1) {
            var item = suggestions[i];
            var start = positions[i * 2].utf16;
            var end = positions[i * 2 + 1].utf16;
            if (text.slice(start, end) !== item.original) {
                throw new Error("proofreading source does not match byte range");
            }
        }
        return suggestions;
    }

    // Map one suggestion span through document-ordered edit ranges. A span
    // survives while every edit stays outside its original bytes; insertions
    // at either boundary move the span without touching its original text.
    function mapCorrectionSuggestionRange(start, end, edits) {
        if (!Number.isInteger(start) || !Number.isInteger(end)
                || start < 0 || end <= start) return null;
        var shift = 0;
        for (var index = 0; index < edits.length; index += 1) {
            var edit = edits[index];
            if (edit[0] < end && start < edit[1]) return null;
            if (edit[1] <= start) {
                shift += (edit[3] - edit[2]) - (edit[1] - edit[0]);
            }
        }
        var mappedStart = start + shift;
        var mappedEnd = end + shift;
        if (!isFinite(mappedStart) || !isFinite(mappedEnd)
                || mappedStart < 0 || mappedEnd <= mappedStart) return null;
        return [mappedStart, mappedEnd];
    }

    // Keep displayed suggestions aligned with the committed editor transaction.
    // Only suggestions whose original bytes were actually edited disappear;
    // Core still owns scanning, cached results and ignore rules.
    function remapVisibleCorrections(base, next, patchRangesJson) {
        if (!correctionSuggestions.length) return;
        var edits;
        try {
            edits = JSON.parse(patchRangesJson);
            if (!Array.isArray(edits)) throw new Error("invalid edit ranges");
            edits.sort(function(a, b) { return a[0] - b[0] || a[2] - b[2]; });
            var previousEnd = 0;
            var totalDelta = 0;
            for (var i = 0; i < edits.length; ++i) {
                var range = edits[i];
                if (!Array.isArray(range) || range.length !== 4
                        || !range.every(function(n) { return Number.isInteger(n) && n >= 0; })
                        || range[0] < previousEnd || range[1] < range[0]
                        || range[2] !== range[0] + totalDelta || range[3] < range[2]) {
                    throw new Error("invalid edit mapping");
                }
                previousEnd = range[1];
                totalDelta += range[3] - range[2] - (range[1] - range[0]);
            }
        } catch (e) {
            host.updateCorrectionSuggestions([]);
            logWriterWarning("correction_display_remap_failed", "base=" + base + ", revision=" + next);
            return;
        }
        var candidates = [];
        var byteOffsets = [];
        for (var index = 0; index < correctionSuggestions.length; ++index) {
            var item = correctionSuggestions[index];
            if (!item || item.textRevision !== base) continue;
            var mapped = host.mapCorrectionSuggestionRange(
                Number(item.startByte), Number(item.endByte), edits);
            if (!mapped) continue;
            candidates.push({ item: item, startByte: mapped[0], endByte: mapped[1] });
            byteOffsets.push(mapped[0], mapped[1]);
        }
        var remaining = [];
        if (candidates.length) {
            // 原文片段校验交给 Rust 按字节范围比较，不在 QML 复制整章正文
            // 再换算 UTF-16 位置；只有旧后端没有此方法时才退回全文比对。
            var supportsRangeMatch = !!(targetEditorItem && targetEditorItem.text_range_matches);
            var text = null;
            var positions = null;
            for (var candidateIndex = 0; candidateIndex < candidates.length; candidateIndex += 1) {
                var candidate = candidates[candidateIndex];
                var original = String(candidate.item.original || "");
                var matches = false;
                if (supportsRangeMatch) {
                    try {
                        matches = targetEditorItem.text_range_matches(
                            candidate.startByte, candidate.endByte, original) === true;
                    } catch (e) {
                        matches = false;
                    }
                } else {
                    try {
                        if (text === null) {
                            text = getEditorPlainText();
                            positions = host.correctionPositionsForBytes(text, byteOffsets);
                        }
                        var start = positions[candidateIndex * 2].utf16;
                        var end = positions[candidateIndex * 2 + 1].utf16;
                        matches = text.slice(start, end) === candidate.item.original;
                    } catch (e) {
                        matches = false;
                    }
                }
                if (!matches) continue;
                remaining.push(Object.assign({}, candidate.item, {
                    startByte: candidate.startByte,
                    endByte: candidate.endByte,
                    textRevision: next
                }));
            }
        }
        if (remaining.length !== correctionSuggestions.length) {
            if (!correctionCheckPending) correctionStatus = "";
            logWriterInfo("correction_display_remapped", "revision=" + next
                + ", kept=" + remaining.length + ", dropped=" + (correctionSuggestions.length - remaining.length));
        }
        host.updateCorrectionSuggestions(remaining);
    }

    // Issue #954/#1064：编辑事务只做轻量段落位置映射与脏区标记，不读取/
    // 复制整章正文，也不触发扫描。模型阶段统一由 60s 周期或手动入口提交。
    function reconcileCorrectionEdit(baseRevision, newRevision, patchRangesJson) {
        if (!targetEditorItem || isLoadingChapter || isApplyingFormat) return;
        correctionDirty = true;
        var actualRevision = Number(targetEditorItem.text_revision);
        var base = Number(baseRevision);
        var next = Number(newRevision);

        // Issue #978 新评论: apply_edit_with_visuals 已在发出
        // editor_change_applied 前把 text_revision 推进到 next。
        // Issue #1032：事实改成逐条排队后，处理某条历史 patch 时编辑器可能已经
        // 走到更晚的 revision；只要 base 与已跟踪 revision 连续，就按队列顺序
        // 重放该 patch。actualRevision < next 才表示真的丢失了连续性。
        // Issue #1064：失去连续性时只恢复一次缓存显示，不再借 restore 回调
        // 立即补扫；脏区留给下一个周期或手动检查。
        if (!isFinite(base) || !isFinite(next) || actualRevision < next
                || base !== correctionTrackedRevision
                || correctionTrackedProjectId !== projectId
                || correctionTrackedChapterId !== chapterId
                || !editorBackendRef || !editorBackendRef.apply_correction_edits) {
            if (!correctionCheckPending) {
                host.requestCorrectionSnapshot();
            }
            return;
        }

        host.syncCorrectionTracking(next);
        host.remapVisibleCorrections(base, next, String(patchRangesJson || "[]"));
        // Issue #954/#978: 只把 patch/revision 交给 Core 更新内存段索引，
        // 不复制整章正文。Issue #1032：QML 不再同步等待；Rust 校对队列按
        // 章节 FIFO 执行，完成结果通过 correction_edits_applied 带回。
        correctionApplyRequestSerial += 1;
        if (correctionApplyRequestSerial > 2147483000) correctionApplyRequestSerial = 1;
        var applyRequestId = correctionApplyRequestSerial;
        correctionApplyRequests[applyRequestId] = {
            projectId: projectId,
            chapterId: chapterId,
            revision: next,
            epoch: correctionDocumentEpoch
        };
        editorBackendRef.apply_correction_edits(
            applyRequestId,
            projectId,
            chapterId,
            correctionDocumentEpoch,
            next,
            base,
            String(patchRangesJson || "[]"));
    }

    function receiveCorrectionEditsApplied(requestId, projectId, chapterId,
                                          textRevision, success, errorMessage) {
        var expected = correctionApplyRequests[requestId];
        delete correctionApplyRequests[requestId];
        if (!expected) return;
        if (expected.projectId !== projectId
                || expected.chapterId !== chapterId
                || Number(expected.revision) !== Number(textRevision)
                || expected.epoch !== correctionDocumentEpoch
                || projectId !== controller.projectId
                || chapterId !== controller.chapterId) {
            return;
        }
        if (!success) {
            correctionDirty = true;
            if (!correctionCheckPending) host.requestCorrectionSnapshot();
            return;
        }
        if (Number(textRevision) < correctionTrackedRevision) return;
        // 编辑映射只推进轻量索引并保留脏区；扫描由周期或手动入口提交。
        correctionError = "";
        correctionDirty = true;
    }

    // Issue #954：Core 返回整章合并快照 { textRevision, suggestions, checkedRanges }，
    // 已按当前正文重新定位；QML 直接整体替换结果列表，不再本地合并。
    function receiveCorrectionSuggestions(requestId, textRevision, snapshotJson) {
        var response = host.takeCorrectionResponse(requestId);
        if (!response) return;
        var isPending = response.isPending;
        var scanFinished = response.scanFinished;
        // 同文档、同正文 revision、同忽略版本的 Core 合并快照可以显示；
        // 最新请求 ID 只控制 pending 和状态文字。
        if (!targetEditorItem
                || textRevision !== Number(targetEditorItem.text_revision)
                || projectId !== correctionTrackedProjectId
                || chapterId !== correctionTrackedChapterId) {
            if (scanFinished) {
                // 扫描期间正文又前进：本轮结果不能挂到新正文上，脏区保留，
                // 不追着移动中的正文连续扫，等下一个周期或手动请求。
                correctionDirty = true;
                correctionPeriodicScanQueued = false;
                correctionStatus = qsTr("正文已更新，本轮检查结果已跳过。");
                host.runQueuedCorrectionScan();
            }
            return;
        }
        var currentText = getEditorPlainText();
        try {
            var parsed = JSON.parse(String(snapshotJson));
            if (!parsed || typeof parsed !== "object"
                    || !Array.isArray(parsed.suggestions)
                    || Number(parsed.textRevision) !== textRevision) {
                throw new Error("invalid proofreading result format");
            }
            var suggestions = parsed.suggestions;
            for (var i = 0; i < suggestions.length; i += 1) {
                if (Number(suggestions[i].textRevision) !== textRevision) throw new Error("invalid proofreading text revision");
            }
            suggestions.sort(function(a, b) { return a.startByte - b.startByte; });
            host.annotateCorrectionPositions(currentText, suggestions);
            host.updateCorrectionSuggestions(suggestions);
            host.syncCorrectionTracking(textRevision);
            // Issue #1064：restore-only 只证明缓存结果可显示，不证明当前
            // revision 的待检查区间已经过模型；只有快照明确报告没有未检查段
            // 才把本章视为已校对。窗口中止/过期任务同样会带 true。
            var hasUnchecked = parsed.hasUncheckedSegments === true;
            correctionDirty = hasUnchecked;
            correctionSnapshotKnown = true;
            correctionCheckedRangeCount = Array.isArray(parsed.checkedRanges)
                    ? parsed.checkedRanges.length : 0;
            if (scanFinished) {
                correctionLastCheckAtMs = Date.now();
            }
            if (isPending) {
                correctionStatus = suggestions.length > 0
                        ? qsTr("发现 %1 条建议").arg(suggestions.length)
                        : qsTr("未发现建议。");
            }
        } catch (error) {
            if (isPending) {
                correctionError = String(error);
                correctionStatus = "";
            }
        }
        if (scanFinished) host.runQueuedCorrectionScan();
    }

    function receiveCorrectionFailure(requestId, textRevision, message) {
        var response = host.takeCorrectionResponse(requestId);
        if (!response || (!response.isPending && !response.scanFinished)) return;
        var scanFinished = response.scanFinished;
        var silent = scanFinished ? false : pendingCorrectionSilent;
        if (scanFinished) {
            correctionDirty = true;
            correctionLastCheckAtMs = Date.now();
        }
        if (silent) return;
        if (textRevision !== Number(targetEditorItem ? targetEditorItem.text_revision : -1)) {
            correctionStatus = qsTr("正文已变化，请重新校对。");
            if (scanFinished) host.runQueuedCorrectionScan();
            return;
        }
        correctionStatus = "";
        correctionError = String(message || qsTr("校对失败。"));
        if (scanFinished) host.runQueuedCorrectionScan();
    }

    function suggestionIsCurrent(suggestion) {
        if (!(targetEditorItem
                && Number(suggestion.textRevision) === Number(targetEditorItem.text_revision)
                && Number(suggestion.textRevision) === correctionTrackedRevision
                && projectId === correctionTrackedProjectId
                && chapterId === correctionTrackedChapterId)) return false;
        try {
            var text = getEditorPlainText();
            var range = host.correctionPositionsForBytes(text, [suggestion.startByte, suggestion.endByte]);
            return text.slice(range[0].utf16, range[1].utf16) === suggestion.original;
        } catch (e) {
            return false;
        }
    }

    // The dictionary stores complete, author-confirmed words, never the
    // engine's suspicious span. Prefer the writing selection; otherwise show a
    // short editable context around the suggestion.
    function correctionDictionaryEntryDraft(suggestion) {
        var selected = targetEditorItem && targetEditorItem.selected_text
                ? String(targetEditorItem.selected_text()).trim() : "";
        if (selected.length > 0) return selected;
        if (!suggestion) return "";
        var text = getEditorPlainText();
        try {
            var range = host.correctionPositionsForBytes(text, [suggestion.startByte, suggestion.endByte]);
            var start = range[0].utf16;
            var end = range[1].utf16;
            var before = text.slice(Math.max(0, start - 4), start).replace(/[\r\n\u2028\u2029]/g, " ");
            var after = text.slice(end, Math.min(text.length, end + 4)).replace(/[\r\n\u2028\u2029]/g, " ");
            if (text.slice(start, end) === suggestion.original)
                return (before + suggestion.original + after).trim();
        } catch (e) {}
        return String(suggestion.original || "").trim();
    }

    function jumpToCorrection(suggestion) {
        if (!suggestion || !host.suggestionIsCurrent(suggestion)) return false;
        if (!targetEditorItem || !targetEditorItem.reveal_text_match) return false;
        var revealed = targetEditorItem.reveal_text_match(
            Number(suggestion.startByte),
            Number(suggestion.endByte),
            String(suggestion.original),
            Number(suggestion.textRevision));
        if (!revealed) return false;
        if (editorViewportRef && editorViewportRef.revealCurrentCaret) {
            editorViewportRef.revealCurrentCaret();
        }
        return true;
    }

    function acceptCorrection(suggestion) {
        if (!host.suggestionIsCurrent(suggestion)) {
            correctionStatus = qsTr("建议已过期或原文不匹配，请重新校对。");
            return false;
        }
        var applied = targetEditorItem.replace_text_match(
            suggestion.startByte,
            suggestion.endByte,
            suggestion.original,
            suggestion.replacement,
            suggestion.textRevision);
        if (!applied) {
            correctionStatus = qsTr("建议已过期或原文不匹配，请重新校对。");
            return false;
        }
        correctionStatus = qsTr("已应用建议。");
        host.updateCorrectionSuggestions(correctionSuggestions);
        return true;
    }

    function ignoreCorrection(suggestion, scope) {
        if (!host.suggestionIsCurrent(suggestion)) {
            correctionStatus = qsTr("建议已过期或原文不匹配，请重新校对。");
            return false;
        }
        if (!editorBackendRef || !editorBackendRef.ignore_correction) return false;
        var result = JSON.parse(editorBackendRef.ignore_correction(
            projectId,
            chapterId,
            suggestion.ruleId,
            suggestion.original,
            scope,
            suggestion.textRevision,
            suggestion.startByte,
            suggestion.endByte));
        if (!result || !result.success) {
            correctionError = result && result.rawError ? result.rawError : qsTr("忽略建议失败。");
            return false;
        }
        correctionIgnoreRevision += 1;
        var remaining = [];
        for (var i = 0; i < correctionSuggestions.length; i += 1) {
            var item = correctionSuggestions[i];
            var sameRule = item.ruleId === suggestion.ruleId;
            var remove = sameRule && (scope === "rule"
                || (item.original === suggestion.original && (scope !== "once"
                    || (item.startByte === suggestion.startByte && item.endByte === suggestion.endByte))));
            if (!remove) {
                remaining.push(item);
            }
        }
        host.updateCorrectionSuggestions(remaining);
        if (scope === "rule") {
            // 停用规则会改变 scanner 指纹；沿用脏区标记，等周期或手动请求
            // 重新生成结果，不在忽略回调里直接扫描。
            correctionDirty = true;
            correctionSnapshotKnown = true;
        }
        correctionStatus = scope === "once" ? qsTr("已忽略这一次。")
                : scope === "chapter" ? qsTr("已在本章忽略此类建议。")
                : scope === "permanent" ? qsTr("已在此作品忽略此类建议。")
                : scope === "global" ? qsTr("已在所有作品忽略此类建议。")
                : qsTr("已停用此规则。");
        return true;
    }

    function listCorrectionIgnores() {
        if (!editorBackendRef) return null;
        var result = JSON.parse(editorBackendRef.list_correction_ignores(projectId));
        return result.success ? result.data : null;
    }

    function removeCorrectionIgnore(scope, entry) {
        if (!editorBackendRef) return false;
        var result = JSON.parse(editorBackendRef.remove_correction_ignore(
                    projectId, scope, entry.ruleId, entry.original));
        if (!result.success) return false;
        correctionIgnoreRevision += 1;
        correctionDirty = true;
        correctionStatus = qsTr("已恢复此类建议，下次校对时生效。");
        return true;
    }

    function correctionEntityWrittenDraft(suggestion) {
        var selected = targetEditorItem && targetEditorItem.selected_text
                ? String(targetEditorItem.selected_text()).trim() : "";
        if (selected.length > 0) return selected;
        return suggestion ? String(suggestion.original || "").trim() : "";
    }

    function refreshCorrectionEntityNames(projectIdOverride) {
        var targetProjectId = String(projectIdOverride || projectId || "").trim();
        if (!editorBackendRef || !editorBackendRef.get_correction_entity_names
                || !targetProjectId) {
            correctionEntityNames = [];
            return;
        }
        var result = JSON.parse(editorBackendRef.get_correction_entity_names(targetProjectId));
        if (!result || !result.success) {
            correctionEntityNames = [];
            return;
        }
        var data = result.data || {};
        correctionEntityNames = data.entities || [];
    }

    function removeCorrectionEntityName(canonical, name) {
        var canonicalName = String(canonical || "").trim();
        var writtenForm = String(name || "").trim();
        if (!canonicalName || !writtenForm) return false;
        if (!editorBackendRef || !editorBackendRef.remove_correction_entity_name) return false;
        var result = JSON.parse(editorBackendRef.remove_correction_entity_name(
            projectId, canonicalName, writtenForm));
        if (!result || !result.success) {
            correctionDictionaryError = result && result.rawError
                    ? result.rawError : qsTr("删除名称对应失败。");
            return false;
        }
        correctionDictionaryError = "";
        host.refreshCorrectionEntityNames();
        // Issue #1064：词典变化只重新标脏，等 60s 周期或手动检查再扫描。
        host.invalidateCorrectionResults(true);
        correctionStatus = qsTr("已删除名称对应关系，将在下次检查时生效。");
        return true;
    }

    function addCorrectionEntityName(canonical, name, kind) {
        var canonicalName = String(canonical || "").trim();
        var writtenForm = String(name || "").trim();
        if (!canonicalName || !writtenForm) {
            correctionError = qsTr("请填写完整原名和对应写法。");
            return false;
        }
        if (!editorBackendRef || !editorBackendRef.add_correction_entity_name) return false;
        var result = JSON.parse(editorBackendRef.add_correction_entity_name(
            projectId, canonicalName, writtenForm, String(kind || "misspelling")));
        if (!result || !result.success) {
            correctionError = result && result.rawError ? result.rawError : qsTr("登记名称对应失败。");
            return false;
        }
        correctionError = "";
        host.refreshCorrectionEntityNames();
        // Issue #1064：词典变化只重新标脏，等 60s 周期或手动检查再扫描。
        host.invalidateCorrectionResults(true);
        correctionStatus = kind === "alias"
                ? qsTr("已登记为同一名称的别名，将在下次检查时生效。")
                : qsTr("已登记为错误写法，将在下次检查时生效。");
        return true;
    }

    function addCorrectionWord(entry, kind) {
        var fullEntry = String(entry || "").trim();
        if (!fullEntry) {
            correctionError = qsTr("请填写完整的作品词条。");
            return false;
        }
        if (!editorBackendRef) return false;
        var entryKind = String(kind || "term");
        var result;
        if (editorBackendRef.add_correction_dictionary_entry_with_kind) {
            result = JSON.parse(editorBackendRef.add_correction_dictionary_entry_with_kind(
                projectId, fullEntry, entryKind));
        } else if (editorBackendRef.add_correction_dictionary_entry) {
            result = JSON.parse(editorBackendRef.add_correction_dictionary_entry(projectId, fullEntry));
        } else {
            return false;
        }
        if (!result || !result.success) {
            correctionError = result && result.rawError ? result.rawError : qsTr("加入作品词典失败。");
            return false;
        }
        correctionError = "";
        // The dictionary changed the scanner fingerprint. Invalidate the
        // visible results against the new protection set, but let the periodic
        // or manual scan rebuild them instead of scanning in this callback.
        host.invalidateCorrectionResults(true);
        correctionStatus = entryKind === "person"
                ? qsTr("已作为人物加入作品词典，将在下次检查时生效。")
                : entryKind === "place"
                  ? qsTr("已作为地点加入作品词典，将在下次检查时生效。")
                  : qsTr("已作为普通术语加入作品词典，将在下次检查时生效。");
        return true;
    }

    function setCorrectionModelPath(path) {
        if (!editorBackendRef || !editorBackendRef.set_correction_model_path) {
            correctionError = qsTr("当前版本不支持配置校对模型。");
            return false;
        }
        var result = JSON.parse(editorBackendRef.set_correction_model_path(path));
        if (!result || !result.success) {
            correctionError = result && result.rawError ? result.rawError : qsTr("模型路径设置失败。");
            return false;
        }
        correctionError = "";
        // 模型身份变化会让旧建议失效；只重新标脏，等周期或手动请求。
        host.invalidateCorrectionResults(true);
        correctionStatus = qsTr("模型路径已保存，将在下次检查时生效。");
        return true;
    }

    function chooseCorrectionModelPath() {
        if (!editorBackendRef || !editorBackendRef.pick_correction_model_path) {
            correctionError = qsTr("当前版本不支持选择校对模型。");
            return "";
        }
        var result = JSON.parse(editorBackendRef.pick_correction_model_path());
        if (!result || result.cancelled) return "";
        if (!result.success) {
            correctionError = result.rawError || qsTr("读取所选模型路径失败。");
            return "";
        }
        var path = String(result.path || "");
        if (!path) {
            correctionError = qsTr("所选模型路径为空。");
            return "";
        }
        return host.setCorrectionModelPath(path) ? path : "";
    }

    function refreshCorrectionDictionaryStatus() {
        if (!editorBackendRef || !editorBackendRef.correction_dictionary_status) {
            correctionDictionaryError = qsTr("当前版本不支持读取词库状态。");
            return false;
        }
        var result = JSON.parse(editorBackendRef.correction_dictionary_status());
        if (!result || !result.success) {
            correctionDictionaryError = result && result.rawError
                    ? result.rawError : qsTr("读取词库状态失败。");
            return false;
        }
        correctionDictionaryResources = result.resources || [];
        correctionDictionaryError = "";
        return true;
    }

    function importCorrectionDictionary() {
        if (!editorBackendRef || !editorBackendRef.import_correction_dictionary) {
            correctionDictionaryError = qsTr("当前版本不支持导入词库。");
            return false;
        }
        var result = JSON.parse(editorBackendRef.import_correction_dictionary());
        if (!result || result.cancelled) return false;
        if (!result.success) {
            correctionDictionaryError = result.rawError || qsTr("导入词库失败。");
            return false;
        }
        correctionDictionaryResources = result.resources || [];
        correctionDictionaryError = "";
        // 词库文件属于 scanner 指纹的一部分；只重新标脏，等周期或手动请求。
        host.invalidateCorrectionResults(true);
        correctionStatus = qsTr("已导入词库：%1，将在下次检查时生效。").arg(result.fileName || "");
        return true;
    }
}
