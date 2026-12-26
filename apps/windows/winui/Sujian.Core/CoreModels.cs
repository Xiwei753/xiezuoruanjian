using System.Text.Json;
using System.Text.Json.Serialization;

namespace Sujian.Core;

/// <summary>Core 调用失败或返回错误信封时抛出。</summary>
public sealed class SujianCoreException : Exception
{
    public string? ErrorCode { get; }

    public SujianCoreException(string message, string? errorCode = null) : base(message)
    {
        ErrorCode = errorCode;
    }
}

/// <summary>素笺在 Windows 上的目录布局（与 writer-platform-windows 约定对齐）。</summary>
public sealed class WriterCorePaths
{
    public string AppDataRoot { get; init; } = string.Empty;
    public string ProjectsRoot { get; init; } = string.Empty;
    public string CacheDir { get; init; } = string.Empty;
    public string LogDir { get; init; } = string.Empty;
}

/// <summary>OpenAsync 一次返回的首屏快照。</summary>
public sealed class CoreSnapshot
{
    public WriterCorePaths Paths { get; init; } = new();
    public string DeviceId { get; init; } = string.Empty;
    public LocalSettingsDto? Settings { get; init; }
    public LocalSettingsRangesDto? Ranges { get; init; }
    public IReadOnlyList<BuiltinThemeDto> Themes { get; init; } = Array.Empty<BuiltinThemeDto>();
}

public sealed class ProjectSummaryDto
{
    public string Id { get; set; } = string.Empty;
    public string Title { get; set; } = string.Empty;
    public string CreatedAt { get; set; } = string.Empty;
    public string UpdatedAt { get; set; } = string.Empty;
    public uint TotalWordCount { get; set; }
    public uint VolumeCount { get; set; }
    public uint ChapterCount { get; set; }
}

public sealed class ProjectDto
{
    public string Id { get; set; } = string.Empty;
    public string Title { get; set; } = string.Empty;
    public string CreatedAt { get; set; } = string.Empty;
    public string UpdatedAt { get; set; } = string.Empty;
}

public sealed class ProjectStatsDto
{
    public uint TotalWordCount { get; set; }
    public uint VolumeCount { get; set; }
    public uint ChapterCount { get; set; }
}

public sealed class VolumeDto
{
    public string Id { get; set; } = string.Empty;
    public string Title { get; set; } = string.Empty;
    public string CreatedAt { get; set; } = string.Empty;
    public string UpdatedAt { get; set; } = string.Empty;
    public int Order { get; set; }
}

public sealed class ChapterMetaDto
{
    public string Id { get; set; } = string.Empty;
    public string Title { get; set; } = string.Empty;
    public string CreatedAt { get; set; } = string.Empty;
    public string UpdatedAt { get; set; } = string.Empty;
    public int Order { get; set; }
    public uint WordCount { get; set; }
    public string Hash { get; set; } = string.Empty;
    public string? Note { get; set; }
}

public sealed class VolumeWithChaptersDto
{
    public VolumeDto Volume { get; set; } = new();
    public List<ChapterMetaDto> Chapters { get; set; } = new();
}

public sealed class ProjectWorkspaceSnapshotDto
{
    public ProjectDto Project { get; set; } = new();
    public ProjectStatsDto Stats { get; set; } = new();
    public List<VolumeWithChaptersDto> Volumes { get; set; } = new();
}

public sealed class ChapterVersionDto
{
    public string ObjectGeneration { get; set; } = string.Empty;
    public ulong Revision { get; set; }
    public string ContentSha256 { get; set; } = string.Empty;
}

public sealed class ChapterContentDto
{
    public ChapterMetaDto Meta { get; set; } = new();
    public string Content { get; set; } = string.Empty;
    public ChapterVersionDto Version { get; set; } = new();
}

