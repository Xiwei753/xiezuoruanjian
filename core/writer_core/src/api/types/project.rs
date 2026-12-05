#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProjectDto {
    pub id: String,
    pub title: String,
    pub created_at: String,
    pub updated_at: String,
}

impl From<crate::project::Project> for ProjectDto {
    fn from(p: crate::project::Project) -> Self {
        Self {
            id: p.id,
            title: p.title,
            created_at: p.created_at,
            updated_at: p.updated_at,
        }
    }
}

#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProjectStatsDto {
    pub total_word_count: u32,
    pub volume_count: u32,
    pub chapter_count: u32,
}

impl From<crate::project::ProjectStats> for ProjectStatsDto {
    fn from(s: crate::project::ProjectStats) -> Self {
        Self {
            total_word_count: s.total_word_count,
            volume_count: s.volume_count,
            chapter_count: s.chapter_count,
        }
    }
}

/// 项目摘要 DTO — 元数据 统计一次性返回。
///
/// 作品卡片显示字数需要在列表时一次拿到所有项目的 summary，
/// 避免端侧逐卡跨 FFI 调 `get_project_stats`。
#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSummaryDto {
    pub id: String,
    pub title: String,
    pub created_at: String,
    pub updated_at: String,
    pub total_word_count: u32,
    pub volume_count: u32,
    pub chapter_count: u32,
}

impl From<crate::project::ProjectSummary> for ProjectSummaryDto {
    fn from(s: crate::project::ProjectSummary) -> Self {
        Self {
            id: s.id,
            title: s.title,
            created_at: s.created_at,
            updated_at: s.updated_at,
            total_word_count: s.total_word_count,
            volume_count: s.volume_count,
            chapter_count: s.chapter_count,
        }
    }
}

/// 作品首次卷章快照 — 一次跨 FFI 返回全部卷 章节 统计。
///
/// Android `ProjectViewModel` 不再逐卷调 `list_chapters`，而是一次拿到完整快照。
/// 每个 `VolumeWithChaptersDto` 包含卷元数据和该卷下所有章节元数据。
#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct VolumeWithChaptersDto {
    pub volume: super::VolumeDto,
    pub chapters: Vec<super::ChapterMetaDto>,
}

#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProjectWorkspaceSnapshotDto {
    pub project: ProjectDto,
    pub stats: ProjectStatsDto,
    pub volumes: Vec<VolumeWithChaptersDto>,
}

/// 恢复作品树输入 DTO — 单个章节的恢复输入。
///
/// 携带 manifest 中的稳定 `chapter_id`、标题、order 和正文内容。
/// Core 负责校验 ID 格式、唯一性，并按指定 ID 重建章节、写入正文。
#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RestoreChapterInputDto {
    pub chapter_id: String,
    pub title: String,
    pub order: i32,
    pub content: String,
}

/// 恢复作品树输入 DTO — 单个卷的恢复输入。
///
/// 携带 manifest 中的稳定 `volume_id`、标题、order 和该卷下所有章节的恢复输入。
#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RestoreVolumeInputDto {
    pub volume_id: String,
    pub title: String,
    pub order: i32,
    pub chapters: Vec<RestoreChapterInputDto>,
}

/// 恢复作品树输入 DTO — 完整作品树的恢复输入。
///
/// 一次跨 FFI 传入完整作品树（作品 + 卷 + 章节 + 正文），Core 负责校验 ID、
/// 校验目标不冲突、原子发布到 `projects/<projectId>`、记录 workspace Git 变更。
/// 任一步失败时回滚已创建的项目，保证不留半成品。
#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RestoreProjectInputDto {
    pub project_id: String,
    pub title: String,
    pub order: i32,
    pub volumes: Vec<RestoreVolumeInputDto>,
}
