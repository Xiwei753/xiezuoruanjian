using Microsoft.UI;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Sujian.App.Services;
using Windows.UI;

namespace Sujian.App.Views;

/// <summary>
/// 应用壳层：左侧一级导航 + 全窗共用顶栏；写作工作台是整窗独立页面；
/// 设置/搜索/同步是覆盖当前页面的浮层，不改变底层页面的导航栈与界面状态。
/// </summary>
public sealed partial class ShellPage : UserControl
{
    private enum HubSection
    {
        Projects,
        StarMap,
        Stats,
    }

    private HubSection _section = HubSection.Projects;
    private WritingPage? _writingPage;
    private bool _appReady;
    private bool _initializing;
    private bool _subscribed;
    private bool _networkConnected;
    private bool _networkMetered;

    public ShellPage()
    {
        InitializeComponent();
        Loaded += OnLoaded;
        SettingsOverlay.Closed += OnSettingsClosed;
        SearchOverlay.Closed += OnSearchClosed;
        SyncOverlay.Closed += OnSyncClosed;
        SearchOverlay.OpenLocationAsync = OpenFromSearchAsync;
        Projects.OpenProjectRequested += OnProjectOpenRequested;
    }

    private async void OnLoaded(object sender, RoutedEventArgs e)
    {
        if (_appReady || _initializing)
        {
            return;
        }

        await InitializeCoreAsync();
    }

    private async Task InitializeCoreAsync()
    {
        _initializing = true;
        HubBusy.Visibility = Visibility.Visible;
        HubBusyRing.Visibility = Visibility.Visible;
        HubBusyRing.IsActive = true;
        HubRetryButton.Visibility = Visibility.Collapsed;
        HubBusyText.Text = "正在打开作品库…";
        try
        {
            await AppState.Instance.InitializeAsync();
            if (!_subscribed)
            {
                AppState.Instance.ThemeChanged += OnThemeChanged;
                AppState.Instance.NetworkChanged += OnNetworkChanged;
                _subscribed = true;
            }

            ThemeManager.Apply(this, AppState.Instance.CurrentTheme);
            (_networkConnected, _networkMetered) = AppState.Instance.GetNetworkSnapshot();
            _appReady = true;
            UpdateNavVisuals();
            UpdateNetworkIndicator();
            ShowBusy(false);
            await ShowSectionAsync(HubSection.Projects, reload: true);
        }
        catch (Exception ex)
        {
            HubBusy.Visibility = Visibility.Visible;
            HubBusyRing.IsActive = false;
            HubBusyRing.Visibility = Visibility.Collapsed;
            HubRetryButton.Visibility = Visibility.Visible;
            HubBusyText.Text = "打开作品库失败：" + AppState.Describe(ex);
        }
        finally
        {
            _initializing = false;
        }
    }

    private void ShowBusy(bool show)
    {
        HubBusy.Visibility = show ? Visibility.Visible : Visibility.Collapsed;
        HubBusyRing.IsActive = show;
    }

    private async void OnRetryInitializeClick(object sender, RoutedEventArgs e)
    {
        if (_initializing)
        {
            return;
        }

        await InitializeCoreAsync();
    }

    private async void OnNavProjectsClick(object sender, RoutedEventArgs e)
    {
        if (!_appReady)
        {
            return;
        }

        await ShowSectionAsync(HubSection.Projects, reload: true);
    }

    private async void OnNavStarMapClick(object sender, RoutedEventArgs e)
    {
        if (!_appReady)
        {
            return;
        }

        await ShowSectionAsync(HubSection.StarMap, reload: true);
    }

    private async void OnNavStatsClick(object sender, RoutedEventArgs e)
    {
        if (!_appReady)
        {
            return;
        }

        await ShowSectionAsync(HubSection.Stats, reload: true);
    }

