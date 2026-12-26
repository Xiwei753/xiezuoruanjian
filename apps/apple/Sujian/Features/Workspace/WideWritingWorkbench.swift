import SwiftUI

private enum WideWritingTool: String, CaseIterable, Identifiable {
    case project
    case session

    var id: String { rawValue }

    var title: String {
        switch self {
        case .project: return "作品"
        case .session: return "会话"
        }
    }
}

/// 宽屏写作工作台：对应鸿蒙 WideWritingWorkbench 的整页骨架。
/// 顶部贯通工具条 + 左章节树/收起把手 + 中间正文纸面/底部状态 + 右侧工具面板与工具轨。
struct WideWritingWorkbench: View {
    @EnvironmentObject private var app: AppModel
    @Environment(\.appTheme) private var theme

    let project: ProjectRef
    @ObservedObject var workspace: WorkspaceStore
    let onBack: () -> Void
    let onOpenSettings: () -> Void

    @StateObject private var editorModel = EditorModel()
    @State private var expandedVolumeIds: Set<String> = []
    @State private var selectedChapter: ChapterRef?
    @State private var prompt: NamePromptRequest?
    @State private var deleteTarget: WorkspaceDeleteTarget?

    @State private var leftPaneCollapsed = false
    @State private var rightPaneCollapsed = false
    @State private var toolRailHidden = false
    @State private var selectedTool: WideWritingTool = .project

    private var deleteAlertBinding: Binding<Bool> {
        Binding(
            get: { deleteTarget != nil },
            set: { newValue in
                if !newValue { deleteTarget = nil }
            }
        )
    }

    private var chapterCount: Int {
        if let stats = workspace.snapshot?.stats {
            return Int(stats.chapterCount)
        }
        return workspace.sections.reduce(0) { $0 + $1.chapters.count }
    }

    private var projectTitle: String {
        workspace.snapshot?.project.title ?? project.title
    }

    var body: some View {
        ZStack(alignment: .bottomTrailing) {
            VStack(spacing: 0) {
                toolbar
                columns
            }
            if toolRailHidden {
                Button {
                    withAnimation(.easeInOut(duration: 0.18)) {
                        toolRailHidden = false
                    }
                } label: {
                    Image(systemName: "chevron.left")
                        .font(.system(size: 14, weight: .semibold))
                        .foregroundStyle(theme.palette.onSurfaceVariant)
                        .frame(width: 32, height: 32)
                        .background(
                            Circle()
                                .fill(theme.palette.surfaceContainerLow)
                        )
                        .overlay(
                            Circle()
                                .stroke(theme.palette.outlineVariant.opacity(0.45), lineWidth: 1)
                        )
                }
                .buttonStyle(.plain)
                .accessibilityLabel("显示右侧工具栏")
                .padding(.trailing, 8)
                .padding(.bottom, 8)
            }
        }
        .background(theme.palette.background.ignoresSafeArea())
        .task(id: project.id) {
            await loadWorkspace()
        }
        .sheet(item: $prompt) { request in
            NameEntrySheet(request: request)
        }
        .alert(deleteTarget?.alertTitle ?? "删除", isPresented: deleteAlertBinding) {
            Button("删除", role: .destructive) {
                performDelete()
            }
            Button("取消", role: .cancel) {
                deleteTarget = nil
            }
        } message: {
            Text(deleteTarget?.alertMessage ?? "")
        }
    }

    // MARK: - 顶部工具条