public sealed class ChapterSaveReceiptDto
{
    public string ChapterRelativePath { get; set; } = string.Empty;
    public uint ContentLen { get; set; }
    public string ContentHash { get; set; } = string.Empty;
    public string MetaHash { get; set; } = string.Empty;
    public string UpdatedAt { get; set; } = string.Empty;
    public uint WordCount { get; set; }
    public ChapterVersionDto Version { get; set; } = new();
    public string TransactionId { get; set; } = string.Empty;
    public List<string> PendingProjections { get; set; } = new();
    public ulong CommitSequence { get; set; }
}

public sealed class RecentEditDto
{
    public string ProjectId { get; set; } = string.Empty;
    public string VolumeId { get; set; } = string.Empty;
    public string ChapterId { get; set; } = string.Empty;
    public string Timestamp { get; set; } = string.Empty;
}

/// <summary>writer_core_get_app_state 的 data：首页作品卡 + 最近一次编辑（nullable）。</summary>
public sealed class AppStateSummaryDto
{
    public List<ProjectSummaryDto> Projects { get; set; } = new();
    public RecentEditDto? RecentEdit { get; set; }
}

// ── 写作统计 Explorer（统计页生涯条 / 四卡 / 原位展开 / 热力图） ──

public sealed class DateRangeDto
{
    public string StartDate { get; set; } = string.Empty;
    public string EndDate { get; set; } = string.Empty;
}

public sealed class WritingStatsRecordDto
{
    public string? Date { get; set; }
    public string? EndDate { get; set; }
    public ulong? Value { get; set; }
}

public sealed class WritingStatsRecordsDto
{
    public WritingStatsRecordDto BestDay { get; set; } = new();
    public WritingStatsRecordDto FastestHour { get; set; } = new();
    public WritingStatsRecordDto LongestSession { get; set; } = new();
    public WritingStatsRecordDto LongestStreak { get; set; } = new();
}

public sealed class WritingStatsTrendPointDto
{
    public string Date { get; set; } = string.Empty;
    public ulong HumanTypedChars { get; set; }
}

public sealed class WritingStatsTrendDto
{
    public string Granularity { get; set; } = string.Empty;
    public List<WritingStatsTrendPointDto> Points { get; set; } = new();
}

public sealed class WritingStatsHeatmapDayDto
{
    public string Date { get; set; } = string.Empty;
    public ulong HumanTypedChars { get; set; }
    public byte Intensity { get; set; }
    public string Status { get; set; } = string.Empty;
}

public sealed class WritingStatsLifetimeDto
{
    public ulong TotalHumanTypedChars { get; set; }
    public ulong VerifiedTypedChars { get; set; }
    public string? FirstWritingDate { get; set; }
    public string? LastWritingDate { get; set; }
    public ulong ElapsedCalendarDays { get; set; }
    public ulong WritingDays { get; set; }
    public double? AverageCharsPerDay { get; set; }
    public ulong TimedHumanTypedChars { get; set; }
    public ulong MeasuredWritingSeconds { get; set; }
    public double? AverageCharsPerHour { get; set; }
    public bool HasMeasuredTiming { get; set; }
}

public sealed class WritingStatsPeriodCardDto
{
    public string Preset { get; set; } = string.Empty;
    public bool HasSelection { get; set; }
    public DateRangeDto? Range { get; set; }
    public ulong TotalHumanTypedChars { get; set; }
    public ulong VerifiedTypedChars { get; set; }
    public ulong TotalActiveSeconds { get; set; }
    public ulong WritingDays { get; set; }
    public double? AverageCharsPerDay { get; set; }
    public ulong TimedHumanTypedChars { get; set; }
    public ulong MeasuredWritingSeconds { get; set; }
    public double? AverageCharsPerHour { get; set; }
    public bool HasMeasuredTiming { get; set; }
}

