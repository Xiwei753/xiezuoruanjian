use super::*;

impl SujianEditorItem {
    pub(crate) fn bounding_width(&self) -> f64 {
        let obj = self.get_cpp_object();
        if obj.is_null() {
            return 800.0;
        }
        let item = self as &dyn QQuickItem;
        item.bounding_rect().width.max(1.0)
    }

    // Issue #833 复核：和 bounding_width 对称，供"empty frame"结构化诊断
    // 区分"Item 本身高度错"还是"viewport property 没同步"。
    pub(crate) fn bounding_height(&self) -> f64 {
        let obj = self.get_cpp_object();
        if obj.is_null() {
            return 0.0;
        }
        let item = self as &dyn QQuickItem;
        item.bounding_rect().height
    }

    pub(crate) fn plain_text(&self) -> QString {
        self.pipeline.committed_text().to_string().into()
    }

    /// Issue #978: 轻量正文长度，供 QML 每键判断是否仍为空/有内容，
    /// 避免为了这一个布尔事实调用 `get_plain_text()` 复制整章正文。
    /// UTF-8 byte 长度，只用于空/非空判断。
    pub(crate) fn plain_text_length(&self) -> u32 {
        u32::try_from(self.pipeline.committed_text().len()).unwrap_or(u32::MAX)
    }

    /// Issue #978: 轻量正文是否为空，O(1)。
    pub(crate) fn content_empty(&self) -> bool {
        self.pipeline.committed_text().is_empty()
    }

    /// Issue #943: expose the Core EditorKernel revision for stale-result checks.
    pub(crate) fn text_revision(&self) -> u64 {
        self.pipeline.text_revision()
    }

    /// 纠错显示重映射：按 UTF-8 字节范围校验原文片段是否仍与已显示建议一致。
    /// 越界或端点不在字符边界时返回 false（调用方丢弃该条显示提示）。
    pub(crate) fn text_range_matches(
        &self,
        start_byte: u32,
        end_byte: u32,
        expected: QString,
    ) -> bool {
        let text = self.pipeline.committed_text();
        let (Ok(start), Ok(end)) = (usize::try_from(start_byte), usize::try_from(end_byte)) else {
            return false;
        };
        if start > end || end > text.len() {
            return false;
        }
        if !text.is_char_boundary(start) || !text.is_char_boundary(end) {
            return false;
        }
        text[start..end] == expected.to_string()
    }

    /// Issue #1052：保存路径唯一允许的正文读取入口。
    ///
    /// 一次调用从 pipeline 取得同一 Core 已提交版本的 `content`、
    /// `textRevision`、`authoritativeRevision` 与 `contentSha256`，并返回
    /// camelCase JSON。保存路径不得再分别调用 `get_plain_text()` 与
    /// `text_revision` 自行拼快照；pipeline 在返回前已按 Core 权威摘要校验
    /// mirror 正文，不一致时整体从 kernel 重建。
    pub(crate) fn get_save_snapshot(&mut self) -> QString {
        let snapshot = self.pipeline.save_snapshot();
        // 字数与快照同源同次计算：QML 统计防抖只需读这个数字，不必再把整章正文
        // 传回 Rust 调 calculate_word_count（省一次全文拷贝 + 全文扫描 FFI）。
        let word_count = writer_core::chapter::calculate_word_count(&snapshot.content);
        serde_json::json!({
            "content": snapshot.content,
            "textRevision": snapshot.text_revision,
            "authoritativeRevision": snapshot.authoritative_revision,
            "contentSha256": snapshot.content_sha256,
            "wordCount": word_count,
        })
        .to_string()
        .into()
    }

    pub(crate) fn set_plain_text(&mut self, text: QString) {
        self.set_plain_text_from_qml(text);
    }

    /// Issue #1063 复审：打开/重载正文不得静默归一化原文，comparison/load 全部
    /// 基于 QML 传入的原文逐字节保真；只有真实插入/导入命令边界才归一化。
    pub(crate) fn set_plain_text_from_qml(&mut self, text: QString) {
        let raw = text.to_string();
        if self.pipeline.committed_text() == raw {
            return;
        }
        // Issue #919 复核（comment 6229842948）：统一为 Load 路线（与
        // `load_document_text` 一致），不再先制造 `synthetic_edit_result(new_revision=1)`
        // 再 `record_transaction`。旧路径把 `text_revision` 提前到 1，而 Core mirror
        // revision 仍是 0，下一笔真实输入的 Core `new_revision` 恰好也是 1，导致
        // `text_revision` 表面 1→1 而非真实 Core 0→1。随后
        // `clear_active_text_animations` / `reset_document_visual_state` 又把
        // `record_transaction` 预备的旧局部动画/布局删掉，等于白走一趟事务。
        // 这里直接 `load_text` + `set_text_revision(mirror.revision)` 让
        // `text_revision` 与真实 Core revision 一致，后续真实编辑严格递增。
        self.reset_document_visual_state();
        self.pipeline.load_text(raw, 0);
        self.pipeline
            .set_text_revision(self.pipeline.mirror().revision());
        self.pipeline.composition_mut().clear();
        self.cursor_ctrl.animation = None;
        self.cursor_ctrl.force_snap_next = true;
        self.cursor_ctrl.last_move_source = cursor_controller::CursorMoveSource::LayoutChange;
        // 文档身份已重置：上一章的 IME 事件指纹不能参与本章去重。
        crate::editor::input::platform_ime::reset_ime_event_tracker_for_item(self);
        self.emit_content_changed();
    }

