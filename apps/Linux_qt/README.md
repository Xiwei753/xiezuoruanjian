# Linux Qt 客户端

正文回放由 Core 提供章节时间线；切换步骤时不把当前来源设备传回查询。设备名随步骤显示，仅导出本步记录时选择其证明链。

Linux 与 [Windows Qt](../windows/qt/README.md) 共用这里的 QML、编辑器、星图和平台无关后端。各平台只装配各自的窗口、输入、渲染与系统集成；业务规则在 Rust Core。

同步页与全局提示共用 Core 的自动重试等待消息，不把等待显示为同步完成。

## 本地构建

需要 Rust、C++17 编译器、pkg-config、Qt 6.10+ 开发包（Qt Base、Declarative、Tools）、KF6 ColorScheme 开发包和 OpenSSL 开发包。Fedora 的 KF6 包名为 `kf6-kcolorscheme-devel`，Debian 系为 `libkf6colorscheme-dev`。自定义 Qt 安装可通过 `QMAKE`、自定义 ColorScheme 头文件可通过 `KF6_COLORSCHEME_INCLUDE_DIR` 指定。

从仓库根目录启动：

```bash
cargo run -p sujian-linux-qt
```

Qt 版本门槛与构建选项以 [build.rs](build.rs) 为准；发行版依赖与打包环境以仓库的 [CI 工作流](../../.github/workflows/) 为准。系统 Qt 版本过低时，使用随包部署 Qt/KF6 的 AppImage。

## 从桌面窗口到 Core

[main.rs](src/main.rs) 注册 QRC、翻译和 `Sujian 1.0` 的编辑器、星图 Quick Item，创建 `BackendRuntime`，将后端注入 QML root context 后加载 `qrc:/main.qml`。QML 持有页面、焦点、动画与布局。领域 QObject 把请求交给 Core，文件、同步、统计等业务结果再通过模型、属性通知或完成信号返回 UI。正文输入通过 Quick Item 直接交给 Core 编辑内核，保存与统计通过编辑事实接入后端。

| 要维护的功能 | 源码与模块说明 |
| --- | --- |
| 页面、控件、列表、跨端视觉参考 | [QML 索引](qml/README.md) · [宽屏 UI 参考](../../docs/ui/reference/widescreen/README.md) |
| QObject 与 Core 服务、异步结果 | [backend](src/backend/README.md) · [Rust Core](../../core/writer_core/README.md) |
| 输入法、命中、排版与编辑器绘制 | [editor](src/editor/README.md) · [sujian_editor_item](src/sujian_editor_item/README.md) |
| 星图场景、几何与镜头 | [starmap_view](src/starmap_view/README.md) · [原生图层](src/native/README.md) |
| 窗口、剪贴板、桌面设置与系统服务 | [platform](src/platform/README.md) · [Linux Rust 适配](../../platform/rust/linux/README.md) |
| CLI 选择、会话及子进程 | [agent_cli](src/agent_cli/README.md) · [agent_runtime](src/agent_runtime/README.md) |

## 依赖和构建边界

- Qt 版本由本机开发包决定。[build.rs](build.rs) 探测 Core、Gui、Qml、Quick、QuickControls2，最低 6.10，以 C++17 编译 `cpp!` 与 KF6 配色桥，使用 `lrelease` 生成翻译；探测、翻译、KF6、着色器校验与构建身份注入按职责分在 [build_support/](build_support/)，构建流程与 rerun 清单仍留在 [build.rs](build.rs)。QML 引入的 Kirigami、Kirigami Addons、Qt Quick Controls 样式等运行时模块也必须随系统或发行包提供。[Qt 6.10](https://doc.qt.io/qt-6.10/) · [Kirigami API](https://api.kde.org/kirigami-index.html)
- [Cargo.toml](Cargo.toml) 选择 `writer_core/git-https`、`github-api` 和 Linux 适配层，`ai` 单独映射 Core 同名 feature。[Cargo.lock](../../Cargo.lock) 锁定 cxx 1.0.205、cxx-qt/cxx-qt-lib/cxx-qt-build 0.10.0、qmetaobject 0.2.10、cpp 0.5.11。CXX-Qt 为领域 QObject/模型生成元对象代码；qmetaobject 仍负责 QML 引擎、QRC 和手写 Quick Item。[CXX-Qt 0.10.0 API](https://docs.rs/cxx-qt/0.10.0/cxx_qt/) · [CXX-Qt 示例与构建说明](https://kdab.github.io/cxx-qt/book/)
- 两端的构建脚本读取同一份 [CXX-Qt 源码清单](cxxqt_bridge_files.txt)。新增桥登记一次；新增 QML 资源须进入 Linux 的 QRC 和 Windows 的资源装配。着色器源和入包的 `.qsb` 在 [native/shaders](src/native/shaders/)。

星图节点单击展开全文、双击原地编辑。卡片保留世界坐标与当前画布缩放；长内容超出画布余量时只滚动卡片内的正文。

Qt 星图左栏只显示画布目录，右侧工具栏的「素材库」显示全局库和当前作品库。新建画布对象保留本体与画布引用，但不会自动成为素材；只有右键星图或节点选择「注册为当前作品素材」或「注册为全局素材」后才进入复用目录。显式登记过的节点可在画布右键「取消同步」，把当前实例改绑到独立本体，其它引用与素材本身不受影响。

正文获得焦点时，Ctrl+F 查找本章未保存的正文，Ctrl+H 打开替换。按 Enter / Shift+Enter 在匹配间循环；全部替换交给 Core 的同一笔编辑事务，一次撤销即可还原。切章关闭面板。正文的章内查找与用于跳转的全局搜索互不共享查询状态。

全局搜索选择结果后，从写作页跳转须等待正文保存回执。关闭或重开搜索、选择新结果时取消上一请求；工作区已切换后也忽略旧回执。设置结果使用 Core 目录，已下线的日志开关和内部设备标识不提供搜索入口。

素材库多选只确认一次，删除按项交给 Core 的释放语义：节点素材先把每个已有画布引用改绑成独立本体，再删除原本体与库归属；星图素材只退出素材库，不删除星图本身。删除完成后统一刷新两个素材库和受影响的画布。

Qt 各入口共用手动同步状态；准备或执行同步时的重复点击只回显「正在同步」，不重复保存、提交或排队。操作状态按 Core DTO 的 camelCase 字段读取，持久历史仍用自己的数据格式。

正文回放在来源行显示该步骤的设备名。Qt 打开工作区时读取系统主机名，并通过 Core 同步显示名称。

星图画布选中节点可用 Del 删除。尚缺共享本体的历史节点显示「节点内容缺失」，不会把内部 ID 当标题。

章节回放可使用当前启用的动态 TTF 演绎真实的插入和删除。Qt 复用只读编辑器的原生布局及 SJHW 绘制层；擦除结束才重新排版，暂停、拖动时间轴或切到不可连续校验的段落时直接显示实际记录。

逐笔回放的软件渲染和 RHI 共用笔迹时间轴、字形位置和静态排版。软件层的原生像素回归见 [qt_software_handwriting_scene.cpp](tests/qt_software_handwriting_scene.cpp)，可在 Qt 开发环境用 `c++ -std=c++20 -fPIC apps/Linux_qt/tests/qt_software_handwriting_scene.cpp $(pkg-config --cflags --libs Qt6Quick) -o /tmp/qt-ink-scene` 编译，再用 `QT_QPA_PLATFORM=offscreen /tmp/qt-ink-scene` 运行。
