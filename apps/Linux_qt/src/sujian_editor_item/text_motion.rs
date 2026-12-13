//! Issue #919：正文吞吐动画的唯一本地计划。
//!
//! 本模块取代 #901 的整章 `visual_canvas` 视觉状态机。它只回答一个问题：
//! **这一次编辑，哪些局部字形片段需要在若干毫秒内从中途显示出来**
//! （吐字 / 吞字 / 位移），并按同一个 `progress` 采样出本帧要画的局部覆盖层
//! 和静态层要挖掉的孔洞。
//!
//! Issue #919 重做：移除逐字纹理身份匹配（原 `VisibleFragment` 的
//! `byte_range + source_revision + glyph_id + shaping`），改用
//! `VisualSlice` / `SliceMotion` 以 `display_patches` 的删除/插入/未改区间分类。
//! 遮罩与位移直接使用旧/新排版画面，不再按字节位置把不同字形认成同一字。
//!
//! 边界：
//! - 只持有局部片段的几何与源纹理引用，不创建/删除任何 Qt `QSGNode`。
//! - 不重建整屏文字；`old_layout` / `new_layout` 分别给出编辑前后的局部
//!   cluster 几何（文档坐标）与源 UV，未变化部分不产生任何命令。
//! - 只有一个动画进度：`sample()` 里 `p = clamp((now-started)/duration, 0, 1)`
//!   计算一次，吐字/吞字/位移共用。
//! - 新旧字形按 `QTextLayout` 的 cluster 边界（Core 的 UTF-8 byte range）
//!   整体区分，不猜半个字节。

use super::layout_snapshot::{EditorLayoutSnapshot, ShapingIdentity, SourceRect};
use super::qt_text_node::AnimationClipRect;
use super::render_plan::TextAnimationGlyphInfo;
use super::snapshot_id::LineSnapshotId;
use crate::editor::layout::viewport_prefetch_margin;
use writer_core::editor::EditorEditResult;

/// Issue #904：字形片段使用的本地矩形（文档坐标），与静态层同坐标系。
pub(crate) type LocalRect = SourceRect;

/// Issue #904：裁剪推进方向。
///
/// - `LeftToRight`：从左侧边界向右露出（普通输入）。
/// - `RightToLeft`：从右侧边界向左露出（Backspace 从右往左吞）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ClipDirection {
    LeftToRight,
    RightToLeft,
}

/// Issue #919 复核：运动类别，用于 `DrawnSlice` 记录本帧实际显示的运动类型，
/// 供连续编辑重定向时判断如何接续。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(crate) enum MotionKind {
    #[default]
    Reveal,
    Conceal,
    Shift,
}

/// Issue #904：一个局部字形片段的源纹理引用（快照 id + 纹理内 UV）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SnapshotRef {
    pub snapshot_id: LineSnapshotId,
    /// 源行纹理内的 UV（像素，已含 DPR）。
    pub source_uv: LocalRect,
}

/// Issue #919：一个局部视觉片段：源纹理引用 + 文档坐标矩形。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct VisualSlice {
    pub source: SnapshotRef,
    pub rect: LocalRect,
}

/// Issue #919：三类局部动画，共用同一个 progress。
///
/// 不再携带 `byte_range` / `glyph_id` / `shaping` 等逐字身份字段。
/// `byte_range` 仅用于连续编辑重定向时轻量片段关联，不是逐字身份。
#[derive(Clone, Debug)]
pub(crate) enum SliceMotion {
    /// 新字逐渐露出（输入/粘贴）。
    ///
    /// `start_clip` 是动画起点的原始 mask clip（viewport 裁剪前）：progress=0 时
    /// 可见宽度 = `start_clip.w`，progress=1 时扩到 `new.rect` 满宽。连续输入重定向
    /// 时 `start_clip` 取自上一帧 `DrawnSlice.mask_clip`，位置/宽度都继承，不从
    /// `new.rect` 边界重新造遮罩。
    Reveal {
        new: VisualSlice,
        direction: ClipDirection,
        start_clip: LocalRect,
        byte_range: (usize, usize),
        /// 本片段的 shaping 指纹（new 版），用于连续编辑接续时确认同一份字形。
        shaping_identity: ShapingIdentity,
    },
    /// 旧字逐渐被覆盖（删除）。
    ///
    /// `start_clip` 是动画起点的原始 mask clip（viewport 裁剪前）：progress=0 时
    /// 可见宽度 = `start_clip.w`，progress=1 时缩到 0。连续删除重定向时 `start_clip`
    /// 取自上一帧 `DrawnSlice.mask_clip`，裁剪起止位置继承，不从 `old.rect` 边界
    /// 重新造遮罩——已有 clip 被视口/上一动画局部裁过时，下笔不会把可见部分移到
    /// 旧矩形另一边。
    Conceal {
        old: VisualSlice,
        direction: ClipDirection,
        start_clip: LocalRect,
        byte_range: (usize, usize),
        /// 本片段的 shaping 指纹（old 版），用于连续编辑接续时确认同一份字形。
        shaping_identity: ShapingIdentity,
    },
    /// 未删 cluster 从 `from` 积到 `to`（行内位移/换行/段落回流）。
    /// 坐标 = `(lerp(from.x,to.x,p), lerp(from.y,to.y,p))`，宽高固定为 new 版尺寸，
    /// 采样 new 版字形纹理。只插值位置不缩放字形。
    Shift {
        new: VisualSlice,
        from: LocalRect,
        to: LocalRect,
        byte_range: (usize, usize),
        /// 本片段的 shaping 指纹（new 版），用于连续编辑接续时确认同一份字形。
        shaping_identity: ShapingIdentity,
    },
}

impl SliceMotion {
    /// 该片段的运动类别。
    fn motion_kind(&self) -> MotionKind {
        match self {
            SliceMotion::Reveal { .. } => MotionKind::Reveal,
            SliceMotion::Conceal { .. } => MotionKind::Conceal,
            SliceMotion::Shift { .. } => MotionKind::Shift,
        }
    }

    /// 该片段的所属字节范围（用于连续编辑重定向时轻量片段关联）。
    fn byte_range(&self) -> (usize, usize) {
        match self {
            SliceMotion::Reveal { byte_range, .. } => *byte_range,
            SliceMotion::Conceal { byte_range, .. } => *byte_range,
            SliceMotion::Shift { byte_range, .. } => *byte_range,
        }
    }

    /// 该片段的 shaping 指纹（用于连续编辑接续时确认同一份字形）。
    fn shaping_identity(&self) -> &ShapingIdentity {
        match self {
            SliceMotion::Reveal {
                shaping_identity, ..
            } => shaping_identity,
            SliceMotion::Conceal {
                shaping_identity, ..
            } => shaping_identity,
            SliceMotion::Shift {
                shaping_identity, ..
            } => shaping_identity,
        }
    }

    /// 该片段的裁剪方向（Shift 无裁剪方向，返回 None）。
    fn direction(&self) -> Option<ClipDirection> {
        match self {
            SliceMotion::Reveal { direction, .. } => Some(*direction),
            SliceMotion::Conceal { direction, .. } => Some(*direction),
            SliceMotion::Shift { .. } => None,
        }
    }

    /// 该片段的运动包络矩形（与视口求交用）。
    fn motion_rect(&self) -> LocalRect {
        match self {
            SliceMotion::Reveal { new, .. } => new.rect,
            SliceMotion::Conceal { old, .. } => old.rect,
            SliceMotion::Shift { from, to, .. } => union_rect(from, to),
        }
    }

    /// 该片段引用的源纹理 id。
    fn source_snapshot_id(&self) -> LineSnapshotId {
        match self {
            SliceMotion::Reveal { new, .. } => new.source.snapshot_id,
            SliceMotion::Conceal { old, .. } => old.source.snapshot_id,
            SliceMotion::Shift { new, .. } => new.source.snapshot_id,
        }
    }

    /// 该片段引用的完整源纹理引用（snapshot_id + source_uv），用于精确区分
    /// 不同旧视觉源（同 byte_range 但不同 snapshot/UV 的旧图不能互相继承）。
    fn source_ref(&self) -> &SnapshotRef {
        match self {
            SliceMotion::Reveal { new, .. } => &new.source,
            SliceMotion::Conceal { old, .. } => &old.source,
            SliceMotion::Shift { new, .. } => &new.source,
        }
    }

    /// 静态层排除矩形（Reveal 排除新位置，Shift 排除目标位置，Conceal 不排除）。
    fn static_exclusion(&self) -> Option<AnimationClipRect> {
        match self {
            SliceMotion::Reveal { new, .. } => Some(AnimationClipRect {
                x: new.rect.x,
                y: new.rect.y,
                w: new.rect.w,
                h: new.rect.h,
                snapshot_id: new.source.snapshot_id,
            }),
            SliceMotion::Shift { new, to, .. } => Some(AnimationClipRect {
                x: to.x,
                y: to.y,
                w: to.w,
                h: to.h,
                snapshot_id: new.source.snapshot_id,
            }),
            SliceMotion::Conceal { .. } => None,
        }
    }
}

