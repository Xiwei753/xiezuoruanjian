import QtQuick
import QtTest
import "../../qml" as Repo
Item {
    QtObject {
        id: backend
        property int calls: 0
        property int word_count: 0
        property string save_status: ""
        signal correction_check_ready()
        signal correction_check_failed()
        signal correction_edits_applied()
        function enqueue_chapter_save_versioned(meta, text, base) { return ++calls }
        function poll_chapter_save_result(id, p, v, c, session) { return '{"status":"pending"}' }
    }
    Repo.EditorController {
        id: ctl
        dt: ({})
        editorBackendRef: backend
        function updateActiveChapterDraft(snapshot, force) {}
    }
    TestCase {
        name: "AutosaveNavigation"
        when: windowShown
        function init() {
            ctl.projectId = "project"
            ctl.volumeId = "volume"
            ctl.chapterId = "chapter"
            ctl.chapterSaveSession = 7
            ctl.committedChapterGeneration = "generation"
            ctl.committedChapterRevision = 3
            ctl.committedChapterSha256 = "base"
            ctl.pendingChapterSaves = ({})
            ctl.pendingChapterSaveIds = []
            ctl.chapterSaveContinuations = ({})
            backend.calls = 0
        }
        function snap(revision, digest) {
            return {ok: true, revision, contentSha256: digest, text: "same body"}
        }
        function test_identical_pending_snapshot_shares_a_receipt() {
            const edit = snap(9, "snap")
            const first = ctl.enqueueChapterSaveSnapshot(edit, "autosave_queue")
            const replies = []
            compare(ctl.enqueueChapterSaveSnapshot(edit, "chapter_switch",
                                                  v => replies.push(v.status)), first)
            compare(backend.calls, 1)
            verify(!ctl.consumeChapterSaveReceipt(first, {status: "pending"}))
            verify(ctl.consumeChapterSaveReceipt(first, {status: "ok"}))
            verify(!ctl.consumeChapterSaveReceipt(first, {status: "ok"}))
            compare(replies, ["ok"])
        }
        function test_conflict_and_cancellation_propagate() {
            const edit = snap(9, "snap")
            const replies = []
            let first = ctl.enqueueChapterSaveSnapshot(edit, "autosave_queue")
            compare(ctl.enqueueChapterSaveSnapshot(edit, "chapter_switch",
                                                  v => replies.push(v.errorCode)), first)
            verify(ctl.consumeChapterSaveReceipt(first, {status: "error", errorCode: "CHAPTER_VERSION_CONFLICT"}))
            ctl.takePendingChapterSave(first)
            first = ctl.enqueueChapterSaveSnapshot(edit, "autosave_queue")
            compare(ctl.enqueueChapterSaveSnapshot(edit, "chapter_switch",
                                                  v => replies.push(v.errorCode)), first)
            ctl.abandonChapterSaveContinuations("workspace_switch")
            tryVerify(() => replies.length === 2)
            compare(replies, ["CHAPTER_VERSION_CONFLICT", "SAVE_SUPERSEDED"])
        }
        function test_repeated_explicit_saves_and_switch_share_one_receipt() {
            const edit = snap(9, "snap")
            const first = ctl.enqueueChapterSaveSnapshot(edit, "autosave_queue")
            const replies = []
            for (const reason of ["save_current_chapter", "save_current_chapter", "chapter_switch"])
                compare(ctl.enqueueChapterSaveSnapshot(edit, reason, v => replies.push(reason + ":" + v.status)), first)
            compare(backend.calls, 1)
            verify(!ctl.consumeChapterSaveReceipt(first, {status: "pending"}))
            compare(replies, [])
            verify(ctl.consumeChapterSaveReceipt(first, {status: "ok"}))
            verify(!ctl.consumeChapterSaveReceipt(first, {status: "ok"}))
            compare(replies, ["save_current_chapter:ok", "save_current_chapter:ok", "chapter_switch:ok"])
        }
        function test_duplicate_manual_saves_receive_true_conflict() {
            const edit = snap(9, "snap")
            const replies = []
            const first = ctl.enqueueChapterSaveSnapshot(edit, "save_current_chapter",
                                                         v => replies.push(v.errorCode))
            compare(ctl.enqueueChapterSaveSnapshot(edit, "save_current_chapter",
                                                  v => replies.push(v.errorCode)), first)
            compare(backend.calls, 1)
            verify(ctl.consumeChapterSaveReceipt(first, {status: "error", errorCode: "CHAPTER_VERSION_CONFLICT"}))
            compare(replies, ["CHAPTER_VERSION_CONFLICT", "CHAPTER_VERSION_CONFLICT"])
        }

        function test_shared_save_barriers_wait_for_one_durable_result() {
            const edit = snap(9, "snap")
            const first = ctl.enqueueChapterSaveSnapshot(edit, "autosave_queue")
            const replies = []
            for (const label of ["closing", "sync"])
                compare(ctl.enqueueChapterSaveSnapshot(edit, "flush_before_sync",
                            value => replies.push(label + ":" + value.status)), first)
            compare(backend.calls, 1)
            verify(!ctl.consumeChapterSaveReceipt(first, {status: "pending"}))
            compare(replies, [])
            verify(ctl.consumeChapterSaveReceipt(first, {status: "ok"}))
            verify(!ctl.consumeChapterSaveReceipt(first, {status: "ok"}))
            compare(replies, ["closing:ok", "sync:ok"])
        }
        function test_save_barrier_does_not_skip_distinct_edits_or_real_conflict() {
            const replies = []
            const first = ctl.enqueueChapterSaveSnapshot(snap(9, "old"), "autosave_queue")
            const latest = snap(10, "new")
            const next = ctl.enqueueChapterSaveSnapshot(latest, "flush_before_sync",
                value => replies.push(value.errorCode))
            verify(next !== first)
            compare(ctl.enqueueChapterSaveSnapshot(latest, "flush_before_sync",
                value => replies.push(value.errorCode)), next)
            compare(backend.calls, 2)
            verify(ctl.consumeChapterSaveReceipt(next, {status:"error", errorCode:"CHAPTER_VERSION_CONFLICT"}))
            compare(replies, ["CHAPTER_VERSION_CONFLICT", "CHAPTER_VERSION_CONFLICT"])
        }

        function test_distinct_uses_own_write_data() {
            return [{tag:"new facts", rev:10, hash:"snap", base:3},
                    {tag:"different digest", rev:9, hash:"other", base:3},
                    {tag:"different base", rev:9, hash:"snap", base:4}]
        }
        function test_distinct_uses_own_write(row) {
            ctl.enqueueChapterSaveSnapshot(snap(9, "snap"), "autosave_queue")
            ctl.committedChapterRevision = row.base
            compare(ctl.enqueueChapterSaveSnapshot(snap(row.rev, row.hash), "chapter_switch", () => {}), 2)
            compare(backend.calls, 2)
        }
    }
}
