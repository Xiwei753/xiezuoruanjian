using System.Globalization;
using Microsoft.UI;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Sujian.App.Services;
using Sujian.Core;
using Windows.UI;

namespace Sujian.App.Controls;

/// <summary>
/// 统计展开区右侧的每日热力图：只绘制 Core 返回的当前区间，
/// 自然周为列、周一至周日为行；缺失覆盖画空心格，未来日期不画，不塞整年日历。
/// </summary>
public sealed partial class HeatmapControl : UserControl
{
    private const double MinCellSize = 12;
    private const double MaxCellSize = 36;
    private const double CellGap = 3;
    private const double LeftGutter = 26;
    private const double TopGutter = 18;
    private const double RightPadding = 4;

    // 0..4 由 Core 分级；这里只映射到 accent 的透明度，不重算人工字数。
    private static readonly byte[] IntensityAlpha = { 0x26, 0x55, 0x80, 0xAE, 0xE0 };
    private static readonly string[] WeekdayLabels = { "一", "二", "三", "四", "五", "六", "日" };
    private static readonly CultureInfo Culture = CultureInfo.InvariantCulture;

    private IReadOnlyList<WritingStatsHeatmapDayDto> _days = Array.Empty<WritingStatsHeatmapDayDto>();
    private Dictionary<string, WritingStatsHeatmapDayDto> _daysByDate = new(StringComparer.Ordinal);
    private DateRangeDto? _range;
    private string _historyScope = string.Empty;
    private string? _selectedDate;
    private double _lastWidth = -1;

    public HeatmapControl()
    {
        InitializeComponent();
    }

    /// <summary>更新当前展开区间与每日数据；所有日期/字数/状态均来自 Core。</summary>
    public void SetData(
        string historyScope,
        DateRangeDto? range,
        IReadOnlyList<WritingStatsHeatmapDayDto>? days)
    {
        _historyScope = historyScope ?? string.Empty;
        _range = range;
        _days = days ?? Array.Empty<WritingStatsHeatmapDayDto>();
        _daysByDate = new Dictionary<string, WritingStatsHeatmapDayDto>(StringComparer.Ordinal);
        foreach (var day in _days)
        {
            if (!string.IsNullOrWhiteSpace(day.Date))
            {
                _daysByDate[day.Date] = day;
            }
        }

        _selectedDate = null;
        ScopeText.Text = DisplayFormat.HistoryScope(_historyScope);
        RangeText.Text = DisplayFormat.DateRange(range);
        var writingDays = _days
            .Where(day => string.Equals(day.Status, "known", StringComparison.OrdinalIgnoreCase)
                && day.HumanTypedChars > 0)
            .Select(day => day.Date)
            .Distinct(StringComparer.Ordinal)
            .Count();
        WritingDaysText.Text = $"写作 {writingDays} 天";
        UpdateSelectedText();
        Redraw();
    }

    /// <summary>主题切换时由统计页调用，重新取有效色板重绘。</summary>
    public void RefreshTheme()
    {
        Redraw();
    }

    private void OnControlSizeChanged(object sender, SizeChangedEventArgs e)
    {
        if (Math.Abs(e.NewSize.Width - _lastWidth) < 0.5)
        {
            return;
        }

        _lastWidth = e.NewSize.Width;
        Redraw();
    }

    private bool TryResolveRange(out DateTime start, out DateTime end)
    {
        start = default;
        end = default;

        if (_range is not null
            && TryParseDate(_range.StartDate, out var rangeStart)
            && TryParseDate(_range.EndDate, out var rangeEnd))
        {
            start = rangeStart;
            end = rangeEnd;
        }
        else
        {
            var parsed = new List<DateTime>();
            foreach (var day in _days)
            {
                if (TryParseDate(day.Date, out var date))
                {
                    parsed.Add(date);
                }
            }

            if (parsed.Count == 0)
            {
                return false;
            }

            start = parsed.Min();
            end = parsed.Max();
        }

        if (end < start)
        {
            (start, end) = (end, start);
        }

        return true;
    }

