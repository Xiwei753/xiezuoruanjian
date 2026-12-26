using Microsoft.UI.Xaml;
using Sujian.Core;

namespace Sujian.App.Models;

/// <summary>星图网格的一项：真实星图卡或同一网格里的“+”新建卡。</summary>
public sealed class StarMapCoverItem
{
    public string StarmapId { get; init; } = string.Empty;
    public string Title { get; init; } = string.Empty;
    public string Description { get; init; } = string.Empty;
    public string EditedAtText { get; init; } = string.Empty;
    public bool IsCreate { get; init; }
    public Visibility ProjectVisibility => IsCreate ? Visibility.Collapsed : Visibility.Visible;
    public Visibility CreateVisibility => IsCreate ? Visibility.Visible : Visibility.Collapsed;
    public Visibility DescriptionVisibility => string.IsNullOrWhiteSpace(Description) ? Visibility.Collapsed : Visibility.Visible;

    public static StarMapCoverItem FromMeta(StarMapMetaDto meta) => new()
    {
        StarmapId = meta.StarmapId,
        Title = meta.Title,
        Description = meta.Description,
        EditedAtText = Services.DisplayFormat.EditedAt(meta.UpdatedAt),
    };

    public static StarMapCoverItem CreateCard() => new() { IsCreate = true };
}
