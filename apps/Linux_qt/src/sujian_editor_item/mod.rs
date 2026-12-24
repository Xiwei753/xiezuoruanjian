//! Linux_qt 自研写作区 — 唯一主路径
//!
//! 路线：SujianEditorItem(QQuickItem) + QTextLayout/QTextLine + QSGTextNode (Qt 6.7+ public API)
//!       + Rust Coordinator → immutable RenderPlan → Scene Graph renderer
//!
//! Qt 成熟路线原则（Issue #501 / #658）：
//!   排版一次，视觉快照一次，动画阶段不再理解文字。
//!
//!   - updatePaintNode() 只消费已准备好的视觉数据，不做排版/业务 diff/磁盘操作
//!   - QTextLayout/QTextLine 一次排版，QSGTextNode::addTextLayout() 把已排好的 layout 交给 Qt 文本节点
//!   - 动画纹理从行快照 UV 裁剪提取，不再为每个 QGlyphRun 重新排版
//!   - TextAnimationGlyphInfo 只携带位置/尺寸/透明度/纹理引用，不携带 byte_range/para_text/font_id
//!   - QSGTransformNode 负责位移，QSGOpacityNode 负责淡入淡出，UV/sourceRect 负责裁剪
//!
//! 禁止旧路线：DocumentHandler / TextArea / QTextDocument / QQuickPaintedItem / QSG 三层 overlay
//!             EditorAnimationOverlay / EditorGlyphGhost / visual_transaction_json QML overlay
//!             整块 QImage -> QSGImageNode 栅格化（Issue #658 已删除）

// =============================================================================
// sujian_editor_item - Linux_qt self-rendered editor item
// =============================================================================

pub(crate) mod animation;
pub(crate) mod cursor_animation;
/// Issue #707 评论 5723616999: 改 `pub` 让集成测试能访问 `CursorController`。
pub mod cursor_controller;
pub(crate) mod edit_flow;
pub(crate) mod edit_motion;
pub(crate) mod edit_snapshot;
pub(crate) mod editing;
pub(crate) mod frame_submission;
pub(crate) mod handwriting_layer;
pub(crate) mod ime_visual;
pub use handwriting_layer::register_preferences as register_handwriting_preferences;
pub use selection_mesh::register_selection_style;
pub(crate) mod input_host;
pub(crate) mod layout_ops;
pub(crate) mod layout_revision;
pub(crate) mod layout_snapshot;
pub(crate) mod line_snapshot;
pub(crate) mod line_snapshot_builder;
pub(crate) mod pipeline;
pub(crate) mod pointer_diagnostics;
/// Issue #819 评论 5956495850 第 6 节：左键指针手势状态机。
/// 是 `pointer_drag_selecting` / `selection_gesture_active` 的唯一 owner。
pub(crate) mod pointer_gesture;
#[allow(clippy::misnamed_getters)]
pub(crate) mod properties;
pub(crate) mod qquickitem_impl;
pub(crate) mod qt_text_node;
/// Issue #707 评论 5723616999: 改 `pub` 让集成测试能访问 `RenderPlan`。
pub mod render_plan;
pub(crate) mod rendering;
/// Issue #707 评论 5724685300: 内部状态测试 — 在模块内部直接访问 pub(crate) 字段。
#[cfg(test)]
mod runtime_tests;
pub(crate) mod scene_graph_renderer;
pub(crate) mod selection_mesh;
pub(crate) mod snapshot_id;
pub(crate) mod text_decorations;
pub(crate) mod text_motion;
pub(crate) mod text_utils;
pub(crate) mod texture_cache;
pub(crate) mod transaction;

use crate::editor::input::{self, EditorInputHost};
use crate::editor::layout::{
    text_baseline_y, CaretAffinity, CursorLayoutRect, EditorLayout, LayoutParams, LayoutSnapshot,
    VisualLine,
};
use crate::editor::renderer;
use crate::editor::scene_graph;
use cpp::cpp;
use qmetaobject::prelude::*;
use qmetaobject::{QQuickItem, QRectF, QString};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use text_utils::{
    byte_to_char_index, char_to_byte_index, clamp_to_char_boundary, normalize_plain_text,
};

use writer_core::editor::EditorTransactionCause;

// Issue #735: 重新导出 Linux 私有视觉类型，供 `use super::*` 的子模块使用。
pub(crate) use edit_motion::CursorRect;

#[derive(Clone, Debug)]
pub(crate) struct PreeditAttribute {
    pub start: usize,
    pub length: usize,
    pub kind: PreeditAttributeKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PreeditAttributeKind {
    Underline,
    Cursor,
    TextColor { color: String },
    BackgroundColor { color: String },
    FontUnderline,
}

cpp! {{
    #include <QtGui/QFont>
    #include <QtGui/QPainter>
    #include <QByteArray>
    #include <QGuiApplication>
    #include <QMetaMethod>
    #include <QMetaObject>
    #include <QStringList>
}}

mod editor_color_fallback {
    pub const TEXT_COLOR: &str = "#E2E2E5";
    pub const SELECTION_COLOR: &str = "#006497";
    pub const SELECTED_TEXT_COLOR: &str = "#CCE5FF";
    pub const CURSOR_COLOR: &str = "#006497";
}

pub(crate) fn editor_debug_log(msg: &str) {
    if std::env::var("SUJIAN_EDITOR_DEBUG").is_ok() || std::env::var("WRITER_DEBUG").is_ok() {
        eprintln!("{}", msg);
    }
}

pub(crate) fn editor_animation_debug_log(msg: &str) {
    if std::env::var("SUJIAN_EDITOR_ANIMATION_DEBUG").is_ok()
        || std::env::var("SUJIAN_EDITOR_DEBUG").is_ok()
        || std::env::var("WRITER_DEBUG").is_ok()
    {
        eprintln!("{}", msg);
    }
}

// Issue #690 评论 5675007226 步骤 5: 把每笔动画的紧凑事件写入正式诊断包
// （`writer_diagnostics`），不再只走 env 控制的 `editor_animation_debug_log` eprintln。
//
// 只在四点各触发一次：事务创建（create）、被新编辑 retarget（rebase）、
// 未被本次编辑覆盖而继续自播（keep）、播放完成（complete）。
// 不逐帧刷日志。diagnostics 在桌面端默认开启，普通实测包（不带 debug 环境变量）即可在
// zip 中看到 transaction key / operation kind / old-new caret / visual unit kinds /
// 首帧时间 / 完成或 retarget 原因，便于排查"文字领先光标"是不是同一个 frame sample、
// 哪个 unit 被重启。
//
// `record_event` 经由 `writer_diagnostics` 后台 writer 落盘；未初始化/禁用时直接丢弃。

/// Issue #815 评论 6042062633 修改 7/8: "编辑发生了但没有动画" 的正式跳过事件字段。
///
/// 诊断包里只看 `cause` 就知道是哪一类跳过；但真正的实现要求在
/// [`editor_animation_transaction_skipped_event`] 的各个调用点已经闭环：
/// **开启协同动画时，可见字符 Insert 必须拿到 cursor track，
/// InsertReveal 必须由这同一条 track 驱动。** 拿不到就记事件并跳过，
/// 不允许退化成"文字自己播、光标不动"。
#[derive(Clone, Copy, Debug)]
pub(crate) struct AnimationSkipFields<'a> {
    /// 跳过原因短码，例如 `suppressed_by_context` / `caret_geometry_missing` /
    /// `missing_inserted_range` / `coordinated_without_cursor_track` /
    /// `empty_units_and_cursor_track` / `composition_commit_build_failed`。
    pub cause: &'a str,
    pub operation_kind: &'a str,
    pub typing_animation_enabled: bool,
    pub smooth_cursor_enabled: bool,
    pub coordinated_animation_enabled: bool,
    pub old_caret_present: bool,
    pub new_caret_present: bool,
    pub inserted_range: Option<(usize, usize)>,
    pub unit_kinds: &'a str,
    pub cursor_track_present: bool,
    pub is_scrolling: bool,
    pub is_loading: bool,
    pub is_applying_format: bool,
    pub transaction_id: Option<u64>,
    pub generation: u64,
}

