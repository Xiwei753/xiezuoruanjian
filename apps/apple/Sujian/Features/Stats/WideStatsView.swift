import Foundation
import SwiftUI

struct WideStatsView: View {
    @EnvironmentObject private var app: AppModel
    @Environment(\.appTheme) private var theme
    @ObservedObject var store: StatsStore

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 24) {
                header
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
                    HStack(alignment: .top, spacing: 20) {
                        todayPanel
                        speedPanel
                    }
                    HStack(alignment: .top, spacing: 20) {
                        breakdownPanel
                        lifetimePanel
                    }
                }
            }
            .padding(.horizontal, DesignTokens.pagePaddingWide)
            .padding(.top, 28)
            .padding(.bottom, 40)
        }
        .background(theme.palette.background.ignoresSafeArea())
        .task {
            guard let core = app.core else { return }
            await store.load(core: core)
        }
    }

    private var header: some View {
        HStack(alignment: .firstTextBaseline) {
            VStack(alignment: .leading, spacing: 6) {
                Text("统计")
                    .font(.system(size: DesignTokens.pageTitleWide, weight: .semibold, design: .serif))
                    .foregroundStyle(theme.palette.onBackground)
                Text("今日写作、实时速度与单作品写作档案")
                    .font(.system(size: 13))
                    .foregroundStyle(theme.palette.onSurfaceVariant)
            }
            Spacer()
            Button {
                guard let core = app.core else { return }
                Task { await store.refresh(core: core) }
            } label: {
                Label("刷新", systemImage: "arrow.clockwise")
            }
            .buttonStyle(.bordered)
            .tint(theme.palette.onSurfaceVariant)
        }
    }

    private var todayPanel: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text("今日写作")
                .font(.system(size: 13, weight: .medium))
                .foregroundStyle(theme.palette.onSurfaceVariant)
            Text(DisplayFormatters.compactNumber(store.today?.totalHumanTypedChars ?? 0))
                .font(.system(size: 46, weight: .semibold, design: .serif))
                .foregroundStyle(theme.palette.onSurface)
            Text("累计人工码字 · 净增 \(DisplayFormatters.compactNumber(store.today?.totalNetDeltaChars ?? 0)) 字")
                .font(.system(size: 14))
                .foregroundStyle(theme.palette.onSurfaceVariant)
            if let today = store.today {
                Text("\(today.range.startDate) 至 \(today.range.endDate) · 共 \(today.daysCount) 天")
                    .font(.system(size: 12))
                    .foregroundStyle(theme.palette.outline)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .cardSurface(theme)
    }

    private var speedPanel: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text("当前写作速度")
                .font(.system(size: 13, weight: .medium))
                .foregroundStyle(theme.palette.onSurfaceVariant)
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Text(String(format: "%.0f", store.speed?.charsPerMinute ?? 0))
                    .font(.system(size: 38, weight: .semibold, design: .serif))
                    .foregroundStyle(theme.palette.primary)
                Text("字/分钟")
                    .font(.system(size: 13))
                    .foregroundStyle(theme.palette.onSurfaceVariant)
            }
            Text("最近 \((store.speed?.windowSeconds ?? 300) / 60) 分钟的纯输入速度")
                .font(.system(size: 13))
                .foregroundStyle(theme.palette.onSurfaceVariant)
            Text("停笔超过窗口后自动回落。")
                .font(.system(size: 12))
                .foregroundStyle(theme.palette.outline)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .cardSurface(theme)
    }

    private var breakdownPanel: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text("今日明细")
                .font(.system(size: 16, weight: .semibold, design: .serif))
                .foregroundStyle(theme.palette.onSurface)
            metricRow("人工输入", DisplayFormatters.compactNumber(store.today?.totalHumanTypedChars ?? 0) + " 字")
            metricRow("核验输入", DisplayFormatters.compactNumber(store.today?.totalVerifiedTypedChars ?? 0) + " 字")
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

    private var lifetimePanel: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack {
                Text("作品写作档案")
                    .font(.system(size: 16, weight: .semibold, design: .serif))
                    .foregroundStyle(theme.palette.onSurface)
                Spacer()
                if !store.projects.isEmpty {
                    Menu {
                        ForEach(store.projects, id: \.id) { project in
                            Button {
                                guard let core = app.core else { return }
                                Task { await store.selectProject(core: core, projectId: project.id) }
                            } label: {
                                if project.id == store.selectedProjectId {
                                    Label(project.title, systemImage: "checkmark")
                                } else {
                                    Text(project.title)
                                }
                            }
                        }
                    } label: {
                        HStack(spacing: 4) {
                            Text(store.selectedProjectTitle)
                                .lineLimit(1)
                            Image(systemName: "chevron.down")
                                .font(.system(size: 10, weight: .semibold))
                        }
                        .font(.system(size: 13, weight: .medium))
                        .foregroundStyle(theme.palette.primary)
                    }
                    .accessibilityLabel("选择作品")
                }
            }

            if store.projects.isEmpty {
                Text("还没有作品，创建作品后这里会显示单作品写作档案。")
                    .font(.system(size: 13))
                    .foregroundStyle(theme.palette.onSurfaceVariant)
            } else if store.isLoadingLifetime && store.lifetime == nil {
                ProgressView()
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 20)
            } else if let lifetime = store.lifetime {
                metricRow("当前字数", DisplayFormatters.compactNumber(lifetime.currentWordCount) + " 字")
                metricRow("累计人工码字", DisplayFormatters.compactNumber(lifetime.totalHumanTypedChars) + " 字")
                metricRow(
                    "单日最高",
                    "\(DisplayFormatters.compactNumber(lifetime.bestWritingDayChars)) 字" +
                        (lifetime.bestWritingDay.map { " · \($0)" } ?? "")
                )
                metricRow("写作天数", "\(lifetime.writingDays) 天")
                if let first = lifetime.firstWrittenAt {
                    metricRow("开写日期", first)
                }
                Text(lifetime.historyScope)
                    .font(.system(size: 11))
                    .foregroundStyle(theme.palette.outline)
                    .lineLimit(2)
            } else {
                Text("暂无写作档案记录。")
                    .font(.system(size: 13))
                    .foregroundStyle(theme.palette.onSurfaceVariant)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .cardSurface(theme)
    }

    private func metricRow(_ title: String, _ value: String) -> some View {
        HStack(alignment: .firstTextBaseline) {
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