public sealed class WritingStatsSelectedPeriodDto
{
    public string Preset { get; set; } = string.Empty;
    public DateRangeDto Range { get; set; } = new();
    public ulong TotalHumanTypedChars { get; set; }
    public ulong VerifiedTypedChars { get; set; }
    public ulong TotalActiveSeconds { get; set; }
    public ulong WritingDays { get; set; }
    public double? AverageCharsPerDay { get; set; }
    public ulong TimedHumanTypedChars { get; set; }
    public ulong MeasuredWritingSeconds { get; set; }
    public double? AverageCharsPerHour { get; set; }
    public bool HasMeasuredTiming { get; set; }
    public List<WritingStatsHeatmapDayDto> HeatmapDays { get; set; } = new();
    public WritingStatsRecordsDto Records { get; set; } = new();
    public WritingStatsTrendDto Trend { get; set; } = new();
}

/// <summary>
/// writer_core_get_writing_stats_explorer 的 data。
/// Contributions / StarMap 结构较大且不是统计页主骨架必需，先保留原始 JSON，
/// 需要时由 UI 侧按 Core 契约读取。
/// </summary>
public sealed class WritingStatsExplorerDto
{
    public string HistoryScope { get; set; } = string.Empty;
    public WritingStatsLifetimeDto Lifetime { get; set; } = new();
    public List<WritingStatsPeriodCardDto> PeriodCards { get; set; } = new();
    public WritingStatsSelectedPeriodDto Selected { get; set; } = new();
    public JsonElement? Contributions { get; set; }
    public JsonElement? StarMap { get; set; }
}

// ── 设置 / 主题 ──

public sealed class LocalSettingsDto
{
    public string? ThemeMode { get; set; }
    public string AppearanceMode { get; set; } = string.Empty;
    public string ColorSource { get; set; } = string.Empty;
    public bool DynamicColorEnabled { get; set; }
    public string SelectedBuiltinThemeId { get; set; } = string.Empty;
    public string SelectedPaletteId { get; set; } = string.Empty;
    public string? Locale { get; set; }
    public bool AutoSaveEnabled { get; set; }
    public float EditorFontSize { get; set; }
    public float EditorLineSpacingMultiplier { get; set; }
    public ulong AutoSaveDelayMs { get; set; }
    public bool AutoIndentEnabled { get; set; }
    public float AutoIndentWidth { get; set; }
    public bool EditorTypingAnimationEnabled { get; set; }
    public bool EditorSmoothCursorEnabled { get; set; }
    public ulong EditorTypingAnimationDurationMs { get; set; }
    public ulong EditorSmoothCursorDurationMs { get; set; }
    public bool AiEnabled { get; set; }
    public string? StatsDeviceId { get; set; }
    public bool EditorCoordinatedTextCursorAnimationEnabled { get; set; }
    public bool DiagnosticsEnabled { get; set; }
    public bool DiagnosticsVerbose { get; set; }
}

public sealed class SettingsRangeDto
{
    public double Min { get; set; }
    public double Max { get; set; }
    public double Step { get; set; }
}

public sealed class LocalSettingsRangesDto
{
    public SettingsRangeDto FontSize { get; set; } = new();
    public SettingsRangeDto LineSpacing { get; set; } = new();
    public SettingsRangeDto AutoIndentWidth { get; set; } = new();
    public SettingsRangeDto AnimationDurationMs { get; set; } = new();
    public SettingsRangeDto AutoSaveDelayMs { get; set; } = new();
}

/// <summary>
/// 内置主题。Core 的 BuiltinThemeDto / ThemeColorSchemeDto 字段是 snake_case，
/// 这里用 JsonPropertyName 显式映射。
/// </summary>
public sealed class BuiltinThemeDto
{
    [JsonPropertyName("theme_id")]
    public string ThemeId { get; set; } = string.Empty;

    [JsonPropertyName("name")]
    public string Name { get; set; } = string.Empty;

    [JsonPropertyName("light_scheme")]
    public ThemeColorSchemeDto LightScheme { get; set; } = new();

    [JsonPropertyName("dark_scheme")]
    public ThemeColorSchemeDto DarkScheme { get; set; } = new();
}

