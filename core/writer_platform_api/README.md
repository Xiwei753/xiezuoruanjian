# 平台能力契约

本 crate 由 Core 和各平台 Rust 适配器共同依赖。[导出表](src/lib.rs)列出可注入的能力。新增平台服务时在这里定义操作和返回值，在[各目标实现](../../platform/rust/README.md)中连接系统 API。

| 入口 | 调用与所有权 |
| --- | --- |
| [PlatformInit、PlatformKind](src/platform_init.rs) | 平台提供数据、缓存、日志目录以及设备身份、区域与 TLS CA 信息。单独选择的作品根作为 Core 打开服务的参数传入。PlatformPaths 从初始化值派生。 |
| [PlatformServices](src/platform_services.rs) | 按所有权接收配置/安全存储的 trait object 和网络快照。传输工厂为可共享的 Arc，每次构造返回独立的传输对象或 TransportError。resolver 在进程内通过 OnceLock 首次注册。 |
| [ConfigStore](src/config_store.rs)、[SecureStorage](src/secure_storage.rs) | 配置和凭据均以字节交接，缺失返回 Ok(None)，失败返回错误。FileConfigStore 在同目录创建独立临时文件，写入并 sync_all 后原子替换配置。并发读取只能读到一个完整版本。 |
| [NetworkState](src/network_state.rs)、[SyncTransport](src/sync_transport.rs) | 平台提供连通性与代理快照。Core 移交拥有 URL、头和可选请求体的 HttpRequest，同步取得 HttpResponse 或分类错误；Git 对象和冲突规则留在 Core。 |
| [PlatformCapabilities](src/platform_capabilities.rs) | 按平台类型提供输入法、剪贴板、动画等默认标志。实时系统能力由相应客户端查询。 |

例如，桌面适配器装配 PlatformServices，[Core 引导入口](../writer_core/src/api/bootstrap.rs)和 [WriterAppService](../writer_core/src/app_service/mod.rs)接收目录和服务，将传输工厂与安全存储交给业务 API。普通配置字节与同步凭据走各自接口。

依赖范围见 [Cargo.toml](Cargo.toml)，实际解析见[锁文件](../../Cargo.lock)。序列化按结构上的 serde 属性约定，原子替换使用项目已锁定的 tempfile。[serde 1.0.228](https://docs.rs/serde/1.0.228/serde/) · [tempfile 3.27.0 的 persist 语义](https://docs.rs/tempfile/3.27.0/tempfile/struct.NamedTempFile.html#method.persist)
