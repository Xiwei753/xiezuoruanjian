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

也可以用 DevEco Studio 打开本目录。编译 HAP 前仍须准备 Core 动态库，默认产物为 `entry/src/main/prebuilt/arm64-v8a/libwriter_core_ffi.so`；Windows 的 Rust 构建入口是 [build_harmony.ps1](../../tools/build_harmony.ps1)。CI 的 `CompileArkTS` 不覆盖 Native 链接；完整链接需要 `assembleHap`。

普通 `default` 包不含 DLP 防窥。具备签名权限时，使用 `hvigorw --mode project -p product=acl -p buildMode=debug assembleApp --no-daemon` 构建包含 HAP 与 `privacy_acl` HSP 的完整受限包；单独的 entry HAP 不能替代它。签名及系统 API 边界见 [AGENTS.md](AGENTS.md) 和 [平台能力矩阵](entry/src/main/ets/platform/API_MATRIX.md)。

AppGallery Connect 邀请测试上传 APP，流程见 [邀请测试自动送审](TEST_PUBLISHING.md)；本地发布入口见 [publish_harmony_test.sh](../../tools/publish_harmony_test.sh)。