    private var toolbar: some View {
        HStack(spacing: 8) {
            Button(action: leaveWorkbench) {
                Image(systemName: "chevron.left")
                    .font(.system(size: 17, weight: .semibold))
                    .foregroundStyle(theme.palette.onSurface)
                    .frame(width: 36, height: 36)
                    .background(
                        Circle()
                            .fill(theme.palette.surfaceContainer)
                    )
            }
            .buttonStyle(.plain)
            .accessibilityLabel("返回作品")

            Spacer(minLength: 8)

            WideEditorStepper(
                title: "字号",
                valueText: fontSizeValueText,
                onMinus: { adjustFontSize(by: -fontSizeStep) },
                onPlus: { adjustFontSize(by: fontSizeStep) }
            )
            WideEditorStepper(
                title: "行距",
                valueText: lineSpacingValueText,
                onMinus: { adjustLineSpacing(by: -lineSpacingStep) },
                onPlus: { adjustLineSpacing(by: lineSpacingStep) }
            )

            Spacer(minLength: 8)

            Button {
                Task { await editorModel.save(manual: true) }
            } label: {
                if editorModel.isSaving {
                    ProgressView()
                        .controlSize(.small)
                } else {
                    Text("保存")
                        .font(.system(size: 13, weight: .medium))
                }
            }
            .buttonStyle(.borderedProminent)
            .tint(theme.palette.primary)
            .disabled(editorModel.isSaving || !editorModel.hasUnsavedChanges || editorModel.loadFailed)
            .accessibilityLabel("保存")

            Button(action: onOpenSettings) {
                Image(systemName: "gearshape")
                    .font(.system(size: 16, weight: .medium))
                    .foregroundStyle(theme.palette.onSurface)
                    .frame(width: 36, height: 36)
                    .background(
                        Circle()
                            .fill(theme.palette.surfaceContainer)
                    )
            }
            .buttonStyle(.plain)
            .accessibilityLabel("设置")
        }
        .padding(.horizontal, 16)
        .frame(height: DesignTokens.wideTopBarHeight)
        .background(theme.palette.surfaceContainerLow)
        .overlay(alignment: .bottom) {
            Rectangle()
                .fill(theme.palette.outlineVariant.opacity(0.35))
                .frame(height: 1)
        }
    }

    private var fontSizeSetting: Double {
        Double(app.settings?.editorFontSize ?? 16)
    }

    private var lineSpacingSetting: Double {
        Double(app.settings?.editorLineSpacingMultiplier ?? 1.5)
    }

    private var fontSizeValueText: String {
        "\(Int(fontSizeSetting.rounded()))"
    }

    private var lineSpacingValueText: String {
        String(format: "%.2fx", lineSpacingSetting)
    }

    private var fontSizeStep: Double {
        max(Double(app.ranges?.fontSize?.step ?? 1), 0.5)
    }

    private var lineSpacingStep: Double {
        max(Double(app.ranges?.lineSpacing?.step ?? 0.25), 0.05)
    }

    private func adjustFontSize(by delta: Double) {
        let range = app.ranges?.fontSize
        let lower = Double(range?.min ?? 12)
        let upper = max(lower, Double(range?.max ?? 32))
        let next = min(upper, max(lower, fontSizeSetting + delta))
        app.updateSettings { $0.editorFontSize = Float(next) }
    }

    private func adjustLineSpacing(by delta: Double) {
        let range = app.ranges?.lineSpacing
        let lower = Double(range?.min ?? 1.0)
        let upper = max(lower, Double(range?.max ?? 3.0))
        let next = min(upper, max(lower, lineSpacingSetting + delta))
        app.updateSettings { $0.editorLineSpacingMultiplier = Float(next) }
    }

    // MARK: - 三栏

