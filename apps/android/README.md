# Android 客户端

Android 目前待同步，不属于正在维护的平台。当前维护范围见[项目首页](../../README.md)。

现有 Kotlin / Jetpack Compose 源码与构建入口保留。需要维护历史版本时，使用 [Android 构建脚本](../../tools/build_android.sh)，旧模块的分层约束见 [AGENTS.md](AGENTS.md)。

应用壳、功能页与调用适配在 `:app`；Compose 组件在 `:core:designsystem`，系统能力在 `:core:platform`。[WriterAppServiceHolder](app/src/main/kotlin/com/xiwei/sujian/core/interop/app/WriterAppServiceHolder.kt) 用私有数据根、作品根、`PlatformInitDto` 和可选的 Keystore provider 打开 UniFFI 服务。正文、作品和同步的数据规则由 [Core](../../core/writer_core/README.md) 定义。

[Gradle 装配](app/build.gradle.kts) 以 flavor 选择 `ai/noAi`，按 ABI 生成原生库和配套的 Kotlin 绑定。源签名见 [writer_uniffi](../../core/writer_uniffi/README.md)，平台实现见 [Android Rust 适配](../../platform/rust/android/README.md)。[版本目录](gradle/libs.versions.toml) 固定 Kotlin 2.0.21、AGP 8.9.2 及 Compose BOM 等依赖。

[AutoSyncWorker](app/src/main/kotlin/com/xiwei/sujian/feature/sync/work/AutoSyncWorker.kt) 从应用依赖取得一次已提交的全局同步配置，按启用状态、间隔和上次执行时间决定本轮调用；作品枚举和传输交给 Core 的全量同步入口。现有数据根位于应用私有 filesDir，设备专属配色留在本机。新增 Android 同步行为应复用相同的全局配置读取、平台能力注入和 Core 同步服务。

全局搜索的设置项来自 Core 的共享目录；Android 独有的设备取色与已保存配色由 [`AndroidSettingsSearchCatalog`](app/src/main/kotlin/com/xiwei/sujian/feature/search/data/AndroidSettingsSearchCatalog.kt) 在本机补齐，不写回 Core 目录。
