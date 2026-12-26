# Windows WinUI 3

本目录是素笺写作的 Windows 原生客户端（WinUI 3 / Windows App SDK，C#），共享 Rust Core。全局边界见上级 [AGENTS.md](../../../AGENTS.md)。

## 范围与架构

- 业务状态、正文持久化、作品/卷章、统计、星图、同步协议全部归 Rust Core；`Sujian.Core` 只做 C ABI（P/Invoke）封装与 DTO 映射，`Sujian.App` 只保存界面状态、输入焦点与平台能力快照。
- `Sujian.Core`（net8.0）通过 P/Invoke 调用 `sujian_core.dll` 的 `writer_core_*` C ABI（JSON ResultEnvelope `{success,data}` / `{success:false,errorCode,userMessage}`），与 Harmony 共用同一套边界，不依赖 UniFFI-C# 生成器。
- `Sujian.App` 是 WinUI 3 非打包应用（`WindowsPackageType=None`，.NET 8，Windows App SDK 1.8.12 / 1.8.260921001），通过 ProjectReference 引用 `Sujian.Core`。只做 Windows 原生 UI；宽屏结构以 [手绘稿基准](../../../docs/ui/reference/widescreen/README.md) 与现有 Qt 客户端为准。
- 编辑器通过 `WriterCoreService.SaveChapterAsync` 的版本化保存接口写入正文；空正文走 `clear` 分支，不要用空覆盖绕过 Core 保护。`expectedVersion` 必须来自最近一次 open / save receipt。
- Core 公开接口缺口或公共契约改动由维护者处理，不在本客户端内绕过 Core 自写业务，也不要直接改 `core/**`。Rust 平台适配层位于 `platform/rust/windows_winui`，复用 `writer-platform-windows` 的目录、配置、安全存储、网络与同步传输，不复制其逻辑。
- 生成的 DLL 与 WinUI 产物放 `Generated/`、`bin/`、`obj/`（已忽略），不入库；不要把用户数据根或书稿放进仓库。

## 构建

- 构建、打包、安装与静态检查命令属于构建；除非用户本轮明确要求，不要执行。
- 入口（仅 Windows）：`powershell -ExecutionPolicy Bypass -File tools/windows/build_native.ps1` 构建 `sujian_core.dll` 到 `Generated/native/win-x64/`；随后 `dotnet build apps/windows/winui/Sujian.App/Sujian.App.csproj -c Release -p:Platform=x64`。要求 .NET 8 SDK 与 Rust `x86_64-pc-windows-msvc`。
- 不提交 `Generated/`、`bin/`、`obj/`、`.vs/`。
