use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};

use super::types::*;
use crate::editor::text_coordinates::clamp_to_char_boundary;

/// 折叠后的字符边界若与原文一致，命中可直接用原文偏移。
///
/// 大小写转换可能改变字节长度或产生多个字符（例如 `İ` → `i̇`）。
/// 只在有这种变化时创建映射，并把命中还原到完整的原文字符范围。
fn fold_with_offsets(text: &str) -> (String, Option<Vec<(usize, usize)>>) {
    let mut folded = String::with_capacity(text.len());
    let mut preserves_boundaries = true;
    for ch in text.chars() {
        let before = folded.len();
        let mut lower = ch.to_lowercase();
        folded.extend(lower.by_ref().take(1));
        preserves_boundaries &= folded.len() - before == ch.len_utf8();
        for extra in lower {
            preserves_boundaries = false;
            folded.push(extra);
        }
    }
    let map = (!preserves_boundaries).then(|| {
        let mut map = Vec::with_capacity(folded.len());
        for (start, ch) in text.char_indices() {
            let end = start + ch.len_utf8();
            let folded_len = ch.to_lowercase().map(char::len_utf8).sum::<usize>();
            map.extend(std::iter::repeat_n((start, end), folded_len));
        }
        map
    });
    (folded, map)
}

fn next_char_boundary(text: &str, pos: usize) -> usize {
    if pos >= text.len() {
        return text.len().saturating_add(1);
    }
    pos + text[pos..].chars().next().map(char::len_utf8).unwrap_or(1)
}

fn find_all_occurrences(
    folded: &str,
    needle: &str,
    map: Option<&[(usize, usize)]>,
) -> Vec<(usize, usize)> {
    if needle.is_empty() || folded.is_empty() {
        return Vec::new();
    }
    let mut matches = Vec::new();
    let mut search_from = 0;
    while search_from < folded.len() {
        let Some(relative) = folded[search_from..].find(needle) else {
            break;
        };
        let start = search_from + relative;
        let end = start + needle.len();
        let (orig_start, orig_end) = match map {
            Some(map) => {
                let orig_start = map
                    .get(start)
                    .map(|(start, _)| *start)
                    .unwrap_or_else(|| map.last().map(|(_, end)| *end).unwrap_or(0));
                let orig_end = if end == start {
                    orig_start
                } else {
                    map.get(end - 1).map(|(_, end)| *end).unwrap_or(orig_start)
                };
                (orig_start, orig_end)
            }
            None => (start, end),
        };
        // Original starts and ends both increase monotonically, so any
        // duplicate range from case folding is adjacent to the previous hit.
        if orig_end > orig_start && matches.last() != Some(&(orig_start, orig_end)) {
            matches.push((orig_start, orig_end));
        }
        // 允许重叠命中：下一次只前进一个折叠后的字符。
        search_from = next_char_boundary(folded, start);
    }
    matches
}

fn char_boundary_after(text: &str, mut pos: usize) -> usize {
    pos = pos.min(text.len());
    while pos < text.len() && !text.is_char_boundary(pos) {
        pos += 1;
    }
    pos
}

/// 生成正文命中摘要，并返回命中在摘要内的字节范围。
fn body_summary(body: &str, start: usize, end: usize) -> (String, Vec<(usize, usize)>) {
    const BEFORE: usize = 50;
    const AFTER: usize = 130;
    let window_start = clamp_to_char_boundary(body, start.saturating_sub(BEFORE));
    let window_end = char_boundary_after(body, (end + AFTER).min(body.len()));
    let prefix = if window_start > 0 { "..." } else { "" };
    let suffix = if window_end < body.len() { "..." } else { "" };
    let summary = format!("{}{}{}", prefix, &body[window_start..window_end], suffix);
    let highlight_start = prefix.len() + (start - window_start);
    let highlight_end = prefix.len() + (end - window_start);
    (summary, vec![(highlight_start, highlight_end)])
}

