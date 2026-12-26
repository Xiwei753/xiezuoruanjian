import SwiftUI

struct WideStarMapView: View {
    @EnvironmentObject private var app: AppModel
    @Environment(\.appTheme) private var theme
    @ObservedObject var store: StarMapStore

    @State private var selected: StarMapRef?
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
        VStack(spacing: 0) {
            header
            Divider().overlay(theme.palette.outlineVariant.opacity(0.35))
            HStack(spacing: 0) {
                sidebar
                    .frame(width: 320)
                Rectangle()
                    .fill(theme.palette.outlineVariant.opacity(0.35))
                    .frame(width: 1)
                detailArea
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                    .padding(24)
            }
        }
        .background(theme.palette.background.ignoresSafeArea())
        .task {
            guard let core = app.core else { return }
            await store.load(core: core)
            ensureSelection()
        }
        .onChange(of: store.starmaps.map(\.starmapId)) { _, _ in
            ensureSelection()
        }
        .sheet(item: $prompt) { request in
            NameEntrySheet(request: request)
        }
    }

    private var header: some View {
        HStack(alignment: .firstTextBaseline) {
            VStack(alignment: .leading, spacing: 6) {
                Text("星图")
                    .font(.system(size: DesignTokens.pageTitleWide, weight: .semibold, design: .serif))
                    .foregroundStyle(theme.palette.onBackground)
                Text("共 \(store.starmaps.count) 张根星图")
                    .font(.system(size: 13))
                    .foregroundStyle(theme.palette.onSurfaceVariant)
            }
            Spacer()
            Button {
                prompt = makeCreateRequest()
            } label: {
                Label("新建星图", systemImage: "plus")
            }
            .buttonStyle(.borderedProminent)
            .tint(theme.palette.primary)
        }
        .padding(.horizontal, DesignTokens.pagePaddingWide)
        .padding(.top, 28)
        .padding(.bottom, 18)
    }

    private var sidebar: some View {
        VStack(spacing: 0) {
            SearchFieldView(text: $searchText, placeholder: "搜索星图")
                .padding(.horizontal, 14)
                .padding(.vertical, 12)
            if let error = store.errorMessage, store.starmaps.isEmpty {
                ErrorBanner(message: error, retryTitle: "重试") {
                    guard let core = app.core else { return }
                    Task { @MainActor in await store.refresh(core: core) }
                }
                .padding(.horizontal, 12)
            }
            if store.isLoading && store.starmaps.isEmpty {
                Spacer()
                ProgressView("正在读取星图…")
                Spacer()
            } else if store.starmaps.isEmpty {
                Spacer()
                EmptyStateView(
                    systemImage: "sparkles",
                    title: "还没有星图",
                    message: "创建一张星图，整理人物、地点与设定之间的关系。",
                    actionTitle: "新建星图",
                    action: { prompt = makeCreateRequest() }
                )
                Spacer()
            } else {
                ScrollView {
                    VStack(spacing: 8) {
                        if filtered.isEmpty {
                            EmptyStateView(
                                systemImage: "magnifyingglass",
                                title: "没有匹配的星图",
                                message: "换个关键词试试。"
                            )
                            .padding(.top, 30)
                        } else {
                            ForEach(filtered, id: \.starmapId) { meta in
                                let ref = StarMapRef(id: meta.starmapId, title: meta.title)
                                let isSelected = selected?.id == meta.starmapId
                                Button {
                                    selected = ref
                                } label: {
                                    HStack(alignment: .top, spacing: 10) {
                                        RoundedRectangle(cornerRadius: 3, style: .continuous)
                                            .fill(Color(hex: meta.accentColor, fallback: theme.palette.primary))
                                            .frame(width: 4, height: 36)
                                        VStack(alignment: .leading, spacing: 3) {
                                            Text(meta.title)
                                                .font(.system(size: 14, weight: .semibold, design: .serif))
                                                .foregroundStyle(theme.palette.onSurface)
                                                .lineLimit(2)
                                            if !meta.description.isEmpty {
                                                Text(meta.description)
                                                    .font(.system(size: 12))
                                                    .foregroundStyle(theme.palette.onSurfaceVariant)
                                                    .lineLimit(2)
                                            }
                                        }
                                        Spacer(minLength: 0)
                                    }
                                    .padding(10)
                                    .frame(maxWidth: .infinity, alignment: .leading)
                                    .background(
                                        RoundedRectangle(cornerRadius: DesignTokens.radiusMd, style: .continuous)
                                            .fill(isSelected ? theme.palette.secondaryContainer : theme.palette.cardFill)
                                    )
                                    .overlay(
                                        RoundedRectangle(cornerRadius: DesignTokens.radiusMd, style: .continuous)
                                            .stroke(theme.palette.outlineVariant.opacity(0.3), lineWidth: 1)
                                    )
                                    .contentShape(Rectangle())
                                }
                                .buttonStyle(.plain)
                            }
                        }
                    }
                    .padding(12)
                }
            }
        }
        .background(theme.palette.surfaceContainerLow)
    }

    @ViewBuilder
    private var detailArea: some View {
        if let selected {
            StarMapGraphPanel(
                store: store,
                ref: selected,
                meta: store.starmaps.first(where: { $0.starmapId == selected.id })
            )
        } else {
            EmptyStateView(
                systemImage: "sparkles",
                title: "选择星图",
                message: "从左侧选择一张星图查看节点结构。"
            )
        }
    }

    private func ensureSelection() {
        if let selected, store.starmaps.contains(where: { $0.starmapId == selected.id }) {
            return
        }
        if let first = store.starmaps.first {
            selected = StarMapRef(id: first.starmapId, title: first.title)
        } else {
            selected = nil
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
