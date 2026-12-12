//! Qt 6.7+ 公开 API QSGTextNode 封装模块。
//!
//! 把自研写作区的静态正文渲染从"整块 QImage -> QSGImageNode"收口到
//! Qt 6.7+ 公开 API `QQuickWindow::createTextNode()` / `QSGTextNode::addTextLayout()`。
//!
//! ## 架构
//!
//! 场景图 child[0] 是 QSGTransformNode（静态正文层），其下挂一个 QSGTextNode。
//! - 正文变更/字体/宽度变化时：从 `EditorLayout::snapshot()` 已排好的 VisualLine
//!   数据构造 per-paragraph QTextLayout，调用 `QSGTextNode::addTextLayout()`，
//!   把 glyph 数据烘焙到节点内部。
//! - 滚动时：只改 QSGTransformNode 的位移矩阵（translate(0, -scroll_y)），
//!   不重新排版，不重新理解文字。
//!
//! ## 线程约束
//!
//! 使用 threaded render loop 时，`QQuickItem::updatePaintNode()` 在 render thread
//! 执行，GUI 线程此时被阻塞。QSGTextNode/QSGNode 的创建和修改留在
//! `updatePaintNode()` 的 render-thread 阶段。正文排版由唯一的 EditorLayout
//! 路线准备，Scene Graph 只消费已准备的数据，不因迁移到 QSGTextNode 又把
//! 排版职责塞回渲染阶段。
//!
//! ## 不变量
//!
//! - 不使用私有头文件 QSGInternalTextNode，只用公开 QSGTextNode。
//! - 不把 C++ 调用散进各文件，都集中在 `cpp_layer.rs`；本文件只保留 Rust 侧入口。
//! - 正文排版只由 EditorLayout（layout.rs）产生唯一 canonical 结果，
//!   本模块只消费已排好的 VisualLine，不再自行创建第二套全文 QTextLayout。
//! - QTextLayout 由 layout 阶段（editor_prepare_paragraph_visual_snapshot）创建，
//!   本模块通过 g_paragraph_layout_cache 读取已排好的 layout，不再 createLine。

use cpp::cpp;

mod cpp_layer;

/// 由 `EditorLayout::snapshot()` 提供的 per-paragraph 排版数据。
///
/// Issue #658: 改为按段落传入数据（不再按视觉行）。cache_idx 是
/// g_paragraph_layout_cache 中的索引，用于查找已排好的 QTextLayout。
/// 主 textNode 按段落整段 addTextLayout。
pub(crate) struct ParagraphLineInfo {
    /// 段落文本（不含尾部 \n）
    pub paragraph_text: String,
    /// 段落在文档中的字节偏移
    pub para_start: usize,
    /// Issue #901 第九轮阻塞4: 稳定段落身份标识（不随编辑移动）。
    /// 由 `ParagraphLayoutStore` 分配，跨编辑保持不变。
    /// C++ 侧据此定位节点，不依赖 byte offset 或子节点下标。
    pub paragraph_id: u64,
    /// 该段落在 g_paragraph_layout_cache 中的索引
    pub cache_idx: i32,
    /// Issue #901 第三十轮问题1: 该段落 layout 的 epoch。
    /// C++ 侧用 (generation, cache_idx, layout_epoch) 通过
    /// get_paragraph_layout_checked 校验 epoch 后查布局，
    /// 防止旧帧误取同槽新对象。
    /// Issue #901 第三十一轮问题2: 0 是合法的第一版 epoch，一律走 checked 校验。
    pub layout_epoch: u64,
    /// 段落第一行在文档中的 y 坐标（文档坐标，即 VisualLine.y）
    pub y: f64,
    /// 段落第一行的缩进宽度
    pub indent_w: f64,
    /// 字号
    pub font_size: f32,
    /// 字体族
    pub font_family: String,
    /// 段落换行宽度（用于 C++ complement 区间判断）
    pub doc_width: f64,
    /// Issue #901 第十四轮问题2: 段落内容版本签名（per-paragraph content revision）。
    ///
    /// 随段落文本/排版变化递增的计数器，而非全局 generation。
    /// C++ 侧据此判断该段内容是否变化，不受其他段落变化影响。
    /// 由 `hash_str(paragraph_text)` 计算，与 `ParagraphLayoutCacheKey::text_hash` 一致。
    pub content_revision: u64,
    /// Issue #901 第十四轮问题2: 段落总高度（所有视觉行高度之和）。
    ///
    /// C++ 侧据此过滤 clip：只保留与该段 y 范围 `[y, y + paragraph_height)` 相交的 clip，
    /// 而非保存整页 clip。这样某段无关 clip 变化不会触发该段重建。
    pub paragraph_height: f64,
}

