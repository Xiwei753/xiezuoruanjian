use cpp::cpp;

use std::borrow::Cow;
use std::sync::Arc;

// Issue #810 评论 5932233052 问题1: qchar_offset_to_byte_offset 和 QString 不再在此
// 模块使用（prepare_animation_visuals_from_layout 改为 raster-only，不再做 QChar→byte
// 转换，也不再从 C++ buffer 读取 cluster raw_font_fingerprint 返回 QString）。
use super::chunked_vec::PersistentChunkedVec;
use super::engine::{get_font_ascent, get_font_descent, prepare_paragraph_visual_snapshot};
use super::paragraph_height_index::{ParagraphHeightIndex, ParagraphOffsetIndex};
use super::types::{CaretAffinity, CaretRect, ParagraphId, VisualLine};
use super::viewport_prefetch_margin;

// ── Qt 文本布局模块：Canonical document visual snapshot ──

#[derive(Clone, Debug)]
pub struct CanonicalClusterSnapshot {
    pub document_byte_start: usize,
    pub document_byte_end: usize,
    /// Paragraph-local QChar range used by the QTextLine that shaped this cluster.
    pub qchar_start: usize,
    pub qchar_end: usize,
    pub source_rect_x: f64,
    pub source_rect_y: f64,
    pub source_rect_w: f64,
    pub source_rect_h: f64,
    pub glyph_count: usize,
    pub raw_font_fingerprint: String,
    pub is_rtl: bool,
    pub first_glyph_index: u32,
    pub cluster_text: String,
}

#[derive(Clone)]
pub struct CursorXMapEntry {
    pub qchar_pos: usize,
    pub x_leading: f64,
    pub x_trailing: f64,
}

#[derive(Clone)]
pub struct CanonicalLineSnapshot {
    pub qchar_start: usize,
    pub qchar_end: usize,
    pub document_byte_start: usize,
    pub document_byte_end: usize,
    pub x_pos: f64,
    pub width: f64,
    pub ascent: f64,
    pub descent: f64,
    pub x_end_trailing: f64,
    pub(crate) image: Option<std::sync::Arc<crate::editor::layout::texture_image::LineImage>>,
    pub clusters: Vec<CanonicalClusterSnapshot>,
    /// Indices into `clusters`, sorted by paragraph-local UTF-8 byte range for range queries.
    pub cluster_byte_order: Vec<usize>,
    pub cursor_x_map: Vec<CursorXMapEntry>,
    // Issue #785 评论 5857873894 修改 2a: 稳定行身份字段。
    // prepare_animation_visuals_from_layout 按 (generation, cache_slot, qtextline_idx)
    // 从 QTextLayout 提取动画视觉，但 inject_animation_visuals_into_snapshot 之前只按
    // document_byte_start 猜目标行，找不到就静默跳过。新增段落文档起点 + 段落内
    // qtextline_idx 作为稳定行身份，inject 时按同一身份精确匹配，避免行身份漂移。
    // paragraph_document_byte_start = 该行所属段落在文档中的 byte 起始偏移。
    pub paragraph_document_byte_start: usize,
    // qtextline_idx = 该视觉行在所属段落 QTextLayout 中的 line index。
    pub qtextline_idx: i32,
}

#[derive(Clone)]
pub struct CanonicalParagraphSnapshot {
    pub paragraph_text: String,
    pub paragraph_document_byte_start: usize,
    pub lines: Vec<CanonicalLineSnapshot>,
    pub index_map: crate::editor::paragraph_index_map::ParagraphIndexMap,
}

/// Issue #810 评论 5932233052 问题1: 动画 raster 视觉 — 只携带 QImage 和稳定行身份，
/// 不携带 cluster。
///
/// 从类型上断掉"动画提取复用 CanonicalLineSnapshot 顺手把 cluster 填回去"的路。
/// cluster 几何现在由基础 canonical 排版直接产出（engine.rs 中 cluster 提取始终执行），
/// `prepare_animation_visuals_from_layout` 只负责提取可延迟的 QImage/纹理，
/// `inject_animation_visuals_into_snapshot` 只注入 image，不再覆盖 cluster。
///
/// Issue #901 第十七轮问题3: `paragraph_slot` 是段落编号（cache_slot），
/// 用于 inject 时直接索引 `doc_snapshot.paragraphs[paragraph_slot]` 精确匹配目标行。
/// 不再用 `paragraph_document_byte_start`（现已是段落编号语义，但字段名易误用为全文 byte）。
/// `paragraph_slot` + `qtextline_idx` 是稳定行身份。
#[derive(Clone)]
pub struct AnimationRasterVisual {
    pub(crate) image: Option<std::sync::Arc<crate::editor::layout::texture_image::LineImage>>,
    pub paragraph_slot: usize,
    pub qtextline_idx: i32,
}