/// Issue #919：上一次真正画出的局部视觉片段（用于连续编辑重定向）。
///
/// 记录本帧实际显示的 `VisualSlice`、文档坐标 rect、有效 clip 矩形、运动类别
/// 和所属字节范围，供下一笔编辑从当前可见画面继续。
#[derive(Clone, Debug)]
#[allow(dead_code)] // 保留入口: 协议/平台兼容保留。
pub(crate) struct DrawnSlice {
    pub slice: VisualSlice,
    /// 当前可见宽度（视口裁剪后，用于判断旧图是否仍在途）。
    pub visible_width: f64,
    /// 本帧有效裁剪矩形（视口裁剪后，文档坐标 x/y/w/h）。
    pub clip_rect: LocalRect,
    /// Issue #919 复核 5：`sample()` 产生的原始 mask clip（视口裁剪前）。
    ///
    /// 下一笔接续时用它的左右边界和宽度作为动画起点，而不是仅用 `visible_width`
    /// 从源矩形边界重新造遮罩。视口/上一动画局部裁过时，`clip_rect` 的位置与
    /// `mask_clip` 不同；只用 `visible_width` 会让下笔把可见部分移到旧矩形另一边。
    pub mask_clip: LocalRect,
    /// 运动类别（用于连续编辑重定向时判断如何接续）。
    pub motion_kind: MotionKind,
    /// 所属字节范围（用于连续编辑时轻量片段关联）。
    pub byte_range: (usize, usize),
    /// 本片段的 shaping 指纹：接续时确认与本次新片段是同一份内容/字体 shaping，
    /// 同 byte_range 但字形变了必须保留旧图退场、新图从零露出。
    pub shaping_identity: ShapingIdentity,
    /// 本片段的裁剪方向：旧 Conceal 继续吞时沿用原方向，不用本次编辑方向。
    pub direction: ClipDirection,
}

/// Issue #919：上一次真正提交显示的局部画面。
#[derive(Clone, Debug)]
#[allow(dead_code)] // 保留入口: 协议/平台兼容保留。
pub(crate) struct LocalDrawnFrame {
    pub session: u64,
    pub revision: u64,
    pub slices: Vec<DrawnSlice>,
}

/// Issue #904 复核 1：受影响段落以下的可见段落只做整体 y 位移。
///
/// 复用已有 `QSGTransformNode` 从旧 y 插值到新 y，不逐字复制纹理；
/// 动画结束（progress=1）时偏移回到 0，直接留在目标矩阵。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ParagraphMove {
    pub paragraph_id: u64,
    pub from_y: f64,
    pub to_y: f64,
}

impl ParagraphMove {
    /// 当前进度下相对目标位置的额外 y 偏移（结束为 0）。
    fn offset_at(&self, progress: f64) -> f64 {
        (self.from_y - self.to_y) * (1.0 - progress)
    }
}

/// Issue #919：一次编辑产生的唯一动画对象。
#[derive(Clone, Debug)]
pub(crate) struct TextMotion {
    pub slices: Vec<SliceMotion>,
    pub started_ms: f64,
    pub duration_ms: u32,
    pub session: u64,
    pub target_revision: u64,
    /// 动画最终裁剪到的视口（文档坐标）。
    pub viewport: LocalRect,
    /// 静态层需排除的目标字形矩形（Reveal 的新位置 / Shift 的目标位置）。
    ///
    /// 与 progress 无关：从过渡开始到结束都固定排除新 canonical 的完整 target
    /// 字形，即使 progress=0 尚无可见动画像素。Conceal 是旧字，不在此列。
    pub static_exclusions: Vec<AnimationClipRect>,
    /// 本计划接管所需全部动画源纹理 id；缺任一纹理则不接管（静态层画完整
    /// canonical），两层用同一标志做对称决策。
    pub required_textures: Vec<LineSnapshotId>,
    /// 协同模式下光标在同一 progress 上插值：起点/终点取布局真实 caret 几何。
    pub caret_from: Option<(f64, f64)>,
    pub caret_to: Option<(f64, f64)>,
    /// 受影响段落以下、仅整体 y 变化的可见段落：按同一 progress 平移其
    /// 已有 transform，不生成逐字覆盖层。
    pub paragraph_moves: Vec<ParagraphMove>,
}

/// Issue #904：`TextMotion::sample()` 的一帧结果。
#[derive(Clone, Debug, Default)]
pub(crate) struct TextMotionFrame {
    /// 静态层需要排除的局部矩形（固定 target，与 progress 无关）。
    pub static_holes: Vec<AnimationClipRect>,
    /// 本帧要画的局部文字覆盖层（位置/UV/clip 已算好）。
    pub overlays: Vec<TextAnimationGlyphInfo>,
    /// 本帧接管所需的动画源纹理 id。
    pub required_textures: Vec<LineSnapshotId>,
    /// 本帧仍活动的整体段落 y 偏移（progress 未走完时非空）。
    pub paragraph_y_offsets: Vec<(u64, f64)>,
    pub finished: bool,
    pub needs_next_frame: bool,
    /// 协同模式下正文动画推进到的光标采样点（文档坐标）。
    pub caret_sample: Option<(f64, f64)>,
}