    /// Start a new document session regardless of whether its canonical text is
    /// equal to the currently displayed chapter. Chapter identity is tracked by
    /// QML project/volume/chapter ids; text equality is not document identity.
    pub(crate) fn load_document_text(&mut self, text: QString) {
        // Reset before loading so no frame or pending transition from the previous
        // document can become the source for this chapter's canonical layout.
        self.reset_document_visual_state();
        let _ = self.pipeline.load_text(text.to_string(), 0);
        // Issue #901 第六轮阻塞1: load_document_text 不走 record_transaction，
        // 必须在此显式把 pipeline.text_revision 绑定到新文档的 Core revision
        //（load_text 已把 mirror.revision 同步到 kernel.revision）。
        // emit_content_changed 不再 bump_text_revision，若不在此绑定，排版版本
        // 会停在上一章的 revision，EditorLayout::snapshot 的 cache 有效性检查、
        // canonical_needs_rebuild 判断都会用过期 revision。
        self.pipeline
            .set_text_revision(self.pipeline.mirror().revision());
        self.pipeline.composition_mut().clear();
        // `load_text(..., 0)` collapses the Core selection at the new document's start.
        self.cursor_ctrl.animation = None;
        self.cursor_ctrl.force_snap_next = true;
        self.cursor_ctrl.last_move_source = cursor_controller::CursorMoveSource::LayoutChange;
        // 切章后丢弃上一章的 IME 事件指纹。
        crate::editor::input::platform_ime::reset_ime_event_tracker_for_item(self);
        self.emit_content_changed();
    }

    pub(crate) fn reload_plain_text(&mut self, text: QString) {
        let raw = text.to_string();
        if self.pipeline.committed_text() == raw {
            return;
        }
        let old_cursor = self.pipeline.cursor();
        let old_anchor = self.pipeline.selection_anchor();
        // Issue #919 复核（comment 6229842948）：统一为 Load 路线（与
        // `set_plain_text_from_qml` / `load_document_text` 一致），不再走
        // `synthetic_edit_result` + `record_transaction`，避免 `text_revision` 与
        // Core revision 脱节。
        //
        // Issue #919 复核（comment 6230082812）：选区恢复条件修正。`load_text` 内部
        // 已把新 kernel 的 cursor/anchor 钳到 `clamp_to_char_boundary(new_text,
        // old_cursor)`，因此旧的"mirror cursor != clamp(...)"条件恒不成立，非空选区
        // （如 anchor=1/head=4）会被新 kernel 的折叠选区覆盖成 anchor=head。改为按
        // 钳位后的 anchor/cursor 是否不同决定是否恢复选区；折叠光标由 `load_text`
        // 本身保留，无需额外 SetSelection。版本绑定放在恢复选区之后，保持与 Core
        // mirror 的最终版本一致。
        self.reset_document_visual_state();
        self.pipeline.load_text(raw, old_cursor);
        let text = self.pipeline.mirror().text();
        let new_anchor = clamp_to_char_boundary(text, old_anchor);
        let new_cursor = clamp_to_char_boundary(text, old_cursor);
        if new_anchor != new_cursor {
            let _ = self.pipeline.set_selection(new_anchor, new_cursor);
        }
        self.pipeline
            .set_text_revision(self.pipeline.mirror().revision());
        self.pipeline.composition_mut().clear();
        self.cursor_ctrl.animation = None;
        self.cursor_ctrl.force_snap_next = true;
        self.cursor_ctrl.last_move_source = cursor_controller::CursorMoveSource::LayoutChange;
        // 外部内容重载同样开始新的文档会话。
        crate::editor::input::platform_ime::reset_ime_event_tracker_for_item(self);
        self.emit_content_changed();
    }

    pub(crate) fn get_plain_text(&self) -> QString {
        self.pipeline.committed_text().to_string().into()
    }

    pub(crate) fn content_height(&self) -> f32 {
        self.current_content_height
    }

    pub(crate) fn cursor_position(&self) -> u32 {
        byte_to_char_index(self.pipeline.committed_text(), self.pipeline.cursor()) as u32
    }

    /// Issue #668: 光标的 UTF-16 code unit 绝对位置（Qt QChar 位置）。
    ///
    /// Qt IME 协议（ImCursorPosition/ImAnchorPosition/ImAbsolutePosition）期望
    /// UTF-16 code unit，不是 Rust Unicode scalar 数。普通中文两者一致，
    /// 但 emoji/非 BMP 字符（UTF-16 代理对）会差 1。
    ///
    /// 此方法不改现有 `cursor_position()` 的语义（仍返回 Rust char count，
    /// 供 QML `cursor_position` property 使用），只给 IME query 路径单独调用。
    pub(crate) fn cursor_position_utf16(&self) -> u32 {
        crate::editor::paragraph_index_map::utf8_byte_to_utf16_code_unit(
            self.pipeline.committed_text(),
            self.pipeline.cursor(),
        ) as u32
    }