    private async Task ShowSectionAsync(HubSection section, bool reload)
    {
        _section = section;
        WritingHost.Visibility = Visibility.Collapsed;
        Hub.Visibility = Visibility.Visible;
        Projects.Visibility = section == HubSection.Projects ? Visibility.Visible : Visibility.Collapsed;
        StarMap.Visibility = section == HubSection.StarMap ? Visibility.Visible : Visibility.Collapsed;
        Stats.Visibility = section == HubSection.Stats ? Visibility.Visible : Visibility.Collapsed;
        UpdateNavVisuals();

        try
        {
            switch (section)
            {
                case HubSection.Projects:
                    if (reload)
                    {
                        await Projects.RefreshAsync();
                    }
                    break;
                case HubSection.StarMap:
                    StarMap.ShowRoot();
                    if (reload)
                    {
                        await StarMap.RefreshAsync();
                    }
                    break;
                case HubSection.Stats:
                    if (reload)
                    {
                        await Stats.RefreshAsync();
                    }
                    break;
            }
        }
        catch (Exception ex)
        {
            await ShowErrorAsync("打开页面失败", AppState.Describe(ex));
        }
    }

    private void UpdateNavVisuals()
    {
        if (!_appReady)
        {
            return;
        }

        var palette = AppState.Instance.CurrentTheme.Palette;
        SetNavState(NavProjects, NavProjectsStripe, _section == HubSection.Projects, palette);
        SetNavState(NavStarMap, NavStarMapStripe, _section == HubSection.StarMap, palette);
        SetNavState(NavStats, NavStatsStripe, _section == HubSection.Stats, palette);
    }

    private static void SetNavState(Button button, Border stripe, bool selected, ThemePalette palette)
    {
        stripe.Visibility = selected ? Visibility.Visible : Visibility.Collapsed;
        button.Background = selected
            ? new SolidColorBrush(palette.SecondaryContainer)
            : new SolidColorBrush(Colors.Transparent);
        button.Foreground = new SolidColorBrush(selected ? palette.OnSecondaryContainer : palette.OnSurfaceVariant);
    }

    private void OnThemeChanged()
    {
        ThemeManager.Apply(this, AppState.Instance.CurrentTheme);
        UpdateNavVisuals();
        UpdateNetworkIndicator();
    }

    private void OnNetworkChanged(bool isConnected, bool isMetered)
    {
        _networkConnected = isConnected;
        _networkMetered = isMetered;
        UpdateNetworkIndicator();
    }

    private void UpdateNetworkIndicator()
    {
        var palette = AppState.Instance.CurrentTheme.Palette;
        SyncDot.Fill = new SolidColorBrush(
            _networkConnected ? palette.Success : palette.OutlineVariant);
        if (SyncButton.Content is StackPanel panel && panel.Children.Count > 0 && panel.Children[0] is TextBlock label)
        {
            label.Text = "同步";
        }
    }

    private async Task OpenSettingsOverlayAsync()
    {
        if (!_appReady)
        {
            return;
        }

        SettingsOverlay.Visibility = Visibility.Visible;
        await SettingsOverlay.OpenAsync();
    }

    private void OnSettingsClosed()
    {
        SettingsOverlay.Visibility = Visibility.Collapsed;
    }

    private async void OnSettingsClick(object sender, RoutedEventArgs e)
    {
        await OpenSettingsOverlayAsync();
    }

    private async Task OpenSearchOverlayAsync()
    {
        if (!_appReady)
        {
            return;
        }

        SearchOverlay.Visibility = Visibility.Visible;
        await SearchOverlay.OpenAsync();
    }

    private void OnSearchClosed()
    {
        SearchOverlay.Visibility = Visibility.Collapsed;
    }

    private async void OnSearchClick(object sender, RoutedEventArgs e)
    {
        await OpenSearchOverlayAsync();
    }

    private async Task OpenSyncOverlayAsync()
    {
        if (!_appReady)
        {
            return;
        }

        SyncOverlay.Visibility = Visibility.Visible;
        await SyncOverlay.OpenAsync();
    }

    private void OnSyncClosed()
    {
        SyncOverlay.Visibility = Visibility.Collapsed;
    }