fn searchable_fields(scope: SearchScope) -> (bool, bool) {
    match scope {
        SearchScope::ChapterBody | SearchScope::ChapterNote => (false, true),
        SearchScope::ProjectTitle
        | SearchScope::VolumeTitle
        | SearchScope::ChapterTitle
        | SearchScope::StarmapTitle => (true, false),
        SearchScope::StarmapNode
        | SearchScope::StarmapEdgeLabel
        | SearchScope::StarmapLink
        | SearchScope::StarmapEmbed
        | SearchScope::AnnotationTag
        | SearchScope::AnnotationEntry
        | SearchScope::AnnotationLink
        | SearchScope::Setting => (true, true),
        SearchScope::All => (true, true),
    }
}

fn base_text_score(scope: SearchScope, field: SearchField) -> f64 {
    let scope_weight = match scope {
        SearchScope::ChapterTitle => 3.4,
        SearchScope::ProjectTitle => 3.2,
        SearchScope::VolumeTitle => 3.0,
        SearchScope::ChapterBody => 2.4,
        SearchScope::StarmapTitle => 2.8,
        SearchScope::Setting => 2.6,
        SearchScope::StarmapNode => 2.4,
        SearchScope::StarmapEdgeLabel => 2.2,
        SearchScope::StarmapLink => 2.0,
        SearchScope::StarmapEmbed => 2.0,
        SearchScope::AnnotationTag => 2.7,
        SearchScope::AnnotationEntry => 2.5,
        SearchScope::AnnotationLink => 2.1,
        SearchScope::ChapterNote => 1.8,
        SearchScope::All => 1.0,
    };
    scope_weight
        + match field {
            SearchField::Title => 1.0,
            SearchField::Body => 0.0,
        }
}

fn context_boost(scope: SearchScope, target: &SearchTarget, context: &SearchContext) -> f64 {
    let same = |value: Option<&str>, current: Option<&str>| match (value, current) {
        (Some(value), Some(current)) => value == current,
        _ => false,
    };
    let mut boost = 0.0;
    match scope {
        SearchScope::ChapterBody | SearchScope::ChapterTitle | SearchScope::ChapterNote => {
            if same(
                target.chapter_id.as_deref(),
                context.current_chapter_id.as_deref(),
            ) {
                boost += 6.0;
            } else if same(
                target.volume_id.as_deref(),
                context.current_volume_id.as_deref(),
            ) {
                boost += 3.0;
            } else if same(
                target.project_id.as_deref(),
                context.current_project_id.as_deref(),
            ) {
                boost += 1.5;
            }
        }
        SearchScope::ProjectTitle
        | SearchScope::VolumeTitle
        | SearchScope::AnnotationTag
        | SearchScope::AnnotationEntry
        | SearchScope::AnnotationLink => {
            if same(
                target.project_id.as_deref(),
                context.current_project_id.as_deref(),
            ) {
                boost += 2.0;
            }
        }
        SearchScope::StarmapTitle
        | SearchScope::StarmapNode
        | SearchScope::StarmapEdgeLabel
        | SearchScope::StarmapLink
        | SearchScope::StarmapEmbed => {
            if same(
                target.starmap_id.as_deref(),
                context.current_starmap_id.as_deref(),
            ) {
                boost += 4.0;
            } else if same(
                target.project_id.as_deref(),
                context.current_project_id.as_deref(),
            ) {
                boost += 1.2;
            }
        }
        SearchScope::Setting => {
            if context.origin_screen == SearchOriginScreen::Settings {
                boost += 2.5;
            }
            if same(
                target.setting_section.as_deref(),
                context.current_settings_section.as_deref(),
            ) {
                boost += 1.5;
            }
        }
        SearchScope::All => {}
    }

    if same(
        target.project_id.as_deref(),
        context.current_project_id.as_deref(),
    ) {
        boost += 0.4;
    }
    match context.origin_screen {
        SearchOriginScreen::Writing
            if matches!(
                scope,
                SearchScope::ChapterBody | SearchScope::ChapterTitle | SearchScope::ChapterNote
            ) =>
        {
            boost += 0.4;
        }
        SearchOriginScreen::Starmap
            if matches!(
                scope,
                SearchScope::StarmapTitle
                    | SearchScope::StarmapNode
                    | SearchScope::StarmapEdgeLabel
                    | SearchScope::StarmapLink
                    | SearchScope::StarmapEmbed
            ) =>
        {
            boost += 0.4;
        }
        SearchOriginScreen::Writing
            if matches!(
                scope,
                SearchScope::AnnotationTag
                    | SearchScope::AnnotationEntry
                    | SearchScope::AnnotationLink
            ) =>
        {
            boost += 0.4;
        }
        SearchOriginScreen::Settings if scope == SearchScope::Setting => {
            boost += 0.4;
        }
        _ => {}
    }
    boost
}