    /// Issue #1047：按 Unicode 字符索引设置折叠光标，用于恢复章节阅读位置。
    ///
    /// QML 的 `cursor_position` 是 char count；这里必须转成 Rust 正文的
    /// UTF-8 byte offset，不能把 Qt IME 的 UTF-16 偏移直接当 byte offset。
    /// 超界索引钳到文本末尾，并通过 `set_selection(pos, pos)` 走现有编辑
    /// kernel 的选区路径，保证 Core 光标与正文 revision 语义不变。
    ///
    /// 返回 false 仅当索引无法安全落到 char boundary（正常不会发生：转换
    /// 函数只会返回合法边界）。
    pub(crate) fn set_cursor_position_chars(&mut self, index: u32) -> bool {
        let text = self.pipeline.committed_text();
        let target = char_to_byte_index(text, index as usize);
        if !text.is_char_boundary(target) {
            return false;
        }
        if self.pipeline.cursor() == target && !self.pipeline.has_selection() {
            return true;
        }
        // 恢复位置是程序性跳转，不应从上一章位置做 Tween。
        self.cursor_ctrl.animation = None;
        self.cursor_ctrl.force_snap_next = true;
        self.cursor_ctrl.last_move_source = cursor_controller::CursorMoveSource::LayoutChange;
        self.cursor_ctrl.affinity = CaretAffinity::Downstream;
        let _ = self.pipeline.set_selection(target, target);
        self.bump_visual_revision();
        self.cursor_position_changed();
        self.selection_changed();
        let _ = self.update_cursor_visual_position();
        self.request_static_repaint();
        true
    }

    pub(crate) fn has_selection(&self) -> bool {
        self.pipeline.has_selection()
    }

    pub(crate) fn selection_start_byte(&self) -> u32 {
        self.pipeline.selection_range().0 as u32
    }

    pub(crate) fn selection_end_byte(&self) -> u32 {
        self.pipeline.selection_range().1 as u32
    }

    pub(crate) fn editor_enabled(&self) -> bool {
        self.current_editor_enabled
    }

    pub(crate) fn set_editor_enabled(&mut self, value: bool) {
        if self.current_editor_enabled == value {
            return;
        }
        self.current_editor_enabled = value;
        self.editor_enabled_changed();
        self.update_cursor_visual_position();
        self.request_static_repaint();
    }

    pub(crate) fn font_pixel_size(&self) -> f32 {
        self.current_font_pixel_size
    }

    /// 设置正文编辑器字号。值为用户设置（settingsBackend.setting_font_size），
    /// 逻辑像素语义（device-independent），不在此处乘 dpr——渲染时由底层
    /// QImage.setDevicePixelRatio / painter.scale 处理 DPR（Issue #692 评论 5）。
    pub(crate) fn set_font_pixel_size(&mut self, value: f32) {
        if (self.current_font_pixel_size - value).abs() <= 0.1 {
            return;
        }
        self.current_font_pixel_size = value.max(8.0);
        self.layout_property_changed();
    }

    pub(crate) fn font_family(&self) -> QString {
        self.current_font_family.clone()
    }

    pub(crate) fn set_font_family(&mut self, value: QString) {
        if self.current_font_family.to_string() == value.to_string() {
            return;
        }
        self.current_font_family = value;
        self.layout_property_changed();
    }

    pub(crate) fn line_spacing(&self) -> f32 {
        self.current_line_spacing
    }

    pub(crate) fn set_line_spacing(&mut self, value: f32) {
        if (self.current_line_spacing - value).abs() <= 0.01 {
            return;
        }
        self.current_line_spacing = value.max(1.0);
        self.layout_property_changed();
    }

    pub(crate) fn text_indent(&self) -> f32 {
        self.current_text_indent
    }

    pub(crate) fn set_text_indent(&mut self, value: f32) {
        if (self.current_text_indent - value).abs() <= 0.1 {
            return;
        }
        self.current_text_indent = value.max(0.0);
        self.layout_property_changed();
    }

    pub(crate) fn padding(&self) -> f32 {
        self.current_padding
    }

    pub(crate) fn set_padding(&mut self, value: f32) {
        if (self.current_padding - value).abs() <= 0.1 {
            return;
        }
        self.current_padding = value.max(0.0);
        self.layout_property_changed();
    }

    pub(crate) fn text_color(&self) -> QString {
        self.current_text_color.clone()
    }

    pub(crate) fn set_text_color(&mut self, value: QString) {
        let v = value.to_string();
        if self.current_text_color.to_string().eq_ignore_ascii_case(&v) {
            return;
        }
        editor_debug_log(&format!(
            "[editor] text_color changed old={} new={}",
            self.current_text_color, v
        ));
        self.current_text_color = value;
        self.color_only_changed();
    }

    pub(crate) fn selection_color(&self) -> QString {
        self.current_selection_color.clone()
    }

    pub(crate) fn set_selection_color(&mut self, value: QString) {
        let v = value.to_string();
        if self
            .current_selection_color
            .to_string()
            .eq_ignore_ascii_case(&v)
        {
            return;
        }
        editor_debug_log(&format!(
            "[editor] selection_color changed old={} new={}",
            self.current_selection_color, v
        ));
        self.current_selection_color = value;
        self.color_only_changed();
    }

    pub(crate) fn selection_corner_radius(&self) -> f32 {
        self.current_selection_corner_radius
    }

    pub(crate) fn set_selection_corner_radius(&mut self, value: f32) {
        let v = if value.is_finite() { value.max(0.0) } else { 0.0 };
        if (self.current_selection_corner_radius - v).abs() < f32::EPSILON {
            return;
        }
        editor_debug_log(&format!(
            "[editor] selection_corner_radius changed old={} new={}",
            self.current_selection_corner_radius, v
        ));
        self.current_selection_corner_radius = v;
        self.color_only_changed();
    }

    pub(crate) fn selection_alpha(&self) -> f32 {
        self.current_selection_alpha
    }

    pub(crate) fn set_selection_alpha(&mut self, value: f32) {
        if !value.is_finite() {
            return;
        }
        let v = value.clamp(0.0, 1.0);
        if (self.current_selection_alpha - v).abs() < f32::EPSILON {
            return;
        }
        editor_debug_log(&format!(
            "[editor] selection_alpha changed old={} new={}",
            self.current_selection_alpha, v
        ));
        self.current_selection_alpha = v;
        self.color_only_changed();
    }

