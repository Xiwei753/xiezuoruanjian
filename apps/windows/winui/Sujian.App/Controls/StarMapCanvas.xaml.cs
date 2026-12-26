using System.Text.Json;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;
using Sujian.App.Services;
using Sujian.Core;
using Microsoft.UI.Text;

namespace Sujian.App.Controls;

/// <summary>星图节点在画布上的展示模型，字段来自 Core 星图节点的 camelCase JSON。</summary>
public sealed class StarMapNodeViewItem
{
    public string Id { get; init; } = string.Empty;
    public string Title { get; init; } = string.Empty;
    public string Kind { get; init; } = string.Empty;
    public string KindLabel { get; init; } = string.Empty;
    public string Summary { get; init; } = string.Empty;
    public string Body { get; init; } = string.Empty;
    public string ProjectId { get; init; } = string.Empty;
    public string ChapterId { get; init; } = string.Empty;
    public string FillColor { get; init; } = string.Empty;
    public double X { get; init; }
    public double Y { get; init; }
    public string DisplayTitle => string.IsNullOrWhiteSpace(Title) ? "未命名节点" : Title;
}

/// <summary>星图连线在画布上的展示模型。</summary>
public sealed class StarMapEdgeViewItem
{
    public string Id { get; init; } = string.Empty;
    public string FromNodeId { get; init; } = string.Empty;
    public string ToNodeId { get; init; } = string.Empty;
    public string Kind { get; init; } = string.Empty;
    public string KindLabel { get; init; } = string.Empty;
    public string Label { get; init; } = string.Empty;
}

/// <summary>
/// 只读星图画布：按 Core 节点坐标排版，连线按节点中心绘制，点击节点抛出选择事件。
/// 首版不做拖拽/缩放编辑，避免在平台层复制 Core 的星图业务。
/// </summary>
public sealed partial class StarMapCanvas : UserControl
{
    private const double NodeWidth = 150;
    private const double NodeHeight = 58;
    private const double EdgeLabelWidth = 140;
    private const double CanvasPadding = 40;
    private const double MinCanvasWidth = 760;
    private const double MinCanvasHeight = 480;

    private IReadOnlyList<StarMapNodeViewItem> _nodes = Array.Empty<StarMapNodeViewItem>();
    private IReadOnlyList<StarMapEdgeViewItem> _edges = Array.Empty<StarMapEdgeViewItem>();
    private string? _selectedNodeId;
    private bool _loaded;
    private bool _themeHooked;

    /// <summary>用户点击画布节点后触发；取消选择时传 null。</summary>
    public event Action<string?>? NodeSelected;

    public IReadOnlyList<StarMapNodeViewItem> Nodes => _nodes;
    public IReadOnlyList<StarMapEdgeViewItem> Edges => _edges;
    public string? SelectedNodeId => _selectedNodeId;

    public StarMapCanvas()
    {
        InitializeComponent();
        Loaded += OnLoaded;
        Unloaded += OnUnloaded;
    }

    /// <summary>用 Core 星图数据重绘画布；selectedNodeId 用于恢复上次选中节点。</summary>
    public void Render(StarMapGraphDto graph, string? selectedNodeId)
    {
        _nodes = ParseNodes(graph);
        _edges = ParseEdges(graph, _nodes);
        _selectedNodeId = selectedNodeId;
        RenderSurface();
    }

    /// <summary>清空画布（星图详情加载中或返回根页时调用）。</summary>
    public void Clear()
    {
        _nodes = Array.Empty<StarMapNodeViewItem>();
        _edges = Array.Empty<StarMapEdgeViewItem>();
        _selectedNodeId = null;
        RenderSurface();
    }

    /// <summary>切换选中节点并重绘；notify=false 用于列表与画布的选中态同步。</summary>
    public void SelectNode(string? nodeId, bool notify = true)
    {
        if (string.Equals(_selectedNodeId, nodeId, StringComparison.Ordinal))
        {
            return;
        }

        _selectedNodeId = nodeId;
        RenderSurface();
        if (notify)
        {
            NodeSelected?.Invoke(nodeId);
        }
    }