    private void Redraw()
    {
        _lastWidth = ActualWidth;
        HeatCanvas.Children.Clear();
        LegendPanel.Children.Clear();

        if (!TryResolveRange(out var start, out var end))
        {
            ScrollHost.Visibility = Visibility.Collapsed;
            EmptyText.Visibility = Visibility.Visible;
            return;
        }

        ScrollHost.Visibility = Visibility.Visible;
        EmptyText.Visibility = Visibility.Collapsed;

        var palette = AppState.Instance.CurrentTheme.Palette;
        var accent = palette.Primary;
        var textBrush = new SolidColorBrush(palette.OnSurfaceVariant);
        var mutedBrush = new SolidColorBrush(palette.Outline);
        var unknownStroke = new SolidColorBrush(Color.FromArgb(0x80, palette.OutlineVariant.R, palette.OutlineVariant.G, palette.OutlineVariant.B));
        var transparent = new SolidColorBrush(Colors.Transparent);

        var gridStart = start.AddDays(-WeekdayOffset(start));
        var gridEnd = end.AddDays(6 - WeekdayOffset(end));
        var weeks = ((int)(gridEnd - gridStart).TotalDays + 1) / 7;
        var availableWidth = ScrollHost.ViewportWidth > 1 ? ScrollHost.ViewportWidth : ActualWidth;
        if (availableWidth <= 1)
        {
            availableWidth = 320;
        }

        var usable = Math.Max(0, availableWidth - LeftGutter - RightPadding);
        var cell = Math.Clamp((usable - (weeks - 1) * CellGap) / weeks, MinCellSize, MaxCellSize);
        var gridWidth = weeks * cell + (weeks - 1) * CellGap;
        var offsetLeft = LeftGutter + Math.Max(0, (usable - gridWidth) / 2);
        var canvasWidth = Math.Max(availableWidth, offsetLeft + gridWidth + RightPadding);
        var canvasHeight = TopGutter + 7 * cell + 6 * CellGap + 2;
        HeatCanvas.Width = canvasWidth;
        HeatCanvas.Height = canvasHeight;

        // 周一..周日行标签。
        var weekdayFontSize = Math.Clamp(cell * 0.4, 9, 11);
        for (var row = 0; row < 7; row++)
        {
            var label = new TextBlock
            {
                Text = WeekdayLabels[row],
                FontSize = weekdayFontSize,
                Foreground = mutedBrush,
                IsHitTestVisible = false,
            };
            Canvas.SetLeft(label, 2);
            Canvas.SetTop(label, TopGutter + row * (cell + CellGap) + Math.Max(0, (cell - weekdayFontSize * 1.3) / 2));
            HeatCanvas.Children.Add(label);
        }

        var nextMonthLabelColumn = -1;
        for (var date = start; date <= end; date = date.AddDays(1))
        {
            var column = (int)((date - gridStart).TotalDays / 7);
            if (date == start || date.Day == 1)
            {
                var minColumnsBetweenLabels = Math.Max(2, (int)Math.Ceiling(30 / (cell + CellGap)));
                if (column >= nextMonthLabelColumn)
                {
                    var monthLabel = new TextBlock
                    {
                        Text = $"{date.Month}月",
                        FontSize = 11,
                        Foreground = mutedBrush,
                        IsHitTestVisible = false,
                    };
                    Canvas.SetLeft(monthLabel, offsetLeft + column * (cell + CellGap));
                    Canvas.SetTop(monthLabel, 1);
                    HeatCanvas.Children.Add(monthLabel);
                    nextMonthLabelColumn = column + minColumnsBetweenLabels;
                }
            }

            var key = date.ToString("yyyy-MM-dd", Culture);
            var hasRecord = _daysByDate.TryGetValue(key, out var day);
            var status = hasRecord ? (day!.Status ?? string.Empty).ToLowerInvariant() : string.Empty;
            if (status == "future")
            {
                continue;
            }

            if (!hasRecord && date > DateTime.Today)
            {
                continue;
            }

            var rowIndex = WeekdayOffset(date);
            var isKnown = hasRecord && status == "known";
            var isUnknown = !isKnown;
            var cellBorder = new Border
            {
                Width = cell,
                Height = cell,
                CornerRadius = new CornerRadius(Math.Min(4, cell / 4)),
                Tag = key,
            };

            if (isKnown)
            {
                var intensity = Math.Clamp((int)day!.Intensity, 0, 4);
                var alpha = IntensityAlpha[intensity];
                cellBorder.Background = new SolidColorBrush(Color.FromArgb(alpha, accent.R, accent.G, accent.B));
                cellBorder.BorderBrush = transparent;
                cellBorder.BorderThickness = new Thickness(0);
                ToolTipService.SetToolTip(
                    cellBorder,
                    $"{DisplayFormat.Date(key)} · {DisplayFormat.Number(day.HumanTypedChars)} 字（人工输入）");
            }
            else if (isUnknown)
            {
                // unknown 表示历史覆盖不完整或同步失败，不能当作“当天没写”。
                cellBorder.Background = transparent;
                cellBorder.BorderBrush = unknownStroke;
                cellBorder.BorderThickness = new Thickness(1);
                ToolTipService.SetToolTip(cellBorder, $"{DisplayFormat.Date(key)} · 历史覆盖不完整");
            }

            cellBorder.Tapped += OnCellTapped;
            Canvas.SetLeft(cellBorder, offsetLeft + column * (cell + CellGap));
            Canvas.SetTop(cellBorder, TopGutter + rowIndex * (cell + CellGap));
            HeatCanvas.Children.Add(cellBorder);
        }

        BuildLegend(accent, palette, transparent, unknownStroke, mutedBrush);
    }

