import Foundation
import SwiftUI

struct NamePromptRequest: Identifiable {
    let id = UUID()
    let title: String
    let placeholder: String
    let initialValue: String
    let confirmTitle: String
    let onSave: (String) -> Void
}

/// 跨平台可复用的单行命名表单，用于新建/重命名作品、卷、章节。
struct NameEntrySheet: View {
    @Environment(\.dismiss) private var dismiss
    @Environment(\.appTheme) private var theme
    let request: NamePromptRequest
    @State private var text: String

    init(request: NamePromptRequest) {
        self.request = request
        _text = State(initialValue: request.initialValue)
    }

    private var trimmed: String {
        text.trimmingCharacters(in: .whitespacesAndNewlines)
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            Text(request.title)
                .font(.system(size: 22, weight: .semibold, design: .serif))
                .foregroundStyle(theme.palette.onBackground)
            TextField(request.placeholder, text: $text)
                .textFieldStyle(.plain)
                .font(.system(size: 16))
                .foregroundStyle(theme.palette.onSurface)
                .padding(.horizontal, 14)
                .padding(.vertical, 11)
                .background(
                    RoundedRectangle(cornerRadius: DesignTokens.inputRadius, style: .continuous)
                        .fill(theme.palette.surfaceContainerLow)
                )
                .overlay(
                    RoundedRectangle(cornerRadius: DesignTokens.inputRadius, style: .continuous)
                        .stroke(theme.palette.outlineVariant.opacity(0.7), lineWidth: 1)
                )
                .onSubmit(save)
            HStack(spacing: 12) {
                Spacer()
                Button("取消") { dismiss() }
                    .buttonStyle(.bordered)
                    .tint(theme.palette.onSurfaceVariant)
                Button(request.confirmTitle, action: save)
                    .buttonStyle(.borderedProminent)
                    .tint(theme.palette.primary)
                    .disabled(trimmed.isEmpty)
            }
        }
        .padding(24)
        .frame(minWidth: 320, idealWidth: 380, maxWidth: 440)
        .background(theme.palette.background.ignoresSafeArea())
    }

    private func save() {
        guard !trimmed.isEmpty else { return }
        request.onSave(trimmed)
        dismiss()
    }
}

struct EmptyStateView: View {
    @Environment(\.appTheme) private var theme
    let systemImage: String
    let title: String
    let message: String
    var actionTitle: String? = nil
    var action: (() -> Void)? = nil

    var body: some View {
        VStack(spacing: 12) {
            Image(systemName: systemImage)
                .font(.system(size: 36, weight: .regular))
                .foregroundStyle(theme.palette.outline)
            Text(title)
                .font(.system(size: 19, weight: .semibold, design: .serif))
                .foregroundStyle(theme.palette.onSurface)
            Text(message)
                .font(.system(size: 14))
                .multilineTextAlignment(.center)
                .foregroundStyle(theme.palette.onSurfaceVariant)
                .frame(maxWidth: 360)
            if let actionTitle, let action {
                Button(actionTitle, action: action)
                    .buttonStyle(.borderedProminent)
                    .tint(theme.palette.primary)
                    .padding(.top, 4)
            }
        }
        .padding(32)
        .frame(maxWidth: .infinity)
    }
}

struct ErrorBanner: View {
    @Environment(\.appTheme) private var theme
    let message: String
    var retryTitle: String? = nil
    var onRetry: (() -> Void)? = nil

    var body: some View {
        HStack(alignment: .center, spacing: 12) {
            Image(systemName: "exclamationmark.circle.fill")
                .foregroundStyle(theme.palette.error)
            Text(message)
                .font(.system(size: 13))
                .foregroundStyle(theme.palette.onErrorContainer)
                .multilineTextAlignment(.leading)
                .frame(maxWidth: .infinity, alignment: .leading)
            if let retryTitle, let onRetry {
                Button(retryTitle, action: onRetry)
                    .buttonStyle(.bordered)
                    .tint(theme.palette.error)
            }
        }
        .padding(12)
        .background(
            RoundedRectangle(cornerRadius: DesignTokens.radiusMd, style: .continuous)
                .fill(theme.palette.errorContainer)
        )
    }
}

struct PillLabel: View {
    @Environment(\.appTheme) private var theme
    let text: String

    var body: some View {
        Text(text)
            .font(.system(size: 12, weight: .medium))
            .foregroundStyle(theme.palette.onSurfaceVariant)
            .padding(.horizontal, 10)
            .padding(.vertical, 4)
            .background(
                Capsule(style: .continuous)
                    .fill(theme.palette.surfaceContainerHigh)
            )
    }
}

extension View {
    /// 统一卡片表面：圆角、容器色、细描边。
    func cardSurface(_ theme: AppTheme, padding: CGFloat = DesignTokens.cardPadding) -> some View {
        self
            .padding(padding)
            .background(
                RoundedRectangle(cornerRadius: DesignTokens.cardRadius, style: .continuous)
                    .fill(theme.palette.cardFill)
            )
            .overlay(
                RoundedRectangle(cornerRadius: DesignTokens.cardRadius, style: .continuous)
                    .stroke(theme.palette.outlineVariant.opacity(0.35), lineWidth: 1)
            )
    }

    /// 主题背景铺底。
    func pageBackground(_ theme: AppTheme) -> some View {
        self.background(theme.palette.background.ignoresSafeArea())
    }
}

enum DisplayFormatters {
    static func compactNumber(_ value: Int) -> String {
        if value >= 100_000_000 {
            return String(format: "%.1f亿", Double(value) / 100_000_000)
        }
        if value >= 10_000 {
            return String(format: "%.1f万", Double(value) / 10_000)
        }
        return String(value)
    }

    static func compactNumber(_ value: UInt32) -> String {
        compactNumber(Int(value))
    }

    static func compactNumber(_ value: UInt64) -> String {
        compactNumber(Int(clamping: value))
    }

    static func compactNumber(_ value: Int64) -> String {
        compactNumber(Int(clamping: value))
    }

    static func durationText(seconds: UInt64) -> String {
        let minutes = seconds / 60
        if minutes < 1 {
            return "不足 1 分钟"
        }
        let hours = minutes / 60
        let mins = minutes % 60
        if hours > 0 {
            return mins > 0 ? "\(hours) 小时 \(mins) 分钟" : "\(hours) 小时"
        }
        return "\(mins) 分钟"
    }

    static func speedText(_ charsPerMinute: Float) -> String {
        String(format: "%.0f 字/分钟", charsPerMinute)
    }
}
