using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Sujian.App.Controls;
using Sujian.App.Models;
using Sujian.App.Services;
using Sujian.Core;

namespace Sujian.App.Views;

/// <summary>
/// 星图页：首页沿用作品首页的等分卡网格（含“+”新建卡，非 FAB）；
/// 详情页只读展示 Core 星图数据，节点/连线编辑仍归 Core 与后续版本。
/// </summary>
public sealed partial class StarMapPage : UserControl
{
    private readonly SemaphoreSlim _loadGate = new(1, 1);
    private readonly SemaphoreSlim _detailGate = new(1, 1);
    private List<StarMapMetaDto> _starmaps = new();
    private StarMapMetaDto? _detailMeta;
    private IReadOnlyList<StarMapNodeViewItem> _nodes = Array.Empty<StarMapNodeViewItem>();
    private string? _selectedNodeId;
    private bool _sortReady;
    private bool _syncingSelection;
    private int _detailSerial;

    public StarMapPage()
    {
        InitializeComponent();
        SortCombo.Items.Add(new ComboBoxItem { Content = "最近编辑", Tag = "updated" });
        SortCombo.Items.Add(new ComboBoxItem { Content = "创建时间", Tag = "created" });
        SortCombo.Items.Add(new ComboBoxItem { Content = "星图名称", Tag = "title" });
        SortCombo.SelectedIndex = 0;
        _sortReady = true;
        MapCanvas.NodeSelected += OnCanvasNodeSelected;
    }

    /// <summary>重新读取 Core 的根星图列表；错误就地显示，不抛给壳层。</summary>
    public async Task RefreshAsync()
    {
        await _loadGate.WaitAsync();
        try
        {
            RootBusy.Visibility = Visibility.Visible;
            RootBusy.IsActive = true;
            RootErrorBar.IsOpen = false;
            var metas = await AppState.Instance.Core.ListRootStarmapsAsync();
            _starmaps = metas.ToList();
            RebuildCoverItems();
        }
        catch (Exception ex)
        {
            ShowError("读取星图失败", ex);
        }
        finally
        {
            RootBusy.IsActive = false;
            RootBusy.Visibility = Visibility.Collapsed;
            _loadGate.Release();
        }
    }

    /// <summary>回到星图首页卡网格；同时让仍在途的详情加载失效。</summary>
    public void ShowRoot()
    {
        _detailSerial++;
        _detailMeta = null;
        _selectedNodeId = null;
        _nodes = Array.Empty<StarMapNodeViewItem>();
        DetailBusy.IsActive = false;
        DetailBusy.Visibility = Visibility.Collapsed;
        DetailErrorBar.IsOpen = false;
        DetailView.Visibility = Visibility.Collapsed;
        RootView.Visibility = Visibility.Visible;
    }

    private void RebuildCoverItems()
    {
        var sortKey = (SortCombo.SelectedItem as ComboBoxItem)?.Tag as string ?? "updated";
        IEnumerable<StarMapMetaDto> ordered = sortKey switch
        {
            "created" => _starmaps.OrderByDescending(item => item.CreatedAt),
            "title" => _starmaps.OrderBy(item => item.Title, StringComparer.CurrentCulture),
            _ => _starmaps.OrderByDescending(item => item.UpdatedAt),
        };

        var items = new List<StarMapCoverItem>();
        foreach (var meta in ordered)
        {
            items.Add(StarMapCoverItem.FromMeta(meta));
        }

        // 与 Qt 星图首页一致：新建入口排在网格末尾，不悬浮在右下角。
        items.Add(StarMapCoverItem.CreateCard());
        CoverRepeater.ItemsSource = items;
    }

    private void ShowError(string title, Exception error)
    {
        var message = AppState.Describe(error);
        if (DetailView.Visibility == Visibility.Visible && _detailMeta is not null)
        {
            DetailErrorBar.Title = title;
            DetailErrorBar.Message = message;
            DetailErrorBar.IsOpen = true;
            return;
        }

        RootErrorBar.Title = title;
        RootErrorBar.Message = message;
        RootErrorBar.IsOpen = true;
    }

