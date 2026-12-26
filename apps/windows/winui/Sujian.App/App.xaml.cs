using System.Diagnostics;
using Microsoft.UI.Xaml;

namespace Sujian.App;

/// <summary>
/// 应用入口。窗口只承载 XAML 壳层；Core 初始化、设置与导航状态都在
/// Services/AppState 与各页 ViewModel 中，业务事实来源始终是共享 Rust Core。
/// </summary>
public partial class App : Application
{
    private Window? _window;

    public App()
    {
        InitializeComponent();
        UnhandledException += OnUnhandledException;
    }

    protected override void OnLaunched(LaunchActivatedEventArgs args)
    {
        _window = new MainWindow();
        _window.Activate();
    }

    private static void OnUnhandledException(object sender, Microsoft.UI.Xaml.UnhandledExceptionEventArgs e)
    {
        // 诊断日志由 Core 处理；这里只保留调试输出，避免二次弹窗打断写作。
        Debug.WriteLine($"Sujian.App unhandled: {e.Exception}");
    }
}
