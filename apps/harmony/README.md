# HarmonyOS 客户端

素笺的 HarmonyOS 原生 ArkTS 客户端，经 Native Bridge 接入 Rust Core。工具链目录名不代表支持 OpenHarmony；应用安装基线和目标 SDK 见 [构建配置模板](build-profile.template.json5)。

## 构建

在 Linux 从仓库根目录执行。工具链入口会校验 SDK 与命令行工具包，并在当前 shell 导出 `DEVECO_SDK_HOME`。模板初始化仅在本机配置不存在时执行；签名材料在本机配置，切勿提交。

```bash
source tools/setup_harmony_cli.sh
bash tools/setup_harmony_build_profile.sh
rustup target add aarch64-unknown-linux-ohos
export OHOS_NDK_HOME="$DEVECO_SDK_HOME/default/openharmony/native"
bash tools/build_harmony.sh
cd apps/harmony
ohpm install
hvigorw --mode module -p module=entry@default -p product=default -p buildMode=debug assembleHap --no-daemon
```

也可以用 DevEco Studio 打开本目录；如使用 DevEco CLI，可在本地用 `devecocli signature generate` 生成签名配置。编译 HAP 前仍须准备 Core 动态库，默认产物为 `entry/src/main/prebuilt/arm64-v8a/libwriter_core_ffi.so`；[build_harmony.sh](../../tools/build_harmony.sh) 也可在 macOS 交叉编译 Rust，Windows 使用 [build_harmony.ps1](../../tools/build_harmony.ps1)。CI 的 `CompileArkTS` 不覆盖 Native 链接；完整链接需要 `assembleHap`。

普通 `default` 包不含 DLP 防窥。具备签名权限时，使用 `hvigorw --mode project -p product=acl -p buildMode=debug assembleApp --no-daemon` 构建包含 HAP 与 `privacy_acl` HSP 的完整受限包；单独的 entry HAP 不能替代它。签名及系统 API 边界见 [AGENTS.md](AGENTS.md) 和 [平台能力矩阵](entry/src/main/ets/platform/API_MATRIX.md)。

## AppGallery Connect 邀请测试

送审上传已签名的 release APP；HAP 用于本地安装。自动送审走 [GitHub Actions 工作流](../../.github/workflows/harmony_test_publish.yml)，在 `main` 上符合路径过滤的鸿蒙或共享内核变更时触发，也可手动触发；纯 Android / Qt 改动不会触发。

- **自动送审**：先验证签名、上传并等新版软件包编译成功，更新版本信息和测试群组，再清理旧测试版（仅发布类型 6）。草稿可直接删除；审核中的先撤销，正在测试或待生效的先停止。旧版预审中、状态未知或清理失败时，不送审新版。审核位尚未释放时只对同一 `versionId` 有限重试。
- **Linux 本地送审**：在本机 `build-profile.json5` 为 `default` 配置 release 签名。AGC 可用服务账号（`AGC_AUTH_MODE=service_account`、`AGC_SA_CREDENTIALS` 指向仓库外的凭据文件）或 API Client（`AGC_CLIENT_ID` 和 `AGC_CLIENT_SECRET`）。可用 `AGC_APP_ID` 明确指定应用；有多个邀请测试群组时指定 `AGC_TEST_GROUP_ID`。凭据和签名不入库。
- 从仓库根目录执行 `python3 tools/publish_harmony_test.py --help` 只查看参数；确认要送审时运行 [本地发布脚本](../../tools/publish_harmony_test.sh)，已有签名 APP 可用 `--app`。本地脚本默认会在上传新版前尝试撤销、停止或删除旧测试版；需要保留旧版时传 `--keep-old-versions`。

**停止旧测试后，旧邀请链接可能暂时无法安装旧包。** 送审请求成功只表示 AGC 已受理；新版须审核通过且进入测试时间才能通过 AppTest 链接安装，最终状态以 AGC 后台为准。
