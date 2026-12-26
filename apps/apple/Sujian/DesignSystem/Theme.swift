import SwiftUI

// MARK: - Color helpers

extension Color {
    /// 解析 Core 与主题资源使用的 `#RRGGBB` / `#AARRGGBB` 颜色。
    init(hex: String, fallback: Color = .gray) {
        let raw = hex.trimmingCharacters(in: .whitespacesAndNewlines)
            .replacingOccurrences(of: "#", with: "")
        guard raw.count == 6 || raw.count == 8,
              let value = UInt64(raw, radix: 16) else {
            self = fallback
            return
        }
        let r, g, b, a: Double
        if raw.count == 8 {
            // Core 主题使用 #AARRGGBB（如 Compose/ArkUI），不是 #RRGGBBAA。
            a = Double((value >> 24) & 0xFF) / 255.0
            r = Double((value >> 16) & 0xFF) / 255.0
            g = Double((value >> 8) & 0xFF) / 255.0
            b = Double(value & 0xFF) / 255.0
        } else {
            a = 1
            r = Double((value >> 16) & 0xFF) / 255.0
            g = Double((value >> 8) & 0xFF) / 255.0
            b = Double(value & 0xFF) / 255.0
        }
        self.init(.sRGB, red: r, green: g, blue: b, opacity: a)
    }
}

// MARK: - Semantic palette

/// Apple 端语义色板。字段对应 Core `ThemeColorSchemeDto` 的常用语义角色，
/// 不复制平台控件状态色。
struct ThemePalette {
    let primary: Color
    let onPrimary: Color
    let primaryContainer: Color
    let onPrimaryContainer: Color
    let secondary: Color
    let onSecondary: Color
    let secondaryContainer: Color
    let onSecondaryContainer: Color
    let tertiary: Color
    let onTertiary: Color
    let background: Color
    let onBackground: Color
    let surface: Color
    let onSurface: Color
    let surfaceVariant: Color
    let onSurfaceVariant: Color
    let surfaceContainerLowest: Color
    let surfaceContainerLow: Color
    let surfaceContainer: Color
    let surfaceContainerHigh: Color
    let surfaceContainerHighest: Color
    let inverseSurface: Color
    let inverseOnSurface: Color
    let error: Color
    let onError: Color
    let errorContainer: Color
    let onErrorContainer: Color
    let outline: Color
    let outlineVariant: Color
    let scrim: Color

    init(dto: ThemeColorSchemeDto) {
        primary = Color(hex: dto.primary)
        onPrimary = Color(hex: dto.onPrimary)
        primaryContainer = Color(hex: dto.primaryContainer)
        onPrimaryContainer = Color(hex: dto.onPrimaryContainer)
        secondary = Color(hex: dto.secondary)
        onSecondary = Color(hex: dto.onSecondary)
        secondaryContainer = Color(hex: dto.secondaryContainer)
        onSecondaryContainer = Color(hex: dto.onSecondaryContainer)
        tertiary = Color(hex: dto.tertiary)
        onTertiary = Color(hex: dto.onTertiary)
        background = Color(hex: dto.background)
        onBackground = Color(hex: dto.onBackground)
        surface = Color(hex: dto.surface)
        onSurface = Color(hex: dto.onSurface)
        surfaceVariant = Color(hex: dto.surfaceVariant)
        onSurfaceVariant = Color(hex: dto.onSurfaceVariant)
        surfaceContainerLowest = Color(hex: dto.surfaceContainerLowest)
        surfaceContainerLow = Color(hex: dto.surfaceContainerLow)
        surfaceContainer = Color(hex: dto.surfaceContainer)
        surfaceContainerHigh = Color(hex: dto.surfaceContainerHigh)
        surfaceContainerHighest = Color(hex: dto.surfaceContainerHighest)
        inverseSurface = Color(hex: dto.inverseSurface)
        inverseOnSurface = Color(hex: dto.inverseOnSurface)
        error = Color(hex: dto.error)
        onError = Color(hex: dto.onError)
        errorContainer = Color(hex: dto.errorContainer)
        onErrorContainer = Color(hex: dto.onErrorContainer)
        outline = Color(hex: dto.outline)
        outlineVariant = Color(hex: dto.outlineVariant)
        scrim = Color(hex: dto.scrim)
    }

    init(
        primary: Color, onPrimary: Color, primaryContainer: Color, onPrimaryContainer: Color,
        secondary: Color, onSecondary: Color, secondaryContainer: Color, onSecondaryContainer: Color,
        tertiary: Color, onTertiary: Color,
        background: Color, onBackground: Color, surface: Color, onSurface: Color,
        surfaceVariant: Color, onSurfaceVariant: Color,
        surfaceContainerLowest: Color, surfaceContainerLow: Color, surfaceContainer: Color,
        surfaceContainerHigh: Color, surfaceContainerHighest: Color,
        inverseSurface: Color, inverseOnSurface: Color,
        error: Color, onError: Color, errorContainer: Color, onErrorContainer: Color,
        outline: Color, outlineVariant: Color, scrim: Color
    ) {
        self.primary = primary
        self.onPrimary = onPrimary
        self.primaryContainer = primaryContainer
        self.onPrimaryContainer = onPrimaryContainer
        self.secondary = secondary
        self.onSecondary = onSecondary
        self.secondaryContainer = secondaryContainer
        self.onSecondaryContainer = onSecondaryContainer
        self.tertiary = tertiary
        self.onTertiary = onTertiary
        self.background = background
        self.onBackground = onBackground
        self.surface = surface
        self.onSurface = onSurface
        self.surfaceVariant = surfaceVariant
        self.onSurfaceVariant = onSurfaceVariant
        self.surfaceContainerLowest = surfaceContainerLowest
        self.surfaceContainerLow = surfaceContainerLow
        self.surfaceContainer = surfaceContainer
        self.surfaceContainerHigh = surfaceContainerHigh
        self.surfaceContainerHighest = surfaceContainerHighest
        self.inverseSurface = inverseSurface
        self.inverseOnSurface = inverseOnSurface
        self.error = error
        self.onError = onError
        self.errorContainer = errorContainer
        self.onErrorContainer = onErrorContainer
        self.outline = outline
        self.outlineVariant = outlineVariant
        self.scrim = scrim
    }

