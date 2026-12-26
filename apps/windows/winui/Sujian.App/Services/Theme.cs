using Microsoft.UI;
using Sujian.Core;
using Windows.UI;

namespace Sujian.App.Services;

/// <summary>
/// Core 内置主题的颜色角色，字段与 <see cref="ThemeColorSchemeDto"/> 一一对应。
/// 平台层只做格式转换与明暗选择，不发明业务配色；缺失字段回退到 Harmony 兜底色板。
/// </summary>
public sealed class ThemePalette
{
    public Color Primary { get; init; }
    public Color OnPrimary { get; init; }
    public Color PrimaryContainer { get; init; }
    public Color OnPrimaryContainer { get; init; }
    public Color Secondary { get; init; }
    public Color OnSecondary { get; init; }
    public Color SecondaryContainer { get; init; }
    public Color OnSecondaryContainer { get; init; }
    public Color Background { get; init; }
    public Color OnBackground { get; init; }
    public Color Surface { get; init; }
    public Color OnSurface { get; init; }
    public Color SurfaceVariant { get; init; }
    public Color OnSurfaceVariant { get; init; }
    public Color SurfaceContainerLowest { get; init; }
    public Color SurfaceContainerLow { get; init; }
    public Color SurfaceContainer { get; init; }
    public Color SurfaceContainerHigh { get; init; }
    public Color SurfaceContainerHighest { get; init; }
    public Color Error { get; init; }
    public Color OnError { get; init; }
    public Color ErrorContainer { get; init; }
    public Color OnErrorContainer { get; init; }
    /// <summary>成功态是平台语义色，Core 主题不提供；保留默认值随主题明暗使用。</summary>
    public Color Success { get; init; }
    public Color Outline { get; init; }
    public Color OutlineVariant { get; init; }
    public Color Scrim { get; init; }

    public static ThemePalette LightFallback { get; } = FromHex(
        primary: "#000000", onPrimary: "#FFFFFF", primaryContainer: "#E5E5E5", onPrimaryContainer: "#1A1C1E",
        secondary: "#5B5F63", onSecondary: "#FFFFFF", secondaryContainer: "#E1E2E6", onSecondaryContainer: "#1A1C1E",
        background: "#FCFCFF", onBackground: "#1A1C1E", surface: "#FCFCFF", onSurface: "#1A1C1E",
        surfaceVariant: "#E2E2E5", onSurfaceVariant: "#44474E",
        surfaceContainerLowest: "#FFFFFF", surfaceContainerLow: "#F7F8FA", surfaceContainer: "#EBEDF4",
        surfaceContainerHigh: "#E5E6EC", surfaceContainerHighest: "#DFE1E7",
        error: "#BA1A1A", onError: "#FFFFFF", errorContainer: "#FFDAD6", onErrorContainer: "#410002",
        outline: "#72777F", outlineVariant: "#C4C6D0", scrim: "#000000", success: "#1F7A45");

    public static ThemePalette DarkFallback { get; } = FromHex(
        primary: "#FFFFFF", onPrimary: "#1A1C1E", primaryContainer: "#3F4145", onPrimaryContainer: "#E2E2E6",
        secondary: "#C4C6D0", onSecondary: "#2F3033", secondaryContainer: "#44474E", onSecondaryContainer: "#E1E2E6",
        background: "#1A1C1E", onBackground: "#E2E2E5", surface: "#1A1C1E", onSurface: "#E2E2E5",
        surfaceVariant: "#44474E", onSurfaceVariant: "#C4C6D0",
        surfaceContainerLowest: "#141618", surfaceContainerLow: "#1E2024", surfaceContainer: "#25272B",
        surfaceContainerHigh: "#2F3135", surfaceContainerHighest: "#3A3C40",
        error: "#FFB4AB", onError: "#690005", errorContainer: "#93000A", onErrorContainer: "#FFDAD6",
        outline: "#8C919A", outlineVariant: "#44474E", scrim: "#000000", success: "#90D6A3");

