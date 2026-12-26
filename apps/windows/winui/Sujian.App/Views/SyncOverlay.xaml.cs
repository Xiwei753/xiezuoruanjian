using System.Globalization;
using System.Text;
using System.Text.Json;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Sujian.App.Services;
using Sujian.Core;
using Windows.System;

namespace Sujian.App.Views;

/// <summary>
/// 同步浮层。配置、手动同步、同步前检查、网络诊断、报告与冲突处理全部调用
/// Core C ABI（经 <see cref="WriterCoreService"/> 封装），平台层只展示 Core 返回的状态，
/// 不复制同步协议或冲突裁决逻辑。
/// </summary>
public sealed partial class SyncOverlay : UserControl
{
    private readonly record struct ConflictEntry(
        string TargetKind,
        string? ProjectId,
        string ProjectTitle,
        string Path,
        string Kind);

    private bool _open;
    private bool _subscribedNetwork;
    private bool _subscribedTheme;
    private bool _busy;
    private bool _syncing;
    private bool _hasSecret;
    private JsonElement? _lastConflicts;
    private Microsoft.UI.Dispatching.DispatcherQueueTimer? _progressTimer;

    /// <summary>浮层关闭后触发；由壳层恢复覆盖前的页面状态。</summary>
    public event Action? Closed;

    public SyncOverlay()
    {
        InitializeComponent();
        Unloaded += OnUnloaded;
    }

    /// <summary>显示浮层并订阅平台网络/主题变化；关闭时统一退订。</summary>
    public async Task OpenAsync()
    {
        _open = true;
        Visibility = Visibility.Visible;
        ClearMessage();
        Subscribe();
        UpdatePaths();
        ShowNetwork();
        await LoadAsync();
    }

    private async Task LoadAsync()
    {
        if (!AppState.Instance.IsReady)
        {
            ShowMessage("Core 尚未初始化。", isError: true);
            return;
        }

        try
        {
            var core = AppState.Instance.Core;
            var config = await core.LoadSyncConfigAsync();
            var hasSecret = false;
            try
            {
                hasSecret = await core.HasSyncSecretAsync();
            }
            catch
            {
                // 凭据状态读取失败不阻断配置展示；保存时会再次校验。
            }
            ApplyConfig(config, hasSecret);
            try
            {
                var pending = await core.SyncHasPendingMutationsAsync();
                await RefreshStatusAsync(pending);
            }
            catch (Exception ex)
            {
                ShowMessage("读取同步状态失败：" + AppState.Describe(ex), isError: true);
            }
        }
        catch (Exception ex)
        {
            ShowMessage("读取同步配置失败：" + AppState.Describe(ex), isError: true);
        }
    }

    private void ApplyConfig(SyncConfigDto? config, bool hasSecret)
    {
        var provider = config?.ProviderConfig;
        RemoteUrlBox.Text = provider?.RemoteUrl ?? string.Empty;
        BranchBox.Text = string.IsNullOrWhiteSpace(provider?.Branch) ? "main" : provider.Branch;
        UsernameBox.Text = provider?.Username ?? string.Empty;
        EnabledToggle.IsOn = config?.Enabled ?? true;
        AutoSyncToggle.IsOn = config?.AutoSync ?? false;
        IntervalBox.Value = Math.Clamp((double)(config?.SyncIntervalSeconds ?? 300), 60, 3600);
        TokenBox.Password = string.Empty;
        ClearTokenCheck.IsChecked = false;
        _hasSecret = hasSecret;
        UpdateTokenState();
    }

    private void UpdateTokenState()
    {
        TokenStateText.Text = _hasSecret
            ? "已保存访问凭据。留空保存不会改动，勾选“清除已保存的访问凭据”可移除。"
            : "尚未保存访问凭据；公开仓库可以留空。";
    }

    private async Task RefreshStatusAsync(bool pending)
    {
        var core = AppState.Instance.Core;
        PendingText.Text = pending ? "有尚未上传的本地变更" : "没有待上传的本地变更";

        var state = await core.LoadFullSyncStateAsync();
        LastSyncText.Text = DescribeState(state);

        var report = await core.LoadLatestFullSyncReportAsync();
        ReportText.Text = DescribeReport(report);

        _lastConflicts = await core.ListAllSyncConflictsAsync();
        RenderConflicts(_lastConflicts ?? default);
    }

