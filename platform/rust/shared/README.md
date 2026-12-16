# 按源码共享的平台实现

此目录中的模块通过各 crate 根的 `#[path]` 编译。Linux 和 Windows 的 [lib.rs](../linux/src/lib.rs) 与 [Windows 导出](../windows/src/lib.rs) 提供同名的目录、初始化、密钥和网络模块，供公共代码以 `super::` 调用；HarmonyOS 只纳入传输模块。

| 文件 | 调用及生命周期 |
| --- | --- |
| [device_id.rs](device_id.rs) | `load_or_create_device_id` 先读 state 目录下已有标识，再用 `OpenOptions::create_new` 创建 UUID；碰到并发创建者时有界重读。文件 I/O 失败经初始化返回。 |
| [startup_diagnostics.rs](startup_diagnostics.rs) | 桌面入口在启动 Qt 之前调用 `begin_startup_diagnostics`，用 `mark/mark_ready/mark_exit` 记录阶段，并处理上次留下的 pending 标记。调用方提供实际 build key 和包类型。 |
| [services.rs](services.rs) | `create_platform_services` 调用目标平台的目录、密钥、网络实现，返回拥有 `Box<dyn SecureStorage>` 等可选成员的 `PlatformServices`。传输工厂可克隆，构造客户端的失败在调用时返回。 |
| [transport.rs](transport.rs) | `ReqwestSyncTransport` 保存阻塞 Client，`execute` 把平台契约的 method、headers 和可选 body 映射为一个请求，返回 HTTP 状态、头和响应字节。连接超时 15 秒、整次请求超时 120 秒；连接、超时和读取错误由 `TransportError` 传播。由 Linux、Windows、HarmonyOS 的 `github-api` feature 装配。 |

传输调用会阻塞执行它的线程。增加支持的方法或请求语义时先核对 [SyncTransport](../../../core/writer_platform_api/src/sync_transport.rs) 和 [reqwest 0.12.28](https://docs.rs/reqwest/0.12.28/reqwest/blocking/)，避免各平台复制一份映射。Android 暂停维护，保留其当前[独立实现](../android/src/transport.rs)。