public sealed class ThemeColorSchemeDto
{
    [JsonPropertyName("primary")] public string Primary { get; set; } = string.Empty;
    [JsonPropertyName("on_primary")] public string OnPrimary { get; set; } = string.Empty;
    [JsonPropertyName("primary_container")] public string PrimaryContainer { get; set; } = string.Empty;
    [JsonPropertyName("on_primary_container")] public string OnPrimaryContainer { get; set; } = string.Empty;
    [JsonPropertyName("inverse_primary")] public string InversePrimary { get; set; } = string.Empty;
    [JsonPropertyName("secondary")] public string Secondary { get; set; } = string.Empty;
    [JsonPropertyName("on_secondary")] public string OnSecondary { get; set; } = string.Empty;
    [JsonPropertyName("secondary_container")] public string SecondaryContainer { get; set; } = string.Empty;
    [JsonPropertyName("on_secondary_container")] public string OnSecondaryContainer { get; set; } = string.Empty;
    [JsonPropertyName("tertiary")] public string Tertiary { get; set; } = string.Empty;
    [JsonPropertyName("on_tertiary")] public string OnTertiary { get; set; } = string.Empty;
    [JsonPropertyName("tertiary_container")] public string TertiaryContainer { get; set; } = string.Empty;
    [JsonPropertyName("on_tertiary_container")] public string OnTertiaryContainer { get; set; } = string.Empty;
    [JsonPropertyName("background")] public string Background { get; set; } = string.Empty;
    [JsonPropertyName("on_background")] public string OnBackground { get; set; } = string.Empty;
    [JsonPropertyName("surface")] public string Surface { get; set; } = string.Empty;
    [JsonPropertyName("on_surface")] public string OnSurface { get; set; } = string.Empty;
    [JsonPropertyName("surface_variant")] public string SurfaceVariant { get; set; } = string.Empty;
    [JsonPropertyName("on_surface_variant")] public string OnSurfaceVariant { get; set; } = string.Empty;
    [JsonPropertyName("surface_tint")] public string SurfaceTint { get; set; } = string.Empty;
    [JsonPropertyName("surface_dim")] public string SurfaceDim { get; set; } = string.Empty;
    [JsonPropertyName("surface_bright")] public string SurfaceBright { get; set; } = string.Empty;
    [JsonPropertyName("surface_container_lowest")] public string SurfaceContainerLowest { get; set; } = string.Empty;
    [JsonPropertyName("surface_container_low")] public string SurfaceContainerLow { get; set; } = string.Empty;
    [JsonPropertyName("surface_container")] public string SurfaceContainer { get; set; } = string.Empty;
    [JsonPropertyName("surface_container_high")] public string SurfaceContainerHigh { get; set; } = string.Empty;
    [JsonPropertyName("surface_container_highest")] public string SurfaceContainerHighest { get; set; } = string.Empty;
    [JsonPropertyName("inverse_surface")] public string InverseSurface { get; set; } = string.Empty;
    [JsonPropertyName("inverse_on_surface")] public string InverseOnSurface { get; set; } = string.Empty;
    [JsonPropertyName("error")] public string Error { get; set; } = string.Empty;
    [JsonPropertyName("on_error")] public string OnError { get; set; } = string.Empty;
    [JsonPropertyName("error_container")] public string ErrorContainer { get; set; } = string.Empty;
    [JsonPropertyName("on_error_container")] public string OnErrorContainer { get; set; } = string.Empty;
    [JsonPropertyName("outline")] public string Outline { get; set; } = string.Empty;
    [JsonPropertyName("outline_variant")] public string OutlineVariant { get; set; } = string.Empty;
    [JsonPropertyName("scrim")] public string Scrim { get; set; } = string.Empty;
    [JsonPropertyName("primary_fixed")] public string PrimaryFixed { get; set; } = string.Empty;
    [JsonPropertyName("primary_fixed_dim")] public string PrimaryFixedDim { get; set; } = string.Empty;
    [JsonPropertyName("on_primary_fixed")] public string OnPrimaryFixed { get; set; } = string.Empty;
    [JsonPropertyName("on_primary_fixed_variant")] public string OnPrimaryFixedVariant { get; set; } = string.Empty;
    [JsonPropertyName("secondary_fixed")] public string SecondaryFixed { get; set; } = string.Empty;
    [JsonPropertyName("secondary_fixed_dim")] public string SecondaryFixedDim { get; set; } = string.Empty;
    [JsonPropertyName("on_secondary_fixed")] public string OnSecondaryFixed { get; set; } = string.Empty;
    [JsonPropertyName("on_secondary_fixed_variant")] public string OnSecondaryFixedVariant { get; set; } = string.Empty;
    [JsonPropertyName("tertiary_fixed")] public string TertiaryFixed { get; set; } = string.Empty;
    [JsonPropertyName("tertiary_fixed_dim")] public string TertiaryFixedDim { get; set; } = string.Empty;
    [JsonPropertyName("on_tertiary_fixed")] public string OnTertiaryFixed { get; set; } = string.Empty;
    [JsonPropertyName("on_tertiary_fixed_variant")] public string OnTertiaryFixedVariant { get; set; } = string.Empty;
}

