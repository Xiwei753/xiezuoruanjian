using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Windows.Graphics;

namespace Sujian.App;

public sealed partial class MainWindow : Window
{
    private bool _allowClose;
    private bool _closeSaveInProgress;

    public MainWindow()
    {
        InitializeComponent();
        Title = "素笺写作";
        // 默认宽屏窗口，符合桌面宽屏骨架；用户仍可自由缩放。
        AppWindow.Resize(new SizeInt32(1440, 900));
        if (AppWindow.Presenter is OverlappedPresenter presenter)
        {
            presenter.PreferredMinimumWidth = 920;
            presenter.PreferredMinimumHeight = 640;
        }
        // 先让工作台完成版本化保存，再真正关闭窗口；保存失败时保持窗口打开并由工作台显示错误。
        AppWindow.Closing += OnAppWindowClosing;
        Closed += OnClosed;
    }

    private async void OnAppWindowClosing(AppWindow sender, AppWindowClosingEventArgs args)
    {
        if (_allowClose)
        {
            return;
        }

        // AppWindow.Closing 是同步事件，不能等待异步保存，因此先取消本次关闭，保存完成后再主动关闭。
        args.Cancel = true;
        if (_closeSaveInProgress)
        {
            return;
        }

        _closeSaveInProgress = true;
        try
        {
            var saved = await Shell.SaveBeforeCloseAsync();
            if (!saved)
            {
                return;
            }

            _allowClose = true;
            Close();
        }
        catch
        {
            // 保存异常由工作台展示；这里保留窗口，避免静默丢弃未保存的正文。
        }
        finally
        {
            _closeSaveInProgress = false;
        }
    }

    private void OnClosed(object sender, WindowEventArgs args)
    {
        // 关窗前同步刷新设置防抖队列并释放 Core 句柄；失败不阻断退出。
        // 这里必须在 UI 线程直接走同步保存，不能阻塞等待会回到 UI 线程的异步方法。
        try
        {
            Services.AppState.Instance.FlushBeforeExit();
            Services.AppState.Instance.Dispose();
        }
        catch
        {
            // 退出路径不弹窗。
        }
    }
}
