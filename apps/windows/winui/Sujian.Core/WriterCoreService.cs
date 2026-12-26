using System.Globalization;
using System.Runtime.InteropServices;
using System.Text.Json;
using System.Text.Json.Serialization;

namespace Sujian.Core;

/// <summary>
/// 共享 Rust Core（writer_core）的 Windows 原生封装。
///
/// 通过 P/Invoke 调用 <c>sujian_core.dll</c> 导出的 <c>writer_core_*</c> C ABI
/// （与 HarmonyOS 共用同一套 JSON ResultEnvelope），不复制任何业务状态。
/// 所有原生调用放到线程池执行；Core 自身负责内部并发控制。
/// </summary>
public sealed class WriterCoreService : IDisposable
{
    private const string LibraryName = "sujian_core";

    internal static readonly JsonSerializerOptions JsonOptions = new()
    {
        PropertyNamingPolicy = JsonNamingPolicy.CamelCase,
        PropertyNameCaseInsensitive = true,
        NumberHandling = JsonNumberHandling.AllowReadingFromString,
    };

    private readonly SemaphoreSlim _openGate = new(1, 1);
    private readonly string _appDataRoot;
    private readonly string _appVersion;
    private volatile bool _opened;

    /// <param name="appDataRoot">
    /// 素笺数据根，默认 <c>%USERPROFILE%\.sujianxiezuo</c>（与 Windows 诊断目录同源），
    /// 作品目录固定为其下的 <c>projects</c>。
    /// </param>
    /// <param name="appVersion">写入诊断日志的应用版本；缺省用 Sujian.Core 程序集版本。</param>
    public WriterCoreService(string? appDataRoot = null, string? appVersion = null)
    {
        _appDataRoot = string.IsNullOrWhiteSpace(appDataRoot)
            ? DefaultAppDataRoot()
            : Path.GetFullPath(appDataRoot);
        _appVersion = string.IsNullOrWhiteSpace(appVersion)
            ? NormalizeVersion(typeof(WriterCoreService).Assembly.GetName().Version?.ToString())
            : appVersion;
    }

    private static string NormalizeVersion(string? version) =>
        string.IsNullOrWhiteSpace(version) ? "1.0.0" : version;

