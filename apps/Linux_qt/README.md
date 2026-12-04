# Linux Qt 客户端

Linux 与 [Windows Qt](../windows/qt/README.md) 共用这里的 QML、编辑器、星图和平台无关后端。各平台只装配各自的窗口、输入、渲染与系统集成；业务规则在 Rust Core。

## 本地构建

需要 Rust、C++17 编译器、pkg-config、Qt 6.10+ 开发包（Qt Base、Declarative、Tools）、KF6 ColorScheme 开发包和 OpenSSL 开发包。Fedora 的 KF6 包名为 `kf6-kcolorscheme-devel`，Debian 系为 `libkf6colorscheme-dev`。自定义 Qt 安装可通过 `QMAKE`、自定义 ColorScheme 头文件可通过 `KF6_COLORSCHEME_INCLUDE_DIR` 指定。

从仓库根目录启动：

```bash
cargo run -p sujian-linux-qt
```

Qt 版本门槛与构建选项以 [build.rs](build.rs) 为准；发行版依赖与打包环境以仓库的 [CI 工作流](../../.github/workflows/) 为准。系统 Qt 版本过低时，使用随包部署 Qt/KF6 的 AppImage。

Qt 对象只在所属线程使用；后台结果排回对象线程。Linux 和 Windows 的 CXX-Qt 源文件登记分别由两端的 `build.rs` 管理。
