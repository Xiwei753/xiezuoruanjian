import SwiftUI

struct CompactStarMapStack: View {
    @EnvironmentObject private var app: AppModel
    @Environment(\.appTheme) private var theme
    @ObservedObject var store: StarMapStore
    let onOpenSettings: () -> Void

    @State private var searchText = ""
    @State private var prompt: NamePromptRequest?

    private var filtered: [StarMapMetaDto] {
        let query = searchText.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !query.isEmpty else { return store.starmaps }
        return store.starmaps.filter {
            $0.title.localizedCaseInsensitiveContains(query) ||
                $0.description.localizedCaseInsensitiveContains(query)
        }
    }

    var body: some View {
        NavigationStack {
            ZStack(alignment: .bottomTrailing) {
                ScrollView {
                    VStack(alignment: .leading, spacing: 16) {
                        SearchFieldView(text: $searchText, placeholder: "搜索星图")
                        if let error = store.errorMessage, store.starmaps.isEmpty {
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
                PrimaryFabButton(accessibilityText: "新建星图") {
                    prompt = makeCreateRequest()
                }
                .padding(.trailing, 20)
                .padding(.bottom, DesignTokens.floatingBarBottomMargin)
            }
            .background(theme.palette.background.ignoresSafeArea())
            .navigationTitle("星图")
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
            .navigationDestination(for: StarMapRef.self) { ref in
                CompactStarMapDetailView(store: store, ref: ref)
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
        }
    }

    @ViewBuilder
    private var content: some View {
        if store.isLoading && store.starmaps.isEmpty {
            ProgressView("正在读取星图…")
                .frame(maxWidth: .infinity)
                .padding(.top, 80)
        } else if store.starmaps.isEmpty {
            EmptyStateView(
                systemImage: "sparkles",
                title: "还没有星图",
                message: "创建一张星图，整理人物、地点与设定之间的关系。",
                actionTitle: "新建星图",
                action: { prompt = makeCreateRequest() }
            )
            .padding(.top, 40)
        } else if filtered.isEmpty {
            EmptyStateView(
                systemImage: "magnifyingglass",
                title: "没有匹配的星图",
                message: "换个关键词试试。",
                actionTitle: "清空搜索",
                action: { searchText = "" }
            )
            .padding(.top, 40)
        } else {
            LazyVStack(spacing: 12) {
                ForEach(filtered, id: \.starmapId) { meta in
                    NavigationLink(value: StarMapRef(id: meta.starmapId, title: meta.title)) {
                        CompactStarMapRow(meta: meta)
                    }
                    .buttonStyle(.plain)
                }
            }
        }
    }

    private func makeCreateRequest() -> NamePromptRequest {
        NamePromptRequest(
            title: "新建星图",
            placeholder: "星图名称",
            initialValue: "",
            confirmTitle: "创建"
        ) { title in
            guard let core = app.core else { return }
            Task { @MainActor in
                _ = await store.create(core: core, title: title)
            }
        }
    }
}

private struct CompactStarMapRow: View {
    @Environment(\.appTheme) private var theme
    let meta: StarMapMetaDto

    var body: some View {
        HStack(alignment: .top, spacing: 12) {
            RoundedRectangle(cornerRadius: 8, style: .continuous)
                .fill(Color(hex: meta.accentColor, fallback: theme.palette.primary))
                .frame(width: 6, height: 48)
            VStack(alignment: .leading, spacing: 6) {
                HStack(alignment: .firstTextBaseline) {
                    Text(meta.title)
                        .font(.system(size: 17, weight: .semibold, design: .serif))
                        .foregroundStyle(theme.palette.onSurface)
                        .lineLimit(2)
                    Spacer(minLength: 8)
                    Image(systemName: "chevron.right")
                        .font(.system(size: 12, weight: .semibold))
                        .foregroundStyle(theme.palette.outline)
                }
                if !meta.description.isEmpty {
                    Text(meta.description)
                        .font(.system(size: 13))
                        .foregroundStyle(theme.palette.onSurfaceVariant)
                        .lineLimit(2)
                }
                if let projectId = meta.projectId, !projectId.isEmpty {
                    PillLabel(text: "关联作品")
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .cardSurface(theme)
    }
}

private struct CompactStarMapDetailView: View {
    @Environment(\.appTheme) private var theme
    @ObservedObject var store: StarMapStore
    let ref: StarMapRef

    var body: some View {
        StarMapGraphPanel(
            store: store,
            ref: ref,
            meta: store.starmaps.first(where: { $0.starmapId == ref.id })
        )
        .padding(.horizontal, DesignTokens.pagePaddingCompact)
        .padding(.top, 8)
        .padding(.bottom, 16)
        .background(theme.palette.background.ignoresSafeArea())
        .navigationTitle(ref.title)
    }
}