/// Issue #901 第十三轮问题1+2+6: 段落前缀偏移索引 — 维护段落文本长度（byte 和 qchar）
/// 的前缀和，作为段首绝对坐标的权威来源。
///
/// 增量编辑时只更新受影响段的长度，后续段的起始偏移由前缀和自动反映，
/// 不逐段写 `document_byte_start`，也不再用 SuffixTransform 记录平移量。
///
/// 消费方（hit_test、scene renderer 等）通过 `paragraph_offset_index` 获取段首
/// byte/qchar 坐标，通过 `ParagraphHeightIndex` 获取段首 y 坐标。

#[derive(Clone)]
pub struct CanonicalDocumentVisualSnapshot {
    pub text_revision: u64,
    pub font_size: f64,
    pub font_family: String,
    pub line_spacing: f64,
    pub text_indent: f64,
    pub padding: f64,
    pub width: f64,
    pub dpr: f64,
    /// Issue #901 第三十六轮问题3+4: 用 `Arc<PersistentChunkedVec>` 共享段落根，
    /// `Clone` 通过 `Arc::clone` O(1) 共享，splice 只重建受影响块 O(B + n/B)。
    /// 需要修改时用 `Arc::make_mut` COW（refcount==1 原地改，refcount>1 clone 新副本）。
    pub paragraphs: std::sync::Arc<PersistentChunkedVec<CanonicalParagraphSnapshot>>,
    /// Issue #901 第三十六轮问题3: 用 `Arc<PersistentChunkedVec>` 共享视觉行数据，
    /// splice 只重建受影响块 O(B + n/B)，不 memmove 后缀全部行。
    /// `LayoutSnapshot.lines` 和本字段通过 `Arc::clone` 共享同一份数据。
    ///
    /// Issue #901 第十三轮问题1+2+6: `visual_lines` 全部是已物化的绝对坐标。
    /// 移除了 SuffixTransform 机制——增量编辑时后缀段的绝对坐标就地更新，
    /// 不再依赖延迟物化的 delta 变换。这修复了连续编辑覆盖未物化 delta 的问题（问题2），
    /// 也消除了 find_vl_idx_with_suffix "先试新值失败试旧值"导致的段落误认（问题1）。
    pub visual_lines: Arc<PersistentChunkedVec<VisualLine>>,
    /// Issue #901 第十三轮问题1+2+6: 段落前缀偏移索引 — 段首 byte/qchar 坐标的权威来源。
    ///
    /// 维护每段 byte/qchar 长度的前缀和。段首绝对坐标 = `paragraph_offset_index.paragraph_byte_start(idx)`。
    /// 增量编辑时只更新受影响段的长度（O(k log n)），后续段的起始偏移由前缀和自动反映。
    ///
    /// Issue #901 第二十一轮问题5: 用 `Arc` 共享，避免每笔增量排版 clone O(段落数)。
    /// 无变化复用路径（`prev_snapshot_text_matches`）和 `to_layout_snapshot` 通过
    /// `Arc::clone` O(1) 共享。增量排版路径用 `Arc::make_mut` COW（refcount==1 原地改）。
    pub paragraph_offset_index: std::sync::Arc<ParagraphOffsetIndex>,
    /// Issue #901 第十四轮问题1: 段落高度索引 — 段首 y 坐标权威来源。
    /// 消费方通过 `padding + height_index.paragraph_top_y(cache_slot) + line.y`
    /// 计算文档级绝对 y 坐标。
    /// Issue #901 第二十九轮复核阻塞4: 用 Arc 共享，避免每笔 clone O(段落数)。
    pub height_index: std::sync::Arc<ParagraphHeightIndex>,
    /// Issue #901 第十八轮问题4: ParagraphId → 当前段落 slot 映射。
    /// `materialize_line` 优先用此映射解析 slot，不依赖需要遍历后缀行更新的 `cache_slot`。
    /// 增量编辑拆段/合段后，后缀行的 `cache_slot` 可能过时，但 `paragraph_id` 不变，
    /// 通过此映射查到新 slot。`ParagraphId::INVALID` 不存入映射，
    /// `materialize_line` 遇到 INVALID 回退到 `cache_slot`。
    /// Issue #901 第十九轮问题5: Arc 共享，避免 to_layout_snapshot 中 clone O(段落数)。
    /// Issue #901 第二十一轮问题4: Arc::clone 共享持久维护的映射，O(1)。
    /// Issue #901 第三十四轮缺口2: 改用 ChunkedSlotMap，paragraph_id_to_slot_arc()
    /// 直接 Arc::clone O(1)，不再 to_hash_map() 全章物化。消费方用 `.slot(id)` 查询。
    pub paragraph_id_to_slot: std::sync::Arc<super::chunked_vec::ChunkedSlotMap>,
    /// Issue #901 第二十一轮问题2: 段落行数前缀索引（Fenwick 树）。
    ///
    /// 替代旧的 `paragraph_id_to_line_range: Arc<HashMap<ParagraphId, (usize, usize)>>`。
    /// 旧 HashMap 以全局 visual_lines 数组下标为绝对值，却只对改动段更新，
    /// 换行造成行数变化时全部后缀段范围仍指向旧下标。
    ///
    /// 改用 Fenwick 树维护每段 `visual_line_count` 的前缀和：
    /// - 段落 `i` 的行范围 `[paragraph_line_start(i), paragraph_line_end(i))`。
    /// - 前面段行数变化时，后缀段的行范围由前缀和自动平移。
    /// - 查视口时 O(log n) 前缀和查询，不需要反向扫描整个 HashMap。
    /// - Issue #901 第二十二轮问题4: Arc 共享行数前缀索引，O(1) clone。
    pub paragraph_line_count_index:
        std::sync::Arc<super::paragraph_height_index::ParagraphLineCountIndex>,
}

