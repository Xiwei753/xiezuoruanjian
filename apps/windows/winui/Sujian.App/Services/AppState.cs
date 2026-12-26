using System.Text.Json;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;
using Sujian.Core;
using Windows.Networking.Connectivity;
using Windows.UI.ViewManagement;

namespace Sujian.App.Services;

/// <summary>
/// 客户端进程级状态：Core 服务句柄、设置/主题快照与平台能力（系统外观、网络）监听。
/// 所有业务状态仍归共享 Rust Core；这里只保存设置的内存镜像与防抖保存任务。
/// </summary>
public sealed class AppState : IDisposable
{
    private static readonly JsonSerializerOptions CloneOptions = new()
    {
        PropertyNamingPolicy = JsonNamingPolicy.CamelCase,
        PropertyNameCaseInsensitive = true,
    };

    private readonly WriterCoreService _core = new();
    private readonly SemaphoreSlim _initGate = new(1, 1);
    private CancellationTokenSource? _saveDebounce;
    private DispatcherQueue? _dispatcher;
    private UISettings? _uiSettings;
    private bool _watchersStarted;
    private bool _disposed;
    private string? _lastInitError;

    public static AppState Instance { get; } = new();

    public WriterCoreService Core => _core;
    public CoreSnapshot? Snapshot { get; private set; }
    public LocalSettingsDto? Settings { get; private set; }
    public LocalSettingsRangesDto? Ranges { get; private set; }
    public IReadOnlyList<BuiltinThemeDto> Themes { get; private set; } = Array.Empty<BuiltinThemeDto>();
    public bool IsReady { get; private set; }
    public string? LastInitError => _lastInitError;
    public string DeviceId => Snapshot?.DeviceId ?? string.Empty;
    public WriterCorePaths? Paths => Snapshot?.Paths;

    /// <summary>设置值或主题解析发生变化；页面据此刷新自身文字/画笔。</summary>
    public event Action? SettingsChanged;

    /// <summary>有效明暗或内置主题变化；壳层据此重新应用主题资源。</summary>
    public event Action? ThemeChanged;

    /// <summary>平台网络快照变化（供同步面板显示，不代表同步结果）。</summary>
    public event Action<bool, bool>? NetworkChanged;

    public AppTheme CurrentTheme => ThemeResolver.Resolve(Settings, Themes, IsSystemDarkNow());

    public AppTheme ResolveTheme(bool isDark) => ThemeResolver.Resolve(Settings, Themes, isDark);

    public async Task InitializeAsync(CancellationToken cancellationToken = default)
    {
        ObjectDisposedException.ThrowIf(_disposed, this);
        await _initGate.WaitAsync(cancellationToken).ConfigureAwait(true);
        try
        {
            if (IsReady)
            {
                return;
            }

            _lastInitError = null;
            _dispatcher = DispatcherQueue.GetForCurrentThread();
            var snapshot = await _core.OpenAsync(cancellationToken).ConfigureAwait(true);
            Snapshot = snapshot;
            Themes = snapshot.Themes;
            Ranges = snapshot.Ranges ?? DefaultRanges();
            var settings = snapshot.Settings ?? DefaultSettings();
            NormalizeSettings(settings, Themes);
            Settings = settings;
            // 诊断开关随本地设置一起进入 Core 诊断运行时；失败只记录，不阻断客户端启动。
            await SyncDiagnosticsAsync(settings, cancellationToken).ConfigureAwait(true);
            IsReady = true;
            StartPlatformWatchers();
            SettingsChanged?.Invoke();
            ThemeChanged?.Invoke();
        }
        catch (Exception ex)
        {
            _lastInitError = Describe(ex);
            throw;
        }
        finally
        {
            _initGate.Release();
        }
    }

    /// <summary>
    /// 修改设置的内存镜像并防抖写回 Core。写回仍走 Core 的 save_local_settings，
    /// 平台侧不持久化任何副本；写回失败时保留内存值等待下一次重试。
    /// </summary>
    public void UpdateSettings(Action<LocalSettingsDto> mutate)
    {
        if (Settings is null)
        {
            return;
        }

        mutate(Settings);
        SettingsChanged?.Invoke();
        ScheduleSave();
    }

    /// <summary>
    /// 只给外观/主题相关设置使用：除 SettingsChanged 外还重新解析并应用主题画笔。
    /// 字号/行距等编辑设置走 UpdateSettings，避免每次拖动都重建主题资源。
    /// </summary>
    public void UpdateThemeSettings(Action<LocalSettingsDto> mutate)
    {
        if (Settings is null)
        {
            return;
        }

        mutate(Settings);
        SettingsChanged?.Invoke();
        ThemeChanged?.Invoke();
        ScheduleSave();
    }