    /// Harmony 端 LightTheme 兜底（Core 无内置主题或主题不可用时）。
    static let harmonyLight = ThemePalette(
        primary: Color(hex: "#000000"), onPrimary: Color(hex: "#FFFFFF"),
        primaryContainer: Color(hex: "#E5E5E5"), onPrimaryContainer: Color(hex: "#1A1C1E"),
        secondary: Color(hex: "#5B5F63"), onSecondary: Color(hex: "#FFFFFF"),
        secondaryContainer: Color(hex: "#E1E2E6"), onSecondaryContainer: Color(hex: "#1A1C1E"),
        tertiary: Color(hex: "#74777F"), onTertiary: Color(hex: "#FFFFFF"),
        background: Color(hex: "#FCFCFF"), onBackground: Color(hex: "#1A1C1E"),
        surface: Color(hex: "#FCFCFF"), onSurface: Color(hex: "#1A1C1E"),
        surfaceVariant: Color(hex: "#E2E2E5"), onSurfaceVariant: Color(hex: "#44474E"),
        surfaceContainerLowest: Color(hex: "#FFFFFF"), surfaceContainerLow: Color(hex: "#F7F8FA"),
        surfaceContainer: Color(hex: "#EBEDF4"), surfaceContainerHigh: Color(hex: "#E5E6EC"),
        surfaceContainerHighest: Color(hex: "#DFE1E7"),
        inverseSurface: Color(hex: "#2F3033"), inverseOnSurface: Color(hex: "#F1F0F4"),
        error: Color(hex: "#BA1A1A"), onError: Color(hex: "#FFFFFF"),
        errorContainer: Color(hex: "#FFDAD6"), onErrorContainer: Color(hex: "#410002"),
        outline: Color(hex: "#72777F"), outlineVariant: Color(hex: "#C4C6D0"),
        scrim: Color(hex: "#000000")
    )

    /// Harmony 端 DarkTheme 兜底。
    static let harmonyDark = ThemePalette(
        primary: Color(hex: "#FFFFFF"), onPrimary: Color(hex: "#1A1C1E"),
        primaryContainer: Color(hex: "#3F4145"), onPrimaryContainer: Color(hex: "#E2E2E6"),
        secondary: Color(hex: "#C4C6D0"), onSecondary: Color(hex: "#2F3033"),
        secondaryContainer: Color(hex: "#44474E"), onSecondaryContainer: Color(hex: "#E1E2E6"),
        tertiary: Color(hex: "#8C919A"), onTertiary: Color(hex: "#1A1C1E"),
        background: Color(hex: "#1A1C1E"), onBackground: Color(hex: "#E2E2E5"),
        surface: Color(hex: "#1A1C1E"), onSurface: Color(hex: "#E2E2E5"),
        surfaceVariant: Color(hex: "#44474E"), onSurfaceVariant: Color(hex: "#C4C6D0"),
        surfaceContainerLowest: Color(hex: "#141618"), surfaceContainerLow: Color(hex: "#1E2024"),
        surfaceContainer: Color(hex: "#25272B"), surfaceContainerHigh: Color(hex: "#2F3135"),
        surfaceContainerHighest: Color(hex: "#3A3C40"),
        inverseSurface: Color(hex: "#E2E2E5"), inverseOnSurface: Color(hex: "#1A1C1E"),
        error: Color(hex: "#FFB4AB"), onError: Color(hex: "#690005"),
        errorContainer: Color(hex: "#93000A"), onErrorContainer: Color(hex: "#FFDAD6"),
        outline: Color(hex: "#8C919A"), outlineVariant: Color(hex: "#44474E"),
        scrim: Color(hex: "#000000")
    )
}

struct AppTheme {
    let palette: ThemePalette
    let isDark: Bool
    let themeName: String
}

private struct AppThemeKey: EnvironmentKey {
    static let defaultValue = AppTheme(palette: .harmonyLight, isDark: false, themeName: "素笺默认")
}

extension EnvironmentValues {
    var appTheme: AppTheme {
        get { self[AppThemeKey.self] }
        set { self[AppThemeKey.self] = newValue }
    }
}

enum ThemeResolver {
    static func resolve(
        settings: LocalSettingsDto?,
        themes: [BuiltinThemeDto],
        systemScheme: ColorScheme
    ) -> AppTheme {
        let mode = settings?.appearanceMode ?? "system"
        let isDark: Bool
        switch mode {
        case "light": isDark = false
        case "dark": isDark = true
        default: isDark = systemScheme == .dark
        }

        let selectedId = settings?.selectedBuiltinThemeId ?? ""
        let builtin = themes.first(where: { $0.themeId == selectedId }) ?? themes.first
        if let builtin {
            let dto = isDark ? builtin.darkScheme : builtin.lightScheme
            return AppTheme(
                palette: ThemePalette(dto: dto),
                isDark: isDark,
                themeName: builtin.name
            )
        }
        return AppTheme(
            palette: isDark ? .harmonyDark : .harmonyLight,
            isDark: isDark,
            themeName: "素笺默认"
        )
    }
}