impl CanonicalDocumentVisualSnapshot {
    /// Issue #901 第十四轮问题1: 将段内相对坐标物化为文档级绝对坐标。
    /// Issue #901 第十五轮问题5a: `global_id` 参数保证行 ID 全局唯一。
    /// 物化时用 visual_lines 中的索引作为全局 id，不再依赖段内 ordinal，
    /// 避免受影响段新行与后缀未改行 id 冲突。
    fn materialize_line(&self, line: &VisualLine, global_id: usize) -> VisualLine {
        // Issue #901 第二十轮阻塞1+3: 用 logical_slot 查前缀索引得到段首绝对坐标。
        // logical_slot 是当前文档次序，与 paragraph_offset_index / height_index 的
        // 索引一致。cache_slot 保持原值（Qt 物理槽），传给 C++ qt_cache。
        // 优先用 paragraph_id_to_slot 映射解析 logical_slot（插段后后缀行 logical_slot
        // 可能过时，但 paragraph_id 不变，通过映射查到新 logical_slot）。
        let logical_slot = if line.paragraph_id != ParagraphId::INVALID {
            self.paragraph_id_to_slot
                .slot(line.paragraph_id)
                .unwrap_or(line.logical_slot as usize)
        } else {
            line.logical_slot as usize
        };
        let para_byte_start = self
            .paragraph_offset_index
            .paragraph_byte_start(logical_slot);
        let para_qchar_start = self
            .paragraph_offset_index
            .paragraph_qchar_start(logical_slot);
        let para_top_y = self.padding + self.height_index.paragraph_top_y(logical_slot);
        VisualLine {
            byte_start: line.byte_start + para_byte_start,
            byte_end: line.byte_end + para_byte_start,
            qchar_start: line.qchar_start + para_qchar_start,
            qchar_end: line.qchar_end + para_qchar_start,
            y: line.y + para_top_y,
            para_start: para_byte_start,
            id: global_id,
            hard_break: line.hard_break,
            x: line.x,
            width: line.width,
            height: line.height,
            para_text: line.para_text.clone(),
            qtextline_idx: line.qtextline_idx,
            para_qchar_start: line.para_qchar_start,
            para_qchar_end: line.para_qchar_end,
            line_wrap_width: line.line_wrap_width,
            line_indent_x: line.line_indent_x,
            para_indent: line.para_indent,
            x_end_trailing: line.x_end_trailing,
            qt_ascent: line.qt_ascent,
            qt_descent: line.qt_descent,
            // Issue #901 第二十轮阻塞3: cache_slot 保持原值（Qt 物理槽）。
            cache_slot: line.cache_slot,
            // Issue #901 第二十轮阻塞1+3: logical_slot 用解析后的当前文档次序。
            logical_slot: logical_slot as i32,
            // Issue #901 第十八轮问题4: 保留原行稳定段落身份。
            paragraph_id: line.paragraph_id,
            // Issue #901 第三十轮问题1: 保留原行 layout epoch。
            layout_epoch: line.layout_epoch,
            // Issue #901 第三十一轮问题1: 保留原行 has_qt_layout 标志。
            has_qt_layout: line.has_qt_layout,
        }
    }