/// Issue #658: per-visual-line 裁剪数据 — 用于按视觉行裁剪动画接管区域。
///
/// 每个视觉行携带自己的 cache_slot、qtextline_idx、y、height、x、width，
/// 以及所属段落的 para_y（addTextLayout 偏移）。裁剪时用 QSGTextNode::addTextLayout
/// 的 lineStart/lineCount 参数按单独视觉行绘制，setClipRect 用视觉行 y/h。
pub(crate) struct VisualLineClipInfo {
    /// 该视觉行所属段落在 g_paragraph_layout_cache 中的索引
    pub cache_idx: i32,
    /// Issue #901 第三十轮问题1: 该视觉行所属段落 layout 的 epoch。
    /// C++ 侧用 (generation, cache_idx, layout_epoch) 通过
    /// get_paragraph_layout_checked 校验 epoch 后查布局，
    /// 防止旧帧误取同槽新对象。
    /// Issue #901 第三十一轮问题2: 0 是合法的第一版 epoch，一律走 checked 校验。
    pub layout_epoch: u64,
    /// 该视觉行在 QTextLayout 中的行索引（lineStart 参数）
    pub qtextline_idx: i32,
    /// 该视觉行在文档中的 y 坐标
    pub y: f64,
    /// 该视觉行的行高
    pub height: f64,
    /// 该视觉行的 x 坐标（含缩进）
    pub x: f64,
    /// 该视觉行的宽度
    pub width: f64,
    /// 该视觉行所属段落第一行的 y 坐标（addTextLayout 偏移）
    pub para_y: f64,
    /// 文档宽度（complement 区间右边界）
    pub doc_width: f64,
    /// Issue #901 第十轮问题4: 该视觉行所属段落的稳定 ParagraphId。
    /// C++ 侧据此把 visual line 归组到正确的段落容器节点，
    /// 实现按 ParagraphId 的增量 insert/remove/update。
    pub paragraph_id: u64,
    /// Issue #901 第三十一轮问题1: 该视觉行所属段落是否有 QTextLayout。
    /// - true：非空段，C++ 渲染路径用 get_paragraph_layout_checked 查 layout。
    /// - false：空段（cache_idx < 0），C++ 渲染路径跳过 layout 查询
    ///   （不 return false），但其高度、段落范围和占位保留。
    pub has_qt_layout: bool,
}

/// 动画接管区域的裁剪矩形（文档坐标 x/y/w/h）。
///
/// Issue #901 问题3：这是静态层的**排除区**，覆盖动画画布接管的**完整目标范围**，
/// 整个过渡期间与 `progress` 无关。只在接管集合改变时重建静态 QSGTextNode，
/// 不在每帧改变挖空矩形。动画层的动态 clip 才按 `progress` 更新。
///
/// Issue #901 问题2：使用文档坐标，C++ 静态层（`QSGTransformNode`）统一施加
/// 一次 `translate(0, -scroll_y)` 变换。
///
/// Issue #658：改为完整的 x/y/w/h 文档坐标矩形，
/// 由 build_render_plan_full() 通过 PreparedLineSnapshot::source_rect_to_document_rect() 转换。
#[derive(Clone, Debug)]
pub(crate) struct AnimationClipRect {
    /// 文档 x 坐标
    pub x: f64,
    /// 文档 y 坐标
    pub y: f64,
    /// 宽度
    pub w: f64,
    /// 高度
    pub h: f64,
    /// Issue #736 评论 5786231506: 这个 clip 属于哪个 snapshot_id，
    /// 渲染前用于判断该 overlay 纹理是否真的存在。Rust 侧 ownership 元数据，
    /// 不交给 Qt 绘制接口本身（C++ 侧 rebuild_text_node_from_paragraphs 不消费此字段）。
    ///
    /// 纹理依赖型 exclusion 在决定静态 / 动画所有权前使用此 id 检查资源。
    pub snapshot_id: super::layout_snapshot::LineSnapshotId,
}

/// 静态层 exclusion 的同视觉行区间合并。
///
/// 调用方先确认完整动画资源，再合并同一目标纹理上的相邻区间。
///
/// 四条硬规则，任何一条破坏都会让静态正文出现空洞或误裁：
/// 1. 只在**同一视觉行**（`y` / `h` 相同）且**同一 `snapshot_id`** 的组内处理。
///    跨 `snapshot_id` 合并会破坏纹理缺失回退：snapshot A 纹理存在、B 缺失时，
///    合并并挂到 A 上会让 B 那块静态正文被裁掉，而 B 的动画 glyph 画不出来。
/// 2. 只合并**相交或相邻**的区间（`next_left <= current_right + EPS`）。
///    有 gap 就另起一条，否则中间的正常正文会被整段挖掉。
/// 3. **每一组**都执行 sweep，不只处理第一条。
pub(crate) fn merge_static_clip_rects(rects: Vec<AnimationClipRect>) -> Vec<AnimationClipRect> {
    const EPS: f64 = 1e-6;
    let mut kept: Vec<AnimationClipRect> = rects
        .into_iter()
        .filter(|r| r.w > 0.0 && r.h > 0.0)
        .collect();
    if kept.len() <= 1 {
        return kept;
    }
    // 排序只用 (y, h, x) 让同一视觉行的区间连续，然后扫连续段分组。
    kept.sort_by(|a, b| {
        a.y.partial_cmp(&b.y)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.h.partial_cmp(&b.h).unwrap_or(std::cmp::Ordering::Equal))
            .then_with(|| a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal))
    });

    let mut merged: Vec<AnimationClipRect> = Vec::with_capacity(kept.len());
    let mut slot: Option<AnimationClipRect> = None;
    for rect in kept {
        let Some(cur) = slot.as_ref() else {
            slot = Some(rect);
            continue;
        };
        // 换组（snapshot_id / 视觉行任一不同）：先落盘，另起一条。
        if cur.snapshot_id != rect.snapshot_id || cur.y != rect.y || cur.h != rect.h {
            if let Some(done) = slot.take() {
                merged.push(done);
            }
            slot = Some(rect);
            continue;
        }
        let cur_right = cur.x + cur.w;
        if rect.x <= cur_right + EPS {
            let left = cur.x.min(rect.x);
            let right = cur_right.max(rect.x + rect.w);
            slot = Some(AnimationClipRect {
                x: left,
                y: cur.y,
                w: right - left,
                h: cur.h,
                snapshot_id: cur.snapshot_id,
            });
        } else {
            if let Some(done) = slot.take() {
                merged.push(done);
            }
            slot = Some(rect);
        }
    }
    if let Some(done) = slot.take() {
        merged.push(done);
    }
    merged
}

