use std::collections::HashSet;

use serde::{Deserialize, Serialize};

#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SearchScope {
    ChapterBody,
    ChapterTitle,
    ChapterNote,
    ProjectTitle,
    VolumeTitle,
    StarmapTitle,
    StarmapNode,
    StarmapEdgeLabel,
    StarmapLink,
    StarmapEmbed,
    AnnotationTag,
    AnnotationEntry,
    AnnotationLink,
    Setting,
    All,
}

impl SearchScope {
    pub fn all_scopes() -> &'static [SearchScope] {
        &[
            SearchScope::ChapterBody,
            SearchScope::ChapterTitle,
            SearchScope::ChapterNote,
            SearchScope::ProjectTitle,
            SearchScope::VolumeTitle,
            SearchScope::StarmapTitle,
            SearchScope::StarmapNode,
            SearchScope::StarmapEdgeLabel,
            SearchScope::StarmapLink,
            SearchScope::StarmapEmbed,
            SearchScope::AnnotationTag,
            SearchScope::AnnotationEntry,
            SearchScope::AnnotationLink,
            SearchScope::Setting,
        ]
    }
}

/// Query-only grouping; indexed entries and public result scopes stay concrete.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SearchSelection {
    Scope(SearchScope),
    Starmaps,
    Titles,
}

impl From<SearchScope> for SearchSelection {
    fn from(scope: SearchScope) -> Self {
        Self::Scope(scope)
    }
}

impl SearchSelection {
    pub(super) fn scopes(&self) -> Option<&[SearchScope]> {
        use SearchScope::*;
        match self {
            Self::Scope(All) => None,
            Self::Scope(scope) => Some(std::slice::from_ref(scope)),
            Self::Starmaps => Some(&[
                StarmapTitle,
                StarmapNode,
                StarmapEdgeLabel,
                StarmapLink,
                StarmapEmbed,
            ]),
            Self::Titles => Some(&[ProjectTitle, VolumeTitle, ChapterTitle, StarmapTitle]),
        }
    }
}

/// 命中的字段：标题或正文。
///
/// `byte_start` / `byte_end` 始终对应原始文本（未被 `to_lowercase` 改写）的
/// UTF-8 字节偏移。正文命中对应正文原文，标题命中对应标题原文。
#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SearchField {
    Title,
    Body,
}

impl SearchField {
    pub(crate) fn sort_rank(self) -> u8 {
        match self {
            SearchField::Title => 0,
            SearchField::Body => 1,
        }
    }
}

/// 发起搜索时所在页面的上下文。只加权排序，不过滤其他范围。
#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SearchOriginScreen {
    #[default]
    General,
    Home,
    Project,
    Writing,
    Starmap,
    Settings,
}

#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SearchContext {
    pub origin_screen: SearchOriginScreen,
    pub current_project_id: Option<String>,
    pub current_volume_id: Option<String>,
    pub current_chapter_id: Option<String>,
    pub current_starmap_id: Option<String>,
    pub current_settings_section: Option<String>,
}

impl SearchContext {
    pub(crate) fn cursor_fingerprint(&self) -> String {
        format!(
            "{:?}|{}|{}|{}|{}|{}",
            self.origin_screen,
            self.current_project_id.as_deref().unwrap_or(""),
            self.current_volume_id.as_deref().unwrap_or(""),
            self.current_chapter_id.as_deref().unwrap_or(""),
            self.current_starmap_id.as_deref().unwrap_or(""),
            self.current_settings_section.as_deref().unwrap_or(""),
        )
    }
}

#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResult {
    pub object_id: String,
    pub title: String,
    /// 可读来源路径，例如「作品 / 第一卷 / 第一章」。
    pub path: String,
    /// 命中位置附近的摘要。标题命中时摘要就是标题。
    pub summary: String,
    /// `field` 命中在原始文本中的 UTF-8 字节起止。
    pub byte_start: usize,
    pub byte_end: usize,
    /// 命中在 `summary` 中的 UTF-8 字节起止，供结果列表高亮。
    pub summary_match_ranges: Vec<(usize, usize)>,
    pub field: SearchField,
    pub score: f64,
    pub scope: SearchScope,
    pub target: SearchTarget,
}