    public static ThemePalette FromScheme(ThemeColorSchemeDto? scheme, ThemePalette fallback)
    {
        if (scheme is null)
        {
            return fallback;
        }

        return new ThemePalette
        {
            Primary = ParseHex(scheme.Primary, fallback.Primary),
            OnPrimary = ParseHex(scheme.OnPrimary, fallback.OnPrimary),
            PrimaryContainer = ParseHex(scheme.PrimaryContainer, fallback.PrimaryContainer),
            OnPrimaryContainer = ParseHex(scheme.OnPrimaryContainer, fallback.OnPrimaryContainer),
            Secondary = ParseHex(scheme.Secondary, fallback.Secondary),
            OnSecondary = ParseHex(scheme.OnSecondary, fallback.OnSecondary),
            SecondaryContainer = ParseHex(scheme.SecondaryContainer, fallback.SecondaryContainer),
            OnSecondaryContainer = ParseHex(scheme.OnSecondaryContainer, fallback.OnSecondaryContainer),
            Background = ParseHex(scheme.Background, fallback.Background),
            OnBackground = ParseHex(scheme.OnBackground, fallback.OnBackground),
            Surface = ParseHex(scheme.Surface, fallback.Surface),
            OnSurface = ParseHex(scheme.OnSurface, fallback.OnSurface),
            SurfaceVariant = ParseHex(scheme.SurfaceVariant, fallback.SurfaceVariant),
            OnSurfaceVariant = ParseHex(scheme.OnSurfaceVariant, fallback.OnSurfaceVariant),
            SurfaceContainerLowest = ParseHex(scheme.SurfaceContainerLowest, fallback.SurfaceContainerLowest),
            SurfaceContainerLow = ParseHex(scheme.SurfaceContainerLow, fallback.SurfaceContainerLow),
            SurfaceContainer = ParseHex(scheme.SurfaceContainer, fallback.SurfaceContainer),
            SurfaceContainerHigh = ParseHex(scheme.SurfaceContainerHigh, fallback.SurfaceContainerHigh),
            SurfaceContainerHighest = ParseHex(scheme.SurfaceContainerHighest, fallback.SurfaceContainerHighest),
            Error = ParseHex(scheme.Error, fallback.Error),
            OnError = ParseHex(scheme.OnError, fallback.OnError),
            ErrorContainer = ParseHex(scheme.ErrorContainer, fallback.ErrorContainer),
            OnErrorContainer = ParseHex(scheme.OnErrorContainer, fallback.OnErrorContainer),
            Success = fallback.Success,
            Outline = ParseHex(scheme.Outline, fallback.Outline),
            OutlineVariant = ParseHex(scheme.OutlineVariant, fallback.OutlineVariant),
            Scrim = ParseHex(scheme.Scrim, fallback.Scrim),
        };
    }

    /// <summary>解析 Core 主题使用的 #RRGGBB / #AARRGGBB（与 Apple/Android 同一口径）。</summary>
    public static Color ParseHex(string? hex, Color fallback)
    {
        if (string.IsNullOrWhiteSpace(hex))
        {
            return fallback;
        }

        var raw = hex.Trim().TrimStart('#');
        if (raw.Length != 6 && raw.Length != 8)
        {
            return fallback;
        }

        try
        {
            var value = Convert.ToUInt32(raw, 16);
            return raw.Length == 8
                ? Color.FromArgb(
                    (byte)((value >> 24) & 0xFF),
                    (byte)((value >> 16) & 0xFF),
                    (byte)((value >> 8) & 0xFF),
                    (byte)(value & 0xFF))
                : Color.FromArgb(255, (byte)((value >> 16) & 0xFF), (byte)((value >> 8) & 0xFF), (byte)(value & 0xFF));
        }
        catch (FormatException)
        {
            return fallback;
        }
        catch (OverflowException)
        {
            return fallback;
        }
    }

