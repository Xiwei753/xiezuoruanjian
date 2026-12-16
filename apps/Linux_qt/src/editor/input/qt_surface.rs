//! Layer 1: QtInputSurface (SujianEventFilter)
//!
//! Qt 官方事件入口：keyPressEvent / inputMethodEvent / inputMethodQuery
//! 不写正文业务，不写动画逻辑
//! 委托给 Linux PlatformImeAdapter 处理 fcitx5/ibus 语义
//!
//! 此文件包含 C++ PlatformImeAdapter 类和 SujianEventFilter 类定义。
//! cpp! 宏将所有 cpp! 块合并到同一编译单元，类定义只能出现在一个 Rust 文件中。

use crate::sujian_editor_item::SujianEditorItem;
use cpp::cpp;
use std::ffi::c_void;

cpp! {{
    #include <QtGui/QInputMethodEvent>
    #include <QtGui/QKeyEvent>
    #include <QtGui/QKeySequence>
    #include <QtGui/QTextCharFormat>
    #include <QtGui/QTextFormat>
    #include <QtGui/QMouseEvent>
    #include <QtGui/QWheelEvent>
    #include <QtQuick/QQuickItem>
    #include <QtQuick/QQuickWindow>
    #include <QEvent>
    #include <QObject>
    #include <QPointer>
    #include <QTimer>
    #include <QRectF>
    #include <QString>
    #include <QDebug>
    #include <QtGui/QInputMethod>
    #include <QGuiApplication>
    #include <QMetaMethod>
    #include <QMetaObject>
    #include <new>

    extern "C" bool sujian_handle_key_and_text(void* rust_item, int key, int modifiers, const ushort* text, int text_len);
    extern "C" void sujian_ime_commit(void* rust_item, const ushort* text, int text_len);
    extern "C" void sujian_ime_replace_and_commit(void* rust_item, const ushort* text, int text_len, int replace_start, int replace_length);
    extern "C" void sujian_ime_preedit(void* rust_item, const ushort* text, int text_len, int cursor);
    extern "C" void sujian_ime_preedit_attrs(void* rust_item, const ushort* text, int text_len, int cursor, const int* attr_types, const int* attr_starts, const int* attr_lengths, int attr_count, const int* attr_formats);
    extern "C" void sujian_ime_cancel(void* rust_item);
    // Issue #1052：Qt 事件层不查询时间窗、不自行丢弃 replacement 事件，也不
    // 按事件参数猜"重复投递"；每条合法 QInputMethodEvent 都由 Rust 侧按
    // composition session 的 revision 锚点校验后交给 Core 一次。
    extern "C" void sujian_request_repaint(void* rust_item);
    extern "C" void sujian_flush_pointer_moves(void* rust_item);
    extern "C" void sujian_finish_pointer_sequence(void* rust_item);
    extern "C" void sujian_record_pointer_window_activity(
        void* rust_item, int kind, double window_x, double window_y,
        double editor_x, double editor_y, int button, int buttons,
        int modifiers, bool inside_editor, bool active_focus,
        unsigned long long qt_timestamp, int wheel_pixel_x, int wheel_pixel_y,
        int wheel_angle_x, int wheel_angle_y);

    // ── IME query data source: Rust-side state via FFI (platform adapter path) ──
    struct SujianImeQueryData {
        double cursor_rect_x, cursor_rect_y, cursor_rect_w, cursor_rect_h;
        bool has_anchor_rect;
        double anchor_rect_x, anchor_rect_y, anchor_rect_w, anchor_rect_h;
        int cursor_char_pos, anchor_char_pos;
        bool has_selection;
    };
    extern "C" bool sujian_get_ime_query_data(void* rust_item, SujianImeQueryData* out);
    extern "C" int sujian_ime_query_text_before_cursor(void* rust_item, char16_t* buf, int buf_capacity);
    extern "C" int sujian_ime_query_text_after_cursor(void* rust_item, char16_t* buf, int buf_capacity);
    extern "C" int sujian_ime_query_selection_text(void* rust_item, char16_t* buf, int buf_capacity);
    extern "C" void sujian_drain_pointer_frame_submissions(void* rust_item, unsigned long long window_generation);

    static QMetaObject::Connection* sujian_connect_queued_frame_end(
        QQuickWindow* window,
        QObject* context,
        void* rust_item,
        unsigned long long window_generation) {
        if (!window || !context || !rust_item) return nullptr;
        auto connection = QObject::connect(
            window,
            &QQuickWindow::afterFrameEnd,
            context,
            [rust_item, window_generation]() {
                sujian_drain_pointer_frame_submissions(rust_item, window_generation);
            },
            Qt::QueuedConnection);
        if (!connection) return nullptr;
        auto* owned = new (std::nothrow) QMetaObject::Connection(connection);
        if (!owned) QObject::disconnect(connection);
        return owned;
    }

    static void sujian_disconnect_queued_frame_end(void* raw_connection) {
        auto* connection = static_cast<QMetaObject::Connection*>(raw_connection);
        if (!connection) return;
        QObject::disconnect(*connection);
        delete connection;
    }

    // PlatformImeAdapter is defined by editor/input/platform/linux/input_surface.rs.
    // Keep this file as QtInputSurface only so Linux IME policy stays isolated.

    // ═══════════════════════════════════════════════════════════════════════
    // Layer 1: QtInputSurface (SujianEventFilter)
    //
    // Qt 官方事件入口：keyPressEvent / inputMethodEvent / inputMethodQuery
    // 不写正文业务，不写动画逻辑
    // 委托给 PlatformImeAdapter 处理平台差异
    // ═══════════════════════════════════════════════════════════════════════

    class SujianEventFilter : public QObject {
    public:
        void* rust_item;
        PlatformImeAdapter ime_adapter;
        QPointer<QQuickItem> editor_item;
        QPointer<QQuickWindow> watched_window;
        QTimer move_idle_timer;
        QTimer release_close_timer;

        SujianEventFilter(QObject* parent, QQuickItem* item, void* rust_item_ptr)
            : QObject(parent), rust_item(rust_item_ptr), editor_item(item) {
            ime_adapter.detect_platform();
            move_idle_timer.setSingleShot(true);
            move_idle_timer.setInterval(120);
            release_close_timer.setSingleShot(true);
            release_close_timer.setInterval(0);
            QObject::connect(&move_idle_timer, &QTimer::timeout, this, [this]() {
                if (rust_item) sujian_flush_pointer_moves(rust_item);
            });
            QObject::connect(&release_close_timer, &QTimer::timeout, this, [this]() {
                if (rust_item) sujian_finish_pointer_sequence(rust_item);
            });
            if (item) {
                QObject::connect(item, &QQuickItem::windowChanged, this,
                    [this](QQuickWindow* window) { bind_pointer_window(window); });
                bind_pointer_window(item->window());
            }
        }

        ~SujianEventFilter() override {
            bind_pointer_window(nullptr);
        }

        bool eventFilter(QObject* obj, QEvent* event) override {
            if (!rust_item) return false;
            if (obj == watched_window) {
                if (event->type() == QEvent::MouseMove) {
                    move_idle_timer.start();
                } else if (event->type() == QEvent::MouseButtonPress
                    || event->type() == QEvent::MouseButtonRelease
                    || event->type() == QEvent::MouseButtonDblClick
                    || event->type() == QEvent::Wheel) {
                    move_idle_timer.stop();
                }
                record_window_pointer_activity(event);
                if (event->type() == QEvent::MouseButtonRelease) {
                    // Let QML MouseArea/TapHandler finish this same input dispatch first.
                    release_close_timer.start();
                }
                return false;
            }
            if (obj != editor_item) return false;

            switch (event->type()) {
            case QEvent::ShortcutOverride: {
#ifdef Q_OS_WIN
                auto* key = static_cast<QKeyEvent*>(event);
                // The writing surface owns unmodified Backspace while focused.
                // Accepting only the override lets Qt deliver the usual KeyPress;
                // the existing input/IME path still owns the actual edit.
                if (key->key() == Qt::Key_Backspace
                    && key->modifiers() == Qt::NoModifier
                    && editor_item->hasActiveFocus()) {
                    key->accept();
                    return true;
                }
#endif
                return false;
            }
            case QEvent::KeyPress: {
                auto* ke = static_cast<QKeyEvent*>(event);
                return handle_key_press(obj, ke);
            }
            case QEvent::InputMethod: {
                auto* ime = static_cast<QInputMethodEvent*>(event);
                return handle_input_method(obj, ime);
            }
            case QEvent::InputMethodQuery: {
                auto* qe = static_cast<QInputMethodQueryEvent*>(event);
                return handle_input_method_query(obj, qe);
            }
            default:
                return false;
            }
        }

    private:
        void bind_pointer_window(QQuickWindow* window) {
            if (watched_window == window) return;
            if (watched_window && watched_window != window) {
                watched_window->removeEventFilter(this);
            }
            watched_window = window;
            if (watched_window) {
                watched_window->installEventFilter(this);
            }
        }

        void record_window_pointer_activity(QEvent* event) {
            QQuickWindow* window = watched_window.data();
            QQuickItem* item = editor_item.data();
            if (!window || !item || !event) return;

            int kind = 0;
            int button = 0;
            int buttons = 0;
            int modifiers = 0;
            int pixel_x = 0;
            int pixel_y = 0;
            int angle_x = 0;
            int angle_y = 0;
            QPointF window_position;
            unsigned long long qt_timestamp = 0;
            if (event->type() == QEvent::MouseMove
                || event->type() == QEvent::MouseButtonPress
                || event->type() == QEvent::MouseButtonRelease
                || event->type() == QEvent::MouseButtonDblClick) {
                auto* mouse = static_cast<QMouseEvent*>(event);
                kind = event->type() == QEvent::MouseMove ? 1
                    : event->type() == QEvent::MouseButtonRelease ? 3
                    : event->type() == QEvent::MouseButtonDblClick ? 5 : 2;
                window_position = mouse->position();
                button = static_cast<int>(mouse->button());
                buttons = static_cast<int>(mouse->buttons());
                modifiers = static_cast<int>(mouse->modifiers());
                qt_timestamp = static_cast<unsigned long long>(mouse->timestamp());
            } else if (event->type() == QEvent::Wheel) {
                auto* wheel = static_cast<QWheelEvent*>(event);
                kind = 4;
                window_position = wheel->position();
                buttons = static_cast<int>(wheel->buttons());
                modifiers = static_cast<int>(wheel->modifiers());
                qt_timestamp = static_cast<unsigned long long>(wheel->timestamp());
                pixel_x = wheel->pixelDelta().x();
                pixel_y = wheel->pixelDelta().y();
                angle_x = wheel->angleDelta().x();
                angle_y = wheel->angleDelta().y();
            } else {
                return;
            }

            QQuickItem* content_item = window->contentItem();
            if (!content_item) return;
            const QPointF editor_position = content_item->mapToItem(item, window_position);
            sujian_record_pointer_window_activity(
                rust_item, kind, window_position.x(), window_position.y(),
                editor_position.x(), editor_position.y(), button, buttons, modifiers,
                item->contains(editor_position), item->hasActiveFocus(), qt_timestamp,
                pixel_x, pixel_y, angle_x, angle_y);
        }

        // ── Layer 1 → Layer 2: KeyPress 分支 ──
        bool handle_key_press(QObject* obj, QKeyEvent* ke) {
            // Platform IME may need to suppress repeated/IME-process key events
            // before they become a second text edit transaction.
            if (ime_adapter.should_ignore_key_event(ke)) return true;

            // ── Issue #1052: 组合态下 KeyPress 不得再提交文本事务 ──
            // 输入法组合期间，Backspace/Delete/Return/Tab 属于输入法（编辑
            // preedit、提交候选词）。它们会先命中 try_shortcut 的
            // QKeySequence::Backspace/Delete 或下方通用 handle_key_and_text，
            // 变成一笔独立的 Core 正文事务；紧接着同一原生动作的
            // QEvent::InputMethod（commit 或 replacement）又改一次正文，等于
            // 同一文本事务提交两次。Qt 不提供原生唯一事件序号，平台层无法在
            // 事后区分这两次提交，所以在按键入口直接截断这几类键。
            // QEvent::InputMethod 是组合态唯一的文本事务入口。
            // 其余按键（方向键/Home/End/ESC/带 Ctrl/Alt/Meta 的快捷键）不改写
            // 正文，仍按原路径处理。
            if (ime_adapter.ime_composing && commits_text_on_key_press(ke)) return true;

            // ── Standard shortcut matching via QKeySequence ──
            if (try_shortcut(ke)) return true;

            // ── Plain text insertion (non-shortcut, non-IME) ──
            // Linux/fcitx/ibus deliver InputMethodEvent with Linux Qt semantics;
            // plain text keys are inserted immediately. Do NOT use
            // QInputMethod::isVisible() — it is unreliable and blocks space, +,
            // and other symbols from being inserted.
            if (is_plain_text_key(ke)) {
                bool accepted = sujian_handle_key_and_text(
                    rust_item,
                    static_cast<int>(ke->key()),
                    static_cast<int>(ke->modifiers()),
                    reinterpret_cast<const ushort*>(ke->text().utf16()),
                    static_cast<int>(ke->text().size())
                );
                return accepted;
            }
            // Handle navigation, deletion, and shortcut keys (no text).
            bool accepted = sujian_handle_key_and_text(
                rust_item,
                ke->key(),
                static_cast<int>(ke->modifiers()),
                nullptr,
                0
            );
            return accepted;
        }

        bool is_plain_text_key(QKeyEvent* ke) const {
            return !ime_adapter.ime_composing
                && !(ke->modifiers() & (Qt::ControlModifier | Qt::AltModifier | Qt::MetaModifier))
                && !ke->text().isEmpty()
                && ke->key() != Qt::Key_Backspace
                && ke->key() != Qt::Key_Delete
                && ke->key() != Qt::Key_Return
                && ke->key() != Qt::Key_Enter
                && ke->key() != Qt::Key_Tab
                && ke->key() != Qt::Key_Escape
                && ke->key() != Qt::Key_Left
                && ke->key() != Qt::Key_Right
                && ke->key() != Qt::Key_Up
                && ke->key() != Qt::Key_Down
                && ke->key() != Qt::Key_Home
                && ke->key() != Qt::Key_End
                && ke->key() != Qt::Key_PageUp
                && ke->key() != Qt::Key_PageDown
                && ime_adapter.can_accept_plain_text_key();
        }

        // Issue #1052: 组合态下会经 KeyPress 路径改写正文的按键。
        //
        // 这些键在 `handle_key_and_text` 里分别是"插入 \n/\t"或"向前/向后删除
        // 一笔正文"。组合态下它们只属于输入法：正文改动必须由同一原生动作的
        // `QInputMethodEvent` 承担，否则同一文本事务会被提交两次。
        bool commits_text_on_key_press(QKeyEvent* ke) const {
            switch (ke->key()) {
            case Qt::Key_Backspace:
            case Qt::Key_Delete:
            case Qt::Key_Return:
            case Qt::Key_Enter:
            case Qt::Key_Tab:
                return true;
            default:
                return false;
            }
        }

        bool try_shortcut(QKeyEvent* ke) {
            // Issue #1052: 一旦 key event 命中标准快捷键，本函数就是该事件的
            // 唯一处理人。即使 Core 侧因为 input disabled 返回 false，也必须
            // 消费事件，不能再落到 is_plain_text_key / 通用 handle_key_and_text
            // 或 InputMethod 通路重复处理同一按键。
            auto handleMatched = [&](QKeySequence::StandardKey matchExpr) -> bool {
                if (!ke->matches(matchExpr)) {
                    return false;
                }
                sujian_handle_key_and_text(
                    rust_item, static_cast<int>(ke->key()),
                    static_cast<int>(ke->modifiers()), nullptr, 0);
                return true;
            };

            if (handleMatched(QKeySequence::SelectAll)) return true;
            if (handleMatched(QKeySequence::Copy)) return true;
            if (handleMatched(QKeySequence::Cut)) return true;
            if (handleMatched(QKeySequence::Paste)) return true;
            if (handleMatched(QKeySequence::Undo)) return true;
            if (handleMatched(QKeySequence::Redo)) return true;
            if (handleMatched(QKeySequence::Delete)) return true;
            if (handleMatched(QKeySequence::Backspace)) return true;
            if (handleMatched(QKeySequence::MoveToPreviousChar)) return true;
            if (handleMatched(QKeySequence::MoveToNextChar)) return true;
            if (handleMatched(QKeySequence::MoveToStartOfLine)) return true;
            if (handleMatched(QKeySequence::MoveToEndOfLine)) return true;
            if (handleMatched(QKeySequence::MoveToPreviousLine)) return true;
            if (handleMatched(QKeySequence::MoveToNextLine)) return true;
            if (handleMatched(QKeySequence::SelectPreviousChar)) return true;
            if (handleMatched(QKeySequence::SelectNextChar)) return true;
            if (handleMatched(QKeySequence::SelectStartOfLine)) return true;
            if (handleMatched(QKeySequence::SelectEndOfLine)) return true;
            if (handleMatched(QKeySequence::SelectPreviousLine)) return true;
            if (handleMatched(QKeySequence::SelectNextLine)) return true;

            return false;
        }

        // ── Layer 1 → Layer 2: InputMethod 分支 ──
        bool handle_input_method(QObject* obj, QInputMethodEvent* ime) {
            QString commit = ime->commitString();
            QString preedit = ime->preeditString();
            if (qEnvironmentVariableIsSet("SUJIAN_EDITOR_DEBUG") || qEnvironmentVariableIsSet("WRITER_DEBUG")) {
                int rs = ime->replacementStart();
                int rl = ime->replacementLength();
                int cursorAttrStart = -1, cursorAttrLen = 0;
                for (const auto& attr : ime->attributes()) {
                    if (attr.type == QInputMethodEvent::Cursor) {
                        cursorAttrStart = attr.start;
                        cursorAttrLen = attr.length;
                        break;
                    }
                }
                qDebug("[sujian] InputMethodEvent: preedit_len=%lld, commit_len=%lld, replacementStart=%d, replacementLength=%d, cursor_attr_start=%d, cursor_attr_length=%d, platform=%s",
                       static_cast<long long>(preedit.length()), static_cast<long long>(commit.length()),
                       rs, rl, cursorAttrStart, cursorAttrLen, ime_adapter.platform_name());
            }
            // Issue #701 评论 5702675971: 空 commit + replacement（纯删除）也要
            // 走 replace_and_commit。只有既无 commit 又无 replacement 且 preedit
            // 为空时才 cancel。
            //
            // Issue #1052 新评论第一点：Qt 官方 QInputMethodEvent 允许用空
            // commitString + replacement 合法删除已提交文本，无 preedit 并不能
            // 证明它是快捷键附带的误事件，因此这里不按时间窗猜来源、也不直接
            // 丢弃。Qt 也不提供原生唯一事件序号，所以连续两个独立的
            // InputMethodEvent 必须按到达顺序各交给 Core 一次，不能因为
            // "上一条参数相同"推断为重复投递。本函数是组合态文本事务的唯一
            // 入口：Rust 侧只校验真实 composition session 的 revision 锚点，
            // 所有正文修改仍只经 Core EditorCommand 的一笔事务。
            bool has_commit = !commit.isEmpty();
            bool has_replacement = ime->replacementLength() > 0;
            bool has_ime_action = has_commit || has_replacement;
            if (has_ime_action) {
                int replace_start = ime->replacementStart();
                int replace_length = ime->replacementLength();
                sujian_ime_replace_and_commit(
                    rust_item,
                    reinterpret_cast<const ushort*>(commit.utf16()),
                    static_cast<int>(commit.size()),
                    replace_start,
                    replace_length
                );
                ime_adapter.ime_composing = false;
            }
            if (!preedit.isEmpty()) {
                ime_adapter.ime_composing = true;
                int cursor = preedit.length();
                for (const auto& attr : ime->attributes()) {
                    if (attr.type == QInputMethodEvent::Cursor) {
                        cursor = attr.start;
                        break;
                    }
                }
                if (cursor < 0) cursor = 0;
                if (cursor > preedit.length()) cursor = preedit.length();

                QVector<int> attr_types;
                QVector<int> attr_starts;
                QVector<int> attr_lengths;
                QVector<int> attr_formats;
                for (const auto& attr : ime->attributes()) {
                    if (attr.type == QInputMethodEvent::TextFormat || attr.type == QInputMethodEvent::Cursor) {
                        attr_types.append(static_cast<int>(attr.type));
                        attr_starts.append(attr.start);
                        attr_lengths.append(attr.length);
                        int format_code = 0;
                        if (attr.type == QInputMethodEvent::TextFormat) {
                            QTextCharFormat fmt = qvariant_cast<QTextCharFormat>(attr.value);
                            if (fmt.fontUnderline()) {
                                format_code = 3;
                            } else if (fmt.hasProperty(QTextFormat::BackgroundBrush)) {
                                format_code = 2;
                            } else if (fmt.hasProperty(QTextFormat::ForegroundBrush)) {
                                format_code = 1;
                            }
                        }
                        attr_formats.append(format_code);
                    }
                }
                int attr_count = attr_types.size();
                sujian_ime_preedit_attrs(
                    rust_item,
                    reinterpret_cast<const ushort*>(preedit.utf16()),
                    static_cast<int>(preedit.size()),
                    cursor,
                    attr_types.constData(),
                    attr_starts.constData(),
                    attr_lengths.constData(),
                    attr_count,
                    attr_formats.constData()
                );
            } else if (!has_ime_action) {
                sujian_ime_cancel(rust_item);
                ime_adapter.ime_composing = false;
            }
            sujian_request_repaint(rust_item);
            QInputMethod* im = QGuiApplication::inputMethod();
            if (im) {
                im->update(Qt::ImCursorRectangle | Qt::ImAnchorRectangle | Qt::ImCursorPosition | Qt::ImSurroundingText | Qt::ImCurrentSelection);
            }
            ime->accept();
            return true;
        }

        // ── Layer 1: InputMethodQuery ──
        // Data source: Rust-side state via FFI (platform adapter path),
        // NOT QML obj->property() reads.
        bool handle_input_method_query(QObject* obj, QInputMethodQueryEvent* qe) {
            if (qe->queries() & Qt::ImEnabled) {
                qe->setValue(Qt::ImEnabled, true);
            }
            if (qe->queries() & Qt::ImHints) {
                qe->setValue(Qt::ImHints, static_cast<int>(Qt::ImhNoPredictiveText));
            }

            SujianImeQueryData data;
            if (!sujian_get_ime_query_data(rust_item, &data)) {
                qe->accept();
                return true;
            }

            if (qe->queries() & Qt::ImCursorRectangle) {
                qe->setValue(Qt::ImCursorRectangle, QRectF(data.cursor_rect_x, data.cursor_rect_y, data.cursor_rect_w, data.cursor_rect_h));
            }
            if (qe->queries() & Qt::ImAnchorRectangle) {
                if (data.has_anchor_rect) {
                    qe->setValue(Qt::ImAnchorRectangle, QRectF(data.anchor_rect_x, data.anchor_rect_y, data.anchor_rect_w, data.anchor_rect_h));
                } else {
                    qe->setValue(Qt::ImAnchorRectangle, QRectF(data.cursor_rect_x, data.cursor_rect_y, data.cursor_rect_w, data.cursor_rect_h));
                }
            }
            // Issue #668 评论 5646842592 问题 4: 把 beforeLen 计算提到 query 分支外。
            // 只要请求了 ImSurroundingText / ImCursorPosition / ImAnchorPosition 任意一个，
            // 就调用一次 sujian_ime_query_text_before_cursor() 得到真实 UTF-16 beforeLen。
            // 只有请求 ImSurroundingText 时才 set surrounding text，但 position 一律复用
            // 同一个真实 beforeLen。不再保留 qMin(data.cursor_char_pos, 100) fallback——
            // 估计值在正文前面出现 emoji / 非 BMP 字符（多 code unit）时会与
            // sujian_ime_query_text_before_cursor() 真正返回的 UTF-16 长度不一致，
            // 导致 surrounding window 起点错位、absolute position / cursor position /
            // anchor position 彼此错位。
            const bool need_surrounding = (qe->queries() & Qt::ImSurroundingText) != 0;
            const bool need_cursor_pos = (qe->queries() & Qt::ImCursorPosition) != 0;
            const bool need_anchor_pos = (qe->queries() & Qt::ImAnchorPosition) != 0;
            if (need_surrounding || need_cursor_pos || need_anchor_pos) {
                char16_t beforeBuf[256];
                int beforeLen = sujian_ime_query_text_before_cursor(rust_item, beforeBuf, 256);
                if (need_surrounding) {
                    char16_t afterBuf[256];
                    int afterLen = sujian_ime_query_text_after_cursor(rust_item, afterBuf, 256);
                    QString surrounding = QString::fromUtf16(beforeBuf, beforeLen) + QString::fromUtf16(afterBuf, afterLen);
                    qe->setValue(Qt::ImSurroundingText, surrounding);
                }
                // ImCursorPosition / ImAnchorPosition 相对于 ImSurroundingText 的
                // surrounding window。beforeLen 是本次 surrounding window 实际复制的
                // UTF-16 长度（QChar 数），直接复用。
                if (need_cursor_pos) {
                    qe->setValue(Qt::ImCursorPosition, beforeLen);
                }
                if (need_anchor_pos) {
                    if (data.has_selection) {
                        // surrounding window 的绝对起点 = cursor_char_pos - beforeLen
                        //（cursor_char_pos 是文档绝对 UTF-16 位置）。
                        // anchor 在 surrounding window 内的相对位置 =
                        //   anchor_char_pos - surrounding_start
                        int surroundingStart = data.cursor_char_pos - beforeLen;
                        int anchorOffset = data.anchor_char_pos - surroundingStart;
                        qe->setValue(Qt::ImAnchorPosition, anchorOffset);
                    } else {
                        qe->setValue(Qt::ImAnchorPosition, beforeLen);
                    }
                }
            }
            if (qe->queries() & Qt::ImCurrentSelection) {
                char16_t selBuf[256];
                int selLen = sujian_ime_query_selection_text(rust_item, selBuf, 256);
                qe->setValue(Qt::ImCurrentSelection, QString::fromUtf16(selBuf, selLen));
            }
            // Issue #668: Qt::ImAbsolutePosition 是"光标在整个文档里的逻辑位置"，
            // 应返回整数 UTF-16/QChar 位置，不是屏幕/场景坐标。之前返回 QPointF
            // 是协议错误，fcitx/Qt 平台输入上下文查询它会拿到完全错误的值。
            // ImCursorPosition / ImAnchorPosition 相对于 ImSurroundingText；
            // ImAbsolutePosition 才是整个文档的绝对逻辑位置，两者不要混。
            if (qe->queries() & Qt::ImAbsolutePosition) {
                qe->setValue(Qt::ImAbsolutePosition, data.cursor_char_pos);
            }
            if (qe->queries() & Qt::ImTextBeforeCursor) {
                char16_t beforeBuf[256];
                int beforeLen = sujian_ime_query_text_before_cursor(rust_item, beforeBuf, 256);
                qe->setValue(Qt::ImTextBeforeCursor, QString::fromUtf16(beforeBuf, beforeLen));
            }
            if (qe->queries() & Qt::ImTextAfterCursor) {
                char16_t afterBuf[256];
                int afterLen = sujian_ime_query_text_after_cursor(rust_item, afterBuf, 256);
                qe->setValue(Qt::ImTextAfterCursor, QString::fromUtf16(afterBuf, afterLen));
            }
            if (qEnvironmentVariableIsSet("SUJIAN_EDITOR_DEBUG") || qEnvironmentVariableIsSet("WRITER_DEBUG")) {
                qDebug("[sujian] InputMethodQuery: queries=0x%x (via Rust FFI data source)", static_cast<unsigned>(qe->queries()));
            }
            qe->accept();
            return true;
        }
    };

    void sujian_install_event_filter(QQuickItem* item, void* rust_item) {
        if (!item) return;
        auto* filter = new SujianEventFilter(item, item, rust_item);
        item->installEventFilter(filter);
        item->setFlag(QQuickItem::ItemHasContents, true);
        item->setFlag(QQuickItem::ItemAcceptsInputMethod, true);
        item->setAcceptedMouseButtons(Qt::NoButton);
#if QT_VERSION >= QT_VERSION_CHECK(6, 5, 0)
        item->setFocusPolicy(Qt::StrongFocus);
#endif
        QInputMethod* im = QGuiApplication::inputMethod();
        if (im) {
            im->update(Qt::ImEnabled);
        }
        const char* platform_str = filter->ime_adapter.platform_name();
        const QMetaObject* meta = item->metaObject();
        QStringList animation_signals;
        if (meta) {
            for (int i = 0; i < meta->methodCount(); ++i) {
                QMetaMethod method = meta->method(i);
                if (method.methodType() != QMetaMethod::Signal) continue;
                const QByteArray sig = method.methodSignature();
                if (sig.contains("visual") || sig.contains("transaction") || sig.contains("explicit_clear")) {
                    animation_signals << QString::fromLatin1(sig);
                }
            }
        }
        QByteArray qpa_platform = qEnvironmentVariable("QT_QPA_PLATFORM").toUtf8();
        QByteArray qt_im_module = qEnvironmentVariable("QT_IM_MODULE").toUtf8();
        QByteArray qt_im_modules = qEnvironmentVariable("QT_IM_MODULES").toUtf8();
        QByteArray qt_plugin_path = qEnvironmentVariable("QT_PLUGIN_PATH").toUtf8();
        qDebug("[sujian] install_event_filter: platform=%s, QT_QPA_PLATFORM=%s, QT_IM_MODULE=%s, "
               "QT_IM_MODULES=%s, QT_PLUGIN_PATH=%s, "
               "ItemAcceptsInputMethod=%d, QInputMethod=%p, hasActiveFocus=%d",
               platform_str,
               qpa_platform.constData(),
               qt_im_module.constData(),
               qt_im_modules.constData(),
               qt_plugin_path.constData(),
               item->flags().testFlag(QQuickItem::ItemAcceptsInputMethod),
               im,
               item->hasActiveFocus());
        qDebug("[sujian] SujianEditorItem metaObject animation signals: class=%s signals=%s",
               meta ? meta->className() : "<null>",
               animation_signals.join(QStringLiteral(",")).toUtf8().constData());
    }

    void sujian_focus_item(QQuickItem* item) {
        if (!item) return;
        item->forceActiveFocus(Qt::MouseFocusReason);
        QInputMethod* im = QGuiApplication::inputMethod();
        if (im) {
            im->update(Qt::ImEnabled | Qt::ImCursorRectangle | Qt::ImAnchorRectangle | Qt::ImSurroundingText | Qt::ImCursorPosition | Qt::ImCurrentSelection);
            im->show();
        }
        qDebug("[sujian] focus_item: hasActiveFocus=%d, ItemAcceptsInputMethod=%d",
               item->hasActiveFocus(),
               item->flags().testFlag(QQuickItem::ItemAcceptsInputMethod));
    }
}}

