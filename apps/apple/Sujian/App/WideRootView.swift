import SwiftUI

enum WideSection: String, CaseIterable, Identifiable {
    case projects
    case starmap
    case stats

    var id: String { rawValue }

    var title: String {
        switch self {
        case .projects: return "作品"
        case .starmap: return "星图"
        case .stats: return "统计"
        }
    }

    var systemImage: String {
        switch self {
        case .projects: return "books.vertical"
        case .starmap: return "sparkles"
        case .stats: return "chart.bar"
        }
    }
}

struct WideRootView: View {
    @EnvironmentObject private var app: AppModel
    @Environment(\.appTheme) private var theme

    @StateObject private var projects = ProjectStore()
    @StateObject private var workspace = WorkspaceStore()
    @StateObject private var starMaps = StarMapStore()
    @StateObject private var stats = StatsStore()

    @State private var section: WideSection = .projects
    @State private var openProject: ProjectRef?
    @State private var openError: String?
    @State private var isOpeningProject = false
    @State private var showSettings = false

    var body: some View {
        HStack(spacing: 0) {
            WidePrimaryRail(
                selection: section,
                onSelect: { target in
                    if target != section {
                        openProject = nil
                        openError = nil
                        section = target
                    }
                },
                onOpenSettings: { showSettings = true }
            )
            Rectangle()
                .fill(theme.palette.outlineVariant.opacity(0.35))
                .frame(width: 1)
            content
                .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
        .background(theme.palette.background.ignoresSafeArea())
        .sheet(isPresented: $showSettings) {
            SettingsView()
        }
        .task {
            guard let core = app.core else { return }
            await projects.load(core: core)
        }
    }

    @ViewBuilder
    private var content: some View {
        switch section {
        case .projects:
            if let project = openProject {
                WideWritingWorkbench(project: project, workspace: workspace) {
                    openProject = nil
                    openError = nil
                    if let core = app.core {
                        Task { @MainActor in await projects.refresh(core: core) }
                    }
                }
            } else {
                WideProjectHomeView(
                    store: projects,
                    isOpeningProject: isOpeningProject,
                    openError: openError,
                    onOpenProject: { summary in
                        Task { await openWideProject(summary) }
                    }
                )
            }
        case .starmap:
            WideStarMapView(store: starMaps)
        case .stats:
            WideStatsView(store: stats)
        }
    }

    private func openWideProject(_ summary: ProjectSummaryDto) async {
        guard let core = app.core, !isOpeningProject else { return }
        isOpeningProject = true
        openError = nil
        let loaded = await workspace.load(core: core, projectId: summary.id, force: true)
        isOpeningProject = false
        if loaded {
            openProject = ProjectRef(id: summary.id, title: summary.title)
        } else {
            openError = workspace.errorMessage ?? "加载作品目录失败，请重试。"
        }
    }
}

private struct WidePrimaryRail: View {
    @Environment(\.appTheme) private var theme
    let selection: WideSection
    let onSelect: (WideSection) -> Void
    let onOpenSettings: () -> Void

    var body: some View {
        VStack(spacing: 10) {
            ZStack {
                Circle()
                    .fill(theme.palette.primaryContainer)
                    .frame(width: 40, height: 40)
                Text("笺")
                    .font(.system(size: 18, weight: .semibold, design: .serif))
                    .foregroundStyle(theme.palette.onPrimaryContainer)
            }
            .padding(.top, 18)
            .padding(.bottom, 14)
            .accessibilityLabel("素笺写作")

            ForEach(WideSection.allCases) { item in
                Button {
                    onSelect(item)
                } label: {
                    VStack(spacing: 5) {
                        Image(systemName: item.systemImage)
                            .font(.system(size: 19, weight: .medium))
                        Text(item.title)
                            .font(.system(size: 12, weight: .medium))
                    }
                    .foregroundStyle(selection == item ? theme.palette.onSecondaryContainer : theme.palette.onSurfaceVariant)
                    .frame(width: 68, height: 60)
                    .background(
                        RoundedRectangle(cornerRadius: DesignTokens.radiusLg, style: .continuous)
                            .fill(selection == item ? theme.palette.secondaryContainer : Color.clear)
                    )
                }
                .buttonStyle(.plain)
                .accessibilityLabel(item.title)
                .accessibilityAddTraits(selection == item ? .isSelected : [])
            }

            Spacer()

            Button {
                onOpenSettings()
            } label: {
                VStack(spacing: 5) {
                    Image(systemName: "gearshape")
                        .font(.system(size: 19, weight: .medium))
                    Text("设置")
                        .font(.system(size: 12, weight: .medium))
                }
                .foregroundStyle(theme.palette.onSurfaceVariant)
                .frame(width: 68, height: 60)
            }
            .buttonStyle(.plain)
            .accessibilityLabel("设置")
            .padding(.bottom, 16)
        }
        .frame(width: DesignTokens.wideRailWidth)
        .frame(maxHeight: .infinity)
        .background(theme.palette.surfaceContainerLow)
    }
}