type VolumePathKey<'a> = (Option<&'a str>, &'a str);
type ChapterPathKey<'a> = (Option<&'a str>, Option<&'a str>, &'a str);

fn volume_path_key(target: &SearchTarget) -> Option<VolumePathKey<'_>> {
    Some((target.project_id.as_deref(), target.volume_id.as_deref()?))
}

fn chapter_path_key(target: &SearchTarget) -> Option<ChapterPathKey<'_>> {
    Some((
        target.project_id.as_deref(),
        target.volume_id.as_deref(),
        target.chapter_id.as_deref()?,
    ))
}

#[derive(Default)]
struct PathLookup<'a> {
    projects: HashMap<&'a str, &'a str>,
    volumes: HashMap<VolumePathKey<'a>, &'a str>,
    chapters: HashMap<ChapterPathKey<'a>, &'a str>,
    starmaps: HashMap<&'a str, &'a str>,
}

impl<'a> PathLookup<'a> {
    /// 仅查看标题分类，并借用索引里的 ID 与标题；不复制整库路径材料。
    fn build(
        entries: &'a HashMap<String, IndexEntry>,
        scope_index: &HashMap<SearchScope, Vec<String>>,
    ) -> Self {
        let titles = |scope| {
            scope_index
                .get(&scope)
                .into_iter()
                .flatten()
                .filter_map(|id| entries.get(id))
        };
        let mut lookup = Self::default();
        for entry in titles(SearchScope::ProjectTitle) {
            if let Some(id) = entry.target.project_id.as_deref() {
                lookup.projects.insert(id, entry.title.as_str());
            }
        }
        for entry in titles(SearchScope::VolumeTitle) {
            if let Some(key) = volume_path_key(&entry.target) {
                lookup.volumes.insert(key, entry.title.as_str());
            }
        }
        for entry in titles(SearchScope::ChapterTitle) {
            if let Some(key) = chapter_path_key(&entry.target) {
                lookup.chapters.insert(key, entry.title.as_str());
            }
        }
        for entry in titles(SearchScope::StarmapTitle) {
            if let Some(id) = entry.target.starmap_id.as_deref() {
                lookup.starmaps.insert(id, entry.title.as_str());
            }
        }
        lookup
    }

    fn display_path(&self, entry: &IndexEntry) -> String {
        let project = entry
            .target
            .project_id
            .as_deref()
            .and_then(|id| self.projects.get(id))
            .copied();
        let title = entry.title.as_str();
        match entry.scope {
            SearchScope::ProjectTitle => entry.title.clone(),
            SearchScope::VolumeTitle | SearchScope::StarmapTitle => {
                join_path(&[project, Some(title)])
            }
            SearchScope::ChapterTitle | SearchScope::ChapterBody | SearchScope::ChapterNote => {
                let volume = volume_path_key(&entry.target)
                    .and_then(|key| self.volumes.get(&key))
                    .copied();
                let chapter = chapter_path_key(&entry.target)
                    .and_then(|key| self.chapters.get(&key))
                    .copied()
                    .unwrap_or(title);
                join_path(&[project, volume, Some(chapter)])
            }
            SearchScope::StarmapNode
            | SearchScope::StarmapEdgeLabel
            | SearchScope::StarmapLink
            | SearchScope::StarmapEmbed => {
                let starmap = entry
                    .target
                    .starmap_id
                    .as_deref()
                    .and_then(|id| self.starmaps.get(id))
                    .copied();
                join_path(&[project, starmap])
            }
            SearchScope::Setting => {
                let section = entry
                    .target
                    .setting_section
                    .as_deref()
                    .map(settings_section_label);
                join_path(&[Some("设置"), section, Some(title)])
            }
            SearchScope::AnnotationTag => join_path(&[project, Some("标签"), Some(title)]),
            SearchScope::AnnotationEntry => join_path(&[project, Some("专有名词"), Some(title)]),
            SearchScope::AnnotationLink => join_path(&[project, Some("链接"), Some(title)]),
            SearchScope::All => entry.title.clone(),
        }
    }
}