#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SearchResultPage {
    pub items: Vec<SearchResult>,
    pub next_cursor: Option<String>,
}

/// MCP 等受限调用方的搜索授权范围。过滤必须发生在候选集与分页之前，
/// 游标也绑定这份范围，不能先分页再丢弃越界结果。
#[derive(Debug, Clone, Default)]
pub struct SearchAuthorization {
    pub project_id: Option<String>,
    pub starmap_ids: HashSet<String>,
}

impl SearchAuthorization {
    /// 带图 ID 的结果必须命中授权图集合；章节、标注、设置等无图结果
    /// 按作品约束。
    pub(crate) fn allows(&self, target: &SearchTarget) -> bool {
        if let Some(starmap_id) = target.starmap_id.as_deref() {
            return self.starmap_ids.contains(starmap_id);
        }
        match self.project_id.as_deref() {
            Some(project_id) => target.project_id.as_deref() == Some(project_id),
            None => target.project_id.is_none(),
        }
    }

    pub(crate) fn cursor_fingerprint(&self) -> String {
        let mut starmap_ids: Vec<&str> = self.starmap_ids.iter().map(String::as_str).collect();
        starmap_ids.sort_unstable();
        format!(
            "{}|{}",
            self.project_id.as_deref().unwrap_or(""),
            starmap_ids.join(",")
        )
    }
}

#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SearchTarget {
    pub project_id: Option<String>,
    pub volume_id: Option<String>,
    pub chapter_id: Option<String>,
    pub starmap_id: Option<String>,
    pub node_id: Option<String>,
    pub edge_id: Option<String>,
    pub link_id: Option<String>,
    pub embed_id: Option<String>,
    pub setting_key: Option<String>,
    pub setting_section: Option<String>,
}

#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchQuery {
    pub text: String,
    pub scope: SearchScope,
    pub limit: usize,
    pub cursor: Option<String>,
    #[serde(default)]
    pub context: SearchContext,
}

impl Default for SearchQuery {
    fn default() -> Self {
        Self {
            text: String::new(),
            scope: SearchScope::All,
            limit: 50,
            cursor: None,
            context: SearchContext::default(),
        }
    }
}

#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchIndexStatus {
    pub total_entries: usize,
    pub scope_counts: Vec<(SearchScope, usize)>,
    pub last_rebuild_at: u64,
    pub is_rebuilding: bool,
}

#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SearchIndexAction {
    Upsert,
    Delete,
}

#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchIndexUpdate {
    pub action: SearchIndexAction,
    pub object_id: String,
    pub scope: SearchScope,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub body: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<SearchTarget>,
}

/// 随来源事务暂存的搜索索引动作。
///
/// 创建/重命名/作品归属使用 [`Self::Update`]；删除整张星图需要按对象前缀
/// 清理派生索引，用 [`Self::DeletePrefix`] 表示。动作必须按原顺序发布，
/// 不能把前缀删除和后续 Upsert 拆到两个阶段，否则同一事务内可能重新写回
/// 已删除对象。
#[derive(Debug, Clone)]
pub enum SearchIndexTransactionAction {
    Update(SearchIndexUpdate),
    DeletePrefix(String),
}

#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexEntry {
    pub object_id: String,
    pub scope: SearchScope,
    pub title: String,
    pub body: String,
    pub target: SearchTarget,
}

/// 游标保存查询指纹和上一页最后一条命中的排序键。
/// 同一查询在索引变更后仍从该键之后继续；查询指纹改变则从第一页开始。
#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct SearchCursor {
    pub query_hash: u64,
    pub score: f64,
    pub object_id: String,
    pub field: SearchField,
    pub byte_start: usize,
}