    pub(crate) fn selected_text_color(&self) -> QString {
        self.current_selected_text_color.clone()
    }

    pub(crate) fn set_selected_text_color(&mut self, value: QString) {
        let v = value.to_string();
        if self
            .current_selected_text_color
            .to_string()
            .eq_ignore_ascii_case(&v)
        {
            return;
        }
        editor_debug_log(&format!(
            "[editor] selected_text_color changed old={} new={}",
            self.current_selected_text_color, v
        ));
        self.current_selected_text_color = value;
        self.color_only_changed();
    }

    pub(crate) fn cursor_color(&self) -> QString {
        self.current_cursor_color.clone()
    }

    pub(crate) fn set_cursor_color(&mut self, value: QString) {
        let v = value.to_string();
        if self
            .current_cursor_color
            .to_string()
            .eq_ignore_ascii_case(&v)
        {
            return;
        }
        editor_debug_log(&format!(
            "[editor] cursor_color changed old={} new={}",
            self.current_cursor_color, v
        ));
        self.current_cursor_color = value;
        self.color_only_changed();
    }

    pub(crate) fn smooth_cursor_enabled(&self) -> bool {
        self.current_smooth_cursor_enabled
    }

    /// Issue #904 复核三：当前设置解析出的动画运行策略。
    pub(crate) fn effective_animation(&self) -> super::animation::EffectiveAnimation {
        let mut mode = super::animation::resolve(
            self.current_typing_animation_enabled,
            self.current_smooth_cursor_enabled,
            self.current_coordinated_animation_enabled,
        );
        if self.handwriting.enabled() {
            // The alternate appearance owns newly committed glyphs without
            // activating the previous text-transition owner at the same time.
            mode.text = false;
            mode.shared_timeline = false;
        }
        mode
    }

    pub(crate) fn set_smooth_cursor_enabled(&mut self, value: bool) {
        if self.current_smooth_cursor_enabled == value {
            return;
        }
        let was_enabled = self.effective_animation().cursor;
        self.current_smooth_cursor_enabled = value;
        let is_enabled = self.effective_animation().cursor;
        if was_enabled && !is_enabled {
            // Independent mode: turning off smooth cursor settles only the cursor
            // track; typing animation remains independently controlled.
            self.cursor_ctrl.animation = None;
            self.cursor_ctrl.force_snap_next = true;
            self.cursor_ctrl.last_move_source = cursor_controller::CursorMoveSource::LayoutChange;
            self.update_cursor_visual_position();
            self.request_static_repaint();
        }
        // Issue #904：把动画开关同步到唯一的 text_motion 计划，
        // 不留第二套硬编码状态。
        self.sync_animation_settings_to_text_motion();
        self.visual_settings_changed();
    }

    pub(crate) fn cursor_animation_duration_ms(&self) -> u32 {
        self.current_cursor_animation_duration_ms
    }

    pub(crate) fn set_cursor_animation_duration_ms(&mut self, value: u32) {
        let clamped = value.max(30).min(1000);
        if self.current_cursor_animation_duration_ms == clamped {
            return;
        }
        self.current_cursor_animation_duration_ms = clamped;
        self.pipeline.set_cursor_animation_duration_ms(clamped);
        self.visual_settings_changed();
    }

    pub(crate) fn typing_animation_enabled(&self) -> bool {
        self.current_typing_animation_enabled
    }

    pub(crate) fn set_typing_animation_enabled(&mut self, value: bool) {
        if self.current_typing_animation_enabled == value {
            return;
        }
        let was_enabled = self.effective_animation().text;
        self.current_typing_animation_enabled = value;
        let is_enabled = self.effective_animation().text;
        if was_enabled && !is_enabled {
            self.clear_active_text_animations();
            self.request_static_repaint();
        } else if !was_enabled && is_enabled {
            // Issue #978: 关闭期间不再每键保留动画快照；开启边界显式建立一次
            // 当前正文的动画源，保证第一笔开启后的编辑有正确旧布局。
            self.initialize_current_animation_source();
        }
        // Issue #904：把文字动画开关同步到唯一的 text_motion 计划。
        self.sync_animation_settings_to_text_motion();
        editor_animation_debug_log(&format!("typing_animation_enabled_changed: {}", value));
        self.visual_settings_changed();
    }

    pub(crate) fn typing_animation_duration_ms(&self) -> u32 {
        self.current_typing_animation_duration_ms
    }

    pub(crate) fn set_typing_animation_duration_ms(&mut self, value: u32) {
        let clamped = value.max(30).min(1000);
        if self.current_typing_animation_duration_ms == clamped {
            return;
        }
        self.current_typing_animation_duration_ms = clamped;
        self.pipeline.set_typing_animation_duration_ms(clamped);
        self.request_frame_update();
        editor_animation_debug_log(&format!(
            "typing_animation_duration_ms_changed: {}",
            clamped
        ));
        self.visual_settings_changed();
    }

    /// Issue #904：设置变更直接作用到唯一的局部动画计划。
    ///
    /// - 关闭正文吞吐动画：立即清空局部动画片段与孔洞，静态层完整显示。
    /// - 调整时长：只更新下一帧采样的基准时长，不新建第二条时间线。
    /// - 协调开关只影响协同跟踪，不覆盖两个个人开关
    ///   （见 `animation::resolve`）。
    pub(crate) fn sync_animation_settings_to_text_motion(&mut self) {
        let text_enabled = self.effective_animation().text;
        if text_enabled {
            if let Some(motion) = self.pipeline.text_motion_mut() {
                motion.set_duration_ms(self.current_typing_animation_duration_ms);
            }
        } else {
            *self.pipeline.text_motion_mut() = None;
        }
    }