impl TextMotion {
    /// Issue #919：构造或重定向一次局部动画。
    ///
    /// 返回 `None` 表示这次编辑没有可动画的局部片段（纯光标移动等），
    /// 调用方应直接走静态绘制。
    ///
    /// 以 `edit.display_patches` 分类：
    /// - `replace_byte_range`（旧坐标）交旧布局 → `Conceal`（只用旧版画面）；
    /// - `inserted_byte_range`（新坐标）交新布局 → `Reveal`（只用新版画面）；
    /// - patch 外未改区间 → 用偏移映射在 old/new 布局中定位，几何不同则 `Shift`
    ///   （`from`=旧 rect, `to`=新 rect, 采样 new 版字形纹理）。
    ///
    /// `last_drawn` 用于连续快速输入：由于移除了逐字身份匹配，重定向简化为
    /// 从当前可见画面继续，不再按 byte_range 匹配旧遮罩。
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn begin_or_retarget(
        edit: &EditorEditResult,
        old_layout: Option<&EditorLayoutSnapshot>,
        new_layout: &EditorLayoutSnapshot,
        last_drawn: Option<&LocalDrawnFrame>,
        now_ms: f64,
        duration_ms: u32,
        session: u64,
        viewport: LocalRect,
        // 视口预取边距按字号/行距计算（至少两行正文），与排版同一口径。
        font_size: f64,
        line_spacing: f64,
    ) -> Option<Self> {
        let (old_start, old_end, new_start, new_end) = edit_ranges(edit)?;
        if old_start == old_end && new_start == new_end {
            return None;
        }

        let direction = conceal_direction(edit);

        // 新侧布局片段（含 byte_range / VisualSlice / paragraph_id）。
        let new_spans = layout_spans(new_layout, (new_start, new_end));
        // 旧侧布局片段。
        let old_spans: Vec<LayoutSpan> = match old_layout {
            Some(layout) => layout_spans(layout, (old_start, old_end)),
            None => Vec::new(),
        };

        // Issue #919 复核 1：连续快速输入/删除重定向。
        // 把 last_drawn 的 slices 作为旧当前视觉源：还在吐的沿已露出宽度继续，
        // 正在吞的沿当前有效 clip 继续，Shift 从已经插值显示的 rect 接新目标。
        // 保留上一帧仍在屏幕上的旧版本纹理至本次动画不再引用为止。
        // Issue #919 复核 2：同 byte_range 可能同时有 Reveal+Conceal（同长度替换），
        // 用 Vec 允许同位置多条 DrawnSlice 并存，使用时按 motion_kind 筛选。
        let last_drawn_map: std::collections::HashMap<(usize, usize), Vec<&DrawnSlice>> =
            last_drawn
                .filter(|frame| frame.session == session)
                .map(|frame| {
                    let mut map: std::collections::HashMap<(usize, usize), Vec<&DrawnSlice>> =
                        std::collections::HashMap::new();
                    for ds in &frame.slices {
                        map.entry(ds.byte_range).or_default().push(ds);
                    }
                    map
                })
                .unwrap_or_default();

        // 受影响段落 id（用于整体段落位移候选）。
        let mut affected_ids: Vec<u64> = Vec::new();
        for span in new_spans.iter().chain(old_spans.iter()) {
            if span.paragraph_id != 0 {
                affected_ids.push(span.paragraph_id);
            }
        }
        // Issue #919 复核 2：从 display_patches 直接确定真正内容变更的稳定 ParagraphId
        // 集合（旧/新版分别找，不把 layout_spans 扩展取到的未改后续行算成内容已改）。
        let content_changed_ids = content_changed_paragraph_ids(edit, old_layout, new_layout);
        // collect_paragraph_moves 只输出未变内容、纯整体移动的段落。
        let paragraph_moves = collect_paragraph_moves(
            old_layout,
            new_layout,
            &viewport,
            &affected_ids,
            font_size,
            line_spacing,
        )
        .into_iter()
        .filter(|m| !content_changed_ids.contains(&m.paragraph_id))
        .collect::<Vec<_>>();
        // moved_paragraphs 直接取最终的 paragraph_moves，不再过滤一份、渲染另一份。
        // 同一段落只能由一种位移路径接管。
        let moved_paragraphs: Vec<u64> = paragraph_moves.iter().map(|m| m.paragraph_id).collect();

        let mut slices: Vec<SliceMotion> = Vec::new();
        let mut consumed_old: Vec<bool> = vec![false; old_spans.len()];
        // Issue #919 复核 5：已被本计划 Conceal 接管的旧视觉源（snapshot_id + source_uv）。
        // 第一遍为替换旧字退场加的 Conceal 和第二遍为本轮被替换旧字加的 Conceal 不能
        // 对同一旧视觉源各加一份——否则"甲"吐到一半被"乙"替换时，半个"甲"退场一次、
        // 完整"甲"又退场一次，旧字瞬间补全、两张旧纹理覆盖，产生闪字/重影。
        let mut claimed_conceal_sources: Vec<SnapshotRef> = Vec::new();

        // 第一遍：对每个新片段分类 Reveal / Shift。
        for new_span in &new_spans {
            // 交给整体段落位移的段落，不生成逐字覆盖层。
            if moved_paragraphs.contains(&new_span.paragraph_id) {
                continue;
            }
            // 落在某个 patch 的 inserted_byte_range 内 → Reveal（新字露出）。
            if inserted_in_patch(edit, new_span.byte_range) {
                // Issue #919 复核 3：新插入的字从 last_drawn 查找同 byte_range 的
                // 未完成 Reveal。必须核对 shaping_identity：相同字形才继承已露宽度
                // （连续输入同一位置继续吐）；不同字形说明是替换/输入法换字，旧图退场
                // （Conceal 沿用原方向从当前 mask clip 继续吞到 0）+ 新图从零露出。
                // byte_range 只做候选定位，不单独作为接续判据。
                // 复核 5：start_clip 取自上一帧 mask_clip（视口裁剪前的原始动画遮罩），
                // 不只用 visible_width 从源矩形边界重新造遮罩。
                let last_reveal = last_drawn_map
                    .get(&new_span.byte_range)
                    .and_then(|v| v.iter().find(|ds| ds.motion_kind == MotionKind::Reveal));
                let start_clip = match last_reveal {
                    Some(ds)
                        if ds
                            .shaping_identity
                            .is_same_shaping(&new_span.shaping_identity) =>
                    {
                        // 同一字形：连续输入同一位置，从上一帧 mask clip 继续吐。
                        ds.mask_clip
                    }
                    Some(ds) if ds.visible_width > 0.01 => {
                        // 不同字形但旧图仍在途：旧图退场 + 新图从零露出。
                        // 登记此旧视觉源已由 Conceal 接管，第二遍不再为同一源加 Conceal。
                        claimed_conceal_sources.push(ds.slice.source);
                        slices.push(SliceMotion::Conceal {
                            old: ds.slice,
                            direction: ds.direction,
                            start_clip: ds.mask_clip,
                            byte_range: ds.byte_range,
                            shaping_identity: ds.shaping_identity.clone(),
                        });
                        mask_rect(&new_span.slice.rect, ClipDirection::LeftToRight, 0.0)
                    }
                    _ => mask_rect(&new_span.slice.rect, ClipDirection::LeftToRight, 0.0),
                };
                slices.push(SliceMotion::Reveal {
                    new: new_span.slice,
                    direction: ClipDirection::LeftToRight,
                    start_clip,
                    byte_range: new_span.byte_range,
                    shaping_identity: new_span.shaping_identity.clone(),
                });
                continue;
            }
            // patch 外未改区间的新侧：用偏移映射映回旧坐标，找旧片段配 Shift。
            // Issue #919：起点用右偏映射、终点用左偏映射，避免删除边界处未改
            // 文本被错映到删除后坐标而误判成 Reveal（见 new_to_old_byte_end）。
            let old_byte_range = (
                new_to_old_byte(edit, new_span.byte_range.0),
                new_to_old_byte_end(edit, new_span.byte_range.1),
            );

            // Issue #919 复核 1：连续编辑重定向——先查 last_drawn 中是否有同
            // 旧 byte_range 的未完成动画，从当前可见画面接续。
            // 复核 2：同 byte_range 可能并存 Reveal+Conceal，先查 Reveal 再查 Shift。
            let last_vec = last_drawn_map.get(&old_byte_range);
            // 先查未完成 Reveal（连续输入同一位置继续吐）
            let last_reveal = last_vec.and_then(|v| {
                v.iter()
                    .find(|ds| ds.motion_kind == MotionKind::Reveal)
                    .copied()
            });
            if let Some(last) = last_reveal {
                // Issue #919 复核 3：必须核对 shaping_identity，不同字形不能继承。
                if last
                    .shaping_identity
                    .is_same_shaping(&new_span.shaping_identity)
                    && last.visible_width < new_span.slice.rect.w - 0.01
                {
                    // 上一笔还在吐同一字形，本笔继续吐到满宽。
                    if let Some(idx) = old_spans
                        .iter()
                        .position(|s| s.byte_range == old_byte_range)
                    {
                        consumed_old[idx] = true;
                    }
                    slices.push(SliceMotion::Reveal {
                        new: new_span.slice,
                        direction: ClipDirection::LeftToRight,
                        start_clip: last.mask_clip,
                        byte_range: new_span.byte_range,
                        shaping_identity: new_span.shaping_identity.clone(),
                    });
                    continue;
                }
            }
            // 再查 Shift（从当前位移接续）
            // Issue #919 复核 16：合并 Shift 的接续。merge_adjacent_shifts() 把多条
            // Shift 合为一条（如"乙"(9..12)+"丙"(12..15) → (9,15)），sample() 只产出
            // 合并后的单条 DrawnSlice。下一笔编辑逐 cluster 枚举 new_spans，"乙"的
            // old_byte_range=(9,12) 精确查 last_drawn_map 找不到合并键 (9,15)。
            // 先精确匹配，再遍历查找包含 old_byte_range 的合并 Shift，从合并 mask_clip
            // 中按 cluster 在合并 UV 中的相对偏移还原当前 cluster 的当前显示位置。
            // 先找本轮 old_span（patch 外未改区间对应的旧片段），供合并 Shift
            // 核对来源 snapshot_id / source_uv 是否属于已提交的合并源。
            let old_span_match = old_spans
                .iter()
                .enumerate()
                .find(|(i, s)| !consumed_old[*i] && s.byte_range == old_byte_range);
            // Issue #919 复核 18：精确 Shift 也必须核对来源 snapshot_id + UV，不能
            // 只凭 byte-range 恰好相同就认成同一张画面。与 find_merged_shift 共享
            // 同一套来源判断：精确匹配要求 snapshot_id 相同且 UV 精确相等；合并匹配
            // 要求 snapshot_id 相同且 UV 包含。否则上一已提交帧里一条与 old_byte_range
            // 恰好相等、但来自不同 layout revision/行图的未合并 Shift 会直接命中，把
            // 不相干的 last.mask_clip 作为本字的 from，或在 shaping 不同分支拿
            // last.slice 生成 Conceal。old_span_match 为 None 时无来源可核对，精确
            // 匹配不成立，只走合并匹配。
            let last_shift_exact = if let Some((_, old_span)) = old_span_match {
                last_vec.and_then(|v| {
                    v.iter()
                        .find(|ds| {
                            ds.motion_kind == MotionKind::Shift
                                && ds.slice.source.snapshot_id == old_span.slice.source.snapshot_id
                                && uv_eq(
                                    &ds.slice.source.source_uv,
                                    &old_span.slice.source.source_uv,
                                )
                        })
                        .copied()
                })
            } else {
                None
            };
            #[allow(clippy::unnecessary_unwrap)]
            let last_merged = if last_shift_exact.is_none() && old_span_match.is_some() {
                let idx = old_span_match.unwrap().0;
                find_merged_shift(
                    &last_drawn_map,
                    old_byte_range,
                    &old_spans[idx].slice.source,
                )
            } else {
                None
            };
            let last_shift = last_shift_exact.or(last_merged);
            if let Some(last) = last_shift {
                // 上一笔在位移，本笔从当前已插值显示的 rect 接新目标。
                if let Some((idx, _)) = old_span_match {
                    consumed_old[idx] = true;
                    let old_span = &old_spans[idx];
                    let from_merged_shift = last_merged.is_some();
                    // Issue #919 复核 15/16：Shift 接续的起点取上一帧未裁剪的
                    // 当前画面位置。精确匹配时 = `last.mask_clip`（`sample()` 对
                    // Shift 产生的完整插值 rect）；合并匹配时由
                    // `restore_cluster_rect` 从合并 `mask_clip` 还原当前 cluster
                    // 的插值位置。还原用 `old_span` 的 UV（与合并片段同源），
                    // 不用 `new_span` 的 UV（新布局中 cluster 可能独占一行，UV 从
                    // 0 开始，无法在合并 UV 中定位）。不用视口裁剪后的 `clip_rect`：
                    // 被视口裁掉一部分的位移字形，若用 `clip_rect` 的可见边缘当起点、
                    // 再按 new 版固定宽度绘制，可见部分会被挪到视口边缘，内容切片错位。
                    let shift_from = if from_merged_shift {
                        restore_cluster_rect(
                            &last.mask_clip,
                            &last.slice.source.source_uv,
                            &old_span.slice.source.source_uv,
                            &new_span.slice.rect,
                        )
                    } else {
                        last.mask_clip
                    };
                    // Issue #919 复核 3：shaping 不同则旧退出+新进入。
                    if old_span
                        .shaping_identity
                        .is_same_shaping(&new_span.shaping_identity)
                    {
                        let from = shift_from;
                        let to = new_span.slice.rect;
                        if !rect_approx_eq(&from, &to) {
                            slices.push(SliceMotion::Shift {
                                new: new_span.slice,
                                from,
                                to,
                                byte_range: new_span.byte_range,
                                shaping_identity: new_span.shaping_identity.clone(),
                            });
                        }
                    } else {
                        // Issue #919 复核 7/16：Shift 中途被替换（shaping 变化）时，
                        // 退场位置取上一帧真正显示的画面，而不是 old_span.slice.rect
                        // （上一笔编辑已排版完成的 canonical 目标位置）。正在 Shift
                        // 的字当前画在中途位置，从该位置以本次编辑遮罩方向生成旧图
                        // Conceal，避免从 canonical 目标位置突然开始退场而向目标方
                        // 向闪一下。新字仍从 new_span.slice 做 Reveal。
                        if from_merged_shift {
                            // 合并匹配：`last.slice` 是合并 VisualSlice（合并 UV/rect），
                            // 不能直接用作单 cluster Conceal。用 `old_span.slice` 的单
                            // cluster 源纹理，但 rect 取上一帧已插值显示的 `shift_from`
                            // （而非 `old_span.slice.rect` canonical 目标位置），
                            // `start_clip` 同样用 `shift_from`，使 Conceal 的 target
                            // 与 clip 对齐、有非零交集。否则跨行位移距离较大时，
                            // `old.rect`（canonical 终点）与 `start_clip`（插值位置）
                            // 不相交，`scene_graph_renderer` 做交集会跳过整个 glyph，
                            // 旧字从未开始吞就直接消失。
                            // 前提：find_merged_shift 已保证 old_span 的 UV 确实属于
                            // 已提交的合并源（snapshot_id + source_uv 包含核对）。
                            let old_at_current = VisualSlice {
                                source: old_span.slice.source,
                                rect: shift_from,
                            };
                            claimed_conceal_sources.push(old_at_current.source);
                            slices.push(SliceMotion::Conceal {
                                old: old_at_current,
                                direction,
                                start_clip: shift_from,
                                byte_range: old_span.byte_range,
                                shaping_identity: old_span.shaping_identity.clone(),
                            });
                        } else {
                            // 精确匹配：沿用上一帧的 slice 和 mask_clip。
                            claimed_conceal_sources.push(last.slice.source);
                            slices.push(SliceMotion::Conceal {
                                old: last.slice,
                                direction,
                                start_clip: last.mask_clip,
                                byte_range: old_span.byte_range,
                                shaping_identity: old_span.shaping_identity.clone(),
                            });
                        }
                        slices.push(SliceMotion::Reveal {
                            new: new_span.slice,
                            direction: ClipDirection::LeftToRight,
                            start_clip: mask_rect(
                                &new_span.slice.rect,
                                ClipDirection::LeftToRight,
                                0.0,
                            ),
                            byte_range: new_span.byte_range,
                            shaping_identity: new_span.shaping_identity.clone(),
                        });
                    }
                    continue;
                }
            }

            let matched = old_spans
                .iter()
                .enumerate()
                .find(|(i, s)| {
                    !consumed_old[*i]
                        && s.byte_range == old_byte_range
                        && !moved_paragraphs.contains(&s.paragraph_id)
                })
                .map(|(i, _)| i);
            match matched {
                Some(idx) => {
                    consumed_old[idx] = true;
                    let old_span = &old_spans[idx];
                    // Issue #919 复核 3：shaping 边界检查。
                    // shaping 不同 → 旧退出+新进入；相同且几何不同 → Shift。
                    if !old_span
                        .shaping_identity
                        .is_same_shaping(&new_span.shaping_identity)
                    {
                        claimed_conceal_sources.push(old_span.slice.source);
                        slices.push(SliceMotion::Conceal {
                            old: old_span.slice,
                            direction,
                            start_clip: old_span.slice.rect,
                            byte_range: old_span.byte_range,
                            shaping_identity: old_span.shaping_identity.clone(),
                        });
                        slices.push(SliceMotion::Reveal {
                            new: new_span.slice,
                            direction: ClipDirection::LeftToRight,
                            start_clip: mask_rect(
                                &new_span.slice.rect,
                                ClipDirection::LeftToRight,
                                0.0,
                            ),
                            byte_range: new_span.byte_range,
                            shaping_identity: new_span.shaping_identity.clone(),
                        });
                    } else if !rect_approx_eq(&old_span.slice.rect, &new_span.slice.rect) {
                        // shaping 相同、几何不同 → Shift（采样 new 版字形纹理）。
                        slices.push(SliceMotion::Shift {
                            new: new_span.slice,
                            from: old_span.slice.rect,
                            to: new_span.slice.rect,
                            byte_range: new_span.byte_range,
                            shaping_identity: new_span.shaping_identity.clone(),
                        });
                    }
                    // shaping 相同、几何相同：静态，不产生动画。
                }
                None => {
                    // 没有旧对应（新行/新段落/旧布局缺失）：归为 Reveal。
                    slices.push(SliceMotion::Reveal {
                        new: new_span.slice,
                        direction: ClipDirection::LeftToRight,
                        start_clip: mask_rect(
                            &new_span.slice.rect,
                            ClipDirection::LeftToRight,
                            0.0,
                        ),
                        byte_range: new_span.byte_range,
                        shaping_identity: new_span.shaping_identity.clone(),
                    });
                }
            }
        }

        // 第二遍：未被消费且被真正替换/删除的旧片段 → Conceal。
        // Issue #919 复核 5：已被第一遍 Conceal 接管的旧视觉源（claimed_conceal_sources）
        // 不再重复加 Conceal——同一旧图只退场一次，避免"甲"吐到一半被"乙"替换时
        // 上一帧半个"甲"退场一次、当前旧布局完整"甲"又退场一次的双 Conceal。
        for (idx, old_span) in old_spans.iter().enumerate() {
            if consumed_old[idx]
                || moved_paragraphs.contains(&old_span.paragraph_id)
                || !replaced_in_patch(edit, old_span.byte_range)
                || claimed_conceal_sources.contains(&old_span.slice.source)
            {
                continue;
            }
            // Issue #919 复核 3：连续删除重定向——只继承相同真实旧视觉源
            // （snapshot_id + source_uv 相同）的未完成 Conceal 的裁剪起点和方向，
            // 否则从自身完整旧图开始吞。不用 byte_range 单独作为接续判据：
            // 同位置但不同旧图（如上一笔删的字和本轮删的字碰巧同 byte_range）
            // 不能互相继承遮罩宽度。
            // 复核 5：start_clip 取自上一帧 mask_clip（视口裁剪前的原始动画遮罩），
            // 继承裁剪起止位置，不只继承 visible_width。
            // Issue #919 复核 6：以 old_span.slice.source 为键从上一帧找对应的
            // 当前真实显示图片，允许上一状态是 Reveal 或 Conceal。若命中且当前 clip
            // 有可见区域，则 start_clip=ds.mask_clip——半字正在露出时立即 Backspace，
            // 从已露遮罩继续吞到 0，不先把半字补成整字再吞（实际打字最常见的闪字）。
            // 此前是 Conceal 时沿用 ds.direction；此前是 Reveal 而现在发生删除时使用
            // 本次删除方向。已经从第一遍声明接管的同一源不再重复添加，沿用现有
            // claimed_conceal_sources（第二遍开头已含 source 跳过检查）。
            let inherited = last_drawn
                .filter(|f| f.session == session)
                .and_then(|frame| {
                    frame.slices.iter().find(|ds| {
                        ds.slice.source == old_span.slice.source && ds.visible_width > 0.01
                    })
                });
            let (start_clip, conceal_direction) = match inherited {
                Some(ds) if ds.motion_kind == MotionKind::Conceal => (ds.mask_clip, ds.direction),
                Some(ds) => (ds.mask_clip, direction),
                None => (old_span.slice.rect, direction),
            };
            slices.push(SliceMotion::Conceal {
                old: old_span.slice,
                direction: conceal_direction,
                start_clip,
                byte_range: old_span.byte_range,
                shaping_identity: old_span.shaping_identity.clone(),
            });
        }

        // Issue #919 复核 2：上一笔删除但仍在途的旧 Conceal——被删字已不在当前 Core
        // 正文，不会进入 old_spans；从 last_drawn 直接沿用其画面继续吞到 0。
        // 复核 3：每条旧 Conceal 的持有者由实际 source.snapshot_id + source_uv 区分；
        // 被上一笔删除的旧图是独立在途退出像素，不能因本轮 old_spans 的字节范围
        // 碰巧相同就跳过。继续使用它原本的 source + clip_rect + direction 从当前
        // 裁剪形状收至 0，不用本次编辑方向。
        if let Some(frame) = last_drawn.filter(|f| f.session == session) {
            for ds in &frame.slices {
                if ds.motion_kind != MotionKind::Conceal || ds.visible_width <= 0.01 {
                    continue;
                }
                // 已被本轮相同真实旧视觉源接管的跳过（第二遍用 source identity 继承）。
                if old_spans.iter().any(|s| s.slice.source == ds.slice.source) {
                    continue;
                }
                // 同 source 已被本计划 Conceal 接管的跳过。
                if slices.iter().any(|s| {
                    s.motion_kind() == MotionKind::Conceal && s.source_ref() == &ds.slice.source
                }) {
                    continue;
                }
                slices.push(SliceMotion::Conceal {
                    old: ds.slice,
                    direction: ds.direction,
                    start_clip: ds.mask_clip,
                    byte_range: ds.byte_range,
                    shaping_identity: ds.shaping_identity.clone(),
                });
            }
        }

        // Issue #919 复核 16：patch 外未改的连续文本按旧/新视觉行的连续片段
        // 分组——把同一旧/新视觉行、字节区间连续、源 UV 连续、位移向量相同的
        // 相邻 Shift 合并成一条连续 VisualSlice，而不是每个 cluster 各一条。
        slices = merge_adjacent_shifts(slices);

        // 视口过滤：Shift 用 from/to 并集，Reveal/Conceal 用自身矩形。
        slices.retain(|s| rects_intersect(&s.motion_rect(), &viewport));
        if slices.is_empty() && paragraph_moves.is_empty() {
            return None;
        }

        // 静态层排除矩形（与 progress 无关）。
        let static_exclusions: Vec<AnimationClipRect> =
            slices.iter().filter_map(|s| s.static_exclusion()).collect();

        // 所需源纹理：本次编辑涉及的全部片段。
        let mut required_textures: Vec<LineSnapshotId> = Vec::new();
        for s in &slices {
            let id = s.source_snapshot_id();
            if !required_textures.contains(&id) {
                required_textures.push(id);
            }
        }

        // 协同模式下光标共用同一 progress：起点/终点取布局真实 caret 几何。
        let caret_from = old_layout
            .and_then(|layout| layout.caret_rect_doc.as_ref())
            .map(|caret| (caret.x, caret.y));
        let caret_to = new_layout
            .caret_rect_doc
            .as_ref()
            .map(|caret| (caret.x, caret.y));

        Some(TextMotion {
            slices,
            started_ms: now_ms,
            duration_ms,
            session,
            target_revision: edit.new_revision.value(),
            viewport,
            static_exclusions,
            required_textures,
            caret_from,
            caret_to,
            paragraph_moves,
        })
    }

