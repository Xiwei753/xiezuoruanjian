using System.Globalization;
using Microsoft.UI;
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Sujian.App.Models;
using Sujian.App.Services;
using Sujian.Core;

namespace Sujian.App.Views;

/// <summary>
/// 写作工作台：顶部贯通工具条 + 左章节树 | 正文 | 右工具面板 | 最右 rail。
/// 章节树与工具面板可收起并保留贴边把手；正文持久化只走 Core 的版本化保存接口。
/// </summary>
public sealed partial class WritingPage : UserControl
{
    private const double SidePanelWidth = 240;
    private const int MaxHistory = 100;

    private sealed class ChapterNode
    {
        public string ProjectId { get; init; } = string.Empty;
        public string VolumeId { get; init; } = string.Empty;
        public string VolumeTitle { get; init; } = string.Empty;
        public ChapterMetaDto Chapter { get; init; } = new();

        public ChapterRef ToRef(string projectTitle) => new()
        {
            ProjectId = ProjectId,
            ProjectTitle = projectTitle,
            VolumeId = VolumeId,
            VolumeTitle = VolumeTitle,
            ChapterId = Chapter.Id,
            ChapterTitle = Chapter.Title,
        };
    }

    private sealed class TextSnapshot
    {
        public string Text { get; init; } = string.Empty;
        public int SelectionStart { get; init; }
    }

    private readonly DispatcherTimer _saveTimer;
    private readonly DispatcherTimer _historyTimer;
    private readonly DispatcherTimer _clockTimer;
    private readonly SemaphoreSlim _saveGate = new(1, 1);
    private readonly SemaphoreSlim _noteGate = new(1, 1);
    private readonly HashSet<string> _collapsedVolumes = new(StringComparer.Ordinal);
    private readonly List<TextSnapshot> _history = new();

    private int _historyIndex = -1;
    private string _projectId = string.Empty;
    private ProjectWorkspaceSnapshotDto? _snapshot;
    private ChapterRef? _activeChapter;
    private ChapterVersionDto? _version;
    private string _savedText = string.Empty;
    private uint _wordCount;
    private string _activeUpdatedAt = string.Empty;
    private string _saveState = "未打开章节";
    private bool _dirty;
    private bool _suppressChange;
    private bool _leaving;
    private bool _leftCollapsed;
    private bool _rightCollapsed;
    private bool _subscribed;
    private string _railSection = "project";
    private IReadOnlyList<StarMapMetaDto>? _starMaps;
    private ChapterNode? _retryChapter;
    private string _savedNote = string.Empty;
    private bool _noteSuppress;
    private bool _noteDirty;
    private bool _noteSaving;
    private bool _retryNote;
    private string _noteState = "未打开章节";

    public event Action? BackRequested;
    public event Action? SettingsRequested;
    public event Action? SearchRequested;
    public event Action? SyncRequested;

