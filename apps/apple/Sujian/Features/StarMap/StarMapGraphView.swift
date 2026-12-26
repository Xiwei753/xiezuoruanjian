import SwiftUI

/// 只读星图画布：按节点坐标自适应缩放到可用区域，显示节点与数量。
struct StarMapGraphView: View {
    @Environment(\.appTheme) private var theme
    let graph: StarMapGraphDto
    let accentColor: String

    private var accent: Color {
        Color(hex: accentColor, fallback: theme.palette.primary)
    }

    var body: some View {
        GeometryReader { proxy in
            ZStack {
                RoundedRectangle(cornerRadius: DesignTokens.cardRadius, style: .continuous)
                    .fill(theme.palette.surfaceContainerLowest)
                Canvas { context, size in
                    let spacing: CGFloat = 24
                    var x: CGFloat = spacing
                    while x < size.width {
                        var y: CGFloat = spacing
                        while y < size.height {
                            let rect = CGRect(x: x - 1, y: y - 1, width: 2, height: 2)
                            context.fill(Path(ellipseIn: rect), with: .color(theme.palette.outlineVariant.opacity(0.35)))
                            y += spacing
                        }
                        x += spacing
                    }
                }
                .clipShape(RoundedRectangle(cornerRadius: DesignTokens.cardRadius, style: .continuous))

                if graph.nodes.isEmpty {
                    EmptyStateView(
                        systemImage: "sparkles",
                        title: "这张星图还没有节点",
                        message: "节点、连线与嵌入内容会从 Core 同步读取；首版先提供只读星图浏览。"
                    )
                } else {
                    nodeLayer(size: proxy.size)
                }
            }
            .overlay(
                RoundedRectangle(cornerRadius: DesignTokens.cardRadius, style: .continuous)
                    .stroke(theme.palette.outlineVariant.opacity(0.35), lineWidth: 1)
            )
        }
    }

    private func nodeLayer(size: CGSize) -> some View {
        let positions = graph.nodes.map { $0.position }
        let minX = positions.map(\.x).min() ?? 0
        let maxX = positions.map(\.x).max() ?? 0
        let minY = positions.map(\.y).min() ?? 0
        let maxY = positions.map(\.y).max() ?? 0
        let spanX = max(maxX - minX, 1)
        let spanY = max(maxY - minY, 1)
        let padding: Double = 70
        let availableWidth = max(Double(size.width) - padding * 2, 80)
        let availableHeight = max(Double(size.height) - padding * 2, 80)
        let scale = min(availableWidth / spanX, availableHeight / spanY)
        let centerX = (minX + maxX) / 2
        let centerY = (minY + maxY) / 2
        return ZStack {
            ForEach(graph.nodes, id: \.id) { node in
                let x = Double(size.width) / 2 + (node.position.x - centerX) * scale
                let y = Double(size.height) / 2 + (node.position.y - centerY) * scale
                VStack(spacing: 4) {
                    Circle()
                        .fill(Color(hex: node.style.fillColor ?? accentColor, fallback: accent))
                        .frame(width: 30, height: 30)
                        .overlay(
                            Circle().stroke(theme.palette.surfaceContainerLowest, lineWidth: 2)
                        )
                        .shadow(color: Color.black.opacity(0.12), radius: 4, y: 2)
                    Text(node.title)
                        .font(.system(size: 11, weight: .medium))
                        .foregroundStyle(theme.palette.onSurface)
                        .lineLimit(1)
                        .padding(.horizontal, 6)
                        .padding(.vertical, 2)
                        .background(
                            Capsule(style: .continuous)
                                .fill(theme.palette.surfaceContainerHigh.opacity(0.9))
                        )
                        .frame(maxWidth: 96)
                }
                .position(x: CGFloat(x), y: CGFloat(y))
            }
        }
    }
}

struct StarMapGraphPanel: View {
    @EnvironmentObject private var app: AppModel
    @Environment(\.appTheme) private var theme
    @ObservedObject var store: StarMapStore
    let ref: StarMapRef
    let meta: StarMapMetaDto?
    var showHeader: Bool = true

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            if showHeader {
                HStack(alignment: .firstTextBaseline) {
                    VStack(alignment: .leading, spacing: 4) {
                        Text(meta?.title ?? ref.title)
                            .font(.system(size: 24, weight: .semibold, design: .serif))
                            .foregroundStyle(theme.palette.onBackground)
                        if let desc = meta?.description, !desc.isEmpty {
                            Text(desc)
                                .font(.system(size: 13))
                                .foregroundStyle(theme.palette.onSurfaceVariant)
                                .lineLimit(2)
                        }
                    }
                    Spacer()
                    if store.graphStarmapId == ref.id, let graph = store.graph {
                        PillLabel(text: "\(graph.nodes.count) 个节点 · \(graph.edges.count) 条连线")
                    }
                }
            }

            if let error = store.errorMessage {
                ErrorBanner(message: error, retryTitle: "重试") {
                    guard let core = app.core else { return }
                    Task { @MainActor in await store.loadGraph(core: core, starmapId: ref.id) }
                }
            }

            if store.isLoadingGraph && store.graphStarmapId != ref.id {
                ProgressView("正在读取星图…")
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
            } else if store.graphStarmapId == ref.id, let graph = store.graph {
                StarMapGraphView(graph: graph, accentColor: meta?.accentColor ?? "")
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
            } else if store.isLoadingGraph {
                ProgressView("正在读取星图…")
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
            } else {
                EmptyStateView(
                    systemImage: "sparkles",
                    title: "选择星图",
                    message: "选择一张星图查看节点结构。"
                )
                .frame(maxWidth: .infinity, maxHeight: .infinity)
            }
        }
        .task(id: ref.id) {
            guard let core = app.core else { return }
            if store.graphStarmapId != ref.id || store.graph == nil {
                await store.loadGraph(core: core, starmapId: ref.id)
            }
        }
    }
}
