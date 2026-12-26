using Microsoft.UI.Xaml;
using Sujian.Core;

namespace Sujian.App.Models;

/// <summary>作品网格的一项：真实作品卡或同一网格里的“+”新建卡。</summary>
public sealed class ProjectCoverItem
{
    public string ProjectId { get; init; } = string.Empty;
    public string Title { get; init; } = string.Empty;
    public string VolumeChapterText { get; init; } = string.Empty;
    public string WordCountText { get; init; } = string.Empty;
    public string EditedAtText { get; init; } = string.Empty;
    public bool IsCreate { get; init; }
    public Visibility ProjectVisibility => IsCreate ? Visibility.Collapsed : Visibility.Visible;
    public Visibility CreateVisibility => IsCreate ? Visibility.Visible : Visibility.Collapsed;

    public static ProjectCoverItem FromSummary(ProjectSummaryDto summary) => new()
    {
        ProjectId = summary.Id,
        Title = summary.Title,
        VolumeChapterText = $"{summary.VolumeCount} 卷 {summary.ChapterCount} 章",
        WordCountText = $"{Services.DisplayFormat.Number(summary.TotalWordCount)} 字",
        EditedAtText = Services.DisplayFormat.EditedAt(summary.UpdatedAt),
    };

    public static ProjectCoverItem CreateCard() => new() { IsCreate = true };
}
