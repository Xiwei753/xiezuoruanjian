# Rust 平台适配

初始化数据以 [PlatformInit](../../core/writer_platform_api/src/platform_init.rs) 描述平台、目录、设备、语言、时区与 TLS 条件；[PlatformServices](../../core/writer_platform_api/src/platform_services.rs) 同时携带可选的配置、安全存储、网络状态和同步传输工厂。调用方在实际平台装配这些能力。作品、同步和设置的数据规则见 [writer_core](../../core/writer_core/README.md)。

| 调用方 | 适配与注入入口 |
| --- | --- |
| Linux Qt | [linux](linux/README.md) 从系统解析目录、网络状态与 Secret Service；Qt 主程序通过 Rust API 取得服务 |
| Windows Qt | [windows](windows/README.md) 使用 Windows 目录、凭据管理器和 Network List Manager；共享业务前端用 Cargo 别名导入此 crate |
| HarmonyOS | [harmony](harmony/README.md) 从 ArkTS 接收沙箱与网络信息，通过 HUKS 实现安全存储，组装带 C ABI 的动态库供 NAPI 链接 |
| Android（暂停维护） | [android](android/README.md) 在动态库装载时注册 resolver，Kotlin 通过 UniFFI 调用并注入 Keystore 回调 |

四个 crate 都声明 `rlib` 和 `cdylib`；实际消费者和最终库名见对应清单/客户端。桌面共用的服务组装与跨平台 HTTP 实现以 `#[path]` 纳入各 crate，见 [shared](shared/README.md)。新增系统能力先看[平台契约](../../core/writer_platform_api/README.md)，按缺失的能力扩展相应目标。依赖解析以 [Cargo.lock](../../Cargo.lock) 为准。