    /// Issue #901 第十四轮问题1: 获取单行绝对坐标。
    ///
    /// `visual_lines` 存储段内相对坐标，本方法物化为文档级绝对坐标后返回。
    /// Issue #901 第十五轮问题5a: 行 id 用 visual_lines 中的索引（全局唯一）。
    pub fn resolve_visual_line(&self, idx: usize) -> VisualLine {
        match self.visual_lines.get(idx) {
            Some(vl) => self.materialize_line(vl, idx),
            None => VisualLine {
                id: 0,
                byte_start: 0,
                byte_end: 0,
                qchar_start: 0,
                qchar_end: 0,
                hard_break: true,
                x: 0.0,
                y: 0.0,
                width: 0.0,
                height: self.font_size * self.line_spacing,
                para_text: String::new(),
                para_start: 0,
                qtextline_idx: 0,
                para_qchar_start: 0,
                para_qchar_end: 0,
                line_wrap_width: 0.0,
                line_indent_x: 0.0,
                para_indent: 0.0,
                x_end_trailing: 0.0,
                qt_ascent: 0.0,
                qt_descent: 0.0,
                cache_slot: 0,
                logical_slot: 0,
                paragraph_id: super::types::ParagraphId::INVALID,
                layout_epoch: 0,
                has_qt_layout: false,
            },
        }
    }

    /// Issue #901 第十四轮问题1: 空操作 — 物化在 resolved_visual_lines 中完成。
    pub fn materialize_suffix_in_place(&mut self) {
        // 物化在 resolved_visual_lines / resolve_visual_line 中按需完成。
    }

