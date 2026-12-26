using System.Text.Json;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Documents;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Sujian.App.Services;
using Microsoft.UI.Text;

namespace Sujian.App.Views;

/// <summary>搜索结果的目标位置（来自 Core SearchTarget 的 camelCase JSON）。</summary>
public sealed class SearchTargetItem
{
    public string ProjectId { get; init; } = string.Empty;
    public string VolumeId { get; init; } = string.Empty;
    public string ChapterId { get; init; } = string.Empty;
}

/// <summary>Core 搜索页里的一条结果。</summary>
public sealed class SearchResultItem
{
    public string ObjectId { get; init; } = string.Empty;
    public string Title { get; init; } = string.Empty;
    public string Path { get; init; } = string.Empty;
    public string Summary { get; init; } = string.Empty;
    public string Field { get; init; } = string.Empty;
    public string Scope { get; init; } = string.Empty;
    public IReadOnlyList<int[]> SummaryMatchRanges { get; init; } = Array.Empty<int[]>();
    public SearchTargetItem Target { get; init; } = new();

    public string DisplayTitle => string.IsNullOrWhiteSpace(Title) ? "未命名" : Title;
    public string PathText => string.IsNullOrWhiteSpace(Path) ? "—" : Path;
    public string SummaryText => string.IsNullOrWhiteSpace(Summary) ? "—" : Summary;

    public static (List<SearchResultItem> Items, string? NextCursor) ParsePage(JsonElement page)
    {
        var items = new List<SearchResultItem>();
        string? nextCursor = null;
        if (page.ValueKind != JsonValueKind.Object)
        {
            return (items, nextCursor);
        }

        if (page.TryGetProperty("nextCursor", out var cursor) && cursor.ValueKind == JsonValueKind.String)
        {
            nextCursor = cursor.GetString();
        }

        if (page.TryGetProperty("items", out var array) && array.ValueKind == JsonValueKind.Array)
        {
            foreach (var element in array.EnumerateArray())
            {
                var item = ParseItem(element);
                if (item is not null)
                {
                    items.Add(item);
                }
            }
        }

        return (items, nextCursor);
    }

    private static SearchResultItem? ParseItem(JsonElement element)
    {
        if (element.ValueKind != JsonValueKind.Object)
        {
            return null;
        }

        var target = new SearchTargetItem();
        if (element.TryGetProperty("target", out var targetElement)
            && targetElement.ValueKind == JsonValueKind.Object)
        {
            target = new SearchTargetItem
            {
                ProjectId = ReadString(targetElement, "projectId"),
                VolumeId = ReadString(targetElement, "volumeId"),
                ChapterId = ReadString(targetElement, "chapterId"),
            };
        }

        var ranges = new List<int[]>();
        if (element.TryGetProperty("summaryMatchRanges", out var rangeArray)
            && rangeArray.ValueKind == JsonValueKind.Array)
        {
            foreach (var pair in rangeArray.EnumerateArray())
            {
                if (pair.ValueKind != JsonValueKind.Array || pair.GetArrayLength() < 2)
                {
                    continue;
                }

                var startElement = pair[0];
                var endElement = pair[1];
                if (startElement.ValueKind == JsonValueKind.Number
                    && endElement.ValueKind == JsonValueKind.Number
                    && startElement.TryGetInt32(out var start)
                    && endElement.TryGetInt32(out var end))
                {
                    ranges.Add(new[] { start, end });
                }
            }
        }

        return new SearchResultItem
        {
            ObjectId = ReadString(element, "objectId"),
            Title = ReadString(element, "title"),
            Path = ReadString(element, "path"),
            Summary = ReadString(element, "summary"),
            Field = ReadString(element, "field"),
            Scope = ReadString(element, "scope"),
            SummaryMatchRanges = ranges,
            Target = target,
        };
    }

    private static string ReadString(JsonElement element, string name) =>
        element.TryGetProperty(name, out var value) && value.ValueKind == JsonValueKind.String
            ? value.GetString() ?? string.Empty
            : string.Empty;
}