/// Issue #658: 从已排好的 per-paragraph 数据重建静态正文 QSGTextNode。
///
/// 通过 cache_idx 在 g_paragraph_layout_cache 中查找已排好的 QTextLayout。
/// animation_clip_rects 使用 x/y/w/h 文档坐标。
/// visual_line_clips 提供 per-visual-line 裁剪数据，用于按视觉行裁剪。
/// `origin_x` 是正文左侧 padding，正文从 (origin_x, y) 开始绘制，
/// complement 裁剪横向范围按 [origin_x, doc_width - origin_x] 计算。
/// `generation` 标识本 snapshot 对应的 g_layout_generations 中的代，
/// 渲染时用 (generation, cache_slot) 查找 layout。
///
/// Issue #668 评论 5646458592 问题 1: 返回 bool 表示重建是否成功。
/// - true: 所有非空段落的 layout 都取到了，新 QSGTextNode 已替换进 staticLayer。
/// - false: 某个必需 layout 缺失，旧静态正文节点保持原样，调用方应保留
///   dirty 标志，下一帧继续处理正确的 snapshot/generation。
///
/// # Safety
/// `root_raw` 和 `item_ptr` 必须是有效的 Qt 场景图指针。
pub fn rebuild_text_node_from_paragraphs(
    root_raw: *mut std::ffi::c_void,
    item_ptr: *mut std::ffi::c_void,
    paragraphs: &[ParagraphLineInfo],
    visual_line_clips: &[VisualLineClipInfo],
    scroll_y: f64,
    color: &str,
    animation_clip_rects: &[AnimationClipRect],
    origin_x: f64,
    generation: u64,
) -> bool {
    // Issue #668 评论 5646842592 问题 2: 空正文也必须走一次合法的静态层替换，
    // 把上一帧的旧正文节点从 staticLayer 上清掉。不能把 paragraphs.is_empty()
    // 当成"不需要更新"提前返回——那样 staticLayer 完全没动，上一帧旧正文继续
    // 留在屏幕上。C++ 侧 para_count=0 时不创建任何新 text/clip 节点（循环不
    // 执行），但仍执行"删除 staticLayer 全部旧 children"的原子替换（与问题 1
    // 修复一致），这样空正文会清掉旧正文。
    // 空 paragraphs 时 paragraphs[0] 会越界，此处提供合理默认 font_size/font_family
    // 传给 C++（与 SujianEditorItem::default 的默认值一致）。
    let font_size = paragraphs.first().map(|p| p.font_size).unwrap_or(16.0);
    let font_family_owned: String = paragraphs
        .first()
        .map(|p| p.font_family.clone())
        .unwrap_or_else(|| "Noto Sans CJK SC".to_string());
    let font_family = &font_family_owned;

    let font_family_q: qmetaobject::QString = font_family.clone().into();
    let color_q: qmetaobject::QString = color.to_string().into();

    let text_ptrs: Vec<*const u8> = paragraphs
        .iter()
        .map(|p| p.paragraph_text.as_ptr())
        .collect();
    let text_lens: Vec<i32> = paragraphs
        .iter()
        .map(|p| p.paragraph_text.len() as i32)
        .collect();
    let para_starts: Vec<i32> = paragraphs.iter().map(|p| p.para_start as i32).collect();
    let cache_idxs: Vec<i32> = paragraphs.iter().map(|p| p.cache_idx).collect();
    // Issue #901 第三十轮问题1: 构造 epoch 数组，传给 C++ 校验 layout。
    let para_epochs: Vec<u64> = paragraphs.iter().map(|p| p.layout_epoch).collect();
    let para_y: Vec<f64> = paragraphs.iter().map(|p| p.y).collect();
    let indent_ws: Vec<f64> = paragraphs.iter().map(|p| p.indent_w).collect();
    let doc_widths: Vec<f64> = paragraphs.iter().map(|p| p.doc_width).collect();

    let vl_cache_idxs: Vec<i32> = visual_line_clips.iter().map(|v| v.cache_idx).collect();
    // Issue #901 第三十轮问题1: 构造 visual line epoch 数组。
    let vl_epochs: Vec<u64> = visual_line_clips.iter().map(|v| v.layout_epoch).collect();
    let vl_qtextline_idxs: Vec<i32> = visual_line_clips.iter().map(|v| v.qtextline_idx).collect();
    let vl_y: Vec<f64> = visual_line_clips.iter().map(|v| v.y).collect();
    let vl_height: Vec<f64> = visual_line_clips.iter().map(|v| v.height).collect();
    let vl_x: Vec<f64> = visual_line_clips.iter().map(|v| v.x).collect();
    let vl_width: Vec<f64> = visual_line_clips.iter().map(|v| v.width).collect();
    let vl_para_y: Vec<f64> = visual_line_clips.iter().map(|v| v.para_y).collect();
    let vl_doc_width: Vec<f64> = visual_line_clips.iter().map(|v| v.doc_width).collect();
    // Issue #901 第三十一轮问题1: 构造 visual line has_qt_layout 数组，
    // 传给 C++ 侧跳过空段视觉行的 layout 查询。
    let vl_has_qt_layout: Vec<bool> = visual_line_clips.iter().map(|v| v.has_qt_layout).collect();

    let clip_x: Vec<f64> = animation_clip_rects.iter().map(|c| c.x).collect();
    let clip_y: Vec<f64> = animation_clip_rects.iter().map(|c| c.y).collect();
    let clip_w: Vec<f64> = animation_clip_rects.iter().map(|c| c.w).collect();
    let clip_h: Vec<f64> = animation_clip_rects.iter().map(|c| c.h).collect();

    let para_count = paragraphs.len() as i32;
    let vl_count = visual_line_clips.len() as i32;
    let clip_count = animation_clip_rects.len() as i32;

    let text_ptrs_ptr = text_ptrs.as_ptr();
    let text_lens_ptr = text_lens.as_ptr();
    let para_starts_ptr = para_starts.as_ptr();
    let cache_idxs_ptr = cache_idxs.as_ptr();
    let para_epochs_ptr = para_epochs.as_ptr();
    let para_y_ptr = para_y.as_ptr();
    let indent_ws_ptr = indent_ws.as_ptr();
    let doc_widths_ptr = doc_widths.as_ptr();
    let vl_cache_idxs_ptr = vl_cache_idxs.as_ptr();
    let vl_epochs_ptr = vl_epochs.as_ptr();
    let vl_qtextline_idxs_ptr = vl_qtextline_idxs.as_ptr();
    let vl_y_ptr = vl_y.as_ptr();
    let vl_height_ptr = vl_height.as_ptr();
    let vl_x_ptr = vl_x.as_ptr();
    let vl_width_ptr = vl_width.as_ptr();
    let vl_para_y_ptr = vl_para_y.as_ptr();
    let vl_doc_width_ptr = vl_doc_width.as_ptr();
    let vl_has_qt_layout_ptr = vl_has_qt_layout.as_ptr();
    let clip_x_ptr = clip_x.as_ptr();
    let clip_y_ptr = clip_y.as_ptr();
    let clip_w_ptr = clip_w.as_ptr();
    let clip_h_ptr = clip_h.as_ptr();

    let success = cpp!(unsafe [
        root_raw as "QSGNode*",
        item_ptr as "QQuickItem*",
        text_ptrs_ptr as "const char**",
        text_lens_ptr as "const int*",
        para_starts_ptr as "const int*",
        cache_idxs_ptr as "const int*",
        para_epochs_ptr as "const uint64_t*",
        para_y_ptr as "const double*",
        indent_ws_ptr as "const double*",
        doc_widths_ptr as "const double*",
        para_count as "int",
        vl_cache_idxs_ptr as "const int*",
        vl_epochs_ptr as "const uint64_t*",
        vl_qtextline_idxs_ptr as "const int*",
        vl_y_ptr as "const double*",
        vl_height_ptr as "const double*",
        vl_x_ptr as "const double*",
        vl_width_ptr as "const double*",
        vl_para_y_ptr as "const double*",
        vl_doc_width_ptr as "const double*",
        vl_has_qt_layout_ptr as "const bool*",
        vl_count as "int",
        font_size as "float",
        font_family_q as "QString",
        scroll_y as "double",
        color_q as "QString",
        clip_x_ptr as "const double*",
        clip_y_ptr as "const double*",
        clip_w_ptr as "const double*",
        clip_h_ptr as "const double*",
        clip_count as "int",
        origin_x as "double",
        generation as "uint64_t"
    ] -> bool as "bool" {
        return rebuild_text_node_from_paragraphs(
            root_raw, item_ptr,
            text_ptrs_ptr, text_lens_ptr,
            para_starts_ptr, cache_idxs_ptr,
            para_epochs_ptr,
            para_y_ptr, indent_ws_ptr,
            doc_widths_ptr,
            para_count,
            vl_cache_idxs_ptr,
            vl_epochs_ptr,
            vl_qtextline_idxs_ptr,
            vl_y_ptr,
            vl_height_ptr,
            vl_x_ptr,
            vl_width_ptr,
            vl_para_y_ptr,
            vl_doc_width_ptr,
            vl_has_qt_layout_ptr,
            vl_count,
            font_size, font_family_q,
            scroll_y, color_q,
            clip_x_ptr, clip_y_ptr,
            clip_w_ptr, clip_h_ptr,
            clip_count,
            origin_x,
            generation
        );
    });

    // Issue #658: 不在 rebuild 末尾清除 g_paragraph_layout_cache。
    // 布局缓存由 editor_layout_lines() 填充，持久存在供后续帧读取；
    // 仅在 prepare_document_visual_snapshot() 开头和 editor_layout_lines() 开头清除。
    // Issue #668: 即使 rebuild 返回 false（layout 缺失），也不在此清除缓存——
    // 缺失说明 generation 已被提前 clear_layout_generation 释放，下一帧
    // snapshot() 会分配新 generation 重新排版。
    success
}

