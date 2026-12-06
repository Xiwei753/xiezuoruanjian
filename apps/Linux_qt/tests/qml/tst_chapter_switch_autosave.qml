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
