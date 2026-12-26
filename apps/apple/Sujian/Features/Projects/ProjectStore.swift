import Foundation

struct ProjectRef: Hashable, Identifiable {
    let id: String
    let title: String
}

struct ChapterRef: Hashable, Identifiable {
    let projectId: String
    let projectTitle: String
    let volumeId: String
    let volumeTitle: String
    let chapterId: String
    let chapterTitle: String

    var id: String { "\(projectId)|\(volumeId)|\(chapterId)" }

    var projectRef: ProjectRef {
        ProjectRef(id: projectId, title: projectTitle)
    }
}

@MainActor
final class ProjectStore: ObservableObject {
    @Published private(set) var summaries: [ProjectSummaryDto] = []
    @Published private(set) var isLoading = false
    @Published private(set) var errorMessage: String?
    @Published private(set) var isMutating = false
    @Published var searchText = ""

    private var loaded = false

    var filteredSummaries: [ProjectSummaryDto] {
        let query = searchText.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !query.isEmpty else { return summaries }
        return summaries.filter { $0.title.localizedCaseInsensitiveContains(query) }
    }

    func load(core: WriterCoreService, force: Bool = false) async {
        if loaded && !force {
            return
        }
        if summaries.isEmpty {
            isLoading = true
        }
        errorMessage = nil
        do {
            summaries = try await core.listProjectSummaries()
            loaded = true
        } catch {
            errorMessage = describeCoreError(error)
        }
        isLoading = false
    }

    func refresh(core: WriterCoreService) async {
        await load(core: core, force: true)
    }

    func create(core: WriterCoreService, title: String) async -> Bool {
        guard !isMutating else { return false }
        isMutating = true
        errorMessage = nil
        defer { isMutating = false }
        do {
            _ = try await core.createProject(title: title)
            summaries = try await core.listProjectSummaries()
            loaded = true
            return true
        } catch {
            errorMessage = describeCoreError(error)
            return false
        }
    }

    func rename(core: WriterCoreService, projectId: String, newTitle: String) async -> Bool {
        guard !isMutating else { return false }
        isMutating = true
        errorMessage = nil
        defer { isMutating = false }
        do {
            _ = try await core.renameProject(projectId: projectId, newTitle: newTitle)
            summaries = try await core.listProjectSummaries()
            return true
        } catch {
            errorMessage = describeCoreError(error)
            return false
        }
    }

    func delete(core: WriterCoreService, projectId: String) async -> Bool {
        guard !isMutating else { return false }
        isMutating = true
        errorMessage = nil
        defer { isMutating = false }
        do {
            _ = try await core.deleteProject(projectId: projectId)
            summaries = try await core.listProjectSummaries()
            return true
        } catch {
            errorMessage = describeCoreError(error)
            return false
        }
    }
}

func describeCoreError(_ error: Error) -> String {
    if let localized = error as? LocalizedError,
       let description = localized.errorDescription,
       !description.isEmpty {
        return description
    }
    return String(describing: error)
}