// ── 星图 ──

public sealed class StarMapMetaDto
{
    public string StarmapId { get; set; } = string.Empty;
    public string Title { get; set; } = string.Empty;
    public string Description { get; set; } = string.Empty;
    public string? ProjectId { get; set; }
    public string AccentColor { get; set; } = string.Empty;
    public ulong CreatedAt { get; set; }
    public ulong UpdatedAt { get; set; }
}

/// <summary>
/// 星图图数据。nodes / edges / embeds / links / assetBindings 结构随 Core 演化，
/// 先保留原始 JSON（camelCase 字段），由星图界面按 Core 契约读取字段。
/// </summary>
public sealed class StarMapGraphDto
{
    public uint SchemaVersion { get; set; }
    public string StarmapId { get; set; } = string.Empty;
    public JsonElement Nodes { get; set; }
    public JsonElement Edges { get; set; }
    public JsonElement Embeds { get; set; }
    public JsonElement Links { get; set; }
    public JsonElement AssetBindings { get; set; }
    public ulong PackageRevision { get; set; }
}

// ── 同步 ──

/// <summary>
/// 同步 provider 配置（Core <c>ProviderConfigDto</c> 的 camelCase 线格式）。
/// <c>Type</c> 取 <c>git_https</c> 或 <c>github</c>。
/// </summary>
public sealed class SyncProviderConfigDto
{
    public string Type { get; set; } = "git_https";
    public string RemoteUrl { get; set; } = string.Empty;
    public string Branch { get; set; } = "main";
    public string Username { get; set; } = string.Empty;
    public string? Transport { get; set; }
}

public sealed class SyncConfigDto
{
    public bool Enabled { get; set; }
    public string ActiveProvider { get; set; } = "git_https";
    public SyncProviderConfigDto? ProviderConfig { get; set; }
    public bool AutoSync { get; set; }
    public uint SyncIntervalSeconds { get; set; } = 300;
    public bool HasNetworkPermission { get; set; } = true;
    public bool HasNetworkStatePermission { get; set; } = true;
}

public sealed class FullSyncResultDto
{
    public string OverallStatus { get; set; } = string.Empty;
    public uint TotalUploaded { get; set; }
    public uint TotalDownloaded { get; set; }
    public uint TotalLocalDeletes { get; set; }
    public uint TotalRemoteDeletes { get; set; }
    public uint TotalOverwritten { get; set; }
    public uint TotalIgnored { get; set; }
    public uint TotalConflicts { get; set; }
    public bool LocalContentChanged { get; set; }
    public string? Error { get; set; }
    public string? ErrorCategory { get; set; }
    public string? MessageKey { get; set; }
    public string? FailureStage { get; set; }
}

/// <summary>Core <c>SyncPhaseProgressDto</c> 是 snake_case 线格式，显式标注字段名。</summary>
public sealed class SyncPhaseProgressDto
{
    [JsonPropertyName("phase")] public string? Phase { get; set; }
    [JsonPropertyName("finished_targets")] public uint FinishedTargets { get; set; }
    [JsonPropertyName("total_targets")] public uint TotalTargets { get; set; }
}