pub(crate) fn install_event_filter(item: *mut c_void, rust_item: *mut c_void) {
    // SAFETY: pointer from Qt scene graph/QML engine; valid while owning QQuickItem/node alive; GUI thread only; null-checked or guaranteed non-null by caller.
    cpp!(unsafe [item as "QQuickItem*", rust_item as "void*"] {
        sujian_install_event_filter(item, rust_item);
    });
}

pub(crate) fn focus_item(item: *mut c_void) {
    // SAFETY: pointer from Qt scene graph/QML engine; valid while owning QQuickItem/node alive; GUI thread only; null-checked or guaranteed non-null by caller.
    cpp!(unsafe [item as "QQuickItem*"] {
        sujian_focus_item(item);
    });
}

/// Connect a render-thread frame-end signal to an item-context queued GUI-thread callback.
///
/// # Safety
/// `window_ptr`, `item_context_ptr`, and `rust_item_ptr` must refer to live objects for the
/// duration of the connection. The context QObject must own the Rust item's lifetime.
pub(crate) unsafe fn connect_after_frame_end_queued(
    window_ptr: *mut c_void,
    item_context_ptr: *mut c_void,
    rust_item_ptr: *mut c_void,
    window_generation: u64,
) -> *mut c_void {
    // SAFETY: The caller guarantees live QQuickWindow/QObject/Rust item pointers above.
    cpp!(unsafe [
        window_ptr as "QQuickWindow*",
        item_context_ptr as "QObject*",
        rust_item_ptr as "void*",
        window_generation as "unsigned long long"
    ] -> *mut c_void as "void*" {
        return sujian_connect_queued_frame_end(
            window_ptr, item_context_ptr, rust_item_ptr, window_generation);
    })
}