/// Issue #901 第五轮阻塞5: 只重建受影响段落的 QSGTextNode，不全文重建。
///
/// 与 `rebuild_text_node_from_paragraphs` 的区别：不删除和重建所有段落的节点，
/// 只对 `affected_indices` 中列出的段落删除旧 QSGTextNode 并创建新的。
/// 不在列表中的段落保持原节点不变，避免全文重建的开销。
///
/// **前提**：staticLayer 的子节点数必须等于 `paragraphs.len()`，且子节点按
/// 段落顺序排列。如果不匹配（如首次渲染或段落数变化），返回 `false`，
/// 调用方应回退到 `rebuild_text_node_from_paragraphs` 全量重建。
///
/// # Safety
/// `root_raw` 和 `item_ptr` 必须是有效的 Qt 场景图指针。
#[allow(dead_code)]
pub fn update_affected_text_nodes(
    root_raw: *mut std::ffi::c_void,
    item_ptr: *mut std::ffi::c_void,
    paragraphs: &[ParagraphLineInfo],
    affected_indices: &[usize],
    scroll_y: f64,
    color: &str,
    origin_x: f64,
    generation: u64,
) -> bool {
    // Issue #901 第五轮阻塞2: 防御性空指针检查 — 如果 Qt 场景图根节点或
    // item 指针为空，说明场景图尚未初始化（如首次渲染前或组件销毁后），
    // 直接返回 false 让调用方回退到全量重建路径，避免 C++ 侧解引用空指针。
    if root_raw.is_null() || item_ptr.is_null() {
        return false;
    }

    if affected_indices.is_empty() {
        // 没有受影响段落，只更新滚动位移
        update_scroll_transform(root_raw, scroll_y);
        return true;
    }

    let font_size = paragraphs.first().map(|p| p.font_size).unwrap_or(16.0);
    let font_family_owned: String = paragraphs
        .first()
        .map(|p| p.font_family.clone())
        .unwrap_or_else(|| "Noto Sans CJK SC".to_string());
    let font_family = &font_family_owned;

    let font_family_q: qmetaobject::QString = font_family.clone().into();
    let color_q: qmetaobject::QString = color.to_string().into();

    let text_ptrs: Vec<*const u8> = paragraphs
        .iter()
        .map(|p| p.paragraph_text.as_ptr())
        .collect();
    let text_lens: Vec<i32> = paragraphs
        .iter()
        .map(|p| p.paragraph_text.len() as i32)
        .collect();
    let cache_idxs: Vec<i32> = paragraphs.iter().map(|p| p.cache_idx).collect();
    // Issue #901 第三十轮问题1: 构造 epoch 数组，传给 C++ 校验 layout。
    let para_epochs: Vec<u64> = paragraphs.iter().map(|p| p.layout_epoch).collect();
    let para_y: Vec<f64> = paragraphs.iter().map(|p| p.y).collect();

    let affected_idxs: Vec<i32> = affected_indices.iter().map(|&i| i as i32).collect();

    let para_count = paragraphs.len() as i32;
    let affected_count = affected_idxs.len() as i32;

    let text_ptrs_ptr = text_ptrs.as_ptr();
    let text_lens_ptr = text_lens.as_ptr();
    let cache_idxs_ptr = cache_idxs.as_ptr();
    let para_epochs_ptr = para_epochs.as_ptr();
    let para_y_ptr = para_y.as_ptr();
    let affected_idxs_ptr = affected_idxs.as_ptr();

    let success = cpp!(unsafe [
        root_raw as "QSGNode*",
        item_ptr as "QQuickItem*",
        text_ptrs_ptr as "const char**",
        text_lens_ptr as "const int*",
        cache_idxs_ptr as "const int*",
        para_epochs_ptr as "const uint64_t*",
        para_y_ptr as "const double*",
        para_count as "int",
        affected_idxs_ptr as "const int*",
        affected_count as "int",
        font_size as "float",
        font_family_q as "QString",
        scroll_y as "double",
        color_q as "QString",
        origin_x as "double",
        generation as "uint64_t"
    ] -> bool as "bool" {
        return update_affected_paragraph_nodes(
            root_raw, item_ptr,
            text_ptrs_ptr, text_lens_ptr,
            cache_idxs_ptr,
            para_epochs_ptr,
            para_y_ptr,
            para_count,
            affected_idxs_ptr, affected_count,
            font_size, font_family_q,
            scroll_y, color_q,
            origin_x,
            generation
        );
    });

    success
}