fn join_path(parts: &[Option<&str>]) -> String {
    parts
        .iter()
        .filter_map(|part| *part)
        .filter(|part| !part.trim().is_empty())
        .collect::<Vec<_>>()
        .join(" / ")
}

fn settings_section_label(section: &str) -> &str {
    match section {
        "appearance" => "外观",
        "editor" => "编辑器和动画",
        "ai" => "AI",
        "save_sync" => "保存和同步",
        "diagnostics" => "诊断与日志",
        "about" => "关于",
        other => other,
    }
}

fn cursor_hash(
    query: &str,
    scope: SearchSelection,
    context: &SearchContext,
    authorization: Option<&SearchAuthorization>,
) -> u64 {
    let mut hasher = DefaultHasher::new();
    query.hash(&mut hasher);
    // Keep the fingerprint of every existing single-scope cursor unchanged.
    match scope {
        SearchSelection::Scope(scope) => scope.hash(&mut hasher),
        SearchSelection::Starmaps => "starmaps".hash(&mut hasher),
        SearchSelection::Titles => "titles".hash(&mut hasher),
    }
    context.cursor_fingerprint().hash(&mut hasher);
    if let Some(authorization) = authorization {
        authorization.cursor_fingerprint().hash(&mut hasher);
    }
    hasher.finish()
}

/// A sortable hit borrows its index entry. Only the requested page becomes owned results.
struct RankedHit<'a> {
    entry: &'a IndexEntry,
    field: SearchField,
    start: usize,
    end: usize,
    score: f64,
}

impl RankedHit<'_> {
    fn into_result(self, lookup: &PathLookup<'_>) -> SearchResult {
        let (summary, summary_match_ranges) = match self.field {
            SearchField::Title => (self.entry.title.clone(), vec![(self.start, self.end)]),
            SearchField::Body => body_summary(&self.entry.body, self.start, self.end),
        };
        SearchResult {
            object_id: self.entry.object_id.clone(),
            title: self.entry.title.clone(),
            path: lookup.display_path(self.entry),
            summary,
            byte_start: self.start,
            byte_end: self.end,
            summary_match_ranges,
            field: self.field,
            score: self.score,
            scope: self.entry.scope,
            target: self.entry.target.clone(),
        }
    }
}

fn compare_hits(a: &RankedHit<'_>, b: &RankedHit<'_>) -> std::cmp::Ordering {
    b.score
        .total_cmp(&a.score)
        .then_with(|| a.entry.object_id.cmp(&b.entry.object_id))
        .then_with(|| a.field.sort_rank().cmp(&b.field.sort_rank()))
        .then_with(|| a.start.cmp(&b.start))
}

fn is_after_cursor(hit: &RankedHit<'_>, cursor: &SearchCursor) -> bool {
    match hit.score.total_cmp(&cursor.score) {
        std::cmp::Ordering::Less => true,
        std::cmp::Ordering::Greater => false,
        std::cmp::Ordering::Equal => {
            let left = (
                hit.entry.object_id.as_str(),
                hit.field.sort_rank(),
                hit.start,
            );
            let right = (
                cursor.object_id.as_str(),
                cursor.field.sort_rank(),
                cursor.byte_start,
            );
            left > right
        }
    }
}

#[derive(Default)]
pub struct SearchBackend {
    entries: HashMap<String, IndexEntry>,
    scope_index: HashMap<SearchScope, Vec<String>>,
}