    private var columns: some View {
        HStack(spacing: 0) {
            if leftPaneCollapsed {
                WidePaneToggle(systemImage: "chevron.right", accessibilityLabel: "展开章节树") {
                    withAnimation(.easeInOut(duration: 0.18)) {
                        leftPaneCollapsed = false
                    }
                }
            } else {
                chapterSidebar
                    .frame(width: DesignTokens.wideSidebarWidth)
                WidePaneToggle(systemImage: "chevron.left", accessibilityLabel: "收起章节树") {
                    withAnimation(.easeInOut(duration: 0.18)) {
                        leftPaneCollapsed = true
                    }
                }
            }

            editorColumn
                .frame(maxWidth: .infinity, maxHeight: .infinity)

            if !toolRailHidden {
                if rightPaneCollapsed {
                    WidePaneToggle(systemImage: "chevron.left", accessibilityLabel: "展开工具面板") {
                        withAnimation(.easeInOut(duration: 0.18)) {
                            rightPaneCollapsed = false
                        }
                    }
                } else {
                    WidePaneToggle(systemImage: "chevron.right", accessibilityLabel: "收起工具面板") {
                        withAnimation(.easeInOut(duration: 0.18)) {
                            rightPaneCollapsed = true
                        }
                    }
                    toolPanel
                        .frame(width: DesignTokens.wideToolPanelWidth)
                }
                toolRail
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }

    // MARK: - 左章节树

    private var chapterSidebar: some View {
        VStack(spacing: 0) {
            HStack(spacing: 8) {
                VStack(alignment: .leading, spacing: 3) {
                    Text(projectTitle)
                        .font(.system(size: 15, weight: .bold, design: .serif))
                        .foregroundStyle(theme.palette.onSurface)
                        .lineLimit(1)
                    Text("\(chapterCount) 章")
                        .font(.system(size: 11))
                        .foregroundStyle(theme.palette.onSurfaceVariant)
                }
                Spacer(minLength: 8)
                Button {
                    prompt = makeCreateVolumeRequest()
                } label: {
                    Image(systemName: "plus")
                        .font(.system(size: 16, weight: .medium))
                        .foregroundStyle(theme.palette.onSurface)
                        .frame(width: 32, height: 32)
                        .background(
                            Circle()
                                .fill(theme.palette.surfaceContainer)
                        )
                }
                .buttonStyle(.plain)
                .accessibilityLabel("新建卷")
            }
            .padding(.leading, 16)
            .padding(.trailing, 12)
            .frame(height: 64)

            Rectangle()
                .fill(theme.palette.outlineVariant.opacity(0.35))
                .frame(height: 1)

            if let error = workspace.errorMessage {
                ErrorBanner(message: error, retryTitle: "重试") {
                    guard let core = app.core else { return }
                    Task { @MainActor in await workspace.refresh(core: core) }
                }
                .padding(.horizontal, 12)
                .padding(.top, 10)
            }

            if workspace.isLoading && workspace.snapshot == nil {
                Spacer()
                ProgressView("正在读取目录…")
                Spacer()
            } else if workspace.snapshot != nil && workspace.sections.isEmpty {
                Spacer()
                EmptyStateView(
                    systemImage: "folder.badge.plus",
                    title: "还没有卷",
                    message: "先创建一卷，再添加章节。",
                    actionTitle: "新建卷",
                    action: { prompt = makeCreateVolumeRequest() }
                )
                Spacer()
            } else if workspace.snapshot != nil {
                ScrollView {
                    VStack(spacing: 2) {
                        ForEach(workspace.sections) { section in
                            volumeSection(section)
                        }
                    }
                    .padding(.vertical, 8)
                }
            } else {
                Spacer()
            }
        }
        .frame(maxHeight: .infinity)
        .background(theme.palette.surfaceContainerLow)
    }

    private func volumeSection(_ section: VolumeSection) -> some View {
        let isExpanded = expandedVolumeIds.contains(section.id)
        return VStack(spacing: 0) {
            HStack(spacing: 2) {
                Button {
                    toggleVolume(section.id)
                } label: {
                    HStack(spacing: 6) {
                        Image(systemName: isExpanded ? "chevron.down" : "chevron.right")
                            .font(.system(size: 10, weight: .semibold))
                            .foregroundStyle(theme.palette.onSurfaceVariant)
                            .frame(width: 14)
                        Text(section.volume.title)
                            .font(.system(size: 14, weight: .medium))
                            .foregroundStyle(theme.palette.onSurface)
                            .lineLimit(1)
                        Spacer(minLength: 0)
                    }
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)

                Text("\(section.chapters.count)")
                    .font(.system(size: 11))
                    .foregroundStyle(theme.palette.onSurfaceVariant)
                    .padding(.trailing, 6)

                Button {
                    prompt = makeCreateChapterRequest(section.volume)
                } label: {
                    Image(systemName: "plus")
                        .font(.system(size: 13, weight: .medium))
                        .foregroundStyle(theme.palette.onSurfaceVariant)
                        .frame(width: 28, height: 28)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("新建章节")

                Menu {
                    Button {
                        prompt = makeRenameVolumeRequest(section.volume)
                    } label: {
                        Label("重命名卷", systemImage: "pencil")
                    }
                    Button(role: .destructive) {
                        deleteTarget = .volume(section.volume)
                    } label: {
                        Label("删除卷", systemImage: "trash")
                    }
                } label: {
                    Image(systemName: "ellipsis")
                        .font(.system(size: 13, weight: .semibold))
                        .foregroundStyle(theme.palette.onSurfaceVariant)
                        .frame(width: 28, height: 28)
                        .contentShape(Rectangle())
                }
                .accessibilityLabel("卷操作")
            }
            .padding(.leading, 12)
            .padding(.trailing, 6)
            .frame(height: 40)
            .overlay(alignment: .bottom) {
                Rectangle()
                    .fill(theme.palette.outlineVariant.opacity(0.22))
                    .frame(height: 1)
            }

            if isExpanded {
                if section.chapters.isEmpty {
                    Text("本卷还没有章节")
                        .font(.system(size: 12))
                        .foregroundStyle(theme.palette.onSurfaceVariant)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(.leading, 36)
                        .padding(.vertical, 8)
                } else {
                    VStack(spacing: 2) {
                        ForEach(section.chapters, id: \.id) { chapter in
                            chapterRow(volume: section.volume, chapter: chapter)
                        }
                    }
                    .padding(.horizontal, 4)
                    .padding(.bottom, 6)
                }
            }
        }
    }

    private func chapterRow(volume: VolumeDto, chapter: ChapterMetaDto) -> some View {
        let ref = makeChapterRef(volume: volume, chapter: chapter)
        let isSelected = selectedChapter?.id == ref.id
        return HStack(spacing: 0) {
            Button {
                selectChapter(ref)
            } label: {
                HStack(spacing: 8) {
                    RoundedRectangle(cornerRadius: 2, style: .continuous)
                        .fill(isSelected ? theme.palette.primary : Color.clear)
                        .frame(width: 3, height: 18)
                    Text(chapter.title)
                        .font(.system(size: 14, weight: isSelected ? .medium : .regular))
                        .foregroundStyle(theme.palette.onSurface)
                        .lineLimit(1)
                    Spacer(minLength: 4)
                    Text("\(chapter.wordCount)")
                        .font(.system(size: 11))
                        .foregroundStyle(theme.palette.onSurfaceVariant)
                }
                .padding(.leading, 4)
                .padding(.trailing, 4)
                .frame(maxWidth: .infinity)
                .frame(height: 36)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)

            Menu {
                Button {
                    prompt = makeRenameChapterRequest(volume: volume, chapter: chapter)
                } label: {
                    Label("重命名章节", systemImage: "pencil")
                }
                Button(role: .destructive) {
                    deleteTarget = .chapter(volumeId: volume.id, chapter: chapter)
                } label: {
                    Label("删除章节", systemImage: "trash")
                }
            } label: {
                Image(systemName: "ellipsis")
                    .font(.system(size: 12, weight: .semibold))
                    .foregroundStyle(theme.palette.onSurfaceVariant)
                    .frame(width: 28, height: 28)
                    .contentShape(Rectangle())
            }
            .accessibilityLabel("章节操作")
        }
        .padding(.leading, 10)
        .padding(.trailing, 6)
        .background(
            RoundedRectangle(cornerRadius: DesignTokens.radiusSm, style: .continuous)
                .fill(isSelected ? theme.palette.secondaryContainer : Color.clear)
        )
    }

    // MARK: - 中间纸面

    private var editorColumn: some View {
        Group {
            if let chapter = selectedChapter {
                EditorSurface(ref: chapter, presentation: .wide, model: editorModel)
            } else if workspace.isLoading && workspace.snapshot == nil {
                ProgressView("正在读取目录…")
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
            } else if let snapshot = workspace.snapshot {
                VStack(spacing: 14) {
                    Image(systemName: snapshot.volumes.isEmpty ? "folder.badge.plus" : "doc.text")
                        .font(.system(size: 38, weight: .regular))
                        .foregroundStyle(theme.palette.outline)
                    Text(snapshot.volumes.isEmpty ? "先创建一卷" : "选择章节开始写作")
                        .font(.system(size: 22, weight: .semibold, design: .serif))
                        .foregroundStyle(theme.palette.onSurface)
                    Text(snapshot.volumes.isEmpty
                        ? "宽屏工作台会在这里直接打开编辑器。先建一卷，再添加第一章。"
                        : "从左侧目录选择章节，或新建一章开始写作。")
                        .font(.system(size: 14))
                        .multilineTextAlignment(.center)
                        .foregroundStyle(theme.palette.onSurfaceVariant)
                        .frame(maxWidth: 380)
                    Button(snapshot.volumes.isEmpty ? "新建卷" : "新建章节") {
                        if snapshot.volumes.isEmpty {
                            prompt = makeCreateVolumeRequest()
                        } else if let first = snapshot.volumes.first {
                            prompt = makeCreateChapterRequest(first.volume)
                        }
                    }
                    .buttonStyle(.borderedProminent)
                    .tint(theme.palette.primary)
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .padding(DesignTokens.pagePaddingWide)
            } else {
                Color.clear
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(theme.palette.surfaceContainerLowest)
        .clipShape(RoundedRectangle(cornerRadius: DesignTokens.radiusLg, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: DesignTokens.radiusLg, style: .continuous)
                .stroke(theme.palette.outlineVariant.opacity(0.3), lineWidth: 1)
        )
        .shadow(color: Color.black.opacity(0.08), radius: 6, x: 0, y: 2)
    }

    // MARK: - 右侧工具面板与工具轨

    private var toolPanel: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                Text(selectedTool.title)
                    .font(.system(size: 16, weight: .semibold, design: .serif))
                    .foregroundStyle(theme.palette.onSurface)
                Divider().overlay(theme.palette.outlineVariant.opacity(0.35))
                switch selectedTool {
                case .project:
                    projectPanel
                case .session:
                    sessionPanel
                }
            }
            .padding(16)
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .frame(maxHeight: .infinity)
        .background(theme.palette.surfaceContainerLowest)
    }

    @ViewBuilder
    private var projectPanel: some View {
        infoRow("作品", projectTitle)
        if let stats = workspace.snapshot?.stats {
            infoRow("总字数", "\(DisplayFormatters.compactNumber(stats.totalWordCount)) 字")
            infoRow("卷 / 章", "\(stats.volumeCount) 卷 · \(stats.chapterCount) 章")
        }
        Divider().overlay(theme.palette.outlineVariant.opacity(0.35))
        if let selectedChapter {
            infoRow("当前章节", selectedChapter.chapterTitle)
            if let meta = chapterMeta(for: selectedChapter) {
                infoRow("章节字数", "\(meta.wordCount) 字")
            }
            infoRow("所在卷", selectedChapter.volumeTitle)
        } else {
            Text("从左侧章节树选择章节开始写作。")
                .font(.system(size: 12))
                .foregroundStyle(theme.palette.onSurfaceVariant)
        }
    }

    @ViewBuilder
    private var sessionPanel: some View {
        if let selectedChapter {
            infoRow("当前章节", selectedChapter.chapterTitle)
            infoRow("已保存字数", "\(DisplayFormatters.compactNumber(editorModel.wordCount)) 字")
            infoRow("当前字符数", "\(editorModel.characterCount)")
            infoRow("保存状态", editorModel.statusText)
            if let updatedAt = editorModel.meta?.updatedAt {
                let formatted = WideCoverMetrics.formatEditedAt(isoString: updatedAt)
                if !formatted.isEmpty {
                    infoRow("最近更新", formatted)
                }
            }
        } else {
            Text("打开章节后这里显示本次写作会话状态。")
                .font(.system(size: 12))
                .foregroundStyle(theme.palette.onSurfaceVariant)
        }
    }

    private func infoRow(_ title: String, _ value: String) -> some View {
        VStack(alignment: .leading, spacing: 3) {
            Text(title)
                .font(.system(size: 11))
                .foregroundStyle(theme.palette.onSurfaceVariant)
            Text(value)
                .font(.system(size: 14, weight: .medium))
                .foregroundStyle(theme.palette.onSurface)
                .fixedSize(horizontal: false, vertical: true)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private var toolRail: some View {
        VStack(spacing: 4) {
            ForEach(WideWritingTool.allCases) { tool in
                Button {
                    selectedTool = tool
                    if rightPaneCollapsed {
                        withAnimation(.easeInOut(duration: 0.18)) {
                            rightPaneCollapsed = false
                        }
                    }
                } label: {
                    Text(tool.title)
                        .font(.system(size: 11, weight: selectedTool == tool ? .bold : .regular))
                        .foregroundStyle(theme.palette.onSurface)
                        .frame(maxWidth: .infinity)
                        .frame(height: 52)
                        .background(
                            RoundedRectangle(cornerRadius: DesignTokens.radiusSm, style: .continuous)
                                .fill(selectedTool == tool ? theme.palette.secondaryContainer : Color.clear)
                        )
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel(tool.title)
            }
            Spacer()
            Button {
                withAnimation(.easeInOut(duration: 0.18)) {
                    toolRailHidden = true
                }
            } label: {
                Image(systemName: "chevron.right")
                    .font(.system(size: 13, weight: .semibold))
                    .foregroundStyle(theme.palette.onSurfaceVariant)
                    .frame(width: 32, height: 32)
                    .background(
                        Circle()
                            .fill(theme.palette.surfaceContainer)
                    )
            }
            .buttonStyle(.plain)
            .accessibilityLabel("隐藏右侧工具栏")
        }
        .padding(.vertical, 8)
        .padding(.horizontal, 4)
        .frame(width: DesignTokens.wideToolRailWidth)
        .frame(maxHeight: .infinity)
        .background(theme.palette.surfaceContainerLow)
        .overlay(alignment: .leading) {
            Rectangle()
                .fill(theme.palette.outlineVariant.opacity(0.35))
                .frame(width: 1)
        }
    }

    private func chapterMeta(for ref: ChapterRef) -> ChapterMetaDto? {
        workspace.sections
            .first(where: { $0.id == ref.volumeId })?
            .chapters
            .first(where: { $0.id == ref.chapterId })
    }

    // MARK: - 章节加载与保存

    private func loadWorkspace() async {
        guard let core = app.core else { return }
        let loaded = await workspace.load(core: core, projectId: project.id)
        guard loaded else { return }
        expandedVolumeIds = Set(workspace.sections.map(\.id))
        if selectedChapter == nil, let first = workspace.firstChapter {
            selectedChapter = makeChapterRef(volume: first.volume, chapter: first.chapter)
        } else {
            syncSelectedChapter()
        }
    }

    private func leaveWorkbench() {
        Task { @MainActor in
            await editorModel.saveOnExit()
            onBack()
        }
    }

    private func selectChapter(_ ref: ChapterRef) {
        guard selectedChapter?.id != ref.id else { return }
        Task { @MainActor in
            await editorModel.saveOnExit()
            selectedChapter = ref
        }
    }

    private func makeChapterRef(volume: VolumeDto, chapter: ChapterMetaDto) -> ChapterRef {
        ChapterRef(
            projectId: project.id,
            projectTitle: projectTitle,
            volumeId: volume.id,
            volumeTitle: volume.title,
            chapterId: chapter.id,
            chapterTitle: chapter.title
        )
    }

    private func syncSelectedChapter() {
        guard let current = selectedChapter, let snapshot = workspace.snapshot else {
            return
        }
        for entry in snapshot.volumes where entry.volume.id == current.volumeId {
            if let chapter = entry.chapters.first(where: { $0.id == current.chapterId }) {
                selectedChapter = makeChapterRef(volume: entry.volume, chapter: chapter)
                return
            }
        }
        selectedChapter = workspace.firstChapter.map {
            makeChapterRef(volume: $0.volume, chapter: $0.chapter)
        }
    }

    private func toggleVolume(_ volumeId: String) {
        if expandedVolumeIds.contains(volumeId) {
            expandedVolumeIds.remove(volumeId)
        } else {
            expandedVolumeIds.insert(volumeId)
        }
    }

    private func performDelete() {
        guard let target = deleteTarget, let core = app.core else {
            deleteTarget = nil
            return
        }
        deleteTarget = nil
        Task { @MainActor in
            switch target {
            case .volume(let volume):
                if await workspace.deleteVolume(core: core, volumeId: volume.id) {
                    expandedVolumeIds.remove(volume.id)
                    syncSelectedChapter()
                }
            case .chapter(let volumeId, let chapter):
                if await workspace.deleteChapter(core: core, volumeId: volumeId, chapterId: chapter.id) {
                    syncSelectedChapter()
                }
            }
        }
    }

    private func makeCreateVolumeRequest() -> NamePromptRequest {
        NamePromptRequest(
            title: "新建卷",
            placeholder: "卷名",
            initialValue: "",
            confirmTitle: "创建"
        ) { title in
            guard let core = app.core else { return }
            let before = Set(workspace.sections.map(\.id))
            Task { @MainActor in
                if await workspace.createVolume(core: core, title: title) {
                    let created = Set(workspace.sections.map(\.id)).subtracting(before)
                    expandedVolumeIds.formUnion(created)
                }
            }
        }
    }

    private func makeRenameVolumeRequest(_ volume: VolumeDto) -> NamePromptRequest {
        NamePromptRequest(
            title: "重命名卷",
            placeholder: "卷名",
            initialValue: volume.title,
            confirmTitle: "保存"
        ) { title in
            guard let core = app.core else { return }
            Task { @MainActor in
                if await workspace.renameVolume(core: core, volumeId: volume.id, newTitle: title) {
                    syncSelectedChapter()
                }
            }
        }
    }

    private func makeCreateChapterRequest(_ volume: VolumeDto) -> NamePromptRequest {
        NamePromptRequest(
            title: "新建章节",
            placeholder: "章节名",
            initialValue: "",
            confirmTitle: "创建"
        ) { title in
            guard let core = app.core else { return }
            let beforeChapters = Set(workspace.sections.flatMap { $0.chapters.map(\.id) })
            Task { @MainActor in
                if await workspace.createChapter(core: core, volumeId: volume.id, title: title) {
                    expandedVolumeIds.insert(volume.id)
                    let created = Set(workspace.sections.flatMap { $0.chapters.map(\.id) }).subtracting(beforeChapters)
                    if let newId = created.first,
                       let entry = workspace.snapshot?.volumes.first(where: { $0.volume.id == volume.id }),
                       let chapter = entry.chapters.first(where: { $0.id == newId }) {
                        selectChapter(makeChapterRef(volume: entry.volume, chapter: chapter))
                    }
                }
            }
        }
    }

    private func makeRenameChapterRequest(volume: VolumeDto, chapter: ChapterMetaDto) -> NamePromptRequest {
        NamePromptRequest(
            title: "重命名章节",
            placeholder: "章节名",
            initialValue: chapter.title,
            confirmTitle: "保存"
        ) { title in
            guard let core = app.core else { return }
            Task { @MainActor in
                if await workspace.renameChapter(
                    core: core,
                    volumeId: volume.id,
                    chapterId: chapter.id,
                    newTitle: title
                ) {
                    syncSelectedChapter()
                }
            }
        }
    }
}

private struct WideEditorStepper: View {
    @Environment(\.appTheme) private var theme
    let title: String
    let valueText: String
    let onMinus: () -> Void
    let onPlus: () -> Void

    var body: some View {
        HStack(spacing: 4) {
            Text(title)
                .font(.system(size: 12))
                .foregroundStyle(theme.palette.onSurfaceVariant)
            Button(action: onMinus) {
                Text("−")
                    .font(.system(size: 15, weight: .medium))
                    .foregroundStyle(theme.palette.onSurface)
                    .frame(width: 24, height: 24)
                    .background(
                        Circle()
                            .fill(theme.palette.surfaceContainer)
                    )
            }
            .buttonStyle(.plain)
            .accessibilityLabel("减小\(title)")

            Text(valueText)
                .font(.system(size: 12, weight: .medium))
                .foregroundStyle(theme.palette.onSurface)
                .monospacedDigit()
                .frame(minWidth: 38)

            Button(action: onPlus) {
                Text("+")
                    .font(.system(size: 15, weight: .medium))
                    .foregroundStyle(theme.palette.onSurface)
                    .frame(width: 24, height: 24)
                    .background(
                        Circle()
                            .fill(theme.palette.surfaceContainer)
                    )
            }
            .buttonStyle(.plain)
            .accessibilityLabel("增大\(title)")
        }
        .padding(.horizontal, 8)
        .frame(height: 32)
        .background(
            Capsule(style: .continuous)
                .fill(theme.palette.surfaceContainerLowest.opacity(0.5))
        )
    }
}

private struct WidePaneToggle: View {
    @Environment(\.appTheme) private var theme
    let systemImage: String
    let accessibilityLabel: String
    let action: () -> Void

    var body: some View {
        ZStack {
            Rectangle()
                .fill(theme.palette.outlineVariant.opacity(0.35))
                .frame(width: 1)
            Button(action: action) {
                Image(systemName: systemImage)
                    .font(.system(size: 11, weight: .semibold))
                    .foregroundStyle(theme.palette.onSurfaceVariant)
                    .frame(width: 26, height: 44)
                    .background(
                        RoundedRectangle(cornerRadius: 13, style: .continuous)
                            .fill(theme.palette.surfaceContainer)
                    )
                    .overlay(
                        RoundedRectangle(cornerRadius: 13, style: .continuous)
                            .stroke(theme.palette.outlineVariant.opacity(0.45), lineWidth: 1)
                    )
            }
            .buttonStyle(.plain)
            .accessibilityLabel(accessibilityLabel)
        }
        .frame(width: 20)
        .frame(maxHeight: .infinity)
    }
}