/// Issue #815 评论 6042062633 修改 7/8: 记录 `editor.anim.transaction_skipped` 正式诊断事件。
///
/// 以前这些跳过点都是静默 `return None`（或只有 env-gated debug log），诊断包里看到的是
/// "只有 Delete 没有 Insert"，完全猜不出原因。现在每一个跳过点都必须报出原因。
pub(crate) fn editor_animation_transaction_skipped_event(fields: &AnimationSkipFields<'_>) {
    use std::collections::BTreeMap;
    let mut f = BTreeMap::new();
    if let Some(id) = fields.transaction_id {
        f.insert("transaction_id".to_string(), serde_json::json!(id));
    }
    f.insert(
        "generation".to_string(),
        serde_json::json!(fields.generation),
    );
    f.insert(
        "cause".to_string(),
        serde_json::Value::String(fields.cause.to_string()),
    );
    f.insert(
        "operation_kind".to_string(),
        serde_json::Value::String(fields.operation_kind.to_string()),
    );
    f.insert(
        "typing_animation_enabled".to_string(),
        serde_json::json!(fields.typing_animation_enabled),
    );
    f.insert(
        "smooth_cursor_enabled".to_string(),
        serde_json::json!(fields.smooth_cursor_enabled),
    );
    f.insert(
        "coordinated_animation_enabled".to_string(),
        serde_json::json!(fields.coordinated_animation_enabled),
    );
    f.insert(
        "old_caret_present".to_string(),
        serde_json::json!(fields.old_caret_present),
    );
    f.insert(
        "new_caret_present".to_string(),
        serde_json::json!(fields.new_caret_present),
    );
    f.insert(
        "inserted_range".to_string(),
        match fields.inserted_range {
            Some((s, e)) => serde_json::json!([s, e]),
            None => serde_json::Value::Null,
        },
    );
    f.insert(
        "unit_kinds".to_string(),
        serde_json::Value::String(fields.unit_kinds.to_string()),
    );
    f.insert(
        "cursor_track_present".to_string(),
        serde_json::json!(fields.cursor_track_present),
    );
    f.insert(
        "is_scrolling".to_string(),
        serde_json::json!(fields.is_scrolling),
    );
    f.insert(
        "is_loading".to_string(),
        serde_json::json!(fields.is_loading),
    );
    f.insert(
        "is_applying_format".to_string(),
        serde_json::json!(fields.is_applying_format),
    );

    writer_diagnostics::record_event(writer_diagnostics::DiagnosticEvent {
        timestamp_ms: chrono::Utc::now().timestamp_millis(),
        sequence: 0,
        session_id: String::new(),
        level: writer_diagnostics::DiagnosticLevel::Warn,
        origin: writer_diagnostics::DiagnosticOrigin::App,
        event: "editor.anim.transaction_skipped".to_string(),
        target: "editor.anim".to_string(),
        // 日志只暴露 cause —— 其余字段用于确认"是不是被哪个开关关掉了"。
        message: Some(fields.cause.to_string()),
        fields: f,
    });
}

#[derive(QObject)]
pub struct SujianEditorItem {
    #[allow(dead_code)]
    base: qt_base_class!(trait QQuickItem),

    #[allow(dead_code)]
    plain_text: qt_property!(QString; READ plain_text WRITE set_plain_text NOTIFY plain_text_changed),
    /// Issue #978: 轻量正文长度/空事实，供 QML 每键更新，不复制整章正文。
    #[allow(dead_code)]
    plain_text_length: qt_property!(u32; READ plain_text_length NOTIFY text_changed),
    #[allow(dead_code)]
    content_empty: qt_property!(bool; READ content_empty NOTIFY text_changed),
    /// Issue #943: the authoritative Core EditorKernel text revision.
    #[allow(dead_code)]
    text_revision: qt_property!(u64; READ text_revision NOTIFY text_changed),
    #[allow(dead_code)]
    content_height: qt_property!(f32; READ content_height NOTIFY content_height_changed),
    #[allow(dead_code)]
    cursor_position: qt_property!(u32; READ cursor_position NOTIFY cursor_position_changed),
    #[allow(dead_code)]
    has_selection: qt_property!(bool; READ has_selection NOTIFY selection_changed),
    /// UTF-8 byte offsets for annotation anchors; unlike cursor_position these are not character counts.
    #[allow(dead_code)]
    selection_start_byte: qt_property!(u32; READ selection_start_byte NOTIFY selection_changed),
    #[allow(dead_code)]
    selection_end_byte: qt_property!(u32; READ selection_end_byte NOTIFY selection_changed),
    #[allow(dead_code)]
    editor_enabled: qt_property!(bool; READ editor_enabled WRITE set_editor_enabled NOTIFY editor_enabled_changed),
    #[allow(dead_code)]
    font_pixel_size: qt_property!(f32; READ font_pixel_size WRITE set_font_pixel_size NOTIFY visual_settings_changed),
    #[allow(dead_code)]
    font_family: qt_property!(QString; READ font_family WRITE set_font_family NOTIFY visual_settings_changed),
    #[allow(dead_code)]
    line_spacing: qt_property!(f32; READ line_spacing WRITE set_line_spacing NOTIFY visual_settings_changed),
    #[allow(dead_code)]
    text_indent: qt_property!(f32; READ text_indent WRITE set_text_indent NOTIFY visual_settings_changed),
    #[allow(dead_code)]
    padding: qt_property!(f32; READ padding WRITE set_padding NOTIFY visual_settings_changed),
    #[allow(dead_code)]
    text_color: qt_property!(QString; READ text_color WRITE set_text_color NOTIFY visual_settings_changed),
    #[allow(dead_code)]
    selection_color: qt_property!(QString; READ selection_color WRITE set_selection_color NOTIFY visual_settings_changed),
    #[allow(dead_code)]
    selected_text_color: qt_property!(QString; READ selected_text_color WRITE set_selected_text_color NOTIFY visual_settings_changed),
    #[allow(dead_code)]
    selection_corner_radius: qt_property!(f32; READ selection_corner_radius WRITE set_selection_corner_radius NOTIFY visual_settings_changed),
    #[allow(dead_code)]
    selection_alpha: qt_property!(f32; READ selection_alpha WRITE set_selection_alpha NOTIFY visual_settings_changed),
    #[allow(dead_code)]
    cursor_color: qt_property!(QString; READ cursor_color WRITE set_cursor_color NOTIFY visual_settings_changed),
    #[allow(dead_code)]
    smooth_cursor_enabled: qt_property!(bool; READ smooth_cursor_enabled WRITE set_smooth_cursor_enabled NOTIFY visual_settings_changed),
    #[allow(dead_code)]
    cursor_animation_duration_ms: qt_property!(u32; READ cursor_animation_duration_ms WRITE set_cursor_animation_duration_ms NOTIFY visual_settings_changed),
    #[allow(dead_code)]
    typing_animation_enabled: qt_property!(bool; READ typing_animation_enabled WRITE set_typing_animation_enabled NOTIFY visual_settings_changed),
    #[allow(dead_code)]
    typing_animation_duration_ms: qt_property!(u32; READ typing_animation_duration_ms WRITE set_typing_animation_duration_ms NOTIFY visual_settings_changed),
    /// Issue #819: 协同 InsertReveal/DeleteConceal 的空间边界直接来自同一笔 cursor track
    /// 的当前帧。非协同时才是独立文字 timeline + 独立 smooth cursor。
    /// 要求有效 caret motion 否则文字动画也不启动；
    /// false 时 typing_animation_enabled 只决定文字动画，smooth_cursor_enabled 只决定光标动画，
    /// 两者独立，同时为 true 不等于协同。
    #[allow(dead_code)]
    coordinated_animation_enabled: qt_property!(bool; READ coordinated_animation_enabled WRITE set_coordinated_animation_enabled NOTIFY visual_settings_changed),
    #[allow(dead_code)]
    last_transaction_summary: qt_property!(QString; READ last_transaction_summary NOTIFY transaction_created),
    #[allow(dead_code)]
    last_animation_event_count: qt_property!(u32; READ last_animation_event_count NOTIFY transaction_created),
    #[allow(dead_code)]
    scroll_y: qt_property!(f32; READ scroll_y WRITE set_scroll_y NOTIFY visual_settings_changed),
    #[allow(dead_code)]
    viewport_height: qt_property!(f32; READ viewport_height WRITE set_viewport_height NOTIFY visual_settings_changed),
    #[allow(dead_code)]
    is_scrolling: qt_property!(bool; READ is_scrolling WRITE set_is_scrolling NOTIFY visual_settings_changed),
    #[allow(dead_code)]
    is_loading: qt_property!(bool; READ is_loading WRITE set_is_loading NOTIFY visual_settings_changed),
    #[allow(dead_code)]
    is_applying_format: qt_property!(bool; READ is_applying_format WRITE set_is_applying_format NOTIFY visual_settings_changed),
    #[allow(dead_code)]
    cursor_rect_x: qt_property!(f32; READ cursor_rect_x NOTIFY cursor_rect_changed),
    #[allow(dead_code)]
    cursor_rect_y: qt_property!(f32; READ cursor_rect_y NOTIFY cursor_rect_changed),
    #[allow(dead_code)]
    cursor_rect_width: qt_property!(f32; READ cursor_rect_width NOTIFY cursor_rect_changed),
    #[allow(dead_code)]
    cursor_rect_height: qt_property!(f32; READ cursor_rect_height NOTIFY cursor_rect_changed),
    // Issue #727 评论 5757225958 问题2: 删除 visual_cursor_rect_y / visual_cursor_rect_height
    // qt_property，这套只为 QML auto-follow anchor 服务的旧接口已无消费者。
    #[allow(dead_code)]
    cursor_visible: qt_property!(bool; READ cursor_visible NOTIFY cursor_rect_changed),
    #[allow(dead_code)]
    cursor_blink_visible: qt_property!(bool; READ cursor_blink_visible NOTIFY cursor_rect_changed),
    #[allow(dead_code)]
    cursor_should_be_visible: qt_property!(bool; READ cursor_should_be_visible NOTIFY cursor_rect_changed),
    #[allow(dead_code)]
    cursor_blink_opacity: qt_property!(f32; READ cursor_blink_opacity NOTIFY cursor_rect_changed),
    #[allow(dead_code)]
    anchor_rect_x: qt_property!(f32; READ anchor_rect_x NOTIFY selection_changed),
    #[allow(dead_code)]
    anchor_rect_y: qt_property!(f32; READ anchor_rect_y NOTIFY selection_changed),
    #[allow(dead_code)]
    anchor_rect_width: qt_property!(f32; READ anchor_rect_width NOTIFY selection_changed),
    #[allow(dead_code)]
    anchor_rect_height: qt_property!(f32; READ anchor_rect_height NOTIFY selection_changed),
    #[allow(dead_code)]
    anchor_position: qt_property!(u32; READ anchor_position NOTIFY selection_changed),
    #[allow(dead_code)]
    current_selection_text: qt_property!(QString; READ current_selection_text NOTIFY selection_changed),