impl SearchBackend {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, entry: IndexEntry) {
        let id = entry.object_id.clone();
        let scope = entry.scope;
        if let Some(old_entry) = self.entries.insert(id.clone(), entry) {
            if old_entry.scope != scope {
                if let Some(ids) = self.scope_index.get_mut(&old_entry.scope) {
                    ids.retain(|i| i != &id);
                }
                self.scope_index.entry(scope).or_default().push(id);
            }
        } else {
            self.scope_index.entry(scope).or_default().push(id);
        }
    }

    pub fn remove(&mut self, object_id: &str) {
        if let Some(entry) = self.entries.remove(object_id) {
            if let Some(ids) = self.scope_index.get_mut(&entry.scope) {
                ids.retain(|id| id != object_id);
            }
        }
    }

    pub fn remove_by_prefix(&mut self, prefix: &str) {
        let ids_to_remove: Vec<String> = self
            .entries
            .keys()
            .filter(|id| id.starts_with(prefix))
            .cloned()
            .collect();
        for id in ids_to_remove {
            self.remove(&id);
        }
    }

    /// 按「每个出现位置」返回命中。
    pub fn search(
        &self,
        query: &str,
        scope: SearchScope,
        limit: usize,
        cursor: Option<&str>,
        context: &SearchContext,
    ) -> SearchResultPage {
        self.search_selected(query, scope.into(), limit, cursor, context)
    }

    pub(crate) fn search_selected(
        &self,
        query: &str,
        scope: SearchSelection,
        limit: usize,
        cursor: Option<&str>,
        context: &SearchContext,
    ) -> SearchResultPage {
        self.search_with_authorization(query, scope, limit, cursor, context, None)
    }

    /// 受限授权搜索。授权过滤发生在候选集形成后、命中匹配与分页之前，
    /// 因此游标只会遍历授权范围内的数据。
    pub fn search_authorized(
        &self,
        query: &str,
        scope: SearchScope,
        limit: usize,
        cursor: Option<&str>,
        context: &SearchContext,
        authorization: &SearchAuthorization,
    ) -> SearchResultPage {
        self.search_with_authorization(
            query,
            scope.into(),
            limit,
            cursor,
            context,
            Some(authorization),
        )
    }

    fn search_with_authorization(
        &self,
        query: &str,
        scope: SearchSelection,
        limit: usize,
        cursor: Option<&str>,
        context: &SearchContext,
        authorization: Option<&SearchAuthorization>,
    ) -> SearchResultPage {
        let query = query.trim();
        if query.is_empty() {
            return SearchResultPage::default();
        }
        let limit = limit.clamp(1, 200);
        let query_folded: String = query.chars().flat_map(char::to_lowercase).collect();
        if query_folded.is_empty() {
            return SearchResultPage::default();
        }

        let scopes = scope.scopes();
        let all_entries = scopes
            .is_none()
            .then_some(&self.entries)
            .into_iter()
            .flat_map(HashMap::values);
        let scoped_entries = scopes
            .into_iter()
            .flatten()
            .filter_map(|scope| self.scope_index.get(scope))
            .flatten()
            .filter_map(|id| self.entries.get(id));

        let mut hits = Vec::new();
        for entry in all_entries.chain(scoped_entries) {
            if authorization.is_some_and(|authorization| !authorization.allows(&entry.target)) {
                continue;
            }
            let (search_title, mut search_body) = searchable_fields(entry.scope);
            // 设置命中后定位到控件，不按标题或说明的每个字符位置拆成多条。
            let once_per_item = entry.scope == SearchScope::Setting;

            if search_title && !entry.title.is_empty() {
                let (title_folded, title_map) = fold_with_offsets(&entry.title);
                for (start, end) in
                    find_all_occurrences(&title_folded, &query_folded, title_map.as_deref())
                {
                    let exact = entry.title.trim().eq_ignore_ascii_case(query);
                    let score = base_text_score(entry.scope, SearchField::Title)
                        + context_boost(entry.scope, &entry.target, context)
                        + if exact { 1.5 } else { 0.0 };
                    hits.push(RankedHit {
                        entry,
                        start,
                        end,
                        field: SearchField::Title,
                        score,
                    });
                    if once_per_item {
                        search_body = false;
                        break;
                    }
                }
            }

            if search_body && !entry.body.is_empty() && !(search_title && entry.body == entry.title)
            {
                let (body_folded, body_map) = fold_with_offsets(&entry.body);
                for (start, end) in
                    find_all_occurrences(&body_folded, &query_folded, body_map.as_deref())
                {
                    let score = base_text_score(entry.scope, SearchField::Body)
                        + context_boost(entry.scope, &entry.target, context);
                    hits.push(RankedHit {
                        entry,
                        start,
                        end,
                        field: SearchField::Body,
                        score,
                    });
                    if once_per_item {
                        break;
                    }
                }
            }
        }

        let query_hash = cursor_hash(query, scope, context, authorization);
        let mut start_index = 0;
        let mut sorted_for_legacy_cursor = false;
        if let Some(raw_cursor) = cursor {
            match serde_json::from_str::<SearchCursor>(raw_cursor) {
                Ok(parsed) if parsed.query_hash == query_hash => {
                    // 沿排序键继续，即使索引更新已删除游标对应的命中。
                    hits.retain(|hit| is_after_cursor(hit, &parsed));
                }
                Ok(_) => {} // 查询身份变化时从头开始。
                Err(_) => {
                    // 旧游标只给 ID，按完整排序后首次出现的位置继续。
                    hits.sort_by(compare_hits);
                    sorted_for_legacy_cursor = true;
                    if let Some(position) = hits
                        .iter()
                        .position(|hit| hit.entry.object_id == raw_cursor)
                    {
                        start_index = position + 1;
                    }
                }
            }
        }

        let has_more = hits.len() - start_index > limit;
        if start_index == hits.len() {
            return SearchResultPage::default();
        }
        if !sorted_for_legacy_cursor {
            if has_more {
                // 只找出当前页的命中，再对这部分排序。
                hits.select_nth_unstable_by(limit, compare_hits);
                hits.truncate(limit);
            }
            hits.sort_by(compare_hits);
        }
        let lookup = PathLookup::build(&self.entries, &self.scope_index);
        let items: Vec<_> = hits
            .into_iter()
            .skip(start_index)
            .take(limit)
            .map(|hit| hit.into_result(&lookup))
            .collect();
        let next_cursor = if has_more {
            items.last().and_then(|last| {
                serde_json::to_string(&SearchCursor {
                    query_hash,
                    score: last.score,
                    object_id: last.object_id.clone(),
                    field: last.field,
                    byte_start: last.byte_start,
                })
                .ok()
            })
        } else {
            None
        };

        SearchResultPage { items, next_cursor }
    }

    pub fn entry_count(&self) -> usize {
        self.entries.len()
    }

    pub fn scope_count(&self, scope: SearchScope) -> usize {
        self.scope_index
            .get(&scope)
            .map(|ids| ids.len())
            .unwrap_or(0)
    }

    /// Return current annotation IDs for one project so a refreshed projection
    /// can delete derived entries whose backing record disappeared.
    pub fn annotation_object_ids_for_project(&self, project_id: &str) -> Vec<String> {
        let prefix = format!("annotation:{project_id}:");
        let mut ids: Vec<_> = self
            .entries
            .iter()
            .filter(|(id, _)| id.starts_with(&prefix))
            .map(|(id, _)| id.clone())
            .collect();
        ids.sort();
        ids
    }

    /// 在同一次独占更新中保留必要的旧条目、合并新条目、重建分类索引。
    ///
    /// 保留条目的正文仍由原索引持有，不复制。重复 ID 以最后插入的新条目为准。
    pub(crate) fn rebuild_entries(
        &mut self,
        entries: Vec<IndexEntry>,
        mut retain: impl FnMut(&IndexEntry) -> bool,
    ) {
        self.entries.retain(|_, entry| retain(entry));
        self.entries.extend(
            entries
                .into_iter()
                .map(|entry| (entry.object_id.clone(), entry)),
        );
        self.scope_index.clear();
        for (id, entry) in &self.entries {
            self.scope_index
                .entry(entry.scope)
                .or_default()
                .push(id.clone());
        }
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.scope_index.clear();
    }
}
