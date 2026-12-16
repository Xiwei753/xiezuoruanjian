# 发行打包

| 产物 | 装配入口和交付内容 |
| --- | --- |
| RPM | [build-rpm.sh](rpm/build-rpm.sh) 与 [spec](rpm/sujian.spec)定义编译输入、安装路径、桌面条目、AppStream、模型和授权文件。 |
| DEB / Arch | [DEB](deb/build-deb.sh)和 [Arch](arch/build-arch.sh)共用 [stage-native-package.sh](linux/stage-native-package.sh)准备安装树；再分别生成 deb 或按 [PKGBUILD](arch/PKGBUILD)打包。共享树中的启动器、MCP、运行库、模型和许可应在此处同步修改。 |
| AppImage | [build-appimage.sh](linux/build-appimage.sh)准备 AppDir，收集 Qt/QML 依赖，并安装仓库的 [AppRun](linux/AppRun-appimage.sh)。Qt 和 stdio MCP 由不同入口启动。 |
| Windows x64 安装程序 | [构建与部署脚本](../apps/windows/qt/scripts/)装配 Qt/KDE 和校对资源，由 [Inno Setup 脚本](../apps/windows/qt/installer/sujian.iss)打成单个 `setup.exe`。[客户端文档](../apps/windows/qt/README.md) |
| HarmonyOS HAP | [客户端工程](../apps/harmony/README.md)用 Hvigor 与 Native 工具链组装。源自 Rust 和校对模型的资源由[构建工具](../tools/README.md)准备。 |
| 历史 Android APK | [Android](../apps/android/README.md)由 Gradle 组装绑定、ABI 库和 assets。 |

跨格式的模型清单、缓存与来源见[校对资源](correction/README.md)。Linux Qt 编译所需的系统开发包和运行时边界见[共享客户端](../apps/Linux_qt/README.md)。发行流水线的实际参数见[仓库工作流](../.github/workflows/)。此目录中的 apple、google-play 和 web 子目录保存对应尺寸的图标。