    /// Issue #919：按同一个 `progress` 采样本帧的局部覆盖层与静态孔洞。
    ///
    /// `p = ease_out_cubic(clamp((now-started)/duration, 0, 1))` 只算一次，
    /// Reveal/Conceal/Shift 共用：
    /// - Reveal 可见宽度 = `rect.w * p`；
    /// - Conceal 可见宽度 = `rect.w * (1-p)`；
    /// - Shift 坐标 = `from + (to-from)*p`，不裁剪宽度，只位移。
    pub(crate) fn sample(&self, now_ms: f64) -> TextMotionFrame {
        let raw = if self.duration_ms == 0 {
            1.0
        } else {
            ((now_ms - self.started_ms) / f64::from(self.duration_ms)).clamp(0.0, 1.0)
        };
        let progress = ease_out_cubic(raw);
        let finished = raw >= 1.0;

        // 过渡结束：不再挖孔、不再画覆盖层、段落位移偏移回到 0（留在目标矩阵）；
        // 同一帧静态层恢复完整 canonical。
        if finished {
            return TextMotionFrame {
                static_holes: Vec::new(),
                overlays: Vec::new(),
                required_textures: self.required_textures.clone(),
                paragraph_y_offsets: Vec::new(),
                finished: true,
                needs_next_frame: false,
                caret_sample: self.caret_to,
            };
        }

        let mut overlays = Vec::with_capacity(self.slices.len());
        for motion in &self.slices {
            // Issue #919 复核 5：mask_clip 是 sample() 产生的原始动画遮罩（视口裁剪前），
            // 传给 TextAnimationGlyphInfo → DrawnSlice，供下一笔接续时继承裁剪起止位置，
            // 不只用视口裁剪后的 visible_width 从源矩形边界重新造遮罩。
            let (target_rect, source_uv, clip_rect, mask_clip) = match motion {
                SliceMotion::Reveal {
                    new,
                    direction,
                    start_clip,
                    ..
                } => {
                    // Issue #919 复核 6：位置从 start_clip（上一帧已提交位置）插值到
                    // new.rect，遮罩左边界从 start_clip.x 推进到 new.rect.x，宽度由
                    // 已露出推进到目标全宽。上一帧正在露出的字若因下一笔在它前面插入
                    // 文字/换行而发生位置变化，从当前显示画面流畅移动到新目标，不瞬移。
                    // 普通新输入（start_clip=new.rect 位置、w=0）退化为从 new.rect
                    // 开始吐。源纹理始终用 new.source_uv，宽高固定 new 版，不缩放字形。
                    let target_rect = LocalRect {
                        x: lerp(start_clip.x, new.rect.x, progress),
                        y: lerp(start_clip.y, new.rect.y, progress),
                        w: new.rect.w,
                        h: new.rect.h,
                    };
                    let visible = start_clip.w + (new.rect.w - start_clip.w) * progress;
                    let clip = mask_rect(&target_rect, *direction, visible);
                    (target_rect, new.source.source_uv, clip, clip)
                }
                SliceMotion::Conceal {
                    old,
                    direction,
                    start_clip,
                    ..
                } => {
                    // Issue #919 复核 5：从 start_clip 继续吞到 0。
                    // Conceal 的位置由 start_clip 决定，不从 old.rect 边界重新造遮罩——
                    // 已有 clip 被视口/上一动画局部裁过时，下笔不会把可见部分移到
                    // 旧矩形另一边（右向左删除、换行边界不再跳变）。
                    let visible = start_clip.w * (1.0 - progress);
                    let clip = conceal_clip(start_clip, *direction, visible);
                    (old.rect, old.source.source_uv, clip, clip)
                }
                SliceMotion::Shift { new, from, to, .. } => {
                    // Issue #919 复核 3：只插值位置，宽高使用 new 版固定目标尺寸，
                    // 不缩放字形。在 QSG 侧优先用 QSGTransformNode 位移。
                    let rect = LocalRect {
                        x: lerp(from.x, to.x, progress),
                        y: lerp(from.y, to.y, progress),
                        w: new.rect.w,
                        h: new.rect.h,
                    };
                    // Shift 不裁剪宽度，只位移：clip = 完整当前 rect。
                    (rect, new.source.source_uv, rect, rect)
                }
            };

            // 与视口求交；完全离开视口的片段本帧不画（已是 0 面积）。
            let clip = intersect_rect(&clip_rect, &self.viewport);
            overlays.push(glyph_info(motion, target_rect, source_uv, clip, mask_clip));
        }

        TextMotionFrame {
            // 静态孔洞固定取自计划的 target 排除集合，不随 progress 移动。
            static_holes: self.static_exclusions.clone(),
            overlays,
            required_textures: self.required_textures.clone(),
            paragraph_y_offsets: self
                .paragraph_moves
                .iter()
                .map(|m| (m.paragraph_id, m.offset_at(progress)))
                .collect(),
            finished: false,
            needs_next_frame: true,
            caret_sample: self.caret_sample_at(progress),
        }
    }

