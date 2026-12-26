namespace Sujian.App.Models;

/// <summary>当前打开的章节身份；所有字段来自 Core 的作品树快照。</summary>
public sealed class ChapterRef
{
    public string ProjectId { get; init; } = string.Empty;
    public string ProjectTitle { get; init; } = string.Empty;
    public string VolumeId { get; init; } = string.Empty;
    public string VolumeTitle { get; init; } = string.Empty;
    public string ChapterId { get; init; } = string.Empty;
    public string ChapterTitle { get; init; } = string.Empty;

    public string Id => $"{ProjectId}|{VolumeId}|{ChapterId}";
}
