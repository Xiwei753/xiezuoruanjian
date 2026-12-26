using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Input;
using Sujian.App.Services;
using Sujian.Core;
using Windows.System;

namespace Sujian.App.Views;

/// <summary>
/// 宽屏设置浮层：两列分类、单卡展开。设置直接读写共享 Core 的 LocalSettingsDto，
/// 本类只保存临时输入状态与搜索过滤，关闭时刷新 Core 保存队列，不改变底层页面。
/// </summary>
public sealed partial class SettingsOverlay : UserControl
{
    private sealed class CardSpec
    {
        public required string Key { get; init; }
        public required Border Card { get; init; }
        public required StackPanel Body { get; init; }
        public required TextBlock Chevron { get; init; }
        public required string Title { get; init; }
        public required string Keywords { get; init; }
    }

    private readonly List<CardSpec> _cards = new();
    private readonly HashSet<string> _expanded = new(StringComparer.Ordinal) { "Appearance" };
    private bool _loading;

    public event Action? Closed;

    public SettingsOverlay()
    {
        InitializeComponent();
        _cards.Add(new CardSpec
        {
            Key = "Appearance",
            Card = AppearanceCard,
            Body = AppearanceBody,
            Chevron = AppearanceChevron,
            Title = "外观",
            Keywords = "外观 主题 明暗 浅色 深色 跟随系统 内置主题 配色",
        });
        _cards.Add(new CardSpec
        {
            Key = "Editor",
            Card = EditorCard,
            Body = EditorBody,
            Chevron = EditorChevron,
            Title = "编辑器",
            Keywords = "编辑器 字号 字体 行距 段落 缩进 首行缩进",
        });
        _cards.Add(new CardSpec
        {
            Key = "Sync",
            Card = SyncCard,
            Body = SyncBody,
            Chevron = SyncChevron,
            Title = "保存和同步",
            Keywords = "保存 自动保存 延迟 同步 设备 冲突",
        });
        _cards.Add(new CardSpec
        {
            Key = "Diagnostics",
            Card = DiagnosticsCard,
            Body = DiagnosticsBody,
            Chevron = DiagnosticsChevron,
            Title = "诊断与日志",
            Keywords = "诊断 日志 详细 日志目录 本地",
        });
        _cards.Add(new CardSpec
        {
            Key = "About",
            Card = AboutCard,
            Body = AboutBody,
            Chevron = AboutChevron,
            Title = "关于",
            Keywords = "关于 版本 设备 数据 目录 Core Rust 路径",
        });
    }