    /// 协同光标：同一 `progress` 上的 caret 位置（真实布局 caret 之间插值）。
    fn caret_sample_at(&self, progress: f64) -> Option<(f64, f64)> {
        match (self.caret_from, self.caret_to) {
            (Some(from), Some(to)) => Some((
                from.0 + (to.0 - from.0) * progress,
                from.1 + (to.1 - from.1) * progress,
            )),
            (None, Some(to)) => Some(to),
            (Some(from), None) => Some(from),
            (None, None) => None,
        }
    }

    /// Issue #904：只更新下一帧采样使用的时长基准，不新建第二条时间线。
    pub(crate) fn set_duration_ms(&mut self, duration_ms: u32) {
        self.duration_ms = duration_ms;
    }

    /// Issue #919：本动画引用的全部源纹理 id（去重排序）。
    pub(crate) fn source_snapshot_ids(&self) -> Vec<LineSnapshotId> {
        let mut ids: Vec<LineSnapshotId> =
            self.slices.iter().map(|s| s.source_snapshot_id()).collect();
        ids.sort_by_key(|id| id.to_cache_key());
        ids.dedup();
        ids
    }
}

// ── 辅助函数 ──────────────────────────────────────────────────────────

/// Issue #904：从 `EditorEditResult.display_patches` 分别取旧/新坐标范围，
/// 不把两侧并到同一个坐标系里。
fn edit_ranges(edit: &EditorEditResult) -> Option<(usize, usize, usize, usize)> {
    if edit.display_patches.is_empty() {
        return None;
    }
    let mut old_start = usize::MAX;
    let mut old_end = 0usize;
    let mut new_start = usize::MAX;
    let mut new_end = 0usize;
    for patch in &edit.display_patches {
        old_start = old_start.min(patch.replace_byte_range.start().value());
        old_end = old_end.max(patch.replace_byte_range.end().value());
        new_start = new_start.min(patch.inserted_byte_range.start().value());
        new_end = new_end.max(patch.inserted_byte_range.end().value());
    }
    if old_start == usize::MAX || new_start == usize::MAX {
        return None;
    }
    Some((old_start, old_end, new_start, new_end))
}