/// 滚动帧：只更新静态正文层的 QSGTransformNode 位移矩阵。
///
/// 不出现 clear()、QTextLayout、createLine()、addTextLayout()。
/// 在 `updatePaintNode()` 中 needs_relayout=false 时调用。
///
/// # Safety
/// `root_raw` 必须是有效的 Qt 场景图指针。
pub fn update_scroll_transform(root_raw: *mut std::ffi::c_void, scroll_y: f64) {
    if root_raw.is_null() {
        return;
    }
    cpp!(unsafe [
        root_raw as "QSGNode*",
        scroll_y as "double"
    ] {
        update_scroll_transform(root_raw, scroll_y);
    });
}

/// Issue #901 第十轮问题4: 增量更新静态正文 QSG 节点。
///
/// 基于 ParagraphId 持久维护 per-item 的 ParagraphId→QSGNode 映射，
/// 单次调用仅 insert/remove/update 变化的段落节点，不全量重建。
///
/// # 增量策略
///
/// - **新出现的 ParagraphId** → insert 新容器节点 + 子节点
/// - **消失的 ParagraphId** → remove 容器节点
/// - **已存在且 `force_full_update=true`** → update（删除旧子节点，创建新子节点）
/// - **已存在且 `force_full_update=false`** → 保持不动
///
/// `force_full_update=true` 用于 `needs_relayout` / clip 模式切换
/// 等需要重建所有已有段落子节点的场景。
/// `force_full_update=false` 用于纯滚动跨出（`viewport_exceeds_loaded`），
/// 只 insert 新进入视口的段落、remove 离开视口的段落，已有段落保持不动。
///
/// # 安全回退
///
/// 当 `paragraphs` 中存在 `paragraph_id == 0`（`ParagraphId::INVALID`）的段落时，
/// 增量映射无法正确区分不同段落（多个 id=0 会冲突）。此时返回 `false`，
/// 调用方应回退到 `rebuild_text_node_from_paragraphs` 全量重建。
///
/// # Safety
/// `root_raw` 和 `item_ptr` 必须是有效的 Qt 场景图指针。
pub fn update_text_nodes_incremental(
    root_raw: *mut std::ffi::c_void,
    item_ptr: *mut std::ffi::c_void,
    paragraphs: &[ParagraphLineInfo],
    visual_line_clips: &[VisualLineClipInfo],
    scroll_y: f64,
    color: &str,
    animation_clip_rects: &[AnimationClipRect],
    paragraph_y_offsets: &[(u64, f64)],
    origin_x: f64,
    generation: u64,
    force_full_update: bool,
    session_id: u64,
) -> bool {
    // 防御性空指针检查
    if root_raw.is_null() || item_ptr.is_null() {
        return false;
    }

    // Issue #901 第十轮问题4: 检查是否存在 paragraph_id == 0 的段落。
    // ParagraphId::INVALID (0) 表示未分配有效 ID，多个段落共用 id=0 会在
    // C++ map 中冲突。此时回退到全量重建（调用方处理）。
    if paragraphs.iter().any(|p| p.paragraph_id == 0) {
        return false;
    }

    let font_size = paragraphs.first().map(|p| p.font_size).unwrap_or(16.0);
    let font_family_owned: String = paragraphs
        .first()
        .map(|p| p.font_family.clone())
        .unwrap_or_else(|| "Noto Sans CJK SC".to_string());
    let font_family = &font_family_owned;

    let font_family_q: qmetaobject::QString = font_family.clone().into();
    let color_q: qmetaobject::QString = color.to_string().into();

    let text_ptrs: Vec<*const u8> = paragraphs
        .iter()
        .map(|p| p.paragraph_text.as_ptr())
        .collect();
    let text_lens: Vec<i32> = paragraphs
        .iter()
        .map(|p| p.paragraph_text.len() as i32)
        .collect();
    let cache_idxs: Vec<i32> = paragraphs.iter().map(|p| p.cache_idx).collect();
    // Issue #901 第三十轮问题1: 构造 epoch 数组，传给 C++ 校验 layout。
    let para_epochs: Vec<u64> = paragraphs.iter().map(|p| p.layout_epoch).collect();
    let para_y: Vec<f64> = paragraphs.iter().map(|p| p.y).collect();
    let paragraph_ids: Vec<u64> = paragraphs.iter().map(|p| p.paragraph_id).collect();
    let content_revisions: Vec<u64> = paragraphs.iter().map(|p| p.content_revision).collect();
    let paragraph_heights: Vec<f64> = paragraphs.iter().map(|p| p.paragraph_height).collect();

    let vl_cache_idxs: Vec<i32> = visual_line_clips.iter().map(|v| v.cache_idx).collect();
    // Issue #901 第三十轮问题1: 构造 visual line epoch 数组。
    let vl_epochs: Vec<u64> = visual_line_clips.iter().map(|v| v.layout_epoch).collect();
    let vl_qtextline_idxs: Vec<i32> = visual_line_clips.iter().map(|v| v.qtextline_idx).collect();
    let vl_y: Vec<f64> = visual_line_clips.iter().map(|v| v.y).collect();
    let vl_height: Vec<f64> = visual_line_clips.iter().map(|v| v.height).collect();
    let vl_doc_width: Vec<f64> = visual_line_clips.iter().map(|v| v.doc_width).collect();
    let vl_para_y: Vec<f64> = visual_line_clips.iter().map(|v| v.para_y).collect();
    let vl_paragraph_ids: Vec<u64> = visual_line_clips.iter().map(|v| v.paragraph_id).collect();
    // Issue #901 第三十一轮问题1: 构造 visual line has_qt_layout 数组，
    // 传给 C++ 侧跳过空段视觉行的 layout 查询。
    let vl_has_qt_layout: Vec<bool> = visual_line_clips.iter().map(|v| v.has_qt_layout).collect();

    let clip_x: Vec<f64> = animation_clip_rects.iter().map(|c| c.x).collect();
    let clip_y: Vec<f64> = animation_clip_rects.iter().map(|c| c.y).collect();
    let clip_w: Vec<f64> = animation_clip_rects.iter().map(|c| c.w).collect();
    let clip_h: Vec<f64> = animation_clip_rects.iter().map(|c| c.h).collect();

    // Issue #904 复核 1: 整体段落 y 偏移数组（复用已有 transform 插值）。
    let offset_ids: Vec<u64> = paragraph_y_offsets.iter().map(|(id, _)| *id).collect();
    let offset_values: Vec<f64> = paragraph_y_offsets
        .iter()
        .map(|(_, value)| *value)
        .collect();

    let para_count = paragraphs.len() as i32;
    let vl_count = visual_line_clips.len() as i32;
    let clip_count = animation_clip_rects.len() as i32;
    let offset_count = paragraph_y_offsets.len() as i32;

    let text_ptrs_ptr = text_ptrs.as_ptr();
    let text_lens_ptr = text_lens.as_ptr();
    let cache_idxs_ptr = cache_idxs.as_ptr();
    let para_epochs_ptr = para_epochs.as_ptr();
    let para_y_ptr = para_y.as_ptr();
    let paragraph_ids_ptr = paragraph_ids.as_ptr();
    let content_revisions_ptr = content_revisions.as_ptr();
    let paragraph_heights_ptr = paragraph_heights.as_ptr();
    let vl_cache_idxs_ptr = vl_cache_idxs.as_ptr();
    let vl_epochs_ptr = vl_epochs.as_ptr();
    let vl_qtextline_idxs_ptr = vl_qtextline_idxs.as_ptr();
    let vl_y_ptr = vl_y.as_ptr();
    let vl_height_ptr = vl_height.as_ptr();
    let vl_doc_width_ptr = vl_doc_width.as_ptr();
    let vl_para_y_ptr = vl_para_y.as_ptr();
    let vl_paragraph_ids_ptr = vl_paragraph_ids.as_ptr();
    let vl_has_qt_layout_ptr = vl_has_qt_layout.as_ptr();
    let clip_x_ptr = clip_x.as_ptr();
    let clip_y_ptr = clip_y.as_ptr();
    let clip_w_ptr = clip_w.as_ptr();
    let clip_h_ptr = clip_h.as_ptr();
    let offset_id_ptr = offset_ids.as_ptr();
    let offset_val_ptr = offset_values.as_ptr();

    let success = cpp!(unsafe [
        root_raw as "QSGNode*",
        item_ptr as "QQuickItem*",
        text_ptrs_ptr as "const char**",
        text_lens_ptr as "const int*",
        cache_idxs_ptr as "const int*",
        para_epochs_ptr as "const uint64_t*",
        para_y_ptr as "const double*",
        paragraph_ids_ptr as "const uint64_t*",
        content_revisions_ptr as "const uint64_t*",
        paragraph_heights_ptr as "const double*",
        para_count as "int",
        offset_id_ptr as "const uint64_t*",
        offset_val_ptr as "const double*",
        offset_count as "int",
        vl_cache_idxs_ptr as "const int*",
        vl_epochs_ptr as "const uint64_t*",
        vl_qtextline_idxs_ptr as "const int*",
        vl_y_ptr as "const double*",
        vl_height_ptr as "const double*",
        vl_doc_width_ptr as "const double*",
        vl_para_y_ptr as "const double*",
        vl_paragraph_ids_ptr as "const uint64_t*",
        vl_has_qt_layout_ptr as "const bool*",
        vl_count as "int",
        font_size as "float",
        font_family_q as "QString",
        scroll_y as "double",
        color_q as "QString",
        clip_x_ptr as "const double*",
        clip_y_ptr as "const double*",
        clip_w_ptr as "const double*",
        clip_h_ptr as "const double*",
        clip_count as "int",
        origin_x as "double",
        generation as "uint64_t",
        force_full_update as "bool",
        session_id as "uint64_t"
    ] -> bool as "bool" {
        return update_text_nodes_incremental(
            root_raw, item_ptr,
            text_ptrs_ptr, text_lens_ptr,
            cache_idxs_ptr,
            para_epochs_ptr,
            para_y_ptr,
            paragraph_ids_ptr,
            content_revisions_ptr,
            paragraph_heights_ptr,
            para_count,
            offset_id_ptr, offset_val_ptr, offset_count,
            vl_cache_idxs_ptr,
            vl_epochs_ptr,
            vl_qtextline_idxs_ptr,
            vl_y_ptr, vl_height_ptr,
            vl_doc_width_ptr,
            vl_para_y_ptr,
            vl_paragraph_ids_ptr,
            vl_has_qt_layout_ptr,
            vl_count,
            font_size, font_family_q,
            scroll_y, color_q,
            clip_x_ptr, clip_y_ptr,
            clip_w_ptr, clip_h_ptr,
            clip_count,
            origin_x,
            generation,
            force_full_update,
            session_id
        );
    });

    success
}

