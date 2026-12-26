using System.Globalization;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Sujian.App.Services;
using Sujian.Core;
using Microsoft.UI.Text;

namespace Sujian.App.Views;

/// <summary>
/// 统计页：生涯条 + 固定四卡；时段卡与生涯条都在原位展开为左右分栏，
/// 展开区右侧永远是随当前区间切换的热力图，不跳新页、不弹第二层页面。
/// </summary>
public sealed partial class StatsPage : UserControl
{
    // 以下最小宽度与 XAML 中 ColumnDefinition 的 MinWidth 保持一致，
    // 保证四卡/三栏在窄窗口下仍保持原列数，只改为横向滚动。
    private const double MinCardsWidth = 888;          // 4 * 210 + 3 * 16
    private const double MinDetailWidth = 852;         // 220 + 260 + 340 + 2 * 16
    private const double MinLifetimeDetailWidth = 696; // 300 + 380 + 16

    private static readonly CultureInfo Culture = CultureInfo.InvariantCulture;

    private WritingStatsExplorerDto? _explorer;
    private string _expandedPreset = string.Empty;
    private string? _customStart;
    private string? _customEnd;
    private bool _busy;

    public StatsPage()
    {
        InitializeComponent();
        AppState.Instance.ThemeChanged += OnAppThemeChanged;
        CompanionText.Text = "素笺写作已陪伴您 — 天";
    }

    /// <summary>每次进入统计页都以 Core 的 last7Days 快照重置到四卡总览。</summary>
    public async Task RefreshAsync()
    {
        var explorer = await FetchAsync("last7Days", null, null);
        if (explorer is null)
        {
            return;
        }

        ApplyExplorer(explorer, string.Empty);
    }

    private async Task<WritingStatsExplorerDto?> FetchAsync(
        string preset,
        string? customStart,
        string? customEnd)
    {
        if (_busy)
        {
            return null;
        }

        _busy = true;
        SetBusy(true);
        ErrorBar.IsOpen = false;
        try
        {
            return await AppState.Instance.Core.GetWritingStatsExplorerAsync(preset, customStart, customEnd);
        }
        catch (Exception ex)
        {
            ErrorBar.Title = "读取统计失败";
            ErrorBar.Message = AppState.Describe(ex);
            ErrorBar.IsOpen = true;
            return null;
        }
        finally
        {
            _busy = false;
            SetBusy(false);
        }
    }

    private void ApplyExplorer(WritingStatsExplorerDto explorer, string expandedPreset)
    {
        _explorer = explorer;
        _expandedPreset = expandedPreset;
        RenderLifetime(explorer);
        RenderOverviewCards(explorer.PeriodCards);

        if (expandedPreset == "lifetime")
        {
            RenderRecords(LifetimeRecordsPanel, explorer.Selected.Records);
            LifetimeHeatmap.SetData(explorer.HistoryScope, explorer.Selected.Range, explorer.Selected.HeatmapDays);
        }
        else if (expandedPreset.Length > 0)
        {
            RenderDetailSummary(explorer.Selected, expandedPreset);
            RenderRecords(DetailRecordsPanel, explorer.Selected.Records);
            DetailHeatmap.SetData(explorer.HistoryScope, explorer.Selected.Range, explorer.Selected.HeatmapDays);
        }

        UpdateVisibility();
        UpdateWidthsDeferred();
    }

    private void RenderLifetime(WritingStatsExplorerDto explorer)
    {
        var lifetime = explorer.Lifetime;
        LifetimeTotalText.Text = DisplayFormat.Number(lifetime.TotalHumanTypedChars) + " 字";
        LifetimeRangeText.Text = DisplayFormat.DateRange(lifetime.FirstWritingDate, lifetime.LastWritingDate);
        LifetimeAverageText.Text =
            $"平均 {DisplayFormat.SpeedPerHour(lifetime.AverageCharsPerHour)} · {DisplayFormat.SpeedPerDay(lifetime.AverageCharsPerDay)}";
        var scope = DisplayFormat.HistoryScope(explorer.HistoryScope);
        var scopePrefix = scope.Length > 0 ? scope + " · " : string.Empty;
        LifetimeCoverageText.Text =
            $"{scopePrefix}计时覆盖 {DisplayFormat.Number(lifetime.TimedHumanTypedChars)} / {DisplayFormat.Number(lifetime.TotalHumanTypedChars)} 字 · 会话用时 {DisplayFormat.Duration(lifetime.MeasuredWritingSeconds)}";
        LifetimeDaysText.Text =
            $"共计 {lifetime.ElapsedCalendarDays} 天 · 写作 {lifetime.WritingDays} 天";
        CompanionText.Text = $"素笺写作已陪伴您 {lifetime.ElapsedCalendarDays} 天";
    }