    private void BuildLegend(
        Color accent,
        ThemePalette palette,
        Brush transparent,
        Brush unknownStroke,
        Brush textBrush)
    {
        LegendPanel.Children.Add(LegendText("少", textBrush));
        for (var level = 0; level < IntensityAlpha.Length; level++)
        {
            var alpha = IntensityAlpha[level];
            LegendPanel.Children.Add(new Border
            {
                Width = 12,
                Height = 12,
                CornerRadius = new CornerRadius(3),
                VerticalAlignment = VerticalAlignment.Center,
                Background = new SolidColorBrush(Color.FromArgb(alpha, accent.R, accent.G, accent.B)),
            });
        }

        LegendPanel.Children.Add(LegendText("多", textBrush));
        LegendPanel.Children.Add(new Border { Width = 10 });
        LegendPanel.Children.Add(new Border
        {
            Width = 12,
            Height = 12,
            CornerRadius = new CornerRadius(3),
            VerticalAlignment = VerticalAlignment.Center,
            Background = transparent,
            BorderBrush = unknownStroke,
            BorderThickness = new Thickness(1),
        });
        LegendPanel.Children.Add(LegendText("数据不完整", textBrush));
    }

    private static TextBlock LegendText(string text, Brush foreground) => new()
    {
        Text = text,
        FontSize = 11,
        Foreground = foreground,
        VerticalAlignment = VerticalAlignment.Center,
    };

    private void OnCellTapped(object sender, TappedRoutedEventArgs e)
    {
        if (sender is FrameworkElement { Tag: string date })
        {
            _selectedDate = date;
            UpdateSelectedText();
            e.Handled = true;
        }
    }

    private void UpdateSelectedText()
    {
        if (string.IsNullOrWhiteSpace(_selectedDate))
        {
            SelectedDayText.Text = "点击日期查看当天人工输入字数";
            return;
        }

        if (!_daysByDate.TryGetValue(_selectedDate, out var day))
        {
            SelectedDayText.Text = $"{DisplayFormat.Date(_selectedDate)} · 历史覆盖不完整，无法确认当天字数";
            return;
        }

        var status = (day.Status ?? string.Empty).ToLowerInvariant();
        SelectedDayText.Text = status switch
        {
            "known" => $"{DisplayFormat.Date(day.Date)} · {DisplayFormat.Number(day.HumanTypedChars)} 字（人工输入）",
            "future" => $"{DisplayFormat.Date(day.Date)} · 尚未到来",
            _ => $"{DisplayFormat.Date(day.Date)} · 历史覆盖不完整，无法确认当天字数",
        };
    }

    private static int WeekdayOffset(DateTime date) => ((int)date.DayOfWeek + 6) % 7;

    private static bool TryParseDate(string? value, out DateTime date)
    {
        if (string.IsNullOrWhiteSpace(value))
        {
            date = default;
            return false;
        }

        return DateTime.TryParseExact(
                value,
                "yyyy-MM-dd",
                Culture,
                DateTimeStyles.None,
                out date)
            || DateTime.TryParse(value, Culture, DateTimeStyles.None, out date);
    }
}