    /// <summary>每次打开时从 Core 当前快照重新填充控件，不保留上次弹窗中的旧值。</summary>
    public Task OpenAsync()
    {
        var settings = AppState.Instance.Settings;
        if (settings is null)
        {
            return Task.CompletedTask;
        }

        _loading = true;
        try
        {
            var ranges = AppState.Instance.Ranges;
            var fontRange = ResolveRange(ranges?.FontSize, 12, 32, 1);
            var lineRange = ResolveRange(ranges?.LineSpacing, 1.2, 2.4, 0.05);
            var delayRange = ResolveRange(ranges?.AutoSaveDelayMs, 500, 15000, 500);

            FontSizeSlider.Minimum = fontRange.Min;
            FontSizeSlider.Maximum = fontRange.Max;
            FontSizeSlider.StepFrequency = fontRange.Step;
            FontSizeSlider.Value = Math.Clamp((double)settings.EditorFontSize, fontRange.Min, fontRange.Max);

            LineSpacingSlider.Minimum = lineRange.Min;
            LineSpacingSlider.Maximum = lineRange.Max;
            LineSpacingSlider.StepFrequency = lineRange.Step;
            LineSpacingSlider.Value = Math.Clamp(
                (double)settings.EditorLineSpacingMultiplier,
                lineRange.Min,
                lineRange.Max);

            AutoSaveDelaySlider.Minimum = delayRange.Min;
            AutoSaveDelaySlider.Maximum = delayRange.Max;
            AutoSaveDelaySlider.StepFrequency = delayRange.Step;
            AutoSaveDelaySlider.Value = Math.Clamp(
                (double)settings.AutoSaveDelayMs,
                delayRange.Min,
                delayRange.Max);
            AutoSaveDelaySlider.IsEnabled = settings.AutoSaveEnabled;

            AutoIndentToggle.IsOn = settings.AutoIndentEnabled;
            AutoSaveToggle.IsOn = settings.AutoSaveEnabled;
            DiagnosticsEnabledToggle.IsOn = settings.DiagnosticsEnabled;
            DiagnosticsVerboseToggle.IsOn = settings.DiagnosticsVerbose;

            var mode = (settings.AppearanceMode ?? string.Empty).Trim().ToLowerInvariant();
            AppearanceModeCombo.SelectedIndex = mode switch
            {
                "light" => 1,
                "dark" => 2,
                _ => 0,
            };

            ThemeCombo.ItemsSource = AppState.Instance.Themes;
            var selectedThemeIndex = FindThemeIndex(settings.SelectedBuiltinThemeId);
            ThemeCombo.SelectedIndex = selectedThemeIndex;

            UpdateValueLabels(
                settings.EditorFontSize,
                settings.EditorLineSpacingMultiplier,
                settings.AutoSaveDelayMs);

            var paths = AppState.Instance.Paths;
            var version = typeof(SettingsOverlay).Assembly.GetName().Version;
            AboutVersionText.Text = $"版本 v{version?.ToString(3) ?? "0.1.0"}";
            var deviceId = AppState.Instance.DeviceId;
            DeviceIdText.Text = "设备 ID：" + (string.IsNullOrWhiteSpace(deviceId) ? "—" : deviceId);
            DataRootText.Text = "Core 数据目录：" + (paths?.AppDataRoot ?? "—");
            LogDirText.Text = "日志目录：" + (paths?.LogDir ?? "—");

            SearchBox.Text = string.Empty;
        }
        finally
        {
            _loading = false;
        }

        ApplyCardFilter();
        CloseButton.Focus(FocusState.Programmatic);
        return Task.CompletedTask;
    }

    private int FindThemeIndex(string? selectedId)
    {
        var themes = AppState.Instance.Themes;
        if (themes.Count == 0)
        {
            return -1;
        }

        for (var index = 0; index < themes.Count; index++)
        {
            if (string.Equals(themes[index].ThemeId, selectedId, StringComparison.Ordinal))
            {
                return index;
            }
        }

        return 0;
    }

    private static (double Min, double Max, double Step) ResolveRange(
        SettingsRangeDto? range,
        double fallbackMin,
        double fallbackMax,
        double fallbackStep)
    {
        var min = range is { Min: > 0 } ? range.Min : fallbackMin;
        var max = range is { Max: > 0 } && range.Max > min ? range.Max : fallbackMax;
        var step = range is { Step: > 0 } ? range.Step : fallbackStep;
        return (min, max, step);
    }

    private void UpdateValueLabels(float fontSize, float lineSpacing, ulong delayMs)
    {
        FontSizeValue.Text = $"{fontSize:0.#}";
        LineSpacingValue.Text = $"{lineSpacing:0.00}×";
        AutoSaveDelayValue.Text = $"{delayMs / 1000.0:0.#} 秒";
    }

    private void OnOverlaySizeChanged(object sender, SizeChangedEventArgs e)
    {
        if (ActualWidth < 100 || ActualHeight < 100)
        {
            return;
        }

        // 手稿比例约 82% × 92%；窄窗口下给四周留出遮挡边距，不切换成手机设置页。
        Panel.Width = Math.Max(0, Math.Min(ActualWidth - 24, Math.Max(680, ActualWidth * 0.82)));
        Panel.Height = Math.Max(0, Math.Min(ActualHeight - 24, Math.Max(500, ActualHeight * 0.92)));
    }

