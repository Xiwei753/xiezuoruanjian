# Windows 桌面适配

[Windows Qt](../../../apps/windows/qt/README.md) 用 Cargo 包别名 `writer_platform_linux` 装配 `writer-platform-windows`。[src/lib.rs](src/lib.rs) 导出与共享前端匹配的目录、启动记录、服务工厂及网络缓存接口，crate 可生成 rlib、cdylib。

[dirs](src/dirs.rs) 将兼容名称 `xdg_config_dir/xdg_cache_dir` 分别解析为 Roaming 和 Local 的 writer 目录，state 取 Local 下的 sujian 目录，早期诊断位于用户目录的 `.sujianxiezuo/diagnostics`。[init](src/init.rs) 解析 Windows 语言与 IANA 时区，调用共享的设备 ID 持久化入口，组装 `PlatformInit`。

[network](src/network.rs) 通过 Network List Manager 查询连通及成本，COM 优先使用 MTA；若调用线程已是 STA，则按 STA 初始化，每次成功初始化由 guard 在同一线程配对释放。连接查询失败时保留缓存；若仅计费状态未知，则新连接状态仍生效，计费沿用上一条已知结果。代理从环境配置解析。[secure_storage](src/secure_storage.rs) 通过 keyring 的 v1 接口访问系统凭据管理器；feature 名沿用 `secret-service`。传输工厂和文件配置存储由[桌面公共组装](../shared/README.md)构建。[Cargo.toml](Cargo.toml) · [windows 0.58.0](https://docs.rs/windows/0.58.0/windows/) · [Network List Manager](https://learn.microsoft.com/en-us/windows/win32/api/netlistmgr/nn-netlistmgr-inetworklistmanager)