    public async Task FlushSettingsAsync()
    {
        _saveDebounce?.Cancel();
        _saveDebounce?.Dispose();
        _saveDebounce = null;
        await PersistSettingsAsync(CancellationToken.None).ConfigureAwait(false);
    }

    /// <summary>窗口关闭时的同步刷新；只写设置快照，不递归等待 UI 调度器。</summary>
    public void FlushBeforeExit()
    {
        _saveDebounce?.Cancel();
        _saveDebounce?.Dispose();
        _saveDebounce = null;
        if (Settings is null)
        {
            return;
        }

        try
        {
            var snapshot = CloneSettings(Settings);
            _core.SaveLocalSettingsAsync(snapshot).GetAwaiter().GetResult();
            // 退出时也尽量把最新诊断开关交给 Core；失败不影响退出保存路径。
            _core.SetDiagnosticsConfigAsync(snapshot.DiagnosticsEnabled, snapshot.DiagnosticsVerbose)
                .GetAwaiter()
                .GetResult();
        }
        catch
        {
            // 退出路径不弹窗，Core 会在下次启动按事实源读取。
        }
    }

    public async Task FlushBeforeExitAsync()
    {
        await FlushSettingsAsync().ConfigureAwait(false);
    }

    private void ScheduleSave()
    {
        _saveDebounce?.Cancel();
        _saveDebounce?.Dispose();
        var cts = new CancellationTokenSource();
        _saveDebounce = cts;
        _ = Task.Run(async () =>
        {
            try
            {
                await Task.Delay(400, cts.Token).ConfigureAwait(false);
                await PersistSettingsAsync(cts.Token).ConfigureAwait(false);
            }
            catch (OperationCanceledException)
            {
                // 新的修改取消了上一轮防抖。
            }
            catch
            {
                // 内存值继续生效，下一次修改/关闭时会再尝试写回。
            }
        });
    }

    private async Task PersistSettingsAsync(CancellationToken cancellationToken)
    {
        if (!IsReady || Settings is null)
        {
            return;
        }

        try
        {
            var snapshot = CloneSettings(Settings);
            await _core.SaveLocalSettingsAsync(snapshot, cancellationToken).ConfigureAwait(false);
            // 设置落盘后同步诊断开关；best-effort 失败不能反过来把设置保存报成失败。
            await SyncDiagnosticsAsync(snapshot, cancellationToken).ConfigureAwait(false);
        }
        catch (OperationCanceledException)
        {
            throw;
        }
        catch
        {
            // 保存失败保留内存值；不把失败静默写成成功。
        }
    }

    private async Task SyncDiagnosticsAsync(LocalSettingsDto settings, CancellationToken cancellationToken)
    {
        try
        {
            await _core.SetDiagnosticsConfigAsync(
                settings.DiagnosticsEnabled,
                settings.DiagnosticsVerbose,
                cancellationToken).ConfigureAwait(false);
        }
        catch (OperationCanceledException)
        {
            // 诊断开关同步只是附带动作；取消/失败都不应阻断初始化或设置持久化。
        }
        catch (Exception ex)
        {
            System.Diagnostics.Debug.WriteLine($"同步诊断配置失败：{Describe(ex)}");
        }
    }

    private static LocalSettingsDto CloneSettings(LocalSettingsDto source)
    {
        var json = JsonSerializer.Serialize(source, CloneOptions);
        return JsonSerializer.Deserialize<LocalSettingsDto>(json, CloneOptions) ?? source;
    }

    private void StartPlatformWatchers()
    {
        if (_watchersStarted)
        {
            return;
        }

        _watchersStarted = true;
        try
        {
            _uiSettings = new UISettings();
            _uiSettings.ColorValuesChanged += OnSystemColorValuesChanged;
        }
        catch
        {
            _uiSettings = null;
        }

        try
        {
            NetworkInformation.NetworkStatusChanged += OnNetworkStatusChanged;
        }
        catch
        {
            // 网络监听不可用时仍保留 Core 初始快照。
        }
    }

    private void OnSystemColorValuesChanged(UISettings sender, object args)
    {
        if (_dispatcher is null)
        {
            return;
        }

        _dispatcher.TryEnqueue(() =>
        {
            if (Settings is null)
            {
                return;
            }

            var mode = Settings.AppearanceMode;
            if (string.Equals(mode, "system", StringComparison.OrdinalIgnoreCase))
            {
                ThemeChanged?.Invoke();
            }
        });
    }