/// 判断删除方向：由本次操作的旧/新光标关系区分 Backspace / Forward Delete。
///
/// `conceal_clip` 的语义：`LeftToRight` 保留左边 `[x, x+visible]`（左边缘固定，
/// 减少 visible 时从右向左吞）；`RightToLeft` 保留右边 `[x+w-visible, x+w]`
///（右边缘固定，减少 visible 时从左向右吞）。
///
/// - Backspace：光标左移（`new_head < old_head`），光标从右向左吃掉文字 →
///   左边缘固定、逐步擦去右侧像素 → `LeftToRight`。
/// - Forward Delete / 其它：光标未左移，从左向右吃掉文字 →
///   右边缘固定、逐步擦去左侧像素 → `RightToLeft`。
fn conceal_direction(edit: &EditorEditResult) -> ClipDirection {
    let old_head = edit.old_selection.head.index.value();
    let new_head = edit.new_selection.head.index.value();
    if new_head < old_head {
        ClipDirection::LeftToRight
    } else {
        ClipDirection::RightToLeft
    }
}

/// Issue #919：该新字节范围是否落在某个 patch 的插入区间内（半开相交）。
fn inserted_in_patch(edit: &EditorEditResult, byte_range: (usize, usize)) -> bool {
    edit.display_patches.iter().any(|patch| {
        let ins_start = patch.inserted_byte_range.start().value();
        let ins_end = patch.inserted_byte_range.end().value();
        ins_start < ins_end && ins_start < byte_range.1 && byte_range.0 < ins_end
    })
}

/// Issue #919：该旧字节范围是否被某个 patch 真正替换/删除（半开相交）。
///
/// 零长度的插入 patch 不算"替换"：插入只是把后面的字挤开，后续字仍应配成 Shift。
fn replaced_in_patch(edit: &EditorEditResult, byte_range: (usize, usize)) -> bool {
    edit.display_patches.iter().any(|patch| {
        let rep_start = patch.replace_byte_range.start().value();
        let rep_end = patch.replace_byte_range.end().value();
        rep_start < rep_end && rep_start < byte_range.1 && byte_range.0 < rep_end
    })
}

/// Issue #919：把新坐标偏移映回旧坐标（基于 `display_patches` 的分段线性映射）。
///
/// 这是坐标映射，不是逐字身份匹配：对每个 patch，新坐标中 `inserted_byte_range`
/// 之前不变，之后减去 `(inserted_len - replace_len)`。落在 inserted 内部的偏移
/// 无旧身份，但未改区间不会落到那里（已由 `inserted_in_patch` 过滤）。
fn new_to_old_byte(edit: &EditorEditResult, new_offset: usize) -> usize {
    let mut offset = new_offset as i64;
    for patch in &edit.display_patches {
        let ins_start = patch.inserted_byte_range.start().value();
        let ins_end = patch.inserted_byte_range.end().value();
        let rep_start = patch.replace_byte_range.start().value();
        let rep_end = patch.replace_byte_range.end().value();
        let ins_len = ins_end as i64 - ins_start as i64;
        let rep_len = rep_end as i64 - rep_start as i64;
        let delta = ins_len - rep_len;
        if new_offset >= ins_end && delta != 0 {
            offset -= delta;
        }
    }
    offset.max(0) as usize
}

/// Issue #919：把新坐标偏移映回旧坐标，专用于**区间终点**。
///
/// 删除时 `inserted_byte_range` 为空（`ins_start == ins_end`），同一个新偏移在
/// 编辑边界处既可能是删除点左侧未改文本的末尾，也可能是右侧文本的开头。用
/// `new_to_old_byte`（`>= ins_end` 取右侧/删除后坐标）映区间起点，
/// 本函数（`> ins_start` 取左侧/删除前坐标）映区间终点，消除这个歧义：
/// 否则 Backspace 删除"乙"时，未改的"甲"末端会被错映到删除后的旧坐标，
/// 匹配不到旧 cluster 而落到 Reveal 兜底——未改的字被重新露出一次。
fn new_to_old_byte_end(edit: &EditorEditResult, new_offset: usize) -> usize {
    let mut offset = new_offset as i64;
    for patch in &edit.display_patches {
        let ins_start = patch.inserted_byte_range.start().value();
        let ins_end = patch.inserted_byte_range.end().value();
        let rep_start = patch.replace_byte_range.start().value();
        let rep_end = patch.replace_byte_range.end().value();
        let ins_len = ins_end as i64 - ins_start as i64;
        let rep_len = rep_end as i64 - rep_start as i64;
        let delta = ins_len - rep_len;
        if new_offset > ins_start && delta != 0 {
            offset -= delta;
        }
    }
    offset.max(0) as usize
}

/// Issue #919：布局片段的内部辅助结构，用于 `begin_or_retarget` 分类。
/// 不导出。
struct LayoutSpan {
    byte_range: (usize, usize),
    slice: VisualSlice,
    paragraph_id: u64,
    /// Qt cluster 的 shaping 指纹：仅用于判断编辑边界是否需要重画该视觉簇，
    /// 不作为逐字历史身份。
    shaping_identity: super::layout_snapshot::ShapingIdentity,
}