/// Issue #904 复核 12：progress 帧只更新已有段落的 transform y 偏移。
///
/// 直接复用 Qt 官方 `QSGTransformNode::setMatrix()` 移动现有子树，不重建段落、
/// 不发静态 clip、不动纹理。段落 identity 是静态层已登记的稳定 ParagraphId。
///
/// # Safety
/// `root_raw` 必须是有效的 QSGNode 指针；`item_ptr` 必须是有效的 QQuickItem 指针。
pub fn update_paragraph_motion_transforms(
    root_raw: *mut std::ffi::c_void,
    item_ptr: *mut std::ffi::c_void,
    paragraph_y_offsets: &[(u64, f64)],
) -> bool {
    if paragraph_y_offsets.is_empty() {
        return false;
    }
    let offset_ids: Vec<u64> = paragraph_y_offsets.iter().map(|(id, _)| *id).collect();
    let offset_values: Vec<f64> = paragraph_y_offsets
        .iter()
        .map(|(_, value)| *value)
        .collect();
    let offset_count = offset_ids.len() as i32;
    let offset_id_ptr = offset_ids.as_ptr();
    let offset_val_ptr = offset_values.as_ptr();
    cpp!(unsafe [
        root_raw as "QSGNode*",
        item_ptr as "QQuickItem*",
        offset_id_ptr as "const uint64_t*",
        offset_val_ptr as "const double*",
        offset_count as "int"
    ] -> bool as "bool" {
        return update_paragraph_motion_transforms(root_raw, item_ptr, offset_id_ptr, offset_val_ptr, offset_count);
    })
}

