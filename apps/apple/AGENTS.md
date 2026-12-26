# 素笺 Apple 客户端 Agent 指南

本目录是素笺写作的 Apple 原生客户端（macOS、iOS、iPadOS，SwiftUI），共享 Rust Core。全局边界见上级 [AGENTS.md](../../AGENTS.md)。

## 范围与架构

- 业务状态、正文持久化、作品/卷章、统计、星图与同步协议全部归 Rust Core；Swift 只保存界面状态、输入焦点与平台能力快照。
- 编辑器通过 `WriterAppService` 的版本化保存接口写入正文；空正文使用 `clearChapterContentVersioned`，不要用空覆盖绕过 Core 的保护。
- 宽屏与窄屏是两套独立界面逻辑：macOS 恒用 `WideRootView`，iPadOS 常规宽度用 `WideRootView`，紧凑宽度与 iPhone 用 `CompactRootView`（标签页 → 页面 → 编辑器的独立导航栈）。不要用同一套列表加条件样式伪装宽窄屏。宽屏按鸿蒙宽屏骨架：左侧一级导航与顶栏只在非写作页出现，写作页整页显示贯通工具条与章节树/正文/工具区，设置是覆盖当前页面的两列分类悬浮面板，作品与星图首页使用等分列书封网格。
- 设计令牌在 `Sujian/DesignSystem/`，主题从 Core 内置主题解析；手绘图标只通过 Core `ThemeStore`（`icon.search`、`icon.add`）读取并采样，缺失或未启用时回退 SF Symbols。
- UniFFI Swift 绑定、XCFramework 与 `WriterCore.xcframework` 由 `tools/apple/build_core.sh` 生成到忽略目录 `Generated/WriterCore/`，禁止手改或提交生成产物。改动 Core 对外接口后运行 `tools/apple/bootstrap.sh` 重新生成绑定与 Xcode 工程。
- `.sjart` 手绘资源包只在设备本地保存；导入时先复制到应用缓存并限制 8 MB，不进入 iCloud/同步。Keychain 实现 `SecureStorageProvider`，Core 不读取平台密钥。

## 构建

- 构建、打包、安装与静态检查命令属于构建；除非用户本轮明确要求，不要执行。
- 依赖 macOS、Xcode 命令行工具、`xcodegen`（`brew install xcodegen`）与 Rust targets：`aarch64-apple-darwin`、`x86_64-apple-darwin`、`aarch64-apple-ios`、`aarch64-apple-ios-sim`、`x86_64-apple-ios`。
- 入口：`tools/apple/bootstrap.sh`（构建 Rust 静态库 + Swift 绑定 + XCFramework，再生成 `Sujian.xcodeproj`）；`tools/apple/build_core.sh [--ai]` 只构建 Rust 侧并生成绑定。Xcode 工程由 `project.yml` 生成，不提交 `.xcodeproj`。
- Apple 平台 crate 为 `platform/rust/apple`，以 `git2`/`libgit2-sys` 仓库路径补丁在 macOS/iOS 走 SecureTransport，不构建 OpenSSL；链接 Rust 静态库需要 `-liconv` 与 Security/CoreFoundation 框架（见 `project.yml`）。
- 不提交 `Generated/`、`Sujian.xcodeproj`、`DerivedData/`、签名证书、描述文件与本机配置。
