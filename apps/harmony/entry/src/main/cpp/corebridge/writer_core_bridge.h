// 素笺 Core C ABI —— HarmonyOS 桥接声明。
// 由 tools/bridge_codegen 从 Rust C ABI 导出签名生成；不要手工修改。
// 重新生成：
//   cargo run --manifest-path tools/bridge_codegen/Cargo.toml -- --repo .
//
// 所有权：返回 char* 的函数由 Core 分配，调用方必须用 writer_core_free_string 释放。

#ifndef WRITER_CORE_BRIDGE_H
#define WRITER_CORE_BRIDGE_H

#include <cstdint>

#ifdef __cplusplus
extern "C" {
#endif
// ── core/writer_core/src/ffi/annotation_ops.rs ──
// Dispatch one typed annotation call from the Harmony NAPI bridge.
//
// Safety:
// Both arguments must be valid null-terminated UTF-8 strings.
char* writer_core_annotation_call(const char* operation, const char* args_json);

// ── platform/rust/harmony/src/diagnostics.rs ──
// C-ABI: flush barrier — 阻塞直到前序日志落盘。
//
// 返回码:
//
// - `0` 成功
// - `-1` flush 失败（writer 死亡超时或写盘失败）
//
// Safety:
//
// 无指针参数，安全调用。
int32_t writer_core_flush_diagnostics(void);

// ── core/writer_core/src/ffi/app_state_ops.rs ──
// Get the current app state (projects, recent edits).
//
// Safety:
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_get_app_state(void);
// Safety:
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_get_recent_edits(void);

// ── platform/rust/harmony/src/diagnostics.rs ──
// C-ABI: 上报一条结构化诊断事件。
//
// 参数:
//
// - `payload`: NUL-terminated UTF-8 C 字符串，JSON 对象
// `{ level, origin, event, target, message?, fields: [{ key, value }] }`。
// `level` / `origin` 使用 Rust enum 的变体名（`Error` / `Info` / `App` 等），
// `message` 可缺省。
//
// 返回码:
//
// - `0` 成功
// - `-1` 空指针
// - `-2` 无效 UTF-8
// - `-3` JSON 反序列化失败
// - `-4` Core 记录事件失败（上游返回 `WriterError`；当前实现不会触发，
// 保留以便端侧不把失败静默当成已上报）
//
// 脱敏与落盘由 `writer_diagnostics` 内部统一处理，本层不做第二套日志后端。
//
// Safety:
//
// 调用方必须保证非 null 参数指向有效的 NUL-terminated UTF-8 C 字符串；
// 空指针在 `c_str_to_rust_coded` 内被检查并返回 `-1`。
int32_t writer_core_record_diagnostic_event_json(const char* payload);

// ── core/writer_core/src/ffi/app_state_ops.rs ──
// Resolve the project and volume that contain a given chapter.
// This replaces the ArkTS-side tree traversal in NativeWriterCoreBridge.
//
// Safety:
// `chapter_id` must be a valid null-terminated UTF-8 C string.
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_resolve_chapter_location(const char* chapter_id);
// Resolve the project that contains a given volume.
// This replaces the ArkTS-side tree traversal for volumeId -> projectId.
//
// Safety:
// `volume_id` must be a valid null-terminated UTF-8 C string.
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_resolve_volume_location(const char* volume_id);

// ── core/writer_core/src/ffi/correction_ops.rs ──
// Safety:
// `project_id` and `entry` must be valid null-terminated UTF-8 C strings.
// Returns a caller-owned JSON C string; free it with `writer_core_free_string`.
char* writer_core_add_correction_dictionary_entry(const char* project_id, const char* entry);
// Safety:
// `project_id`, `entry`, and `kind` must be valid null-terminated UTF-8 C
// strings. Returns a caller-owned JSON C string.
char* writer_core_add_correction_dictionary_entry_with_kind(const char* project_id, const char* entry, const char* kind);
// Safety:
// `project_id`, `chapter_id`, `original`, and `replacement` must be valid
// null-terminated UTF-8 C strings. Returns a caller-owned JSON C string; free
// it with `writer_core_free_string`.
char* writer_core_apply_correction(uint64_t session_id, const char* project_id, const char* chapter_id, uint64_t text_revision, uint32_t start_byte, uint32_t end_byte, const char* original, const char* replacement);
// Safety:
// `project_id`, `chapter_id`, and `edits_json` must be valid null-terminated
// UTF-8 C strings. Returns a caller-owned JSON C string.
char* writer_core_apply_correction_edits(uint64_t session_id, const char* project_id, const char* chapter_id, uint64_t text_revision, uint64_t base_revision, const char* edits_json);
// Safety:
// `project_id` and `chapter_id` must be valid null-terminated UTF-8 C strings.
// Returns a caller-owned JSON C string; free it with `writer_core_free_string`.
char* writer_core_check_correction_chapter(uint64_t session_id, const char* project_id, const char* chapter_id, uint64_t text_revision);
// Applies the editor transaction's real change ranges. `edits_json` is a JSON
// array of `[oldStart, oldEnd, newStart, newEnd]` UTF-8 byte ranges.
//
// Safety:
// `project_id`, `chapter_id`, `text`, and `edits_json` must be valid
// null-terminated UTF-8 C strings. Returns a caller-owned JSON C string;
// free it with `writer_core_free_string`.
char* writer_core_check_correction_edits(uint64_t session_id, const char* project_id, const char* chapter_id, uint64_t text_revision, uint64_t base_revision, const char* text, const char* edits_json);
// Safety:
// `project_id` and `chapter_id` must be valid null-terminated UTF-8 C strings.
// Returns a caller-owned JSON C string; free it with `writer_core_free_string`.
char* writer_core_check_correction_segment(uint64_t session_id, const char* project_id, const char* chapter_id, uint64_t text_revision, uint32_t start_byte, uint32_t end_byte);
// Safety:
// `project_id` and `chapter_id` must be valid null-terminated UTF-8 C strings.
// Returns a caller-owned JSON C string; free it with `writer_core_free_string`.
char* writer_core_get_correction_chapter_snapshot(uint64_t session_id, const char* project_id, const char* chapter_id, uint64_t text_revision);
// Safety:
// `project_id` must be a valid null-terminated UTF-8 C string.
// Returns a caller-owned JSON C string.
char* writer_core_get_correction_dictionary_entries(const char* project_id);
// Safety:
// `path` must be a valid null-terminated UTF-8 C string.
// Returns a caller-owned JSON C string; free it with `writer_core_free_string`.
char* writer_core_get_correction_model_path_status(const char* path);
// Returns the current Core-owned proofreading resource status as JSON.
// The returned string is caller-owned and must be freed with `writer_core_free_string`.
char* writer_core_get_correction_resource_status(void);
// Safety:
// All string arguments must be valid null-terminated UTF-8 C strings.
// Returns a caller-owned JSON C string; free it with `writer_core_free_string`.
char* writer_core_ignore_correction(const char* project_id, const char* chapter_id, const char* rule_id, const char* original, const char* scope, uint64_t text_revision, uint32_t start_byte, uint32_t end_byte);

// ── platform/rust/harmony/src/init.rs ──
// 启动 HarmonyOS 的标准级日志，不读取旧 LocalSettings 日志开关。
//
// 由 NAPI 的 `NativeInitDiagnostics` 在 Ability 首批事件前调用；目录、设备、版本和地区
// 仍用于日志与归档元数据。`app_data_root` 保留在 ABI 中并校验，与日志配置无关。
//
// 返回 `0` 表示成功，`-1` 表示参数为空，`-2` 表示参数含无效 UTF-8。
//
// Safety:
//
// 调用方必须保证非 null 参数指向有效的 NUL-terminated UTF-8 C 字符串。
int32_t writer_core_init_diagnostics(const char* log_dir, const char* app_data_root, const char* device_id, const char* app_version, const char* build_key, const char* locale, const char* timezone);
// Harmony 专用 C-ABI 初始化入口。
//
// 由 NAPI 桥接层调用，把目录/设备/版本/locale/timezone 等信息从 ArkTS 传进 Rust，
// 构造 Harmony `PlatformServices`（含 `SyncTransportFactory`），再通过
// `writer_core_init_with_services` 初始化同一份全局 `APP_SERVICE`。
//
// 与 `writer_core_init` 的区别：本入口注入 `PlatformServices`（含同步传输工厂），
// 让 Harmony 平台具备 GitHub 同步能力。`writer_core_init` 仍保留供不带同步的
// 简单初始化场景使用。
//
// 参数:
//
// 所有 `*const c_char` 参数均为 NUL-terminated UTF-8 C 字符串。`app_data_root`
// 为 null 或空串时返回 `-5`（非法路径），不做隐式 cwd 兜底。
// `files_dir` 为 null / 空串时回退到 `app_data_root`（两者本应指向同一 WriterCore 数据根）；
// `cache_dir` 为 null / 空串时回退到 `app_data_root`。`device_id` / `app_version` /
// `locale` / `timezone` 为 null 时使用空字符串。
// `is_connected` 和 `is_metered` 来自 ArkTS 网络状态查询，是三态：
// - `1` = 在线 / 计费
// - `0` = 离线 / 非计费
// - `-1` = 未知（查询失败）
//
// 连通性为未知时不注入伪造的在线状态，`network_state` 记为 `None`。
//
// 返回码:
//
// - `0`  成功
// - `-1` `app_data_root` 为 null
// - `-2` 任一参数含无效 UTF-8
// - `-4` bootstrap 失败
// - `-5` `app_data_root` 为空串（非法路径）
// - `-6` 安全存储目录创建等本地初始化失败（不回落明文凭据路径；
// HUKS 可用性不在启动时探测，安全能力故障在凭证操作时明确返回）
//
// Safety:
//
// 调用方必须保证非 null 参数指向有效的 NUL-terminated UTF-8 C 字符串。
int32_t writer_core_init_harmony(const char* app_data_root, const char* files_dir, const char* cache_dir, const char* device_id, const char* app_version, const char* locale, const char* timezone, int32_t is_connected, int32_t is_metered);

// ── core/writer_core/src/ffi/correction_ops.rs ──
// Safety:
// `project_id` must be a valid null-terminated UTF-8 C string.
// Returns a caller-owned JSON C string; free it with `writer_core_free_string`.
char* writer_core_list_correction_ignores(const char* project_id);
// Safety:
// All string arguments must be valid null-terminated UTF-8 C strings.
// Returns a caller-owned JSON C string; free it with `writer_core_free_string`.
char* writer_core_remove_correction_ignore(const char* project_id, const char* scope, const char* rule_id, const char* original);
// Safety:
// `project_id`, `chapter_id`, and `text` must be valid null-terminated UTF-8
// C strings. Returns a caller-owned JSON C string.
char* writer_core_scan_correction_pending(uint64_t session_id, const char* project_id, const char* chapter_id, uint64_t text_revision, const char* text);
// Safety:
// `path` must be a valid null-terminated UTF-8 C string.
// Returns a caller-owned JSON C string; free it with `writer_core_free_string`.
char* writer_core_set_correction_model_path(const char* path);

// ── core/writer_core/src/ffi/editor_conflict.rs ──
// JSON 入口：字段 projectId/volumeId/chapterId/baseContent/coreContent/nativeContent/
// coreVersion/localVersion/coreSessionId/localSessionId/detail。
//
// Safety:
// `payload` must be a valid null-terminated UTF-8 JSON string.
char* writer_core_write_editor_conflict_material_json(const char* payload);

// ── core/writer_core/src/ffi/editor_session_ops.rs ──
// Safety:
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_editor_session_begin_composition(uint64_t session_id, uint32_t replace_start, uint32_t replace_end_exclusive, uint64_t expected_revision);
// Safety:
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_editor_session_cancel_composition(uint64_t session_id, uint64_t composition_session_id, uint64_t composition_generation, uint64_t expected_revision);
// Safety:
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_editor_session_close(uint64_t session_id);
// Safety:
// `replacement_text` and `cause` must be valid null-terminated UTF-8 C strings.
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_editor_session_commit_text(uint64_t session_id, uint32_t byte_start, uint32_t byte_end_exclusive, const char* replacement_text, uint32_t resulting_selection_anchor, uint32_t resulting_selection_head, uint64_t composition_session_id, uint64_t composition_base_revision, uint64_t composition_generation, const char* cause, uint64_t expected_revision);
// Safety:
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_editor_session_composition_delete_grapheme_backward(uint64_t session_id, uint64_t composition_session_id, uint64_t composition_generation, uint64_t expected_revision);
// Safety:
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_editor_session_composition_delete_grapheme_forward(uint64_t session_id, uint64_t composition_session_id, uint64_t composition_generation, uint64_t expected_revision);
// Safety:
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_editor_session_composition_move_grapheme_left(uint64_t session_id, uint64_t composition_session_id, uint64_t composition_generation, uint64_t expected_revision);
// Safety:
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_editor_session_composition_move_grapheme_right(uint64_t session_id, uint64_t composition_session_id, uint64_t composition_generation, uint64_t expected_revision);
// Safety:
// `target_id` and `initial_text` must be valid null-terminated UTF-8 C strings.
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_editor_session_create(const char* target_id, const char* initial_text, uint32_t initial_cursor_byte_offset);
// Safety:
// `cause` must be a valid null-terminated UTF-8 C string.
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_editor_session_delete(uint64_t session_id, uint32_t byte_start, uint32_t byte_end_exclusive, const char* cause, uint64_t expected_revision);
// Safety:
// `cause` must be a valid null-terminated UTF-8 C string.
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_editor_session_delete_surrounding(uint64_t session_id, uint32_t before_byte_start, uint32_t before_byte_end_exclusive, uint32_t after_byte_start, uint32_t after_byte_end_exclusive, const char* cause, uint64_t expected_revision);
// Safety:
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_editor_session_finish_composition(uint64_t session_id, uint64_t composition_session_id, uint64_t composition_generation, uint64_t expected_revision);
// Safety:
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_editor_session_get_revision(uint64_t session_id);
// Safety:
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_editor_session_get_text(uint64_t session_id);
// Safety:
// `text` and `cause` must be valid null-terminated UTF-8 C strings.
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_editor_session_insert(uint64_t session_id, uint32_t byte_offset, const char* text, const char* cause, uint64_t expected_revision);
// 606: 返回严格在 `byte_offset` 之后的最近 grapheme cluster 边界（UTF-8 byte offset）。:
//
// 平台端 SujianEditor 的 Right/Delete 通过此函数确定光标移动目标，
// 不再自己用 UTF-16 ±1 猜字符边界（避免切进组合附加符 / ZWJ emoji）。
//
// Safety:
// `session_id` 是先前由 `writer_core_editor_session_create` 返回的有效会话 ID。
// `byte_offset` 是当前正文内的 UTF-8 byte offset（0..=len_bytes）。
// 不存在的 session 返回 `byte_offset` 本身（Core `with_session_in_registry` 的 fallback）。
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_editor_session_next_grapheme_boundary(uint64_t session_id, uint32_t byte_offset);
// 606: 返回严格在 `byte_offset` 之前的最近 grapheme cluster 边界（UTF-8 byte offset）。:
//
// 平台端 SujianEditor 的 Left/Backspace 通过此函数确定光标移动目标，
// 不再自己用 UTF-16 ±1 猜字符边界（避免切进组合附加符 / ZWJ emoji）。
//
// Safety:
// `session_id` 是先前由 `writer_core_editor_session_create` 返回的有效会话 ID。
// `byte_offset` 是当前正文内的 UTF-8 byte offset（0..=len_bytes）。
// 不存在的 session 返回 `byte_offset` 本身（Core `with_session_in_registry` 的 fallback）。
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_editor_session_previous_grapheme_boundary(uint64_t session_id, uint32_t byte_offset);
// Safety:
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_editor_session_redo(uint64_t session_id, uint64_t expected_revision);
// Safety:
// `replacement_text`, `original_text` and `cause` must be valid null-terminated UTF-8 C strings.
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_editor_session_replace(uint64_t session_id, uint32_t byte_start, uint32_t byte_end_exclusive, const char* replacement_text, const char* original_text, const char* cause, uint64_t expected_revision);
// Safety:
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_editor_session_set_selection(uint64_t session_id, uint32_t anchor_byte_offset, uint32_t head_byte_offset, uint64_t expected_revision);
// Safety:
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_editor_session_snapshot(uint64_t session_id);
// Safety:
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_editor_session_undo(uint64_t session_id, uint64_t expected_revision);
// Safety:
// `new_preedit_text` must be a valid null-terminated UTF-8 C string.
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_editor_session_update_composition(uint64_t session_id, uint64_t composition_session_id, uint64_t composition_generation, const char* new_preedit_text, uint32_t new_preedit_cursor_offset, uint64_t expected_revision);

// ── core/writer_core/src/ffi/handdrawn_ops.rs ──
// Toggle one-shot stroke animation in UI icons; explicit previews still work.
//
// Safety:
// Non-null pointers must be live NUL-terminated UTF-8 strings. Free the result
// with `writer_core_free_string`.
char* writer_core_handdrawn_theme_animation_json(const char* root, bool enabled);
// Toggle custom resources without discarding the installed package.
//
// Safety:
// Non-null pointers must be live NUL-terminated UTF-8 strings. Free the result
// with `writer_core_free_string`.
char* writer_core_handdrawn_theme_enable_json(const char* root, bool enabled);
// Sample the cached resource. Negative `time_ms` requests the final static frame.
//
// Safety:
// Non-null pointers must be live NUL-terminated UTF-8 strings. Free the result
// with `writer_core_free_string`.
char* writer_core_handdrawn_theme_frame_json(const char* root, const char* id, double time_ms, bool preview);
// Validate and commit a sandbox copy of the picked handdrawn package.
//
// Safety:
// Non-null pointers must be live NUL-terminated UTF-8 strings. Free the result
// with `writer_core_free_string`.
char* writer_core_handdrawn_theme_import_json(const char* root, const char* source);
// Remove the installed package and restore native icons.
//
// Safety:
// Non-null pointers must be live NUL-terminated UTF-8 strings. Free the result
// with `writer_core_free_string`.
char* writer_core_handdrawn_theme_reset_json(const char* root);
// Read the current device's handdrawn resource selection.
//
// Safety:
// Non-null pointers must be live NUL-terminated UTF-8 strings. Free the result
// with `writer_core_free_string`.
char* writer_core_handdrawn_theme_state_json(const char* root);

// ── core/writer_core/src/ffi/handwriting_ops.rs ──
// Check whether a registered sandbox font has a playable SJHW table.
//
// Safety:
// Non-null pointers point to live NUL-terminated UTF-8 strings for this call.
// The caller frees the result using `writer_core_free_string`.
char* writer_core_handwriting_font_available_json(const char* path, const char* family);
// Read a single glyph's sampled SJHW reveal, or null for native static rendering.
// Called from the Node-API worker pool; it does not depend on an editor session.
//
// Safety:
// Non-null pointers point to live NUL-terminated UTF-8 strings for this call.
// The caller frees the result using `writer_core_free_string`.
char* writer_core_handwriting_reveal_json(const char* path, const char* family, uint32_t scalar);

// ── core/writer_core/src/ffi/mod.rs ──
// Safety:
// `text` must be a valid null-terminated UTF-8 C string.
// Thread-safe: reads the shared `WriterAppService`; no global lock is taken.
// Returns word count on success, -2 on invalid UTF-8, -3 when the service is
// not initialized.
int32_t writer_core_calculate_word_count(const char* text);
// Safety:
// `ptr` must have been returned by a `writer_core_*` function that returns `*mut c_char`.
void writer_core_free_string(char* ptr);
// Safety:
// Returns a caller-owned C string. Free with `writer_core_free_string`.
// Thread-safe: only touches the dedicated `LAST_ERROR` mutex.
char* writer_core_get_last_error(void);
// Safety:
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_get_load_status(void);
// Safety:
// `path` must be a valid null-terminated UTF-8 C string.
//
// Return codes:
// 0  = success
// -1  = null pointer
// -2  = invalid UTF-8
// -3  = mutex poisoned
// -4  = bootstrap failed
int32_t writer_core_init(const char* path);
// Safety:
// Thread-safe: reads the shared `WriterAppService`; no global lock is taken.
// Returns 1 if AI is available, 0 if unavailable or on error.
int32_t writer_core_is_ai_available(void);
// 用平台查询到的当前网络状态更新全局 `WriterAppService`。
//
// `is_connected` / `is_metered` 为三态：`1` = 是，`0` = 否，`-1` = 未知。
// 连通性未知时清除 `network_state`，不保留伪造的在线状态。
//
// 由平台端在系统网络事件或同步操作前调用，避免 Core 永远沿用启动时的旧快照。
//
// Safety:
// 本函数不访问调用方内存，只更新全局 `WriterAppService` 的内部状态；可从任意线程调用。
//
// 返回码:
//
// - `0` 成功
// - `-3` 服务未初始化或锁中毒
int32_t writer_core_update_network_state(int32_t is_connected, int32_t is_metered);

// ── core/writer_core/src/ffi/project_ops.rs ──
// Safety:
// `project_id`, `volume_id`, and `chapter_id` must be valid null-terminated UTF-8 C strings.
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_clear_chapter(const char* project_id, const char* volume_id, const char* chapter_id);
// 完整版本 CAS 的章节清空。
//
// Safety:
// All string arguments must be valid null-terminated UTF-8 C strings.
char* writer_core_clear_chapter_versioned(const char* project_id, const char* volume_id, const char* chapter_id, const char* expected_generation, int64_t expected_revision, const char* expected_sha256, const char* base_content);
// Safety:
// `project_id`, `volume_id`, and `name` must be valid null-terminated UTF-8 C strings.
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_create_chapter(const char* project_id, const char* volume_id, const char* name);
// Safety:
// `name` must be a valid null-terminated UTF-8 C string.
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_create_project(const char* name);
// Safety:
// `project_id` and `name` must be valid null-terminated UTF-8 C strings.
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_create_volume(const char* project_id, const char* name);
// Safety:
// `project_id`, `volume_id`, and `chapter_id` must be valid null-terminated UTF-8 C strings.
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_delete_chapter(const char* project_id, const char* volume_id, const char* chapter_id);
// Safety:
// `project_id` must be a valid null-terminated UTF-8 C string.
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_delete_project(const char* project_id);
// Safety:
// `project_id` and `volume_id` must be valid null-terminated UTF-8 C strings.
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_delete_volume(const char* project_id, const char* volume_id);
// Safety:
// `project_id` must be a valid null-terminated UTF-8 C string.
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_get_project_stats(const char* project_id);
// Safety:
// `project_id` must be a valid null-terminated UTF-8 C string.
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_get_project_tree(const char* project_id);
// Safety:
// `project_id` and `volume_id` must be valid null-terminated UTF-8 C strings.
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_list_chapters(const char* project_id, const char* volume_id);
// Safety:
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_list_projects(void);
// Safety:
// `project_id` must be a valid null-terminated UTF-8 C string.
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_list_volumes(const char* project_id);
// Safety:
// `project_id`, `volume_id`, and `chapter_id` must be valid null-terminated UTF-8 C strings.
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_open_chapter(const char* project_id, const char* volume_id, const char* chapter_id);
// Reads the persisted chapter version without serializing the body.
//
// Safety:
// `project_id`, `volume_id`, and `chapter_id` must be valid null-terminated UTF-8 C strings.
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_read_chapter_version(const char* project_id, const char* volume_id, const char* chapter_id);
// Safety:
// `project_id`, `volume_id`, `chapter_id`, and `new_name` must be valid null-terminated UTF-8 C strings.
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_rename_chapter(const char* project_id, const char* volume_id, const char* chapter_id, const char* new_name);
// Safety:
// `project_id` and `new_name` must be valid null-terminated UTF-8 C strings.
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_rename_project(const char* project_id, const char* new_name);
// Safety:
// `project_id`, `volume_id`, and `new_name` must be valid null-terminated UTF-8 C strings.
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_rename_volume(const char* project_id, const char* volume_id, const char* new_name);
// Safety:
// `project_id`, `volume_id`, and `ordered_ids_json` must be valid null-terminated UTF-8 C strings.
// `ordered_ids_json` must contain a valid JSON array of chapter ID strings.
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_reorder_chapters(const char* project_id, const char* volume_id, const char* ordered_ids_json);
// Safety:
// `project_id` and `ordered_ids_json` must be valid null-terminated UTF-8 C strings.
// `ordered_ids_json` must contain a valid JSON array of volume ID strings.
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_reorder_volumes(const char* project_id, const char* ordered_ids_json);
// Safety:
// `project_id`, `volume_id`, `chapter_id`, and `content` must be valid null-terminated UTF-8 C strings.
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_save_chapter(const char* project_id, const char* volume_id, const char* chapter_id, const char* content);
// 完整版本 CAS 的章节保存（Harmony/Windows 共用）。
//
// `expected_generation`、`expected_revision`、`expected_sha256` 必须来自
// 最近一次 open/save receipt；任一为空/负数都会被 Core 拒绝。
//
// Safety:
// All string arguments must be valid null-terminated UTF-8 C strings.
char* writer_core_save_chapter_versioned(const char* project_id, const char* volume_id, const char* chapter_id, const char* content, const char* expected_generation, int64_t expected_revision, const char* expected_sha256, const char* base_content, bool allow_empty_overwrite);
// JSON 入口：把多个字符串参数打包成一次异步 NAPI 调用，避免 ArkTS 主线程
// 直接执行 Rust I/O。字段：projectId/volumeId/chapterId/content/generation/
// revision/sha256/baseContent/allowEmptyOverwrite/clear，
// 以及证明批次二选一：`proofEventIds`（旧全局 pending map 路径）或
// `proofBatchJson`（Issue #1069：平台随快照冻结的 `ChapterProofProjection` 数组，
// 非空时正文与证明一次提交，且不产生需要平台确认的 draft ack）。
//
// Safety:
// `payload` must be a valid null-terminated UTF-8 JSON string.
char* writer_core_save_chapter_versioned_json(const char* payload);
// Issue #1054：带显式空覆盖意图的章节保存。
//
// 编辑器只有在“非空 Core 会话被用户的删除事务变为空”并记录精确
// sessionId/revision 意图后，才会传 `allow_empty_overwrite = true`。
// 普通 `writer_core_save_chapter` 仍固定传 false，保留 Core 对意外空覆盖的拒绝。
//
// Safety:
// `project_id`, `volume_id`, `chapter_id`, and `content` must be valid null-terminated UTF-8 C strings.
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_save_chapter_with_options(const char* project_id, const char* volume_id, const char* chapter_id, const char* content, bool allow_empty_overwrite);

// ── core/writer_core/src/ffi/search_ops.rs ──
// Safety:
// `action`, `object_id`, `scope`, `title`, `body` must be valid null-terminated UTF-8 C strings.
// Returns 1 on success, 0 on error.
int32_t writer_core_enqueue_search_update(const char* action, const char* object_id, const char* scope, const char* title, const char* body);
// Safety:
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_get_search_index_status(void);
// Safety:
// `query` and `scope` must be valid null-terminated UTF-8 C strings.
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_global_search(const char* query, const char* scope, uint32_t limit, const char* cursor);
// Safety:
// `query`, `scope`, optional `cursor` and optional `context_json` must be valid
// null-terminated UTF-8 C strings. Returns a caller-owned C string. Free with
// `writer_core_free_string`.
char* writer_core_global_search_page(const char* query, const char* scope, uint32_t limit, const char* cursor, const char* context_json);
// Safety:
// `project_id` may be null (rebuild all) or a valid null-terminated UTF-8 C string.
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_rebuild_search_index(const char* project_id);

// ── core/writer_core/src/ffi/settings_ops.rs ──
// 设置 UI 的数值范围（min/max/step），由 Core 统一提供。
//
// Safety:
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_get_local_settings_ranges(void);
// Safety:
// `project_id` must be a valid null-terminated UTF-8 string. Free the returned string with
// `writer_core_free_string`.
char* writer_core_get_project_daily_writing_goal(const char* project_id);
// Safety:
//
// This function does not take any pointer arguments, so there are no additional
// safety requirements beyond those inherent to FFI boundary calls.
char* writer_core_list_builtin_themes(void);
// Safety:
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_load_local_settings(void);
// Safety:
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_load_syncable_settings(void);
// Safety:
// `settings_json` must be a valid null-terminated UTF-8 C string containing valid JSON.
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_save_local_settings(const char* settings_json);
// Safety:
// `project_id` must be a valid null-terminated UTF-8 string. Free the returned string with
// `writer_core_free_string`.
char* writer_core_save_project_daily_writing_goal(const char* project_id, int32_t goal);
// Safety:
// `settings_json` must be a valid null-terminated UTF-8 C string containing valid JSON.
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_save_syncable_settings(const char* settings_json);

// ── core/writer_core/src/ffi/starmap_ops.rs ──
// Safety:
//
// The caller must ensure `starmap_id` and `edge_json` both point to valid,
// null-terminated C strings. Passing null pointers or invalid pointers is
// undefined behavior.
char* writer_core_add_starmap_edge(const char* starmap_id, const char* edge_json);
// Safety:
//
// The caller must ensure `starmap_id` and `embed_json` both point to valid,
// null-terminated C strings. Passing null pointers or invalid pointers is
// undefined behavior.
char* writer_core_add_starmap_embed(const char* starmap_id, const char* embed_json);
// Safety:
//
// The caller must ensure `starmap_id` and `node_json` both point to valid,
// null-terminated C strings. Passing null pointers or invalid pointers is
// undefined behavior.
char* writer_core_add_starmap_node(const char* starmap_id, const char* node_json, double x, double y);
// Safety:
//
// The caller must ensure all pointers point to valid, null-terminated C strings.
char* writer_core_add_starmap_node_reference(const char* starmap_id, const char* asset_id, double x, double y);
// Safety:
//
// The caller must ensure all pointers point to valid, null-terminated C strings.
char* writer_core_add_starmap_reference(const char* host_starmap_id, const char* target_starmap_id, double x, double y);
// Safety:
//
// The caller must ensure `starmap_id_ptr` points to a valid, null-terminated C string.
// Passing a null pointer or an invalid pointer is undefined behavior.
char* writer_core_close_starmap_store(const char* starmap_id_ptr);
// Safety:
//
// The caller must ensure all pointers point to valid, null-terminated C strings.
char* writer_core_copy_starmap_library_asset_json(const char* target_json, const char* scope_json, const char* title);
// Safety:
//
// The caller must ensure `json` points to a valid, null-terminated C string.
// Passing a null pointer or an invalid pointer is undefined behavior.
char* writer_core_create_cross_canvas_edge(const char* json);
// Safety:
//
// The caller must ensure `title` and `description` point to valid, null-terminated C strings.
// Passing null pointers or invalid pointers is undefined behavior.
char* writer_core_create_starmap(const char* title, const char* description);
// Safety:
//
// The caller must ensure `host_starmap_id`, `title`, and `position_json` all point to
// valid, null-terminated C strings. Passing null pointers or invalid pointers is
// undefined behavior.
char* writer_core_create_starmap_child_embed(const char* host_starmap_id, const char* title, const char* position_json);
// Safety:
//
// The caller must ensure all pointers point to valid, null-terminated C strings.
char* writer_core_create_starmap_library_folder_json(const char* scope_json, const char* parent_folder_id, const char* name);
// Safety:
//
// The caller must ensure `starmap_id` points to a valid, null-terminated C string.
// Passing a null pointer or an invalid pointer is undefined behavior.
char* writer_core_delete_starmap(const char* starmap_id);
// Safety:
//
// The caller must ensure `target_json` points to a valid, null-terminated C string.
char* writer_core_delete_starmap_library_asset_json(const char* target_json);
// Safety:
//
// The caller must ensure all pointers point to valid, null-terminated C strings.
char* writer_core_detach_starmap_node_instance_json(const char* starmap_id, const char* instance_id);
// Safety:
//
// The caller must ensure `json` points to a valid, null-terminated C string.
// Passing a null pointer or an invalid pointer is undefined behavior.
char* writer_core_enter_starmap_embed(const char* json);
// Safety:
//
// The caller must ensure `json` points to a valid, null-terminated C string.
// Passing a null pointer or an invalid pointer is undefined behavior.
char* writer_core_enter_starmap_portal(const char* json);
// Safety:
//
// The caller must ensure `json` points to a valid, null-terminated C string.
// Passing a null pointer or an invalid pointer is undefined behavior.
char* writer_core_exit_starmap_canvas(const char* json);
// Safety:
//
// This function does not take any pointer arguments, so there are no additional
// safety requirements beyond those inherent to FFI boundary calls.
char* writer_core_flush_all_starmap_stores(void);
// Safety:
//
// The caller must ensure `starmap_id_ptr` points to a valid, null-terminated C string.
// Passing a null pointer or an invalid pointer is undefined behavior.
char* writer_core_flush_starmap_store(const char* starmap_id_ptr);
// Safety:
//
// The caller must ensure `starmap_id` points to a valid, null-terminated C string.
// Passing a null pointer or an invalid pointer is undefined behavior.
char* writer_core_get_starmap(const char* starmap_id);
// Safety:
//
// The caller must ensure `starmap_id` points to a valid, null-terminated C string.
// Passing a null pointer or an invalid pointer is undefined behavior.
char* writer_core_get_starmap_graph(const char* starmap_id);
// Safety:
//
// The caller must ensure `json` points to a valid, null-terminated C string.
// Passing a null pointer or an invalid pointer is undefined behavior.
char* writer_core_jump_starmap_ancestor(const char* json);
// Safety:
//
// This function does not take any pointer arguments, so there are no additional
// safety requirements beyond those inherent to FFI boundary calls.
char* writer_core_list_root_starmaps(void);
// Safety:
//
// The caller must ensure `target_json` points to a valid, null-terminated C string.
char* writer_core_list_starmap_asset_references_json(const char* target_json);
// Safety:
//
// The caller must ensure `json` points to a valid, null-terminated C string.
// Passing a null pointer or an invalid pointer is undefined behavior.
char* writer_core_list_starmap_connections(const char* json);
// Safety:
//
// The caller must ensure `scope_json` points to a valid, null-terminated C string.
char* writer_core_list_starmap_library_for_reuse_json(const char* scope_json);
// Safety:
//
// The caller must ensure `scope_json` points to a valid, null-terminated C string.
char* writer_core_list_starmap_library_json(const char* scope_json);
// Safety:
//
// This function does not take any pointer arguments, so there are no additional
// safety requirements beyond those inherent to FFI boundary calls.
char* writer_core_list_starmaps(void);
// Safety:
//
// The caller must ensure `project_id` points to a valid, null-terminated C string.
// Passing a null pointer or an invalid pointer is undefined behavior.
char* writer_core_list_starmaps_for_project(const char* project_id);
// Safety:
//
// The caller must ensure all pointers point to valid, null-terminated C strings.
char* writer_core_move_starmap_library_entry_json(const char* entry_id, const char* scope_json, const char* parent_folder_id);
// Safety:
//
// The caller must ensure `starmap_id`, `node_id`, `position_json`, and
// `expected_instance_revision` all point to valid, null-terminated C strings
// (or `expected_instance_revision` may be null to skip the revision check).
// Passing invalid pointers is undefined behavior.
char* writer_core_move_starmap_node(const char* starmap_id, const char* node_id, const char* position_json, const char* expected_instance_revision);
// Safety:
//
// The caller must ensure `json` points to a valid, null-terminated C string.
// Passing a null pointer or an invalid pointer is undefined behavior.
char* writer_core_plan_cross_layer_connection(const char* json);
// Safety:
//
// The caller must ensure `target_json` points to a valid, null-terminated C string.
char* writer_core_release_starmap_library_asset_json(const char* target_json);
// Safety:
//
// The caller must ensure all pointers point to valid, null-terminated C strings.
char* writer_core_remove_starmap_instance(const char* starmap_id, const char* instance_id, bool is_embed);
// Safety:
//
// The caller must ensure both `starmap_id` and `new_title` point to valid,
// null-terminated C strings. Passing null pointers or invalid pointers is undefined behavior.
char* writer_core_rename_starmap(const char* starmap_id, const char* new_title);
// Safety:
//
// The caller must ensure `json` points to a valid, null-terminated C string.
// Passing a null pointer or an invalid pointer is undefined behavior.
char* writer_core_resolve_starmap_navigation(const char* json);
// Safety:
//
// The caller must ensure `root_starmap_id` and `segments_json` both point to valid,
// null-terminated C strings. Passing null pointers or invalid pointers is
// undefined behavior.
char* writer_core_resolve_starmap_path(const char* root_starmap_id, const char* segments_json);
// Route the edges of one visible star map in logical canvas coordinates.
//
// Safety:
//
// `json` must point to a valid, null-terminated UTF-8 string.
char* writer_core_route_starmap_edges(const char* json);
// Safety:
//
// The caller must ensure `target_json` points to a valid, null-terminated C string.
char* writer_core_show_starmap_library_asset_json(const char* target_json);
// Safety:
//
// Each argument must point to a valid, null-terminated C string.
char* writer_core_starmap_object_exists(const char* starmap_id, const char* kind, const char* object_id);
// Safety:
//
// The caller must ensure `starmap_id`, `instance_id`, and `patch_json` all point to
// valid, null-terminated C strings. Passing null pointers or invalid pointers is
// undefined behavior.
char* writer_core_update_starmap_embed(const char* starmap_id, const char* instance_id, const char* patch_json);
// Safety:
//
// The caller must ensure `starmap_id`, `node_id`, and `patch_json` all point to
// valid, null-terminated C strings. Passing null pointers or invalid pointers is
// undefined behavior.
char* writer_core_update_starmap_node(const char* starmap_id, const char* node_id, const char* patch_json);
// Safety:
//
// The caller must ensure `starmap_id`, `node_id`, and `patch_json` all point to
// valid, null-terminated C strings. Passing null pointers or invalid pointers is
// undefined behavior.
char* writer_core_update_starmap_node_definition(const char* starmap_id, const char* node_id, const char* patch_json);

// ── core/writer_core/src/ffi/sync_ops.rs ──
// 提交单个附近设备对象；Core 完成版本判断、冲突保存及 live 落盘。
//
// Safety:
// `request_json` 必须指向以 NUL 结尾的 UTF-8 字符串；返回字符串由调用方释放。
char* writer_core_commit_peer_object_json(const char* request_json);
// ACK 后更新附近设备共同基线。不会修改 Git 同步的 `known_files`。
//
// Safety:
// `request_json` 必须指向以 NUL 结尾的 UTF-8 字符串；返回字符串由调用方释放。
char* writer_core_confirm_peer_agreement_json(const char* request_json);
// Safety:
// `platform` and `device_class` must be valid null-terminated UTF-8 C strings.
char* writer_core_ensure_device_info(const char* platform, const char* device_class);
// 全量同步诊断 C ABI— 只测一次仓库、分支、token。
//
// 改走 `with_app_service` 唯一 pipeline。
//
// Safety:
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_full_sync_diagnostics(void);
// 全量同步 dry-run C ABI。
//
// 改走 `with_app_service` 唯一 pipeline，
// 经 `WriterAppService::perform_full_sync_dry_run` →
// `WriterCoreApi::perform_full_sync_dry_run` →
// `WriterCore::perform_full_sync_dry_run`。旧 facade `with_core` 路径
// 不加载 pending deleted targets，已删除作品的远端前缀不会被清理。
//
// Safety:
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_full_sync_dry_run(void);
// 列出 App target + 所有 Project target 的未解决冲突摘要。
//
// 只返回 `AllSyncConflictEntryDto` 摘要（不含正文/快照），让平台端展示冲突
// 总览；单条内容用 `writer_core_load_sync_conflict_preview` 获取。
//
// Safety:
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_list_all_sync_conflicts(void);
// 加载 App target 同步状态。返回 JSON 形式的 `SyncState`。
//
// Safety:
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_load_app_sync_state(void);
// Safety:
// `platform` and `device_class` must be valid null-terminated UTF-8 C strings.
char* writer_core_load_device_info(void);
// 加载全量同步持久状态（`<app_data_root>/app-meta/sync/full_state.local.json`）。
//
// 与 per-target `state.local.json` 分层：这里只返回"最近一次全量同步事务"的
// 总体结果。Core 尚未写入任何结果时 `data` 为 `null` —— 这是"从未成功同步"，
// 不是查询失败，平台端不得把两者混为一谈。
//
// Safety:
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_load_full_sync_state(void);
// 加载最近一次完整同步报告（失败组、路径、阶段和脱敏后的类型化原因）。
//
// Core 尚未持久化报告时 `data` 为 `null`，不是查询失败。
//
// Safety:
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_load_latest_full_sync_report(void);
// Safety:
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_load_sync_config(void);
// 加载一条冲突的本地/远端内容预览。
//
// `target_kind` 为 `"app"` / `"project"`；`project_id` 允许 null 或空串。
// `remote_deleted == true` 时 `remote_content` 为 `None`，不伪造空字符串。
//
// Safety:
// All string arguments must be valid null-terminated UTF-8 C strings.
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_load_sync_conflict_preview(const char* target_kind, const char* project_id, const char* path);
// Safety:
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_load_sync_secrets(void);
// 全量同步 C ABI— 先 App target，再所有 Project target。
//
// 改走 `with_app_service` 唯一 pipeline，
// 经 `WriterAppService::perform_full_sync` →
// `WriterCoreApi::perform_full_sync`（Prepare → Seed → Transfer → Commit）。
// 旧 facade `with_app_service(|svc| svc.perform_full_sync(...))` 不加载
// pending deleted targets，已删除作品的远端前缀不会被清理；且不走
// 三段式 staging + workspace history，是第二套并行 pipeline。删除。
//
// Safety:
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_perform_full_sync(void);
// 全量同步 C ABI（带触发原因与周期防抖旁路）。
//
// `trigger` 是调用方报告的触发原因（`manual` / `auto_timer` / `startup` /
// `foreground_handoff` / `background_handoff` 等），只进入同步诊断字段，
// 不改变冲突裁决；为空、非法 UTF-8 或空白时回退为 `manual`。
// `force_sync` 只跳过 Core 的周期防抖（`max(60, sync_interval_seconds)`），
// 不改变对象级 LWW 与正文三路比较。
//
// Safety:
// `trigger` must be null or a valid null-terminated UTF-8 C string.
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_perform_full_sync_with_options(const char* trigger, bool force_sync);
// 按用户决定解决一条同步冲突。
//
// `decision` 只接受 `"keep_local"` / `"take_remote"` / `"mark_merged"`；
// `target_kind == "project"` 时 `project_id` 必填。返回值透传 Core：
// `take_remote` 的 `false` 表示仅排队 pending（未立即替换 live 正文），
// 平台端据此决定是否重载编辑器。
//
// Safety:
// All string arguments must be valid null-terminated UTF-8 C strings.
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_resolve_sync_conflict(const char* target_kind, const char* project_id, const char* path, const char* decision);
// 保存 App target 同步状态。`state_json` 为 JSON 形式的 `SyncState`。
//
// Safety:
// `state_json` must be a valid null-terminated UTF-8 C string containing valid JSON.
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_save_app_sync_state(const char* state_json);
// Safety:
// `device_info_json` must be a valid null-terminated UTF-8 C string.
char* writer_core_save_device_info(const char* device_info_json);
// 兼容旧的平铺配置 patch；设置页通过 `{config, credentialUpdate}` 一次提交。
//
// Safety:
// `config_json` must be a valid null-terminated UTF-8 C string containing valid JSON.
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_save_sync_config(const char* config_json);
// 是否还有尚未随远端提交确认的本地业务变更（Issue #1065）。
//
// 只读 mutation 账本，不触网、不扫描磁盘：平台端用它把"空闲只做轻量探测"
// 与"有待上传，需要先保存再发布"区分开。读不到时按 `true` 返回，避免把
// 未知当成没有变更。
//
// Safety:
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_sync_has_pending_mutations(void);
// Read live sync progress without touching any workspace data or performing I/O.
char* writer_core_sync_phase_progress(void);

// ── core/writer_core/src/ffi/writing_stats_ops.rs ──
// 把一批编辑事实投影成 Core 定义的证明批次（Issue #1069）。
//
// 入参是 `[EditorChangeStatsInputDto]` 的 JSON；返回的 ResultEnvelope
// `data` 是 `[ChapterProofProjection]` 的 JSON 字符串，可直接作为正文保存
// 请求的 `proofBatchJson`。设备身份、source 分类与投影都在 Core 完成，
// 平台不手拼证明。
//
// Safety:
// `events_json` 必须指向合法的、以 NUL 结尾的 UTF-8 C 字符串。
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_build_editor_proof_batch_json(const char* events_json);
// 导出章节证明包。包内包含历史正文，调用方 UI 必须先明确提示用户。
//
// Safety:
// `chapter_id` / `device_id` 必须指向合法的、以 NUL 结尾的 UTF-8 C 字符串。
// `device_id` 为空时由 Core 选择本机分区。
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_export_chapter_proof_json(const char* chapter_id, const char* device_id);
// 导出星图证明包。包含历史图结构，UI 必须先提示用户。
//
// Safety:
// `starmap_id` / `device_id` 必须指向合法的、以 NUL 结尾的 UTF-8 C 字符串。
char* writer_core_export_starmap_proof_json(const char* starmap_id, const char* device_id);
// 单作品写作档案（#934）：开写日期、累计人工码字、单日最高纪录、写作天数。
//
// Safety:
// `project_id` 必须指向合法的、以 NUL 结尾的 UTF-8 C 字符串。
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_get_project_writing_lifetime_stats(const char* project_id);
// 星图统计（当前保留文字、操作来源、真实星图时长）。
//
// Safety:
// `start_date` / `end_date` 必须是以 NUL 结尾的 UTF-8 C 字符串；
// `project_id` 可为 NULL。返回调用方持有的 C 字符串。
char* writer_core_get_starmap_stats_json(const char* start_date, const char* end_date, const char* project_id);
// 当前作品的今日写作汇总；日期按 Core 本地日历确定。
//
// Safety:
// project_id 必须指向合法 NUL 结尾 UTF-8 字符串。返回值由 writer_core_free_string 释放。
char* writer_core_get_today_project_writing_stats_summary(const char* project_id);
// 按调用方给定的日期区间和分桶粒度取写作速度曲线。
//
// Safety:
// `start_date` / `end_date` 必须指向合法的、以 NUL 结尾的 UTF-8 C 字符串。
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_get_writing_speed_curve(const char* start_date, const char* end_date, uint32_t bucket_minutes);
// Safety:
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_get_writing_stats(void);
// 统计页 Explorer 一次性快照（#944）：生涯摘要 + 四张时段卡 + 选中时段详情。
//
// `preset` 固定为 `"last7Days"` / `"last30Days"` / `"last6Months"` /
// `"lifetime"` / `"custom"`；`custom_start` / `custom_end` 是可选的自选闭区间
// （两端包含），NULL 或空串表示未提供，`custom` 必须提供两端。
// 参数非法（未知 preset / 只给一端 / 日期格式错 / 起止颠倒）返回
// `INVALID_ARGUMENT`，其余失败返回 `UNKNOWN_ERROR`。
//
// Safety:
// 三个参数都必须是 NULL 或指向合法的、以 NUL 结尾的 UTF-8 C 字符串。
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_get_writing_stats_explorer(const char* preset, const char* custom_start, const char* custom_end);
// 每日码字日历（#956）：指定公历年的逐日人工输入真值快照。
//
// `year` 必须在 Core 允许的公历年份范围内（与 `get_heatmap_snapshot`
// 共用同一份校验规则），越界返回 `INVALID_ARGUMENT`；其余失败返回
// `UNKNOWN_ERROR`。
//
// Safety:
// 该函数没有需要解引用的指针参数；返回的 C 字符串由调用方所有，
// 用 `writer_core_free_string` 释放。
char* writer_core_get_writing_stats_heatmap(int32_t year);
// 按调用方给定的日期区间取写作统计汇总。
//
// Safety:
// `start_date` / `end_date` 必须指向合法的、以 NUL 结尾的 UTF-8 C 字符串。
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_get_writing_stats_summary(const char* start_date, const char* end_date);
// 列出某设备/章节的完整正文检查点。
//
// Safety:
// `device_id` / `chapter_id` 必须指向合法的、以 NUL 结尾的 UTF-8 C 字符串。
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_list_proof_checkpoints_json(const char* device_id, const char* chapter_id);
// 列出某设备/星图分支的回放检查点。
//
// Safety:
// `device_id` / `starmap_id` 必须指向合法的、以 NUL 结尾的 UTF-8 C 字符串。
char* writer_core_list_starmap_proof_checkpoints_json(const char* device_id, const char* starmap_id);
// 按编辑事务上报写作统计。
//
// 平台端在编辑事务发生时调本函数，把编辑事实（cause + contentDelta）原样送进来，
// `cause → EventSource` 和各计数字段的映射由 Core 决定，端侧不猜 source。
//
// 只用于没有逐字 `changes` 的老格式事件；带 `changes` 的编辑事务由平台把冻结
// 事实交给 [`writer_core_build_editor_proof_batch_json`] 生成显式批次，统计与
// 证明随正文一次提交，不再空跑一笔必被 Core 丢弃的统计调用（Issue #1069）。
//
// Safety:
// `event_json` 必须指向合法的、以 NUL 结尾的 UTF-8 C 字符串，内容为
// [`crate::api::EditorChangeStatsInputDto`] 的 JSON。返回 false 表示解析或落盘失败。
bool writer_core_record_editor_change_stats(const char* event_json);
// 上报一段平台已测量的前台写作计时切片。
//
// Safety:
// `segment_json` 必须指向合法的、以 NUL 结尾的 UTF-8 C 字符串，内容为
// [`crate::api::WritingActivitySegmentInputDto`] 的 JSON。返回 false 表示解析或落盘失败。
bool writer_core_record_writing_activity_segment(const char* segment_json);
// Registers the local platform's human-readable name. It is sync metadata, not proof data.
// Safety:
// `name` must point to a valid NUL-terminated UTF-8 C string.
bool writer_core_register_proof_device_system_name(const char* name);
// 按章节回放证明事件。请求/响应都是 JSON，播放器只渲染 Core 返回的状态。
//
// Safety:
// `request_json` 必须指向合法的、以 NUL 结尾的 UTF-8 C 字符串，内容为
// `ProofReplayRequest` 的 camelCase JSON。
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_replay_chapter_proof_json(const char* request_json);
// 回放星图手写证明。`request_json` 为 `StarMapReplayRequest` 的 camelCase JSON。
//
// Safety:
// `request_json` 必须指向合法的、以 NUL 结尾的 UTF-8 C 字符串。
char* writer_core_replay_starmap_proof_json(const char* request_json);
// 读取本次启动后的平均时速，同时保存已观测到的会话区间。
//
// Safety:
// Returns a caller-owned C string. Free with `writer_core_free_string`.
char* writer_core_sample_writing_session_pace(int64_t launched_at_ms);

#ifdef __cplusplus
}
#endif

#endif  // WRITER_CORE_BRIDGE_H
