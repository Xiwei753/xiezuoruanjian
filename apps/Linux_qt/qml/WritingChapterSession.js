// =============================================================================
// WritingChapterSession.js — 写作工作区的章节会话逻辑
// =============================================================================
//
// 从 WritingWorkspace.qml 拆出的章节会话流程：
//   - 打开章节、保存回执续开、草稿阻断与章节身份提交
//   - 作品/章节书签（上次章节、阅读位置）
//   - 跨卷移动章节（先保存当前正文，再交给 Core 原子移动）
//   - 全局搜索定位、同步内容变更后的活动章节收口
//
// 约束：
//   - 所有状态与后端对象都通过 ctx（WritingWorkspace 实例）访问，本模块不持有状态；
//   - 翻译上下文保持 "WritingWorkspace"，与原 QML 内 qsTr 一致；
//   - 调用顺序、错误处理与信号触发由调用方/本模块按原实现保持。
// =============================================================================

.pragma library

function flushActiveChapterDraft(ctx) {
    if (!ctx._editorControllerRef.chapterId)
        return false
    return ctx._editorControllerRef.flushActiveChapterDraftNow()
}

function openInitialWorkspaceChapter(ctx, sel, initialProjectId) {
    var savedChapter = ctx.readProjectLastChapter(initialProjectId)
    function openAndReveal(pId, vId, cId) {
        return ctx.openChapter(pId, vId, cId, "", function(ok) {
            if (ok && ctx._editorControllerRef.projectId === pId && ctx._editorControllerRef.chapterId === cId)
                ctx._chapterSidebarRef.revealRestoredChapter(cId)
        })
    }

    var opened = false
    if (savedChapter && savedChapter.volumeId && savedChapter.chapterId) {
        opened = openAndReveal(initialProjectId, savedChapter.volumeId,
                               savedChapter.chapterId)
    }
    if (!opened
            && sel
            && sel.projectId === ctx.workspaceProjectId
            && sel.chapterId) {
        opened = openAndReveal(sel.projectId, sel.volumeId || "", sel.chapterId)
    }
    if (!opened)
        ctx._editorControllerRef.clearActiveChapter()
}

function readProjectLastChapter(ctx, pId) {
    if (!pId || !ctx.workspaceBackendRef)
        return null
    var raw = JSON.parse(ctx.workspaceBackendRef.get_project_last_chapter(pId))
    if (!raw || raw.found !== true || !String(raw.chapterId || ""))
        return null
    return {
        projectId: pId,
        volumeId: String(raw.volumeId || ""),
        chapterId: String(raw.chapterId || "")
    }
}

function rememberProjectChapter(ctx, pId, vId, cId) {
    if (!pId || !cId || !ctx.workspaceBackendRef)
        return
    var raw = JSON.parse(ctx.workspaceBackendRef.save_project_last_chapter(pId, vId || "", cId))
    if (raw && raw.success !== true)
        console.warn("save_project_last_chapter failed:", String(raw.rawError || ""))
}

function saveChapterViewState(ctx, pId, cId, state) {
    if (!pId || !cId || !state || !ctx.workspaceBackendRef)
        return
    ctx.lastViewProjectId = pId
    ctx.lastViewChapterId = cId
    ctx.lastViewState = state
    var raw = JSON.parse(ctx.workspaceBackendRef.save_chapter_view_state(
                pId, cId,
                Math.max(0, Math.floor(Number(state.cursorCharIndex || 0))),
                Math.max(0, Number(state.scrollY || 0))))
    if (raw && raw.success !== true)
        console.warn("save_chapter_view_state failed:", String(raw.rawError || ""))
}

// 立即保存当前章节视口快照；切章、离开路由、关闭窗口时调用。
function saveActiveViewState(ctx) {
    if (!ctx._editorControllerRef.projectId || !ctx._editorControllerRef.chapterId)
        return
    // Issue #1047 复审：恢复未完成时保存“待恢复目标书签”，不能用恢复中途
    // 的临时 contentY/暂存光标覆盖原书签。
    ctx.saveChapterViewState(ctx._editorControllerRef.projectId,
                              ctx._editorControllerRef.chapterId,
                              ctx._editorViewportRef.captureEffectiveViewState())
}