    // Issue #756: 协同动画显式模式开关 getter/setter。
    pub(crate) fn coordinated_animation_enabled(&self) -> bool {
        self.current_coordinated_animation_enabled
    }

    pub(crate) fn set_coordinated_animation_enabled(&mut self, value: bool) {
        if self.current_coordinated_animation_enabled == value {
            return;
        }
        let was_text_enabled = self.effective_animation().text;
        self.current_coordinated_animation_enabled = value;
        let is_text_enabled = self.effective_animation().text;
        // Issue #756: 协同模式切换时清活动动画，避免旧事务按旧模式继续播放。
        // Issue #819: 协同 InsertReveal/DeleteConceal 的空间边界直接来自同一笔 cursor track
        // 的当前帧。非协同时才是独立文字 timeline + 独立 smooth cursor。
        self.clear_active_text_animations();
        self.cursor_ctrl.animation = None;
        self.cursor_ctrl.force_snap_next = true;
        self.cursor_ctrl.last_move_source = cursor_controller::CursorMoveSource::LayoutChange;
        self.request_static_repaint();
        // Issue #904：协同模式只决定两个动画是否共享采样时间，不覆盖各自的开关。
        self.sync_animation_settings_to_text_motion();
        // Issue #978: 协调模式把 effective text 从关切到开时，在边界建立一次
        // 动画源；日常按键仍走轻量无文字动画路径。
        if !was_text_enabled && is_text_enabled {
            self.initialize_current_animation_source();
        }
        editor_animation_debug_log(&format!("coordinated_animation_enabled_changed: {}", value));
        self.visual_settings_changed();
    }

    pub(crate) fn scroll_y(&self) -> f32 {
        self.current_scroll_y
    }

    pub(crate) fn set_scroll_y(&mut self, value: f32) {
        if (self.current_scroll_y - value).abs() < 0.5 {
            return;
        }
        self.current_scroll_y = value;
        // Issue #701 评论 5705239656: scroll_y 本质只是 viewport transform，
        // 不应无条件清文字动画或强制光标 snap。程序化 auto-follow（ensureCursorVisible）
        // 通过 contentY → scroll_y 绑定回流到此处，若清动画会把刚建立的 VisualTransaction
        // 清掉。真实用户滚动动画抑制由 set_is_scrolling(true) 独立路径处理
        // （pause_all / 清 cursor animation / force_snap），不走这里。
        // 此处只更新 caret viewport 坐标并请求下一帧，文字/光标 transaction 按当前
        // 进度采样，整体换 viewport offset（rendering.rs / Scene Graph 用 QSGTransformNode
        // 矩阵做 translate(0, -scroll_y)）。
        self.update_cursor_visual_position();
        // Issue #951：可见行集合变化时才从现有 canonical snapshot 补入新行几何；
        // 同一组行内的小幅滚动只更新装饰层位移，不触发 QTextLayout 查询。
        self.refresh_text_decoration_geometry();
        // Issue #658: 滚动不重新排版 QSGTextNode，只请求帧更新（位移由 QSGTransformNode 矩阵处理）。
        // Issue #901 第八轮问题3: request_frame_update 触发下一帧 update_paint_node →
        // scene_graph_renderer::render_frame。render_frame 内部用
        // compute_viewport_para_range 计算新视口段落范围，与 per-item loaded_para_range
        // 缓存比较：视口跨出已加载段落集合时触发 rebuild（insert 新段落节点 +
        // remove 离开段落节点），未跨出时只平移 transform。此处的
        // request_frame_update 即为"把 scroll viewport range 变化传给真实更新路径"
        // 的通知机制——不需要额外标志字段，render_frame 每帧自主检测跨出。
        self.request_frame_update();
    }

    pub(crate) fn viewport_height(&self) -> f32 {
        self.current_viewport_height
    }

    pub(crate) fn set_viewport_height(&mut self, value: f32) {
        if (self.current_viewport_height - value).abs() < 0.5 {
            return;
        }
        self.current_viewport_height = value;
        // Issue #727 约束 8: 清 caret animation 时文字也同步 Snap。
        // viewport 变化可能改变 caret 位置和 in_viewport 判定，
        // CaretDriven 事务依赖的 caret geometry 已失效，必须同步结束到 canonical 状态。
        self.clear_active_text_animations();
        self.cursor_ctrl.animation = None;
        self.cursor_ctrl.force_snap_next = true;
        self.cursor_ctrl.last_move_source = cursor_controller::CursorMoveSource::LayoutChange;
        self.update_cursor_visual_position();
        self.request_static_repaint();
    }

    pub(crate) fn is_scrolling(&self) -> bool {
        self.current_is_scrolling
    }

