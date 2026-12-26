import Foundation

@MainActor
final class StatsStore: ObservableObject {
    @Published private(set) var today: WritingStatsSummaryDto?
    @Published private(set) var speed: CurrentWritingSpeedDto?
    @Published private(set) var projects: [ProjectSummaryDto] = []
    @Published private(set) var lifetime: ProjectWritingLifetimeStatsDto?
    @Published private(set) var selectedProjectId: String?
    @Published private(set) var isLoading = false
    @Published private(set) var isLoadingLifetime = false
    @Published private(set) var errorMessage: String?

    private var loaded = false

    func load(core: WriterCoreService, force: Bool = false) async {
        if loaded && !force {
            return
        }
        isLoading = true
        errorMessage = nil
        do {
            today = try await core.getTodayWritingStatsSummary()
            speed = try await core.getCurrentWritingSpeed(windowSeconds: 300)
            projects = try await core.listProjectSummaries()
            loaded = true
            if selectedProjectId == nil || !projects.contains(where: { $0.id == selectedProjectId }) {
                selectedProjectId = projects.first?.id
            }
            if let id = selectedProjectId {
                await loadLifetime(core: core, projectId: id)
            } else {
                lifetime = nil
            }
        } catch {
            errorMessage = describeCoreError(error)
        }
        isLoading = false
    }

    func refresh(core: WriterCoreService) async {
        await load(core: core, force: true)
    }

    func selectProject(core: WriterCoreService, projectId: String) async {
        selectedProjectId = projectId
        await loadLifetime(core: core, projectId: projectId)
    }

    private func loadLifetime(core: WriterCoreService, projectId: String) async {
        isLoadingLifetime = true
        defer { isLoadingLifetime = false }
        do {
            lifetime = try await core.getProjectWritingLifetimeStats(projectId: projectId)
        } catch {
            lifetime = nil
            errorMessage = describeCoreError(error)
        }
    }

    var selectedProjectTitle: String {
        projects.first(where: { $0.id == selectedProjectId })?.title ?? "选择作品"
    }
}