    private static string DefaultAppDataRoot()
    {
        var home = Environment.GetFolderPath(Environment.SpecialFolder.UserProfile);
        if (string.IsNullOrWhiteSpace(home))
        {
            home = Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);
        }
        return Path.Combine(home, ".sujianxiezuo");
    }

    /// <summary>数据根、作品目录、缓存目录与日志目录。</summary>
    public WriterCorePaths Paths
    {
        get
        {
            var localAppData = Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);
            return new WriterCorePaths
            {
                AppDataRoot = _appDataRoot,
                ProjectsRoot = Path.Combine(_appDataRoot, "projects"),
                CacheDir = Path.Combine(localAppData, "writer"),
                LogDir = Path.Combine(_appDataRoot, "diagnostics", "runtime"),
            };
        }
    }

    /// <summary>打开 Core 并返回首屏设置/主题快照。可安全重复调用。</summary>
    public async Task<CoreSnapshot> OpenAsync(CancellationToken cancellationToken = default)
    {
        await _openGate.WaitAsync(cancellationToken).ConfigureAwait(false);
        try
        {
            if (!_opened)
            {
                await Task.Run(InitializeCore, cancellationToken).ConfigureAwait(false);
                _opened = true;
            }
        }
        finally
        {
            _openGate.Release();
        }
        return await Task.Run(BuildSnapshot, cancellationToken).ConfigureAwait(false);
    }

    private void InitializeCore()
    {
        var paths = Paths;
        Directory.CreateDirectory(paths.AppDataRoot);
        Directory.CreateDirectory(paths.ProjectsRoot);

        var rc = Native.writer_core_init_winui(paths.AppDataRoot);
        if (rc != 0)
        {
            var detail = TakeString(Native.writer_core_get_last_error());
            var message = string.IsNullOrWhiteSpace(detail)
                ? $"Core 初始化失败（错误码 {rc}）"
                : detail;
            throw new SujianCoreException(message, $"INIT_{rc}");
        }

        // 诊断后端是进程级设施；失败不阻断作品库打开。
        try
        {
            Directory.CreateDirectory(paths.LogDir);
            var locale = CultureInfo.CurrentUICulture.Name.Replace('-', '_');
            var timezone = TimeZoneInfo.Local.Id;
            Native.writer_core_init_diagnostics_winui(
                paths.LogDir,
                ReadPlatformDeviceId(),
                _appVersion,
                $"winui-{_appVersion}",
                locale,
                timezone);
        }
        catch
        {
            // 诊断初始化失败不应阻断打开作品库。
        }

        try
        {
            TakeString(Native.writer_core_ensure_device_info("windows", "desktop"));
        }
        catch
        {
            // 设备统计信息不是打开服务的必需条件。
        }
    }

    private CoreSnapshot BuildSnapshot()
    {
        LocalSettingsDto? settings = null;
        LocalSettingsRangesDto? ranges = null;
        try
        {
            settings = ParseData<LocalSettingsDto>(Native.writer_core_load_local_settings());
        }
        catch
        {
            // 首屏设置读取失败时返回空值，界面使用默认值。
        }
        try
        {
            ranges = ParseData<LocalSettingsRangesDto>(Native.writer_core_get_local_settings_ranges());
        }
        catch
        {
            // 同上。
        }
        IReadOnlyList<BuiltinThemeDto> themes;
        try
        {
            themes = ParseData<List<BuiltinThemeDto>>(Native.writer_core_list_builtin_themes()) ?? new();
        }
        catch
        {
            themes = Array.Empty<BuiltinThemeDto>();
        }
        return new CoreSnapshot
        {
            Paths = Paths,
            DeviceId = ReadPlatformDeviceId(),
            Settings = settings,
            Ranges = ranges,
            Themes = themes,
        };
    }

    private static string ReadPlatformDeviceId()
    {
        try
        {
            var dir = Path.Combine(
                Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
                "sujian");
            var path = Path.Combine(dir, "device_id");
            return File.Exists(path) ? File.ReadAllText(path).Trim() : string.Empty;
        }
        catch
        {
            return string.Empty;
        }
    }

    // ── 首页 / 作品 ──

    public Task<AppStateSummaryDto> GetAppStateAsync(CancellationToken cancellationToken = default) =>
        RunCoreAsync(() => ParseData<AppStateSummaryDto>(Native.writer_core_get_app_state()), cancellationToken);

    public async Task<IReadOnlyList<ProjectSummaryDto>> ListProjectSummariesAsync(
        CancellationToken cancellationToken = default)
    {
        var state = await GetAppStateAsync(cancellationToken).ConfigureAwait(false);
        return state.Projects;
    }

    public Task<ProjectDto> CreateProjectAsync(string title, CancellationToken cancellationToken = default) =>
        RunCoreAsync(() => ParseData<ProjectDto>(Native.writer_core_create_project(title)), cancellationToken);

    public Task<bool> RenameProjectAsync(
        string projectId, string newTitle, CancellationToken cancellationToken = default) =>
        RunCoreAsync(
            () => ParseData<bool>(Native.writer_core_rename_project(projectId, newTitle)),
            cancellationToken);

    public Task<bool> DeleteProjectAsync(string projectId, CancellationToken cancellationToken = default) =>
        RunCoreAsync(() => ParseData<bool>(Native.writer_core_delete_project(projectId)), cancellationToken);

    public Task<ProjectWorkspaceSnapshotDto> GetProjectWorkspaceSnapshotAsync(
        string projectId, CancellationToken cancellationToken = default) =>
        RunCoreAsync(
            () => ParseData<ProjectWorkspaceSnapshotDto>(Native.writer_core_get_project_tree(projectId)),
            cancellationToken);

    // ── 卷 / 章节 ──

    public Task<VolumeDto> CreateVolumeAsync(
        string projectId, string title, CancellationToken cancellationToken = default) =>
        RunCoreAsync(
            () => ParseData<VolumeDto>(Native.writer_core_create_volume(projectId, title)),
            cancellationToken);

    public Task<bool> RenameVolumeAsync(
        string projectId, string volumeId, string newTitle, CancellationToken cancellationToken = default) =>
        RunCoreAsync(
            () => ParseData<bool>(Native.writer_core_rename_volume(projectId, volumeId, newTitle)),
            cancellationToken);

    public Task<bool> DeleteVolumeAsync(
        string projectId, string volumeId, CancellationToken cancellationToken = default) =>
        RunCoreAsync(
            () => ParseData<bool>(Native.writer_core_delete_volume(projectId, volumeId)),
            cancellationToken);

    public Task<ChapterMetaDto> CreateChapterAsync(
        string projectId, string volumeId, string title, CancellationToken cancellationToken = default) =>
        RunCoreAsync(
            () => ParseData<ChapterMetaDto>(Native.writer_core_create_chapter(projectId, volumeId, title)),
            cancellationToken);

    public Task<bool> RenameChapterAsync(
        string projectId,
        string volumeId,
        string chapterId,
        string newTitle,
        CancellationToken cancellationToken = default) =>
        RunCoreAsync(
            () => ParseData<bool>(
                Native.writer_core_rename_chapter(projectId, volumeId, chapterId, newTitle)),
            cancellationToken);

    public Task<bool> DeleteChapterAsync(
        string projectId, string volumeId, string chapterId, CancellationToken cancellationToken = default) =>
        RunCoreAsync(
            () => ParseData<bool>(Native.writer_core_delete_chapter(projectId, volumeId, chapterId)),
            cancellationToken);

    public Task<ChapterContentDto> OpenChapterAsync(
        string projectId, string volumeId, string chapterId, CancellationToken cancellationToken = default) =>
        RunCoreAsync(
            () => ParseData<ChapterContentDto>(
                Native.writer_core_open_chapter(projectId, volumeId, chapterId)),
            cancellationToken);

    /// <summary>
    /// 版本化保存正文。空正文走 Core 的 clear 路径，避免触发空覆盖保护。
    /// expectedVersion 必须来自最近一次 open / save receipt。
    /// </summary>
    public Task<ChapterSaveReceiptDto> SaveChapterAsync(
        string projectId,
        string volumeId,
        string chapterId,
        string content,
        ChapterVersionDto expectedVersion,
        CancellationToken cancellationToken = default)
    {
        ArgumentNullException.ThrowIfNull(expectedVersion);
        var payload = JsonSerializer.Serialize(
            new
            {
                projectId,
                volumeId,
                chapterId,
                clear = content.Length == 0,
                content,
                generation = expectedVersion.ObjectGeneration,
                revision = checked((long)expectedVersion.Revision),
                sha256 = expectedVersion.ContentSha256,
                baseContent = string.Empty,
                allowEmptyOverwrite = false,
            },
            JsonOptions);
        return RunCoreAsync(
            () => ParseData<ChapterSaveReceiptDto>(
                Native.writer_core_save_chapter_versioned_json(payload)),
            cancellationToken);
    }

    // ── 统计 ──

    /// <param name="preset">last7Days / last30Days / last6Months / custom / lifetime。</param>
    public Task<WritingStatsExplorerDto> GetWritingStatsExplorerAsync(
        string preset,
        string? customStart = null,
        string? customEnd = null,
        CancellationToken cancellationToken = default) =>
        RunCoreAsync(
            () => ParseData<WritingStatsExplorerDto>(
                Native.writer_core_get_writing_stats_explorer(preset, customStart, customEnd)),
            cancellationToken);

    // ── 设置 / 主题 ──

    public Task<LocalSettingsDto> LoadLocalSettingsAsync(CancellationToken cancellationToken = default) =>
        RunCoreAsync(
            () => ParseData<LocalSettingsDto>(Native.writer_core_load_local_settings()),
            cancellationToken);

    public Task<bool> SaveLocalSettingsAsync(
        LocalSettingsDto settings, CancellationToken cancellationToken = default)
    {
        ArgumentNullException.ThrowIfNull(settings);
        var payload = JsonSerializer.Serialize(settings, JsonOptions);
        return RunCoreAsync(
            () => ParseData<bool>(Native.writer_core_save_local_settings(payload)),
            cancellationToken);
    }

    public Task<LocalSettingsRangesDto> GetLocalSettingsRangesAsync(
        CancellationToken cancellationToken = default) =>
        RunCoreAsync(
            () => ParseData<LocalSettingsRangesDto>(Native.writer_core_get_local_settings_ranges()),
            cancellationToken);

    public Task<IReadOnlyList<BuiltinThemeDto>> ListBuiltinThemesAsync(
        CancellationToken cancellationToken = default) =>
        RunCoreAsync<IReadOnlyList<BuiltinThemeDto>>(
            () => ParseData<List<BuiltinThemeDto>>(Native.writer_core_list_builtin_themes()) ?? new(),
            cancellationToken);

    // ── 星图 ──

    public Task<IReadOnlyList<StarMapMetaDto>> ListRootStarmapsAsync(
        CancellationToken cancellationToken = default) =>
        RunCoreAsync<IReadOnlyList<StarMapMetaDto>>(
            () => ParseData<List<StarMapMetaDto>>(Native.writer_core_list_root_starmaps()) ?? new(),
            cancellationToken);

    public Task<StarMapMetaDto> CreateStarmapAsync(
        string title, string description = "", CancellationToken cancellationToken = default) =>
        RunCoreAsync(
            () => ParseData<StarMapMetaDto>(Native.writer_core_create_starmap(title, description)),
            cancellationToken);

    public Task<StarMapGraphDto> GetStarmapGraphAsync(
        string starmapId, CancellationToken cancellationToken = default) =>
        RunCoreAsync(
            () => ParseData<StarMapGraphDto>(Native.writer_core_get_starmap_graph(starmapId)),
            cancellationToken);

    public Task<bool> DeleteStarmapAsync(string starmapId, CancellationToken cancellationToken = default) =>
        RunCoreAsync(
            () => ParseData<bool>(Native.writer_core_delete_starmap(starmapId)),
            cancellationToken);

    public Task<bool> RenameStarmapAsync(
        string starmapId, string newTitle, CancellationToken cancellationToken = default) =>
        RunCoreAsync(
            () => ParseData<bool>(Native.writer_core_rename_starmap(starmapId, newTitle)),
            cancellationToken);

    // ── 搜索 / 网络 ──

    /// <summary>
    /// 全文搜索旧接口：返回 Core 搜索结果数组。C ABI 的 data 段是 JSON 字符串，
    /// 这里解包为真正的 JSON 数组，字段遵循 Core SearchResult 契约。
    /// </summary>
    public Task<JsonElement> GlobalSearchAsync(
        string query,
        string scope = "all",
        uint limit = 30,
        string? cursor = null,
        CancellationToken cancellationToken = default) =>
        RunCoreAsync(
            () => ParseEmbeddedJson(
                Native.writer_core_global_search(query, scope, limit, cursor)),
            cancellationToken);

    /// <summary>
    /// 带来源上下文与翻页游标的完整搜索页（writer_core_global_search_page），
    /// 返回搜索页对象 <c>{ items: [...], nextCursor: "..." }</c>（C ABI 的 data 段为 JSON 字符串，已解包）。
    /// scope 按 Core 契约支持 all / starmaps / titles 以及具体 scope 名；
    /// 未知 scope 与旧接口一样回退为全部范围。
    /// </summary>
    public Task<JsonElement> GlobalSearchPageAsync(
        string query,
        string scope = "all",
        uint limit = 40,
        string? cursor = null,
        string? contextJson = null,
        CancellationToken cancellationToken = default) =>
        RunCoreAsync(
            () => ParseEmbeddedJson(
                Native.writer_core_global_search_page(query, scope, limit, cursor, contextJson)),
            cancellationToken);

    /// <summary>
    /// 把平台网络状态快照同步给 Core。Core 的 C ABI 目前只接收 connected/metered 两态，
    /// proxy 参数保留在接口上供后续扩展，当前不生效。
    /// </summary>
    public Task UpdateNetworkStateAsync(
        bool isConnected,
        bool isMetered,
        string? proxyHost = null,
        ushort? proxyPort = null,
        CancellationToken cancellationToken = default) =>
        Task.Run(
            () =>
            {
                EnsureOpen();
                CheckCode(
                    Native.writer_core_update_network_state(
                        isConnected ? 1 : 0,
                        isMetered ? 1 : 0),
                    "NETWORK_STATE");
            },
            cancellationToken);

    /// <summary>重新探测 Windows 网络并同步给 Core（初始状态在 OpenAsync 时已注入）。</summary>
    public Task RefreshNetworkStateAsync(CancellationToken cancellationToken = default) =>
        Task.Run(
            () =>
            {
                EnsureOpen();
                CheckCode(Native.writer_core_refresh_network_state_winui(), "NETWORK_STATE");
            },
            cancellationToken);

    // ── 章节笔记 / 诊断 ──

    /// <summary>更新章节备注；空字符串表示清除备注。备注不改变正文版本。</summary>
    public Task<bool> UpdateChapterNoteAsync(
        string projectId,
        string volumeId,
        string chapterId,
        string note,
        CancellationToken cancellationToken = default) =>
        RunCoreAsync(
            () => ParseData<bool>(
                Native.writer_core_update_chapter_note(projectId, volumeId, chapterId, note)),
            cancellationToken);

    /// <summary>把设置页的诊断开关同步给 Core 诊断运行时（日志始终开启，只切 enabled/verbose）。</summary>
    public Task SetDiagnosticsConfigAsync(
        bool enabled,
        bool verbose,
        CancellationToken cancellationToken = default) =>
        Task.Run(
            () =>
            {
                cancellationToken.ThrowIfCancellationRequested();
                EnsureOpen();
                CheckCode(
                    Native.writer_core_set_diagnostics_config_winui(
                        enabled ? 1 : 0,
                        verbose ? 1 : 0),
                    "DIAGNOSTICS_CONFIG");
            },
            cancellationToken);

    // ── 同步 ──

    public Task<SyncConfigDto?> LoadSyncConfigAsync(CancellationToken cancellationToken = default) =>
        RunCoreAsync(
            () => ParseData<SyncConfigDto?>(Native.writer_core_load_sync_config()),
            cancellationToken);

    /// <summary>保存同步配置与凭据：credentialUpdate 为 null 保留已存凭据，空串清除。</summary>
    public Task<bool> SaveSyncConfigAsync(
        SyncConfigDto config,
        string? credentialUpdate = null,
        CancellationToken cancellationToken = default) =>
        RunCoreAsync(
            () =>
            {
                var payload = JsonSerializer.Serialize(
                    new { config, credentialUpdate },
                    JsonOptions);
                return ParseData<bool>(Native.writer_core_save_sync_config(payload));
            },
            cancellationToken);

    /// <summary>是否已保存同步凭据；不把明文凭据读进界面。</summary>
    public Task<bool> HasSyncSecretAsync(CancellationToken cancellationToken = default) =>
        RunCoreAsync(
            () =>
            {
                var data = ParseEnvelopeData(Native.writer_core_load_sync_secrets());
                if (data is null || data.Value.ValueKind != JsonValueKind.Object)
                {
                    return false;
                }
                if (!data.Value.TryGetProperty("providerSecrets", out var secrets)
                    || secrets.ValueKind != JsonValueKind.Object)
                {
                    return false;
                }
                foreach (var key in new[] { "secret", "token" })
                {
                    if (secrets.TryGetProperty(key, out var value)
                        && value.ValueKind == JsonValueKind.String
                        && !string.IsNullOrEmpty(value.GetString()))
                    {
                        return true;
                    }
                }
                return false;
            },
            cancellationToken);

    public Task<JsonElement> FullSyncDryRunAsync(CancellationToken cancellationToken = default) =>
        RunCoreAsync(
            () => ParseEnvelopeData(Native.writer_core_full_sync_dry_run()) ?? default,
            cancellationToken);

    public Task<JsonElement> FullSyncDiagnosticsAsync(CancellationToken cancellationToken = default) =>
        RunCoreAsync(
            () => ParseEnvelopeData(Native.writer_core_full_sync_diagnostics()) ?? default,
            cancellationToken);

    /// <summary>执行全量同步（Core 统一 pipeline）；trigger 只进诊断，forceSync 跳过周期防抖。</summary>
    public Task<FullSyncResultDto> PerformFullSyncAsync(
        string trigger = "manual",
        bool forceSync = true,
        CancellationToken cancellationToken = default) =>
        RunCoreAsync(
            () => ParseData<FullSyncResultDto>(
                Native.writer_core_perform_full_sync_with_options(trigger, forceSync)),
            cancellationToken);

    public Task<SyncPhaseProgressDto> SyncPhaseProgressAsync(CancellationToken cancellationToken = default) =>
        RunCoreAsync(
            () => ParseData<SyncPhaseProgressDto>(Native.writer_core_sync_phase_progress()),
            cancellationToken);

    public Task<bool> SyncHasPendingMutationsAsync(CancellationToken cancellationToken = default) =>
        RunCoreAsync(
            () => ParseData<bool>(Native.writer_core_sync_has_pending_mutations()),
            cancellationToken);

    public Task<JsonElement?> LoadFullSyncStateAsync(CancellationToken cancellationToken = default) =>
        RunCoreAsync(
            () => ParseEnvelopeData(Native.writer_core_load_full_sync_state()),
            cancellationToken);

    public Task<JsonElement?> LoadLatestFullSyncReportAsync(CancellationToken cancellationToken = default) =>
        RunCoreAsync(
            () => ParseEnvelopeData(Native.writer_core_load_latest_full_sync_report()),
            cancellationToken);

    public Task<JsonElement> ListAllSyncConflictsAsync(CancellationToken cancellationToken = default) =>
        RunCoreAsync(
            () => ParseEnvelopeData(Native.writer_core_list_all_sync_conflicts()) ?? default,
            cancellationToken);

    public Task<JsonElement?> LoadSyncConflictPreviewAsync(
        string targetKind,
        string? projectId,
        string path,
        CancellationToken cancellationToken = default) =>
        RunCoreAsync(
            () => ParseEnvelopeData(
                Native.writer_core_load_sync_conflict_preview(targetKind, projectId, path)),
            cancellationToken);

    /// <summary>按用户决定解决一条冲突；decision 取 keep_local / take_remote / mark_merged。</summary>
    public Task<bool> ResolveSyncConflictAsync(
        string targetKind,
        string? projectId,
        string path,
        string decision,
        CancellationToken cancellationToken = default) =>
        RunCoreAsync(
            () => ParseData<bool>(
                Native.writer_core_resolve_sync_conflict(targetKind, projectId, path, decision)),
            cancellationToken);

    // ── 内部 ──

    private Task<T> RunCoreAsync<T>(Func<T> body, CancellationToken cancellationToken) =>
        Task.Run(
            () =>
            {
                cancellationToken.ThrowIfCancellationRequested();
                EnsureOpen();
                return body();
            },
            cancellationToken);

    private void EnsureOpen()
    {
        if (!_opened)
        {
            throw new SujianCoreException("Core 服务尚未初始化，请先调用 OpenAsync", "NOT_READY");
        }
    }

    private static void CheckCode(int code, string errorCode)
    {
        if (code != 0)
        {
            throw new SujianCoreException($"Core 调用失败（错误码 {code}）", errorCode);
        }
    }

    private static string TakeString(IntPtr ptr)
    {
        try
        {
            return ptr == IntPtr.Zero ? string.Empty : Marshal.PtrToStringUTF8(ptr) ?? string.Empty;
        }
        finally
        {
            if (ptr != IntPtr.Zero)
            {
                Native.writer_core_free_string(ptr);
            }
        }
    }

    private static T ParseData<T>(IntPtr ptr)
    {
        var json = TakeString(ptr);
        using var document = JsonDocument.Parse(json);
        var root = document.RootElement;
        if (root.ValueKind == JsonValueKind.Object
            && root.TryGetProperty("success", out var success)
            && success.ValueKind == JsonValueKind.True)
        {
            if (!root.TryGetProperty("data", out var data) || data.ValueKind == JsonValueKind.Null)
            {
                return default!;
            }
            return data.Deserialize<T>(JsonOptions)!;
        }
        var errorCode = root.TryGetProperty("errorCode", out var code) ? code.GetString() : null;
        var message = root.TryGetProperty("userMessage", out var userMessage)
            ? userMessage.GetString()
            : null;
        throw new SujianCoreException(message ?? "Core 调用失败", errorCode);
    }

    /// <summary>
    /// 搜索类 C ABI 把 app-service 返回的 JSON 字符串直接放进 ResultEnvelope 的 data 段
    /// （即 data 自身是一个 JSON 字符串）。这里再解析一次，返回真正的 JSON 数组/对象；
    /// 非字符串 data 原样返回，便于接口演进而保持兼容。
    /// </summary>
    private static JsonElement ParseEmbeddedJson(IntPtr ptr)
    {
        var json = TakeString(ptr);
        using var document = JsonDocument.Parse(json);
        var root = document.RootElement;
        if (root.ValueKind == JsonValueKind.Object
            && root.TryGetProperty("success", out var success)
            && success.ValueKind == JsonValueKind.True)
        {
            if (!root.TryGetProperty("data", out var data) || data.ValueKind == JsonValueKind.Null)
            {
                return default;
            }

            if (data.ValueKind == JsonValueKind.String)
            {
                var inner = data.GetString();
                if (string.IsNullOrWhiteSpace(inner))
                {
                    return default;
                }
                using var innerDocument = JsonDocument.Parse(inner);
                return innerDocument.RootElement.Clone();
            }

            return data.Clone();
        }

        var errorCode = root.TryGetProperty("errorCode", out var code) ? code.GetString() : null;
        var message = root.TryGetProperty("userMessage", out var userMessage)
            ? userMessage.GetString()
            : null;
        throw new SujianCoreException(message ?? "Core 调用失败", errorCode);
    }

    /// <summary>
    /// 读取 ResultEnvelope 的 data 段为 JSON（null 表示 Core 返回了 null data）。
    /// 用于同步状态、报告、冲突等结构随 Core 演化较快的只读查询。
    /// </summary>
    private static JsonElement? ParseEnvelopeData(IntPtr ptr)
    {
        var json = TakeString(ptr);
        using var document = JsonDocument.Parse(json);
        var root = document.RootElement;
        if (root.ValueKind == JsonValueKind.Object
            && root.TryGetProperty("success", out var success)
            && success.ValueKind == JsonValueKind.True)
        {
            if (!root.TryGetProperty("data", out var data) || data.ValueKind == JsonValueKind.Null)
            {
                return null;
            }
            return data.Clone();
        }
        var errorCode = root.TryGetProperty("errorCode", out var code) ? code.GetString() : null;
        var message = root.TryGetProperty("userMessage", out var userMessage)
            ? userMessage.GetString()
            : null;
        throw new SujianCoreException(message ?? "Core 调用失败", errorCode);
    }

    public void Dispose() => _openGate.Dispose();

    private static class Native
    {
        private const string Lib = LibraryName;

        [DllImport(Lib, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern int writer_core_init_winui(
            [MarshalAs(UnmanagedType.LPUTF8Str)] string appDataRoot);

        [DllImport(Lib, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern int writer_core_init_diagnostics_winui(
            [MarshalAs(UnmanagedType.LPUTF8Str)] string logDir,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string? deviceId,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string appVersion,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string buildKey,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string locale,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string timezone);

        [DllImport(Lib, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern int writer_core_refresh_network_state_winui();

        [DllImport(Lib, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern int writer_core_update_network_state(int isConnected, int isMetered);

        [DllImport(Lib, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern IntPtr writer_core_get_last_error();

        [DllImport(Lib, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern void writer_core_free_string(IntPtr ptr);

        [DllImport(Lib, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern IntPtr writer_core_ensure_device_info(
            [MarshalAs(UnmanagedType.LPUTF8Str)] string platform,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string deviceClass);

        [DllImport(Lib, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern IntPtr writer_core_get_app_state();

        [DllImport(Lib, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern IntPtr writer_core_create_project(
            [MarshalAs(UnmanagedType.LPUTF8Str)] string name);

        [DllImport(Lib, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern IntPtr writer_core_rename_project(
            [MarshalAs(UnmanagedType.LPUTF8Str)] string projectId,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string newName);

        [DllImport(Lib, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern IntPtr writer_core_delete_project(
            [MarshalAs(UnmanagedType.LPUTF8Str)] string projectId);

        [DllImport(Lib, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern IntPtr writer_core_get_project_tree(
            [MarshalAs(UnmanagedType.LPUTF8Str)] string projectId);

        [DllImport(Lib, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern IntPtr writer_core_create_volume(
            [MarshalAs(UnmanagedType.LPUTF8Str)] string projectId,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string name);

        [DllImport(Lib, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern IntPtr writer_core_rename_volume(
            [MarshalAs(UnmanagedType.LPUTF8Str)] string projectId,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string volumeId,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string newName);

        [DllImport(Lib, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern IntPtr writer_core_delete_volume(
            [MarshalAs(UnmanagedType.LPUTF8Str)] string projectId,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string volumeId);

        [DllImport(Lib, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern IntPtr writer_core_create_chapter(
            [MarshalAs(UnmanagedType.LPUTF8Str)] string projectId,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string volumeId,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string name);

        [DllImport(Lib, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern IntPtr writer_core_rename_chapter(
            [MarshalAs(UnmanagedType.LPUTF8Str)] string projectId,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string volumeId,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string chapterId,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string newName);

        [DllImport(Lib, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern IntPtr writer_core_delete_chapter(
            [MarshalAs(UnmanagedType.LPUTF8Str)] string projectId,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string volumeId,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string chapterId);

        [DllImport(Lib, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern IntPtr writer_core_open_chapter(
            [MarshalAs(UnmanagedType.LPUTF8Str)] string projectId,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string volumeId,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string chapterId);

        [DllImport(Lib, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern IntPtr writer_core_save_chapter_versioned_json(
            [MarshalAs(UnmanagedType.LPUTF8Str)] string payload);

        [DllImport(Lib, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern IntPtr writer_core_get_writing_stats_explorer(
            [MarshalAs(UnmanagedType.LPUTF8Str)] string preset,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string? customStart,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string? customEnd);

        [DllImport(Lib, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern IntPtr writer_core_load_local_settings();

        [DllImport(Lib, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern IntPtr writer_core_save_local_settings(
            [MarshalAs(UnmanagedType.LPUTF8Str)] string settingsJson);

        [DllImport(Lib, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern IntPtr writer_core_get_local_settings_ranges();

        [DllImport(Lib, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern IntPtr writer_core_list_builtin_themes();

        [DllImport(Lib, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern IntPtr writer_core_list_root_starmaps();

        [DllImport(Lib, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern IntPtr writer_core_create_starmap(
            [MarshalAs(UnmanagedType.LPUTF8Str)] string title,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string description);

        [DllImport(Lib, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern IntPtr writer_core_get_starmap_graph(
            [MarshalAs(UnmanagedType.LPUTF8Str)] string starmapId);

        [DllImport(Lib, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern IntPtr writer_core_delete_starmap(
            [MarshalAs(UnmanagedType.LPUTF8Str)] string starmapId);

        [DllImport(Lib, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern IntPtr writer_core_rename_starmap(
            [MarshalAs(UnmanagedType.LPUTF8Str)] string starmapId,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string newTitle);

        [DllImport(Lib, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern IntPtr writer_core_global_search(
            [MarshalAs(UnmanagedType.LPUTF8Str)] string query,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string scope,
            uint limit,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string? cursor);

        [DllImport(Lib, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern IntPtr writer_core_global_search_page(
            [MarshalAs(UnmanagedType.LPUTF8Str)] string query,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string scope,
            uint limit,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string? cursor,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string? contextJson);

        [DllImport(Lib, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern IntPtr writer_core_update_chapter_note(
            [MarshalAs(UnmanagedType.LPUTF8Str)] string projectId,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string volumeId,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string chapterId,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string note);

        [DllImport(Lib, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern int writer_core_set_diagnostics_config_winui(int enabled, int verbose);

        [DllImport(Lib, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern IntPtr writer_core_load_sync_config();

        [DllImport(Lib, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern IntPtr writer_core_save_sync_config(
            [MarshalAs(UnmanagedType.LPUTF8Str)] string configJson);

        [DllImport(Lib, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern IntPtr writer_core_load_sync_secrets();

        [DllImport(Lib, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern IntPtr writer_core_full_sync_dry_run();

        [DllImport(Lib, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern IntPtr writer_core_full_sync_diagnostics();

        [DllImport(Lib, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern IntPtr writer_core_perform_full_sync_with_options(
            [MarshalAs(UnmanagedType.LPUTF8Str)] string trigger,
            [MarshalAs(UnmanagedType.U1)] bool forceSync);

        [DllImport(Lib, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern IntPtr writer_core_sync_phase_progress();

        [DllImport(Lib, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern IntPtr writer_core_sync_has_pending_mutations();

        [DllImport(Lib, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern IntPtr writer_core_load_full_sync_state();

        [DllImport(Lib, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern IntPtr writer_core_load_latest_full_sync_report();

        [DllImport(Lib, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern IntPtr writer_core_list_all_sync_conflicts();

        [DllImport(Lib, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern IntPtr writer_core_load_sync_conflict_preview(
            [MarshalAs(UnmanagedType.LPUTF8Str)] string targetKind,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string? projectId,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string path);

        [DllImport(Lib, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        internal static extern IntPtr writer_core_resolve_sync_conflict(
            [MarshalAs(UnmanagedType.LPUTF8Str)] string targetKind,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string? projectId,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string path,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string decision);
    }
}