    pub(crate) fn set_is_scrolling(&mut self, value: bool) {
        if self.current_is_scrolling == value {
            return;
        }
        self.current_is_scrolling = value;
        if value {
            // Issue #826 评论 34：pause 是**时间轴级**的——只记 pause 瞬间，
            // resume 时把暂停时长平移回三层 `started_at`，所以滚动期间 progress
            // 真正停住，恢复后仍从 pause 那一刻继续，而不是按墙钟直接跳终态。
            // Issue #904: 滚动期间直接清空唯一的局部动画状态，
            // 恢复时从 canonical 静态层重新开始。
            self.clear_active_text_animations();
            self.cursor_ctrl.animation = None;
            self.cursor_ctrl.force_snap_next = true;
            self.cursor_ctrl.last_move_source = cursor_controller::CursorMoveSource::Scroll;
            self.request_static_repaint();
            return;
        }
        if !value {
            // Issue #826 评论 34：resume 把暂停时长平移回各层 started_at，
            // 让时间轴从中断处继续（滚动期间没有编辑时才是这条路径）。
            // Issue #904: 恢复时从 canonical 静态层重新开始。
            self.cursor_ctrl.force_snap_next = true;
            self.cursor_ctrl.last_move_source = cursor_controller::CursorMoveSource::Scroll;
            self.update_cursor_visual_position();
            self.request_static_repaint();
            self.ensure_animation_source_after_suppression();
        }
    }

    pub(crate) fn is_loading(&self) -> bool {
        self.current_is_loading
    }

    pub(crate) fn set_is_loading(&mut self, value: bool) {
        if self.current_is_loading == value {
            return;
        }
        self.current_is_loading = value;
        if value {
            self.clear_active_text_animations();
            self.cursor_ctrl.animation = None;
            self.cursor_ctrl.force_snap_next = true;
            self.cursor_ctrl.last_move_source = cursor_controller::CursorMoveSource::LayoutChange;
            self.request_static_repaint();
            return;
        }
        self.cursor_ctrl.force_snap_next = true;
        self.cursor_ctrl.last_move_source = cursor_controller::CursorMoveSource::LayoutChange;
        self.update_cursor_visual_position();
        self.request_static_repaint();
        self.ensure_animation_source_after_suppression();
    }

    pub(crate) fn is_applying_format(&self) -> bool {
        self.current_is_applying_format
    }

    pub(crate) fn set_is_applying_format(&mut self, value: bool) {
        if self.current_is_applying_format == value {
            return;
        }
        self.current_is_applying_format = value;
        if value {
            self.clear_active_text_animations();
            self.cursor_ctrl.animation = None;
            self.cursor_ctrl.force_snap_next = true;
            self.cursor_ctrl.last_move_source = cursor_controller::CursorMoveSource::LayoutChange;
            self.request_static_repaint();
            return;
        }
        self.cursor_ctrl.force_snap_next = true;
        self.cursor_ctrl.last_move_source = cursor_controller::CursorMoveSource::LayoutChange;
        self.update_cursor_visual_position();
        self.request_static_repaint();
        self.ensure_animation_source_after_suppression();
    }

    pub(crate) fn last_transaction_summary(&self) -> QString {
        self.last_summary.clone()
    }

    pub(crate) fn last_animation_event_count(&self) -> u32 {
        self.last_event_count
    }

    pub(crate) fn verify_animation_signal_meta_object(&self) -> bool {
        let obj = self.get_cpp_object();
        if obj.is_null() {
            return false;
        }
        // SAFETY: pointer from Qt scene graph/QML engine; valid while owning QQuickItem/node alive; GUI thread only; null-checked or guaranteed non-null by caller.
        cpp!(unsafe [obj as "QObject*"] -> bool as "bool" {
            const QMetaObject* meta = obj->metaObject();
            return meta != nullptr;
        })
    }

    /// IME 光标矩形 X 坐标。
    ///
    /// Issue #668: IME 查询永远读目标输入位置 `target_x`，不读动画中间态
    /// `visual_x`。`visual_x / visual_y` 只给 Scene Graph 画平滑光标，不再
    /// 暴露给 IME。预编辑期间仍优先读 preedit 自己的光标矩形。
    pub(crate) fn cursor_rect_x(&self) -> f32 {
        if !self.pipeline.composition().preedit_text.is_empty() {
            if let Some(ref r) = self.pipeline.composition().preedit_cursor_rect {
                return r.x as f32;
            }
        }
        self.cursor_ctrl.target_x as f32
    }

    /// IME 光标矩形 Y 坐标。
    ///
    /// Issue #668: IME 查询永远读目标输入位置 `target_y`，不读动画中间态
    /// `visual_y`。预编辑期间仍优先读 preedit 自己的光标矩形。
    /// Issue #727 评论 5757225958 问题1: cursor_ctrl.target_y 现在保存文档坐标，
    /// QML/IME 边界返回前减 current_scroll_y 转视口坐标。
    pub(crate) fn cursor_rect_y(&self) -> f32 {
        if !self.pipeline.composition().preedit_text.is_empty() {
            if let Some(ref r) = self.pipeline.composition().preedit_cursor_rect {
                return r.top as f32;
            }
        }
        (self.cursor_ctrl.target_y - f64::from(self.current_scroll_y)) as f32
    }

    pub(crate) fn cursor_rect_width(&self) -> f32 {
        2.0
    }

    pub(crate) fn cursor_rect_height(&self) -> f32 {
        self.cursor_ctrl.ime_cursor_rect_h as f32
    }

    // Issue #727 评论 5757225958 问题2: 删除 visual_cursor_rect_y / visual_cursor_rect_height。
    // 这两个方法只为 QML auto-follow anchor 服务，anchor 机制已删除（QML 不再调
    // set_auto_follow_anchor_with_target），无消费者。

    pub(crate) fn anchor_rect_x(&self) -> f32 {
        if !self.pipeline.has_selection() {
            return self.cursor_rect_x();
        }
        self.cursor_ctrl
            .anchor_visual_x
            .unwrap_or(self.cursor_ctrl.target_x) as f32
    }

