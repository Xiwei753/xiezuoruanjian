import SwiftUI

/// 宽屏写作工作台：左侧作品目录栏直接管理卷章，右侧同屏编辑正文。
/// 与窄屏“作品列表 → 工作区 → 编辑器”的导航逻辑相互独立。
struct WideWritingWorkbench: View {
    @EnvironmentObject private var app: AppModel
    @Environment(\.appTheme) private var theme

    let project: ProjectRef
    @ObservedObject var workspace: WorkspaceStore
    let onBack: () -> Void

    @State private var expandedVolumeIds: Set<String> = []
    @State private var selectedChapter: ChapterRef?
    @State private var prompt: NamePromptRequest?
    @State private var deleteTarget: WorkspaceDeleteTarget?

    private var deleteAlertBinding: Binding<Bool> {
        Binding(
            get: { deleteTarget != nil },
            set: { newValue in
                if !newValue { deleteTarget = nil }
            }
        )
    }

    var body: some View {
        HStack(spacing: 0) {
            sidebar
                .frame(width: DesignTokens.wideSidebarWidth)
            Rectangle()
                .fill(theme.palette.outlineVariant.opacity(0.35))
                .frame(width: 1)
            editorArea
                .frame(maxWidth: .infinity, maxHeight: .infinity)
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

    // MARK: - 左栏

    private var sidebar: some View {
        VStack(spacing: 0) {
            VStack(alignment: .leading, spacing: 10) {
                Button(action: onBack) {
                    HStack(spacing: 4) {
                        Image(systemName: "chevron.left")
                            .font(.system(size: 12, weight: .semibold))
                        Text("作品")
                            .font(.system(size: 13, weight: .medium))
                    }
                    .foregroundStyle(theme.palette.onSurfaceVariant)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("返回作品")

                Text(workspace.snapshot?.project.title ?? project.title)
                    .font(.system(size: 22, weight: .semibold, design: .serif))
                    .foregroundStyle(theme.palette.onBackground)
                    .lineLimit(2)
                    .multilineTextAlignment(.leading)

                if let stats = workspace.snapshot?.stats {
                    Text("\(DisplayFormatters.compactNumber(stats.totalWordCount)) 字 · \(stats.volumeCount) 卷 · \(stats.chapterCount) 章")
                        .font(.system(size: 12))
                        .foregroundStyle(theme.palette.onSurfaceVariant)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(18)

            Divider().overlay(theme.palette.outlineVariant.opacity(0.35))

            if let error = workspace.errorMessage {
                ErrorBanner(message: error, retryTitle: "重试") {
                    guard let core = app.core else { return }
                    Task { @MainActor in
                        await workspace.refresh(core: core)
                    }
                }
                .padding(.horizontal, 12)
                .padding(.top, 10)
            }

            if workspace.isLoading && workspace.snapshot == nil {
                Spacer()
                ProgressView("正在读取目录…")
                Spacer()
            } else if workspace.snapshot != nil {
                ScrollView {
                    VStack(spacing: 8) {
                        if workspace.sections.isEmpty {
                            VStack(spacing: 10) {
                                Text("还没有卷")
                                    .font(.system(size: 14, weight: .medium))
                                    .foregroundStyle(theme.palette.onSurface)
                                Text("先创建一卷，再添加章节。")
                                    .font(.system(size: 12))
                                    .foregroundStyle(theme.palette.onSurfaceVariant)
                                Button("新建卷") {
                                    prompt = makeCreateVolumeRequest()
                                }
                                .buttonStyle(.bordered)
                                .tint(theme.palette.primary)
                            }
                            .padding(.top, 28)
                            .frame(maxWidth: .infinity)
                        } else {
                            ForEach(workspace.sections) { section in
                                sidebarVolume(section)
                            }
                        }
                    }
                    .padding(12)
                }

                Divider().overlay(theme.palette.outlineVariant.opacity(0.35))

                HStack {
                    Button {
                        prompt = makeCreateVolumeRequest()
                    } label: {
                        Label("新建卷", systemImage: "folder.badge.plus")
                    }
                    .buttonStyle(.plain)
                    .font(.system(size: 13, weight: .medium))
                    .foregroundStyle(theme.palette.primary)
                    Spacer()
                }
                .padding(.horizontal, 16)
                .padding(.vertical, 12)
            } else {
                Spacer()
            }
        }
        .background(theme.palette.surfaceContainerLow)
    }

    private func sidebarVolume(_ section: VolumeSection) -> some View {
        let isExpanded = expandedVolumeIds.contains(section.id)
        let volumeWordCount = section.chapters.reduce(UInt64(0)) { $0 + UInt64($1.wordCount) }
        return VStack(spacing: 0) {
            HStack(spacing: 6) {
                Button {
                    if isExpanded {
                        expandedVolumeIds.remove(section.id)
                    } else {
                        expandedVolumeIds.insert(section.id)
                    }
                } label: {
                    HStack(spacing: 6) {
                        Image(systemName: isExpanded ? "chevron.down" : "chevron.right")
                            .font(.system(size: 10, weight: .semibold))
                            .foregroundStyle(theme.palette.onSurfaceVariant)
                            .frame(width: 12)
                        VStack(alignment: .leading, spacing: 2) {
                            Text(section.volume.title)
                                .font(.system(size: 14, weight: .semibold))
                                .foregroundStyle(theme.palette.onSurface)
                                .lineLimit(1)
                            Text("\(section.chapters.count) 章 · \(DisplayFormatters.compactNumber(volumeWordCount)) 字")
                                .font(.system(size: 11))
                                .foregroundStyle(theme.palette.onSurfaceVariant)
                        }
                        Spacer(minLength: 0)
                    }
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)

                Menu {
                    Button {
                        prompt = makeCreateChapterRequest(section.volume)
                    } label: {
                        Label("新建章节", systemImage: "plus")
                    }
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
            .padding(.horizontal, 10)
            .padding(.vertical, 9)

            if isExpanded {
                if section.chapters.isEmpty {
                    Text("本卷还没有章节")
                        .font(.system(size: 12))
                        .foregroundStyle(theme.palette.onSurfaceVariant)
                        .padding(.vertical, 8)
                        .frame(maxWidth: .infinity)
                } else {
                    VStack(spacing: 2) {
                        ForEach(section.chapters, id: \.id) { chapter in
                            sidebarChapter(section: section, chapter: chapter)
                        }
                    }
                    .padding(.horizontal, 8)
                    .padding(.bottom, 8)
                }
            }
        }
        .background(
            RoundedRectangle(cornerRadius: DesignTokens.radiusMd, style: .continuous)
                .fill(theme.palette.surfaceContainerLowest.opacity(0.5))
        )
        .overlay(
            RoundedRectangle(cornerRadius: DesignTokens.radiusMd, style: .continuous)
                .stroke(theme.palette.outlineVariant.opacity(0.28), lineWidth: 1)
        )
    }

    private func sidebarChapter(section: VolumeSection, chapter: ChapterMetaDto) -> some View {
        let ref = makeChapterRef(volume: section.volume, chapter: chapter)
        let isSelected = selectedChapter?.id == ref.id
        return HStack(spacing: 4) {
            Button {
                selectedChapter = ref
            } label: {
                HStack(spacing: 7) {
                    Image(systemName: "doc.text")
                        .font(.system(size: 12))
                        .foregroundStyle(isSelected ? theme.palette.onPrimaryContainer : theme.palette.outline)
                    Text(chapter.title)
                        .font(.system(size: 13, weight: isSelected ? .semibold : .regular))
                        .foregroundStyle(isSelected ? theme.palette.onPrimaryContainer : theme.palette.onSurface)
                        .lineLimit(1)
                    Spacer(minLength: 4)
                    Text(DisplayFormatters.compactNumber(chapter.wordCount))
                        .font(.system(size: 11))
                        .foregroundStyle(isSelected ? theme.palette.onPrimaryContainer.opacity(0.8) : theme.palette.onSurfaceVariant)
                }
                .padding(.horizontal, 8)
                .padding(.vertical, 8)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(
                    RoundedRectangle(cornerRadius: DesignTokens.radiusSm, style: .continuous)
                        .fill(isSelected ? theme.palette.primaryContainer : Color.clear)
                )
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)

            Menu {
                Button {
                    prompt = makeRenameChapterRequest(volume: section.volume, chapter: chapter)
                } label: {
                    Label("重命名章节", systemImage: "pencil")
                }
                Button(role: .destructive) {
                    deleteTarget = .chapter(volumeId: section.volume.id, chapter: chapter)
                } label: {
                    Label("删除章节", systemImage: "trash")
                }
            } label: {
                Image(systemName: "ellipsis")
                    .font(.system(size: 12, weight: .semibold))
                    .foregroundStyle(theme.palette.onSurfaceVariant)
                    .frame(width: 26, height: 26)
                    .contentShape(Rectangle())
            }
            .accessibilityLabel("章节操作")
        }
    }

    // MARK: - 右侧编辑区

    @ViewBuilder
    private var editorArea: some View {
        if let chapter = selectedChapter {
            EditorView(ref: chapter, presentation: .wide)
                .id(chapter.id)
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

    // MARK: - 操作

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

    private func makeChapterRef(volume: VolumeDto, chapter: ChapterMetaDto) -> ChapterRef {
        ChapterRef(
            projectId: project.id,
            projectTitle: workspace.snapshot?.project.title ?? project.title,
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
        selectedChapter = workspace.firstChapter.map { makeChapterRef(volume: $0.volume, chapter: $0.chapter) }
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
                        selectedChapter = makeChapterRef(volume: entry.volume, chapter: chapter)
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