    private void RenderOverviewCards(IReadOnlyList<WritingStatsPeriodCardDto> cards)
    {
        AssignCard(FindCard(cards, "last7Days"), Card7Total, Card7AvgHour, Card7AvgDay, Card7Range, isCustom: false);
        AssignCard(FindCard(cards, "last30Days"), Card30Total, Card30AvgHour, Card30AvgDay, Card30Range, isCustom: false);
        AssignCard(FindCard(cards, "last6Months"), Card6Total, Card6AvgHour, Card6AvgDay, Card6Range, isCustom: false);
        AssignCard(FindCard(cards, "custom"), CardCustomTotal, CardCustomAvgHour, CardCustomAvgDay, CardCustomRange, isCustom: true);
    }

    private static WritingStatsPeriodCardDto? FindCard(
        IReadOnlyList<WritingStatsPeriodCardDto>? cards,
        string preset) =>
        cards?.FirstOrDefault(card => string.Equals(card.Preset, preset, StringComparison.Ordinal));

    private static void AssignCard(
        WritingStatsPeriodCardDto? card,
        TextBlock total,
        TextBlock avgHour,
        TextBlock avgDay,
        TextBlock range,
        bool isCustom)
    {
        if (card is null || (isCustom && !card.HasSelection))
        {
            total.Text = isCustom && (card is null || !card.HasSelection) ? "选择区间" : "—";
            avgHour.Text = "—";
            avgDay.Text = "—";
            range.Text = isCustom && (card is null || !card.HasSelection) ? "点击选择起止日期" : "—";
            return;
        }

        total.Text = DisplayFormat.Number(card.TotalHumanTypedChars) + " 字";
        avgHour.Text = card.AverageCharsPerHour.HasValue
            ? "平均 " + DisplayFormat.SpeedPerHour(card.AverageCharsPerHour)
            : "—";
        avgDay.Text = card.AverageCharsPerDay.HasValue
            ? "平均 " + DisplayFormat.SpeedPerDay(card.AverageCharsPerDay)
            : "—";
        range.Text = DisplayFormat.DateRange(card.Range);
    }

    private void RenderDetailSummary(WritingStatsSelectedPeriodDto selected, string fallbackPreset)
    {
        var preset = string.IsNullOrWhiteSpace(selected.Preset) ? fallbackPreset : selected.Preset;
        DetailPeriodTitle.Text = DisplayFormat.PresetTitle(preset);
        DetailPeriodTotal.Text = DisplayFormat.Number(selected.TotalHumanTypedChars) + " 字";
        DetailPeriodAvgHour.Text = selected.AverageCharsPerHour.HasValue
            ? "平均 " + DisplayFormat.SpeedPerHour(selected.AverageCharsPerHour)
            : "—";
        DetailPeriodAvgDay.Text = selected.AverageCharsPerDay.HasValue
            ? "平均 " + DisplayFormat.SpeedPerDay(selected.AverageCharsPerDay)
            : "—";
        DetailPeriodRange.Text = DisplayFormat.DateRange(selected.Range);
        var scope = DisplayFormat.HistoryScope(_explorer?.HistoryScope);
        var scopePrefix = scope.Length > 0 ? scope + " · " : string.Empty;
        DetailPeriodCoverageText.Text =
            $"{scopePrefix}计时覆盖 {DisplayFormat.Number(selected.TimedHumanTypedChars)} / {DisplayFormat.Number(selected.TotalHumanTypedChars)} 字 · 会话用时 {DisplayFormat.Duration(selected.MeasuredWritingSeconds)} · 写作 {selected.WritingDays} 天";
    }

    private void RenderRecords(StackPanel panel, WritingStatsRecordsDto? records)
    {
        panel.Children.Clear();
        records ??= new WritingStatsRecordsDto();
        var palette = AppState.Instance.CurrentTheme.Palette;
        var labelBrush = new SolidColorBrush(palette.OnSurfaceVariant);
        var valueBrush = new SolidColorBrush(palette.OnSurface);
        var dateBrush = new SolidColorBrush(palette.Outline);

        AddRecord(
            panel,
            labelBrush,
            valueBrush,
            dateBrush,
            "最多码字日",
            FormatChars(records.BestDay),
            FormatRecordDate(records.BestDay));
        AddRecord(
            panel,
            labelBrush,
            valueBrush,
            dateBrush,
            "单小时最多码字",
            FormatChars(records.FastestHour),
            FormatRecordDate(records.FastestHour));
        AddRecord(
            panel,
            labelBrush,
            valueBrush,
            dateBrush,
            "最长码字",
            FormatDuration(records.LongestSession),
            FormatRecordDate(records.LongestSession));
        AddRecord(
            panel,
            labelBrush,
            valueBrush,
            dateBrush,
            "连续码字",
            FormatDays(records.LongestStreak),
            FormatRecordDate(records.LongestStreak));
    }

