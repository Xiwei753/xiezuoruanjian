using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Sujian.App.Models;
using Sujian.App.Services;
using Sujian.Core;

namespace Sujian.App.Views;

/// <summary>作品首页：等分列书封网格，最后一项是网格内的“+”新建卡；数据全部来自 Core。</summary>
public sealed partial class ProjectsPage : UserControl
{
    private readonly SemaphoreSlim _loadGate = new(1, 1);
    private IReadOnlyList<ProjectSummaryDto> _projects = Array.Empty<ProjectSummaryDto>();

    /// <summary>请求打开作品编辑工作台；由 ShellPage 接管导航。</summary>
    public event Action<string>? OpenProjectRequested;

    public ProjectsPage()
    {
        InitializeComponent();
    }

    /// <summary>重新读取 Core 的作品摘要；错误就地显示，不抛给壳层。</summary>
    public async Task RefreshAsync()
    {
        await _loadGate.WaitAsync();
        try
        {
            Busy.Visibility = Visibility.Visible;
            Busy.IsActive = true;
            ErrorBar.IsOpen = false;
            var state = await AppState.Instance.Core.GetAppStateAsync();
            _projects = state.Projects;
            var items = new List<ProjectCoverItem>(_projects.Count + 1);
            foreach (var project in _projects)
            {
                items.Add(ProjectCoverItem.FromSummary(project));
            }

            // 新建入口是网格的一部分，而不是悬浮在右下角的 FAB。
            items.Add(ProjectCoverItem.CreateCard());
            CoverRepeater.ItemsSource = items;
        }
        catch (Exception ex)
        {
            ErrorBar.Title = "读取作品失败";
            ErrorBar.Message = "读取作品失败：" + AppState.Describe(ex);
            ErrorBar.IsOpen = true;
        }
        finally
        {
            Busy.IsActive = false;
            Busy.Visibility = Visibility.Collapsed;
            _loadGate.Release();
        }
    }

    private async void OnRetryClick(object sender, RoutedEventArgs e)
    {
        await RefreshAsync();
    }

    private void OnProjectClick(object sender, RoutedEventArgs e)
    {
        if (sender is FrameworkElement { Tag: string projectId } && !string.IsNullOrWhiteSpace(projectId))
        {
            OpenProjectRequested?.Invoke(projectId);
        }
    }

    private void OnProjectRightTapped(object sender, RightTappedRoutedEventArgs e)
    {
        if (sender is not FrameworkElement { Tag: string projectId } element)
        {
            return;
        }

        var flyout = new MenuFlyout();
        var rename = new MenuFlyoutItem { Text = "重命名" };
        rename.Click += async (_, _) => await RenameProjectAsync(projectId);
        var delete = new MenuFlyoutItem { Text = "删除" };
        delete.Click += async (_, _) => await DeleteProjectAsync(projectId);
        flyout.Items.Add(rename);
        flyout.Items.Add(delete);
        flyout.ShowAt(element);
        e.Handled = true;
    }

    private async void OnCreateClick(object sender, RoutedEventArgs e)
    {
        var title = await PromptTextAsync("新建作品", "作品名称", string.Empty, "创建");
        if (title is null)
        {
            return;
        }

        try
        {
            var created = await AppState.Instance.Core.CreateProjectAsync(title);
            await RefreshAsync();
            if (!string.IsNullOrWhiteSpace(created.Id))
            {
                OpenProjectRequested?.Invoke(created.Id);
            }
        }
        catch (Exception ex)
        {
            ShowOperationError("新建作品失败", ex);
        }
    }

    private async Task RenameProjectAsync(string projectId)
    {
        var project = _projects.FirstOrDefault(item => item.Id == projectId);
        if (project is null)
        {
            return;
        }

        var title = await PromptTextAsync("重命名作品", "作品名称", project.Title, "保存");
        if (title is null || title == project.Title)
        {
            return;
        }

        try
        {
            await AppState.Instance.Core.RenameProjectAsync(projectId, title);
            await RefreshAsync();
        }
        catch (Exception ex)
        {
            ShowOperationError("重命名作品失败", ex);
        }
    }

    private async Task DeleteProjectAsync(string projectId)
    {
        var project = _projects.FirstOrDefault(item => item.Id == projectId);
        if (project is null)
        {
            return;
        }

        var confirmed = await ConfirmAsync(
            "删除作品",
            $"确定删除《{project.Title}》吗？该作品下的卷、章节和正文都会从作品库移除，且不可恢复。",
            "删除");
        if (!confirmed)
        {
            return;
        }

        try
        {
            await AppState.Instance.Core.DeleteProjectAsync(projectId);
            await RefreshAsync();
        }
        catch (Exception ex)
        {
            ShowOperationError("删除作品失败", ex);
        }
    }

    private void ShowOperationError(string title, Exception error)
    {
        ErrorBar.Title = title;
        ErrorBar.Message = AppState.Describe(error);
        ErrorBar.IsOpen = true;
    }

    private async Task<string?> PromptTextAsync(
        string title,
        string placeholder,
        string initialText,
        string confirmText)
    {
        if (XamlRoot is null)
        {
            return null;
        }

        var input = new TextBox
        {
            Text = initialText,
            PlaceholderText = placeholder,
            SelectionStart = initialText.Length,
        };
        var dialog = new ContentDialog
        {
            XamlRoot = XamlRoot,
            Title = title,
            Content = input,
            PrimaryButtonText = confirmText,
            CloseButtonText = "取消",
            DefaultButton = ContentDialogButton.Primary,
        };
        dialog.PrimaryButtonClick += (_, args) =>
        {
            if (string.IsNullOrWhiteSpace(input.Text))
            {
                args.Cancel = true;
                input.PlaceholderText = "名称不能为空";
            }
        };
        input.Loaded += (_, _) =>
        {
            input.Focus(FocusState.Programmatic);
            input.SelectAll();
        };

        var result = await dialog.ShowAsync();
        return result == ContentDialogResult.Primary ? input.Text.Trim() : null;
    }

    private async Task<bool> ConfirmAsync(string title, string message, string confirmText)
    {
        if (XamlRoot is null)
        {
            return false;
        }

        var dialog = new ContentDialog
        {
            XamlRoot = XamlRoot,
            Title = title,
            Content = new TextBlock { Text = message, TextWrapping = TextWrapping.Wrap },
            PrimaryButtonText = confirmText,
            CloseButtonText = "取消",
            DefaultButton = ContentDialogButton.Close,
        };
        return await dialog.ShowAsync() == ContentDialogResult.Primary;
    }
}
