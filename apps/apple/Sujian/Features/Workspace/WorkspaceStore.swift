import Foundation

struct VolumeSection: Identifiable {
    let volume: VolumeDto
    let chapters: [ChapterMetaDto]

    var id: String { volume.id }
}

@MainActor
final class WorkspaceStore: ObservableObject {
    @Published private(set) var snapshot: ProjectWorkspaceSnapshotDto?
    @Published private(set) var isLoading = false
    @Published private(set) var errorMessage: String?
    @Published private(set) var isMutating = false

    private(set) var projectId = ""

    var sections: [VolumeSection] {
        (snapshot?.volumes ?? []).map { entry in
            VolumeSection(volume: entry.volume, chapters: entry.chapters)
        }
    }

    var firstChapter: (volume: VolumeDto, chapter: ChapterMetaDto)? {
        for entry in snapshot?.volumes ?? [] {
            if let first = entry.chapters.first {
                return (entry.volume, first)
            }
        }
        return nil
    }

    func load(core: WriterCoreService, projectId: String, force: Bool = false) async -> Bool {
        if self.projectId == projectId, snapshot != nil, !force {
            return true
        }
        if self.projectId != projectId {
            snapshot = nil
        }
        self.projectId = projectId
        isLoading = true
        errorMessage = nil
        defer { isLoading = false }
        do {
            snapshot = try await core.getProjectWorkspaceSnapshot(projectId: projectId)
            return true
        } catch {
            errorMessage = describeCoreError(error)
            return false
        }
    }

    func refresh(core: WriterCoreService) async {
        guard !projectId.isEmpty else { return }
        _ = await load(core: core, projectId: projectId, force: true)
    }

    func createVolume(core: WriterCoreService, title: String) async -> Bool {
        guard !projectId.isEmpty else { return false }
        return await mutate(core: core) {
            _ = try await core.createVolume(projectId: self.projectId, title: title)
        }
    }

    func renameVolume(core: WriterCoreService, volumeId: String, newTitle: String) async -> Bool {
        guard !projectId.isEmpty else { return false }
        return await mutate(core: core) {
            _ = try await core.renameVolume(projectId: self.projectId, volumeId: volumeId, newTitle: newTitle)
        }
    }

    func deleteVolume(core: WriterCoreService, volumeId: String) async -> Bool {
        guard !projectId.isEmpty else { return false }
        return await mutate(core: core) {
            _ = try await core.deleteVolume(projectId: self.projectId, volumeId: volumeId)
        }
    }

    func createChapter(core: WriterCoreService, volumeId: String, title: String) async -> Bool {
        guard !projectId.isEmpty else { return false }
        return await mutate(core: core) {
            _ = try await core.createChapter(projectId: self.projectId, volumeId: volumeId, title: title)
        }
    }

    func renameChapter(
        core: WriterCoreService,
        volumeId: String,
        chapterId: String,
        newTitle: String
    ) async -> Bool {
        guard !projectId.isEmpty else { return false }
        return await mutate(core: core) {
            _ = try await core.renameChapter(
                projectId: self.projectId,
                volumeId: volumeId,
                chapterId: chapterId,
                newTitle: newTitle
            )
        }
    }

    func deleteChapter(core: WriterCoreService, volumeId: String, chapterId: String) async -> Bool {
        guard !projectId.isEmpty else { return false }
        return await mutate(core: core) {
            _ = try await core.deleteChapter(
                projectId: self.projectId,
                volumeId: volumeId,
                chapterId: chapterId
            )
        }
    }

    private func mutate(
        core: WriterCoreService,
        _ operation: () async throws -> Void
    ) async -> Bool {
        guard !isMutating else { return false }
        isMutating = true
        errorMessage = nil
        defer { isMutating = false }
        do {
            try await operation()
            snapshot = try await core.getProjectWorkspaceSnapshot(projectId: projectId)
            return true
        } catch {
            errorMessage = describeCoreError(error)
            return false
        }
    }

}

enum WorkspaceDeleteTarget: Identifiable {
    case volume(VolumeDto)
    case chapter(volumeId: String, chapter: ChapterMetaDto)

    var id: String {
        switch self {
        case .volume(let volume):
            return "volume-\(volume.id)"
        case .chapter(let volumeId, let chapter):
            return "chapter-\(volumeId)-\(chapter.id)"
        }
    }

    var alertTitle: String {
        switch self {
        case .volume:
            return "删除卷？"
        case .chapter:
            return "删除章节？"
        }
    }

    var alertMessage: String {
        switch self {
        case .volume(let volume):
            return "将删除「\(volume.title)」以及其中的全部章节，此操作不可撤销。"
        case .chapter(_, let chapter):
            return "将删除章节「\(chapter.title)」及其正文，此操作不可撤销。"
        }
    }
}