/// <summary>
/// 全局搜索浮层：输入/过滤/翻页/越过原文定位全部委托 Core 的搜索页接口，
/// 这里只负责防抖、结果展示、命中高亮和把点击结果交回壳层导航。
/// </summary>
public sealed partial class SearchOverlay : UserControl
{
    private const int PageLimit = 40;
    private readonly List<SearchResultItem> _results = new();
    private CancellationTokenSource? _debounce;
    private int _requestSerial;
    private bool _open;
    private bool _loading;
    private bool _loadingMore;
    private bool _searched;
    private bool _themeSubscribed;
    private bool _preparingQuery;
    private string? _nextCursor;
    private string _selectedScope = "all";
    private string _message = string.Empty;

    /// <summary>浮层关闭后触发；由壳层恢复覆盖前的页面状态。</summary>
    public event Action? Closed;

    /// <summary>点击结果时的导航回调，参数为 projectId、volumeId?、chapterId?。</summary>
    public Func<string, string?, string?, Task>? OpenLocationAsync { get; set; }

    public SearchOverlay()
    {
        InitializeComponent();
        Unloaded += OnUnloaded;
    }

    /// <summary>清空上次搜索并显示浮层；initialQuery 非空时立即搜索一次。</summary>
    public async Task OpenAsync(string initialQuery = "")
    {
        _open = true;
        Visibility = Visibility.Visible;
        SubscribeTheme();
        CancelDebounce();
        _requestSerial++;
        _results.Clear();
        _nextCursor = null;
        _searched = false;
        _loading = false;
        _loadingMore = false;
        _message = string.Empty;
        _selectedScope = "all";
        UpdateScopeVisuals();

        var query = initialQuery ?? string.Empty;
        _preparingQuery = true;
        try
        {
            QueryBox.Text = query;
        }
        finally
        {
            _preparingQuery = false;
        }

        UpdateState();
        if (!string.IsNullOrWhiteSpace(query))
        {
            await ExecuteSearchAsync(append: false);
        }

        FocusQuery();
    }

    /// <summary>关闭浮层并取消在途搜索/防抖；只触发一次 Closed。</summary>
    public void Close()
    {
        if (!_open)
        {
            return;
        }

        _open = false;
        CancelDebounce();
        _requestSerial++;
        _loading = false;
        _loadingMore = false;
        UnsubscribeTheme();
        Visibility = Visibility.Collapsed;
        Closed?.Invoke();
    }

    private void FocusQuery()
    {
        DispatcherQueue.TryEnqueue(() =>
        {
            if (!_open)
            {
                return;
            }

            QueryBox.Focus(FocusState.Programmatic);
            QueryBox.SelectAll();
        });
    }

    private void UpdateScopeVisuals()
    {
        ScopeAll.IsChecked = _selectedScope == "all";
        ScopeStarmaps.IsChecked = _selectedScope == "starmaps";
        ScopeNode.IsChecked = _selectedScope == "starmapNode";
        ScopeTitles.IsChecked = _selectedScope == "titles";
        ScopeSetting.IsChecked = _selectedScope == "setting";
        ScopeBody.IsChecked = _selectedScope == "chapterBody";
    }

    private void OnQueryTextChanged(object sender, TextChangedEventArgs e)
    {
        if (_preparingQuery)
        {
            return;
        }

        _message = string.Empty;
        _searched = false;
        _results.Clear();
        _nextCursor = null;
        _loading = false;
        _loadingMore = false;
        CancelDebounce();
        _requestSerial++;
        UpdateState();
        if (!string.IsNullOrWhiteSpace(QueryBox.Text))
        {
            ScheduleSearch();
        }
    }

