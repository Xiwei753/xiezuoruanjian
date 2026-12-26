#ifndef SUJIAN_APPLE_BRIDGE_H
#define SUJIAN_APPLE_BRIDGE_H

#include <stdbool.h>

// Apple 平台 Rust 静态库导出的手绘主题 C ABI 包装。
// 返回值为 Rust 分配的 UTF-8 JSON C 字符串，调用方必须使用
// sujian_apple_free_string 释放；传入 JSON 包络见 Swift HanddrawnTheme.swift。
#ifdef __cplusplus
extern "C" {
#endif

char *sujian_apple_handdrawn_theme_state_json(const char *root);
char *sujian_apple_handdrawn_theme_import_json(const char *root, const char *source);
char *sujian_apple_handdrawn_theme_enable_json(const char *root, bool enabled);
char *sujian_apple_handdrawn_theme_animation_json(const char *root, bool enabled);
char *sujian_apple_handdrawn_theme_reset_json(const char *root);
char *sujian_apple_handdrawn_theme_frame_json(const char *root, const char *id, double time_ms, bool preview);
void sujian_apple_free_string(char *ptr);

#ifdef __cplusplus
}
#endif

#endif