    #[allow(dead_code)]
    plain_text_changed: qt_signal!(),
    #[allow(dead_code)]
    text_changed: qt_signal!(),
    #[allow(dead_code)]
    content_height_changed: qt_signal!(),
    #[allow(dead_code)]
    cursor_position_changed: qt_signal!(),
    #[allow(dead_code)]
    selection_changed: qt_signal!(),
    #[allow(dead_code)]
    editor_enabled_changed: qt_signal!(),
    #[allow(dead_code)]
    visual_settings_changed: qt_signal!(),
    #[allow(dead_code)]
    transaction_created: qt_signal!(),
    #[allow(dead_code)]
    cursor_rect_changed: qt_signal!(),
    #[allow(dead_code)]
    explicit_clear_requested: qt_signal!(),
    #[allow(dead_code)]
    context_menu_requested: qt_signal!(x: f32, y: f32),
    #[allow(dead_code)]
    hide_context_menu_requested: qt_signal!(),
    /// Issue #843: 编辑事务事实 signal。
    ///
    /// 在 `apply_edit_with_visuals()` 成功并拿到 `EditorEditResult` 后发出。
    /// cause 来自 `visual_cause`（当前真实输入语义，如 Paste/Typing/Delete），
    /// **不是** `result.cause`（pipeline cause）——粘贴时 pipeline cause 仍是 Typing，
    /// 但 visual_cause 是 Paste，透传 visual_cause 才能让 Core 正确分类。
    /// inserted_chars/deleted_chars 来自 `result.content_delta`，修订号和 patch 范围来自 Core 结果。
    /// 纯 cursor/selection 移动（content_delta 全 0）不发。
    /// QML 连接此 signal 后直接调用 `record_editor_change_stats`，不再用文本长度 diff 猜统计。
    editor_change_applied: qt_signal!(
        cause: QString,
        inserted_chars: u32,
        deleted_chars: u32,
        base_revision: u64,
        new_revision: u64,
        patch_ranges_json: QString,
        changes_json: QString,
        old_selection_anchor: u64,
        old_selection_head: u64,
        new_selection_anchor: u64,
        new_selection_head: u64,
        before_text_sha256: QString,
        after_text_sha256: QString
    ),

