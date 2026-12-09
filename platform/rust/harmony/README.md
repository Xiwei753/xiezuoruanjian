# HarmonyOS Rust/C ABI 适配

[lib.rs](src/lib.rs) 重新导出 Core 的 `writer_core_*` C ABI、字符串释放接口以及平台专有的初始化、诊断和校对接口。构建脚本将 OHOS arm64 的 cdylib 装配为 `libwriter_core_ffi.so`，由 ArkTS 加载的 C++ NAPI 模块链接。[客户端桥接说明](../../../apps/harmony/entry/src/main/ets/corebridge/README.md)

`writer_core_init_harmony` 在 [init.rs](src/init.rs) 接收 ArkTS 提供的路径、地区和网络参数，解析 Git HTTPS 的系统 CA。文件覆盖优先于系统 bundle，再选择可用 CApath；缺少可信根有独立错误。[services](src/services.rs) 创建数据根下的文件配置存储、HUKS 存储、可选的网络快照和 GitHub API 传输工厂。初次查询网络失败时允许缺少快照，后续由系统通知更新。

[HarmonyHuksSecureStorage](src/secure_storage.rs) 负责密文信封的读写，密钥操作经 [C shim](src/huks_storage.c) 调用 HUKS；启动时只建立存储目录，凭据操作按需访问 HUKS 并返回错误。[build.rs](build.rs) 仅对 OHOS 目标编译 shim 并链接系统 HUKS 库。新增普通业务 C ABI 走[生成器契约](../../../tools/bridge_codegen/README.md)，系统依赖及版本对应的 SDK 见[能力矩阵](../../../apps/harmony/entry/src/main/ets/platform/API_MATRIX.md)。

`writer_core_init_diagnostics` 在 Ability 的首个事件前启动标准级日志，保留目录、设备与构建元数据。旧本地设置开关不再控制采集；现有 C ABI 参数仍校验，无需变更绑定或迁移设置文件。

[Cargo.toml](Cargo.toml) 启用 Core 的 `harmony-ffi`，默认启用 `github-api` 和 `git-https-vendored-openssl`。前者复用[阻塞 HTTP 适配](../shared/README.md)，后者是 libgit2 的 Git HTTPS 通道。

鸿蒙日志打包由 ArkTS 平台归档路径处理；Rust C ABI 只保留实际使用的日志落盘与事件上报等入口。