    // ── 操作 ──

    private async void OnSaveConfigClick(object sender, RoutedEventArgs e)
    {
        if (_busy || !AppState.Instance.IsReady)
        {
            return;
        }

        SetBusy(true);
        ClearMessage();
        try
        {
            var core = AppState.Instance.Core;
            var remoteUrl = RemoteUrlBox.Text?.Trim() ?? string.Empty;
            if (string.IsNullOrEmpty(remoteUrl))
            {
                ShowMessage("请填写仓库地址。", isError: true);
                return;
            }
            var branch = BranchBox.Text?.Trim();
            if (string.IsNullOrEmpty(branch))
            {
                branch = "main";
            }
            var username = UsernameBox.Text?.Trim() ?? string.Empty;
            var token = TokenBox.Password ?? string.Empty;
            string? credentialUpdate = ClearTokenCheck.IsChecked == true
                ? string.Empty
                : (string.IsNullOrEmpty(token) ? null : token);

            var current = await core.LoadSyncConfigAsync();
            var existing = current?.ProviderConfig;
            // 同一端点保留原 provider 路由（例如 GitHub 的 transport），新端点统一 Git HTTPS，
            // 与 Qt 客户端保存草稿的行为一致。
            var sameEndpoint = existing is not null
                && string.Equals(existing.RemoteUrl.Trim(), remoteUrl, StringComparison.Ordinal);
            var providerType = sameEndpoint && !string.IsNullOrWhiteSpace(existing!.Type)
                ? existing.Type!
                : "git_https";
            var config = new SyncConfigDto
            {
                Enabled = EnabledToggle.IsOn,
                ActiveProvider = providerType,
                ProviderConfig = new SyncProviderConfigDto
                {
                    Type = providerType,
                    RemoteUrl = remoteUrl,
                    Branch = branch,
                    Username = username,
                    Transport = sameEndpoint ? existing?.Transport : null,
                },
                AutoSync = AutoSyncToggle.IsOn,
                SyncIntervalSeconds = NormalizeInterval(IntervalBox.Value),
                HasNetworkPermission = current?.HasNetworkPermission ?? true,
                HasNetworkStatePermission = current?.HasNetworkStatePermission ?? true,
            };

            var saved = await core.SaveSyncConfigAsync(config, credentialUpdate);
            if (saved)
            {
                _hasSecret = ClearTokenCheck.IsChecked == true
                    ? false
                    : (!string.IsNullOrEmpty(token) || _hasSecret);
                TokenBox.Password = string.Empty;
                ClearTokenCheck.IsChecked = false;
                UpdateTokenState();
                ShowMessage("同步设置已保存。", isError: false);
                var pending = await core.SyncHasPendingMutationsAsync();
                await RefreshStatusAsync(pending);
            }
            else
            {
                ShowMessage("Core 未确认同步设置已保存。", isError: true);
            }
        }
        catch (Exception ex)
        {
            ShowMessage("保存同步设置失败：" + AppState.Describe(ex), isError: true);
        }
        finally
        {
            SetBusy(false);
        }
    }

    private async void OnSyncClick(object sender, RoutedEventArgs e)
    {
        if (_busy || _syncing || !AppState.Instance.IsReady)
        {
            return;
        }

        _syncing = true;
        SetBusy(true);
        ClearMessage();
        SyncProgressBar.Visibility = Visibility.Visible;
        ProgressText.Visibility = Visibility.Visible;
        ProgressText.Text = "正在准备同步…";
        StartProgressTimer();
        try
        {
            var core = AppState.Instance.Core;
            var result = await core.PerformFullSyncAsync("manual", forceSync: true);
            ReportText.Text = DescribeResult(result);
            var failed = IsFailureStatus(result.OverallStatus);
            ShowMessage(failed ? "同步未成功，详情见下方结果。" : "同步完成。", failed);
            var pending = await core.SyncHasPendingMutationsAsync();
            await RefreshStatusAsync(pending);
        }
        catch (Exception ex)
        {
            ShowMessage("同步失败：" + AppState.Describe(ex), isError: true);
            try
            {
                var pending = await AppState.Instance.Core.SyncHasPendingMutationsAsync();
                await RefreshStatusAsync(pending);
            }
            catch
            {
                // 状态刷新失败不覆盖已展示的同步错误。
            }
        }
        finally
        {
            StopProgressTimer();
            SyncProgressBar.Visibility = Visibility.Collapsed;
            ProgressText.Visibility = Visibility.Collapsed;
            ProgressText.Text = string.Empty;
            _syncing = false;
            SetBusy(false);
        }
    }