    private void OnOverlayKeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key == VirtualKey.Escape)
        {
            e.Handled = true;
            _ = CloseAsync();
        }
    }

    private async void OnCloseClick(object sender, RoutedEventArgs e)
    {
        await CloseAsync();
    }

    private async Task CloseAsync()
    {
        await AppState.Instance.FlushSettingsAsync();
        Closed?.Invoke();
    }

    private void OnToggleCardClick(object sender, RoutedEventArgs e)
    {
        if (sender is not Button { Tag: string key } || !string.IsNullOrWhiteSpace(SearchBox.Text))
        {
            return;
        }

        if (!_expanded.Add(key))
        {
            _expanded.Remove(key);
        }

        ApplyCardFilter();
    }

    private void OnSearchChanged(object sender, TextChangedEventArgs e)
    {
        if (_cards.Count == 0)
        {
            return;
        }

        ApplyCardFilter();
    }

    private void ApplyCardFilter()
    {
        if (_cards.Count == 0)
        {
            return;
        }

        var query = SearchBox.Text?.Trim() ?? string.Empty;
        var any = false;
        foreach (var card in _cards)
        {
            var matched = query.Length == 0
                || Contains(card.Title, query)
                || Contains(card.Keywords, query);
            card.Card.Visibility = matched ? Visibility.Visible : Visibility.Collapsed;
            if (!matched)
            {
                continue;
            }

            any = true;
            var expanded = query.Length > 0 || _expanded.Contains(card.Key);
            card.Body.Visibility = expanded ? Visibility.Visible : Visibility.Collapsed;
            card.Chevron.Text = expanded ? "▾" : "▸";
        }

        NoResults.Visibility = any ? Visibility.Collapsed : Visibility.Visible;
    }

    private static bool Contains(string source, string query) =>
        source.IndexOf(query, StringComparison.OrdinalIgnoreCase) >= 0;

    private void OnAppearanceModeChanged(object sender, SelectionChangedEventArgs e)
    {
        if (_loading || AppearanceModeCombo.SelectedItem is not ComboBoxItem { Tag: string mode })
        {
            return;
        }

        AppState.Instance.UpdateThemeSettings(settings =>
        {
            settings.AppearanceMode = mode;
            settings.ThemeMode = mode;
        });
    }

    private void OnThemeChanged(object sender, SelectionChangedEventArgs e)
    {
        if (_loading || ThemeCombo.SelectedItem is not BuiltinThemeDto theme)
        {
            return;
        }

        AppState.Instance.UpdateThemeSettings(settings => settings.SelectedBuiltinThemeId = theme.ThemeId);
    }

    private void OnFontSizeChanged(object sender, RangeBaseValueChangedEventArgs e)
    {
        if (_loading)
        {
            return;
        }

        var value = Math.Round(e.NewValue);
        FontSizeValue.Text = $"{value:0}";
        AppState.Instance.UpdateSettings(settings => settings.EditorFontSize = (float)value);
    }

    private void OnLineSpacingChanged(object sender, RangeBaseValueChangedEventArgs e)
    {
        if (_loading)
        {
            return;
        }

        var value = Math.Round(e.NewValue, 2);
        LineSpacingValue.Text = $"{value:0.00}×";
        AppState.Instance.UpdateSettings(settings => settings.EditorLineSpacingMultiplier = (float)value);
    }

    private void OnAutoSaveDelayChanged(object sender, RangeBaseValueChangedEventArgs e)
    {
        if (_loading)
        {
            return;
        }

        var value = (ulong)Math.Max(0, Math.Round(e.NewValue));
        AutoSaveDelayValue.Text = $"{value / 1000.0:0.#} 秒";
        AppState.Instance.UpdateSettings(settings => settings.AutoSaveDelayMs = value);
    }

    private void OnAutoIndentToggled(object sender, RoutedEventArgs e)
    {
        if (_loading)
        {
            return;
        }

        var isOn = AutoIndentToggle.IsOn;
        AppState.Instance.UpdateSettings(settings => settings.AutoIndentEnabled = isOn);
    }

    private void OnAutoSaveToggled(object sender, RoutedEventArgs e)
    {
        if (_loading)
        {
            return;
        }

        var isOn = AutoSaveToggle.IsOn;
        AutoSaveDelaySlider.IsEnabled = isOn;
        AppState.Instance.UpdateSettings(settings => settings.AutoSaveEnabled = isOn);
    }

    private void OnDiagnosticsEnabledToggled(object sender, RoutedEventArgs e)
    {
        if (_loading)
        {
            return;
        }

        var isOn = DiagnosticsEnabledToggle.IsOn;
        AppState.Instance.UpdateSettings(settings => settings.DiagnosticsEnabled = isOn);
    }

    private void OnDiagnosticsVerboseToggled(object sender, RoutedEventArgs e)
    {
        if (_loading)
        {
            return;
        }

        var isOn = DiagnosticsVerboseToggle.IsOn;
        AppState.Instance.UpdateSettings(settings => settings.DiagnosticsVerbose = isOn);
    }
}
