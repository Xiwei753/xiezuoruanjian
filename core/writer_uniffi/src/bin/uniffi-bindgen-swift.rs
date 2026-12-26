//! UniFFI Swift 绑定生成入口（供 Apple 构建脚本调用）。
//!
//! 与 `uniffi-bindgen` 相比，Swift 专用入口支持 `--xcframework`、
//! `--module-name`、`--modulemap-filename` 等参数，用来生成
//! XCFramework 可用的 modulemap。

fn main() {
    uniffi::uniffi_bindgen_swift()
}
