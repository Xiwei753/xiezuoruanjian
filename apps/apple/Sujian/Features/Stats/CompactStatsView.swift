import Foundation
import SwiftUI

struct CompactStatsStack: View {
    @EnvironmentObject private var app: AppModel
    @Environment(\.appTheme) private var theme
    @ObservedObject var store: StatsStore
    let onOpenSettings: () -> Void

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 16) {
                    if let error = store.errorMessage {
                        ErrorBanner(message: error, retryTitle: "重试") {
                            guard let core = app.core else { return }
                            Task { @MainActor in await store.refresh(core: core) }
                        }
                    }
                    if store.isLoading && store.today == nil {
                        ProgressView("正在统计…")
                            .frame(maxWidth: .infinity)
                            .padding(.top, 80)
                    } else {
                        todayCard
                        speedCard
                        breakdownCard
                    }
                }
                .padding(.horizontal, DesignTokens.pagePaddingCompact)
                .padding(.top, 4)
                .padding(.bottom, 32)
            }
            .background(theme.palette.background.ignoresSafeArea())
            .navigationTitle("统计")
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
            .task {
                guard let core = app.core else { return }
                await store.load(core: core)
            }
            .refreshable {
                guard let core = app.core else { return }
                await store.refresh(core: core)
            }
        }
    }

    private var todayCard: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("今日写作")
                .font(.system(size: 13, weight: .medium))
                .foregroundStyle(theme.palette.onSurfaceVariant)
            Text("\(DisplayFormatters.compactNumber(store.today?.totalHumanTypedChars ?? 0))")
                .font(.system(size: 40, weight: .semibold, design: .serif))
                .foregroundStyle(theme.palette.onSurface)
            Text("累计人工码字 · 净增 \(DisplayFormatters.compactNumber(store.today?.totalNetDeltaChars ?? 0)) 字")
                .font(.system(size: 13))
                .foregroundStyle(theme.palette.onSurfaceVariant)
            if let today = store.today {
                Text("\(today.range.startDate) 至 \(today.range.endDate) · \(today.daysCount) 天")
                    .font(.system(size: 11))
                    .foregroundStyle(theme.palette.outline)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .cardSurface(theme)
    }

    private var speedCard: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("当前写作速度")
                .font(.system(size: 13, weight: .medium))
                .foregroundStyle(theme.palette.onSurfaceVariant)
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Text(String(format: "%.0f", store.speed?.charsPerMinute ?? 0))
                    .font(.system(size: 32, weight: .semibold, design: .serif))
                    .foregroundStyle(theme.palette.primary)
                Text("字/分钟")
                    .font(.system(size: 13))
                    .foregroundStyle(theme.palette.onSurfaceVariant)
                Spacer()
                Text("最近 \((store.speed?.windowSeconds ?? 300) / 60) 分钟")
                    .font(.system(size: 12))
                    .foregroundStyle(theme.palette.onSurfaceVariant)
            }
            Text("停笔超过统计窗口后速度回落为 0。")
                .font(.system(size: 11))
                .foregroundStyle(theme.palette.outline)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .cardSurface(theme)
    }

    private var breakdownCard: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text("今日明细")
                .font(.system(size: 15, weight: .semibold, design: .serif))
                .foregroundStyle(theme.palette.onSurface)
            metricRow("人工输入", DisplayFormatters.compactNumber(store.today?.totalHumanTypedChars ?? 0) + " 字")
            metricRow("粘贴输入", DisplayFormatters.compactNumber(store.today?.totalPastedChars ?? 0) + " 字")
            metricRow("删除字数", DisplayFormatters.compactNumber(store.today?.totalDeletedChars ?? 0) + " 字")
            metricRow("AI 插入", DisplayFormatters.compactNumber(store.today?.totalAiInsertedChars ?? 0) + " 字")
            Divider().overlay(theme.palette.outlineVariant.opacity(0.35))
            metricRow("专注时长", DisplayFormatters.durationText(seconds: store.today?.totalActiveSeconds ?? 0))
            metricRow("写作会话", "\(store.today?.totalSessions ?? 0) 次")
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .cardSurface(theme)
    }

    private func metricRow(_ title: String, _ value: String) -> some View {
        HStack {
            Text(title)
                .font(.system(size: 14))
                .foregroundStyle(theme.palette.onSurfaceVariant)
            Spacer()
            Text(value)
                .font(.system(size: 14, weight: .medium))
                .foregroundStyle(theme.palette.onSurface)
        }
    }
}
