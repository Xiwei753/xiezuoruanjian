import SwiftUI

enum CompactTab: Hashable {
    case projects
    case starmap
    case stats
}

struct CompactRootView: View {
    @Environment(\.appTheme) private var theme

    @StateObject private var projects = ProjectStore()
    @StateObject private var starMaps = StarMapStore()
    @StateObject private var stats = StatsStore()
    @State private var selectedTab: CompactTab = .projects
    @State private var showSettings = false

    var body: some View {
        TabView(selection: $selectedTab) {
            CompactProjectsStack(store: projects, onOpenSettings: { showSettings = true })
                .tabItem {
                    Label("作品", systemImage: "books.vertical")
                }
                .tag(CompactTab.projects)

            CompactStarMapStack(store: starMaps, onOpenSettings: { showSettings = true })
                .tabItem {
                    Label("星图", systemImage: "sparkles")
                }
                .tag(CompactTab.starmap)

            CompactStatsStack(store: stats, onOpenSettings: { showSettings = true })
                .tabItem {
                    Label("统计", systemImage: "chart.bar")
                }
                .tag(CompactTab.stats)
        }
        .tint(theme.palette.primary)
        .sheet(isPresented: $showSettings) {
            SettingsView()
        }
    }
}