function requestChapterMove(ctx, pId, sourceVolumeId, targetVolumeId, cId, targetIndex, onMoved) {
    var finished = typeof onMoved === "function" ? onMoved : null
    if (!ctx.projectBackendRef || !pId || !sourceVolumeId || !targetVolumeId || !cId) {
        if (finished) finished(false)
        return false
    }
    var movingActiveChapter = ctx._editorControllerRef.projectId === pId
            && ctx._editorControllerRef.chapterId === cId
    if (!movingActiveChapter) {
        var movedDirectly = ctx.completeChapterMove(pId, sourceVolumeId,
            targetVolumeId, cId, targetIndex, false)
        if (finished) finished(movedDirectly)
        return movedDirectly
    }
    var requestId = ctx._editorControllerRef.saveCurrentChapter(function(saved) {
        if (saved !== true) {
            if (ctx.editorBackendRef)
                ctx.editorBackendRef.save_status = qsTranslate("WritingWorkspace", "当前章节尚未成功保存，已阻止移动")
            if (finished) finished(false)
            return
        }
        var moved = ctx.completeChapterMove(pId, sourceVolumeId,
            targetVolumeId, cId, targetIndex, true)
        if (finished) finished(moved)
    })
    // saveCurrentChapter 的 onDone 一定回调一次（立即失败会延后），
    // 这里只表达“已发起”。
    return requestId > 0
}

function completeChapterMove(ctx, pId, sourceVolumeId, targetVolumeId, cId,
                             targetIndex, movingActiveChapter) {
    var moved = JSON.parse(ctx.projectBackendRef.move_chapter_to_volume(
                pId, sourceVolumeId, targetVolumeId, cId, targetIndex))
    var outcome = (moved && moved.data) ? moved.data : null
    if (!moved || moved.success !== true || !outcome || outcome.moved !== true)
        return false
    if (outcome.historyPending === true)
        console.warn("chapter move history pending, journal:",
                     String(outcome.journalToken || ""))
    if (movingActiveChapter && ctx._editorControllerRef.projectId === pId
            && ctx._editorControllerRef.volumeId === sourceVolumeId
            && ctx._editorControllerRef.chapterId === cId) {
        ctx._editorControllerRef.volumeId = targetVolumeId
        // 同步编辑器文档身份，避免保存快照校验因旧卷 ID 拒绝落盘。
        if (ctx._editorControllerRef.rebindEditorVolume)
            ctx._editorControllerRef.rebindEditorVolume(pId, targetVolumeId, cId)
        if (ctx.workspaceBackendRef)
            ctx.workspaceBackendRef.save_project_last_chapter(
                        pId, targetVolumeId, cId)
    }
    return true
}

function revealAnnotationVolume(ctx, volumeId) {
    ctx.setPaneCollapsed("left", false)
    return ctx._chapterSidebarRef.revealVolume(volumeId)
}

