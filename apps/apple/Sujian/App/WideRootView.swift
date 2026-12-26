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

/// 宽屏应用外壳：对应鸿蒙 WideAppShell，左侧固定一级导航 + 右侧顶栏/页面画布。
/// 写作页整个隐藏外壳；设置作为覆盖在页面上的浮层，不切换底层页面状态。
struct WideRootView: View {
    @EnvironmentObject private var app: AppModel
    @Environment(\.appTheme) private var theme

    @StateObject private var projects = ProjectStore()
    @StateObject private var workspace = WorkspaceStore()
    @StateObject private var starMaps = StarMapStore()
    @StateObject private var stats = StatsStore()

    @State private var section: WideSection = .projects
    @State private var openProject: ProjectRef?
    @State private var selectedStarMap: StarMapRef?
    @State private var openError: String?
    @State private var isOpeningProject = false
    @State private var showSettings = false

    private var isWriting: Bool {
        section == .projects && openProject != nil
    }

    var body: some View {
        ZStack {
            HStack(spacing: 0) {
                if !isWriting {
                    WidePrimaryRail(
                        selection: section,
                        onSelect: switchSection
                    )
                    Rectangle()
                        .fill(theme.palette.outlineVariant.opacity(0.35))
                        .frame(width: 1)
                }

                VStack(spacing: 0) {
                    if !isWriting {
                        WideTopActions(
                            section: section,
                            projectSearch: $projects.searchText,
                            starMapSearch: $starMaps.searchText,
                            showBack: section == .starmap && selectedStarMap != nil,
                            leadingTitle: selectedStarMap?.title ?? "",
                            onBack: { selectedStarMap = nil },
                            onRefresh: refreshCurrent,
                            onOpenSettings: { showSettings = true }
                        )
                    }
                    content
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                }
            }

            if showSettings {
                WideSettingsOverlayView(onClose: { showSettings = false })
                    .transition(.opacity)
                    .zIndex(10)
            }
        }
        .background(theme.palette.background.ignoresSafeArea())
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
                WideWritingWorkbench(
                    project: project,
                    workspace: workspace,
                    onBack: {
                        openProject = nil
                        openError = nil
                        if let core = app.core {
                            Task { @MainActor in await projects.refresh(core: core) }
                        }
                    },
                    onOpenSettings: { showSettings = true }
                )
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
            WideStarMapView(store: starMaps, selected: $selectedStarMap)
        case .stats:
            WideStatsView(store: stats)
        }
    }

    private func switchSection(_ target: WideSection) {
        guard target != section else { return }
        openProject = nil
        selectedStarMap = nil
        openError = nil
        section = target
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

    private func refreshCurrent() {
        guard let core = app.core else { return }
        Task { @MainActor in
            switch section {
            case .projects:
                await projects.refresh(core: core)
            case .starmap:
                if let selectedStarMap {
                    await starMaps.loadGraph(core: core, starmapId: selectedStarMap.id)
                } else {
                    await starMaps.refresh(core: core)
                }
            case .stats:
                await stats.refresh(core: core)
            }
        }
    }
}

private struct WidePrimaryRail: View {
    @Environment(\.appTheme) private var theme
    let selection: WideSection
    let onSelect: (WideSection) -> Void

