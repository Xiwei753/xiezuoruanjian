# Linux Qt 客户端

本目录是素笺写作的 Linux 原生客户端，使用 Rust、Qt6 和 QML。

## 职责

- 提供 Linux 界面、输入法、排版、渲染、动画和系统集成。
- 通过 `writer_core` 使用工作区、作品、章节、设置、同步和统计能力。
- 不在 QML 或平台适配层复制业务规则和磁盘格式。
- Qt 对象只在所属线程访问，后台任务通过消息或 queued callback 返回结果。

## Qt 绑定

Qt 对象正在按域从 `qmetaobject` 迁到 CXX-Qt（`cxx-qt` 0.10）；两套绑定在迁移
期间共存于同一个二进制，尚未迁移的域继续用 `qt_base_class!` / `qt_method!`。

- 被迁移的源文件在 `build.rs` 的 `CxxQtBuilder::new().files([...])` 里登记；
  漏登记只会丢掉 C++ 侧实现，不会被 Rust 类型检查拦住。
- 迁移完成一个域的判据：该文件不再出现 `qt_base_class!` / `qt_method!` /
  `qt_signal!` / `qt_property!`；`BackendRuntime` 改用
  `cxx::UniquePtr<qobject::X>` 持有；QML 上下文属性用
  `QVariant::fromValue(QObject*)` 注入。
- QML 调用点不改：Q_INVOKABLE 名字与原 `qt_method!` 一致；signal 在 C++ 侧是
  snake_case，`Connections` 里写 `function onResults_ready(...)`。
- 属性用 `#[qproperty(T, name)]` 声明，QML 侧属性名保持原来的 snake_case；通知
  信号由生成器定名 `<属性名>Changed`（如 `inventory_jsonChanged`），所以 QML 的
  `Connections` 要写成 `onInventory_jsonChanged` / `onLast_errorChanged`。
- 跨线程发射用 `impl cxx_qt::Threading for X {}` + `qt_thread.queue(...)`，
  不再用 `qmetaobject::queued_callback` + `QPointer`。
- 返回值仍是 `QJsonObject` 的方法：cxx-qt-lib 没有“JSON 文本 → QJsonObject”的
  构造入口，用 `src/backend/cxxqt_json_bridge.{h,cpp}` 的垫片解析，别为此改 QML
  契约。垫片不是 `.rs`，Windows 端由 `build.rs` 显式镜像。
- 参数/返回值的 `QString` 两边不同类型（`qmetaobject` 与 `cxx-qt-lib`），
  用迁移文件里的 `from_qstring` / `to_qstring` 转换，不要直接 `.into()`。
- `apps/windows/qt` 把本目录 `src/` 镜像到 `src/shared` 后重新编译，
  `apps/windows/qt/build.rs` 的 `build_cxx_qt` 必须维护同一份文件清单。

已迁移：`backend/search_backend.rs`（全局搜索）、`backend/agent_cli_backend.rs`
（Agent CLI 清单与选择）、`backend/project_backend.rs`（作品/分卷/章节）、
`backend/annotation_backend.rs`（标注/标签/链接，含跨线程 worker 回包）、
`backend/starmap_backend.rs`（88 个 invokable + 预览 worker 回包）。

其余域仍走 `qmetaobject`，原因不是工作量，而是能力缺口：

- `workspace_backend` / `linux_theme_controller` / `settings_backend` /
  `sync_backend` / `agent_runtime_backend` / `editor_backend` 的属性是 live
  getter（每次实时读 `AppBackend`）。`#[qproperty]` 只能存字段，1:1 迁移会把
  实时读变成缓存；要迁必须先定“缓存 + 发布”或“QML 显式刷新”的策略。
- `starmap_tree_model` / `starmap_library_model` 是 `QAbstractItemModel`
  子类，cxx-qt-lib 0.10 只提供 `QModelIndex` / `QPersistentModelIndex`，
  没有模型基类封装。
- 桥接方法写进 `impl qobject::X` 但漏写 `extern "RustQt"` 声明时 Rust 仍能
  编译，只在 QML 运行期报 “is not a function”；
  `tests/qt_runtime_qml_context_properties.rs` 用 QMetaObject 抽查每个已迁移域
  的 QML 入口，新增域时把入口方法名加进那张表。


## 环境

需要：

- Rust stable；
- Qt 6 开发环境；
- 支持 C++17 的编译器。

运行：

```bash
cargo run -p sujian-linux-qt
```

平台相关构建参数以 `Cargo.toml`、`build.rs` 和工作流为准，不在本文档维护发行版路径清单。

全局架构见 [技术路线](../../docs/TECHNICAL_ROUTE.md)。