    #[allow(dead_code)]
    configure_handwriting_font:
        qt_method!(fn(&mut self, source: QString, enabled: bool, duration: u32)),
    #[allow(dead_code)]
    proof_ink_available: qt_method!(fn(&self) -> bool),
    #[allow(dead_code)]
    begin_proof_ink:
        qt_method!(fn(&mut self, byte_offset: u32, edited: QString, erase: bool) -> bool),
    #[allow(dead_code)]
    set_proof_ink_progress: qt_method!(fn(&mut self, progress: f64)),
    #[allow(dead_code)]
    clear_proof_ink: qt_method!(fn(&mut self)),
    get_plain_text: qt_method!(fn(&self) -> QString),
    /// 纠错显示重映射的原文片段校验：按 UTF-8 字节范围比较，不在 QML 复制整章正文。
    #[allow(dead_code)]
    text_range_matches:
        qt_method!(fn(&self, start_byte: u32, end_byte: u32, expected: QString) -> bool),
    /// Issue #1052：保存路径唯一正文快照入口。一次返回同一 Core 已提交版本的
    /// `content` / `textRevision` / `authoritativeRevision` / `contentSha256`，
    /// 保存不得再把正文与 revision 分开读取。
    #[allow(dead_code)]
    get_save_snapshot: qt_method!(fn(&mut self) -> QString),
    #[allow(dead_code)]
    set_plain_text: qt_method!(fn(&mut self, text: QString)),
    /// Issue #853: QML uses this only when the document identity changes; it
    /// always begins a fresh visual session, even when the canonical text matches.
    #[allow(dead_code)]
    load_document_text: qt_method!(fn(&mut self, text: QString)),
    #[allow(dead_code)]
    reload_plain_text: qt_method!(fn(&mut self, text: QString)),
    #[allow(dead_code)]
    clear_undo_stack: qt_method!(fn(&mut self)),
    #[allow(dead_code)]
    insert_text: qt_method!(fn(&mut self, text: QString)),
    #[allow(dead_code)]
    delete_backward: qt_method!(fn(&mut self)),
    #[allow(dead_code)]
    delete_forward: qt_method!(fn(&mut self)),
    #[allow(dead_code)]
    delete_selection: qt_method!(fn(&mut self)),
    #[allow(dead_code)]
    select_all: qt_method!(fn(&mut self)),
    #[allow(dead_code)]
    selected_text: qt_method!(fn(&self) -> QString),
    /// Replaces one validated text match through the normal Core Replace transaction.
    #[allow(dead_code)]
    replace_text_match: qt_method!(
        fn(
            &mut self,
            start_byte: u32,
            end_byte: u32,
            original: QString,
            replacement: QString,
            expected_revision: u64,
        ) -> bool
    ),
    /// Issue #951：更新与当前正文 revision 绑定的文字装饰范围。
    #[allow(dead_code)]
    set_text_decorations_json: qt_method!(fn(&mut self, decorations_json: QString)),
    /// Reveal a validated text range without changing the document.
    #[allow(dead_code)]
    reveal_text_match: qt_method!(
        fn(
            &mut self,
            start_byte: u32,
            end_byte: u32,
            original: QString,
            expected_revision: u64,
        ) -> bool
    ),
    /// Finds nonoverlapping literal matches in the live chapter, in UTF-8 bytes.
    #[allow(dead_code)]
    chapter_matches: qt_method!(fn(&self, query: QString) -> QString),
    /// Replaces all matches in the current chapter as one undoable Core edit.
    #[allow(dead_code)]
    replace_all_text_matches: qt_method!(
        fn(&mut self, query: QString, replacement: QString, expected_revision: u64) -> bool
    ),
    #[allow(dead_code)]
    undo: qt_method!(fn(&mut self)),
    #[allow(dead_code)]
    redo: qt_method!(fn(&mut self)),
    #[allow(dead_code)]
    handle_key: qt_method!(fn(&mut self, key: i32, modifiers: i32) -> bool),
    #[allow(dead_code)]
    pointer_press: qt_method!(fn(&mut self, x: f32, y: f32)),
    #[allow(dead_code)]
    pointer_move: qt_method!(fn(&mut self, x: f32, y: f32)),
    #[allow(dead_code)]
    pointer_release: qt_method!(fn(&mut self)),
    #[allow(dead_code)]
    pointer_cancel: qt_method!(fn(&mut self)),
    #[allow(dead_code)]
    record_pointer_activity: qt_method!(fn(&mut self, kind: QString, x: f32, y: f32, buttons: i32)),
    #[allow(dead_code)]
    click_at: qt_method!(fn(&mut self, x: f32, y: f32, extend: bool)),
    #[allow(dead_code)]
    prepare_context_menu_at: qt_method!(fn(&mut self, x: f32, y: f32)),
    #[allow(dead_code)]
    drag_select_at: qt_method!(fn(&mut self, x: f32, y: f32)),
    #[allow(dead_code)]
    clipboard_copy: qt_method!(fn(&mut self) -> bool),
    #[allow(dead_code)]
    clipboard_paste: qt_method!(fn(&mut self)),
    #[allow(dead_code)]
    insert_preedit: qt_method!(fn(&mut self, text: QString)),
    #[allow(dead_code)]
    commit_preedit: qt_method!(fn(&mut self, text: QString)),
    #[allow(dead_code)]
    cancel_preedit: qt_method!(fn(&mut self)),
    #[allow(dead_code)]
    flush_content_height: qt_method!(fn(&mut self)),
    #[allow(dead_code)]
    tick_cursor_animation: qt_method!(fn(&mut self)),
    #[allow(dead_code)]
    long_press_at: qt_method!(fn(&mut self, x: f32, y: f32)),
    /// Issue #898：MouseArea onPressAndHold 调用。
    /// 状态机激活长按选择后，再由 long_press_at 选词。
    /// 左键长按只负责选择，不弹菜单（菜单只由右键入口触发）。
    #[allow(dead_code)]
    activate_pointer_long_press: qt_method!(fn(&mut self, x: f32, y: f32)),
    #[allow(dead_code)]
    select_word_at: qt_method!(fn(&mut self, x: f32, y: f32)),
    #[allow(dead_code)]
    request_text_input_focus: qt_method!(fn(&mut self)),
    #[allow(dead_code)]
    snap_next_cursor_update: qt_method!(fn(&mut self)),
    /// Issue #1047：按 Unicode 字符索引恢复折叠光标（章节阅读位置）。
    /// 返回是否接受本次设置；内部会把 char 索引转成 UTF-8 byte offset。
    #[allow(dead_code)]
    set_cursor_position_chars: qt_method!(fn(&mut self, index: u32) -> bool),
    #[allow(dead_code)]
    verify_animation_signal_meta_object: qt_method!(fn(&self) -> bool),