    /// Issue #901 第十四轮问题1: 返回 visual_lines 的物化绝对坐标 Cow 视图。
    ///
    /// `visual_lines` 存储段内相对坐标，本方法通过 `paragraph_offset_index` + `height_index`
    /// 物化为文档级绝对坐标。消费方（cursor_rect 等）直接使用返回的绝对坐标。
    /// Issue #901 第十五轮问题5a: 行 id 用 visual_lines 中的索引（全局唯一）。
    pub fn resolved_visual_lines(&self) -> Cow<'_, [VisualLine]> {
        if self.visual_lines.is_empty() {
            return Cow::Owned(Vec::new());
        }
        let materialized: Vec<VisualLine> = self
            .visual_lines
            .iter()
            .enumerate()
            .map(|(idx, line)| self.materialize_line(line, idx))
            .collect();
        Cow::Owned(materialized)
    }

    /// Issue #901 第十五轮问题5b: 物化 `[start, end)` 范围内的行为绝对坐标。
    ///
    /// 与 `resolved_visual_lines` 的区别：只物化指定范围的行，不物化整章，
    /// 避免每帧 O(整章) 物化。`start`/`end` 是 `visual_lines` 中的索引（半开区间）。
    /// 越界索引被 clamp 到 `visual_lines.len()`，`start >= end` 返回空 Vec。
    pub fn resolve_visual_line_range(&self, start: usize, end: usize) -> Vec<VisualLine> {
        if start >= end || start >= self.visual_lines.len() {
            return Vec::new();
        }
        let end = end.min(self.visual_lines.len());
        (start..end)
            .map(|idx| self.materialize_line(&self.visual_lines[idx], idx))
            .collect()
    }

    /// Issue #901 第十五轮问题5b: 物化视口内可见行的绝对坐标。
    ///
    /// 用 `ParagraphHeightIndex` 二分找到可见段范围 `[first_para, last_para_excl)`，
    /// 再用 `cache_slot` 在未物化的 `visual_lines` 上二分查找定位行索引范围，
    /// 只物化可见段内的行（加 `viewport_prefetch_margin` 边距）。
    ///
    /// 与 `resolved_visual_lines` 的区别：只物化视口附近行，不物化整章。
    /// 返回的行可能包含少量视口外的边缘行（首尾段落的边缘行），
    /// 消费方需自行跳过视口外的行（与原 `resolved_visual_lines` 消费方一致）。
    ///
    /// 无 `height_index` 时退化为物化所有行（与 `resolved_visual_lines` 行为一致）。
    pub fn resolve_viewport_visual_lines(&self, scroll_y: f64, viewport_h: f64) -> Vec<VisualLine> {
        if self.visual_lines.is_empty() {
            return Vec::new();
        }
        let margin = viewport_prefetch_margin(self.font_size, self.line_spacing, viewport_h);
        let visible_top = scroll_y - margin;
        let visible_bottom = scroll_y + viewport_h + margin;

        if !self.height_index.is_empty() {
            let (first_para, last_para_excl) = self
                .height_index
                .paragraphs_in_y_range(visible_top, visible_bottom);
            if first_para < last_para_excl {
                // Issue #901 第二十轮阻塞1: 用 paragraph_id_to_line_range 查行范围，
                // 替换 raw partition_point(cache_slot)。
                let (start_idx, end_idx) = compute_line_range_from_logical_slots_canonical(
                    self,
                    first_para,
                    last_para_excl,
                );
                return self.resolve_visual_line_range(start_idx, end_idx);
            }
            return Vec::new();
        }

        // 无 height_index：退化为物化所有行。
        self.resolved_visual_lines().into_owned()
    }

    /// Issue #901 第十五轮问题5b: 物化指定段落的所有行为绝对坐标。
    ///
    /// 用 `paragraph_id_to_line_range` 查行范围，只物化该段落的行。
    /// `para_slot` 是段落在 `height_index` 中的索引（= `VisualLine.logical_slot`）。
    pub fn resolve_paragraph_visual_lines(&self, para_slot: usize) -> Vec<VisualLine> {
        if self.visual_lines.is_empty() {
            return Vec::new();
        }
        // Issue #901 第二十轮阻塞1: 用 paragraph_id_to_line_range 查行范围，
        // 替换 raw partition_point(cache_slot)。
        let (start_idx, end_idx) =
            compute_line_range_from_logical_slots_canonical(self, para_slot, para_slot + 1);
        self.resolve_visual_line_range(start_idx, end_idx)
    }

    /// Issue #1062 三.2：动画快照唯一允许物化的行集合 = 视口（含与
    /// `LineSnapshotBuilder` 相同的边距）∪ 本次编辑受影响段落。
    ///
    /// 动画路径（`build_editor_layout_snapshot_with_canonical` 等）此前对整章调用
    /// `resolved_visual_lines()`，长文每笔 IME commit 都会把整章 `VisualLine`
    /// 物化一遍。本方法把物化范围收口到"快照真正会保留的行"：
    /// - 视口段范围用 `height_index.paragraphs_in_y_range` O(log n) 二分；
    /// - 受影响段范围用 `paragraph_offset_index.byte_to_paragraph` O(log n) 定位，
    ///   屏幕外被推到视口外的行也要保留（动画旧/新几何需要）；
    /// - 两者并集连续，再一次性 `resolve_visual_line_range` 物化，不逐行扫描全章。
    ///
    /// 无高度/偏移索引时退化为全章物化（与原行为一致，只发生在首帧/invalidate 后）。
    /// 快照构建按行再做一次视口裁剪，所以本方法返回的是超集，不会漏掉快照行。
    pub fn resolve_viewport_and_affected_visual_lines(
        &self,
        scroll_y: f64,
        viewport_h: f64,
        affected_range: Option<(usize, usize)>,
    ) -> Vec<VisualLine> {
        if self.visual_lines.is_empty() {
            return Vec::new();
        }
        if self.height_index.is_empty() || self.paragraph_offset_index.is_empty() {
            return self.resolved_visual_lines().into_owned();
        }

        let margin = viewport_prefetch_margin(self.font_size, self.line_spacing, viewport_h);
        let (mut first, mut last_excl) = self
            .height_index
            .paragraphs_in_y_range(scroll_y - margin, scroll_y + viewport_h + margin);

        if let Some((start, end)) = affected_range {
            // 零长度 range（光标处插入）用 start 自身定位段落；与
            // `LineSnapshotBuilder::affected_paragraph_slot_range` 的分母语义一致。
            let paragraph_count = self.paragraph_offset_index.len();
            let last_byte = end.saturating_sub(1).max(start);
            let affected_first = self
                .paragraph_offset_index
                .byte_to_paragraph(start)
                .min(paragraph_count.saturating_sub(1));
            let affected_last = self
                .paragraph_offset_index
                .byte_to_paragraph(last_byte)
                .min(paragraph_count.saturating_sub(1));
            first = first.min(affected_first);
            last_excl = last_excl.max(affected_last + 1);
        }

        let paragraph_count = self.paragraphs.len();
        let first = first.min(paragraph_count);
        let last_excl = last_excl.min(paragraph_count);
        if first >= last_excl {
            return Vec::new();
        }
        let (start_idx, end_idx) = self.paragraph_visual_line_range(first, last_excl);
        self.resolve_visual_line_range(start_idx, end_idx)
    }

    /// Issue #901 第二十轮阻塞1: 返回 `[first_logical_slot, last_logical_slot_excl)`
    /// 段落范围对应的 `visual_lines` 行索引范围 `[start_idx, end_idx)`。
    ///
    /// 优先用 `paragraph_id_to_line_range` 索引定位行范围，避免在插段/合段后
    /// 复用后缀行的 raw `logical_slot` 上做 `partition_point` 二分查找找错。
    /// 若索引为空（旧路径/fallback），退化为 `partition_point(logical_slot)`。
    ///
    /// 调用方拿到 `(start_idx, end_idx)` 后可用 `resolve_visual_line(idx)` 逐行物化。
    pub fn paragraph_visual_line_range(
        &self,
        first_logical_slot: usize,
        last_logical_slot_excl: usize,
    ) -> (usize, usize) {
        compute_line_range_from_logical_slots_canonical(
            self,
            first_logical_slot,
            last_logical_slot_excl,
        )
    }

    pub fn cursor_rect(
        &self,
        cursor_byte: usize,
        affinity: CaretAffinity,
        scroll_y: f64,
        viewport_h: f64,
    ) -> CaretRect {
        // Issue #901 第十六轮问题2: 用 paragraph_offset_index O(log n) 定位段落，
        // 只物化该段和前一段的视觉行，不遍历全章 resolved_visual_lines。
        let line = self.find_caret_line(cursor_byte, affinity);

        let cursor_x = self.cursor_x_from_canonical(&line, cursor_byte, affinity);
        let (cursor_y_doc, cursor_h) =
            super::engine::cursor_rect_for_line(&line, self.font_size, &self.font_family);
        let cursor_y = cursor_y_doc - scroll_y;
        let visible = cursor_y + cursor_h > 0.0 && cursor_y < viewport_h.max(1.0);

        // Issue #712: baseline_y 从 QTextLine 的真实 ascent/descent 计算。
        let baseline_y_doc =
            super::engine::text_baseline_y(&line, self.font_size, &self.font_family);
        let baseline_y = baseline_y_doc - scroll_y;

        CaretRect {
            x: cursor_x,
            y: cursor_y,
            h: cursor_h,
            visual_line_id: line.id,
            visible,
            baseline_y,
        }
    }

    /// Issue #901 第十六轮问题2: 在 CanonicalDocumentVisualSnapshot 中按需物化找到光标所在行。
    ///
    /// 用 `paragraph_offset_index.byte_to_paragraph` O(log n) 定位段落，
    /// 只物化该段和前一段的视觉行（处理段边界光标），不遍历全章。
    /// `paragraph_offset_index` 为空时退化为全章物化。
    fn find_caret_line(&self, cursor_byte: usize, affinity: CaretAffinity) -> VisualLine {
        let fallback = || VisualLine {
            id: 0,
            byte_start: 0,
            byte_end: 0,
            qchar_start: 0,
            qchar_end: 0,
            hard_break: true,
            x: 0.0,
            y: 0.0,
            width: 0.0,
            height: self.font_size * self.line_spacing,
            para_text: String::new(),
            para_start: 0,
            qtextline_idx: 0,
            para_qchar_start: 0,
            para_qchar_end: 0,
            line_wrap_width: 0.0,
            line_indent_x: 0.0,
            para_indent: 0.0,
            x_end_trailing: 0.0,
            qt_ascent: 0.0,
            qt_descent: 0.0,
            cache_slot: 0,
            logical_slot: 0,
            paragraph_id: super::types::ParagraphId::INVALID,
            layout_epoch: 0,
            has_qt_layout: false,
        };

        if self.visual_lines.is_empty() {
            return fallback();
        }

        if !self.paragraph_offset_index.is_empty() {
            let para_slot = self.paragraph_offset_index.byte_to_paragraph(cursor_byte);
            // 物化 para_slot-1 和 para_slot 两个段的行（处理段边界光标）
            let start_slot = para_slot.saturating_sub(1);
            let end_slot = para_slot + 1;
            // Issue #901 第二十轮阻塞1: 用 paragraph_id_to_line_range 查行范围，
            // 替换 raw partition_point(cache_slot)。
            let (start_idx, end_idx) =
                compute_line_range_from_logical_slots_canonical(self, start_slot, end_slot);
            let lines = self.resolve_visual_line_range(start_idx, end_idx);

            for (local_idx, line) in lines.iter().enumerate() {
                if super::hit_test::line_contains_cursor_with_affinity(
                    &lines,
                    local_idx,
                    cursor_byte,
                    affinity,
                ) {
                    return line.clone();
                }
            }
            return lines.last().cloned().unwrap_or_else(fallback);
        }

        // paragraph_offset_index 为空，退化为全章物化
        let resolved = self.resolved_visual_lines();
        let lines_slice = resolved.as_ref();
        for (idx, line) in lines_slice.iter().enumerate() {
            if super::hit_test::line_contains_cursor_with_affinity(
                lines_slice,
                idx,
                cursor_byte,
                affinity,
            ) {
                return line.clone();
            }
        }
        lines_slice.last().cloned().unwrap_or_else(fallback)
    }

    /// Issue #722 评论 5748596920 问题1: canonical caret 文档坐标入口。
    ///
    /// 与 `cursor_rect` 的区别：返回的 `y` / `baseline_y` 是文档坐标（不减 scroll_y），
    /// `visible` 始终为 true。供正文事务 caret track 使用，使 caret track 与
    /// AnimatedSlice/StaticPatch 文档坐标系一致。
    pub fn cursor_rect_doc(&self, cursor_byte: usize, affinity: CaretAffinity) -> CaretRect {
        // Issue #901 第十六轮问题2: 用 paragraph_offset_index O(log n) 定位段落，
        // 只物化该段和前一段的视觉行，不遍历全章 resolved_visual_lines。
        let line = self.find_caret_line(cursor_byte, affinity);

        let cursor_x = self.cursor_x_from_canonical(&line, cursor_byte, affinity);
        let (cursor_y_doc, cursor_h) =
            super::engine::cursor_rect_for_line(&line, self.font_size, &self.font_family);
        let baseline_y_doc =
            super::engine::text_baseline_y(&line, self.font_size, &self.font_family);

        CaretRect {
            x: cursor_x,
            y: cursor_y_doc,
            h: cursor_h,
            visual_line_id: line.id,
            visible: true,
            baseline_y: baseline_y_doc,
        }
    }

    fn cursor_x_from_canonical(
        &self,
        line: &VisualLine,
        cursor_byte: usize,
        affinity: CaretAffinity,
    ) -> f64 {
        if line.para_text.is_empty() {
            if line.width > 0.0 && cursor_byte == line.byte_end {
                return line.x + line.width;
            }
            return line.x;
        }

        // Issue #901 第二十轮阻塞3: 用 line.logical_slot 直接索引 paragraphs，
        // 不再用 line.cache_slot（Qt 物理槽，与 paragraphs 数组索引不对应）。
        // paragraph_document_byte_start 现已是段落编号（slot），不是全文 byte offset，
        // 旧的 `p.paragraph_document_byte_start <= cursor_byte` 比较会因单位不匹配
        // 导致第二段以后找不到段落，函数直接 return line.x，造成光标定位行首。
        let slot = line.logical_slot as usize;
        let para = match self.paragraphs.get(slot) {
            Some(p) => p,
            None => return line.x,
        };

        // 用 paragraph_offset_index 计算段首 byte offset（全文坐标）。
        // line 是物化后的视觉行，line.para_start 也是段首全文 byte offset，
        // 但优先用 paragraph_offset_index 作为权威来源；index 为空时回退到 line.para_start。
        let para_byte_start = if !self.paragraph_offset_index.is_empty() {
            self.paragraph_offset_index.paragraph_byte_start(slot)
        } else {
            line.para_start
        };
        let cursor_in_para = cursor_byte.saturating_sub(para_byte_start);

        let cursor_qchar =
            super::engine::byte_offset_to_qchar_offset(&para.paragraph_text, cursor_in_para);

        // Issue #722 评论 5747719529 改法 3: 软换行边界必须使用已经选中的那条
        // QTextLine，不要用包含区间 find。软换行边界同时等于上一行 end 和下一行
        // start，包含区间 find 会先命中上一行，再把上一行行尾 X 套到下一行 Y。
        // 直接使用已选中的 line.qtextline_idx：从对应 paragraph 的
        // canonical.lines[line.qtextline_idx as usize] 取 cursor_x_map，再按
        // CaretAffinity::Leading/Trailing 取这一条实际视觉行上的 X。静态布局路径
        // 本来就是按 qtextline_idx + QTextLine::cursorToX() 算，canonical 动画路径
        // 必须和它完全一致。
        let canonical_line: Option<&CanonicalLineSnapshot> =
            if line.qtextline_idx >= 0 && (line.qtextline_idx as usize) < para.lines.len() {
                // explicit_line: 直接用已选中的视觉行的 qtextline_idx 索引 canonical lines。
                let indexed_line = &para.lines[line.qtextline_idx as usize];
                Some(indexed_line)
            } else {
                // qtextline_idx 无效时回退到按 qchar 范围匹配（半开区间，避免软换行
                // 边界同时命中两行）。只在 qtextline_idx 未被正确设置时才会走到这里。
                para.lines
                    .iter()
                    .find(|cl| cl.qchar_start <= cursor_qchar && cursor_qchar < cl.qchar_end)
            };

        match canonical_line {
            Some(cl) => {
                let use_trailing =
                    affinity == CaretAffinity::Upstream && cursor_byte == line.byte_end;
                let entry = cl.cursor_x_map.iter().find(|m| m.qchar_pos == cursor_qchar);
                let x_in_line = match entry {
                    Some(m) => {
                        if use_trailing {
                            m.x_trailing
                        } else {
                            m.x_leading
                        }
                    }
                    None => {
                        if let Some(last) = cl.cursor_x_map.last() {
                            if use_trailing {
                                last.x_trailing
                            } else {
                                last.x_leading
                            }
                        } else {
                            0.0
                        }
                    }
                };
                let x = line.x + x_in_line;

                if x <= line.x + 0.5
                    && line.byte_start != line.byte_end
                    && affinity == CaretAffinity::Upstream
                    && cursor_byte == line.byte_end
                    && line.x_end_trailing > 0.0
                {
                    return line.x + line.x_end_trailing;
                }

                x
            }
            None => line.x,
        }
    }

    pub fn to_layout_snapshot(&self) -> super::types::LayoutSnapshot {
        super::types::LayoutSnapshot {
            text_revision: self.text_revision,
            text_ptr: 0,
            text_len: 0,
            width: self.width,
            font_size: self.font_size as f32,
            font_family: self.font_family.clone(),
            line_spacing: self.line_spacing as f32,
            text_indent: self.text_indent as f32,
            padding: self.padding as f32,
            // Issue #901 第九轮阻塞5: Arc::clone 共享视觉行数据，不 clone Vec。
            lines: Arc::clone(&self.visual_lines),
            // Issue #901 第十四轮问题1: 段落偏移和高度索引。
            // Issue #901 第二十一轮问题5: Arc 共享偏移索引。
            paragraph_offset_index: std::sync::Arc::new(
                super::paragraph_height_index::ParagraphOffsetIndex::new(),
            ),
            height_index: std::sync::Arc::new(
                super::paragraph_height_index::ParagraphHeightIndex::new(),
            ),
            // Issue #658 评论 5620035970 问题 2: 动画路径不直接渲染此 snapshot，
            // generation 填 0 表示不用于 rebuild_text_node_from_paragraphs。
            layout_generation: 0,
            // Issue #901 第十九轮问题1: 从 canonical snapshot 继承 ParagraphId → slot 映射。
            // Issue #901 第十九轮问题5: Arc 共享，O(1) clone 而非 O(段落数)。
            // Issue #901 第二十一轮问题4: Arc::clone 共享持久映射，O(1)。
            paragraph_id_to_slot: std::sync::Arc::clone(&self.paragraph_id_to_slot),
            // Issue #901 第二十二轮问题4: Arc::clone 共享，O(1)。
            paragraph_line_count_index: std::sync::Arc::clone(&self.paragraph_line_count_index),
        }
    }
}

