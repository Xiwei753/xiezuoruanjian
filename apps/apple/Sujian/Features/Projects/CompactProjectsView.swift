import SwiftUI

struct CompactProjectsStack: View {
    @EnvironmentObject private var app: AppModel
    @Environment(\.appTheme) private var theme
    @ObservedObject var store: ProjectStore
    let onOpenSettings: () -> Void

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
        NavigationStack {
            ZStack(alignment: .bottomTrailing) {
                ScrollView {
                    VStack(alignment: .leading, spacing: 16) {
                        SearchFieldView(text: $store.searchText, placeholder: "搜索作品")
                        if let error = store.errorMessage {
                            ErrorBanner(message: error, retryTitle: "重试") {
                                guard let core = app.core else { return }
                                Task { @MainActor in await store.refresh(core: core) }
                            }
                        }
                        content
                    }
                    .padding(.horizontal, DesignTokens.pagePaddingCompact)
                    .padding(.top, 4)
                    .padding(.bottom, DesignTokens.fabBottomInset)
                }
                PrimaryFabButton(accessibilityText: "新建作品") {
                    prompt = makeCreateRequest()
                }
                .padding(.trailing, 20)
                .padding(.bottom, DesignTokens.floatingBarBottomMargin)
            }
            .background(theme.palette.background.ignoresSafeArea())
            .navigationTitle("作品")
            .toolbar {
                ToolbarItem(placement: .primaryAction) {
                    Button {
                        onOpenSettings()
                    } label: {
                        Image(systemName: "gearshape")
                    }
                    .accessibilityLabel("设置")
                }
            }
            .navigationDestination(for: ProjectRef.self) { ref in
                CompactWorkspaceView(project: ref)
            }
            .task {
                guard let core = app.core else { return }
                await store.load(core: core)
            }
            .refreshable {
                guard let core = app.core else { return }
                await store.refresh(core: core)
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
    }

    @ViewBuilder
    private var content: some View {
        if store.isLoading && store.summaries.isEmpty {
            ProgressView("正在读取作品…")
                .frame(maxWidth: .infinity)
                .padding(.top, 80)
        } else if store.summaries.isEmpty {
            EmptyStateView(
                systemImage: "book.closed",
                title: "还没有作品",
                message: "点击右下角的加号，开始写下第一部作品。",
                actionTitle: "新建作品",
                action: { prompt = makeCreateRequest() }
            )
            .padding(.top, 40)
        } else if store.filteredSummaries.isEmpty {
            EmptyStateView(
                systemImage: "magnifyingglass",
                title: "没有匹配的作品",
                message: "换个关键词试试。",
                actionTitle: "清空搜索",
                action: { store.searchText = "" }
            )
            .padding(.top, 40)
        } else {
            LazyVStack(spacing: 12) {
                ForEach(store.filteredSummaries, id: \.id) { summary in
                    CompactProjectRow(
                        summary: summary,
                        onRename: { prompt = makeRenameRequest(summary) },
                        onDelete: { deleteTarget = summary }
                    )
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

private struct CompactProjectRow: View {
    @Environment(\.appTheme) private var theme
    let summary: ProjectSummaryDto
    let onRename: () -> Void
    let onDelete: () -> Void

    var body: some View {
        HStack(alignment: .top, spacing: 10) {
            NavigationLink(value: ProjectRef(id: summary.id, title: summary.title)) {
                VStack(alignment: .leading, spacing: 10) {
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        Text(summary.title)
                            .font(.system(size: DesignTokens.cardTitle, weight: .semibold, design: .serif))
                            .foregroundStyle(theme.palette.onSurface)
                            .lineLimit(2)
                            .multilineTextAlignment(.leading)
                        Spacer(minLength: 0)
                        Image(systemName: "chevron.right")
                            .font(.system(size: 12, weight: .semibold))
                            .foregroundStyle(theme.palette.outline)
                    }
                    HStack(spacing: 8) {
                        PillLabel(text: "\(DisplayFormatters.compactNumber(summary.totalWordCount)) 字")
                        PillLabel(text: "\(summary.volumeCount) 卷 · \(summary.chapterCount) 章")
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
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
                    .font(.system(size: 15, weight: .semibold))
                    .foregroundStyle(theme.palette.onSurfaceVariant)
                    .frame(width: 30, height: 30)
                    .contentShape(Rectangle())
            }
            .accessibilityLabel("作品操作")
        }
        .cardSurface(theme)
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