    private async Task OpenStarmapAsync(StarMapMetaDto meta)
    {
        _detailMeta = meta;
        _selectedNodeId = null;
        _nodes = Array.Empty<StarMapNodeViewItem>();
        DetailTitle.Text = meta.Title;
        DetailCounts.Text = string.Empty;
        DetailErrorBar.IsOpen = false;
        DetailEmptyText.Visibility = Visibility.Visible;
        DetailBody.Visibility = Visibility.Collapsed;
        MapCanvas.Clear();
        _syncingSelection = true;
        try
        {
            NodeList.ItemsSource = null;
        }
        finally
        {
            _syncingSelection = false;
        }

        RootView.Visibility = Visibility.Collapsed;
        DetailView.Visibility = Visibility.Visible;
        await LoadDetailCoreAsync(meta, keepSelection: false);
    }

    private async Task LoadDetailCoreAsync(StarMapMetaDto meta, bool keepSelection)
    {
        var serial = ++_detailSerial;
        await _detailGate.WaitAsync();
        try
        {
            DetailBusy.Visibility = Visibility.Visible;
            DetailBusy.IsActive = true;
            DetailErrorBar.IsOpen = false;
            var graph = await AppState.Instance.Core.GetStarmapGraphAsync(meta.StarmapId);
            if (serial != _detailSerial)
            {
                return;
            }

            _detailMeta = meta;
            DetailTitle.Text = meta.Title;
            var previous = keepSelection ? _selectedNodeId : null;
            MapCanvas.Render(graph, previous);
            _nodes = MapCanvas.Nodes;
            _selectedNodeId = previous is not null && _nodes.Any(node => node.Id == previous)
                ? previous
                : null;

            _syncingSelection = true;
            try
            {
                NodeList.ItemsSource = _nodes;
                NodeList.SelectedItem = _selectedNodeId is null
                    ? null
                    : _nodes.FirstOrDefault(node => node.Id == _selectedNodeId);
            }
            finally
            {
                _syncingSelection = false;
            }

            DetailCounts.Text = $"{_nodes.Count} 节点 · {MapCanvas.Edges.Count} 连线";
            if (_selectedNodeId is not null)
            {
                MapCanvas.SelectNode(_selectedNodeId, notify: false);
            }

            UpdateNodeSelectionUi();
        }
        catch (Exception ex)
        {
            if (serial == _detailSerial)
            {
                DetailErrorBar.Title = "读取星图失败";
                DetailErrorBar.Message = AppState.Describe(ex);
                DetailErrorBar.IsOpen = true;
            }
        }
        finally
        {
            if (serial == _detailSerial)
            {
                DetailBusy.IsActive = false;
                DetailBusy.Visibility = Visibility.Collapsed;
            }

            _detailGate.Release();
        }
    }

    private void OnCanvasNodeSelected(string? nodeId)
    {
        _selectedNodeId = nodeId;
        _syncingSelection = true;
        try
        {
            NodeList.SelectedItem = nodeId is null
                ? null
                : _nodes.FirstOrDefault(node => node.Id == nodeId);
        }
        finally
        {
            _syncingSelection = false;
        }

        UpdateNodeSelectionUi();
    }

    private void OnNodeListSelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (_syncingSelection)
        {
            return;
        }

