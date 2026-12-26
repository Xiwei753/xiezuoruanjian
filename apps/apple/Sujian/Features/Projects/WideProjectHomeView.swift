import SwiftUI

struct WideProjectHomeView: View {
    @EnvironmentObject private var app: AppModel
    @Environment(\.appTheme) private var theme
    @ObservedObject var store: ProjectStore
    let isOpeningProject: Bool
    let openError: String?
    let onOpenProject: (ProjectSummaryDto) -> Void

    @State private var prompt: NamePromptRequest?
    @State private var deleteTarget: ProjectSummaryDto?

    private var deleteAlertBinding: Binding<Bool> {
        Binding(
            get: { deleteTarget != nil },
            set: { newValue in
                if !newValue { deleteTarget = nil }
            }
        )
    }

    private var totalWordCount: UInt64 {
        store.summaries.reduce(UInt64(0)) { $0 + UInt64($1.totalWordCount) }
    }

    var body: some View {
        ZStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 20) {
                    header
                    if let error = store.errorMessage ?? openError {
                        ErrorBanner(message: error, retryTitle: store.errorMessage != nil ? "重试" : nil) {
                            guard let core = app.core else { return }
                            Task { @MainActor in await store.refresh(core: core) }
                        }
                    }
                    content
                }
                .padding(.horizontal, DesignTokens.pagePaddingWide)
                .padding(.top, 28)
                .padding(.bottom, 40)
            }
            if isOpeningProject || (store.isLoading && store.summaries.isEmpty) {
                Color.black.opacity(0.04)
                    .ignoresSafeArea()
                ProgressView("正在读取作品…")
                    .padding(20)
                    .background(
                        RoundedRectangle(cornerRadius: DesignTokens.radiusMd, style: .continuous)
                            .fill(theme.palette.surfaceContainerHigh)
                    )
            }
        }
        .background(theme.palette.background.ignoresSafeArea())
        .task {
            guard let core = app.core else { return }
            await store.load(core: core)
        }
        .sheet(item: $prompt) { request in
            NameEntrySheet(request: request)
        }
        .alert("删除作品？", isPresented: deleteAlertBinding) {
            Button("删除", role: .destructive) {
                guard let summary = deleteTarget, let core = app.core else {
                    deleteTarget = nil
                    return
                }
                deleteTarget = nil
                Task { @MainActor in
                    _ = await store.delete(core: core, projectId: summary.id)
                }
            }
            Button("取消", role: .cancel) {
                deleteTarget = nil
            }
        } message: {
            Text("将删除《\(deleteTarget?.title ?? "")》，此操作不可撤销。")
        }
    }

    private var header: some View {
        VStack(alignment: .leading, spacing: 16) {
            HStack(alignment: .firstTextBaseline) {
                VStack(alignment: .leading, spacing: 6) {
                    Text("作品")
                        .font(.system(size: DesignTokens.pageTitleWide, weight: .semibold, design: .serif))
                        .foregroundStyle(theme.palette.onBackground)
                    Text("共 \(store.summaries.count) 部作品 · 总计 \(DisplayFormatters.compactNumber(totalWordCount)) 字")
                        .font(.system(size: 13))
                        .foregroundStyle(theme.palette.onSurfaceVariant)
                }
                Spacer()
                SearchFieldView(text: $store.searchText, placeholder: "搜索作品")
                    .frame(width: 260)
            }
        }
    }

    @ViewBuilder
    private var content: some View {
        if store.summaries.isEmpty && !store.isLoading {
            EmptyStateView(
                systemImage: "book.closed",
                title: "还没有作品",
                message: "点击下方卡片新建作品，或从其他设备同步已有作品。",
                actionTitle: "新建作品",
                action: { prompt = makeCreateRequest() }
            )
            .padding(.top, 40)
        } else if store.filteredSummaries.isEmpty && !store.summaries.isEmpty {
            EmptyStateView(
                systemImage: "magnifyingglass",
                title: "没有匹配的作品",
                message: "换个关键词试试。",
                actionTitle: "清空搜索",
                action: { store.searchText = "" }
            )
            .padding(.top, 40)
        } else {
            let columns = [
                GridItem(.adaptive(minimum: DesignTokens.projectCardMinWidth), spacing: 16, alignment: .top)
            ]
            LazyVGrid(columns: columns, alignment: .leading, spacing: 16) {
                ForEach(store.filteredSummaries, id: \.id) { summary in
                    WideProjectCoverCard(
                        summary: summary,
                        onOpen: { onOpenProject(summary) },
                        onRename: { prompt = makeRenameRequest(summary) },
                        onDelete: { deleteTarget = summary }
                    )
                }
                if store.searchText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                    WideAddProjectCard {
                        prompt = makeCreateRequest()
                    }
                }
            }
        }
    }

    private func makeCreateRequest() -> NamePromptRequest {
        NamePromptRequest(
            title: "新建作品",
            placeholder: "作品名称",
            initialValue: "",
            confirmTitle: "创建"
        ) { title in
            guard let core = app.core else { return }
            Task { @MainActor in
                _ = await store.create(core: core, title: title)
            }
        }
    }

    private func makeRenameRequest(_ summary: ProjectSummaryDto) -> NamePromptRequest {
        NamePromptRequest(
            title: "重命名作品",
            placeholder: "作品名称",
            initialValue: summary.title,
            confirmTitle: "保存"
        ) { title in
            guard let core = app.core else { return }
            Task { @MainActor in
                _ = await store.rename(core: core, projectId: summary.id, newTitle: title)
            }
        }
    }
}

