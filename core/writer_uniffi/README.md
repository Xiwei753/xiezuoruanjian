# UniFFI 绑定入口

[lib.rs](src/lib.rs) 将 Core 的稳定 DTO、WriterAppService、打开服务函数及诊断入口重新导出，库产物为 rlib。Android 的最终动态库由[平台 crate](../../platform/rust/android/README.md)装配。桌面 Qt 的 Rust 后端可直接调用 Core；鸿蒙的 NAPI 导出由[另一套生成器](../../tools/bridge_codegen/README.md)负责。

1. 修改外语接口时，从 [api.udl](../writer_core/src/api.udl) 和定义相应类型/方法的 [Core 服务](../writer_core/src/app_service/README.md)入手。UDL 定义暴露的函数、对象、DTO 和抛出的 WriterError。Rust 的 pub use 范围可以大于外语接口。
2. [Core build.rs](../writer_core/build.rs)在构建目录生成 scaffolding，由[类型所在的 Core crate](../writer_core/src/lib.rs)包含。外语持有服务对象句柄，多次调用访问同一服务和编辑会话注册表。
3. [bindgen 入口](src/bin/uniffi-bindgen.rs)调用 UniFFI CLI。[Android Gradle 任务](../../apps/android/app/build.gradle.kts)从相应变体的动态库读取导出元数据并生成 Kotlin，绑定与原生库配套交付。

本 crate 将 ai、git-https、vendored OpenSSL 和 github-api 功能转发给 Core。各开关的名称与依赖见 [Cargo.toml](Cargo.toml)；运行库、构建端和 CLI 版本由[同一锁文件](../../Cargo.lock)解析到 0.28.3。升级时同时核对 UDL、生成器与消费端。[UniFFI v0.28.3 源码及手册](https://github.com/mozilla/uniffi-rs/tree/v0.28.3)