    pipeline: pipeline::LinuxEditorPipeline,
    current_content_height: f32,
    content_height_dirty: Cell<bool>,
    current_editor_enabled: bool,
    /// Issue #714: 鼠标拖选状态标志。MouseButtonPress 时置 true，
    /// MouseButtonRelease 时置 false。用于区分拖选和普通点击。
    pointer_drag_selecting: bool,
    /// Issue #810 评论 问题2: 平台 selection gesture 生命周期标志。
    ///
    /// 与 `pointer_drag_selecting` 的区别：
    /// - `pointer_drag_selecting` 只在 MouseMove 拖选期间为 true（press/release 之间且移动了）。
    /// - `selection_gesture_active` 覆盖整个选择手势生命周期：从 press 开始拖选到
    ///   release 结束的明确窗口，包括长按/选词手势。
    ///
    /// 与 Core `has_selection` 的区别：
    /// - `pipeline.has_selection()` 是 Core 业务真相：选区是否存在（anchor != cursor）。
    /// - `selection_gesture_active` 是平台手势状态：用户当前是否正在用指针进行选择手势。
    ///
    /// 两者必须分离：长按/拖选结束后选区仍然存在（has_selection=true），
    /// 但手势已结束（selection_gesture_active=false），此时普通 caret 应恢复运动，
    /// 不再强制 Snap。反之手势进行中即使 has_selection 暂时为 false（如点击同一位置）
    /// 也应保持 Snap 避免光标跳动。
    selection_gesture_active: bool,
    /// Issue #819 评论 5956495850 第 6 节：左键指针手势状态机。
    /// 是 `pointer_drag_selecting` / `selection_gesture_active` 的唯一 owner。
    /// 上面两个 bool 字段保留（render_plan_builder / rendering 仍读它们），
    /// 但其值由状态机维护：每次状态机 transition 后，把状态机的
    /// `pointer_drag_selecting()` / `selection_gesture_active()` 同步回这两个字段。
    pointer_gesture: pointer_gesture::PointerGestureState,
    pointer_diagnostics: pointer_diagnostics::PointerDiagnostics,
    current_font_pixel_size: f32,
    current_font_family: QString,
    handwriting: handwriting_layer::HandwritingLayer,
    handwriting_source: QString,
    handwriting_clip: Vec<[f64; 4]>,
    current_line_spacing: f32,
    current_text_indent: f32,
    current_padding: f32,
    current_text_color: QString,
    current_selection_color: QString,
    current_selected_text_color: QString,
    /// 选区圆角半径（逻辑像素）；渲染时由 renderer 转成每帧轻量状态。
    current_selection_corner_radius: f32,
    /// 选区底色透明度（0..1）；渲染时由 renderer 转成每帧轻量状态。
    current_selection_alpha: f32,
    current_cursor_color: QString,
    current_smooth_cursor_enabled: bool,
    current_cursor_animation_duration_ms: u32,
    current_typing_animation_enabled: bool,
    current_typing_animation_duration_ms: u32,
    /// Issue #756: 协同动画显式模式开关内部状态。默认 true（与 Core 一致）。
    current_coordinated_animation_enabled: bool,
    current_scroll_y: f32,
    current_viewport_height: f32,
    current_is_scrolling: bool,
    current_is_loading: bool,
    current_is_applying_format: bool,
    last_summary: QString,
    last_event_count: u32,
    editor_layout: EditorLayout,
    /// Issue #951：当前文档收到的校对范围；几何由 GUI 线程根据 canonical layout 准备。
    annotation_spans: Vec<text_decorations::TextDecorationSpan>,
    annotation_revision: Option<u64>,
    annotation_session: u64,
    /// 正文/字体/宽度变化时为 true，GUI 线程预计算 snapshot 并置为 false。
    layout_dirty: bool,
    /// 动画裁剪开始/结束时为 true，仅重建 Scene Graph，不重新排版。
    scene_dirty: bool,
    /// Issue #901 第十四轮问题2: 真正全局排版属性变化（字号/字体/行距/缩进/padding/宽度）
    /// 时为 true，update_paint_node 消费后置为 false。
    ///
    /// 与 `layout_dirty` 区分：`layout_dirty` 在普通正文输入时也为 true，
    /// 但普通正文输入只影响个别段落，不应 force_full_update=true。
    /// `force_full_relayout_pending=true` 时 render_frame 传 force_full_relayout=true，
    /// C++ 侧无条件重建所有已有段落子节点。
    force_full_relayout_pending: bool,
    /// Issue #677 评论 5653944889: GUI 线程一次性准备好的不可变帧数据。
    /// 包含同一次排版得到的 `LayoutSnapshot` 和从该 snapshot 派生的选区/preedit 几何。
    /// 不变性：
    /// - 只在 GUI 线程上由 `prepare_editor_frame()` 构造并一次性替换。
    /// - render thread（`update_paint_node()`）只读，不调用任何排版方法。
    /// - `None` 表示需要 GUI 侧重新准备，render thread 跳过静态正文渲染。
    prepared_frame: Option<render_plan::PreparedEditorFrame>,
    /// 上次提交到当前 QSG root 的装饰几何/孔洞/段落位移签名。
    last_text_decoration_render_signature: Option<u64>,
    /// Render-thread publication and Qt afterFrameEnd acknowledgment channel.
    frame_submission_mailbox: Arc<frame_submission::FrameSubmissionMailbox>,
    /// Window signal connections are rebound on QQuickItem::windowChanged.
    frame_window_connections: Rc<RefCell<Vec<Box<dyn FnMut()>>>>,
    window_changed_connection: Option<qquickitem_impl::WindowChangeConnection>,
    cursor_ctrl: cursor_controller::CursorController,
    /// Issue #690 评论 5675007226 步骤 1: render thread 上次采样的帧时间。
    /// 供 `tick_cursor_animation()` 在 GUI 线程使用，确保光标和文字 progress
    /// 来自同一个 `frame_now`，不再各自 `Instant::now()`。
    last_frame_now: Option<std::time::Instant>,
    /// Issue #710 评论 5732160521 问题 2: 上一帧 `cursor_blink_suppressed` 状态，
    /// 用于检测 blink 抑制的边沿变化（false->true / true->false），
    /// 在边沿处重置 blink 状态，避免输入/光标动画时光标消失。
    /// - false->true（suppressed 开始）：立即 blink_visible = true（光标从可见状态开始）
    /// - true->false（suppressed 结束）：重置 blink_last_toggle = now / blink_visible = true，
    ///   不继承 suppressed 开始前碰巧为 false 的旧相位
    ///
    /// 之前只跟踪 has_active_insert（只认 Insert），CursorOnly Tween 的起止不触发边沿重置。
    /// 现在跟踪 current_cursor_blink_mode() == Suppressed，覆盖 CursorOnly Tween。
    prev_cursor_blink_suppressed: bool,
    /// document session generation，每次文档内容根本性变更（load/clear 等）时递增。
    /// 局部动画（`text_motion`）与帧回执都只接受同 session 的数据。
    document_session: u64,
    /// Issue #901 第九轮阻塞4: per-item 已加载段落索引范围。
    /// 替代原全局 `static LOADED_PARA_RANGE`。每次 rebuild 成功后由
    /// `FrameRenderOutcome::new_loaded_para_range` 更新。
    loaded_para_range: Option<(usize, usize)>,
    /// Issue #904 评论 1: 上一帧局部动画是否处于"静态挖孔活跃"状态。
    ///
    /// 漏掉状态翻转的那一帧会导致：动画结束帧 canonical 不恢复（残留孔洞），
    /// 或动画开始帧不挖孔（新字先整字显示）。用它驱动静态裁剪强制刷新。
    prev_local_text_holes_active: bool,
    /// Issue #904 复核 1: 上一帧局部动画是否处于"整体段落 y 位移活跃"状态。
    ///
    /// 段落位移活跃时静态层每帧都要刷新已有 transform 的插值；结束帧必须再刷新
    /// 一次把段落留在目标矩阵。翻转那一帧驱动静态层强制刷新。
    prev_paragraph_moves_active: bool,
    /// Issue #904 评论 3: 上一次**真正画出去**的局部图片（当前矩形、当前遮罩宽度、
    /// 源 id、session/revision）。
    ///
    /// 快速连续输入/删除时直接从这里重定向，而不是从静态起点重来。
    /// 无历史队列、无第二套引擎；跨 session 直接丢弃。
    last_drawn_local_frame: Option<text_motion::LocalDrawnFrame>,
    /// Issue #904 评论 4: 已为当前局部动画写过"首次真正提交"日志的 (session, revision)。
    ///
    /// 只在首次把局部覆盖层真正提交到 QSG 时记一条，不逐帧刷屏。
    last_commit_log_key: Option<(u64, u64)>,
    /// Issue #904 评论 4: 已为当前局部动画写过"源纹理缺失"日志的 (session, revision)。
    ///
    /// 资源没就绪不是正常成功路径：记一次具体缺失的 LineSnapshotId，
    /// 避免把"已建立 TextMotion 结构"误报成"已经有动画"。
    last_missing_log_key: Option<(u64, u64)>,
    /// Issue #1061 第 6 项：上一版动画快照的渲染参数指纹（0 = 尚未建立）。
    ///
    /// 与本次指纹一致、且目标行不与本次受影响范围相交时，才允许复用上一版
    /// 已栅格化的行图；否则回退到原栅格化路径。
    animation_image_style_key: u64,
}