    private async void OnQueryKeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key == Windows.System.VirtualKey.Escape)
        {
            e.Handled = true;
            Close();
            return;
        }

        if (e.Key == Windows.System.VirtualKey.Enter)
        {
            e.Handled = true;
            CancelDebounce();
            await ExecuteSearchAsync(append: false);
        }
    }

    private void ScheduleSearch()
    {
        CancelDebounce();
        var cts = new CancellationTokenSource();
        _debounce = cts;
        _ = DebounceAsync(cts);
    }

    private async Task DebounceAsync(CancellationTokenSource cts)
    {
        try
        {
            await Task.Delay(220, cts.Token).ConfigureAwait(false);
        }
        catch (OperationCanceledException)
        {
            return;
        }

        if (cts.IsCancellationRequested)
        {
            return;
        }

        DispatcherQueue.TryEnqueue(() =>
        {
            if (_open && ReferenceEquals(_debounce, cts))
            {
                _debounce = null;
                _ = ExecuteSearchAsync(append: false);
            }
        });
    }

    private void CancelDebounce()
    {
        var debounce = _debounce;
        if (debounce is null)
        {
            return;
        }

        _debounce = null;
        debounce.Cancel();
    }

    private async Task ExecuteSearchAsync(bool append)
    {
        var query = QueryBox.Text.Trim();
        if (query.Length == 0)
        {
            _message = string.Empty;
            _results.Clear();
            _nextCursor = null;
            _searched = false;
            _loading = false;
            _loadingMore = false;
            UpdateState();
            return;
        }

        if (append && (string.IsNullOrWhiteSpace(_nextCursor) || _loading || _loadingMore))
        {
            return;
        }

        var serial = ++_requestSerial;
        var cursor = append ? _nextCursor : null;
        _loading = !append;
        _loadingMore = append;
        _message = string.Empty;
        UpdateState();

        try
        {
            var page = await AppState.Instance.Core.GlobalSearchPageAsync(
                query,
                _selectedScope,
                PageLimit,
                cursor);
            if (serial != _requestSerial)
            {
                return;
            }

            var parsed = SearchResultItem.ParsePage(page);
            if (!append)
            {
                _results.Clear();
            }

            _results.AddRange(parsed.Items);
            _nextCursor = parsed.NextCursor;
            _searched = true;
        }
        catch (Exception ex)
        {
            if (serial != _requestSerial)
            {
                return;
            }

            if (!append)
            {
                _results.Clear();
                _nextCursor = null;
            }

            _searched = true;
            _message = "搜索失败：" + AppState.Describe(ex);
        }
        finally
        {
            if (serial == _requestSerial)
            {
                _loading = false;
                _loadingMore = false;
                UpdateState();
            }
        }
    }

    private void UpdateState()
    {
        var busy = _loading || _loadingMore;
        SearchBusy.IsActive = busy;
        SearchBusy.Visibility = busy ? Visibility.Visible : Visibility.Collapsed;

        MessageText.Text = _message;
        MessageText.Visibility = string.IsNullOrEmpty(_message) ? Visibility.Collapsed : Visibility.Visible;

        RebuildRows();

        var hasResults = _results.Count > 0;
        ResultsScroller.Visibility = hasResults ? Visibility.Visible : Visibility.Collapsed;
        if (hasResults || _loading)
        {
            EmptyText.Visibility = Visibility.Collapsed;
        }
        else
        {
            EmptyText.Visibility = Visibility.Visible;
            EmptyText.Text = _searched ? "没有找到匹配内容" : "输入关键词开始搜索";
        }

        FooterText.Text = hasResults ? $"已显示 {_results.Count} 条结果" : string.Empty;
        var canLoadMore = !string.IsNullOrWhiteSpace(_nextCursor);
        LoadMoreButton.Visibility = canLoadMore ? Visibility.Visible : Visibility.Collapsed;
        LoadMoreButton.IsEnabled = !busy;
        LoadMoreButton.Content = _loadingMore ? "正在加载…" : "加载更多";
    }

    private void RebuildRows()
    {
        ResultsHost.Children.Clear();
        if (_results.Count == 0)
        {
            return;
        }

        var palette = AppState.Instance.CurrentTheme.Palette;
        foreach (var item in _results)
        {
            ResultsHost.Children.Add(BuildRow(item, palette));
        }
    }

    private Button BuildRow(SearchResultItem item, ThemePalette palette)
    {
        var card = new Border
        {
            Background = new SolidColorBrush(palette.SurfaceContainerLow),
            BorderBrush = new SolidColorBrush(palette.OutlineVariant),
            BorderThickness = new Thickness(1),
            CornerRadius = new CornerRadius(8),
            Padding = new Thickness(12, 10, 12, 10),
        };
        card.PointerEntered += (_, _) => card.Background = new SolidColorBrush(palette.SurfaceContainer);
        card.PointerExited += (_, _) => card.Background = new SolidColorBrush(palette.SurfaceContainerLow);

        var stack = new StackPanel { Spacing = 3 };
        var header = new Grid();
        header.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        header.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });

        header.Children.Add(new TextBlock
        {
            Text = item.DisplayTitle,
            FontSize = 14,
            FontWeight = FontWeights.SemiBold,
            Foreground = new SolidColorBrush(palette.OnSurface),
            MaxLines = 1,
            TextTrimming = TextTrimming.CharacterEllipsis,
            VerticalAlignment = VerticalAlignment.Center,
        });

        var scopeLabel = ScopeLabel(item.Scope);
        if (!string.IsNullOrEmpty(scopeLabel))
        {
            var chip = new Border
            {
                Background = new SolidColorBrush(palette.PrimaryContainer),
                CornerRadius = new CornerRadius(9),
                Padding = new Thickness(8, 1, 8, 1),
                VerticalAlignment = VerticalAlignment.Center,
                Child = new TextBlock
                {
                    Text = scopeLabel,
                    FontSize = 11,
                    Foreground = new SolidColorBrush(palette.OnPrimaryContainer),
                },
            };
            Grid.SetColumn(chip, 1);
            header.Children.Add(chip);
        }

        stack.Children.Add(header);
        stack.Children.Add(new TextBlock
        {
            Text = item.PathText,
            FontSize = 12,
            Foreground = new SolidColorBrush(palette.OnSurfaceVariant),
            MaxLines = 1,
            TextTrimming = TextTrimming.CharacterEllipsis,
        });

        var summary = new TextBlock
        {
            FontSize = 13,
            TextWrapping = TextWrapping.Wrap,
            MaxLines = 3,
            TextTrimming = TextTrimming.CharacterEllipsis,
            Foreground = new SolidColorBrush(palette.OnSurface),
        };
        FillSummary(summary, item, new SolidColorBrush(palette.OnSurface), new SolidColorBrush(palette.Primary));
        stack.Children.Add(summary);
        card.Child = stack;

        var button = new Button
        {
            Style = (Style)Resources["ResultRowButtonStyle"],
            Content = card,
            Tag = item,
        };
        button.Click += OnResultClick;
        return button;
    }

    private void OnResultClick(object sender, RoutedEventArgs e)
    {
        if (sender is Button { Tag: SearchResultItem item })
        {
            _ = ActivateResultAsync(item);
        }
    }

    private async Task ActivateResultAsync(SearchResultItem item)
    {
        var target = item.Target;
        if (string.IsNullOrWhiteSpace(target.ProjectId))
        {
            _message = "这条结果没有关联的作品位置，暂时无法打开。";
            UpdateState();
            return;
        }

        var opener = OpenLocationAsync;
        Close();
        if (opener is null)
        {
            return;
        }

        try
        {
            await opener(target.ProjectId, NullIfWhiteSpace(target.VolumeId), NullIfWhiteSpace(target.ChapterId));
        }
        catch
        {
            // 导航失败由壳层就地提示；浮层已关闭，不在这里重复弹错。
        }
    }

    private async void OnScopeClick(object sender, RoutedEventArgs e)
    {
        if (sender is not FrameworkElement { Tag: string scope } || string.IsNullOrWhiteSpace(scope))
        {
            return;
        }

        var changed = !string.Equals(_selectedScope, scope, StringComparison.Ordinal);
        if (changed)
        {
            _selectedScope = scope;
            _message = string.Empty;
            _searched = false;
            _results.Clear();
            _nextCursor = null;
            _loading = false;
            _loadingMore = false;
            CancelDebounce();
            _requestSerial++;
        }

        UpdateScopeVisuals();
        if (string.IsNullOrWhiteSpace(QueryBox.Text))
        {
            UpdateState();
        }
        else if (changed)
        {
            await ExecuteSearchAsync(append: false);
        }
        else
        {
            UpdateState();
        }
    }

    private async void OnLoadMoreClick(object sender, RoutedEventArgs e)
    {
        await ExecuteSearchAsync(append: true);
    }

    private void OnCloseClick(object sender, RoutedEventArgs e)
    {
        Close();
    }

    private void OnScrimTapped(object sender, TappedRoutedEventArgs e)
    {
        if (IsInside(Panel, e.OriginalSource as DependencyObject))
        {
            return;
        }

        Close();
    }

    private void OnEscapeInvoked(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args)
    {
        args.Handled = true;
        Close();
    }

    private static bool IsInside(FrameworkElement ancestor, DependencyObject? source)
    {
        var current = source;
        while (current is not null)
        {
            if (ReferenceEquals(current, ancestor))
            {
                return true;
            }

            try
            {
                current = VisualTreeHelper.GetParent(current);
            }
            catch
            {
                // 命中文本内联等非可视节点时按“点中面板内容”处理，避免误关浮层。
                return true;
            }
        }

        return false;
    }

    private void SubscribeTheme()
    {
        if (_themeSubscribed)
        {
            return;
        }

        AppState.Instance.ThemeChanged += OnThemeChanged;
        _themeSubscribed = true;
    }

    private void UnsubscribeTheme()
    {
        if (!_themeSubscribed)
        {
            return;
        }

        AppState.Instance.ThemeChanged -= OnThemeChanged;
        _themeSubscribed = false;
    }

    private void OnThemeChanged()
    {
        if (_open)
        {
            RebuildRows();
        }
    }

    private void OnUnloaded(object sender, RoutedEventArgs e)
    {
        UnsubscribeTheme();
    }

    private static void FillSummary(
        TextBlock block,
        SearchResultItem item,
        SolidColorBrush normal,
        SolidColorBrush accent)
    {
        block.Inlines.Clear();
        var text = item.SummaryText;
        if (text.Length == 0)
        {
            block.Inlines.Add(new Run { Text = "—", Foreground = normal });
            return;
        }

        var marks = new List<(int Start, int End)>();
        foreach (var range in item.SummaryMatchRanges)
        {
            if (range.Length < 2)
            {
                continue;
            }

            var start = Utf16IndexForByte(text, Math.Max(0, range[0]));
            var end = Utf16IndexForByte(text, Math.Max(0, range[1]));
            if (end > start)
            {
                marks.Add((Math.Min(start, text.Length), Math.Min(end, text.Length)));
            }
        }

        marks.Sort((left, right) => left.Start != right.Start
            ? left.Start.CompareTo(right.Start)
            : left.End.CompareTo(right.End));

        var cursor = 0;
        foreach (var mark in marks)
        {
            if (mark.Start < cursor || mark.End <= mark.Start)
            {
                continue;
            }

            if (mark.Start > cursor)
            {
                block.Inlines.Add(new Run { Text = text[cursor..mark.Start], Foreground = normal });
            }

            block.Inlines.Add(new Run
            {
                Text = text[mark.Start..mark.End],
                Foreground = accent,
                FontWeight = FontWeights.SemiBold,
            });
            cursor = mark.End;
        }

        if (cursor < text.Length)
        {
            block.Inlines.Add(new Run { Text = text[cursor..], Foreground = normal });
        }
    }

    /// <summary>把 Core 返回的 UTF-8 字节偏移换算成 C# string（UTF-16）下标；越界按文本尾部处理。</summary>
    private static int Utf16IndexForByte(string text, int targetByte)
    {
        var bytes = 0;
        var index = 0;
        while (index < text.Length && bytes < targetByte)
        {
            var codePoint = char.IsHighSurrogate(text[index]) && index + 1 < text.Length
                ? char.ConvertToUtf32(text[index], text[index + 1])
                : text[index];
            var width = codePoint <= 0x7F ? 1 : codePoint <= 0x7FF ? 2 : codePoint <= 0xFFFF ? 3 : 4;
            if (bytes + width > targetByte)
            {
                break;
            }

            bytes += width;
            index += codePoint > 0xFFFF ? 2 : 1;
        }

        return index;
    }

    private static string ScopeLabel(string scope) => scope switch
    {
        "setting" => "设置",
        "chapterBody" => "正文",
        "chapterTitle" => "章节标题",
        "chapterNote" => "章节备注",
        "projectTitle" => "作品",
        "volumeTitle" => "卷",
        "starmapTitle" => "星图",
        "starmapNode" => "星图 · 节点",
        "starmapEdgeLabel" => "星图 · 连线",
        "starmapLink" => "星图 · 链接",
        "starmapEmbed" => "星图 · 嵌入",
        "annotationTag" => "标签",
        "annotationEntry" => "专有名词",
        "annotationLink" => "词条链接",
        _ => string.Empty,
    };

    private static string? NullIfWhiteSpace(string? value) =>
        string.IsNullOrWhiteSpace(value) ? null : value;
}