    private void OnLoaded(object sender, RoutedEventArgs e)
    {
        _loaded = true;
        if (!_themeHooked)
        {
            AppState.Instance.ThemeChanged += OnThemeChanged;
            _themeHooked = true;
        }

        RenderSurface();
    }

    private void OnUnloaded(object sender, RoutedEventArgs e)
    {
        _loaded = false;
        if (_themeHooked)
        {
            AppState.Instance.ThemeChanged -= OnThemeChanged;
            _themeHooked = false;
        }
    }

    private void OnThemeChanged()
    {
        if (_loaded)
        {
            RenderSurface();
        }
    }

    private void RenderSurface()
    {
        Surface.Children.Clear();
        if (_nodes.Count == 0)
        {
            Surface.Width = 0;
            Surface.Height = 0;
            EmptyState.Visibility = Visibility.Visible;
            return;
        }

        EmptyState.Visibility = Visibility.Collapsed;

        var minX = _nodes.Min(node => node.X);
        var maxX = _nodes.Max(node => node.X);
        var minY = _nodes.Min(node => node.Y);
        var maxY = _nodes.Max(node => node.Y);
        var spanX = Math.Max(0, maxX - minX);
        var spanY = Math.Max(0, maxY - minY);
        var width = Math.Max(MinCanvasWidth, spanX + NodeWidth + CanvasPadding * 2);
        var height = Math.Max(MinCanvasHeight, spanY + NodeHeight + CanvasPadding * 2);
        var originX = (width - spanX) / 2;
        var originY = (height - spanY) / 2;
        Surface.Width = width;
        Surface.Height = height;

        var centers = new Dictionary<string, (double X, double Y)>(StringComparer.Ordinal);
        foreach (var node in _nodes)
        {
            centers[node.Id] = (originX + (node.X - minX), originY + (node.Y - minY));
        }

        var palette = AppState.Instance.CurrentTheme.Palette;
        var edgeBrush = new SolidColorBrush(palette.OutlineVariant);
        var labelBrush = new SolidColorBrush(palette.OnSurfaceVariant);

        foreach (var edge in _edges)
        {
            if (!centers.TryGetValue(edge.FromNodeId, out var from)
                || !centers.TryGetValue(edge.ToNodeId, out var to))
            {
                continue;
            }

            Surface.Children.Add(new Line
            {
                X1 = from.X,
                Y1 = from.Y,
                X2 = to.X,
                Y2 = to.Y,
                Width = width,
                Height = height,
                Stroke = edgeBrush,
                StrokeThickness = 1.5,
                IsHitTestVisible = false,
            });

            var labelText = string.IsNullOrWhiteSpace(edge.Label) ? edge.KindLabel : edge.Label;
            if (!string.IsNullOrWhiteSpace(labelText))
            {
                var label = new TextBlock
                {
                    Text = labelText,
                    Width = EdgeLabelWidth,
                    FontSize = 11,
                    TextAlignment = TextAlignment.Center,
                    TextTrimming = TextTrimming.CharacterEllipsis,
                    Foreground = labelBrush,
                    IsHitTestVisible = false,
                };
                Canvas.SetLeft(label, (from.X + to.X) / 2 - EdgeLabelWidth / 2);
                Canvas.SetTop(label, (from.Y + to.Y) / 2 - 9);
                Surface.Children.Add(label);
            }
        }

        foreach (var node in _nodes)
        {
            if (!centers.TryGetValue(node.Id, out var center))
            {
                continue;
            }

            var selected = string.Equals(node.Id, _selectedNodeId, StringComparison.Ordinal);
            Surface.Children.Add(BuildNodeButton(node, center.X, center.Y, selected, palette));
        }
    }

