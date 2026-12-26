import Foundation

struct StarMapRef: Hashable, Identifiable {
    let id: String
    let title: String
}

@MainActor
final class StarMapStore: ObservableObject {
    @Published private(set) var starmaps: [StarMapMetaDto] = []
    @Published private(set) var isLoading = false
    @Published private(set) var errorMessage: String?
    @Published private(set) var graph: StarMapGraphDto?
    @Published private(set) var graphStarmapId: String?
    @Published private(set) var isLoadingGraph = false
    @Published var searchText = ""

    private var loaded = false

    var filteredStarmaps: [StarMapMetaDto] {
        let query = searchText.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !query.isEmpty else { return starmaps }
        return starmaps.filter {
            $0.title.localizedCaseInsensitiveContains(query) ||
                $0.description.localizedCaseInsensitiveContains(query)
        }
    }

    func load(core: WriterCoreService, force: Bool = false) async {
        if loaded && !force {
            return
        }
        if starmaps.isEmpty {
            isLoading = true
        }
        errorMessage = nil
        do {
            starmaps = try await core.listRootStarmaps()
            loaded = true
        } catch {
            errorMessage = describeCoreError(error)
        }
        isLoading = false
    }

    func refresh(core: WriterCoreService) async {
        await load(core: core, force: true)
    }

    func create(core: WriterCoreService, title: String, desc: String = "") async -> Bool {
        errorMessage = nil
        do {
            _ = try await core.createStarmap(title: title, desc: desc)
            starmaps = try await core.listRootStarmaps()
            loaded = true
            return true
        } catch {
            errorMessage = describeCoreError(error)
            return false
        }
    }

    func loadGraph(core: WriterCoreService, starmapId: String) async {
        isLoadingGraph = true
        errorMessage = nil
        defer { isLoadingGraph = false }
        do {
            let loadedGraph = try await core.getStarmapGraph(starmapId: starmapId)
            graph = loadedGraph
            graphStarmapId = starmapId
        } catch {
            graph = nil
            graphStarmapId = starmapId
            errorMessage = describeCoreError(error)
        }
    }
}