    public WritingPage()
    {
        InitializeComponent();
        _saveTimer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(1500) };
        _saveTimer.Tick += OnSaveTimerTick;
        _historyTimer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(700) };
        _historyTimer.Tick += OnHistoryTimerTick;
        _clockTimer = new DispatcherTimer { Interval = TimeSpan.FromSeconds(20) };
        _clockTimer.Tick += OnClockTimerTick;
        Loaded += OnLoaded;
        Unloaded += OnUnloaded;
        SetEmptyEditor("选择左侧章节开始写作。");
    }

    private async void OnLoaded(object sender, RoutedEventArgs e)
    {
        if (!_subscribed)
        {
            AppState.Instance.SettingsChanged += OnSettingsChanged;
            AppState.Instance.ThemeChanged += OnThemeChanged;
            _subscribed = true;
        }

        _clockTimer.Start();
        ApplyPanelCollapse();
        UpdateRailSection();
        ApplySettingsToEditor();
        UpdateProjectPanel();
        UpdateStatusBar();
        UpdateNotePanelState();
    }

    private void OnUnloaded(object sender, RoutedEventArgs e)
    {
        _saveTimer.Stop();
        _historyTimer.Stop();
        _clockTimer.Stop();
        if (_subscribed)
        {
            AppState.Instance.SettingsChanged -= OnSettingsChanged;
            AppState.Instance.ThemeChanged -= OnThemeChanged;
            _subscribed = false;
        }
    }

    /// <summary>打开作品：读取 Core 作品树，定位到指定章节或第一章；不伪造任何章节内容。</summary>
    public async Task OpenAsync(string projectId, string? volumeId = null, string? chapterId = null)
    {
        _projectId = projectId;
        _activeChapter = null;
        _version = null;
        _savedText = string.Empty;
        _wordCount = 0;
        _activeUpdatedAt = string.Empty;
        _dirty = false;
        _retryChapter = null;
        _retryNote = false;
        _leaving = false;
        SetNote(string.Empty);

        var snapshot = await AppState.Instance.Core.GetProjectWorkspaceSnapshotAsync(projectId);
        _snapshot = snapshot;
        ProjectTitleText.Text = snapshot.Project.Title;
        ProjectMetaText.Text =
            $"{DisplayFormat.Number((ulong)snapshot.Stats.VolumeCount)} 卷 · {DisplayFormat.Number((ulong)snapshot.Stats.ChapterCount)} 章";
        UpdateProjectPanel();

        var target = FindChapterNode(snapshot, volumeId, chapterId);
        if (target is null)
        {
            RebuildChapterTree();
            var hasChapters = FindFirstChapterNode(snapshot) is not null;
            SetEmptyEditor(hasChapters ? "选择左侧章节开始写作。" : "还没有章节，请在左侧新建卷和章节。");
            return;
        }

        RebuildChapterTree();
        await OpenChapterCoreAsync(target);
    }

    /// <summary>离开工作台前保存当前章节；返回 false 表示保存失败，调用方应留在本页。</summary>
    public async Task<bool> SaveBeforeLeaveAsync()
    {
        _saveTimer.Stop();
        _historyTimer.Stop();
        if (_activeChapter is null)
        {
            return true;
        }

        CommitPendingHistory();
        if (!await SaveNoteAsync(force: false))
        {
            // 留在本页后恢复正文自动保存，避免刚停掉的计时器造成新的未保存正文滞留。
            if (_dirty && AppState.Instance.Settings?.AutoSaveEnabled == true)
            {
                ScheduleAutoSave();
            }

            return false;
        }

        return await SaveCurrentAsync(true);
    }

    private ChapterNode? FindChapterNode(
        ProjectWorkspaceSnapshotDto snapshot,
        string? volumeId,
        string? chapterId)
    {
        foreach (var entry in snapshot.Volumes)
        {
            if (!string.IsNullOrWhiteSpace(volumeId) && entry.Volume.Id != volumeId)
            {
                continue;
            }

            foreach (var chapter in entry.Chapters)
            {
                if (!string.IsNullOrWhiteSpace(chapterId) && chapter.Id != chapterId)
                {
                    continue;
                }

                return new ChapterNode
                {
                    ProjectId = snapshot.Project.Id,
                    VolumeId = entry.Volume.Id,
                    VolumeTitle = entry.Volume.Title,
                    Chapter = chapter,
                };
            }
        }

        return null;
    }

    private static ChapterNode? FindFirstChapterNode(ProjectWorkspaceSnapshotDto snapshot)
    {
        foreach (var entry in snapshot.Volumes)
        {
            foreach (var chapter in entry.Chapters)
            {
                return new ChapterNode
                {
                    ProjectId = snapshot.Project.Id,
                    VolumeId = entry.Volume.Id,
                    VolumeTitle = entry.Volume.Title,
                    Chapter = chapter,
                };
            }
        }

        return null;
    }

    private async Task OpenChapterCoreAsync(ChapterNode node)
    {
        _saveTimer.Stop();
        _historyTimer.Stop();
        try
        {
            var content = await AppState.Instance.Core.OpenChapterAsync(
                node.ProjectId,
                node.VolumeId,
                node.Chapter.Id);
            _activeChapter = node.ToRef(_snapshot?.Project.Title ?? string.Empty);
            _version = content.Version;
            _savedText = content.Content ?? string.Empty;
            _wordCount = content.Meta.WordCount;
            _activeUpdatedAt = content.Meta.UpdatedAt;
            _dirty = false;
            _saveState = "已保存";
            _retryChapter = null;
            _retryNote = false;
            EditorErrorBar.IsOpen = false;
            _suppressChange = true;
            ContentBox.Text = _savedText;
            ContentBox.SelectionStart = 0;
            ContentBox.SelectionLength = 0;
            _suppressChange = false;
            ContentBox.IsEnabled = true;
            ChapterHeadingText.Text = node.Chapter.Title;
            SetNote(node.Chapter.Note);
            ResetHistory(_savedText);
            RebuildChapterTree();
            UpdateProjectPanel();
            UpdateStatusBar();
            UpdateSessionPanel();
            UpdateUndoRedo();
            ContentBox.Focus(FocusState.Programmatic);
        }
        catch (Exception ex)
        {
            ContentBox.IsEnabled = _activeChapter is not null;
            ShowEditorError("打开章节失败", AppState.Describe(ex), node);
        }
    }

    private void SetEmptyEditor(string heading)
    {
        _saveTimer.Stop();
        _historyTimer.Stop();
        _activeChapter = null;
        _version = null;
        _savedText = string.Empty;
        _wordCount = 0;
        _activeUpdatedAt = string.Empty;
        _dirty = false;
        _saveState = "未打开章节";
        _retryChapter = null;
        _retryNote = false;
        EditorErrorBar.IsOpen = false;
        _suppressChange = true;
        ContentBox.Text = string.Empty;
        _suppressChange = false;
        ContentBox.IsEnabled = false;
        ChapterHeadingText.Text = heading;
        SetNote(string.Empty);
        _history.Clear();
        _historyIndex = -1;
        RebuildChapterTree();
        UpdateProjectPanel();
        UpdateStatusBar();
        UpdateSessionPanel();
        UpdateUndoRedo();
    }

    private void ShowEditorError(string title, string message, ChapterNode? retryChapter = null)
    {
        _retryChapter = retryChapter;
        _retryNote = false;
        EditorErrorBar.Title = title;
        EditorErrorBar.Message = message;
        EditorRetryButton.Content = retryChapter is null ? "重试保存" : "重试打开";
        EditorErrorBar.IsOpen = true;
    }

    private async void OnRetryEditorClick(object sender, RoutedEventArgs e)
    {
        var retryChapter = _retryChapter;
        var retryNote = _retryNote;
        _retryChapter = null;
        _retryNote = false;
        EditorErrorBar.IsOpen = false;
        if (retryChapter is not null)
        {
            await OpenChapterCoreAsync(retryChapter);
        }
        else if (retryNote)
        {
            await SaveNoteAsync(force: true);
        }
        else
        {
            await SaveCurrentAsync(true);
        }
    }

    private async Task SwitchChapterAsync(ChapterNode node)
    {
        if (_leaving || (_activeChapter is not null
            && _activeChapter.VolumeId == node.VolumeId
            && _activeChapter.ChapterId == node.Chapter.Id))
        {
            return;
        }

        _saveTimer.Stop();
        _historyTimer.Stop();
        CommitPendingHistory();
        if (!await SaveNoteAsync(force: false))
        {
            if (_dirty && AppState.Instance.Settings?.AutoSaveEnabled == true)
            {
                ScheduleAutoSave();
            }

            return;
        }

        ContentBox.IsEnabled = false;
        var saved = await SaveCurrentAsync(false);
        if (!saved)
        {
            ContentBox.IsEnabled = _activeChapter is not null;
            return;
        }

        await OpenChapterCoreAsync(node);
    }

    private async void OnChapterRowClick(object sender, RoutedEventArgs e)
    {
        if (sender is Button { Tag: ChapterNode node })
        {
            await SwitchChapterAsync(node);
        }
    }

    // ── 编辑与版本化保存 ──

    private void OnContentChanged(object sender, TextChangedEventArgs e)
    {
        if (_suppressChange || _activeChapter is null)
        {
            return;
        }

        var text = ContentBox.Text ?? string.Empty;
        if (_historyIndex >= 0
            && _historyIndex < _history.Count - 1
            && _historyIndex < _history.Count
            && !string.Equals(_history[_historyIndex].Text, text, StringComparison.Ordinal))
        {
            // 在撤销后继续输入时，新文本会截断旧的 redo 分支。
            _history.RemoveRange(_historyIndex + 1, _history.Count - _historyIndex - 1);
        }

        MarkContentEdited();
    }

    private void MarkContentEdited()
    {
        if (_activeChapter is null)
        {
            return;
        }

        _dirty = !string.Equals(ContentBox.Text ?? string.Empty, _savedText, StringComparison.Ordinal);
        _historyTimer.Stop();
        _historyTimer.Start();
        if (_dirty)
        {
            _saveState = "未保存";
            ScheduleAutoSave();
        }
        else
        {
            _saveTimer.Stop();
            _saveState = "已保存";
        }

        UpdateStatusBar();
        UpdateUndoRedo();
        UpdateSessionPanel();
    }

    private void ScheduleAutoSave()
    {
        _saveTimer.Stop();
        var settings = AppState.Instance.Settings;
        if (settings is null || !settings.AutoSaveEnabled || _activeChapter is null)
        {
            return;
        }

        _saveTimer.Interval = TimeSpan.FromMilliseconds(Math.Max(300d, (double)settings.AutoSaveDelayMs));
        _saveTimer.Start();
    }

    private async void OnSaveTimerTick(object? sender, object e)
    {
        _saveTimer.Stop();
        if (_activeChapter is null || AppState.Instance.Settings?.AutoSaveEnabled != true)
        {
            return;
        }

        await SaveCurrentAsync(false);
    }

    private async void OnSaveButtonClick(object sender, RoutedEventArgs e)
    {
        if (_activeChapter is null)
        {
            return;
        }

        _historyTimer.Stop();
        CommitPendingHistory();
        await SaveCurrentAsync(true);
    }

    private async Task<bool> SaveCurrentAsync(bool userInitiated)
    {
        if (_activeChapter is null || _version is null)
        {
            return true;
        }

        _saveTimer.Stop();
        await _saveGate.WaitAsync();
        try
        {
            if (_activeChapter is null || _version is null)
            {
                return true;
            }

            if (!_dirty)
            {
                if (userInitiated)
                {
                    _saveState = "已保存";
                    UpdateStatusBar();
                }

                return true;
            }

            var content = ContentBox.Text ?? string.Empty;
            _saveState = "保存中…";
            _retryChapter = null;
            if (!_retryNote)
            {
                // 不覆盖尚未处理的章节备注保存错误；正文保存自身失败时会重新显示错误条。
                EditorErrorBar.IsOpen = false;
            }
            UpdateStatusBar();
            try
            {
                var receipt = await AppState.Instance.Core.SaveChapterAsync(
                    _projectId,
                    _activeChapter.VolumeId,
                    _activeChapter.ChapterId,
                    content,
                    _version);
                _version = receipt.Version;
                _wordCount = receipt.WordCount;
                _activeUpdatedAt = receipt.UpdatedAt;
                _savedText = content;
                _dirty = !string.Equals(ContentBox.Text ?? string.Empty, _savedText, StringComparison.Ordinal);
                _saveState = _dirty ? "未保存" : "已保存";
                EditorErrorBar.IsOpen = false;
                if (_dirty)
                {
                    ScheduleAutoSave();
                }

                UpdateStatusBar();
                UpdateSessionPanel();
                return !_dirty;
            }
            catch (Exception ex)
            {
                _saveState = "保存失败";
                ShowEditorError("保存失败", AppState.Describe(ex));
                UpdateStatusBar();
                return false;
            }
        }
        finally
        {
            _saveGate.Release();
        }
    }

    // ── 章节备注（独立于正文版本；保存失败时不离开当前页面） ──

    private void SetNote(string? note)
    {
        var text = note ?? string.Empty;
        _noteSuppress = true;
        NoteBox.Text = text;
        _noteSuppress = false;
        _savedNote = text.Trim();
        _noteDirty = false;
        _noteState = _activeChapter is null ? "未打开章节" : "已保存";
        UpdateNotePanelState();
    }

    private void OnNoteChanged(object sender, TextChangedEventArgs e)
    {
        if (_noteSuppress || _activeChapter is null)
        {
            return;
        }

        _noteDirty = !string.Equals(
            (NoteBox.Text ?? string.Empty).Trim(),
            _savedNote,
            StringComparison.Ordinal);
        _noteState = _noteDirty ? "未保存" : "已保存";
        UpdateNotePanelState();
    }

    private async void OnSaveNoteClick(object sender, RoutedEventArgs e)
    {
        if (_activeChapter is null)
        {
            return;
        }

        await SaveNoteAsync(force: true);
    }

    /// <summary>
    /// 保存当前章节备注。force=false 仅在备注确实有改动时写 Core，供切章/返回/关窗流程调用；
    /// force=true 对应“保存备注”按钮（空串由 Core 解释为清除备注）。
    /// </summary>
    private async Task<bool> SaveNoteAsync(bool force)
    {
        var chapter = _activeChapter;
        if (chapter is null)
        {
            return true;
        }

        if (!force && string.Equals(
                (NoteBox.Text ?? string.Empty).Trim(),
                _savedNote,
                StringComparison.Ordinal))
        {
            _noteDirty = false;
            _noteState = "已保存";
            UpdateNotePanelState();
            return true;
        }

        await _noteGate.WaitAsync().ConfigureAwait(true);
        try
        {
            // 等待期间若已经切到别的章节，不能把旧章节的备注写到新章节。
            if (!IsActiveChapter(chapter))
            {
                return true;
            }

            var noteText = (NoteBox.Text ?? string.Empty).Trim();
            if (!force && string.Equals(noteText, _savedNote, StringComparison.Ordinal))
            {
                _noteDirty = false;
                _noteState = "已保存";
                UpdateNotePanelState();
                return true;
            }

            _noteSaving = true;
            _noteState = "保存中…";
            UpdateNotePanelState();
            try
            {
                var updated = await AppState.Instance.Core
                    .UpdateChapterNoteAsync(
                        chapter.ProjectId,
                        chapter.VolumeId,
                        chapter.ChapterId,
                        noteText)
                    .ConfigureAwait(true);
                if (!updated)
                {
                    return FailNoteSave(chapter, "Core 未确认保存章节备注。");
                }

                ApplySavedNote(chapter, noteText.Length == 0 ? null : noteText);
                if (!IsActiveChapter(chapter))
                {
                    // 备注已经落到 Core；只是页面已切到别的章节，不再改动新章节的备注框。
                    return true;
                }

                _savedNote = noteText;
                if (string.Equals(
                        (NoteBox.Text ?? string.Empty).Trim(),
                        noteText,
                        StringComparison.Ordinal))
                {
                    _noteDirty = false;
                    _noteState = "已保存";
                    if (!string.Equals(NoteBox.Text ?? string.Empty, noteText, StringComparison.Ordinal))
                    {
                        _noteSuppress = true;
                        NoteBox.Text = noteText;
                        NoteBox.SelectionStart = noteText.Length;
                        NoteBox.SelectionLength = 0;
                        _noteSuppress = false;
                    }
                }
                else
                {
                    // 保存期间用户继续输入：保留新文本，不把它回退成刚保存的版本。
                    _noteDirty = true;
                    _noteState = "未保存";
                }

                if (_retryNote)
                {
                    _retryNote = false;
                    EditorErrorBar.IsOpen = false;
                }

                return true;
            }
            catch (Exception ex)
            {
                return FailNoteSave(chapter, AppState.Describe(ex));
            }
            finally
            {
                _noteSaving = false;
                UpdateNotePanelState();
            }
        }
        finally
        {
            _noteGate.Release();
        }
    }

    private bool FailNoteSave(ChapterRef chapter, string message)
    {
        if (IsActiveChapter(chapter))
        {
            _noteState = "保存失败";
            ShowEditorError("保存备注失败", message);
            _retryNote = true;
            UpdateNotePanelState();
        }
        else
        {
            System.Diagnostics.Debug.WriteLine($"保存章节备注失败（章节已切换）：{message}");
        }

        return false;
    }

    private bool IsActiveChapter(ChapterRef chapter) =>
        _activeChapter is not null
        && _activeChapter.ProjectId == chapter.ProjectId
        && _activeChapter.VolumeId == chapter.VolumeId
        && _activeChapter.ChapterId == chapter.ChapterId;

    private void ApplySavedNote(ChapterRef chapter, string? note)
    {
        var snapshot = _snapshot;
        if (snapshot is null || snapshot.Project.Id != chapter.ProjectId)
        {
            return;
        }

        foreach (var entry in snapshot.Volumes)
        {
            if (entry.Volume.Id != chapter.VolumeId)
            {
                continue;
            }

            foreach (var item in entry.Chapters)
            {
                if (item.Id == chapter.ChapterId)
                {
                    // 章节树节点持有快照中的 ChapterMetaDto 引用，更新快照即可让树项读到新备注。
                    item.Note = note;
                }
            }
        }
    }

    private void UpdateNotePanelState()
    {
        var hasChapter = _activeChapter is not null;
        NoteBox.IsEnabled = hasChapter && !_noteSaving;
        SaveNoteButton.IsEnabled = hasChapter && !_noteSaving;
        var palette = AppState.Instance.CurrentTheme.Palette;
        NoteStateText.Text = _noteState;
        NoteStateText.Foreground = new SolidColorBrush(_noteState switch
        {
            "已保存" => palette.Success,
            "保存失败" => palette.Error,
            _ => palette.OnSurfaceVariant,
        });
    }

    // ── 撤销 / 重做（本地文本历史；正文事实仍由 Core 版本化保存） ──

    private void OnHistoryTimerTick(object? sender, object e)
    {
        _historyTimer.Stop();
        CommitPendingHistory();
    }

    private void ResetHistory(string text)
    {
        _history.Clear();
        _history.Add(new TextSnapshot { Text = text, SelectionStart = 0 });
        _historyIndex = 0;
        UpdateUndoRedo();
    }

    private void CommitPendingHistory()
    {
        if (_activeChapter is null)
        {
            return;
        }

        var text = ContentBox.Text ?? string.Empty;
        var caret = ContentBox.SelectionStart;
        if (_historyIndex >= 0
            && _historyIndex < _history.Count
            && string.Equals(_history[_historyIndex].Text, text, StringComparison.Ordinal))
        {
            return;
        }

        if (_historyIndex < _history.Count - 1)
        {
            _history.RemoveRange(_historyIndex + 1, _history.Count - _historyIndex - 1);
        }

        _history.Add(new TextSnapshot { Text = text, SelectionStart = caret });
        _historyIndex = _history.Count - 1;
        while (_history.Count > MaxHistory)
        {
            _history.RemoveAt(0);
            _historyIndex--;
        }

        UpdateUndoRedo();
    }

    private void Undo()
    {
        if (_activeChapter is null)
        {
            return;
        }

        CommitPendingHistory();
        if (_historyIndex <= 0)
        {
            return;
        }

        _historyIndex--;
        ApplyHistorySnapshot(_history[_historyIndex]);
    }

    private void Redo()
    {
        if (_activeChapter is null)
        {
            return;
        }

        CommitPendingHistory();
        if (_historyIndex < _history.Count - 1)
        {
            _historyIndex++;
            ApplyHistorySnapshot(_history[_historyIndex]);
        }
    }

    private void ApplyHistorySnapshot(TextSnapshot snapshot)
    {
        _suppressChange = true;
        ContentBox.Text = snapshot.Text;
        var caret = Math.Clamp(snapshot.SelectionStart, 0, snapshot.Text.Length);
        ContentBox.SelectionStart = caret;
        ContentBox.SelectionLength = 0;
        _suppressChange = false;

        _dirty = !string.Equals(snapshot.Text, _savedText, StringComparison.Ordinal);
        if (_dirty)
        {
            _saveState = "未保存";
            ScheduleAutoSave();
        }
        else
        {
            _saveTimer.Stop();
            _saveState = "已保存";
        }

        UpdateStatusBar();
        UpdateUndoRedo();
        UpdateSessionPanel();
    }

    private void UpdateUndoRedo()
    {
        if (_activeChapter is null)
        {
            UndoButton.IsEnabled = false;
            RedoButton.IsEnabled = false;
            return;
        }

        var currentText = ContentBox.Text ?? string.Empty;
        var differs = _historyIndex >= 0
            && _historyIndex < _history.Count
            && !string.Equals(_history[_historyIndex].Text, currentText, StringComparison.Ordinal);
        UndoButton.IsEnabled = _historyIndex > 0 || differs;
        RedoButton.IsEnabled = _historyIndex >= 0 && _historyIndex < _history.Count - 1;
    }

    private void OnUndoClick(object sender, RoutedEventArgs e) => Undo();

    private void OnRedoClick(object sender, RoutedEventArgs e) => Redo();

    private void OnUndoAcceleratorInvoked(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args)
    {
        args.Handled = true;
        Undo();
    }

    private void OnRedoAcceleratorInvoked(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args)
    {
        args.Handled = true;
        Redo();
    }

    private void OnSaveAcceleratorInvoked(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args)
    {
        args.Handled = true;
        _ = SaveCurrentAsync(true);
    }

    // ── 工具栏与设置 ──

    private static (double Min, double Max, double Step) ResolveRange(
        SettingsRangeDto? range,
        double fallbackMin,
        double fallbackMax,
        double fallbackStep)
    {
        var min = range is { Min: > 0 } ? range.Min : fallbackMin;
        var max = range is { Max: > 0 } && range.Max > min ? range.Max : fallbackMax;
        var step = range is { Step: > 0 } ? range.Step : fallbackStep;
        return (min, max, step);
    }

    private void ApplySettingsToEditor()
    {
        var settings = AppState.Instance.Settings;
        if (settings is null)
        {
            return;
        }

        var fontRange = ResolveRange(AppState.Instance.Ranges?.FontSize, 12, 32, 1);
        var font = Math.Clamp((double)settings.EditorFontSize, fontRange.Min, fontRange.Max);
        ContentBox.FontSize = font;
        FontSizeLabel.Text = $"{font:0.#}";

        var lineRange = ResolveRange(AppState.Instance.Ranges?.LineSpacing, 1.2, 2.4, 0.05);
        var line = Math.Clamp((double)settings.EditorLineSpacingMultiplier, lineRange.Min, lineRange.Max);
        LineSpacingLabel.Text = $"{line:0.00}×";
        AutoIndentToggle.IsChecked = settings.AutoIndentEnabled;
    }

    private void OnSettingsChanged()
    {
        ApplySettingsToEditor();
        if (_dirty)
        {
            if (AppState.Instance.Settings?.AutoSaveEnabled == true)
            {
                ScheduleAutoSave();
            }
            else
            {
                _saveTimer.Stop();
            }
        }
    }

    private void OnThemeChanged()
    {
        DispatcherQueue.TryEnqueue(() =>
        {
            RebuildChapterTree();
            UpdateRailSection();
            if (_starMaps is not null)
            {
                RenderStarMaps(_starMaps);
            }

            UpdateStatusBar();
            UpdateProjectPanel();
            UpdateSessionPanel();
            UpdateNotePanelState();
        });
    }

    private void OnFontDecreaseClick(object sender, RoutedEventArgs e) => AdjustFontSize(-1);
    private void OnFontIncreaseClick(object sender, RoutedEventArgs e) => AdjustFontSize(1);
    private void OnLineSpacingDecreaseClick(object sender, RoutedEventArgs e) => AdjustLineSpacing(-1);
    private void OnLineSpacingIncreaseClick(object sender, RoutedEventArgs e) => AdjustLineSpacing(1);

    private void AdjustFontSize(int direction)
    {
        var settings = AppState.Instance.Settings;
        if (settings is null)
        {
            return;
        }

        var range = ResolveRange(AppState.Instance.Ranges?.FontSize, 12, 32, 1);
        var next = Math.Clamp(
            Math.Round((double)settings.EditorFontSize + direction * range.Step),
            range.Min,
            range.Max);
        if (Math.Abs(next - settings.EditorFontSize) < 0.01)
        {
            return;
        }

        AppState.Instance.UpdateSettings(item => item.EditorFontSize = (float)next);
    }

    private void AdjustLineSpacing(int direction)
    {
        var settings = AppState.Instance.Settings;
        if (settings is null)
        {
            return;
        }

        var range = ResolveRange(AppState.Instance.Ranges?.LineSpacing, 1.2, 2.4, 0.05);
        var next = Math.Clamp(
            Math.Round((double)settings.EditorLineSpacingMultiplier + direction * range.Step, 2),
            range.Min,
            range.Max);
        if (Math.Abs(next - settings.EditorLineSpacingMultiplier) < 0.001)
        {
            return;
        }

        AppState.Instance.UpdateSettings(item => item.EditorLineSpacingMultiplier = (float)next);
    }

    private void OnAutoIndentClick(object sender, RoutedEventArgs e)
    {
        var isOn = AutoIndentToggle.IsChecked == true;
        AppState.Instance.UpdateSettings(settings => settings.AutoIndentEnabled = isOn);
    }

    private async void OnReplaceClick(object sender, RoutedEventArgs e)
    {
        if (_activeChapter is null || XamlRoot is null)
        {
            return;
        }

        var findBox = new TextBox { PlaceholderText = "查找内容" };
        var replaceBox = new TextBox { PlaceholderText = "替换为" };
        var panel = new StackPanel { Spacing = 12 };
        panel.Children.Add(findBox);
        panel.Children.Add(replaceBox);
        var dialog = new ContentDialog
        {
            XamlRoot = XamlRoot,
            Title = "替换",
            Content = panel,
            PrimaryButtonText = "全部替换",
            SecondaryButtonText = "查找下一个",
            CloseButtonText = "取消",
            DefaultButton = ContentDialogButton.Primary,
        };
        dialog.PrimaryButtonClick += (_, args) =>
        {
            if (string.IsNullOrEmpty(findBox.Text))
            {
                args.Cancel = true;
            }
        };
        dialog.SecondaryButtonClick += (_, args) =>
        {
            if (string.IsNullOrEmpty(findBox.Text))
            {
                args.Cancel = true;
            }
        };

        var result = await dialog.ShowAsync();
        var find = findBox.Text ?? string.Empty;
        if (find.Length == 0)
        {
            return;
        }

        if (result == ContentDialogResult.Primary)
        {
            var replacement = replaceBox.Text ?? string.Empty;
            var current = ContentBox.Text ?? string.Empty;
            var updated = current.Replace(find, replacement, StringComparison.Ordinal);
            if (string.Equals(updated, current, StringComparison.Ordinal))
            {
                return;
            }

            _suppressChange = true;
            ContentBox.Text = updated;
            _suppressChange = false;
            MarkContentEdited();
            CommitPendingHistory();
        }
        else if (result == ContentDialogResult.Secondary)
        {
            var current = ContentBox.Text ?? string.Empty;
            var start = Math.Min(ContentBox.SelectionStart, current.Length);
            var index = current.IndexOf(find, start, StringComparison.Ordinal);
            if (index < 0 && start > 0)
            {
                index = current.IndexOf(find, 0, StringComparison.Ordinal);
            }

            if (index >= 0)
            {
                ContentBox.SelectionStart = index;
                ContentBox.SelectionLength = find.Length;
                ContentBox.Focus(FocusState.Programmatic);
            }
        }
    }

    // ── 章节树与卷章操作 ──

    private Button CreateFlatButton(object? content, Thickness padding)
    {
        return new Button
        {
            Content = content,
            Background = new SolidColorBrush(Colors.Transparent),
            BorderThickness = new Thickness(0),
            Padding = padding,
            CornerRadius = new CornerRadius(8),
            MinWidth = 0,
            MinHeight = 0,
            HorizontalContentAlignment = HorizontalAlignment.Left,
            VerticalContentAlignment = VerticalAlignment.Center,
        };
    }

    private void RebuildChapterTree()
    {
        var scrollOffset = ChapterTreeScroller.VerticalOffset;
        ChapterTreePanel.Children.Clear();
        var snapshot = _snapshot;
        if (snapshot is null)
        {
            return;
        }

        var palette = AppState.Instance.CurrentTheme.Palette;
        var normalBrush = new SolidColorBrush(palette.OnSurface);
        var mutedBrush = new SolidColorBrush(palette.Outline);
        var transparent = new SolidColorBrush(Colors.Transparent);
        var selectedBrush = new SolidColorBrush(palette.SecondaryContainer);
        var selectedText = new SolidColorBrush(palette.OnSecondaryContainer);

        foreach (var entry in snapshot.Volumes)
        {
            var volume = entry.Volume;
            var collapsed = _collapsedVolumes.Contains(volume.Id);
            var volumeRow = new Grid { Margin = new Thickness(0, 4, 0, 2) };
            volumeRow.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(24) });
            volumeRow.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            volumeRow.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(28) });
            volumeRow.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(28) });

            var chevron = CreateFlatButton(collapsed ? "▸" : "▾", new Thickness(0));
            chevron.Width = 24;
            chevron.Height = 28;
            chevron.HorizontalContentAlignment = HorizontalAlignment.Center;
            chevron.FontSize = 12;
            chevron.Foreground = mutedBrush;
            var volumeId = volume.Id;
            chevron.Click += (_, _) => ToggleVolumeCollapsed(volumeId);
            Grid.SetColumn(chevron, 0);
            volumeRow.Children.Add(chevron);

            var title = CreateFlatButton(null, new Thickness(4));
            title.HorizontalContentAlignment = HorizontalAlignment.Stretch;
            var titleContent = new Grid { ColumnSpacing = 6 };
            titleContent.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            titleContent.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            var titleText = MakeTreeText(volume.Title, 14, normalBrush, bold: true);
            Grid.SetColumn(titleText, 0);
            titleContent.Children.Add(titleText);
            var countText = new TextBlock
            {
                Text = entry.Chapters.Count.ToString(CultureInfo.InvariantCulture),
                FontSize = 11,
                Foreground = mutedBrush,
                VerticalAlignment = VerticalAlignment.Center,
            };
            Grid.SetColumn(countText, 1);
            titleContent.Children.Add(countText);
            title.Content = titleContent;
            title.Click += (_, _) => ToggleVolumeCollapsed(volumeId);
            Grid.SetColumn(title, 1);
            volumeRow.Children.Add(title);

            var addChapter = CreateFlatButton("+", new Thickness(0));
            addChapter.Width = 28;
            addChapter.Height = 28;
            addChapter.HorizontalContentAlignment = HorizontalAlignment.Center;
            addChapter.FontSize = 15;
            addChapter.Foreground = mutedBrush;
            ToolTipService.SetToolTip(addChapter, "新建章节");
            addChapter.Click += async (_, _) => await AddChapterAsync(volumeId);
            Grid.SetColumn(addChapter, 2);
            volumeRow.Children.Add(addChapter);

            var volumeMenu = CreateFlatButton("⋯", new Thickness(0));
            volumeMenu.Width = 28;
            volumeMenu.Height = 28;
            volumeMenu.HorizontalContentAlignment = HorizontalAlignment.Center;
            volumeMenu.Foreground = mutedBrush;
            volumeMenu.Flyout = BuildVolumeMenu(volumeId);
            ToolTipService.SetToolTip(volumeMenu, "卷操作");
            Grid.SetColumn(volumeMenu, 3);
            volumeRow.Children.Add(volumeMenu);
            ChapterTreePanel.Children.Add(volumeRow);

            if (collapsed)
            {
                continue;
            }

            if (entry.Chapters.Count == 0)
            {
                ChapterTreePanel.Children.Add(new TextBlock
                {
                    Text = "还没有章节",
                    FontSize = 12,
                    Foreground = mutedBrush,
                    Margin = new Thickness(28, 4, 0, 6),
                });
                continue;
            }

            foreach (var chapter in entry.Chapters)
            {
                var node = new ChapterNode
                {
                    ProjectId = snapshot.Project.Id,
                    VolumeId = volume.Id,
                    VolumeTitle = volume.Title,
                    Chapter = chapter,
                };
                var isActive = _activeChapter is not null
                    && _activeChapter.VolumeId == volume.Id
                    && _activeChapter.ChapterId == chapter.Id;
                var row = new Grid { Margin = new Thickness(20, 1, 0, 1) };
                row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
                row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(26) });

                var chapterButton = CreateFlatButton(null, new Thickness(10, 7, 6, 7));
                chapterButton.HorizontalContentAlignment = HorizontalAlignment.Stretch;
                chapterButton.Tag = node;
                chapterButton.Background = isActive ? selectedBrush : transparent;
                chapterButton.Click += OnChapterRowClick;
                var chapterContent = new Grid { ColumnSpacing = 6 };
                chapterContent.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
                chapterContent.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
                var chapterTitle = MakeTreeText(
                    chapter.Title,
                    13,
                    isActive ? selectedText : normalBrush,
                    bold: isActive);
                Grid.SetColumn(chapterTitle, 0);
                chapterContent.Children.Add(chapterTitle);
                var chapterWords = new TextBlock
                {
                    Text = DisplayFormat.Number(chapter.WordCount),
                    FontSize = 11,
                    Foreground = isActive ? selectedText : mutedBrush,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                Grid.SetColumn(chapterWords, 1);
                chapterContent.Children.Add(chapterWords);
                chapterButton.Content = chapterContent;
                Grid.SetColumn(chapterButton, 0);
                row.Children.Add(chapterButton);

                var chapterMenu = CreateFlatButton("⋯", new Thickness(0));
                chapterMenu.Width = 26;
                chapterMenu.Height = 28;
                chapterMenu.HorizontalContentAlignment = HorizontalAlignment.Center;
                chapterMenu.Foreground = mutedBrush;
                chapterMenu.Flyout = BuildChapterMenu(volumeId, chapter.Id);
                ToolTipService.SetToolTip(chapterMenu, "章节操作");
                Grid.SetColumn(chapterMenu, 1);
                row.Children.Add(chapterMenu);
                ChapterTreePanel.Children.Add(row);
            }
        }

        if (scrollOffset > 0)
        {
            DispatcherQueue.TryEnqueue(() => ChapterTreeScroller.ChangeView(null, scrollOffset, null, true));
        }
    }

    private static TextBlock MakeTreeText(string text, double fontSize, Brush brush, bool bold)
    {
        return new TextBlock
        {
            Text = text,
            FontSize = fontSize,
            Foreground = brush,
            FontWeight = bold ? FontWeights.SemiBold : FontWeights.Normal,
            TextTrimming = TextTrimming.CharacterEllipsis,
            VerticalAlignment = VerticalAlignment.Center,
        };
    }

    private void ToggleVolumeCollapsed(string volumeId)
    {
        if (!_collapsedVolumes.Add(volumeId))
        {
            _collapsedVolumes.Remove(volumeId);
        }

        RebuildChapterTree();
    }

    private MenuFlyout BuildVolumeMenu(string volumeId)
    {
        var flyout = new MenuFlyout();
        var rename = new MenuFlyoutItem { Text = "重命名卷" };
        rename.Click += async (_, _) => await RenameVolumeAsync(volumeId);
        var delete = new MenuFlyoutItem { Text = "删除卷" };
        delete.Click += async (_, _) => await DeleteVolumeAsync(volumeId);
        flyout.Items.Add(rename);
        flyout.Items.Add(delete);
        return flyout;
    }

    private MenuFlyout BuildChapterMenu(string volumeId, string chapterId)
    {
        var flyout = new MenuFlyout();
        var rename = new MenuFlyoutItem { Text = "重命名章节" };
        rename.Click += async (_, _) => await RenameChapterAsync(volumeId, chapterId);
        var delete = new MenuFlyoutItem { Text = "删除章节" };
        delete.Click += async (_, _) => await DeleteChapterAsync(volumeId, chapterId);
        flyout.Items.Add(rename);
        flyout.Items.Add(delete);
        return flyout;
    }

    private async void OnAddVolumeClick(object sender, RoutedEventArgs e)
    {
        if (_projectId.Length == 0)
        {
            return;
        }

        var title = await PromptTextAsync("新建卷", "卷名", string.Empty, "创建");
        if (title is null)
        {
            return;
        }

        try
        {
            await AppState.Instance.Core.CreateVolumeAsync(_projectId, title);
            await ReloadSnapshotAsync(false);
        }
        catch (Exception ex)
        {
            ShowEditorError("新建卷失败", AppState.Describe(ex));
        }
    }

    private async Task AddChapterAsync(string volumeId)
    {
        if (_projectId.Length == 0)
        {
            return;
        }

        var title = await PromptTextAsync("新建章节", "章节标题", string.Empty, "创建");
        if (title is null)
        {
            return;
        }

        try
        {
            var created = await AppState.Instance.Core.CreateChapterAsync(_projectId, volumeId, title);
            await ReloadSnapshotAsync(false);
            if (_snapshot is not null)
            {
                var node = FindChapterNode(_snapshot, volumeId, created.Id);
                if (node is not null)
                {
                    await SwitchChapterAsync(node);
                }
            }
        }
        catch (Exception ex)
        {
            ShowEditorError("新建章节失败", AppState.Describe(ex));
        }
    }

    private async Task RenameVolumeAsync(string volumeId)
    {
        var volume = _snapshot?.Volumes.FirstOrDefault(entry => entry.Volume.Id == volumeId);
        if (volume is null)
        {
            return;
        }

        var title = await PromptTextAsync("重命名卷", "卷名", volume.Volume.Title, "保存");
        if (title is null || title == volume.Volume.Title)
        {
            return;
        }

        try
        {
            await AppState.Instance.Core.RenameVolumeAsync(_projectId, volumeId, title);
            await ReloadSnapshotAsync(false);
        }
        catch (Exception ex)
        {
            ShowEditorError("重命名卷失败", AppState.Describe(ex));
        }
    }

    private async Task RenameChapterAsync(string volumeId, string chapterId)
    {
        var chapter = FindChapterMeta(volumeId, chapterId);
        if (chapter is null)
        {
            return;
        }

        var title = await PromptTextAsync("重命名章节", "章节标题", chapter.Title, "保存");
        if (title is null || title == chapter.Title)
        {
            return;
        }

        try
        {
            await AppState.Instance.Core.RenameChapterAsync(_projectId, volumeId, chapterId, title);
            await ReloadSnapshotAsync(false);
        }
        catch (Exception ex)
        {
            ShowEditorError("重命名章节失败", AppState.Describe(ex));
        }
    }

    private async Task DeleteVolumeAsync(string volumeId)
    {
        var entry = _snapshot?.Volumes.FirstOrDefault(item => item.Volume.Id == volumeId);
        if (entry is null)
        {
            return;
        }

        var confirmed = await ConfirmAsync(
            "删除卷",
            $"确定删除《{entry.Volume.Title}》及其 {entry.Chapters.Count} 个章节吗？卷内章节和正文会一并移除，且不可恢复。",
            "删除");
        if (!confirmed)
        {
            return;
        }

        _saveTimer.Stop();
        _historyTimer.Stop();
        try
        {
            await AppState.Instance.Core.DeleteVolumeAsync(_projectId, volumeId);
            await ReloadSnapshotAsync(true);
        }
        catch (Exception ex)
        {
            ShowEditorError("删除卷失败", AppState.Describe(ex));
            if (_dirty && AppState.Instance.Settings?.AutoSaveEnabled == true)
            {
                ScheduleAutoSave();
            }
        }
    }

    private async Task DeleteChapterAsync(string volumeId, string chapterId)
    {
        var chapter = FindChapterMeta(volumeId, chapterId);
        if (chapter is null)
        {
            return;
        }

        var confirmed = await ConfirmAsync(
            "删除章节",
            $"确定删除《{chapter.Title}》吗？章节正文会一并移除，且不可恢复。",
            "删除");
        if (!confirmed)
        {
            return;
        }

        _saveTimer.Stop();
        _historyTimer.Stop();
        try
        {
            await AppState.Instance.Core.DeleteChapterAsync(_projectId, volumeId, chapterId);
            await ReloadSnapshotAsync(true);
        }
        catch (Exception ex)
        {
            ShowEditorError("删除章节失败", AppState.Describe(ex));
            if (_dirty && AppState.Instance.Settings?.AutoSaveEnabled == true)
            {
                ScheduleAutoSave();
            }
        }
    }

    private ChapterMetaDto? FindChapterMeta(string volumeId, string chapterId)
    {
        return _snapshot?.Volumes
            .FirstOrDefault(entry => entry.Volume.Id == volumeId)?
            .Chapters
            .FirstOrDefault(item => item.Id == chapterId);
    }

    private async Task ReloadSnapshotAsync(bool autoOpenWhenActiveMissing)
    {
        var snapshot = await AppState.Instance.Core.GetProjectWorkspaceSnapshotAsync(_projectId);
        _snapshot = snapshot;
        ProjectTitleText.Text = snapshot.Project.Title;
        ProjectMetaText.Text =
            $"{DisplayFormat.Number((ulong)snapshot.Stats.VolumeCount)} 卷 · {DisplayFormat.Number((ulong)snapshot.Stats.ChapterCount)} 章";

        var activeNode = _activeChapter is null
            ? null
            : FindChapterNode(snapshot, _activeChapter.VolumeId, _activeChapter.ChapterId);
        if (_activeChapter is not null && activeNode is null)
        {
            var first = FindFirstChapterNode(snapshot);
            SetEmptyEditor(first is null ? "还没有章节，请在左侧新建卷和章节。" : "选择左侧章节开始写作。");
            if (autoOpenWhenActiveMissing && first is not null)
            {
                await OpenChapterCoreAsync(first);
            }

            return;
        }

        if (activeNode is not null)
        {
            _activeChapter = activeNode.ToRef(snapshot.Project.Title);
            ChapterHeadingText.Text = _activeChapter.ChapterTitle;
            if (_dirty && AppState.Instance.Settings?.AutoSaveEnabled == true)
            {
                ScheduleAutoSave();
            }
        }

        RebuildChapterTree();
        UpdateProjectPanel();
        UpdateSessionPanel();
        UpdateStatusBar();

        if (_activeChapter is null && autoOpenWhenActiveMissing)
        {
            var first = FindFirstChapterNode(snapshot);
            if (first is not null)
            {
                await OpenChapterCoreAsync(first);
            }
        }
    }

    // ── 面板收起 / 右侧 rail ──

    private void ApplyPanelCollapse()
    {
        LeftTreeColumn.Width = new GridLength(_leftCollapsed ? 0 : SidePanelWidth);
        LeftPanel.Visibility = _leftCollapsed ? Visibility.Collapsed : Visibility.Visible;
        RightPanelColumn.Width = new GridLength(_rightCollapsed ? 0 : SidePanelWidth);
        RightPanel.Visibility = _rightCollapsed ? Visibility.Collapsed : Visibility.Visible;
        LeftCollapseButton.Content = _leftCollapsed ? "›" : "‹";
        RightCollapseButton.Content = _rightCollapsed ? "‹" : "›";
    }

    private void OnLeftCollapseClick(object sender, RoutedEventArgs e)
    {
        _leftCollapsed = !_leftCollapsed;
        ApplyPanelCollapse();
    }

    private void OnRightCollapseClick(object sender, RoutedEventArgs e)
    {
        _rightCollapsed = !_rightCollapsed;
        ApplyPanelCollapse();
    }

    private async void OnRailClick(object sender, RoutedEventArgs e)
    {
        if (sender is not Button { Tag: string section })
        {
            return;
        }

        _railSection = section;
        if (_rightCollapsed)
        {
            _rightCollapsed = false;
            ApplyPanelCollapse();
        }

        UpdateRailSection();
        if (section == "starmap" && _starMaps is null)
        {
            await LoadStarMapsAsync();
        }
    }

    private void UpdateRailSection()
    {
        RightPanelTitle.Text = _railSection switch
        {
            "session" => "会话",
            "starmap" => "星图",
            _ => "作品",
        };
        RightProjectPanel.Visibility = _railSection == "project" ? Visibility.Visible : Visibility.Collapsed;
        RightSessionPanel.Visibility = _railSection == "session" ? Visibility.Visible : Visibility.Collapsed;
        RightStarMapPanel.Visibility = _railSection == "starmap" ? Visibility.Visible : Visibility.Collapsed;

        var palette = AppState.Instance.CurrentTheme.Palette;
        SetRailButtonState(RailProjectButton, _railSection == "project", palette);
        SetRailButtonState(RailSessionButton, _railSection == "session", palette);
        SetRailButtonState(RailStarMapButton, _railSection == "starmap", palette);
    }

    private static void SetRailButtonState(Button button, bool selected, ThemePalette palette)
    {
        button.Background = selected
            ? new SolidColorBrush(palette.SecondaryContainer)
            : new SolidColorBrush(Colors.Transparent);
        button.Foreground = new SolidColorBrush(selected ? palette.OnSecondaryContainer : palette.OnSurfaceVariant);
    }

    private async void OnRefreshStarMapsClick(object sender, RoutedEventArgs e)
    {
        await LoadStarMapsAsync();
    }

    private async Task LoadStarMapsAsync()
    {
        RightStarMapHintText.Text = "正在读取星图…";
        try
        {
            var maps = await AppState.Instance.Core.ListRootStarmapsAsync();
            _starMaps = maps;
            RenderStarMaps(maps);
        }
        catch (Exception ex)
        {
            _starMaps = null;
            RightStarMapListPanel.Children.Clear();
            RightStarMapHintText.Text = "读取星图失败：" + AppState.Describe(ex);
        }
    }

    private void RenderStarMaps(IReadOnlyList<StarMapMetaDto> maps)
    {
        RightStarMapListPanel.Children.Clear();
        var palette = AppState.Instance.CurrentTheme.Palette;
        var titleBrush = new SolidColorBrush(palette.OnSurface);
        var mutedBrush = new SolidColorBrush(palette.Outline);
        if (maps.Count == 0)
        {
            RightStarMapHintText.Text = "还没有星图";
            return;
        }

        RightStarMapHintText.Text = $"共 {maps.Count} 张星图";
        foreach (var map in maps)
        {
            var panel = new StackPanel { Spacing = 2 };
            panel.Children.Add(new TextBlock
            {
                Text = map.Title,
                FontSize = 14,
                FontWeight = FontWeights.SemiBold,
                Foreground = titleBrush,
                TextWrapping = TextWrapping.Wrap,
            });
            var date = DisplayFormat.EditedAt(map.UpdatedAt);
            if (date.Length > 0)
            {
                panel.Children.Add(new TextBlock
                {
                    Text = date,
                    FontSize = 11,
                    Foreground = mutedBrush,
                });
            }

            RightStarMapListPanel.Children.Add(panel);
        }
    }

    private void UpdateProjectPanel()
    {
        var snapshot = _snapshot;
        if (snapshot is null)
        {
            RightProjectTitleText.Text = "—";
            RightProjectStatsText.Text = "—";
            RightProjectWordsText.Text = "—";
            RightProjectChapterText.Text = "—";
            return;
        }

        RightProjectTitleText.Text = snapshot.Project.Title;
        RightProjectStatsText.Text =
            $"{DisplayFormat.Number((ulong)snapshot.Stats.VolumeCount)} 卷 · {DisplayFormat.Number((ulong)snapshot.Stats.ChapterCount)} 章";
        RightProjectWordsText.Text = $"总字数：{DisplayFormat.Number((ulong)snapshot.Stats.TotalWordCount)} 字";
        RightProjectChapterText.Text = _activeChapter is null
            ? "当前：未打开章节"
            : $"当前：{_activeChapter.VolumeTitle} / {_activeChapter.ChapterTitle}";
    }

    private void UpdateSessionPanel()
    {
        if (_activeChapter is null)
        {
            RightSessionChapterText.Text = "未打开章节";
            RightSessionWordCountText.Text = "已保存字数：—";
            RightSessionCharCountText.Text = "当前字符：—";
            RightSessionStateText.Text = "保存状态：—";
            RightSessionUpdatedText.Text = "更新时间：—";
            RightSessionVersionText.Text = "版本：—";
            return;
        }

        RightSessionChapterText.Text = $"{_activeChapter.VolumeTitle} / {_activeChapter.ChapterTitle}";
        RightSessionWordCountText.Text = $"已保存字数：{DisplayFormat.Number(_wordCount)} 字";
        RightSessionCharCountText.Text =
            $"当前字符：{DisplayFormat.Number((ulong)(ContentBox.Text?.Length ?? 0))}";
        RightSessionStateText.Text = $"保存状态：{_saveState}";
        var updated = DisplayFormat.EditedAt(_activeUpdatedAt);
        RightSessionUpdatedText.Text = "更新时间：" + (updated.Length > 0 ? updated : "—");
        RightSessionVersionText.Text = _version is null
            ? "版本：—"
            : $"版本：{_version.ObjectGeneration} · r{_version.Revision}";
    }

    private void UpdateStatusBar()
    {
        var palette = AppState.Instance.CurrentTheme.Palette;
        if (_activeChapter is null)
        {
            WordCountText.Text = "已保存 — 字";
            CharCountText.Text = string.Empty;
            SavedStateText.Text = "未打开章节";
            SavedStateText.Foreground = new SolidColorBrush(palette.Outline);
        }
        else
        {
            WordCountText.Text = $"已保存 {DisplayFormat.Number(_wordCount)} 字";
            CharCountText.Text = $"当前 {DisplayFormat.Number((ulong)(ContentBox.Text?.Length ?? 0))} 字符";
            SavedStateText.Text = _saveState;
            SavedStateText.Foreground = _saveState switch
            {
                "已保存" => new SolidColorBrush(palette.Success),
                "保存失败" => new SolidColorBrush(palette.Error),
                _ => new SolidColorBrush(palette.OnSurfaceVariant),
            };
        }

        SaveProgressBar.Visibility = _activeChapter is not null && _saveState == "保存中…"
            ? Visibility.Visible
            : Visibility.Collapsed;
        SaveProgressBar.IsIndeterminate = true;
        SaveButton.IsEnabled = _activeChapter is not null && _saveState != "保存中…";
        ClockText.Text = DisplayFormat.TimeOfDay(DateTimeOffset.Now);
        UpdateSessionPanel();
    }

    private void OnClockTimerTick(object? sender, object e)
    {
        ClockText.Text = DisplayFormat.TimeOfDay(DateTimeOffset.Now);
    }

    // ── 导航事件 / 对话框 ──

    private async void OnBackClick(object sender, RoutedEventArgs e)
    {
        if (_leaving)
        {
            return;
        }

        _leaving = true;
        try
        {
            var saved = await SaveBeforeLeaveAsync();
            if (saved)
            {
                BackRequested?.Invoke();
            }
        }
        finally
        {
            _leaving = false;
        }
    }

    private void OnSyncClick(object sender, RoutedEventArgs e) => SyncRequested?.Invoke();
    private void OnSearchClick(object sender, RoutedEventArgs e) => SearchRequested?.Invoke();
    private void OnSettingsClick(object sender, RoutedEventArgs e) => SettingsRequested?.Invoke();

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