        if (NodeList.SelectedItem is StarMapNodeViewItem node)
        {
            _selectedNodeId = node.Id;
            MapCanvas.SelectNode(node.Id, notify: false);
            UpdateNodeSelectionUi();
        }
        else if (NodeList.SelectedItem is null && _selectedNodeId is not null)
        {
            _selectedNodeId = null;
            MapCanvas.SelectNode(null, notify: false);
            UpdateNodeSelectionUi();
        }
    }

    private void UpdateNodeSelectionUi()
    {
        var node = _selectedNodeId is null
            ? null
            : _nodes.FirstOrDefault(item => item.Id == _selectedNodeId);
        if (node is null)
        {
            DetailEmptyText.Visibility = Visibility.Visible;
            DetailBody.Visibility = Visibility.Collapsed;
            return;
        }

        DetailEmptyText.Visibility = Visibility.Collapsed;
        DetailBody.Visibility = Visibility.Visible;
        NodeTitle.Text = node.DisplayTitle;
        NodeKind.Text = node.KindLabel;

        var hasSummary = !string.IsNullOrWhiteSpace(node.Summary);
        var hasBody = !string.IsNullOrWhiteSpace(node.Body)
            && !string.Equals(node.Body, node.Summary, StringComparison.Ordinal);
        NodeSummary.Text = node.Summary;
        NodeSummary.Visibility = hasSummary ? Visibility.Visible : Visibility.Collapsed;
        NodeBody.Text = node.Body;
        NodeBody.Visibility = hasBody ? Visibility.Visible : Visibility.Collapsed;
        NodeEmptyText.Visibility = hasSummary || hasBody ? Visibility.Collapsed : Visibility.Visible;

        var binding = !string.IsNullOrWhiteSpace(node.ProjectId) ? "已绑定作品" : "未绑定作品";
        if (!string.IsNullOrWhiteSpace(node.ChapterId))
        {
            binding += " · 已绑定章节";
        }

        NodeSource.Text = binding;
    }

    private void OnSortChanged(object sender, SelectionChangedEventArgs e)
    {
        if (!_sortReady)
        {
            return;
        }

        RebuildCoverItems();
    }

    private void OnNodeListToggleClick(object sender, RoutedEventArgs e)
    {
        var visible = NodeListToggle.IsChecked == true;
        NodeListColumn.Width = new GridLength(visible ? 210 : 0);
        NodeListBorder.Visibility = visible ? Visibility.Visible : Visibility.Collapsed;
    }

    private void OnDetailToggleClick(object sender, RoutedEventArgs e)
    {
        var visible = DetailToggle.IsChecked == true;
        DetailColumn.Width = new GridLength(visible ? 260 : 0);
        DetailBorder.Visibility = visible ? Visibility.Visible : Visibility.Collapsed;
    }

    private void OnBackClick(object sender, RoutedEventArgs e)
    {
        ShowRoot();
    }

    private async void OnRefreshDetailClick(object sender, RoutedEventArgs e)
    {
        if (_detailMeta is null)
        {
            return;
        }

        await LoadDetailCoreAsync(_detailMeta, keepSelection: true);
    }

    private async void OnRootRetryClick(object sender, RoutedEventArgs e)
    {
        await RefreshAsync();
    }

    private async void OnStarmapClick(object sender, RoutedEventArgs e)
    {
        if (sender is not FrameworkElement { Tag: string starmapId }
            || string.IsNullOrWhiteSpace(starmapId))
        {
            return;
        }

        var meta = _starmaps.FirstOrDefault(item => item.StarmapId == starmapId);
        if (meta is not null)
        {
            await OpenStarmapAsync(meta);
        }
    }

    private async void OnCreateStarmapClick(object sender, RoutedEventArgs e)
    {
        var title = await PromptTextAsync("新建星图", "星图名称", string.Empty, "创建");
        if (title is null)
        {
            return;
        }

        try
        {
            var created = await AppState.Instance.Core.CreateStarmapAsync(title);
            await RefreshAsync();
            await OpenStarmapAsync(created);
        }
        catch (Exception ex)
        {
            ShowError("新建星图失败", ex);
        }
    }

    private void OnStarmapRightTapped(object sender, RightTappedRoutedEventArgs e)
    {
        if (sender is not FrameworkElement { Tag: string starmapId } element
            || string.IsNullOrWhiteSpace(starmapId))
        {
            return;
        }

        var flyout = new MenuFlyout();
        var rename = new MenuFlyoutItem { Text = "重命名" };
        rename.Click += async (_, _) => await RenameStarmapAsync(starmapId);
        var delete = new MenuFlyoutItem { Text = "删除" };
        delete.Click += async (_, _) => await DeleteStarmapAsync(starmapId);
        flyout.Items.Add(rename);
        flyout.Items.Add(delete);
        flyout.ShowAt(element);
        e.Handled = true;
    }

    private async Task RenameStarmapAsync(string starmapId)
    {
        var meta = _starmaps.FirstOrDefault(item => item.StarmapId == starmapId);
        if (meta is null)
        {
            return;
        }

        var title = await PromptTextAsync("重命名星图", "星图名称", meta.Title, "保存");
        if (title is null || title == meta.Title)
        {
            return;
        }

        try
        {
            await AppState.Instance.Core.RenameStarmapAsync(starmapId, title);
            await RefreshAsync();
            if (_detailMeta?.StarmapId == starmapId)
            {
                var updated = _starmaps.FirstOrDefault(item => item.StarmapId == starmapId);
                if (updated is not null)
                {
                    _detailMeta = updated;
                    DetailTitle.Text = updated.Title;
                }
            }
        }
        catch (Exception ex)
        {
            ShowError("重命名星图失败", ex);
        }
    }

    private async Task DeleteStarmapAsync(string starmapId)
    {
        var meta = _starmaps.FirstOrDefault(item => item.StarmapId == starmapId);
        if (meta is null)
        {
            return;
        }

        var confirmed = await ConfirmAsync(
            "删除星图",
            $"确定删除星图《{meta.Title}》吗？该星图的节点、连线与链接都会从作品库移除，且不可恢复。",
            "删除");
        if (!confirmed)
        {
            return;
        }

        try
        {
            await AppState.Instance.Core.DeleteStarmapAsync(starmapId);
            if (_detailMeta?.StarmapId == starmapId)
            {
                ShowRoot();
            }

            await RefreshAsync();
        }
        catch (Exception ex)
        {
            ShowError("删除星图失败", ex);
        }
    }

    private async Task<string?> PromptTextAsync(
        string title,
        string placeholder,
        string initialText,
        string confirmText)
    {
        if (XamlRoot is null)
        {
            return null;
        }

        var input = new TextBox
        {
            Text = initialText,
            PlaceholderText = placeholder,
            SelectionStart = initialText.Length,
        };
        var dialog = new ContentDialog
        {
            XamlRoot = XamlRoot,
            Title = title,
            Content = input,
            PrimaryButtonText = confirmText,
            CloseButtonText = "取消",
            DefaultButton = ContentDialogButton.Primary,
        };
        dialog.PrimaryButtonClick += (_, args) =>
        {
            if (string.IsNullOrWhiteSpace(input.Text))
            {
                args.Cancel = true;
                input.PlaceholderText = "名称不能为空";
            }
        };
        input.Loaded += (_, _) =>
        {
            input.Focus(FocusState.Programmatic);
            input.SelectAll();
        };

        var result = await dialog.ShowAsync();
        return result == ContentDialogResult.Primary ? input.Text.Trim() : null;
    }

    private async Task<bool> ConfirmAsync(string title, string message, string confirmText)
    {
        if (XamlRoot is null)
        {
            return false;
        }

        var dialog = new ContentDialog
        {
            XamlRoot = XamlRoot,
            Title = title,
            Content = new TextBlock { Text = message, TextWrapping = TextWrapping.Wrap },
            PrimaryButtonText = confirmText,
            CloseButtonText = "取消",
            DefaultButton = ContentDialogButton.Close,
        };
        return await dialog.ShowAsync() == ContentDialogResult.Primary;
    }
}
