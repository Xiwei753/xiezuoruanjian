import SwiftUI

/// 宽屏作品首页：对应鸿蒙 WideProjectHome，只有等分列书封网格，不含页内标题、统计区与 FAB。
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

    var body: some View {
        GeometryReader { proxy in
            let layout = WideCoverGridLayout(width: proxy.size.width)
            ZStack {
                ScrollView {
                    VStack(alignment: .leading, spacing: 14) {
                        if let error = store.errorMessage ?? openError {
                            ErrorBanner(message: error, retryTitle: store.errorMessage != nil ? "重试" : nil) {
                                guard let core = app.core else { return }
                                Task { @MainActor in await store.refresh(core: core) }
                            }
                            .padding(.horizontal, layout.horizontalPadding + 12)
                            .padding(.top, layout.verticalPadding)
                        }
                        content(layout: layout, containerWidth: proxy.size.width)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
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

    @ViewBuilder
    private func content(layout: WideCoverGridLayout, containerWidth: CGFloat) -> some View {
        let hasQuery = !store.searchText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        if store.filteredSummaries.isEmpty && !store.summaries.isEmpty && hasQuery {
            EmptyStateView(
                systemImage: "magnifyingglass",
                title: "没有匹配的作品",
                message: "换个关键词试试。",
                actionTitle: "清空搜索",
                action: { store.searchText = "" }
            )
            .frame(maxWidth: .infinity)
            .padding(.top, 48)
        } else {
            LazyVGrid(columns: layout.columns, alignment: .leading, spacing: layout.gap) {
                ForEach(store.filteredSummaries, id: \.id) { summary in
                    WideProjectCoverCard(
                        summary: summary,
                        onOpen: { onOpenProject(summary) },
                        onRename: { prompt = makeRenameRequest(summary) },
                        onDelete: { deleteTarget = summary }
                    )
                }
                if !hasQuery {
                    WideCreateCoverCard(accessibilityLabel: "新建作品") {
                        prompt = makeCreateRequest()
                    }
                }
            }
            .padding(.horizontal, layout.horizontalPadding)
            .padding(.top, layout.verticalPadding)
            .padding(.bottom, layout.verticalPadding)
            .frame(maxWidth: containerWidth)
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

/// 宽屏书封：与鸿蒙 WideProjectCoverCard 对齐，右上折角 + 书名 + 卷章 + 字数 + 更新时间。
private struct WideProjectCoverCard: View {
    @Environment(\.appTheme) private var theme
    let summary: ProjectSummaryDto
    let onOpen: () -> Void
    let onRename: () -> Void
    let onDelete: () -> Void

    var body: some View {
        Button(action: onOpen) {
            GeometryReader { proxy in
                let width = proxy.size.width
                ZStack(alignment: .topTrailing) {
                    VStack(spacing: 0) {
                        HStack {
                            Text(summary.title)
                                .font(.system(size: 15, weight: .medium))
                                .foregroundStyle(theme.palette.onSurface)
                                .lineLimit(2)
                                .multilineTextAlignment(.leading)
                            Spacer(minLength: 0)
                        }
                        .padding(.leading, width * WideCoverMetrics.horizontalPaddingRatio)
                        .padding(.trailing, width * WideCoverMetrics.headerTrailingPaddingRatio)
                        .padding(.vertical, width * WideCoverMetrics.verticalPaddingRatio)
                        .frame(maxWidth: .infinity, alignment: .leading)

                        Rectangle()
                            .fill(theme.palette.surfaceContainer)
                            .frame(height: 1)

                        VStack(alignment: .leading, spacing: 0) {
                            Text("\(summary.volumeCount)卷 \(summary.chapterCount)章")
                                .font(.system(size: 12))
                                .foregroundStyle(theme.palette.onSurfaceVariant)
                                .frame(maxWidth: .infinity, alignment: .leading)
                            Spacer(minLength: 4)
                            Text(WideCoverMetrics.formatWordCount(summary.totalWordCount))
                                .font(.system(size: 13, weight: .medium))
                                .foregroundStyle(theme.palette.onSurface)
                                .frame(maxWidth: .infinity, alignment: .trailing)
                            Text(WideCoverMetrics.formatEditedAt(isoString: summary.updatedAt))
                                .font(.system(size: 11))
                                .foregroundStyle(theme.palette.onSurfaceVariant)
                                .lineLimit(1)
                                .frame(maxWidth: .infinity, alignment: .leading)
                                .padding(.top, 4)
                        }
                        .padding(.leading, width * WideCoverMetrics.horizontalPaddingRatio)
                        .padding(.trailing, width * WideCoverMetrics.horizontalPaddingRatio)
                        .padding(.top, width * WideCoverMetrics.verticalPaddingRatio)
                        .padding(.bottom, width * WideCoverMetrics.bodyBottomPaddingRatio)
                        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
                    }
                    .frame(width: proxy.size.width, height: proxy.size.height, alignment: .topLeading)

                    WideCoverFoldCorner(cardWidth: width)
                }
                .frame(width: proxy.size.width, height: proxy.size.height)
            }
            .aspectRatio(WideCoverMetrics.aspectRatio, contentMode: .fit)
        }
        .buttonStyle(.plain)
        .background(
            RoundedRectangle(cornerRadius: DesignTokens.cardRadius, style: .continuous)
                .fill(theme.palette.surfaceContainerLowest)
        )
        .clipShape(RoundedRectangle(cornerRadius: DesignTokens.cardRadius, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: DesignTokens.cardRadius, style: .continuous)
                .stroke(theme.palette.outlineVariant.opacity(0.3), lineWidth: 1)
        )
        .shadow(color: Color.black.opacity(0.10), radius: 6, x: 0, y: 2)
        .contentShape(RoundedRectangle(cornerRadius: DesignTokens.cardRadius, style: .continuous))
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
        .accessibilityLabel("\(summary.title)，\(summary.volumeCount)卷 \(summary.chapterCount)章")
    }
}