/// Disconnect and release a handle returned by `connect_after_frame_end_queued`.
///
/// # Safety
/// `connection_ptr` must be null or an opaque handle returned by that function, and this
/// function must be called at most once for each non-null handle.
pub(crate) unsafe fn disconnect_after_frame_end_queued(connection_ptr: *mut c_void) {
    // SAFETY: The caller guarantees this is the owned handle returned by the connect wrapper.
    cpp!(unsafe [connection_ptr as "void*"] {
        sujian_disconnect_queued_frame_end(connection_ptr);
    });
}

#[no_mangle]
extern "C" fn sujian_record_pointer_window_activity(
    rust_item: *mut c_void,
    kind: i32,
    window_x: f64,
    window_y: f64,
    editor_x: f64,
    editor_y: f64,
    button: i32,
    buttons: i32,
    modifiers: i32,
    inside_editor: bool,
    active_focus: bool,
    qt_timestamp: u64,
    wheel_pixel_x: i32,
    wheel_pixel_y: i32,
    wheel_angle_x: i32,
    wheel_angle_y: i32,
) {
    if rust_item.is_null() {
        return;
    }
    let _ = std::panic::catch_unwind(move || {
        // SAFETY: The C++ event filter is a child of this QQuickItem, is removed when its
        // QQuickWindow changes, and calls this function only on the GUI thread while the item lives.
        let item = unsafe { &mut *(rust_item as *mut SujianEditorItem) };
        item.record_pointer_window_activity(
            kind,
            window_x,
            window_y,
            editor_x,
            editor_y,
            button,
            buttons,
            modifiers,
            inside_editor,
            active_focus,
            qt_timestamp,
            wheel_pixel_x,
            wheel_pixel_y,
            wheel_angle_x,
            wheel_angle_y,
        );
    });
}

#[no_mangle]
extern "C" fn sujian_flush_pointer_moves(rust_item: *mut c_void) {
    if rust_item.is_null() {
        return;
    }
    let _ = std::panic::catch_unwind(move || {
        // SAFETY: The timer is owned by the event filter, which is a child of the item and
        // runs this callback only on the GUI thread while both are alive.
        let item = unsafe { &mut *(rust_item as *mut SujianEditorItem) };
        item.flush_pointer_move_activity();
    });
}

#[no_mangle]
extern "C" fn sujian_finish_pointer_sequence(rust_item: *mut c_void) {
    if rust_item.is_null() {
        return;
    }
    let _ = std::panic::catch_unwind(move || {
        // SAFETY: The timer is owned by the event filter, which is a child of the item and
        // runs this callback only on the GUI thread while both are alive.
        let item = unsafe { &mut *(rust_item as *mut SujianEditorItem) };
        item.finish_pointer_sequence();
    });
}