    private static void AddRecord(
        StackPanel panel,
        Brush labelBrush,
        Brush valueBrush,
        Brush dateBrush,
        string label,
        string value,
        string date)
    {
        var entry = new StackPanel { Spacing = 2 };
        entry.Children.Add(new TextBlock
        {
            Text = label,
            FontSize = 13,
            Foreground = labelBrush,
        });
        entry.Children.Add(new TextBlock
        {
            Text = value,
            FontSize = 18,
            FontWeight = FontWeights.SemiBold,
            Foreground = valueBrush,
            TextWrapping = TextWrapping.Wrap,
        });
        if (date.Length > 0)
        {
            entry.Children.Add(new TextBlock
            {
                Text = date,
                FontSize = 12,
                Foreground = dateBrush,
                TextWrapping = TextWrapping.Wrap,
            });
        }

        panel.Children.Add(entry);
    }

    private static string FormatChars(WritingStatsRecordDto? record)
    {
        if (record?.Value is null)
        {
            return "—";
        }

        return DisplayFormat.Number(record.Value.Value) + " 字";
    }

    private static string FormatDuration(WritingStatsRecordDto? record)
    {
        if (record?.Value is null)
        {
            return "—";
        }

        return DisplayFormat.Duration(record.Value.Value);
    }

    private static string FormatDays(WritingStatsRecordDto? record)
    {
        if (record?.Value is null)
        {
            return "—";
        }

        return DisplayFormat.Number(record.Value.Value) + " 天";
    }

    private static string FormatRecordDate(WritingStatsRecordDto? record)
    {
        if (record is null || string.IsNullOrWhiteSpace(record.Date))
        {
            return string.Empty;
        }

        var start = DisplayFormat.Date(record.Date);
        if (string.IsNullOrWhiteSpace(record.EndDate))
        {
            return start;
        }

        return start + " – " + DisplayFormat.Date(record.EndDate);
    }

    private void UpdateVisibility()
    {
        var hasExpanded = _expandedPreset.Length > 0;
        var lifetimeExpanded = _expandedPreset == "lifetime";
        OverviewSection.Visibility = hasExpanded ? Visibility.Collapsed : Visibility.Visible;
        LifetimeDetailScroller.Visibility = lifetimeExpanded ? Visibility.Visible : Visibility.Collapsed;
        DetailScroller.Visibility = hasExpanded && !lifetimeExpanded ? Visibility.Visible : Visibility.Collapsed;
        LifetimeChevron.Text = lifetimeExpanded ? "▾" : "▸";
    }

    private async void OnPresetCardClick(object sender, RoutedEventArgs e)
    {
        if (_busy || sender is not Button { Tag: string preset })
        {
            return;
        }

        string? start = null;
        string? end = null;
        if (preset == "custom")
        {
            var picked = await PickDateRangeAsync();
            if (picked is null)
            {
                return;
            }

            start = picked.Value.Start;
            end = picked.Value.End;
        }

        var explorer = await FetchAsync(preset, start, end);
        if (explorer is null)
        {
            return;
        }

        if (preset == "custom")
        {
            _customStart = explorer.Selected.Range.StartDate;
            _customEnd = explorer.Selected.Range.EndDate;
        }

        ApplyExplorer(explorer, preset);
    }

    private async void OnLifetimeHeaderClick(object sender, RoutedEventArgs e)
    {
        if (_busy)
        {
            return;
        }

        if (_expandedPreset == "lifetime")
        {
            CollapseToOverview();
            return;
        }

        var explorer = await FetchAsync("lifetime", null, null);
        if (explorer is null)
        {
            return;
        }

        ApplyExplorer(explorer, "lifetime");
    }

    private void OnDetailBackClick(object sender, RoutedEventArgs e)
    {
        CollapseToOverview();
    }

    private void CollapseToOverview()
    {
        if (_expandedPreset.Length == 0)
        {
            return;
        }

        _expandedPreset = string.Empty;
        UpdateVisibility();
        UpdateWidthsDeferred();
    }

    private async void OnRetryClick(object sender, RoutedEventArgs e)
    {
        await RefreshAsync();
    }