    private Button BuildNodeButton(
        StarMapNodeViewItem node,
        double centerX,
        double centerY,
        bool selected,
        ThemePalette palette)
    {
        var foreground = new SolidColorBrush(selected ? palette.OnSecondaryContainer : palette.OnSurface);
        var secondary = new SolidColorBrush(selected ? palette.OnSecondaryContainer : palette.OnSurfaceVariant);
        var accent = ThemePalette.ParseHex(node.FillColor, palette.OutlineVariant);

        var card = new Border
        {
            Width = NodeWidth,
            Height = NodeHeight,
            Background = new SolidColorBrush(selected ? palette.SecondaryContainer : palette.SurfaceContainerLow),
            BorderBrush = new SolidColorBrush(selected ? palette.Primary : palette.OutlineVariant),
            BorderThickness = new Thickness(selected ? 2 : 1),
            CornerRadius = new CornerRadius(10),
            Padding = new Thickness(8, 5, 8, 5),
        };

        var stack = new StackPanel
        {
            VerticalAlignment = VerticalAlignment.Center,
            Spacing = 2,
        };
        stack.Children.Add(new TextBlock
        {
            Text = node.DisplayTitle,
            FontSize = 13,
            FontWeight = FontWeights.SemiBold,
            Foreground = foreground,
            MaxLines = 1,
            TextTrimming = TextTrimming.CharacterEllipsis,
            TextWrapping = TextWrapping.NoWrap,
        });

        var kindRow = new StackPanel
        {
            Orientation = Orientation.Horizontal,
            Spacing = 5,
        };
        kindRow.Children.Add(new Ellipse
        {
            Width = 7,
            Height = 7,
            VerticalAlignment = VerticalAlignment.Center,
            Fill = new SolidColorBrush(accent),
        });
        kindRow.Children.Add(new TextBlock
        {
            Text = node.KindLabel,
            FontSize = 11,
            Foreground = secondary,
            VerticalAlignment = VerticalAlignment.Center,
        });
        stack.Children.Add(kindRow);
        card.Child = stack;

        var button = new Button
        {
            Width = NodeWidth,
            Height = NodeHeight,
            Padding = new Thickness(0),
            BorderThickness = new Thickness(0),
            CornerRadius = new CornerRadius(10),
            Background = new SolidColorBrush(Windows.UI.Color.FromArgb(0, 0, 0, 0)),
            Content = card,
            Tag = node.Id,
            HorizontalAlignment = HorizontalAlignment.Left,
            VerticalAlignment = VerticalAlignment.Top,
        };
        button.Click += OnNodeButtonClick;
        Canvas.SetLeft(button, centerX - NodeWidth / 2);
        Canvas.SetTop(button, centerY - NodeHeight / 2);
        return button;
    }

    private void OnNodeButtonClick(object sender, RoutedEventArgs e)
    {
        if (sender is Button { Tag: string nodeId } && !string.IsNullOrWhiteSpace(nodeId))
        {
            SelectNode(nodeId);
        }
    }

    private static IReadOnlyList<StarMapNodeViewItem> ParseNodes(StarMapGraphDto graph)
    {
        var list = new List<StarMapNodeViewItem>();
        if (graph.Nodes.ValueKind != JsonValueKind.Array)
        {
            return list;
        }

        foreach (var element in graph.Nodes.EnumerateArray())
        {
            if (element.ValueKind != JsonValueKind.Object)
            {
                continue;
            }

            var id = ReadString(element, "id");
            if (string.IsNullOrWhiteSpace(id))
            {
                continue;
            }

            var kind = ReadString(element, "kind");
            var hasContent = TryGetObject(element, "content", out var content);
            var hasStyle = TryGetObject(element, "style", out var style);
            var hasPosition = TryGetObject(element, "position", out var position);

            list.Add(new StarMapNodeViewItem
            {
                Id = id,
                Title = ReadString(element, "title"),
                Kind = kind,
                KindLabel = NodeKindLabel(kind),
                Summary = hasContent ? ReadString(content, "summary") : string.Empty,
                Body = hasContent ? ReadString(content, "body") : string.Empty,
                ProjectId = hasContent ? ReadString(content, "projectId") : string.Empty,
                ChapterId = hasContent ? ReadString(content, "chapterId") : string.Empty,
                FillColor = hasStyle ? ReadString(style, "fillColor") : string.Empty,
                X = hasPosition ? ReadDouble(position, "x") : 0,
                Y = hasPosition ? ReadDouble(position, "y") : 0,
            });
        }

        return list;
    }

