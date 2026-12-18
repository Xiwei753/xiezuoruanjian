# Android Agent 指南

Android 目前暂停维护。全局规则见仓库根 `AGENTS.md`；维护历史版本时以源码、Gradle 配置和 `tools/check_android_architecture.py` 为准。

- 不要重新创建旧的全局 `ui/Editor*`、`editor/v2` 或第二套编辑器入口。
- 分层：`:core:designsystem` 只放主题 token 与可复用 Compose 组件；`:core:platform` 只封装 Android 系统能力；`feature/*/data` 不依赖 Compose/Activity/View；`feature/editor/input` 只把 IME、键盘、触摸输入转换为编辑操作；`feature/editor/session` 管会话和 Core 状态；`visual`、`motion`、`render` 只处理显示与动画；UI 不直接调用具体 UniFFI 生成类或 JNA。边界由 `tools/check_android_architecture.py` 扫描。
- 正文修改链路保持一条：输入 → `editor/input` → 编辑事务/interop → Rust Core → Core 返回正文变更与视觉意图 → session/visual/layout/render。IME preedit 是临时状态，Kotlin 不维护第二份可独立保存的正文真相；动画不决定事务结果；光标、排版、窗口坐标、帧时钟属于显示侧，不进入 Core。
- Rust/UniFFI：生成绑定位于 `app/build/generated/writer-uniffi/`，不要手改；原生库只从 `app/build/generated/writer-native/<variant>/<abi>/` 进入 APK，`src/main/jniLibs` 不是正式输入路径。支持 ABI 为 `arm64-v8a`、`x86_64`；AI 与 noAi 是独立 flavor，AI 专项测试放 AI 源集。
- 构建、测试和静态检查命令属于构建；除非用户本轮明确要求，不要执行。入口是 `tools/build_android.sh`、`apps/android/gradlew` 和 `.github/workflows/`，Kotlin/AGP/Compose 实际版本查 `apps/android/gradle/libs.versions.toml`。
