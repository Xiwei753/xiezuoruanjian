using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Sujian.App.Services;

namespace Sujian.App.Views;

/// <summary>
/// 同步浮层。Core 的 Windows C# 封装首版尚无同步协议接口，
/// 这里只展示本机网络快照与数据目录，并占位说明同步入口；不伪造登录/同步状态。
/// </summary>
public sealed partial class SyncOverlay : UserControl
{
    private bool _open;
    private bool _subscribedNetwork;
    private bool _subscribedTheme;

    /// <summary>浮层关闭后触发；由壳层恢复覆盖前的页面状态。</summary>
    public event Action? Closed;

    public SyncOverlay()
    {
        InitializeComponent();
        Unloaded += OnUnloaded;
    }

    /// <summary>显示浮层并订阅平台网络/主题变化；关闭时统一退订。</summary>
    public Task OpenAsync()
    {
        _open = true;
        Visibility = Visibility.Visible;
        ErrorText.Visibility = Visibility.Collapsed;
        Subscribe();
        UpdatePaths();
        ShowNetwork();
        return Task.CompletedTask;
    }

    private void Subscribe()
    {
        if (!_subscribedNetwork)
        {
            AppState.Instance.NetworkChanged += OnNetworkChanged;
            _subscribedNetwork = true;
        }

        if (!_subscribedTheme)
        {
            AppState.Instance.ThemeChanged += OnThemeChanged;
            _subscribedTheme = true;
        }
    }

    private void Unsubscribe()
    {
        if (_subscribedNetwork)
        {
            AppState.Instance.NetworkChanged -= OnNetworkChanged;
            _subscribedNetwork = false;
        }

        if (_subscribedTheme)
        {
            AppState.Instance.ThemeChanged -= OnThemeChanged;
            _subscribedTheme = false;
        }
    }

    private void UpdatePaths()
    {
        var paths = AppState.Instance.Paths;
        PathsText.Text = paths is null
            ? "数据目录尚未就绪。"
            : $"数据根：{paths.AppDataRoot}\n作品目录：{paths.ProjectsRoot}\n日志目录：{paths.LogDir}";
    }

    private void ShowNetwork()
    {
        var (connected, metered) = AppState.Instance.GetNetworkSnapshot();
        var palette = AppState.Instance.CurrentTheme.Palette;
        NetworkDot.Fill = new SolidColorBrush(connected ? palette.Success : palette.OutlineVariant);
        NetworkText.Text = connected
            ? (metered ? "已连接网络（按流量计费）" : "已连接网络")
            : "当前没有可用网络";
    }

    private void OnNetworkChanged(bool isConnected, bool isMetered)
    {
        if (_open)
        {
            ShowNetwork();
        }
    }

    private void OnThemeChanged()
    {
        if (_open)
        {
            ShowNetwork();
        }
    }

    private async void OnRefreshClick(object sender, RoutedEventArgs e)
    {
        RefreshButton.IsEnabled = false;
        ErrorText.Visibility = Visibility.Collapsed;
        try
        {
            await AppState.Instance.Core.RefreshNetworkStateAsync();
            ShowNetwork();
        }
        catch (Exception ex)
        {
            ErrorText.Text = "刷新网络状态失败：" + AppState.Describe(ex);
            ErrorText.Visibility = Visibility.Visible;
        }
        finally
        {
            RefreshButton.IsEnabled = true;
        }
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

    private void Close()
    {
        if (!_open)
        {
            return;
        }

        _open = false;
        Unsubscribe();
        Visibility = Visibility.Collapsed;
        Closed?.Invoke();
    }

    private void OnUnloaded(object sender, RoutedEventArgs e)
    {
        Unsubscribe();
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
}