    private static IReadOnlyList<StarMapEdgeViewItem> ParseEdges(
        StarMapGraphDto graph,
        IReadOnlyList<StarMapNodeViewItem> nodes)
    {
        var list = new List<StarMapEdgeViewItem>();
        if (graph.Edges.ValueKind != JsonValueKind.Array)
        {
            return list;
        }

        var nodeIds = new HashSet<string>(nodes.Select(node => node.Id), StringComparer.Ordinal);
        foreach (var element in graph.Edges.EnumerateArray())
        {
            if (element.ValueKind != JsonValueKind.Object)
            {
                continue;
            }

            var id = ReadString(element, "id");
            var fromId = ReadEndpointNodeId(element, "from");
            var toId = ReadEndpointNodeId(element, "to");
            if (string.IsNullOrWhiteSpace(id)
                || !nodeIds.Contains(fromId)
                || !nodeIds.Contains(toId))
            {
                continue;
            }

            var kind = ReadString(element, "kind");
            list.Add(new StarMapEdgeViewItem
            {
                Id = id,
                FromNodeId = fromId,
                ToNodeId = toId,
                Kind = kind,
                KindLabel = EdgeKindLabel(kind),
                Label = ReadString(element, "label"),
            });
        }

        return list;
    }

    /// <summary>连线端点是 StarMapTargetPathDto，端点节点只取 type=node/anchor 的 nodeId。</summary>
    private static string ReadEndpointNodeId(JsonElement edge, string name)
    {
        if (!TryGetObject(edge, name, out var path) || !TryGetObject(path, "target", out var target))
        {
            return string.Empty;
        }

        var kind = ReadString(target, "type");
        return kind is "node" or "anchor" ? ReadString(target, "nodeId") : string.Empty;
    }

    private static string NodeKindLabel(string kind) => kind.ToLowerInvariant() switch
    {
        "character" => "人物",
        "event" => "事件",
        "location" => "地点",
        "item" => "物品",
        "concept" => "概念",
        "theme" => "主题",
        "note" => "笔记",
        "organization" => "组织",
        "timeline" => "时间线",
        "plot" => "情节",
        "foreshadowing" => "伏笔",
        "chapter" => "章节",
        "custom" => "自定义",
        "" => "节点",
        _ => kind,
    };

    private static string EdgeKindLabel(string kind) => kind.ToLowerInvariant() switch
    {
        "contains" => "包含",
        "references" => "引用",
        "appearsin" => "出场于",
        "causes" => "导致",
        "relatedto" => "相关",
        "locatedat" => "位于",
        "characterrelation" => "人物关系",
        "timeline" => "时间线",
        "foreshadows" => "伏笔",
        "resolves" => "回收",
        "dependson" => "依赖",
        "conflictswith" => "冲突",
        "custom" => "自定义",
        "" => "连线",
        _ => kind,
    };

    private static bool TryGetObject(JsonElement element, string name, out JsonElement value)
    {
        if (element.ValueKind == JsonValueKind.Object
            && element.TryGetProperty(name, out value)
            && value.ValueKind == JsonValueKind.Object)
        {
            return true;
        }

        value = default;
        return false;
    }

    private static string ReadString(JsonElement element, string name) =>
        element.ValueKind == JsonValueKind.Object
        && element.TryGetProperty(name, out var value)
        && value.ValueKind == JsonValueKind.String
            ? value.GetString() ?? string.Empty
            : string.Empty;

    private static double ReadDouble(JsonElement element, string name) =>
        element.ValueKind == JsonValueKind.Object
        && element.TryGetProperty(name, out var value)
        && value.ValueKind == JsonValueKind.Number
        && value.TryGetDouble(out var number)
        && !double.IsNaN(number)
        && !double.IsInfinity(number)
            ? number
            : 0;
}
