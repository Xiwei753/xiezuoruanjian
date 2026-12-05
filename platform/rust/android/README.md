# Android 原生适配（暂停维护）

现有 [Cargo.toml](Cargo.toml) 将库命名为 `uniffi_writer_core`，同时生成 rlib/cdylib。Android 工程从生成目录按 ABI 装入 `libuniffi_writer_core.so`，由同版本生成的 Kotlin 绑定调用。[客户端源码入口](../../../apps/android/README.md)

[init](src/init.rs) 将 Context 提供的私有目录、缓存、no-backup 目录和设备信息转为 `PlatformInit`。[services](src/services.rs) 通过 `ctor` 在库加载时以 `OnceLock` 注册 `AndroidPlatformServicesResolver`；它按初始化参数组装文件配置、网络快照及可选传输工厂。Rust resolver 的 `secure_storage` 初值为空，Kotlin 的 `WriterAppServiceHolder` 可另以 UniFFI callback 注入 Android Keystore。领域调用由 [writer_uniffi](../../../core/writer_uniffi/README.md) 交给 Core。

[transport](src/transport.rs) 通过 `github-api` 提供阻塞 reqwest 实现。Git HTTPS 使用独立 feature，`ai` 向 UniFFI 转发。上述为当前代码及构建配置，维护范围以[项目首页](../../../README.md)为准。[UniFFI 0.28.3](https://docs.rs/uniffi/0.28.3/uniffi/)