    private async Task<(string Start, string End)?> PickDateRangeAsync()
    {
        if (XamlRoot is null)
        {
            return null;
        }

        var startValue = DateTime.Today.AddDays(-6);
        var endValue = DateTime.Today;
        if (!string.IsNullOrWhiteSpace(_customStart)
            && DateTime.TryParseExact(_customStart, "yyyy-MM-dd", Culture, DateTimeStyles.None, out var savedStart))
        {
            startValue = savedStart;
        }

        if (!string.IsNullOrWhiteSpace(_customEnd)
            && DateTime.TryParseExact(_customEnd, "yyyy-MM-dd", Culture, DateTimeStyles.None, out var savedEnd))
        {
            endValue = savedEnd;
        }

        if (endValue < startValue)
        {
            startValue = endValue.AddDays(-6);
        }

        var startPicker = new CalendarDatePicker
        {
            Header = "开始日期",
            Date = new DateTimeOffset(startValue),
            HorizontalAlignment = HorizontalAlignment.Stretch,
        };
        var endPicker = new CalendarDatePicker
        {
            Header = "结束日期",
            Date = new DateTimeOffset(endValue),
            HorizontalAlignment = HorizontalAlignment.Stretch,
        };
        var validation = new TextBlock
        {
            TextWrapping = TextWrapping.Wrap,
            Foreground = new SolidColorBrush(AppState.Instance.CurrentTheme.Palette.Error),
        };
        var panel = new StackPanel { Spacing = 12 };
        panel.Children.Add(startPicker);
        panel.Children.Add(endPicker);
        panel.Children.Add(validation);

        var dialog = new ContentDialog
        {
            XamlRoot = XamlRoot,
            Title = "自选区间",
            Content = panel,
            PrimaryButtonText = "查看",
            CloseButtonText = "取消",
            DefaultButton = ContentDialogButton.Primary,
        };
        dialog.PrimaryButtonClick += (_, args) =>
        {
            if (startPicker.Date is null || endPicker.Date is null)
            {
                validation.Text = "请选择开始和结束日期";
                args.Cancel = true;
                return;
            }

            if (startPicker.Date.Value.Date > endPicker.Date.Value.Date)
            {
                validation.Text = "开始日期不能晚于结束日期";
                args.Cancel = true;
            }
        };

        var result = await dialog.ShowAsync();
        if (result != ContentDialogResult.Primary
            || startPicker.Date is null
            || endPicker.Date is null)
        {
            return null;
        }

        var start = startPicker.Date.Value.Date;
        var end = endPicker.Date.Value.Date;
        return (
            start.ToString("yyyy-MM-dd", Culture),
            end.ToString("yyyy-MM-dd", Culture));
    }

    private void SetBusy(bool busy)
    {
        Busy.Visibility = busy ? Visibility.Visible : Visibility.Collapsed;
        Busy.IsActive = busy;
    }

    private void OnAppThemeChanged()
    {
        // ThemeManager 在壳层先更新资源、本页再重绘动态记录文字与热力图，
        // 用调度器排队保证取到的是本次主题应用后的色板。
        DispatcherQueue.TryEnqueue(() =>
        {
            if (_explorer is null)
            {
                return;
            }

            if (_expandedPreset == "lifetime")
            {
                RenderRecords(LifetimeRecordsPanel, _explorer.Selected.Records);
                LifetimeHeatmap.RefreshTheme();
            }
            else if (_expandedPreset.Length > 0)
            {
                RenderRecords(DetailRecordsPanel, _explorer.Selected.Records);
                DetailHeatmap.RefreshTheme();
            }
        });
    }

    private void OnCardsScrollerSizeChanged(object sender, SizeChangedEventArgs e)
    {
        SetGridWidth(CardsGrid, e.NewSize.Width, MinCardsWidth);
    }

    private void OnDetailScrollerSizeChanged(object sender, SizeChangedEventArgs e)
    {
        SetGridWidth(DetailGrid, e.NewSize.Width, MinDetailWidth);
    }

    private void OnLifetimeDetailScrollerSizeChanged(object sender, SizeChangedEventArgs e)
    {
        SetGridWidth(LifetimeDetailGrid, e.NewSize.Width, MinLifetimeDetailWidth);
    }

    private void UpdateWidthsDeferred()
    {
        DispatcherQueue.TryEnqueue(() =>
        {
            if (OverviewSection.Visibility == Visibility.Visible)
            {
                SetGridWidth(CardsGrid, CardsScroller.ActualWidth, MinCardsWidth);
            }

            if (DetailScroller.Visibility == Visibility.Visible)
            {
                SetGridWidth(DetailGrid, DetailScroller.ActualWidth, MinDetailWidth);
            }

            if (LifetimeDetailScroller.Visibility == Visibility.Visible)
            {
                SetGridWidth(LifetimeDetailGrid, LifetimeDetailScroller.ActualWidth, MinLifetimeDetailWidth);
            }
        });
    }

    private static void SetGridWidth(FrameworkElement grid, double availableWidth, double minWidth)
    {
        if (availableWidth <= 0)
        {
            return;
        }

        var target = Math.Max(availableWidth, minWidth);
        if (double.IsNaN(grid.Width) || Math.Abs(grid.Width - target) > 0.5)
        {
            grid.Width = target;
        }
    }
}