/// Issue #919：从布局快照抓取受影响范围内的局部 cluster 片段。
///
/// 范围扩到受影响段落的末尾（含同段后续折行），使插字挤到下一行、删除换行
/// 合并段落时，同段后续折行能拿到完整 old/new 几何配成 Shift。
/// 不按视口过滤——屏幕外进入/离开的字必须保留完整几何，才能在配对之后按
/// `union(from, to)` 与视口相交，判成位置动画。
fn layout_spans(layout: &EditorLayoutSnapshot, range: (usize, usize)) -> Vec<LayoutSpan> {
    let mut affected: Vec<u64> = Vec::new();
    for line in layout.line_snapshots.iter() {
        if line.byte_start <= range.1 && line.byte_end >= range.0 {
            if !affected.contains(&line.id.paragraph_id) {
                affected.push(line.id.paragraph_id);
            }
        }
    }

    let mut span_end = range.1;
    for line in layout.line_snapshots.iter() {
        if affected.contains(&line.id.paragraph_id) {
            span_end = span_end.max(line.byte_end);
        }
    }
    let span = (range.0, span_end.max(range.1));

    let mut spans = Vec::new();
    for line in layout.line_snapshots.iter() {
        if line.byte_end < span.0 || line.byte_start > span.1 {
            continue;
        }
        for cluster in &line.clusters {
            if cluster.byte_end < span.0 || cluster.byte_start > span.1 {
                continue;
            }
            let rect = line.source_rect_to_document_rect(&cluster.source_rect);
            let byte_range = (cluster.byte_start, cluster.byte_end);
            spans.push(LayoutSpan {
                byte_range,
                slice: VisualSlice {
                    source: SnapshotRef {
                        snapshot_id: line.id,
                        source_uv: cluster.source_rect,
                    },
                    rect,
                },
                // 整体段落位移的身份用稳定 ParagraphId（与静态 QSG 同源）。
                paragraph_id: line.stable_paragraph_id,
                shaping_identity: cluster.shaping_identity.clone(),
            });
        }
    }
    spans
}

/// Issue #919 复核 2：从 display_patches 直接确定真正内容变更的稳定 ParagraphId 集合。
///
/// 不依赖 layout_spans 的扩展范围（会把同段后续折行也算进来），
/// 只看 patch 的 replace/inserted byte range 在 old/new layout 中实际覆盖的段落。
/// 零长度 replace 或 inserted 不算内容变更。
fn content_changed_paragraph_ids(
    edit: &EditorEditResult,
    old_layout: Option<&EditorLayoutSnapshot>,
    new_layout: &EditorLayoutSnapshot,
) -> Vec<u64> {
    let mut ids: Vec<u64> = Vec::new();
    for patch in &edit.display_patches {
        let rep_start = patch.replace_byte_range.start().value();
        let rep_end = patch.replace_byte_range.end().value();
        let ins_start = patch.inserted_byte_range.start().value();
        let ins_end = patch.inserted_byte_range.end().value();
        // 旧侧：replace_byte_range 非空时，在 old_layout 找所属段落。
        if rep_start < rep_end {
            if let Some(layout) = old_layout {
                for line in &layout.line_snapshots {
                    if line.byte_start <= rep_end
                        && line.byte_end >= rep_start
                        && line.stable_paragraph_id != 0
                        && !ids.contains(&line.stable_paragraph_id)
                    {
                        ids.push(line.stable_paragraph_id);
                    }
                }
            }
        }
        // 新侧：inserted_byte_range 非空时，在 new_layout 找所属段落。
        if ins_start < ins_end {
            for line in &new_layout.line_snapshots {
                if line.byte_start <= ins_end
                    && line.byte_end >= ins_start
                    && line.stable_paragraph_id != 0
                    && !ids.contains(&line.stable_paragraph_id)
                {
                    ids.push(line.stable_paragraph_id);
                }
            }
        }
    }
    ids
}

/// 复核 1：受影响段落以外、只发生整体 y 变化且在视口气带内的段落。
///
/// 只按段落 id 配对（换行插入/删除时下游段落 id 不变）；新出现的段落没有
/// 旧身份，其文字通过逐字 Shift 处理。
fn collect_paragraph_moves(
    old_layout: Option<&EditorLayoutSnapshot>,
    new_layout: &EditorLayoutSnapshot,
    viewport: &LocalRect,
    affected_ids: &[u64],
    font_size: f64,
    line_spacing: f64,
) -> Vec<ParagraphMove> {
    let Some(old_layout) = old_layout else {
        return Vec::new();
    };

    // 与视口快照构建共用同一预取口径（至少一屏 + 两行）。
    let margin = viewport_prefetch_margin(font_size, line_spacing, viewport.h);
    let y_start = viewport.y - margin;
    let y_end = viewport.y + viewport.h + margin;
    let mut candidate_ids: Vec<u64> = Vec::new();
    for layout in [old_layout, new_layout] {
        let (first, last_excl) = layout.paragraph_slots_in_y_range(y_start, y_end);
        for slot in first..last_excl {
            if let Some(paragraph_id) = layout.paragraph_id_at_slot(slot) {
                candidate_ids.push(paragraph_id);
            }
        }
    }
    candidate_ids.extend_from_slice(affected_ids);
    candidate_ids.sort_unstable();
    candidate_ids.dedup();

    let mut moves = Vec::new();
    for paragraph_id in candidate_ids {
        if paragraph_id == 0 {
            continue;
        }
        let Some((from_y, from_h)) = old_layout.paragraph_anchor(paragraph_id) else {
            continue;
        };
        let Some((to_y, to_h)) = new_layout.paragraph_anchor(paragraph_id) else {
            continue;
        };
        if (from_y - to_y).abs() < 0.5 {
            continue;
        }
        // 屏幕外进/出沿用同一 viewport 裁剪：段落整体路径与视口相交才动画。
        // 用旧/新真实段落矩形（段首 + 段落高度）的移动包络与视口求交。
        let top = from_y.min(to_y);
        let bottom = (from_y + from_h).max(to_y + to_h);
        let band = LocalRect {
            x: viewport.x,
            y: top,
            w: viewport.w,
            h: (bottom - top).max(1.0),
        };
        if !rects_intersect(&band, viewport) {
            continue;
        }
        moves.push(ParagraphMove {
            paragraph_id,
            from_y,
            to_y,
        });
    }
    moves
}

/// Issue #919：生成一个局部文字覆盖层（简化版，不含逐字身份字段）。
fn glyph_info(
    motion: &SliceMotion,
    target_rect: LocalRect,
    source_uv: LocalRect,
    clip_rect: LocalRect,
    mask_clip: LocalRect,
) -> TextAnimationGlyphInfo {
    TextAnimationGlyphInfo {
        x: target_rect.x,
        y: target_rect.y,
        w: target_rect.w,
        h: target_rect.h,
        opacity: 1.0,
        snapshot_id: motion.source_snapshot_id(),
        source_rect: source_uv,
        clip_rect,
        mask_clip,
        motion_kind: motion.motion_kind(),
        byte_range: motion.byte_range(),
        shaping_identity: motion.shaping_identity().clone(),
        direction: motion.direction(),
    }
}

fn mask_rect(at: &LocalRect, direction: ClipDirection, visible: f64) -> LocalRect {
    let visible = visible.clamp(0.0, at.w);
    match direction {
        ClipDirection::LeftToRight => LocalRect {
            x: at.x,
            y: at.y,
            w: visible,
            h: at.h,
        },
        ClipDirection::RightToLeft => LocalRect {
            x: at.x + (at.w - visible),
            y: at.y,
            w: visible,
            h: at.h,
        },
    }
}

/// Issue #919 复核 5：Conceal 的裁剪矩形从 `start_clip`（上一帧原始 mask clip）
/// 缩到 0 宽度，位置由 `start_clip` 决定，不从源矩形边界重新造遮罩。
///
/// - `LeftToRight`：左边固定在 `start_clip.x`，右边向左缩到 0。
/// - `RightToLeft`：右边固定在 `start_clip.x + start_clip.w`，左边向右缩到 0。
fn conceal_clip(start_clip: &LocalRect, direction: ClipDirection, visible: f64) -> LocalRect {
    let visible = visible.clamp(0.0, start_clip.w);
    match direction {
        ClipDirection::LeftToRight => LocalRect {
            x: start_clip.x,
            y: start_clip.y,
            w: visible,
            h: start_clip.h,
        },
        ClipDirection::RightToLeft => LocalRect {
            x: start_clip.x + (start_clip.w - visible),
            y: start_clip.y,
            w: visible,
            h: start_clip.h,
        },
    }
}

fn lerp(from: f64, to: f64, t: f64) -> f64 {
    from + (to - from) * t
}

fn ease_out_cubic(t: f64) -> f64 {
    let inv = 1.0 - t;
    1.0 - inv * inv * inv
}

fn rects_intersect(a: &LocalRect, b: &LocalRect) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}

fn intersect_rect(a: &LocalRect, b: &LocalRect) -> LocalRect {
    let x0 = a.x.max(b.x);
    let y0 = a.y.max(b.y);
    let x1 = (a.x + a.w).min(b.x + b.w);
    let y1 = (a.y + a.h).min(b.y + b.h);
    LocalRect {
        x: x0,
        y: y0,
        w: (x1 - x0).max(0.0),
        h: (y1 - y0).max(0.0),
    }
}

fn union_rect(a: &LocalRect, b: &LocalRect) -> LocalRect {
    let x0 = a.x.min(b.x);
    let y0 = a.y.min(b.y);
    let x1 = (a.x + a.w).max(b.x + b.w);
    let y1 = (a.y + a.h).max(b.y + b.h);
    LocalRect {
        x: x0,
        y: y0,
        w: x1 - x0,
        h: y1 - y0,
    }
}

