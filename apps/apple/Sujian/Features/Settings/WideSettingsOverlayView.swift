import SwiftUI

/// 宽屏设置浮层：覆盖在打开前的页面上，关闭后原页面状态不变。
/// 结构对应鸿蒙宽屏设置：顶部返回/标题/全宽搜索 + 两列可展开分类卡片。
struct WideSettingsOverlayView: View {
    @EnvironmentObject private var app: AppModel
    @Environment(\.appTheme) private var theme

    let onClose: () -> Void

    @State private var searchText = ""
    @State private var expanded: Set<SettingsCategory> = [.appearance]

    private var filteredCategories: [SettingsCategory] {
        filteredCategories(for: searchText)
    }

    private func filteredCategories(for query: String) -> [SettingsCategory] {
        let trimmed = query.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return SettingsCategory.allCases }
        return SettingsCategory.allCases.filter { category in
            (category.title + " " + category.keywords).localizedCaseInsensitiveContains(trimmed)
        }
    }

    var body: some View {
        GeometryReader { proxy in
            let panelWidth = proxy.size.width * 0.824
            let panelHeight = proxy.size.height * 0.92
            let sideInset = panelWidth * 0.115
            let topInset = panelWidth * 0.02

            ZStack {
                Color.black.opacity(0.32)
                    .ignoresSafeArea()
                    .contentShape(Rectangle())
                    .onTapGesture {
                        close()
                    }

                VStack(spacing: 0) {
                    VStack(alignment: .leading, spacing: 0) {
                        HStack(spacing: 14) {
                            Button(action: close) {
                                Image(systemName: "arrow.left")
                                    .font(.system(size: 17, weight: .semibold))
                                    .foregroundStyle(theme.palette.onSurface)
                                    .frame(width: 40, height: 40)
                                    .background(
                                        Circle()
                                            .fill(theme.palette.surfaceContainer)
                                    )
                            }
                            .buttonStyle(.plain)
                            .accessibilityLabel("关闭设置")

                            Text("设置")
                                .font(.system(size: 24, weight: .bold))
                                .foregroundStyle(theme.palette.onSurface)
                            Spacer()
                        }

                        HStack(spacing: 8) {
                            Image(systemName: "magnifyingglass")
                                .font(.system(size: 15, weight: .medium))
                                .foregroundStyle(theme.palette.onSurfaceVariant)
                            TextField("搜索设置", text: $searchText)
                                .textFieldStyle(.plain)
                                .font(.system(size: 14))
                                .foregroundStyle(theme.palette.onSurface)
                            if !searchText.isEmpty {
                                Button {
                                    searchText = ""
                                } label: {
                                    Image(systemName: "xmark.circle.fill")
                                        .foregroundStyle(theme.palette.onSurfaceVariant)
                                }
                                .buttonStyle(.plain)
                                .accessibilityLabel("清空搜索")
                            }
                        }
                        .padding(.horizontal, 14)
                        .frame(height: 44)
                        .background(
                            RoundedRectangle(cornerRadius: DesignTokens.inputRadius, style: .continuous)
                                .fill(theme.palette.surfaceContainerLowest)
                        )
                        .overlay(
                            RoundedRectangle(cornerRadius: DesignTokens.inputRadius, style: .continuous)
                                .stroke(theme.palette.outlineVariant.opacity(0.35), lineWidth: 1)
                        )
                        .padding(.top, max(10, panelWidth * 0.015))
                    }
                    .padding(.horizontal, sideInset)
                    .padding(.top, topInset)
                    .padding(.bottom, topInset)

                    if app.settings == nil {
                        ErrorBanner(message: "无法读取本地设置，请关闭设置页后重试。")
                            .padding(.horizontal, sideInset)
                            .padding(.bottom, 12)
                    }

                    ScrollView {
                        VStack(spacing: 16) {
                            if filteredCategories.isEmpty {
                                EmptyStateView(
                                    systemImage: "magnifyingglass",
                                    title: "没有匹配的设置",
                                    message: "换个关键词试试。"
                                )
                                .padding(.top, 40)
                            } else {
                                LazyVGrid(
                                    columns: [
                                        GridItem(.flexible(), spacing: 16, alignment: .top),
                                        GridItem(.flexible(), spacing: 16, alignment: .top)
                                    ],
                                    alignment: .leading,
                                    spacing: 16
                                ) {
                                    ForEach(filteredCategories) { category in
                                        WideSettingsCategoryCard(
                                            category: category,
                                            expanded: expanded.contains(category),
                                            onToggle: { toggle(category) }
                                        )
                                    }
                                }
                            }
                        }
                        .padding(.horizontal, sideInset)
                        .padding(.bottom, max(18, panelWidth * 0.03))
                    }
                }
                .frame(width: panelWidth, height: panelHeight)
                .background(theme.palette.surfaceContainerLow)
                .clipShape(RoundedRectangle(cornerRadius: DesignTokens.dialogRadius, style: .continuous))
                .overlay(
                    RoundedRectangle(cornerRadius: DesignTokens.dialogRadius, style: .continuous)
                        .stroke(theme.palette.outlineVariant.opacity(0.35), lineWidth: 1)
                )
                .shadow(color: Color.black.opacity(0.22), radius: 30, x: 0, y: 10)
            }
            .frame(width: proxy.size.width, height: proxy.size.height)
        }
        .onChange(of: searchText) { _, newValue in
            if !newValue.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                expanded = Set(filteredCategories(for: newValue))
            }
        }
    }

    private func toggle(_ category: SettingsCategory) {
        withAnimation(.easeInOut(duration: 0.18)) {
            if expanded.contains(category) {
                expanded.remove(category)
            } else {
                expanded.insert(category)
            }
        }
    }

    private func close() {
        Task { @MainActor in
            await app.flushSettings()
            onClose()
        }
    }
}

private struct WideSettingsCategoryCard: View {
    @Environment(\.appTheme) private var theme
    let category: SettingsCategory
    let expanded: Bool
    let onToggle: () -> Void

    var body: some View {
        VStack(spacing: 0) {
            Button(action: onToggle) {
                HStack(spacing: 10) {
                    Image(systemName: category.systemImage)
                        .font(.system(size: 14, weight: .medium))
                        .foregroundStyle(theme.palette.primary)
                        .frame(width: 20)
                    Text(category.title)
                        .font(.system(size: 16, weight: .semibold))
                        .foregroundStyle(theme.palette.onSurface)
                    Spacer(minLength: 8)
                    Image(systemName: "chevron.right")
                        .font(.system(size: 12, weight: .semibold))
                        .foregroundStyle(theme.palette.onSurfaceVariant)
                        .rotationEffect(.degrees(expanded ? 90 : 0))
                }
                .padding(.horizontal, 16)
                .frame(height: 56)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel(category.title)
            .accessibilityValue(expanded ? "已展开" : "已收起")

            if expanded {
                Divider().overlay(theme.palette.outlineVariant.opacity(0.35))
                SettingsCategoryContent(category: category)
                    .padding(16)
                    .frame(maxWidth: .infinity, alignment: .leading)
            }
        }
        .background(
            RoundedRectangle(cornerRadius: DesignTokens.cardRadius, style: .continuous)
                .fill(theme.palette.surfaceContainerLowest)
        )
        .overlay(
            RoundedRectangle(cornerRadius: DesignTokens.cardRadius, style: .continuous)
                .stroke(theme.palette.outlineVariant.opacity(0.35), lineWidth: 1)
        )
        .clipShape(RoundedRectangle(cornerRadius: DesignTokens.cardRadius, style: .continuous))
    }
}