impl Default for SujianEditorItem {
    fn default() -> Self {
        let pipeline = pipeline::LinuxEditorPipeline::new();
        // Issue #901: 旧 animation_coordinator.frame_submission_mailbox() 已删除。
        // 帧提交 mailbox 现在独立创建，不再从 animation_coordinator 获取。
        let frame_submission_mailbox =
            std::sync::Arc::new(frame_submission::FrameSubmissionMailbox::default());
        Self {
            base: Default::default(),
            plain_text: Default::default(),
            plain_text_length: Default::default(),
            content_empty: Default::default(),
            text_revision: Default::default(),
            content_height: Default::default(),
            cursor_position: Default::default(),
            has_selection: Default::default(),
            selection_start_byte: Default::default(),
            selection_end_byte: Default::default(),
            editor_enabled: Default::default(),
            font_pixel_size: Default::default(),
            font_family: Default::default(),
            line_spacing: Default::default(),
            text_indent: Default::default(),
            padding: Default::default(),
            text_color: Default::default(),
            selection_color: Default::default(),
            selected_text_color: Default::default(),
            selection_corner_radius: Default::default(),
            selection_alpha: Default::default(),
            cursor_color: Default::default(),
            smooth_cursor_enabled: Default::default(),
            cursor_animation_duration_ms: Default::default(),
            typing_animation_enabled: Default::default(),
            typing_animation_duration_ms: Default::default(),
            coordinated_animation_enabled: Default::default(),
            last_transaction_summary: Default::default(),
            last_animation_event_count: Default::default(),
            scroll_y: Default::default(),
            viewport_height: Default::default(),
            is_scrolling: Default::default(),
            is_loading: Default::default(),
            is_applying_format: Default::default(),
            cursor_rect_x: Default::default(),
            cursor_rect_y: Default::default(),
            cursor_rect_width: Default::default(),
            cursor_rect_height: Default::default(),
            cursor_visible: Default::default(),
            cursor_blink_visible: Default::default(),
            cursor_should_be_visible: Default::default(),
            cursor_blink_opacity: Default::default(),
            anchor_rect_x: Default::default(),
            anchor_rect_y: Default::default(),
            anchor_rect_width: Default::default(),
            anchor_rect_height: Default::default(),
            anchor_position: Default::default(),
            current_selection_text: Default::default(),

            plain_text_changed: Default::default(),
            text_changed: Default::default(),
            content_height_changed: Default::default(),
            cursor_position_changed: Default::default(),
            selection_changed: Default::default(),
            editor_enabled_changed: Default::default(),
            visual_settings_changed: Default::default(),
            transaction_created: Default::default(),
            cursor_rect_changed: Default::default(),
            explicit_clear_requested: Default::default(),
            context_menu_requested: Default::default(),
            hide_context_menu_requested: Default::default(),
            editor_change_applied: Default::default(),

            configure_handwriting_font: Default::default(),
            proof_ink_available: Default::default(),
            begin_proof_ink: Default::default(),
            set_proof_ink_progress: Default::default(),
            clear_proof_ink: Default::default(),
            get_plain_text: Default::default(),
            text_range_matches: Default::default(),
            get_save_snapshot: Default::default(),
            set_plain_text: Default::default(),
            load_document_text: Default::default(),
            reload_plain_text: Default::default(),
            clear_undo_stack: Default::default(),
            insert_text: Default::default(),
            delete_backward: Default::default(),
            delete_forward: Default::default(),
            delete_selection: Default::default(),
            select_all: Default::default(),
            selected_text: Default::default(),
            replace_text_match: Default::default(),
            set_text_decorations_json: Default::default(),
            reveal_text_match: Default::default(),
            chapter_matches: Default::default(),
            replace_all_text_matches: Default::default(),
            undo: Default::default(),
            redo: Default::default(),
            handle_key: Default::default(),
            pointer_press: Default::default(),
            pointer_move: Default::default(),
            pointer_release: Default::default(),
            pointer_cancel: Default::default(),
            record_pointer_activity: Default::default(),
            click_at: Default::default(),
            prepare_context_menu_at: Default::default(),
            drag_select_at: Default::default(),
            clipboard_copy: Default::default(),
            clipboard_paste: Default::default(),
            insert_preedit: Default::default(),
            commit_preedit: Default::default(),
            cancel_preedit: Default::default(),
            flush_content_height: Default::default(),
            tick_cursor_animation: Default::default(),
            long_press_at: Default::default(),
            activate_pointer_long_press: Default::default(),
            select_word_at: Default::default(),
            request_text_input_focus: Default::default(),
            snap_next_cursor_update: Default::default(),
            set_cursor_position_chars: Default::default(),
            verify_animation_signal_meta_object: Default::default(),

            pipeline,
            current_content_height: 0.0,
            content_height_dirty: Cell::new(false),
            current_editor_enabled: true,
            pointer_drag_selecting: false,
            // Issue #810 评论 问题2: 初始无选择手势。
            selection_gesture_active: false,
            // Issue #819 评论 5956495850 第 6 节：状态机初始 Idle。
            pointer_gesture: pointer_gesture::PointerGestureState::default(),
            pointer_diagnostics: pointer_diagnostics::PointerDiagnostics::default(),
            // 首帧兜底字号必须与 Core `writer_core::settings` 的默认
            // `editor_font_size = 16.0` 一致：QML 在设置加载后才会把真实字号绑定进来，
            // 若这里沿用旧默认，设置页显示 16 时首帧会先按 22 排版，出现闪动和错位。
            current_font_pixel_size: 16.0,
            current_font_family: QString::from("Noto Sans CJK SC"),
            handwriting: Default::default(),
            handwriting_source: Default::default(),
            handwriting_clip: Default::default(),
            current_line_spacing: 1.5,
            current_text_indent: 0.0,
            current_padding: 16.0,
            current_text_color: editor_color_fallback::TEXT_COLOR.into(),
            current_selection_color: editor_color_fallback::SELECTION_COLOR.into(),
            current_selected_text_color: editor_color_fallback::SELECTED_TEXT_COLOR.into(),
            // 与 SelectionStyle.cornerRadius 默认值（Kirigami.Units.cornerRadius=5）一致；QML 绑定到达后覆盖。
            current_selection_corner_radius: 5.0,
            // 与 SelectionStyle.fillAlpha 默认值（0x33 / 255）一致。
            current_selection_alpha: 0x33 as f32 / 255.0,
            current_cursor_color: editor_color_fallback::CURSOR_COLOR.into(),
            current_smooth_cursor_enabled: true,
            // 与 Core `default_editor_smooth_cursor_duration_ms() = 80` 一致；
            // QML 设置绑定到达前按同一值播放，避免首帧先用旧节奏再被设置页覆盖。
            current_cursor_animation_duration_ms: 80,
            current_typing_animation_enabled: true,
            // 与 Core `default_editor_typing_animation_duration_ms() = 100` 一致；
            // 运行期由 QML 从设置绑定覆盖，首帧不再使用与设置页不同的时长。
            current_typing_animation_duration_ms: 100,
            // Issue #756: 协同动画默认 true（与 Core default_editor_coordinated_text_cursor_animation_enabled 一致）。
            current_coordinated_animation_enabled: true,
            current_scroll_y: 0.0,
            current_viewport_height: 0.0,
            current_is_scrolling: false,
            current_is_loading: false,
            current_is_applying_format: false,
            last_summary: Default::default(),
            last_event_count: 0,
            editor_layout: EditorLayout::default(),
            annotation_spans: Vec::new(),
            annotation_revision: None,
            annotation_session: 0,
            layout_dirty: true,
            scene_dirty: true,
            force_full_relayout_pending: true,
            prepared_frame: None,
            last_text_decoration_render_signature: None,
            frame_submission_mailbox,
            frame_window_connections: Rc::default(),
            window_changed_connection: None,
            cursor_ctrl: cursor_controller::CursorController::new(),
            last_frame_now: None,
            prev_cursor_blink_suppressed: false,
            document_session: 1,
            loaded_para_range: None,
            prev_local_text_holes_active: false,
            prev_paragraph_moves_active: false,
            last_drawn_local_frame: None,
            last_commit_log_key: None,
            last_missing_log_key: None,
            // Issue #1061 第 6 项：尚未建立动画快照，渲染参数指纹为 0。
            animation_image_style_key: 0,
        }
    }
}

impl Drop for SujianEditorItem {
    fn drop(&mut self) {
        // Issue #901 第十三轮问题5: 不在 Drop 中设置延迟清理标记。
        // 旧机制（pending_clear_incremental_map）依赖"下一次 update_paint_node"
        // 消费标记，但 Drop 后 item 不再有下一帧，标记永远不会被消费，
        // g_incremental_para_map 中残留悬空 item_ptr 条目。
        //
        // 新机制：通过 Qt 合法的 render-thread cleanup 清理：
        // - release_resources()（由 Qt 在 GUI 线程调用）通过 scheduleRenderJob
        //   在渲染线程清理 g_incremental_para_map[item_ptr]
        // - sceneGraphInvalidated 信号（在渲染线程触发）直接清理
        // Drop 本身不做 map 清理，由 Qt 生命周期回调负责。
        drop(self.window_changed_connection.take());
        let mut connections = self.frame_window_connections.borrow_mut();
        for disconnect in connections.iter_mut() {
            disconnect();
        }
        connections.clear();
    }
}

impl SujianEditorItem {
    /// GUI 线程上准备不可变静态正文快照，然后请求 Scene Graph 更新。
    ///
    /// Issue #658: 在 GUI/input/layout 阶段先准备好 snapshot，
    /// 再请求 QSG 更新，确保 update_paint_node()（render thread）只消费缓存。
    ///
    /// Issue #677 评论 5653944889: 改为一次性准备 `PreparedEditorFrame`，
    /// 包含同一次排版得到的 `LayoutSnapshot` 和从该 snapshot 派生的选区/preedit 几何。
    /// render thread 不再调用 `build_selection_preedit_plan()` /
    /// `layout_snapshot()`，避免进入排版生命周期。
    pub(crate) fn request_static_repaint(&mut self) {
        self.layout_dirty = true;
        self.scene_dirty = true;
        // Issue #658: 先清除旧 frame，确保后续 prepare 一定重新排版。
        // 不清 frame 时 prepare_editor_frame 会跳过重建，
        // 导致 emit_content_changed / visual_changed 后仍显示旧正文。
        self.prepared_frame = None;
        self.prepare_editor_frame();
        let item = self as &dyn QQuickItem;
        item.update();
    }

