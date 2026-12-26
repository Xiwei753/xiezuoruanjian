import SwiftUI

struct CompactWorkspaceView: View {
    @EnvironmentObject private var app: AppModel
    @Environment(\.appTheme) private var theme

    let project: ProjectRef
    @StateObject private var store = WorkspaceStore()
    @State private var expandedVolumeIds: Set<String> = []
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
        ZStack(alignment: .bottomTrailing) {
            ScrollView {
                VStack(alignment: .leading, spacing: 16) {
                    if let error = store.errorMessage {
                        ErrorBanner(message: error, retryTitle: "重试") {
                            guard let core = app.core else { return }
                            Task { @MainActor in await store.refresh(core: core) }
                        }
                    }
                    workspaceContent
                }
                .padding(.horizontal, DesignTokens.pagePaddingCompact)
                .padding(.top, 4)
                .padding(.bottom, DesignTokens.fabBottomInset)
            }
            PrimaryFabButton(accessibilityText: "新建卷") {
                prompt = makeCreateVolumeRequest()
            }
            .padding(.trailing, 20)
            .padding(.bottom, DesignTokens.floatingBarBottomMargin)
        }
        .background(theme.palette.background.ignoresSafeArea())
        .navigationTitle(store.snapshot?.project.title ?? project.title)
        .navigationDestination(for: ChapterRef.self) { ref in
            EditorView(ref: ref)
        }
        .task(id: project.id) {
            guard let core = app.core else { return }
            let loaded = await store.load(core: core, projectId: project.id)
            if loaded, expandedVolumeIds.isEmpty, let first = store.sections.first {
                expandedVolumeIds = [first.id]
            }
        }
        .sheet(item: $prompt) { request in
            NameEntrySheet(request: request)
        }
        .alert(deleteTarget?.alertTitle ?? "删除", isPresented: deleteAlertBinding) {
            Button("删除", role: .destructive) {
                guard let target = deleteTarget, let core = app.core else {
                    deleteTarget = nil
                    return
                }
                deleteTarget = nil
                Task { @MainActor in
                    switch target {
                    case .volume(let volume):
                        if await store.deleteVolume(core: core, volumeId: volume.id) {
                            expandedVolumeIds.remove(volume.id)
                        }
                    case .chapter(let volumeId, let chapter):
                        _ = await store.deleteChapter(
                            core: core,
                            volumeId: volumeId,
                            chapterId: chapter.id
                        )
                    }
                }
            }
            Button("取消", role: .cancel) {
                deleteTarget = nil
            }
        } message: {
            Text(deleteTarget?.alertMessage ?? "")
        }
    }

    @ViewBuilder
    private var workspaceContent: some View {
        if store.isLoading && store.snapshot == nil {
            ProgressView("正在读取目录…")
                .frame(maxWidth: .infinity)
                .padding(.top, 80)
        } else if let snapshot = store.snapshot {
            VStack(alignment: .leading, spacing: 6) {
                Text("共 \(DisplayFormatters.compactNumber(snapshot.stats.totalWordCount)) 字 · \(snapshot.stats.volumeCount) 卷 · \(snapshot.stats.chapterCount) 章")
                    .font(.system(size: 14))
                    .foregroundStyle(theme.palette.onSurfaceVariant)
                Text("点章节进入写作，卷与章节的整理都在这里完成。")
                    .font(.system(size: 13))
                    .foregroundStyle(theme.palette.onSurfaceVariant)
            }
            if store.sections.isEmpty {
                EmptyStateView(
                    systemImage: "folder.badge.plus",
                    title: "还没有卷",
                    message: "先创建一卷，再把章节放进去。",
                    actionTitle: "新建卷",
                    action: { prompt = makeCreateVolumeRequest() }
                )
                .padding(.top, 20)
            } else {
                LazyVStack(spacing: 12) {
                    ForEach(store.sections) { section in
                        volumeCard(section)
                    }
                }
            }
        } else if store.errorMessage == nil {
            ProgressView("正在读取目录…")
                .frame(maxWidth: .infinity)
                .padding(.top, 80)
        }
    }

    private func volumeCard(_ section: VolumeSection) -> some View {
        let isExpanded = expandedVolumeIds.contains(section.id)
        let volumeWordCount = section.chapters.reduce(UInt64(0)) { $0 + UInt64($1.wordCount) }
        return VStack(spacing: 0) {
            HStack(alignment: .center, spacing: 10) {
                Button {
                    toggleVolume(section.id)
                } label: {
                    HStack(alignment: .center, spacing: 10) {
                        Image(systemName: isExpanded ? "chevron.down" : "chevron.right")
                            .font(.system(size: 12, weight: .semibold))
                            .foregroundStyle(theme.palette.onSurfaceVariant)
                            .frame(width: 16)
                        VStack(alignment: .leading, spacing: 3) {
                            Text(section.volume.title)
                                .font(.system(size: 17, weight: .semibold, design: .serif))
                                .foregroundStyle(theme.palette.onSurface)
                                .lineLimit(2)
                                .multilineTextAlignment(.leading)
                            Text("\(section.chapters.count) 章 · \(DisplayFormatters.compactNumber(volumeWordCount)) 字")
                                .font(.system(size: 12))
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
                        .font(.system(size: 15, weight: .semibold))
                        .foregroundStyle(theme.palette.onSurfaceVariant)
                        .frame(width: 30, height: 30)
                        .contentShape(Rectangle())
                }
                .accessibilityLabel("卷操作")
            }
            .padding(16)

            if isExpanded {
                Divider().overlay(theme.palette.outlineVariant.opacity(0.35))
                if section.chapters.isEmpty {
                    VStack(spacing: 8) {
                        Text("本卷还没有章节")
                            .font(.system(size: 13))
                            .foregroundStyle(theme.palette.onSurfaceVariant)
                        Button("新建章节") {
                            prompt = makeCreateChapterRequest(section.volume)
                        }
                        .buttonStyle(.bordered)
                        .tint(theme.palette.primary)
                    }
                    .padding(.vertical, 16)
                    .frame(maxWidth: .infinity)
                } else {
                    VStack(spacing: 0) {
                        ForEach(section.chapters, id: \.id) { chapter in
                            chapterRow(section: section, chapter: chapter)
                            if chapter.id != section.chapters.last?.id {
                                Divider()
                                    .overlay(theme.palette.outlineVariant.opacity(0.25))
                                    .padding(.leading, 44)
                            }
                        }
                    }
                }
            }
        }
        .background(
            RoundedRectangle(cornerRadius: DesignTokens.cardRadius, style: .continuous)
                .fill(theme.palette.cardFill)
        )
        .overlay(
            RoundedRectangle(cornerRadius: DesignTokens.cardRadius, style: .continuous)
                .stroke(theme.palette.outlineVariant.opacity(0.35), lineWidth: 1)
        )
    }

    private func chapterRow(section: VolumeSection, chapter: ChapterMetaDto) -> some View {
        let ref = ChapterRef(
            projectId: project.id,
            projectTitle: store.snapshot?.project.title ?? project.title,
            volumeId: section.volume.id,
            volumeTitle: section.volume.title,
            chapterId: chapter.id,
            chapterTitle: chapter.title
        )
        return HStack(spacing: 8) {
            NavigationLink(value: ref) {
                HStack(spacing: 10) {
                    Image(systemName: "doc.text")
                        .font(.system(size: 14))
                        .foregroundStyle(theme.palette.outline)
                        .frame(width: 18)
                    Text(chapter.title)
                        .font(.system(size: 15))
                        .foregroundStyle(theme.palette.onSurface)
                        .lineLimit(1)
                    Spacer(minLength: 8)
                    Text("\(DisplayFormatters.compactNumber(chapter.wordCount)) 字")
                        .font(.system(size: 12))
                        .foregroundStyle(theme.palette.onSurfaceVariant)
                }
                .padding(.vertical, 11)
                .padding(.leading, 16)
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
                    .font(.system(size: 14, weight: .semibold))
                    .foregroundStyle(theme.palette.onSurfaceVariant)
                    .frame(width: 30, height: 30)
                    .contentShape(Rectangle())
            }
            .padding(.trailing, 10)
            .accessibilityLabel("章节操作")
        }
        .contextMenu {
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
        }
    }

    private func toggleVolume(_ volumeId: String) {
        if expandedVolumeIds.contains(volumeId) {
            expandedVolumeIds.remove(volumeId)
        } else {
            expandedVolumeIds.insert(volumeId)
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
            let before = Set(store.sections.map(\.id))
            Task { @MainActor in
                if await store.createVolume(core: core, title: title) {
                    let created = Set(store.sections.map(\.id)).subtracting(before)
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
                _ = await store.renameVolume(core: core, volumeId: volume.id, newTitle: title)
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
            Task { @MainActor in
                _ = await store.createChapter(core: core, volumeId: volume.id, title: title)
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
                _ = await store.renameChapter(
                    core: core,
                    volumeId: volume.id,
                    chapterId: chapter.id,
                    newTitle: title
                )
            }
        }
    }
}