    private async void OnSyncClick(object sender, RoutedEventArgs e)
    {
        await OpenSyncOverlayAsync();
    }

    private async Task OpenFromSearchAsync(string projectId, string? volumeId, string? chapterId)
    {
        if (!_appReady || string.IsNullOrWhiteSpace(projectId))
        {
            return;
        }

        await OpenProjectAsync(projectId, volumeId, chapterId);
    }

    private async void OnProjectOpenRequested(string projectId)
    {
        await OpenProjectAsync(projectId);
    }

    /// <summary>打开作品到整窗写作工作台；替换旧工作台前先让旧页面走 Core 版本化保存。</summary>
    private async Task OpenProjectAsync(string projectId, string? volumeId = null, string? chapterId = null)
    {
        if (!await DetachWritingPageAsync())
        {
            return;
        }

        var page = new WritingPage();
        page.BackRequested += OnWritingBackRequested;
        page.SettingsRequested += OnWritingSettingsRequested;
        page.SearchRequested += OnWritingSearchRequested;
        page.SyncRequested += OnWritingSyncRequested;
        _writingPage = page;
        WritingHost.Children.Add(page);
        WritingHost.Visibility = Visibility.Visible;
        Hub.Visibility = Visibility.Collapsed;

        try
        {
            await page.OpenAsync(projectId, volumeId, chapterId);
        }
        catch (Exception ex)
        {
            WritingHost.Children.Clear();
            _writingPage = null;
            WritingHost.Visibility = Visibility.Collapsed;
            Hub.Visibility = Visibility.Visible;
            await ShowErrorAsync("打开作品失败", AppState.Describe(ex));
            await Projects.RefreshAsync();
        }
    }

    private async Task<bool> DetachWritingPageAsync()
    {
        var page = _writingPage;
        if (page is null)
        {
            WritingHost.Children.Clear();
            return true;
        }

        bool saved;
        try
        {
            saved = await page.SaveBeforeLeaveAsync();
        }
        catch
        {
            // 保存失败时留在当前工作台，避免静默丢弃未保存的正文。
            saved = false;
        }

        if (!saved)
        {
            return false;
        }

        page.BackRequested -= OnWritingBackRequested;
        page.SettingsRequested -= OnWritingSettingsRequested;
        page.SearchRequested -= OnWritingSearchRequested;
        page.SyncRequested -= OnWritingSyncRequested;
        _writingPage = null;
        WritingHost.Children.Clear();
        return true;
    }

    /// <summary>关窗前保存当前工作台章节；返回 false 时窗口保持打开。</summary>
    public async Task<bool> SaveBeforeCloseAsync()
    {
        var page = _writingPage;
        if (page is null)
        {
            return true;
        }

        try
        {
            return await page.SaveBeforeLeaveAsync();
        }
        catch
        {
            return false;
        }
    }

    private async void OnWritingBackRequested()
    {
        await LeaveWritingAsync();
    }

    private async Task LeaveWritingAsync()
    {
        if (!await DetachWritingPageAsync())
        {
            return;
        }

        WritingHost.Visibility = Visibility.Collapsed;
        Hub.Visibility = Visibility.Visible;
        await ShowSectionAsync(HubSection.Projects, reload: true);
    }

    private async void OnWritingSettingsRequested()
    {
        await OpenSettingsOverlayAsync();
    }

    private async void OnWritingSearchRequested()
    {
        await OpenSearchOverlayAsync();
    }

    private async void OnWritingSyncRequested()
    {
        await OpenSyncOverlayAsync();
    }

    private async Task ShowErrorAsync(string title, string message)
    {
        if (XamlRoot is null)
        {
            return;
        }

        var dialog = new ContentDialog
        {
            XamlRoot = XamlRoot,
            Title = title,
            Content = new TextBlock { Text = message, TextWrapping = TextWrapping.Wrap },
            CloseButtonText = "确定",
        };
        try
        {
            await dialog.ShowAsync();
        }
        catch
        {
            // 已打开其他 ContentDialog 时不叠层弹窗。
        }
    }
}