    private async void OnDryRunClick(object sender, RoutedEventArgs e)
    {
        if (_busy || !AppState.Instance.IsReady)
        {
            return;
        }

        SetBusy(true);
        ClearMessage();
        try
        {
            var data = await AppState.Instance.Core.FullSyncDryRunAsync();
            ReportText.Text = DescribeDryRun(data);
            ShowMessage("同步前检查完成。", isError: false);
        }
        catch (Exception ex)
        {
            ShowMessage("同步前检查失败：" + AppState.Describe(ex), isError: true);
        }
        finally
        {
            SetBusy(false);
        }
    }

    private async void OnDiagnosticsClick(object sender, RoutedEventArgs e)
    {
        if (_busy || !AppState.Instance.IsReady)
        {
            return;
        }

        SetBusy(true);
        ClearMessage();
        try
        {
            var data = await AppState.Instance.Core.FullSyncDiagnosticsAsync();
            ReportText.Text = DescribeDiagnostics(data);
            ShowMessage("网络诊断完成。", isError: false);
        }
        catch (Exception ex)
        {
            ShowMessage("网络诊断失败：" + AppState.Describe(ex), isError: true);
        }
        finally
        {
            SetBusy(false);
        }
    }

    private async void OnRefreshClick(object sender, RoutedEventArgs e)
    {
        if (_busy || !AppState.Instance.IsReady)
        {
            return;
        }

        SetBusy(true);
        ClearMessage();
        try
        {
            var core = AppState.Instance.Core;
            await core.RefreshNetworkStateAsync();
            ShowNetwork();
            var pending = await core.SyncHasPendingMutationsAsync();
            await RefreshStatusAsync(pending);
            ShowMessage("已刷新同步状态。", isError: false);
        }
        catch (Exception ex)
        {
            ShowMessage("刷新同步状态失败：" + AppState.Describe(ex), isError: true);
        }
        finally
        {
            SetBusy(false);
        }
    }

    private void SetBusy(bool busy)
    {
        _busy = busy;
        var enable = !busy;
        SyncButton.IsEnabled = enable && !_syncing;
        DryRunButton.IsEnabled = enable;
        DiagnosticsButton.IsEnabled = enable;
        RefreshButton.IsEnabled = enable;
        SaveConfigButton.IsEnabled = enable;
    }

    // ── 同步进度轮询 ──

    private void StartProgressTimer()
    {
        StopProgressTimer();
        var timer = Microsoft.UI.Dispatching.DispatcherQueue.GetForCurrentThread().CreateTimer();
        timer.Interval = TimeSpan.FromSeconds(1);
        timer.Tick += OnProgressTick;
        _progressTimer = timer;
        timer.Start();
    }

    private void StopProgressTimer()
    {
        if (_progressTimer is null)
        {
            return;
        }

        _progressTimer.Stop();
        _progressTimer.Tick -= OnProgressTick;
        _progressTimer = null;
    }

    private async void OnProgressTick(Microsoft.UI.Dispatching.DispatcherQueueTimer sender, object args)
    {
        if (!_syncing || !AppState.Instance.IsReady)
        {
            return;
        }

        try
        {
            var progress = await AppState.Instance.Core.SyncPhaseProgressAsync();
            if (!_syncing)
            {
                return;
            }

            var phase = string.IsNullOrWhiteSpace(progress.Phase) ? "进行中" : PhaseLabel(progress.Phase!);
            ProgressText.Text = progress.TotalTargets > 0
                ? $"阶段：{phase} · 目标 {progress.FinishedTargets}/{progress.TotalTargets}"
                : $"阶段：{phase}";
        }
        catch
        {
            // 进度只读展示，失败不打断同步。
        }
    }

