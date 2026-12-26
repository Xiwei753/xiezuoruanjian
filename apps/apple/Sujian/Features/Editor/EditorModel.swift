import Foundation

@MainActor
final class EditorModel: ObservableObject {
    @Published var text = ""
    @Published private(set) var meta: ChapterMetaDto?
    @Published private(set) var version: ChapterVersionDto?
    @Published private(set) var isLoading = true
    @Published private(set) var isSaving = false
    @Published private(set) var errorMessage: String?
    @Published private(set) var loadFailed = false
    @Published private(set) var statusText = "已保存"
    @Published private(set) var hasUnsavedChanges = false

    private var baseline = ""
    private var ref: ChapterRef?
    private var openedRefId: String?
    private var core: WriterCoreService?
    private var autosaveEnabled = true
    private var autosaveDelayMs: UInt64 = 1500
    private var autosaveTask: Task<Void, Never>?
    private var pendingSave = false

    var wordCount: UInt32 { meta?.wordCount ?? 0 }
    var characterCount: Int { text.count }

    func open(core: WriterCoreService, ref: ChapterRef, force: Bool = false) async {
        if !force, openedRefId == ref.id, self.core === core, !loadFailed, meta != nil {
            return
        }
        self.core = core
        self.ref = ref
        openedRefId = nil
        autosaveTask?.cancel()
        autosaveTask = nil
        pendingSave = false
        isLoading = true
        loadFailed = false
        errorMessage = nil
        do {
            let content = try await core.openChapter(
                projectId: ref.projectId,
                volumeId: ref.volumeId,
                chapterId: ref.chapterId
            )
            meta = content.meta
            version = content.version
            text = content.content
            baseline = content.content
            hasUnsavedChanges = false
            statusText = "已保存"
            openedRefId = ref.id
        } catch {
            meta = nil
            version = nil
            text = ""
            baseline = ""
            hasUnsavedChanges = false
            errorMessage = describeCoreError(error)
            loadFailed = true
            statusText = "打开失败"
            openedRefId = nil
        }
        isLoading = false
    }

    func retryOpen() async {
        guard let core, let ref else { return }
        await open(core: core, ref: ref, force: true)
    }

    /// 正文变化后更新脏状态；自动保存开启时按 Core 设置延迟防抖写入。
    func textDidChange(autosaveEnabled: Bool, delayMs: UInt64) {
        self.autosaveEnabled = autosaveEnabled
        self.autosaveDelayMs = delayMs
        guard !isLoading, !loadFailed else { return }
        let dirty = text != baseline
        hasUnsavedChanges = dirty
        if !dirty {
            autosaveTask?.cancel()
            autosaveTask = nil
            statusText = "已保存"
            return
        }
        if autosaveEnabled {
            scheduleAutosave()
        } else {
            autosaveTask?.cancel()
            autosaveTask = nil
            statusText = "未保存"
        }
    }

    func save(manual: Bool = true) async {
        guard let core, let ref else { return }
        if isSaving {
            pendingSave = true
            return
        }
        guard hasUnsavedChanges else {
            if manual {
                statusText = "已保存"
            }
            return
        }
        isSaving = true
        errorMessage = nil
        let savingText = text
        let savingVersion = version
        var saveSucceeded = false
        do {
            let receipt = try await core.saveChapter(
                projectId: ref.projectId,
                volumeId: ref.volumeId,
                chapterId: ref.chapterId,
                content: savingText,
                expectedVersion: savingVersion
            )
            version = receipt.version
            baseline = savingText
            updateMeta(receipt)
            saveSucceeded = true
            if text == savingText {
                hasUnsavedChanges = false
                statusText = "已保存"
            } else {
                hasUnsavedChanges = true
                statusText = "已保存，仍有新改动"
            }
        } catch {
            errorMessage = describeCoreError(error)
            statusText = "保存失败"
            hasUnsavedChanges = text != baseline
        }
        isSaving = false
        if pendingSave {
            pendingSave = false
            Task { [weak self] in
                await self?.save(manual: false)
            }
        } else if saveSucceeded && hasUnsavedChanges && autosaveEnabled {
            scheduleAutosave()
        }
    }

    func saveOnExit() async {
        autosaveTask?.cancel()
        autosaveTask = nil
        await save(manual: false)
    }

    private func scheduleAutosave() {
        autosaveTask?.cancel()
        let delay = autosaveDelayMs
        autosaveTask = Task { [weak self] in
            let nanoseconds = UInt64(min(delay, 60_000)) * 1_000_000
            try? await Task.sleep(nanoseconds: nanoseconds)
            guard !Task.isCancelled else { return }
            await self?.save(manual: false)
        }
    }

    private func updateMeta(_ receipt: ChapterSaveReceiptDto) {
        guard let existing = meta else { return }
        meta = ChapterMetaDto(
            id: existing.id,
            title: existing.title,
            createdAt: existing.createdAt,
            updatedAt: receipt.updatedAt,
            order: existing.order,
            wordCount: receipt.wordCount,
            hash: receipt.contentHash,
            note: existing.note
        )
    }
}
