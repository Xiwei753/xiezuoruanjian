//! `build.rs` 的支持模块。
//!
//! 构建流程入口仍在 [build.rs](../build.rs)；这里放可按职责单独维护的
//! 探测、翻译编译、KF6 配色、着色器校验与构建身份注入。

pub(crate) mod build_env;
pub(crate) mod kf6;
pub(crate) mod qt_probe;
pub(crate) mod shaders;
pub(crate) mod translations;
