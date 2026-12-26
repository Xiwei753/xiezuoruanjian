import SwiftUI

/// 宽屏星图首页：对应鸿蒙 WideStarMapHome 的书封网格，点开后在内容区查看星图详情。
struct WideStarMapView: View {
    @EnvironmentObject private var app: AppModel
    @Environment(\.appTheme) private var theme
    @ObservedObject var store: StarMapStore
    @Binding var selected: StarMapRef?

    @State private var prompt: NamePromptRequest?

    private var hasQuery: Bool {
        !store.searchText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
    }

    var body: some View {
        ZStack {
            if let selectedRef = selected {
                detail(selectedRef)
            } else {
                home
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .background(theme.palette.background.ignoresSafeArea())
        .task {
            guard let core = app.core else { return }
            await store.load(core: core)
        }
        .onChange(of: store.starmaps.map(\.starmapId)) { _, _ in
            guard let current = selected else { return }
            if !store.starmaps.contains(where: { $0.starmapId == current.id }) {
                selected = nil
            }
        }
        .sheet(item: $prompt) { request in
            NameEntrySheet(request: request)
        }
    }

    // MARK: - 首页

    private var home: some View {
        GeometryReader { proxy in
            let layout = WideCoverGridLayout(width: proxy.size.width)
            ZStack {
                if store.isLoading && store.starmaps.isEmpty {
                    ProgressView("正在读取星图…")
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                } else if let error = store.errorMessage, store.starmaps.isEmpty {
                    ErrorBanner(message: error, retryTitle: "重试") {
                        guard let core = app.core else { return }
                        Task { @MainActor in await store.refresh(core: core) }
                    }
                    .padding(.horizontal, layout.horizontalPadding + 12)
                    .padding(.top, layout.verticalPadding)
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
                } else if store.starmaps.isEmpty {
                    EmptyStateView(
                        systemImage: "sparkles",
                        title: "暂无星图",
                        message: "从一个节点开始，把故事里的人物、事件和线索连成一张图。",
                        actionTitle: "创建第一个星图",
                        action: { prompt = makeCreateRequest() }
                    )
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                } else {
                    ScrollView {
                        VStack(alignment: .leading, spacing: 14) {
                            if let error = store.errorMessage {
                                ErrorBanner(message: error, retryTitle: "重试") {
                                    guard let core = app.core else { return }
                                    Task { @MainActor in await store.refresh(core: core) }
                                }
                                .padding(.horizontal, layout.horizontalPadding)
                            }
                            if store.filteredStarmaps.isEmpty && hasQuery {
                                EmptyStateView(
                                    systemImage: "magnifyingglass",
                                    title: "没有匹配的星图",
                                    message: "换个关键词试试。",
                                    actionTitle: "清空搜索",
                                    action: { store.searchText = "" }
                                )
                                .frame(maxWidth: .infinity)
                                .padding(.top, 48)
                            } else {
                                LazyVGrid(columns: layout.columns, alignment: .leading, spacing: layout.gap) {
                                    ForEach(store.filteredStarmaps, id: \.starmapId) { meta in
                                        WideStarMapCoverCard(meta: meta) {
                                            selected = StarMapRef(id: meta.starmapId, title: meta.title)
                                        }
                                    }
                                    if !hasQuery {
                                        WideCreateCoverCard(accessibilityLabel: "新建星图") {
                                            prompt = makeCreateRequest()
                                        }
                                    }
                                }
                                .padding(.horizontal, layout.horizontalPadding)
                            }
                        }
                        .padding(.top, layout.verticalPadding)
                        .padding(.bottom, layout.verticalPadding)
                        .frame(maxWidth: proxy.size.width)
                    }
                }
            }
        }
    }

    // MARK: - 详情

    private func detail(_ ref: StarMapRef) -> some View {
        let meta = store.starmaps.first(where: { $0.starmapId == ref.id })
        return VStack(alignment: .leading, spacing: 12) {
            if let description = meta?.description, !description.isEmpty {
                Text(description)
                    .font(.system(size: 13))
                    .foregroundStyle(theme.palette.onSurfaceVariant)
                    .lineLimit(2)
            }
            StarMapGraphPanel(
                store: store,
                ref: ref,
                meta: meta,
                showHeader: false
            )
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
        .padding(24)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .background(theme.palette.background.ignoresSafeArea())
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

/// 宽屏星图书封：比例、折角与排版和作品书封共用同一口径。
private struct WideStarMapCoverCard: View {
    @Environment(\.appTheme) private var theme
    let meta: StarMapMetaDto
    let onOpen: () -> Void

    var body: some View {
        Button(action: onOpen) {
            GeometryReader { proxy in
                let width = proxy.size.width
                ZStack(alignment: .topTrailing) {
                    VStack(spacing: 0) {
                        HStack {
                            Text(meta.title)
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
                            if !meta.description.isEmpty {
                                Text(meta.description)
                                    .font(.system(size: 12))
                                    .foregroundStyle(theme.palette.onSurfaceVariant)
                                    .lineLimit(2)
                                    .frame(maxWidth: .infinity, alignment: .leading)
                            }
                            Spacer(minLength: 4)
                            Text(WideCoverMetrics.formatEditedAt(timestampMs: meta.updatedAt))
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
        .accessibilityLabel(meta.title)
    }
}
