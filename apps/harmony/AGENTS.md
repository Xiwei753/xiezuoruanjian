# 素笺 HarmonyOS 客户端 Agent 指南

本目录是素笺写作的 HarmonyOS 原生 ArkTS 客户端。全局边界见上级 [AGENTS.md](../../AGENTS.md)。

## 产品目标与边界

- **只做 HarmonyOS NEXT**（API 12 起 ArkTS/Staged 模型），产物为 HarmonyOS HAP。**OpenHarmony 不是产品目标**；`aarch64-unknown-linux-ohos`、SDK 目录 `openharmony/native` 等只是构建链的工具链事实，不代表兼容 OpenHarmony。
- 系统调用及替代 API 要同时查目标 SDK 声明和[官方 API 参考](https://developer.huawei.com/consumer/cn/doc/harmonyos-references/development-intro-api/)。
- 业务状态、编辑事务和持久化归 Rust Core；ArkTS 持有窗口、手势、IME 预编辑和呈现快照，不复制业务状态机。
- 不手改自动生成的 UniFFI/NAPI 绑定。`writer_core_bridge.h`、普通 NAPI handler/注册表与 `NativeCoreExports.generated.ets` 由 `tools/bridge_codegen` 从 Rust C ABI 签名生成；改 Core 对外签名后按生成器重新生成，特征函数登记在 `overrides.toml`。生成结果错误时修生成契约或上游接口。

## API 与权限

- 新增系统能力前，先查目标 `$DEVECO_SDK_HOME/default/{openharmony,hms}` 的接口声明，核对所用重载的最低 API、SystemCapability、权限与弃用说明。
- 实际使用的系统能力登记在 `entry/src/main/ets/platform/API_MATRIX.md`（Kit、接口、最低 API、SystemCapability、权限、ACL、fallback、实现文件）。权限以 entry 与 `privacy_acl` 的 `module.json5`、签名 Profile 的 ACL 为准；受限能力已拆到独立模块时，权限由该模块声明，不写回 entry。
- API Level 差异和 ACL 发行资格是两个独立轴：版本差异走 `impl/apiXX` 子目录分流，ACL 资格通过多 product/target/sourceRoots 隔离。DLP 防窥等受限能力属于独立 `privacy_acl` HSP；普通 `default` product 不依赖、不装配该模块，不声明其权限，也不靠 `buildOption.removePermissions` 临时删权限。`compatibleSdkVersion` 是最低运行版本，`targetSdkVersion` 是编译目标版本，二者不必相同。
- 平台能力层保持 `Service`（稳定 facade）→ `impl/apiXX`（具体 `@kit.*` 调用）→ `PlatformApiResolver`（按运行时 API Level 分流）。`CapabilityRegistry` 不 import `@kit.*`，只读各 Service 的 `isSupported()` 结果；impl 层不向上抛平台类型，跨层用平台无关 DTO/枚举。基础平台类型和尚未拆分版本边界的既有 Service 不受一刀切禁止 `@kit.*` 的限制。
- ACL product 的受限 target 资源（例如 `$string:perm_reason_dlp_anti_peep`）必须在该 target 的资源目录中可解析；普通 default target 不携带 DLP 资源。同一逻辑入口用 packageName + sourcePath import 覆盖实现，不使用动态 import 或运行时字符串切换。

## 构建与检查

- 构建、安装、测试和静态检查命令属于构建；除非用户本轮明确要求，不要执行。入口是 `tools/setup_harmony_cli.sh`、`tools/setup_harmony_build_profile.sh`、`tools/build_harmony.sh`、`apps/harmony` 下构建脚本与 `.github/workflows/`。
- Linux 命令行工具需显式设置 `DEVECO_CLI_CLT_PATH` 才能定位内嵌 SDK。`devecocli check arkts` 不套用 target 的 sourceRoots，会把 `entry/ets/...` 形式的 Provider import 误报为缺失；不要据此改回相对 import。
- 普通包 `product=default` 不含 DLP；受限包 `product=acl` 需完整装配 `privacy_acl` 并使用带 `DLP_GET_HIDE_STATUS` ACL 的签名 Profile，不能共用普通签名。只跟踪公共构建配置模板，本机/CI 生成的 `build-profile.json5`、签名证书、密码、令牌和本机路径不得提交。