    /// GUI 线程上仅请求 Scene Graph 重建（动画裁剪变化等）。
    ///
    /// 不重新排版，只通知 update_paint_node() 重建 QSGNode。
    pub(crate) fn request_scene_rebuild(&mut self) {
        self.scene_dirty = true;
        let item = self as &dyn QQuickItem;
        item.update();
    }

    /// 在 GUI 线程上一次性准备不可变帧数据 `PreparedEditorFrame`。
    ///
    /// Issue #677 评论 5653944889: 这是 render thread 与排版生命周期的唯一边界。
    /// 调用时机：`request_static_repaint()`、`geometry_changed()` 等 GUI 线程路径。
    ///
    /// 流程：
    /// 1. 只排版一次：调用 `self.editor_layout.snapshot(...)` 得到 `LayoutSnapshot`。
    /// 2. 从同一个 snapshot 派生 selection/preedit 几何（不再次排版）。
    /// 3. 构造 `PreparedEditorFrame { layout_snapshot, selection_preedit }`。
    /// 4. 一次性替换 `self.prepared_frame = Some(frame)`。
    /// 5. 不调用 `update()`（由调用方决定）。
    ///
    /// 不变性：此方法只在 GUI 线程调用；render thread（`update_paint_node()`）
    /// 只读 `self.prepared_frame`，不再进入排版生命周期。
    fn prepare_editor_frame(&mut self) {
        if self.prepared_frame.is_some() {
            return;
        }
        let width = self.bounding_width();
        let params = self.layout_params(width);
        let snapshot = self
            .editor_layout
            .snapshot(
                self.pipeline.committed_text(),
                params,
                self.pipeline.text_revision(),
            )
            .clone();
        let selection_preedit = self.build_selection_preedit_plan_from_snapshot(&snapshot);
        let text_decorations = self.build_text_decoration_geometry(&snapshot, None);
        self.prepared_frame = Some(render_plan::PreparedEditorFrame {
            layout_snapshot: snapshot,
            selection_preedit,
            text_decorations: Arc::new(text_decorations),
        });
    }

    /// 用已准备好的快照重算当前视口的装饰范围；不重新排版正文。
    pub(crate) fn refresh_text_decoration_geometry(&mut self) {
        let Some(frame) = self.prepared_frame.as_ref() else {
            return;
        };
        let snapshot = &frame.layout_snapshot;
        let spans = self.current_text_decoration_spans(snapshot.text_revision);
        let item_ptr = self.get_cpp_object();
        let dpr = if item_ptr.is_null() {
            1.0
        } else {
            crate::editor::renderer::sujian_item_dpr(item_ptr)
        };
        if !text_decorations::geometry_needs_refresh(
            snapshot,
            spans,
            self.document_session,
            f64::from(self.current_scroll_y),
            f64::from(self.current_viewport_height.max(1.0)),
            dpr,
            frame.text_decorations.as_ref(),
        ) {
            return;
        }
        let geometry =
            self.build_text_decoration_geometry(snapshot, Some(frame.text_decorations.as_ref()));
        if let Some(frame) = self.prepared_frame.as_mut() {
            frame.text_decorations = Arc::new(geometry);
        }
    }

    fn build_text_decoration_geometry(
        &self,
        snapshot: &LayoutSnapshot,
        previous: Option<&text_decorations::TextDecorationGeometry>,
    ) -> text_decorations::TextDecorationGeometry {
        let spans = self.current_text_decoration_spans(snapshot.text_revision);
        let item_ptr = self.get_cpp_object();
        let dpr = if item_ptr.is_null() {
            1.0
        } else {
            crate::editor::renderer::sujian_item_dpr(item_ptr)
        };
        text_decorations::build_geometry(
            snapshot,
            self.editor_layout.last_canonical_snapshot(),
            spans,
            self.document_session,
            f64::from(self.current_scroll_y),
            f64::from(self.current_viewport_height.max(1.0)),
            dpr,
            previous,
        )
    }

    fn current_text_decoration_spans(
        &self,
        text_revision: u64,
    ) -> &[text_decorations::TextDecorationSpan] {
        if self.annotation_session == self.document_session
            && self.annotation_revision == Some(text_revision)
        {
            &self.annotation_spans
        } else {
            &[]
        }
    }

    /// Issue #951：QML 只传 byte 范围与 severity；native 绑定当前 document session，
    /// 校验 UTF-8 边界和正文 revision，再在已有布局快照上更新独立装饰几何。
    pub(crate) fn set_text_decorations_json(&mut self, decorations_json: QString) {
        let current_revision = self.pipeline.text_revision();
        let Some(spans) = text_decorations::parse_spans(
            &decorations_json.to_string(),
            self.pipeline.committed_text(),
            current_revision,
        ) else {
            return;
        };
        self.annotation_spans = spans;
        self.annotation_revision = Some(current_revision);
        self.annotation_session = self.document_session;
        self.refresh_text_decoration_geometry();
        self.request_frame_update();
    }

    pub(crate) fn request_frame_update(&mut self) {
        let item = self as &dyn QQuickItem;
        item.update();
    }

    pub(crate) fn bump_visual_revision(&mut self) {
        self.pipeline.bump_visual_revision();
    }

    pub(crate) fn clear_active_text_animations(&mut self) {
        // Issue #904：丢掉唯一的局部动画，静态层立即从 canonical 完整显示。
        *self.pipeline.text_motion_mut() = None;
        // Issue #904 评论 3: 连"上次画出的局部图片"一起清掉，避免下次编辑
        // 从一段已经不存在的动画继续重定向。
        self.last_drawn_local_frame = None;
        self.prev_local_text_holes_active = false;
        self.prev_paragraph_moves_active = false;
        self.last_commit_log_key = None;
        self.last_missing_log_key = None;
        self.request_scene_rebuild();
    }

    /// Issue #715: 章节 Load 的完整视觉状态边界。
    ///
    /// 与 `clear_active_text_animations()` 分开——后者只在动画队列非空时才执行
    /// （`suppress_all()` 返回 true），章节替换时队列已空则整个跳过，仍会遗留
    /// 上一章的 visual snapshot/cache/layout generation。
    ///
    /// 此方法无条件执行，确保切章后下一次真实输入从新章节的 layout/snapshot 起算：
    /// - reset_document_visual_session()：清 source frame/map/timing 并切换会话
    /// - 保留旧 Scene Graph owner 与动画纹理，等新静态层成功提交后再释放
    /// - 清 current/previous layout snapshot：丢弃旧章排版快照
    /// - 清 pending_promoted_layout：丢弃未消费的 promoted layout
    /// - 清 prepared_frame：丢弃旧帧数据
    /// - invalidate editor_layout：清旧排版 generation
    /// - request_scene_rebuild()：触发 Scene Graph 重建
    pub(crate) fn reset_document_visual_state(&mut self) {
        self.handwriting.clear();
        // Issue #901 第十三轮问题5: 切章/清文档时通过 Qt 合法的 render-thread cleanup
        // 清理增量映射，不再使用 pending_clear_incremental_map 延迟标记机制。
        // schedule_clear_incremental_para_map 通过 QQuickWindow::scheduleRenderJob
        // 在渲染线程安全清理 g_incremental_para_map[item_ptr]。
        // 旧章的 QSG 节点由 Qt 场景图管理，清理 map 条目不 delete 节点。
        // 同时把 loaded_para_range 置空，下一帧按新章从头加载段落范围。
        let item_cpp_ptr = self.get_cpp_object();
        if !item_cpp_ptr.is_null() {
            qt_text_node::schedule_clear_incremental_para_map(item_cpp_ptr);
        }
        self.loaded_para_range = None;
        // Issue #901 问题3：切章/清文档时递增 document_session，
        // 使唯一的局部动画与帧回执只接受新 session 的数据，忽略旧 session 的迟到帧。
        self.document_session = self.document_session.wrapping_add(1);
        self.annotation_spans.clear();
        self.annotation_revision = None;
        self.annotation_session = self.document_session;
        // Issue #904：丢弃旧章唯一的局部动画与纹理租约。
        *self.pipeline.text_motion_mut() = None;
        self.last_drawn_local_frame = None;
        self.prev_local_text_holes_active = false;
        self.prev_paragraph_moves_active = false;
        self.last_commit_log_key = None;
        self.last_missing_log_key = None;
        // Issue #901 问题3/问题6：清 frame_submission_mailbox，
        // 丢弃旧章未确认的帧，避免旧帧的 snapshot_ids 阻止纹理回收。
        self.frame_submission_mailbox.discard_all_frames();
        // Issue #901: 旧 animation_coordinator.reset_document_visual_session() 已删除。
        self.pipeline.set_current_layout_snapshot(None);
        let _ = self.pipeline.take_pending_promoted_layout();
        self.prepared_frame = None;
        self.editor_layout.invalidate();
        self.request_scene_rebuild();
    }