function openChapter(ctx, pId, vId, cId, cTitle, onOpened) {
    var notify = typeof onOpened === "function" ? onOpened : null
    if (!pId || !vId || !cId) {
        if (notify) notify(false, null)
        return false
    }
    // Issue #1062 评论 7195690539 第 1 项：归档失败时旧目录仍在可写槽位，
    // 打开该章会让新会话覆写未能隔离的草稿。按章节身份阻断，其他章节正常。
    if (ctx.draftRestoreStateProjectId === pId
            && ctx.draftBlockedChapters.indexOf(cId) >= 0) {
        if (ctx.editorBackendRef)
            ctx.editorBackendRef.save_status = qsTranslate("WritingWorkspace", "该章节有未能隔离的未提交草稿，已阻止打开以免覆盖；请查看日志与保留目录")
        ctx.logWriterWarning("chapter_draft_restore_blocked_chapter",
                              "chapter=" + cId + ", project=" + pId)
        if (notify) notify(false, null)
        return false
    }
    // Prevent re-opening the same chapter (anti-loop guard)
    if (ctx._editorControllerRef.projectId === pId &&
        ctx._editorControllerRef.volumeId === vId &&
        ctx._editorControllerRef.chapterId === cId &&
        !ctx._editorControllerRef.isLoadingChapter) {
        if (ctx.pendingChapterId === cId) ctx.pendingChapterId = "";
        if (notify) notify(true, null)
        return true
    }

    // Issue #1047：载入新章节前先保存旧章节的位置，避免切章吞掉书签；
    // 同时取消上一章尚未完成的延迟恢复，一个章节身份只允许一个待完成恢复。
    // 点击发生时先提交高亮；连续点击由 Rust 后端队列只保留最新目标。
    ctx.pendingChapterId = cId
    ctx.saveActiveViewState()
    // Issue #1047 复审：旧章的节流计时器不能跨章保存；先停掉，再取消
    // 尚未完成的恢复。即时保存已用有效快照完成，不会丢 A 的书签。
    ctx._editorViewportRef.flushOrCancelViewStateNotify()
    ctx._editorViewportRef.cancelViewStateRestore()
    ctx._editorViewportRef.snapNextCursorUpdate()
    // 状态只在正文真正载入后提交；后端需要先保存当前章时，
    // 保存成功并读到最新章后才回到成功分支。
    var handled = false
    var result = ctx._editorControllerRef.loadChapterContentWithIds(pId, vId, cId,
        function(loaded) {
            handled = true
            if (!loaded) {
                // 被更新点击接替的旧请求失败时加载屏障仍在，保留最新目标高亮。
                if (!ctx._editorControllerRef.isLoadingChapter
                        && ctx.pendingChapterId === cId)
                    ctx.pendingChapterId = ""
                if (notify) notify(false, null)
                return
            }
            ctx.completeChapterOpen(pId, vId, cId, cTitle, loaded)
            if (ctx.pendingChapterId === cId) ctx.pendingChapterId = ""
            if (notify) notify(true, loaded)
        })
    if (handled) return result ? true : false
    // 保存回执后才会真正打开；本轮先表达“已发起”。
    if (result && result.queued === true) return true
    if (ctx.pendingChapterId === cId) ctx.pendingChapterId = ""
    if (notify) notify(false, null)
    return false
}

function completeChapterOpen(ctx, pId, vId, cId, cTitle, result) {
    var d = result.data || {};
    if (ctx.pendingChapterId === cId) ctx.pendingChapterId = "";
    ctx._editorControllerRef.projectId = d.projectId || pId;
    ctx._editorControllerRef.volumeId = d.volumeId || vId;
    ctx._editorControllerRef.chapterId = d.chapterId || cId;
    ctx._editorControllerRef.chapterTitle = d.title || cTitle || "";
    ctx._editorViewportRef.snapNextCursorUpdate();
    // Issue #1047 复审：书签恢复绑定到当前章节身份，定时器执行前复核；
    // 同时清掉旧章可能残留的节流通知计时器。
    ctx._editorViewportRef.beginViewIdentity(ctx._editorControllerRef.projectId,
                                     ctx._editorControllerRef.chapterId)
    // Issue #1047：恢复该章节上次的阅读位置；没有记录才回顶部。
    // 旧行为是切章后无条件 resetScroll()，会丢掉每章独立书签。
    var savedView = ctx.workspaceBackendRef
            ? JSON.parse(ctx.workspaceBackendRef.get_chapter_view_state(
                  ctx._editorControllerRef.projectId, ctx._editorControllerRef.chapterId))
            : null
    if (savedView && savedView.found === true) {
        ctx._editorViewportRef.restoreViewState({
            cursorCharIndex: Number(savedView.cursorCharIndex || 0),
            scrollY: Number(savedView.scrollY || 0)
        })
    } else {
        ctx._editorViewportRef.resetScroll()
    }
    if (ctx.projectBackendRef)
        ctx.projectBackendRef.select_chapter(pId, vId, cId)
    // Issue #1047：成功选中章节后更新这部作品自己的“上次章节”。
    ctx.rememberProjectChapter(ctx._editorControllerRef.projectId,
                                ctx._editorControllerRef.volumeId,
                                ctx._editorControllerRef.chapterId)
    ctx.requestEditorFocus();
    // Issue #829：切章后重拉今日统计（统计按 writing event 落盘，
    // 切章是天然的刷新点，不必逐键去查）；连续切章合并到最后一章停稳后。
    ctx.scheduleWritingStatusRefresh();
    // Issue #982 第三轮复核：身份、选中状态、视口和统计都提交完成后，
    // 才宣布章节加载成功。搜索定位回调此时重入 requestSearchReveal(),
    // 章节 ID 已一致，只会选中/滚动，不会再次打开同一章。
    ctx.chapterLoaded(pId, vId, cId);
    // 标注/纠错刷新由 EditorController 在切章稳定计时器里统一触发。
    return true
}