    private static ThemePalette FromHex(
        string primary, string onPrimary, string primaryContainer, string onPrimaryContainer,
        string secondary, string onSecondary, string secondaryContainer, string onSecondaryContainer,
        string background, string onBackground, string surface, string onSurface,
        string surfaceVariant, string onSurfaceVariant,
        string surfaceContainerLowest, string surfaceContainerLow, string surfaceContainer,
        string surfaceContainerHigh, string surfaceContainerHighest,
        string error, string onError, string errorContainer, string onErrorContainer,
        string outline, string outlineVariant, string scrim, string success)
    {
        return new ThemePalette
        {
            Primary = ParseHex(primary, Colors.Black),
            OnPrimary = ParseHex(onPrimary, Colors.White),
            PrimaryContainer = ParseHex(primaryContainer, Colors.Gray),
            OnPrimaryContainer = ParseHex(onPrimaryContainer, Colors.Black),
            Secondary = ParseHex(secondary, Colors.Gray),
            OnSecondary = ParseHex(onSecondary, Colors.White),
            SecondaryContainer = ParseHex(secondaryContainer, Colors.LightGray),
            OnSecondaryContainer = ParseHex(onSecondaryContainer, Colors.Black),
            Background = ParseHex(background, Colors.White),
            OnBackground = ParseHex(onBackground, Colors.Black),
            Surface = ParseHex(surface, Colors.White),
            OnSurface = ParseHex(onSurface, Colors.Black),
            SurfaceVariant = ParseHex(surfaceVariant, Colors.LightGray),
            OnSurfaceVariant = ParseHex(onSurfaceVariant, Colors.DarkGray),
            SurfaceContainerLowest = ParseHex(surfaceContainerLowest, Colors.White),
            SurfaceContainerLow = ParseHex(surfaceContainerLow, Colors.WhiteSmoke),
            SurfaceContainer = ParseHex(surfaceContainer, Colors.LightGray),
            SurfaceContainerHigh = ParseHex(surfaceContainerHigh, Colors.LightGray),
            SurfaceContainerHighest = ParseHex(surfaceContainerHighest, Colors.LightGray),
            Error = ParseHex(error, Colors.Red),
            OnError = ParseHex(onError, Colors.White),
            ErrorContainer = ParseHex(errorContainer, Colors.MistyRose),
            OnErrorContainer = ParseHex(onErrorContainer, Colors.Maroon),
            Success = ParseHex(success, Colors.Green),
            Outline = ParseHex(outline, Colors.Gray),
            OutlineVariant = ParseHex(outlineVariant, Colors.Gray),
            Scrim = ParseHex(scrim, Colors.Black),
        };
    }
}

/// <summary>当前客户端解析后的主题：同时保留明/暗色板，供系统外观切换时复用。</summary>
public sealed class AppTheme
{
    public ThemePalette LightPalette { get; init; } = ThemePalette.LightFallback;
    public ThemePalette DarkPalette { get; init; } = ThemePalette.DarkFallback;
    public string Mode { get; init; } = "system";
    public bool IsDark { get; init; }
    public string ThemeName { get; init; } = "素笺默认";
    public ThemePalette Palette => IsDark ? DarkPalette : LightPalette;
}

public static class ThemeResolver
{
    public static AppTheme Resolve(
        LocalSettingsDto? settings,
        IReadOnlyList<BuiltinThemeDto> themes,
        bool systemDark)
    {
        var mode = settings?.AppearanceMode?.Trim().ToLowerInvariant() ?? "system";
        if (mode is not ("light" or "dark" or "system"))
        {
            mode = "system";
        }

        var selectedId = settings?.SelectedBuiltinThemeId ?? string.Empty;
        var builtin = themes.FirstOrDefault(item => string.Equals(item.ThemeId, selectedId, StringComparison.Ordinal))
            ?? themes.FirstOrDefault();

        var light = ThemePalette.FromScheme(builtin?.LightScheme, ThemePalette.LightFallback);
        var dark = ThemePalette.FromScheme(builtin?.DarkScheme, ThemePalette.DarkFallback);
        var isDark = mode == "dark" || (mode == "system" && systemDark);

        return new AppTheme
        {
            LightPalette = light,
            DarkPalette = dark,
            Mode = mode,
            IsDark = isDark,
            ThemeName = string.IsNullOrWhiteSpace(builtin?.Name) ? "素笺默认" : builtin!.Name,
        };
    }
}
