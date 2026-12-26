import Foundation
import SwiftUI

/// 用 Core 采样的手绘帧几何绘制资源；所有圆点与梯形合并到同一条 Path 后单次填充，
/// 保持半透明固定色重叠处不再叠加透明度（与 Harmony/Qt 实现一致）。
struct HanddrawnCanvasView: View {
    let frame: HanddrawnFrame?
    let foreground: Color
    let accent: Color
    let iconSize: CGFloat

    var body: some View {
        Canvas { context, size in
            guard let frame, frame.width > 0, frame.height > 0 else { return }
            let width = CGFloat(frame.width)
            let height = CGFloat(frame.height)
            let scale = min(size.width / width, size.height / height)
            guard scale.isFinite, scale > 0 else { return }
            let offsetX = (size.width - width * scale) / 2
            let offsetY = (size.height - height * scale) / 2
            var path = Path()
            for stroke in frame.strokes {
                var previous: (x: CGFloat, y: CGFloat, radius: CGFloat)?
                for point in stroke.points where point.count >= 3 {
                    let localX = point[0]
                    let localY = point[1]
                    let radius = max(0, point[2])
                    let x = CGFloat(localX) * scale + offsetX
                    let y = CGFloat(localY) * scale + offsetY
                    let r = CGFloat(radius) * scale
                    if r > 0 {
                        path.addEllipse(in: CGRect(x: x - r, y: y - r, width: r * 2, height: r * 2))
                    }
                    if let previous {
                        let dx = x - previous.x
                        let dy = y - previous.y
                        let length = hypot(dx, dy)
                        if length > 0 {
                            let nx = dy / length
                            let ny = -dx / length
                            path.move(to: CGPoint(x: previous.x + nx * previous.radius, y: previous.y + ny * previous.radius))
                            path.addLine(to: CGPoint(x: x + nx * r, y: y + ny * r))
                            path.addLine(to: CGPoint(x: x - nx * r, y: y - ny * r))
                            path.addLine(to: CGPoint(x: previous.x - nx * previous.radius, y: previous.y - ny * previous.radius))
                            path.closeSubpath()
                        }
                    }
                    previous = (x, y, r)
                }
            }
            context.fill(path, with: .color(resolvedColor(frame: frame)))
        }
        .frame(width: iconSize, height: iconSize)
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }

    private func resolvedColor(frame: HanddrawnFrame) -> Color {
        if frame.color.role == "fixed", let rgba = frame.color.rgba, rgba.count == 4 {
            return Color(
                .sRGB,
                red: Double(rgba[0]) / 255.0,
                green: Double(rgba[1]) / 255.0,
                blue: Double(rgba[2]) / 255.0,
                opacity: Double(rgba[3]) / 255.0
            )
        }
        return frame.color.role == "accent" ? accent : foreground
    }
}

/// 手绘资源图标：启用动画时按 Core 时间线逐帧采样一次播放，结束后停在终帧。
/// 没有资源和动画数据时由调用方显示系统 SF Symbol 兜底。
struct HanddrawnLiveIconView: View {
    @Environment(\.appTheme) private var theme
    @EnvironmentObject private var handdrawn: HanddrawnThemeModel

    let resourceId: String
    let restFrame: HanddrawnFrame?
    let animate: Bool
    let iconSize: CGFloat
    var preview: Bool = false
    var foregroundOverride: Color? = nil
    var accentOverride: Color? = nil

    @State private var currentFrame: HanddrawnFrame?

    private var playbackKey: String {
        "\(resourceId)|\(preview)|\(animate)|\(restFrame?.durationMs ?? -1)|\(restFrame?.strokes.count ?? -1)"
    }

    var body: some View {
        HanddrawnCanvasView(
            frame: currentFrame ?? restFrame,
            foreground: foregroundOverride ?? theme.palette.onSurface,
            accent: accentOverride ?? theme.palette.primary,
            iconSize: iconSize
        )
        .task(id: playbackKey) {
            await play()
        }
    }

    private func play() async {
        currentFrame = nil
        guard let rest = restFrame else { return }
        guard animate, rest.durationMs > 0 else {
            currentFrame = rest
            return
        }
        currentFrame = rest
        let start = Date()
        while !Task.isCancelled {
            let elapsedMs = Date().timeIntervalSince(start) * 1000
            if elapsedMs >= Double(rest.durationMs) {
                break
            }
            if let next = await handdrawn.frame(id: resourceId, timeMs: elapsedMs, preview: preview) {
                currentFrame = next
            }
            try? await Task.sleep(nanoseconds: 33_000_000)
        }
        if !Task.isCancelled {
            currentFrame = rest
        }
    }
}