    pub(crate) fn anchor_rect_y(&self) -> f32 {
        if !self.pipeline.has_selection() {
            return self.cursor_rect_y();
        }
        // Issue #727 评论 5757225958 问题1: anchor_visual_y 现在保存文档坐标，
        // QML 边界返回前减 current_scroll_y 转视口坐标。
        let doc_y = self
            .cursor_ctrl
            .anchor_visual_y
            .unwrap_or(self.cursor_ctrl.target_y);
        (doc_y - f64::from(self.current_scroll_y)) as f32
    }

    pub(crate) fn anchor_rect_width(&self) -> f32 {
        2.0
    }

    pub(crate) fn anchor_rect_height(&self) -> f32 {
        self.cursor_ctrl.ime_cursor_rect_h as f32
    }

    pub(crate) fn anchor_position(&self) -> u32 {
        byte_to_char_index(
            self.pipeline.committed_text(),
            self.pipeline.selection_anchor(),
        ) as u32
    }

    /// Issue #668: 选区 anchor 的 UTF-16 code unit 绝对位置（Qt QChar 位置）。
    ///
    /// 与 `cursor_position_utf16()` 对应，供 IME query 路径填
    /// `SujianImeQueryData.anchor_char_pos`。不改现有 `anchor_position()`
    /// 的语义（仍返回 Rust char count，供 QML property 使用）。
    pub(crate) fn anchor_position_utf16(&self) -> u32 {
        crate::editor::paragraph_index_map::utf8_byte_to_utf16_code_unit(
            self.pipeline.committed_text(),
            self.pipeline.selection_anchor(),
        ) as u32
    }

    pub(crate) fn cursor_visible(&self) -> bool {
        self.cursor_ctrl.visible
    }

    pub(crate) fn cursor_blink_visible(&self) -> bool {
        if !self.cursor_ctrl.visible {
            return false;
        }
        self.cursor_ctrl.blink_visible
    }

    pub(crate) fn cursor_should_be_visible(&self) -> bool {
        self.cursor_ctrl.cursor_should_be_visible()
    }

    /// Issue #710 评论 5732160521 问题 2: 光标 blink 模式的唯一入口。
    ///
    /// 之前 `tick_cursor_animation` / `build_cursor_render_state_for_frame` /
    /// `cursor_blink_opacity` / 边沿 reset 各自判断 blink 是否抑制，且判断条件
    /// 不一致：tick 用 `has_active_text_transaction() || has_cursor_only_tween`，
    /// render 用 `has_active_insert()`。快速鼠标点击时只有 CursorOnly
    /// Tween（无 Insert 事务），tick 认为 Suppressed（常亮），render 认为 Normal
    ///（正常 blink），opacity 可能为 0 → 光标消失。
    ///
    /// Issue #826: 唯一的 blink 决策入口。
    ///
    /// - 有活跃正文视觉过渡（`has_active_text_animation(frame_now)`）→ Suppressed
    /// - 有视觉光标 Tween（`cursor_ctrl.animation.is_some()`）→ Suppressed
    /// - idle → Normal
    ///
    /// Issue #904：正文动画活跃性由唯一的局部动画计划（`pipeline.text_motion()`）
    /// 与光标 Tween（`cursor_ctrl.animation`）共同判断；任一活跃即 suppressed。
    pub(crate) fn current_cursor_blink_mode(&self) -> super::cursor_animation::CursorBlinkMode {
        use super::cursor_animation::CursorBlinkMode;
        if self.cursor_ctrl.animation.is_some() || self.pipeline.text_motion().is_some() {
            return CursorBlinkMode::Suppressed;
        }
        CursorBlinkMode::Normal
    }

    pub(crate) fn cursor_blink_opacity(&self) -> f32 {
        let blink_mode = self.current_cursor_blink_mode();
        self.cursor_ctrl.cursor_blink_opacity(blink_mode) as f32
    }

    pub(crate) fn current_selection_text(&self) -> QString {
        self.pipeline.selected_text().into()
    }

    pub(crate) fn request_text_input_focus(&mut self) {
        let obj_ptr = self.get_cpp_object();
        if obj_ptr.is_null() {
            return;
        }
        input::focus_item(obj_ptr);
    }

    pub(crate) fn snap_next_cursor_update(&mut self) {
        self.cursor_ctrl.force_snap_next = true;
        self.cursor_ctrl.last_move_source = cursor_controller::CursorMoveSource::LayoutChange;
        self.update_cursor_visual_position();
        self.request_frame_update();
    }

    pub(crate) fn layout_property_changed(&mut self) {
        // Issue #901 第十四轮问题2: 标记真正全局排版属性变化，
        // 供 update_paint_node 传 force_full_relayout=true 给 render_frame。
        self.force_full_relayout_pending = true;
        self.invalidate_layout_cache();
        self.bump_visual_revision();
        // Issue #738 评论 5789470425 问题1: layout_property_changed 只负责标记 layout dirty。
        // 真正 reconcile 推迟到新排版完成后（recalculate_content_height_and_emit 内部
        // ensure_layout_cached 真正按新字号/字体/行距排版），再用新 canonical reconcile。
        // 不再"先 bump，再拿 previous_canonical_snapshot reconcile"——那是用旧 canonical。
        self.cursor_ctrl.animation = None;
        self.cursor_ctrl.force_snap_next = true;
        self.cursor_ctrl.last_move_source = cursor_controller::CursorMoveSource::LayoutChange;
        self.recalculate_content_height_and_emit();
        // Issue #904 清理: 新字号/字体/行距已由 recalculate_content_height_and_emit()
        // 重排，canonical 由 EditorLayout 单一持有，无需再从 Pipeline 的第二份
        // canonical reconcile 旧活动事务。
        self.visual_settings_changed();
        self.request_static_repaint();
    }

