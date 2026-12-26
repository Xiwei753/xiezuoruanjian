using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Media;

namespace Sujian.App.Services;

/// <summary>
/// 把 Core 主题色板写进 App.xaml 的 ThemeDictionaries，再切换根元素 RequestedTheme。
/// WinUI 的 {ThemeResource} 会在主题切换时重新求值，页面不需要逐个绑定画笔。
/// </summary>
public static class ThemeManager
{
    private static readonly (string Key, Func<ThemePalette, Windows.UI.Color> Select)[] BrushMap =
    {
        ("SujianBackgroundBrush", p => p.Background),
        ("SujianSurfaceLowestBrush", p => p.SurfaceContainerLowest),
        ("SujianCardBrush", p => p.SurfaceContainerLow),
        ("SujianSurfaceBrush", p => p.SurfaceContainer),
        ("SujianSurfaceHighBrush", p => p.SurfaceContainerHigh),
        ("SujianSurfaceHighestBrush", p => p.SurfaceContainerHighest),
        ("SujianRailBrush", p => p.SurfaceContainerLow),
        ("SujianTopBarBrush", p => p.SurfaceContainerLow),
        ("SujianHoverBrush", p => p.SurfaceContainer),
        ("SujianBorderBrush", p => WithAlpha(p.OutlineVariant, 0x8C)),
        ("SujianTextBrush", p => p.OnSurface),
        ("SujianSecondaryTextBrush", p => p.OnSurfaceVariant),
        ("SujianMutedTextBrush", p => p.Outline),
        ("SujianAccentBrush", p => p.Primary),
        ("SujianOnAccentBrush", p => p.OnPrimary),
        ("SujianAccentContainerBrush", p => p.PrimaryContainer),
        ("SujianOnAccentContainerBrush", p => p.OnPrimaryContainer),
        ("SujianSelectedBrush", p => p.SecondaryContainer),
        ("SujianErrorBrush", p => p.Error),
        ("SujianErrorContainerBrush", p => p.ErrorContainer),
        ("SujianOnErrorContainerBrush", p => p.OnErrorContainer),
        ("SujianSuccessBrush", p => p.Success),
        ("SujianEditorBrush", p => p.SurfaceContainerLowest),
        ("SujianScrimBrush", p => WithAlpha(p.Scrim, 0x52)),
    };

    public static void Apply(FrameworkElement root, AppTheme theme)
    {
        // 固定使用解析后的有效色板，避免根元素与 App 默认主题不一致；
        // 系统外观由 AppState 监听并在后台切换时重新调用 Apply。
        SetDictionary("Light", theme.Palette);
        SetDictionary("Dark", theme.Palette);
        root.RequestedTheme = theme.IsDark ? ElementTheme.Dark : ElementTheme.Light;
    }

    private static void SetDictionary(string key, ThemePalette palette)
    {
        var dictionaries = Application.Current.Resources.ThemeDictionaries;
        if (!dictionaries.TryGetValue(key, out var value) || value is not ResourceDictionary dictionary)
        {
            return;
        }

        foreach (var (brushKey, select) in BrushMap)
        {
            dictionary[brushKey] = new SolidColorBrush(select(palette));
        }
    }

    private static Windows.UI.Color WithAlpha(Windows.UI.Color color, byte alpha) =>
        Windows.UI.Color.FromArgb(alpha, color.R, color.G, color.B);
}