    var body: some View {
        VStack(spacing: 0) {
            HStack {
                Text("素笺")
                    .font(.system(size: 24, weight: .bold, design: .serif))
                    .foregroundStyle(theme.palette.onSurface)
                Spacer()
            }
            .padding(.horizontal, 20)
            .frame(height: DesignTokens.wideTopBarHeight)
            .overlay(alignment: .bottom) {
                Rectangle()
                    .fill(theme.palette.outlineVariant.opacity(0.35))
                    .frame(height: 1)
            }

            VStack(spacing: 4) {
                ForEach(WideSection.allCases) { item in
                    Button {
                        onSelect(item)
                    } label: {
                        HStack(spacing: 10) {
                            RoundedRectangle(cornerRadius: 2, style: .continuous)
                                .fill(selection == item ? theme.palette.primary : Color.clear)
                                .frame(width: 3, height: 22)
                            Image(systemName: item.systemImage)
                                .font(.system(size: 17, weight: .medium))
                                .foregroundStyle(selection == item ? theme.palette.primary : theme.palette.onSurfaceVariant)
                                .frame(width: 20, height: 20)
                            Text(item.title)
                                .font(.system(size: 16, weight: selection == item ? .medium : .regular))
                                .foregroundStyle(selection == item ? theme.palette.onSurface : theme.palette.onSurfaceVariant)
                            Spacer(minLength: 0)
                        }
                        .padding(.leading, 9)
                        .padding(.trailing, 12)
                        .frame(height: 44)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .background(
                            RoundedRectangle(cornerRadius: DesignTokens.radiusSm, style: .continuous)
                                .fill(selection == item ? theme.palette.secondaryContainer : Color.clear)
                        )
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel(item.title)
                    .accessibilityAddTraits(selection == item ? .isSelected : [])
                }
                Spacer()
            }
            .padding(.horizontal, 12)
            .padding(.top, 12)
            .padding(.bottom, 16)
        }
        .frame(width: DesignTokens.wideRailWidth)
        .frame(maxHeight: .infinity)
        .background(theme.palette.surfaceContainerLow)
    }
}

private struct WideTopActions: View {
    @Environment(\.appTheme) private var theme
    let section: WideSection
    @Binding var projectSearch: String
    @Binding var starMapSearch: String
    let showBack: Bool
    let leadingTitle: String
    let onBack: () -> Void
    let onRefresh: () -> Void
    let onOpenSettings: () -> Void

    var body: some View {
        HStack(spacing: 8) {
            if showBack {
                Button(action: onBack) {
                    Image(systemName: "chevron.left")
                        .font(.system(size: 17, weight: .semibold))
                        .foregroundStyle(theme.palette.onSurface)
                        .frame(width: 36, height: 36)
                        .background(
                            Circle()
                                .fill(theme.palette.surfaceContainer)
                        )
                }
                .buttonStyle(.plain)
                .accessibilityLabel("返回星图")

                if !leadingTitle.isEmpty {
                    Text(leadingTitle)
                        .font(.system(size: 20, weight: .semibold, design: .serif))
                        .foregroundStyle(theme.palette.onSurface)
                        .lineLimit(1)
                }
            }

            Spacer(minLength: 12)

            if section == .projects && !showBack {
                SearchFieldView(text: $projectSearch, placeholder: "搜索作品")
                    .frame(width: 260)
            } else if section == .starmap && !showBack {
                SearchFieldView(text: $starMapSearch, placeholder: "搜索星图")
                    .frame(width: 260)
            }

            topActionButton(title: "刷新", systemImage: "arrow.clockwise", action: onRefresh)
            topActionButton(title: "设置", systemImage: "gearshape", action: onOpenSettings)
        }
        .padding(.horizontal, 24)
        .frame(height: DesignTokens.wideTopBarHeight)
        .background(theme.palette.surfaceContainerLow)
        .overlay(alignment: .bottom) {
            Rectangle()
                .fill(theme.palette.outlineVariant.opacity(0.35))
                .frame(height: 1)
        }
    }

    private func topActionButton(
        title: String,
        systemImage: String,
        action: @escaping () -> Void
    ) -> some View {
        Button(action: action) {
            HStack(spacing: 6) {
                Image(systemName: systemImage)
                    .font(.system(size: 13, weight: .medium))
                Text(title)
                    .font(.system(size: 14, weight: .medium))
            }
            .foregroundStyle(theme.palette.onSurface)
            .padding(.horizontal, 10)
            .frame(height: 36)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(title)
    }
}