    /// Issue #658: 纯颜色属性变化不需要重新排版，只请求 Scene Graph 重建。
    pub(crate) fn color_only_changed(&mut self) {
        self.bump_visual_revision();
        self.visual_settings_changed();
        self.request_scene_rebuild();
    }

    pub(crate) fn emit_content_changed(&mut self) {
        // Issue #701 评论 5699573227 第三阶段 (F4/F8): 不再在 emit_content_changed 中
        // 无条件清 cursor_ctrl.animation。正常输入/删除/IME commit 创建事务后，
        // emit_content_changed 和普通刷新不能再把动画清掉。
        // Issue #853: movement source and force-snap intent come from each caller;
        // this shared notification only refreshes canonical layout and cursor target.
        //
        // Issue #901 第六轮阻塞1: 不再在此处 bump_text_revision。
        // text_revision 由编辑入口在 Core Applied 后、发出变更信号前唯一绑定：
        // apply_edit_with_visuals() 对普通输入/IME commit 提前 set_text_revision，
        // undo/redo 在 record_transaction 前推进，Load 路径自行设置。
        // emit_content_changed 只做 UI 通知与 prepared frame/caret
        // 刷新，不因通知来了才造新正文版本。否则一次 Core 编辑会推进两次
        // text_revision（编辑入口 set 一次 + emit bump 一次），破坏
        // Core/排版版本一致性：target layout 是 revision N，UI 随后变成 N+1，
        // canonical_needs_rebuild 与 EditorLayout::snapshot 都会因 revision 不符
        // 再次排版，刚构造的 frame/target 还可能被当作过期。
        // Issue #658 评论 5622829886 问题 1: 把 record_visual_transaction 产生的
        // pending promoted layout 提升为 EditorLayout current，避免后续
        // recalculate_content_height_and_emit / request_static_repaint 中的
        // EditorLayout::snapshot 对同一 new text 重新排版。
        // text_revision / text_ptr / text_len 从当前 committed 正文和
        // pipeline.text_revision() 获取，确保与 snapshot() 的 cache 有效性检查一致。
        // Issue #668 评论 5646458592 问题 1: promote_prepared_layout 会
        // clear_layout_generation 释放旧 generation。在 promote 之前清除
        // prepared_frame，避免 snapshot 持有已被释放的 generation
        // 被 render thread 消费。后续 request_static_repaint 会重新 prepare。
        // Issue #677 评论 5653944889: 字段从 cached_static_snapshot 改为 prepared_frame。
        // Issue #705 评论 5716919024 问题 1: 正文 revision 一变化就无条件清
        // prepared_frame，不能只在"有 pending promoted layout"时才清。普通输入
        // (打字动画关闭 / 滚动期间抑制动画等没有 promoted layout 的路径)
        // 也会通过 record_transaction 的 set_text_revision 改变 revision，
        // 若此时 prepared_frame 仍是旧正文，
        // 后续 adjust_affinity_at_wrap_boundary -> update_cursor_visual_position
        // -> editor_layout_cursor_rect -> current_render_layout_snapshot 会优先
        // 拿旧 prepared_frame，造成"正文已经变了，光标几何还按上一帧正文算"的错位。
        // 无条件清后，current_render_layout_snapshot 在正文刚变化、还没 prepare 新
        // frame 的时间窗口会 fallback 到当前 EditorLayout，不再读旧 frame。
        // Issue #901 第六轮阻塞1: revision 变化由编辑入口 set_text_revision 产生，
        // emit_content_changed 自身不再 bump_text_revision。
        self.prepared_frame = None;
        if let Some(promoted) = self.pipeline.take_pending_promoted_layout() {
            self.editor_layout.promote_prepared_layout(
                promoted,
                self.pipeline.committed_text(),
                self.pipeline.text_revision(),
            );
        }
        // Issue #904 清理: canonical document snapshot 由 EditorLayout 单一持有。
        // 上面的 pending_promoted_layout → promote_prepared_layout 已把 IME 提升后的
        // 布局交给 EditorLayout；其余路径 EditorLayout 的当前排版就是权威 canonical，
        // 不再往 Pipeline 交第二份 canonical snapshot。
        // Issue #658 评论 5623746506 问题 1: promote 之后 EditorLayout cache 已是
        // new text 的有效 cache，此时调 adjust_affinity_at_wrap_boundary ->
        // ensure_layout_cached -> editor_layout.snapshot cache hit，不再触发排版 A。
        // 把 affinity 调整移到 promote 之后、update_cursor_visual_position 之前，
        // 保证 update_cursor_visual_position 用正确的 affinity 计算 caret_rect。
        // editing.rs 所有编辑路径不再在 record_transaction 之前调
        // adjust_affinity_at_wrap_boundary，消除 new text 排两遍（A + B）。
        self.adjust_affinity_at_wrap_boundary();
        self.recalculate_content_height_and_emit();
        self.plain_text_changed();
        self.text_changed();
        self.cursor_position_changed();
        self.selection_changed();
        self.update_cursor_visual_position();
        self.request_static_repaint();
    }
}

// Issue #1063 复审：开章/重载逐字节保真测试。内嵌测试会超过生产文件结构上限，
// 测试拆到 `properties/raw_text_load_tests.rs`；本模块仍在 `properties` 内部，
// 可直接访问私有条目。
#[cfg(test)]
mod raw_text_load_tests;