fn rect_approx_eq(a: &LocalRect, b: &LocalRect) -> bool {
    const EPS: f64 = 0.05;
    (a.x - b.x).abs() < EPS
        && (a.y - b.y).abs() < EPS
        && (a.w - b.w).abs() < EPS
        && (a.h - b.h).abs() < EPS
}

/// Issue #919 复核 16：在 `last_drawn_map` 中查找包含 `old_byte_range` 的合并 Shift。
///
/// `merge_adjacent_shifts()` 把多条 Shift 合为一条（如"乙"(9..12)+"丙"(12..15)
/// → byte_range=(9,15)），`sample()` 只产出合并后的单条 `DrawnSlice`。下一笔编辑
/// 逐 cluster 枚举 `new_spans`，"乙"的 `old_byte_range=(9,12)` 精确查
/// `last_drawn_map` 找不到合并键 `(9,15)`。此函数遍历查找**包含** `old_byte_range`
/// 的合并 Shift `DrawnSlice`，供 `begin_or_retarget` 还原当前 cluster 的接续位置。
///
/// Issue #919 复核 17：不能只凭 byte-range 包含就认成同一合并组。同一 session 内
/// 连续快打时，已提交视觉帧的 snapshot_id 可能与当前 canonical revision 不同，碰巧
/// 相同的 byte range 会匹配错误来源，`restore_cluster_rect` 会把另一张图的 UV 当作
/// 本片的 UV。因此额外核对 `snapshot_id` 一致，且 `old_source.source_uv` 落在合并
/// `source_uv` 内（UV 包含），才允许接续。
fn find_merged_shift<'a>(
    last_drawn_map: &std::collections::HashMap<(usize, usize), Vec<&'a DrawnSlice>>,
    old_byte_range: (usize, usize),
    old_source: &SnapshotRef,
) -> Option<&'a DrawnSlice> {
    last_drawn_map
        .values()
        .flatten()
        .find(|ds| {
            ds.motion_kind == MotionKind::Shift
                && ds.byte_range.0 <= old_byte_range.0
                && old_byte_range.1 <= ds.byte_range.1
                && ds.byte_range != old_byte_range
                && ds.slice.source.snapshot_id == old_source.snapshot_id
                && uv_contains(&ds.slice.source.source_uv, &old_source.source_uv)
        })
        .copied()
}

/// Issue #919 复核 17：判断 `inner` 的 UV 矩形是否被 `outer` 包含（含边界）。
///
/// 用于 `find_merged_shift` 确认当前 cluster 的 `source_uv` 确实落在合并 Shift 的
/// 合并 `source_uv` 内，避免跨 revision / 跨行图碰巧同 byte range 错误匹配。
fn uv_contains(outer: &LocalRect, inner: &LocalRect) -> bool {
    const EPS: f64 = 0.01;
    inner.x >= outer.x - EPS
        && inner.y >= outer.y - EPS
        && inner.x + inner.w <= outer.x + outer.w + EPS
        && inner.y + inner.h <= outer.y + outer.h + EPS
}

/// Issue #919 复核 18：判断两个 UV 矩形是否精确相等（带 EPS 容差）。
///
/// 用于 `begin_or_retarget` 精确 Shift 接续时确认上一帧的 `source_uv` 与当前
/// 旧布局行图的 `source_uv` 是同一 cluster，与 `find_merged_shift` 的 `uv_contains`
/// （合并匹配用包含关系）共同构成完整的来源核对：精确匹配 UV 相等，合并匹配 UV 包含。
fn uv_eq(a: &LocalRect, b: &LocalRect) -> bool {
    uv_contains(a, b) && uv_contains(b, a)
}

/// Issue #919 复核 16：从合并 Shift 的 `mask_clip` 中还原当前 cluster 的当前显示位置。
///
/// 合并 Shift 的 `mask_clip` 是合并后的插值 rect（包含"乙丙"），`merged_source_uv`
/// 是合并后的源纹理 UV。当前 cluster 在合并片段中的相对位置由 `cluster_source_uv`
/// 相对于 `merged_source_uv` 确定。同一行内 UV→文档坐标变换是线性的
/// （`doc = uv / dpr + offset`），所以 UV 中的相对比例 = 文档坐标中的相对比例。
/// 还原后的位置 = 合并插值位置按 UV 比例切出当前 cluster 的部分，宽高用当前
/// cluster 的固定尺寸（不缩放字形）。
fn restore_cluster_rect(
    merged_mask_clip: &LocalRect,
    merged_source_uv: &LocalRect,
    cluster_source_uv: &LocalRect,
    cluster_new_rect: &LocalRect,
) -> LocalRect {
    let rel_x = if merged_source_uv.w > 0.01 {
        (cluster_source_uv.x - merged_source_uv.x) / merged_source_uv.w
    } else {
        0.0
    };
    let rel_y = if merged_source_uv.h > 0.01 {
        (cluster_source_uv.y - merged_source_uv.y) / merged_source_uv.h
    } else {
        0.0
    };
    LocalRect {
        x: merged_mask_clip.x + rel_x * merged_mask_clip.w,
        y: merged_mask_clip.y + rel_y * merged_mask_clip.h,
        w: cluster_new_rect.w,
        h: cluster_new_rect.h,
    }
}

/// Issue #919 复核 16：把相邻可合并的 Shift 合并成连续视觉片段。
///
/// 合并条件：同一新行纹理、旧/新字节区间连续、同一旧/新视觉行、位移向量相同、
/// 新侧源 UV 在行内连续。遇到换行、源纹理 ID 变化、位移不一致或 UV 不连续就
/// 结束当前组。合并时 from/to/new.rect/new.source_uv 取整段并集，byte_range
/// 合并为连续区间；shaping_identity 沿用组内首字——合并段在下一笔编辑接续时
/// 由 `find_merged_shift` + `restore_cluster_rect` 还原各 cluster 的当前可见
/// rect，原始 cluster 的 shaping 判断仍读取旧/新布局各自的 `LayoutSpan.shaping_identity`，
/// 不复用合并组首字指纹作为所有成员的身份。
fn merge_adjacent_shifts(slices: Vec<SliceMotion>) -> Vec<SliceMotion> {
    let mut result: Vec<SliceMotion> = Vec::with_capacity(slices.len());
    for s in slices {
        let prev_is_shift = matches!(result.last(), Some(SliceMotion::Shift { .. }));
        let cur_is_shift = matches!(s, SliceMotion::Shift { .. });
        if prev_is_shift && cur_is_shift {
            let prev = result.pop().unwrap();
            if let (
                SliceMotion::Shift {
                    new: a_new,
                    from: a_from,
                    to: a_to,
                    byte_range: a_br,
                    shaping_identity: a_shaping,
                },
                SliceMotion::Shift {
                    new: b_new,
                    from: b_from,
                    to: b_to,
                    byte_range: b_br,
                    ..
                },
            ) = (&prev, &s)
            {
                const EPS: f64 = 0.05;
                let same_snapshot = a_new.source.snapshot_id == b_new.source.snapshot_id;
                let byte_continuous = a_br.1 == b_br.0;
                let same_old_line = (a_from.y - b_from.y).abs() < EPS;
                let same_new_line = (a_to.y - b_to.y).abs() < EPS;
                let same_disp_x = ((b_to.x - b_from.x) - (a_to.x - a_from.x)).abs() < EPS;
                let same_disp_y = ((b_to.y - b_from.y) - (a_to.y - a_from.y)).abs() < EPS;
                let uv_continuous = ((a_new.source.source_uv.x + a_new.source.source_uv.w)
                    - b_new.source.source_uv.x)
                    .abs()
                    < EPS
                    && (a_new.source.source_uv.y - b_new.source.source_uv.y).abs() < EPS;
                if same_snapshot
                    && byte_continuous
                    && same_old_line
                    && same_new_line
                    && same_disp_x
                    && same_disp_y
                    && uv_continuous
                {
                    result.push(SliceMotion::Shift {
                        new: VisualSlice {
                            source: SnapshotRef {
                                snapshot_id: a_new.source.snapshot_id,
                                source_uv: union_rect(
                                    &a_new.source.source_uv,
                                    &b_new.source.source_uv,
                                ),
                            },
                            rect: union_rect(&a_new.rect, &b_new.rect),
                        },
                        from: union_rect(a_from, b_from),
                        to: union_rect(a_to, b_to),
                        byte_range: (a_br.0, b_br.1),
                        shaping_identity: a_shaping.clone(),
                    });
                    continue;
                }
            }
            result.push(prev);
            result.push(s);
        } else {
            result.push(s);
        }
    }
    result
}

#[cfg(test)]
mod tests;