function requestSearchReveal(ctx, pId, vId, cId, startByte, endByte, selectText) {
    if (!pId || !vId || !cId) return false;
    if (ctx._editorControllerRef.projectId !== pId
            || ctx._editorControllerRef.volumeId !== vId
            || ctx._editorControllerRef.chapterId !== cId) {
        ctx.openChapter(pId, vId, cId, "");
    }
    if (ctx._editorControllerRef.projectId !== pId
            || ctx._editorControllerRef.volumeId !== vId
            || ctx._editorControllerRef.chapterId !== cId
            || ctx._editorControllerRef.isLoadingChapter) {
        return false;
    }
    if (selectText === false) return true;
    // Issue #1047：搜索命中位置优先。取消章节书签的延迟滚动恢复，
    // 否则 settle 计时器会把视口拉回书签，覆盖搜索结果定位。
    ctx._editorViewportRef.cancelViewStateRestore();
    return ctx._editorControllerRef.revealSearchRange(startByte, endByte);
}

function reconcileActiveChapter(ctx, selected, chapterChanges) {
    if (!selected || !selected.chapterId) {
        var removedRead = ctx._editorControllerRef.readEditorPlainText();
        var removedText = removedRead ? String(removedRead.text || "") : "";
        if (ctx._editorControllerRef.chapterId
                && removedText !== ctx._editorControllerRef.lastSavedEditorText) {
            ctx._editorControllerRef.chapterSaveConflict(
                qsTranslate("WritingWorkspace", "当前章节已被删除，未保存的编辑已保留。"));
            return;
        }
        ctx._editorControllerRef.clearActiveChapter();
        return;
    }

    if (ctx._editorControllerRef.projectId !== selected.projectId
            || ctx._editorControllerRef.volumeId !== selected.volumeId
            || ctx._editorControllerRef.chapterId !== selected.chapterId) {
        ctx.openChapter(
            selected.projectId || "",
            selected.volumeId || "",
            selected.chapterId || "",
            ""
        );
        return;
    }

    // Issue #1059：同章只在 Core 给出该章的 change receipt 且本地没有未保存
    // 编辑时重载；没有 receipt（旧同步结果）才退化为版本探针。
    var changes = chapterChanges || [];
    for (var i = 0; i < changes.length; ++i) {
        var receipt = changes[i];
        if (receipt && receipt.projectId === selected.projectId
                && receipt.volumeId === selected.volumeId
                && receipt.chapterId === selected.chapterId) {
            ctx._editorControllerRef.reconcileChapterVersion(receipt);
            return;
        }
    }
    if (changes.length === 0)
        ctx._editorControllerRef.reconcileActiveChapterVersion();
}
