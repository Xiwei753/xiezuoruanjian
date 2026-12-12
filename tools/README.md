# 开发工具与构建入口

| 要维护的环节 | 入口与输入输出 |
| --- | --- |
| 通用 Rust Core | [build_core.sh](build_core.sh)从工作区编译 release Core 库。目标平台的动态库由[平台 crate](../platform/rust/README.md)装配。 |
| 鸿蒙 Rust 与 Native 依赖 | [Linux/macOS shell 入口](build_harmony.sh)、[PowerShell 入口](build_harmony.ps1)、[Native 运行时准备](prepare_harmony_native_runtime.sh)处理桥接生成、交叉编译及原生库。HAP 组装、产品选择与签名入口见[鸿蒙说明](../apps/harmony/README.md)。 |
| 鸿蒙工具链、公共模板和送审 | [CLI 安装](setup_harmony_cli.sh)、[生成本机构建配置](setup_harmony_build_profile.sh)、[测试发布](publish_harmony_test.sh)与[发布实现](publish_harmony_test.py)。版本锁定、签名材料来源和发布入参各在对应脚本。 |
| 鸿蒙 C ABI → NAPI | [bridge_codegen](bridge_codegen/README.md)从 Rust 签名生成 C、C++ 与 ArkTS 产物。 |
| Qt 发行与 Windows 装配 | [打包索引](../packaging/README.md)、[Windows 构建与部署](../apps/windows/qt/README.md)。Linux Qt 的运行环境辅助在 [scripts](../scripts/linux_qt_runtime_env.sh)。 |
| 历史 Android 构建 | [build_android.sh](build_android.sh)对接 Gradle 变体、ABI、原生库和绑定生成；维护状态见 [Android](../apps/android/README.md)。 |

现有维护检查按目标归属：如 [Rust 安全约束](check_rust_safety_patterns.py)、[文档链接](check_doc_links.py)、[Qt CXX-Qt 边界](check_qt_cxxqt_surface.py)、[鸿蒙 DTO](check_harmony_dto_contract.py)、[鸿蒙 Native 桥](check_harmony_native_bridge.py)及[历史 Android 分层](check_android_architecture.py)。同目录的 test 脚本是各工具的回归用例。变更公共构建选项时，对照调用该脚本的[工作流](../.github/workflows/)和对应模块 README。

[Qt 静态检查工具](setup_qml_check_tools.sh) 在 Linux x86_64 CI 临时目录准备固定版本的 Qt 6 和 Kirigami 类型资料。下载校验 SHA-256，不安装系统包；正式应用仍由平台构建流程装配模块。

Rust 安全扫描仅对文件开头由编译器强制的 `#![cfg(test)]` 测试模块跳过生产专用规则；文件名或第一个条目的外层属性不会替整份源码跳过。非生产专用的规则在测试模块仍执行。成员级 `#[allow(dead_code)]` 只允许用于协议、FFI 或集成测试入口，且必须在同一行或上一行写 `保留入口: 原因`；crate/module 级 `dead_code` 关闭仍不允许。