struct HanddrawnSearchIconView: View {
    @Environment(\.appTheme) private var theme
    @EnvironmentObject private var handdrawn: HanddrawnThemeModel
    var iconSize: CGFloat = 20

    var body: some View {
        if let frame = handdrawn.searchIconFrame {
            HanddrawnLiveIconView(
                resourceId: "icon.search",
                restFrame: frame,
                animate: handdrawn.state.animationsEnabled,
                iconSize: iconSize
            )
        } else {
            Image(systemName: "magnifyingglass")
                .font(.system(size: iconSize * 0.82, weight: .medium))
                .foregroundStyle(theme.palette.onSurfaceVariant)
                .frame(width: iconSize, height: iconSize)
                .accessibilityHidden(true)
        }
    }
}

struct HanddrawnAddIconView: View {
    @Environment(\.appTheme) private var theme
    @EnvironmentObject private var handdrawn: HanddrawnThemeModel
    var iconSize: CGFloat = 22

    var body: some View {
        if let frame = handdrawn.addIconFrame {
            HanddrawnLiveIconView(
                resourceId: "icon.add",
                restFrame: frame,
                animate: handdrawn.state.animationsEnabled,
                iconSize: iconSize
            )
        } else {
            Image(systemName: "plus")
                .font(.system(size: iconSize * 0.78, weight: .semibold))
                .foregroundStyle(theme.palette.onSurface)
                .frame(width: iconSize, height: iconSize)
                .accessibilityHidden(true)
        }
    }
}

/// 全局主操作悬浮按钮（新建作品等）。手绘 `icon.add` 可用时优先使用。
struct PrimaryFabButton: View {
    @Environment(\.appTheme) private var theme
    @EnvironmentObject private var handdrawn: HanddrawnThemeModel
    let accessibilityText: String
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            ZStack {
                Circle()
                    .fill(.ultraThinMaterial)
                Circle()
                    .stroke(theme.palette.outlineVariant.opacity(0.5), lineWidth: 1)
                if let frame = handdrawn.addIconFrame {
                    HanddrawnLiveIconView(
                        resourceId: "icon.add",
                        restFrame: frame,
                        animate: handdrawn.state.animationsEnabled,
                        iconSize: 26
                    )
                } else {
                    Image(systemName: "plus")
                        .font(.system(size: 22, weight: .semibold))
                        .foregroundStyle(theme.palette.primary)
                }
            }
            .frame(width: DesignTokens.fabSize, height: DesignTokens.fabSize)
            .shadow(color: Color.black.opacity(0.14), radius: 10, y: 3)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(accessibilityText)
    }
}

struct SearchFieldView: View {
    @Environment(\.appTheme) private var theme
    @Binding var text: String
    var placeholder: String = "搜索"

    var body: some View {
        HStack(spacing: 8) {
            HanddrawnSearchIconView(iconSize: 18)
            TextField(placeholder, text: $text)
                .textFieldStyle(.plain)
                .font(.system(size: 15))
                .foregroundStyle(theme.palette.onSurface)
            if !text.isEmpty {
                Button {
                    text = ""
                } label: {
                    Image(systemName: "xmark.circle.fill")
                        .foregroundStyle(theme.palette.onSurfaceVariant)
                }
                .buttonStyle(.plain)
                .accessibilityLabel("清空搜索")
            }
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 9)
        .background(
            RoundedRectangle(cornerRadius: DesignTokens.inputRadius, style: .continuous)
                .fill(theme.palette.surfaceContainerLow)
        )
        .overlay(
            RoundedRectangle(cornerRadius: DesignTokens.inputRadius, style: .continuous)
                .stroke(theme.palette.outlineVariant.opacity(0.6), lineWidth: 1)
        )
    }
}

/// 无手绘包或未启用时的系统图标入口（带可访问性）。
struct SystemIconButton: View {
    @Environment(\.appTheme) private var theme
    let systemImage: String
    let accessibilityText: String
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            Image(systemName: systemImage)
                .font(.system(size: 16, weight: .medium))
                .foregroundStyle(theme.palette.onSurfaceVariant)
                .frame(width: 34, height: 34)
                .background(
                    Circle()
                        .fill(theme.palette.surfaceContainerLow)
                )
        }
        .buttonStyle(.plain)
        .accessibilityLabel(accessibilityText)
    }
}