    // ── 冲突列表 ──

    private void RenderConflicts(JsonElement conflicts)
    {
        ConflictsPanel.Children.Clear();
        var entries = new List<ConflictEntry>();
        if (conflicts.ValueKind == JsonValueKind.Array)
        {
            foreach (var item in conflicts.EnumerateArray())
            {
                var path = GetString(item, "path") ?? string.Empty;
                if (string.IsNullOrEmpty(path))
                {
                    continue;
                }
                entries.Add(new ConflictEntry(
                    GetString(item, "targetKind") ?? GetString(item, "target_kind") ?? "project",
                    NullIfEmpty(GetString(item, "projectId") ?? GetString(item, "project_id")),
                    GetString(item, "projectTitle") ?? GetString(item, "project_title") ?? string.Empty,
                    path,
                    GetString(item, "kind") ?? string.Empty));
            }
        }

        ConflictsCountText.Text = entries.Count == 0 ? string.Empty : $"{entries.Count} 条";
        NoConflictsText.Visibility = entries.Count == 0 ? Visibility.Visible : Visibility.Collapsed;
        foreach (var entry in entries.Take(20))
        {
            ConflictsPanel.Children.Add(BuildConflictRow(entry));
        }
    }

    private Border BuildConflictRow(ConflictEntry entry)
    {
        var palette = AppState.Instance.CurrentTheme.Palette;
        var panel = new StackPanel { Spacing = 6 };
        var title = string.IsNullOrEmpty(entry.ProjectTitle)
            ? ConflictKindLabel(entry.Kind)
            : $"{entry.ProjectTitle} · {ConflictKindLabel(entry.Kind)}";
        panel.Children.Add(new TextBlock
        {
            Text = title,
            FontSize = 14,
            TextWrapping = TextWrapping.Wrap,
            Foreground = new SolidColorBrush(palette.OnSurface),
        });
        panel.Children.Add(new TextBlock
        {
            Text = entry.Path,
            FontSize = 12,
            TextWrapping = TextWrapping.Wrap,
            Foreground = new SolidColorBrush(palette.OnSurfaceVariant),
        });

        var buttons = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        AddConflictButton(buttons, entry, "保留本地", "keep_local");
        AddConflictButton(buttons, entry, "采用远端", "take_remote");
        AddConflictButton(buttons, entry, "标记已合并", "mark_merged");
        panel.Children.Add(buttons);

        return new Border
        {
            Background = new SolidColorBrush(palette.SurfaceContainer),
            BorderBrush = new SolidColorBrush(palette.OutlineVariant),
            BorderThickness = new Thickness(1),
            CornerRadius = new CornerRadius(10),
            Padding = new Thickness(12, 10, 12, 10),
            Child = panel,
        };
    }

    private void AddConflictButton(StackPanel host, ConflictEntry entry, string label, string decision)
    {
        var button = new Button
        {
            Content = label,
            FontSize = 13,
            Padding = new Thickness(10, 4, 10, 4),
        };
        button.Click += async (_, _) => await ResolveConflictAsync(entry, decision);
        host.Children.Add(button);
    }

    private async Task ResolveConflictAsync(ConflictEntry entry, string decision)
    {
        if (_busy || !AppState.Instance.IsReady)
        {
            return;
        }

        SetBusy(true);
        ClearMessage();
        try
        {
            var core = AppState.Instance.Core;
            var applied = await core.ResolveSyncConflictAsync(
                entry.TargetKind,
                entry.ProjectId,
                entry.Path,
                decision);
            ShowMessage(
                applied
                    ? "冲突决定已应用。"
                    : "冲突决定已记录，远端内容将在下次同步时应用。",
                isError: false);
            var pending = await core.SyncHasPendingMutationsAsync();
            await RefreshStatusAsync(pending);
        }
        catch (Exception ex)
        {
            ShowMessage("处理冲突失败：" + AppState.Describe(ex), isError: true);
        }
        finally
        {
            SetBusy(false);
        }
    }