/// Issue #901 第十轮问题4: 清理指定 item 的 ParagraphId→QSGNode 映射。
///
/// 在渲染线程调用（如 sceneGraphInvalidated 回调），避免全局 map 中残留悬空指针。
/// 不删除 QSGNode（由 Qt 场景图自行管理），只清理 map 条目。
///
/// # Safety
/// `item_ptr` 必须是有效的 QQuickItem 指针或 null（null 时无操作）。
#[allow(dead_code)]
pub fn clear_incremental_para_map(item_ptr: *mut std::ffi::c_void) {
    if item_ptr.is_null() {
        return;
    }
    cpp!(unsafe [
        item_ptr as "QQuickItem*"
    ] {
        clear_incremental_para_map(item_ptr);
    });
}

/// Issue #901 第十三轮问题5: 在 GUI 线程调用，通过 QQuickWindow::scheduleRenderJob
/// 调度渲染线程清理 `g_incremental_para_map[item_ptr]`。
///
/// 用于 `QQuickItem::release_resources()` 和切章/清文档场景。
/// GUI 线程不能直接 erase 全局 map（与渲染线程的 `update_paint_node` 数据竞争），
/// `scheduleRenderJob` 保证 job 在渲染线程执行，与同在渲染线程的
/// `update_text_nodes_incremental` 读写互斥安全。
///
/// # Safety
/// `item_ptr` 必须是有效的 QQuickItem 指针或 null（null 时无操作）。
pub fn schedule_clear_incremental_para_map(item_ptr: *mut std::ffi::c_void) {
    if item_ptr.is_null() {
        return;
    }
    cpp!(unsafe [
        item_ptr as "QQuickItem*"
    ] {
        schedule_clear_incremental_para_map(item_ptr);
    });
}

/// Issue #901 第十三轮问题5: 在渲染线程直接清理（用于 sceneGraphInvalidated 回调）。
///
/// `sceneGraphInvalidated` 在渲染线程触发，回调直接在渲染线程执行，
/// 与 `update_paint_node` 互斥安全。
///
/// # Safety
/// `item_ptr` 是任意指针值（用作 map key，不解引用），可为 null（null 时无操作）。
pub fn clear_incremental_para_map_render_thread(item_ptr: *mut std::ffi::c_void) {
    if item_ptr.is_null() {
        return;
    }
    cpp!(unsafe [
        item_ptr as "void*"
    ] {
        clear_incremental_para_map_render_thread(item_ptr);
    });
}
