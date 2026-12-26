import Foundation
import SwiftUI

/// 宽屏作品/星图书封网格共用的比例与列数口径（对应鸿蒙 WideProjectHome 的规则）。
enum WideCoverMetrics {
    static let aspectRatio: CGFloat = 0.72
    static let minWidth: CGFloat = DesignTokens.wideCoverMinWidth
    static let pagePaddingRatio: CGFloat = 0.04
    static let gapRatio: CGFloat = 0.011
    static let horizontalPaddingRatio: CGFloat = 0.089
    static let headerTrailingPaddingRatio: CGFloat = 0.178
    static let verticalPaddingRatio: CGFloat = 0.055
    static let bodyBottomPaddingRatio: CGFloat = 0.067
    static let foldSizeRatio: CGFloat = 0.126

    static func columnCount(for width: CGFloat) -> Int {
        guard width > 0 else { return 7 }
        let gap = gap(for: width)
        let contentWidth = width * (1 - pagePaddingRatio)
        let fitCount = Int(floor((contentWidth + gap) / (minWidth + gap)))
        return max(1, fitCount)
    }

    static func gap(for width: CGFloat) -> CGFloat {
        max(width * gapRatio, 8)
    }

    static func formatWordCount(_ count: UInt32) -> String {
        if count < 10_000 {
            return "\(count) 字"
        }
        return String(format: "%.1f 万字", Double(count) / 10_000.0)
    }

    static func formatEditedAt(isoString: String) -> String {
        guard !isoString.isEmpty else { return "" }
        let fractional = ISO8601DateFormatter()
        fractional.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        let standard = ISO8601DateFormatter()
        standard.formatOptions = [.withInternetDateTime]
        let date = fractional.date(from: isoString)
            ?? standard.date(from: isoString)
        guard let date else { return "" }
        return formatDate(date)
    }

    static func formatEditedAt(timestampMs: UInt64) -> String {
        guard timestampMs > 0 else { return "" }
        let date = Date(timeIntervalSince1970: Double(timestampMs) / 1000.0)
        return formatDate(date)
    }

    private static func formatDate(_ date: Date) -> String {
        let formatter = DateFormatter()
        formatter.locale = Locale(identifier: "zh_CN")
        formatter.timeZone = .current
        formatter.dateFormat = "yy/M/d HH:mm"
        return formatter.string(from: date)
    }
}

/// 宽屏书封右上折角。
struct WideCoverFoldCorner: View {
    @Environment(\.appTheme) private var theme
    let cardWidth: CGFloat

    var body: some View {
        let size = cardWidth * WideCoverMetrics.foldSizeRatio
        Rectangle()
            .fill(theme.palette.surfaceContainer)
            .frame(width: size, height: size)
            .rotationEffect(.degrees(45))
            .offset(x: size * 0.5, y: -size * 0.5)
            .allowsHitTesting(false)
    }
}

/// 宽屏网格末尾的「+」创建卡：与书封同宽同高，不是右下角 FAB。
struct WideCreateCoverCard: View {
    @Environment(\.appTheme) private var theme
    @EnvironmentObject private var handdrawn: HanddrawnThemeModel
    let accessibilityLabel: String
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            GeometryReader { proxy in
                let width = proxy.size.width
                ZStack {
                    RoundedRectangle(cornerRadius: DesignTokens.cardRadius, style: .continuous)
                        .fill(theme.palette.cardFill)
                    RoundedRectangle(cornerRadius: DesignTokens.cardRadius, style: .continuous)
                        .stroke(theme.palette.outlineVariant.opacity(0.45), lineWidth: 1)
                    if let frame = handdrawn.addIconFrame {
                        HanddrawnLiveIconView(
                            resourceId: "icon.add",
                            restFrame: frame,
                            animate: handdrawn.state.animationsEnabled,
                            iconSize: min(44, width * 0.4)
                        )
                    } else {
                        Image(systemName: "plus")
                            .font(.system(size: min(38, width * 0.34), weight: .light))
                            .foregroundStyle(theme.palette.onSurfaceVariant)
                    }
                }
                .frame(width: proxy.size.width, height: proxy.size.height)
            }
            .aspectRatio(WideCoverMetrics.aspectRatio, contentMode: .fit)
            .contentShape(RoundedRectangle(cornerRadius: DesignTokens.cardRadius, style: .continuous))
        }
        .buttonStyle(.plain)
        .accessibilityLabel(accessibilityLabel)
    }
}

/// 宽屏网格容器：按实测宽度决定列数，所有卡片等分列并共同滚动。
struct WideCoverGridLayout {
    let width: CGFloat

    var columns: [GridItem] {
        let count = WideCoverMetrics.columnCount(for: width)
        return Array(
            repeating: GridItem(.flexible(minimum: 0), spacing: WideCoverMetrics.gap(for: width), alignment: .top),
            count: count
        )
    }

    var gap: CGFloat {
        WideCoverMetrics.gap(for: width)
    }

    var horizontalPadding: CGFloat {
        width * WideCoverMetrics.pagePaddingRatio / 2
    }

    var verticalPadding: CGFloat {
        width * WideCoverMetrics.pagePaddingRatio / 2
    }
}