    pub(crate) fn ime_query_text_before_cursor(&self, max_chars: usize) -> String {
        let text = self.pipeline.committed_text();
        let cursor_char = byte_to_char_index(text, self.pipeline.cursor());
        let before_char_len = cursor_char.min(max_chars);
        text.chars()
            .skip(cursor_char - before_char_len)
            .take(before_char_len)
            .collect()
    }

    pub(crate) fn ime_query_text_after_cursor(&self, max_chars: usize) -> String {
        let text = self.pipeline.committed_text();
        let cursor_char = byte_to_char_index(text, self.pipeline.cursor());
        let total_chars = text.chars().count();
        let after_char_len = total_chars.saturating_sub(cursor_char).min(max_chars);
        text.chars()
            .skip(cursor_char)
            .take(after_char_len)
            .collect()
    }

    pub(crate) fn ime_query_selected_text(&self) -> String {
        self.pipeline.selected_text()
    }

    /// Issue #677 评论 5653944889: 从已有的 `LayoutSnapshot` 派生选区/preedit 几何。
    ///
    /// **关键约束**：此方法不再调用 `self.layout_snapshot(width)`，避免进入排版生命周期
    /// （`EditorLayout::snapshot()` / `begin_layout_generation()` /
    /// `clear_layout_generation()`）。snapshot 由调用方（`prepare_editor_frame()`）
    /// 在 GUI 线程上一次性准备好后传入。
    ///
    /// 只读方法 `self.editor_layout.cursor_x_for_line()` 和
    /// `self.editor_layout.text_width()` 不进入排版生命周期，可以保留。
    ///
    /// Issue #677 评论 5654686856: prepare 阶段不再做视口裁剪。selection/preedit 几何
    /// 只按 `anchor/head` 与 `snapshot.lines` 的 byte range 相交关系生成，所有 `y`
    /// 保持 `line.y` 文档坐标，完整文档坐标 selection geometry 都写入 frame。视口裁剪
    /// 下沉到 renderer 每帧轻量状态（`render_selection_preedit_layer`），这样滚动后
    /// 新进入视口的选区行依然存在于 `selection_ranges` 中，renderer 能正确画出。
    pub(crate) fn build_selection_preedit_plan_from_snapshot(
        &self,
        snapshot: &LayoutSnapshot,
    ) -> render_plan::SelectionPreeditPlan {
        use render_plan::{PreeditRange, SelectionRange};

        let mut plan = render_plan::SelectionPreeditPlan::default();

        // Issue #901: 用 paragraph_offset_index 定位选区/预编辑段落范围，
        // 只物化相关段落的视觉行，不遍历全章 resolved_lines。
        // paragraph_offset_index 为空时退化为全章物化。
        let resolved_lines: Vec<VisualLine> = if !snapshot.paragraph_offset_index.is_empty() {
            let mut start_slot = usize::MAX;
            let mut end_slot = 0usize;

            if self.pipeline.has_selection() {
                let anchor = self.pipeline.selection_anchor().min(self.pipeline.cursor());
                let head = self.pipeline.selection_anchor().max(self.pipeline.cursor());
                let anchor_para = snapshot.paragraph_offset_index.byte_to_paragraph(anchor);
                let head_para = snapshot.paragraph_offset_index.byte_to_paragraph(head);
                start_slot = start_slot.min(anchor_para);
                end_slot = end_slot.max(head_para + 1);
            }

            if !self.pipeline.composition().preedit_text.is_empty() {
                let cursor_byte = self.pipeline.cursor();
                let cursor_para = snapshot
                    .paragraph_offset_index
                    .byte_to_paragraph(cursor_byte);
                // 物化前一段以处理段边界光标
                start_slot = start_slot.min(cursor_para.saturating_sub(1));
                end_slot = end_slot.max(cursor_para + 1);
            }

            if start_slot <= end_slot {
                // Issue #901 第二十轮阻塞1: 用 paragraph_id_to_line_range 索引查行范围，
                // 替换 raw partition_point(logical_slot)。
                // 插段后复用后缀行的 raw logical_slot 没有更新，二分查找找错；
                // paragraph_id_to_line_range 按 lines 实际行顺序构建，
                // 索引为空时退化为 partition_point(logical_slot)。
                let (start_idx, end_idx) = snapshot.paragraph_line_range(start_slot, end_slot);
                snapshot.resolve_line_range(start_idx, end_idx)
            } else {
                Vec::new()
            }
        } else {
            snapshot.resolved_lines().into_owned()
        };

        if self.pipeline.has_selection() {
            plan.has_selection = true;

            let anchor = self.pipeline.selection_anchor().min(self.pipeline.cursor());
            let head = self.pipeline.selection_anchor().max(self.pipeline.cursor());

            for line in &resolved_lines {
                if line.para_text.is_empty() {
                    continue;
                }
                if line.byte_end <= anchor || line.byte_start >= head {
                    continue;
                }

                let seg_start = anchor.max(line.byte_start);
                let seg_end = head.min(line.byte_end);
                if seg_start >= seg_end {
                    continue;
                }

                let start_x = self.editor_layout.cursor_x_for_line(
                    snapshot,
                    line,
                    seg_start,
                    crate::editor::layout::CaretAffinity::Downstream,
                );
                let end_x = self.editor_layout.cursor_x_for_line(
                    snapshot,
                    line,
                    seg_end,
                    crate::editor::layout::CaretAffinity::Downstream,
                );
                let left_x = start_x.min(end_x);
                let sel_w = (end_x - start_x).abs();

                plan.selection_ranges.push(SelectionRange {
                    x: left_x,
                    y: line.y,
                    w: sel_w,
                    h: line.height,
                });
            }
        }

        if !self.pipeline.composition().preedit_text.is_empty() {
            plan.has_preedit = true;
            if let Some(ref _preedit_rect) = self.pipeline.composition().preedit_cursor_rect {
                let font_size = f64::from(self.current_font_pixel_size);
                let font_family = &self.current_font_family.to_string();
                let cursor_byte = self.pipeline.cursor();

                if let Some(line) = resolved_lines
                    .iter()
                    .find(|l| l.byte_end >= cursor_byte && l.byte_start <= cursor_byte)
                {
                    let start_x = self.editor_layout.cursor_x_for_line(
                        snapshot,
                        line,
                        cursor_byte,
                        crate::editor::layout::CaretAffinity::Downstream,
                    );
                    let preedit_w = self.editor_layout.text_width(
                        &self.pipeline.composition().preedit_text,
                        font_size,
                        font_family,
                    );

                    // Issue #677 评论 5654174714: PreeditRange.y 保存文档坐标 line.y，
                    // scroll_y 换算和带透明度颜色都由 renderer 在绘制时计算。
                    plan.preedit_ranges.push(PreeditRange {
                        x: start_x,
                        y: line.y,
                        w: preedit_w,
                        h: line.height,
                        underline: true,
                    });
                }
            }
        }

        plan
    }
}