// 本文件只留 snapshot 的数据结构与其构造方法；
//   - ffi.rs：thread_local 排版缓冲的取值 shim（image 物理尺寸）
//   - prepare.rs：五条 snapshot 组装入口 + 动画纹理注入
// prepare.rs 里的公开入口在这里重导出，`layout/mod.rs` 的 re-export 不用改。
// Issue #810 评论 5932233052 问题1: prepare_animation_visuals_from_layout 改为
// raster-only 后，ffi.rs 只保留 image 物理尺寸读取 shim，cluster/cursor_x_map
// 读取 shim 已删除（被新实现替代的旧入口直接删除，AGENTS.md）。
mod ffi;
mod prepare;

pub use prepare::{
    inject_animation_visuals_into_snapshot, prepare_affected_paragraphs_visual_snapshot,
    prepare_animation_visuals_from_layout, prepare_document_visual_snapshot,
    prepare_document_visual_snapshot_scoped, prepare_incremental_visual_snapshot,
};
// Issue #810 评论 5932233052 问题1: AnimationRasterVisual 定义在本模块（pub struct），
// 外部通过 canonical_snapshot::AnimationRasterVisual 访问，无需额外 re-export。

/// Issue #901 第二十一轮问题2: 通过 logical_slot 范围计算 visual_lines 行范围。
///
/// `first_logical_slot..last_logical_slot_excl` 是文档次序段落范围。
/// 用 `paragraph_line_count_index`（Fenwick 树）的前缀和 O(log n) 查询：
/// - `start_idx = paragraph_line_count_index.paragraph_line_start(first_logical_slot)`
/// - `end_idx = paragraph_line_count_index.paragraph_line_start(last_logical_slot_excl)`
///
/// 前面段行数变化时，后缀段的行范围由前缀和自动平移，不需要逐段更新绝对行下标，
/// 也不需要反向扫描整个 `paragraph_id_to_slot` HashMap。
/// 若索引为空（旧路径/fallback），退化为 `partition_point(logical_slot)`。
fn compute_line_range_from_logical_slots_canonical(
    snapshot: &CanonicalDocumentVisualSnapshot,
    first_logical_slot: usize,
    last_logical_slot_excl: usize,
) -> (usize, usize) {
    // Issue #901 第二十一轮问题2: 优先用 paragraph_line_count_index 前缀和。
    if !snapshot.paragraph_line_count_index.is_empty() {
        let start_idx = snapshot
            .paragraph_line_count_index
            .paragraph_line_start(first_logical_slot);
        let end_idx = snapshot
            .paragraph_line_count_index
            .paragraph_line_start(last_logical_slot_excl);
        return (start_idx, end_idx);
    }

    // Fallback: 用 logical_slot 二分查找。
    let start_idx = snapshot
        .visual_lines
        .partition_point(|l| l.logical_slot < first_logical_slot as i32);
    let end_idx = snapshot
        .visual_lines
        .partition_point(|l| l.logical_slot < last_logical_slot_excl as i32);
    (start_idx, end_idx)
}