    private void OnNetworkStatusChanged(object sender)
    {
        var (connected, metered) = GetNetworkSnapshot();

        if (_dispatcher is not null)
        {
            _dispatcher.TryEnqueue(async () =>
            {
                NetworkChanged?.Invoke(connected, metered);
                try
                {
                    await _core.UpdateNetworkStateAsync(connected, metered).ConfigureAwait(true);
                }
                catch
                {
                    // 同步能力状态由 Core 自己维护；这里只是平台快照上报。
                }
            });
        }
    }

    /// <summary>
    /// 读取 Windows 当前网络快照。只用于呈现与上报 Core，不代表同步或登录状态。
    /// </summary>
    public (bool IsConnected, bool IsMetered) GetNetworkSnapshot()
    {
        try
        {
            var profile = NetworkInformation.GetInternetConnectionProfile();
            if (profile is null)
            {
                return (false, false);
            }

            var connected = profile.GetNetworkConnectivityLevel() != NetworkConnectivityLevel.None;
            var cost = profile.GetConnectionCost();
            var metered = cost.NetworkCostType is NetworkCostType.Fixed or NetworkCostType.Variable;
            return (connected, metered);
        }
        catch
        {
            // 读取失败按不可用处理，不伪造在线状态。
            return (false, false);
        }
    }

    private bool IsSystemDarkNow()
    {
        try
        {
            if (_uiSettings is not null)
            {
                var color = _uiSettings.GetColorValue(UIColorType.Background);
                return color.R + color.G + color.B < 382;
            }
        }
        catch
        {
            // 回退到应用启动时的系统主题。
        }

        return Application.Current?.RequestedTheme == ApplicationTheme.Dark;
    }

    private static void NormalizeSettings(LocalSettingsDto settings, IReadOnlyList<BuiltinThemeDto> themes)
    {
        if (string.IsNullOrWhiteSpace(settings.AppearanceMode))
        {
            settings.AppearanceMode = "system";
        }

        if (string.IsNullOrWhiteSpace(settings.SelectedBuiltinThemeId) && themes.Count > 0)
        {
            settings.SelectedBuiltinThemeId = themes[0].ThemeId;
        }

        if (settings.AutoSaveDelayMs == 0)
        {
            settings.AutoSaveDelayMs = 1500;
        }

        if (settings.EditorFontSize <= 0)
        {
            settings.EditorFontSize = 16;
        }

        if (settings.EditorLineSpacingMultiplier <= 0)
        {
            settings.EditorLineSpacingMultiplier = 1.5f;
        }
    }

    private static LocalSettingsDto DefaultSettings() => new()
    {
        AppearanceMode = "system",
        AutoSaveEnabled = true,
        EditorFontSize = 16,
        EditorLineSpacingMultiplier = 1.5f,
        AutoSaveDelayMs = 1500,
        DiagnosticsEnabled = true,
        DiagnosticsVerbose = true,
    };

    private static LocalSettingsRangesDto DefaultRanges() => new()
    {
        FontSize = new SettingsRangeDto { Min = 12, Max = 32, Step = 1 },
        LineSpacing = new SettingsRangeDto { Min = 1.2, Max = 2.4, Step = 0.05 },
        AutoIndentWidth = new SettingsRangeDto { Min = 1, Max = 4, Step = 1 },
        AnimationDurationMs = new SettingsRangeDto { Min = 80, Max = 600, Step = 20 },
        AutoSaveDelayMs = new SettingsRangeDto { Min = 500, Max = 15000, Step = 500 },
    };

    public static string Describe(Exception error)
    {
        if (error is SujianCoreException core && !string.IsNullOrWhiteSpace(core.Message))
        {
            return core.Message;
        }

        return string.IsNullOrWhiteSpace(error.Message) ? error.GetType().Name : error.Message;
    }

    public void Dispose()
    {
        if (_disposed)
        {
            return;
        }

        _disposed = true;
        _saveDebounce?.Cancel();
        _saveDebounce?.Dispose();
        if (_uiSettings is not null)
        {
            try
            {
                _uiSettings.ColorValuesChanged -= OnSystemColorValuesChanged;
            }
            catch
            {
                // 忽略窗口关闭阶段的监听器拆卸失败。
            }
        }

        try
        {
            NetworkInformation.NetworkStatusChanged -= OnNetworkStatusChanged;
        }
        catch
        {
            // 同上。
        }

        _core.Dispose();
        _initGate.Dispose();
    }
}