private struct WideProjectCoverCard: View {
    @Environment(\.appTheme) private var theme
    let summary: ProjectSummaryDto
    let onOpen: () -> Void
    let onRename: () -> Void
    let onDelete: () -> Void

    var body: some View {
        ZStack(alignment: .topTrailing) {
            Button(action: onOpen) {
                VStack(alignment: .leading, spacing: 0) {
                    Spacer(minLength: 0)
                    VStack(alignment: .leading, spacing: 12) {
                        Text(summary.title)
                            .font(.system(size: 20, weight: .semibold, design: .serif))
                            .foregroundStyle(theme.palette.onPrimaryContainer)
                            .lineLimit(2)
                            .multilineTextAlignment(.leading)
                        HStack(spacing: 6) {
                            Image(systemName: "character.book.closed")
                                .font(.system(size: 12))
                            Text("\(DisplayFormatters.compactNumber(summary.totalWordCount)) 字")
                            Text("·")
                            Text("\(summary.volumeCount) 卷 \(summary.chapterCount) 章")
                        }
                        .font(.system(size: 12))
                        .foregroundStyle(theme.palette.onPrimaryContainer.opacity(0.78))
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
                .padding(16)
                .frame(maxWidth: .infinity, minHeight: 210, alignment: .bottomLeading)
                .background(
                    RoundedRectangle(cornerRadius: DesignTokens.cardRadius, style: .continuous)
                        .fill(
                            LinearGradient(
                                colors: [
                                    theme.palette.primaryContainer,
                                    theme.palette.secondaryContainer
                                ],
                                startPoint: .topLeading,
                                endPoint: .bottomTrailing
                            )
                        )
                )
                .overlay(
                    RoundedRectangle(cornerRadius: DesignTokens.cardRadius, style: .continuous)
                        .stroke(theme.palette.outlineVariant.opacity(0.35), lineWidth: 1)
                )
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)

            Menu {
                Button {
                    onRename()
                } label: {
                    Label("重命名", systemImage: "pencil")
                }
                Button(role: .destructive) {
                    onDelete()
                } label: {
                    Label("删除", systemImage: "trash")
                }
            } label: {
                Image(systemName: "ellipsis")
                    .font(.system(size: 14, weight: .semibold))
                    .foregroundStyle(theme.palette.onPrimaryContainer)
                    .frame(width: 30, height: 30)
                    .background(
                        Circle()
                            .fill(theme.palette.surfaceContainerLowest.opacity(0.55))
                    )
                    .contentShape(Rectangle())
            }
            .padding(10)
            .accessibilityLabel("作品操作")
        }
        .contextMenu {
            Button {
                onRename()
            } label: {
                Label("重命名", systemImage: "pencil")
            }
            Button(role: .destructive) {
                onDelete()
            } label: {
                Label("删除", systemImage: "trash")
            }
        }
    }
}

private struct WideAddProjectCard: View {
    @Environment(\.appTheme) private var theme
    @EnvironmentObject private var handdrawn: HanddrawnThemeModel
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            VStack(spacing: 12) {
                if let frame = handdrawn.addIconFrame {
                    HanddrawnLiveIconView(
                        resourceId: "icon.add",
                        restFrame: frame,
                        animate: handdrawn.state.animationsEnabled,
                        iconSize: 34
                    )
                } else {
                    Image(systemName: "plus")
                        .font(.system(size: 28, weight: .medium))
                        .foregroundStyle(theme.palette.primary)
                }
                Text("新建作品")
                    .font(.system(size: 16, weight: .medium))
                    .foregroundStyle(theme.palette.onSurface)
            }
            .frame(maxWidth: .infinity, minHeight: 210)
            .background(
                RoundedRectangle(cornerRadius: DesignTokens.cardRadius, style: .continuous)
                    .fill(theme.palette.surfaceContainerLow.opacity(0.55))
            )
            .overlay(
                RoundedRectangle(cornerRadius: DesignTokens.cardRadius, style: .continuous)
                    .stroke(
                        theme.palette.outline,
                        style: StrokeStyle(lineWidth: 1.2, dash: [6, 5])
                    )
                    .opacity(0.55)
            )
        }
        .buttonStyle(.plain)
        .accessibilityLabel("新建作品")
    }
}
