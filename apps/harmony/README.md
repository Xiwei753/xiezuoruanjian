# HarmonyOS 客户端

正文回放由 Core 提供章节时间线；切换步骤时不把当前来源设备传回查询。设备名随步骤显示，仅导出本步记录时选择其证明链。

素笺的 HarmonyOS 原生 ArkTS 客户端，经 Native Bridge 接入 Rust Core。API 26+ 的动态手写字体沿用原生编辑器，见[正文字体](entry/src/main/ets/feature/editor/README.md#本地正文字体1080)。工具链目录名不代表支持 OpenHarmony；应用安装基线和目标 SDK 见 [构建配置模板](build-profile.template.json5)。

同步等待自动重试时使用 Core 的提示键，保留上次实际同步结果；手动同步仍可尝试。

## 构建

### 客户端与 Core 的装配

[EntryAbility](entry/src/main/ets/entryability/README.md) 将 Ability 上下文注入应用并装载 `pages/Index`。[ArkTS 模块索引](entry/src/main/ets/README.md) 从导航、页面到具体调用方列出入口。作品首页首次加载时收集沙箱目录、设备标识、语言、时区和网络状态，初始化 Native Core。业务数据的文件格式见 [Core](../../core/writer_core/README.md)，ArkUI 持有窗口、手势、IME 预编辑及用于呈现的快照。宽屏设计稿见 [UI 参考](../../docs/ui/reference/widescreen/README.md)。

[ArkTS Bridge](entry/src/main/ets/corebridge/README.md) 导入 `libwriter_core.so`。这个名称对应 CMake 的 `writer_core_napi`，由 C++ 注册 Node-API 方法，链接 Rust 的 `libwriter_core_ffi.so`。校对的 ORT 运行时与内置资源随包装配，见 [Native 链接配置](entry/src/main/cpp/CMakeLists.txt)、[Rust 平台适配](../../platform/rust/harmony/README.md) 和[校对资源](../../packaging/correction/README.md)。

两个产品都面向 HarmonyOS，工程模板将最低系统设为 API 12，目标 SDK 设为 26.0.0。运行设备上的接口可用性另按 API Level、SystemCapability、用户授权及签名资格判断，见 [API_MATRIX](entry/src/main/ets/platform/API_MATRIX.md)。普通包和 ACL 产品的 provider 由 entry target 的 sourceRoots 装配。[构建配置模板](build-profile.template.json5) · [entry 配置](entry/build-profile.json5)

### 本地构建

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

### 本地静态检查

Linux 可以使用独立的 Command Line Tools；本机常见位置是 `$HOME/.harmony-cli`（以实际解压目录为准）。仅把 `bin` 放进 `PATH` 还不够，`devecocli` 需要显式设置 `DEVECO_CLI_CLT_PATH` 才能定位内嵌 SDK；否则 `hms_setup` 可能误报没有工具链。

```bash
export HARMONY_CLI_HOME="$HOME/.harmony-cli"
export DEVECO_CLI_CLT_PATH="$HARMONY_CLI_HOME"
export DEVECO_SDK_HOME="$HARMONY_CLI_HOME/sdk"
export PATH="$HARMONY_CLI_HOME/tool/node/bin:$HARMONY_CLI_HOME/bin:$PATH"

cd apps/harmony
node validate.mjs
codelinter -f json -o /tmp/codelinter-report.json
python3 ../../tools/check_codelinter_report.py /tmp/codelinter-report.json
hvigorw --mode module -p module=entry@default -p product=default -p buildMode=debug default@CompileArkTS
```

CI 的鸿蒙静态门禁以 `validate.mjs`、`codelinter` 报告和 `CompileArkTS` 为准。`devecocli check arkts` 不套用 target 的 `sourceRoots`，会把 `entry/ets/...` 形式的 Provider import 误报为找不到模块（例如 `ShoulderSurfingProvider`）；不要据此改回相对 import，否则会破坏 default/acl 的 target 覆盖。

普通 `default` 包不含 DLP 防窥。具备签名权限时，使用 `hvigorw --mode project -p product=acl -p buildMode=debug assembleApp --no-daemon` 构建包含 HAP 与 `privacy_acl` HSP 的完整受限包；单独的 entry HAP 不能替代它。签名及系统 API 边界见 [AGENTS.md](AGENTS.md) 和 [平台能力矩阵](entry/src/main/ets/platform/API_MATRIX.md)。

## 真机无线安装

**装机约定：** 收到「装机」后，先检查本机已有的 HDC 连接和这次构建的签名包。核对目标和版本后直接覆盖安装，确认成功再一次性报结果。连接不上时先用已有地址重连、核对网络；只有需要手机端确认授权、提供当前地址或决定是否处理签名冲突时，再请用户做对应的一步。

1. 电脑和手机连到同一 Wi-Fi。手机打开「设置 → 系统 → 开发者选项 → 无线调试」，记下页面当前显示的 **IP 地址和端口**。本机长期使用的 Pocket 2 在固定网络下为 `192.168.43.19:46857`；网络和无线调试会话不变时这个地址不变，只有换网络或重新配对后才以手机页面为准。`8710` 是电脑端 HDC 服务的默认端口。
2. 先复用已有连接；`hdc list targets` 只列出已知目标。没有在线目标时用上面的固定地址主动连接，首次连接时在手机上确认授权。

```bash
target='192.168.43.19:46857'   # 固定网络下的现有地址；换网络或重新配对后改成手机页面显示的值
hap='/实际路径/entry-default-signed.hap'
hdc tconn "$target"
hdc list targets -v
hdc -t "$target" shell param get const.product.model
```

3. 核对目标显示 `Connected` 且型号与预期一致，再安装。调试签名的 HAP 要选用包含此设备的 Profile。

```bash
hdc -t "$target" install -r "$hap"
```

`-r` 用于保留应用数据的覆盖安装。等到 HDC 明确返回安装成功再报告完成；签名或版本冲突时，保留已安装版本并报告错误，别自动卸载。参见[华为 HDC 文档](https://developer.huawei.com/consumer/cn/doc/HarmonyOS-Guides/hdc/)。

## AppGallery Connect 邀请测试

GitHub 邀请测试发布暂时以服务账号运行。更新应用元数据的步骤固定并校验仍支持该认证的华为旧版 CLI；新版 npm CLI 不再支持服务账号。编译和上传仍是不同步骤，元数据更新失败会停止发布。

送审上传已签名的 release APP；HAP 用于本地安装。自动送审走 [GitHub Actions 工作流](../../.github/workflows/harmony_test_publish.yml)，在 `main` 上符合路径过滤的鸿蒙或共享内核变更时触发，也可手动触发；纯 Android / Qt 改动不会触发。

只打包取回可手动运行 [HarmonyOS Package Only](../../.github/workflows/harmony-package-only.yml)：填入触发时已在 `main` 上的完整提交 SHA 和 age 公钥，下载加密的 APP 产物。不填签名选项时构建未签名包；这个流程不上架、不送审。

- **自动送审**：先验证签名、上传并等新版软件包编译成功，更新版本信息和测试群组，再清理旧测试版（仅发布类型 6）。草稿可直接删除；审核中的先撤销，正在测试或待生效的先停止。旧版预审中、状态未知或清理失败时，不送审新版。审核位尚未释放时只对同一 `versionId` 有限重试。
- **Linux 本地送审**：在本机 `build-profile.json5` 为 `default` 配置 release 签名。AGC 可用服务账号（`AGC_AUTH_MODE=service_account`、`AGC_SA_CREDENTIALS` 指向仓库外的凭据文件）或 API Client（`AGC_CLIENT_ID` 和 `AGC_CLIENT_SECRET`）。可用 `AGC_APP_ID` 明确指定应用；有多个邀请测试群组时指定 `AGC_TEST_GROUP_ID`。凭据和签名不入库。
- 从仓库根目录执行 `python3 tools/publish_harmony_test.py --help` 只查看参数；确认要送审时运行 [本地发布脚本](../../tools/publish_harmony_test.sh)，已有签名 APP 可用 `--app`。本地脚本默认会在上传新版前尝试撤销、停止或删除旧测试版；需要保留旧版时传 `--keep-old-versions`。

**停止旧测试后，旧邀请链接可能暂时无法安装旧包。** 送审请求成功只表示 AGC 已受理；新版须审核通过且进入测试时间才能通过 AppTest 链接安装，最终状态以 AGC 后台为准。

写作底栏和统计页共用 Core 的会话平均时速，首笔已验证输入开始计时，切页和休息计入用时。统计页只使用本机已保存的会话区间与原有写作事件，旧版未记录的休息时间不补算。