    // ── 网络、主题、路径 ──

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
        if (!_open)
        {
            return;
        }

        ShowNetwork();
        if (MessageBar.Visibility == Visibility.Visible)
        {
            // 主题切换后重刷消息条配色（保留最近一次文本以恢复正确的前景/背景）。
            var palette = AppState.Instance.CurrentTheme.Palette;
            MessageText.Foreground = new SolidColorBrush(palette.OnSurface);
        }
        if (_lastConflicts is not null)
        {
            RenderConflicts(_lastConflicts.Value);
        }
    }

    private void ShowMessage(string text, bool isError)
    {
        var palette = AppState.Instance.CurrentTheme.Palette;
        MessageText.Text = text;
        MessageText.Foreground = new SolidColorBrush(isError ? palette.OnErrorContainer : palette.OnSurface);
        MessageBar.Background = new SolidColorBrush(isError ? palette.ErrorContainer : palette.SurfaceContainerHigh);
        MessageBar.Visibility = Visibility.Visible;
    }

    private void ClearMessage()
    {
        MessageBar.Visibility = Visibility.Collapsed;
        MessageText.Text = string.Empty;
    }

    // ── 文案与格式 ──

    private static string DescribeState(JsonElement? state)
    {
        if (state is null || state.Value.ValueKind != JsonValueKind.Object)
        {
            return "还没有同步记录。";
        }

        var root = state.Value;
        var status = GetString(root, "overall_status") ?? GetString(root, "overallStatus") ?? string.Empty;
        var lastSuccess = GetLong(root, "last_success_time") ?? GetLong(root, "lastSuccessTime");
        var lastAttempt = GetLong(root, "last_attempt_time") ?? GetLong(root, "lastAttemptTime");
        var failed = ArrayLength(root, "failed_targets") + ArrayLength(root, "failedTargets");
        var text = "最近同步：" + StatusLabel(status);
        if (lastSuccess is long success)
        {
            text += "；上次成功 " + FormatUnix(success);
        }
        else if (lastAttempt is long attempt)
        {
            text += "；上次尝试 " + FormatUnix(attempt);
        }
        if (failed > 0)
        {
            text += $"；失败目标 {failed} 个";
        }
        return text + "。";
    }

    private static string DescribeReport(JsonElement? report)
    {
        if (report is null || report.Value.ValueKind != JsonValueKind.Object)
        {
            return "还没有同步报告。";
        }

        var root = report.Value;
        var completed = GetInt(root, "completed_groups") ?? GetInt(root, "completedGroups") ?? 0;
        var failed = GetInt(root, "failed_groups") ?? GetInt(root, "failedGroups") ?? 0;
        var pending = GetInt(root, "pending_groups") ?? GetInt(root, "pendingGroups") ?? 0;
        var builder = new StringBuilder();
        builder.Append($"上次同步报告：完成 {completed} 组，失败 {failed} 组，待处理 {pending} 组。");
        if (root.TryGetProperty("failures", out var failures) && failures.ValueKind == JsonValueKind.Array)
        {
            var shown = 0;
            foreach (var item in failures.EnumerateArray())
            {
                if (shown >= 5)
                {
                    builder.Append("\n…");
                    break;
                }

                var path = GetString(item, "path") ?? string.Empty;
                var phase = GetString(item, "phase") ?? string.Empty;
                var category = GetString(item, "error_category") ?? GetString(item, "errorCategory") ?? string.Empty;
                var key = GetString(item, "message_key") ?? GetString(item, "messageKey") ?? string.Empty;
                var detail = GetString(item, "detail") ?? string.Empty;
                var line = "· " + path;
                if (!string.IsNullOrEmpty(phase))
                {
                    line += $"（阶段 {phase}）";
                }
                var reason = !string.IsNullOrEmpty(detail) ? detail : (!string.IsNullOrEmpty(key) ? key : category);
                if (!string.IsNullOrEmpty(reason))
                {
                    line += "：" + reason;
                }
                builder.Append('\n').Append(line);
                shown++;
            }
        }
        return builder.ToString();
    }

    private static string DescribeResult(FullSyncResultDto result)
    {
        var builder = new StringBuilder();
        builder.Append("同步结果：" + StatusLabel(result.OverallStatus));
        builder.Append(
            $"；上传 {result.TotalUploaded}，下载 {result.TotalDownloaded}，"
            + $"本地删除 {result.TotalLocalDeletes}，远端删除 {result.TotalRemoteDeletes}，"
            + $"覆盖 {result.TotalOverwritten}，忽略 {result.TotalIgnored}，冲突 {result.TotalConflicts}。");
        if (!string.IsNullOrWhiteSpace(result.Error))
        {
            builder.Append("\n错误：" + result.Error);
        }
        else if (!string.IsNullOrWhiteSpace(result.MessageKey))
        {
            builder.Append("\n错误键：" + result.MessageKey);
        }
        if (!string.IsNullOrWhiteSpace(result.FailureStage))
        {
            builder.Append($"\n失败阶段：{result.FailureStage}");
        }
        if (result.LocalContentChanged)
        {
            builder.Append("\n本地正文已按远端结果更新，请重新打开相关章节确认。");
        }
        return builder.ToString();
    }

    private static string DescribeDryRun(JsonElement? data)
    {
        if (data is null || data.Value.ValueKind != JsonValueKind.Object)
        {
            return "同步前检查完成（Core 未返回可读摘要）。";
        }

        var root = data.Value;
        var upload = GetInt(root, "totalToUpload") ?? GetInt(root, "total_to_upload") ?? 0;
        var download = GetInt(root, "totalToDownload") ?? GetInt(root, "total_to_download") ?? 0;
        var localDelete = GetInt(root, "totalToDeleteLocal") ?? GetInt(root, "total_to_delete_local") ?? 0;
        var remoteDelete = GetInt(root, "totalToDeleteRemote") ?? GetInt(root, "total_to_delete_remote") ?? 0;
        var ignored = GetInt(root, "totalIgnored") ?? GetInt(root, "total_ignored") ?? 0;
        var conflicts = GetInt(root, "totalConflicts") ?? GetInt(root, "total_conflicts") ?? 0;
        return $"同步前检查：待上传 {upload}，待下载 {download}，本地待删 {localDelete}，"
            + $"远端待删 {remoteDelete}，忽略 {ignored}，冲突 {conflicts}。";
    }

    private static string DescribeDiagnostics(JsonElement? data)
    {
        if (data is null || data.Value.ValueKind != JsonValueKind.Object)
        {
            return "网络诊断完成（Core 未返回可读摘要）。";
        }

        var diag = data.Value;
        if (diag.TryGetProperty("diagnostics", out var inner) && inner.ValueKind == JsonValueKind.Object)
        {
            diag = inner;
        }
        if (diag.ValueKind != JsonValueKind.Object)
        {
            return "网络诊断完成（Core 未返回可读摘要）。";
        }

        var success = diag.TryGetProperty("success", out var successValue)
            && successValue.ValueKind == JsonValueKind.True;
        var builder = new StringBuilder("网络诊断：" + (success ? "通过" : "未通过"));
        var network = GetString(diag, "networkStatus") ?? GetString(diag, "network_status");
        var auth = GetString(diag, "authStatus") ?? GetString(diag, "auth_status");
        var category = GetString(diag, "errorCategory") ?? GetString(diag, "error_category");
        var rawError = GetString(diag, "rawError") ?? GetString(diag, "raw_error");
        if (!string.IsNullOrEmpty(network))
        {
            builder.Append($"；网络 {network}");
        }
        if (!string.IsNullOrEmpty(auth))
        {
            builder.Append($"；认证 {auth}");
        }
        if (!string.IsNullOrEmpty(category))
        {
            builder.Append($"；分类 {category}");
        }
        if (!string.IsNullOrEmpty(rawError))
        {
            builder.Append($"；{rawError}");
        }
        return builder.ToString();
    }

    private static bool IsFailureStatus(string? status) =>
        status is "error" or "fatal_error" or "recoverable_error" or "conflict" or "partial_conflict";

    private static string StatusLabel(string? status) => status switch
    {
        "idle" => "空闲",
        "syncing" => "同步中",
        "success" => "成功",
        "configured_not_tested" => "已配置未测试",
        "conflict" => "有冲突",
        "partial_conflict" => "部分冲突",
        "recoverable_error" => "可重试失败",
        "fatal_error" => "致命失败",
        "error" => "失败",
        "no_changes" => "无变化",
        "latest_wins_applied" => "已应用最新版本",
        null or "" => "未知",
        _ => status,
    };

    private static string PhaseLabel(string phase) => phase switch
    {
        "prepare" => "准备",
        "seed" => "初始化",
        "transfer" => "传输",
        "commit" => "提交",
        "preflight" => "预检",
        _ => phase,
    };

    private static string ConflictKindLabel(string kind) => kind switch
    {
        "remote_deleted" => "远端已删除",
        "both_changed" => "双方已修改",
        _ => string.IsNullOrEmpty(kind) ? "冲突" : kind,
    };

    private static string FormatUnix(long seconds)
    {
        try
        {
            return DateTimeOffset.FromUnixTimeSeconds(seconds).ToLocalTime().ToString("yyyy-MM-dd HH:mm");
        }
        catch (ArgumentOutOfRangeException)
        {
            return seconds.ToString(CultureInfo.InvariantCulture);
        }
    }

    private static uint NormalizeInterval(double value)
    {
        if (double.IsNaN(value) || double.IsInfinity(value))
        {
            return 300;
        }
        var rounded = (long)Math.Round(value);
        return (uint)Math.Clamp(rounded, 60, 3600);
    }

    // ── JSON 读取辅助 ──

    private static string? GetString(JsonElement obj, string name)
    {
        if (obj.ValueKind != JsonValueKind.Object || !obj.TryGetProperty(name, out var value))
        {
            return null;
        }
        return value.ValueKind == JsonValueKind.String ? value.GetString() : null;
    }

    private static long? GetLong(JsonElement obj, string name)
    {
        if (obj.ValueKind != JsonValueKind.Object || !obj.TryGetProperty(name, out var value))
        {
            return null;
        }
        if (value.ValueKind == JsonValueKind.Number && value.TryGetInt64(out var number))
        {
            return number;
        }
        if (value.ValueKind == JsonValueKind.String
            && long.TryParse(value.GetString(), NumberStyles.Integer, CultureInfo.InvariantCulture, out var parsed))
        {
            return parsed;
        }
        return null;
    }

    private static int? GetInt(JsonElement obj, string name)
    {
        var value = GetLong(obj, name);
        return value is long number ? (int)number : null;
    }

    private static int ArrayLength(JsonElement obj, string name) =>
        obj.ValueKind == JsonValueKind.Object
        && obj.TryGetProperty(name, out var value)
        && value.ValueKind == JsonValueKind.Array
            ? value.GetArrayLength()
            : 0;

    private static string? NullIfEmpty(string? value) =>
        string.IsNullOrWhiteSpace(value) ? null : value;

    // ── 浮层框架 ──

    private void OnOverlaySizeChanged(object sender, SizeChangedEventArgs e)
    {
        if (ActualWidth < 100 || ActualHeight < 100)
        {
            return;
        }
        Panel.Width = Math.Max(0, Math.Min(ActualWidth - 24, Math.Max(760, ActualWidth * 0.72)));
        Panel.Height = Math.Max(0, Math.Min(ActualHeight - 24, Math.Max(520, ActualHeight * 0.90)));
    }

    private void OnOverlayKeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key == VirtualKey.Escape)
        {
            e.Handled = true;
            Close();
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
        StopProgressTimer();
        Unsubscribe();
        Visibility = Visibility.Collapsed;
        Closed?.Invoke();
    }

    private void OnUnloaded(object sender, RoutedEventArgs e)
    {
        StopProgressTimer();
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
