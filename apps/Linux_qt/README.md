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
- 业务返回值统一是 `QString` JSON envelope（成功是 `ResultEnvelope`，失败是错误
  envelope）：Rust 侧不构造 `QJsonObject`/`QJsonArray`，QML 在调用边界做一次
  `JSON.parse`。原 `src/backend/cxxqt_json_bridge.{h,cpp}` 解析垫片已删除。
- 参数/返回值的 `QString` 两边不同类型（`qmetaobject` 与 `cxx-qt-lib`），
  用迁移文件里的 `from_qstring` / `to_qstring` 转换，不要直接 `.into()`；
  这类中转只应存在于尚未迁移的 `AppBackend` 边界，AppBackend 迁完后删除。
- `apps/windows/qt` 把本目录 `src/` 镜像到 `src/shared` 后重新编译，
  `apps/windows/qt/build.rs` 的 `build_cxx_qt` 必须维护同一份文件清单。

已迁移：`backend/search_backend.rs`（全局搜索）、`backend/agent_cli_backend.rs`
（Agent CLI 清单与选择）、`backend/project_backend.rs`（作品/分卷/章节）、
`backend/annotation_backend.rs`（标注/标签/链接，含跨线程 worker 回包）、
`backend/starmap_backend.rs`（88 个 invokable + 预览 worker 回包）、
`backend/linux_theme_controller.rs`（7 个自定义 READ 属性共用 `scheme_changed`）、
`backend/workspace_backend.rs`（3 属性，两个共用 `workspace_state_changed`）、
`backend/settings_backend.rs`（20 个 READ/WRITE 属性 + 5 个通知信号）、
`backend/agent_runtime_backend.rs`（13 个只读属性 / 10 个信号 / 17 个方法；
后台结果经 `AgentRuntimeDispatcher` 用 `CxxQtThread::queue` 回主线程）、
`backend/sync_backend.rs`（19 个属性 / 5 个信号 / 19 个方法；后台同步结果经
`SyncUiNotifier` 回投，`QPointer<SyncBackend>` 已从整个同步执行链移除）、
`backend/editor_backend.rs`（65 个 invokable / 15 个信号 / 3 个自定义 READ 属性；
10 个异步回包经 `CxxQtThread::queue` 回到 GUI 线程，业务层 `EditorBackendRust`
不再依赖 QObject，信号以 `EditorEvent` 入队后由包装层统一发出）、
`backend/app_backend.rs`（业务本体不再是 QObject，QML 门面 `AppBackendObject`
只转发 6 个平台方法 + 2 个属性；同步结果回投彻底去掉 `QPointer<AppBackend>`，
只走 `SyncUiRef`）。

迁移一个域的做法（已跑通两遍）：业务逻辑留在 `XxxRust` 结构体上，QObject 包装层
只做「Pin 上调用业务方法 → 需要时发一次通知」；业务方法拿不到 Pin 时用
`*_pending: Cell<bool>` 记账，包装层调用返回后 `flush_*()` 发信号。

所有业务 QObject（含两个星图模型与导航树）都已迁到 CXX-Qt；只剩
`src/native/` 下以 `QQuickItem` 为基类的自绘原生项（`starmap_circle_clip` /
`starmap_edge_layer` / `starmap_grid_item` / 编辑器 item）仍用 `qmetaobject`，
它们属于「原生 QSG 渲染项」这条后续支线。模型迁移的清单（API 已从 crate
源码核实，两个模型都按它落地）：

1. bridge 里声明 Qt 基类：`unsafe extern "C++" { include!(<QtCore/QAbstractItemModel>);
   type QAbstractItemModel; }`，模型写成
   `#[base = QAbstractItemModel] type StarmapLibraryModel = super::StarmapLibraryModelRust;`
   （`cxx-qt-gen-0.10.0/src/parser/qobject.rs` 的 `base_class`/`parse_base_type`；
   不带 `#[qobject]` 时必须写 `#[base]`，否则解析直接报错）。
2. 六个虚函数用 `#[cxx_override]` 声明，签名按 Qt：
   `index(row: i32, column: i32, parent: &QModelIndex) -> QModelIndex`、
   `parent(index: &QModelIndex) -> QModelIndex`、`row_count(parent: &QModelIndex) -> i32`
   （`cxx_name = "rowCount"`）、`column_count`、`data(index: &QModelIndex, role: i32) -> QVariant`
   （`cxx_qt_lib::QVariant`）、`role_names() -> QHash<QHashPair_i32_QByteArray>`
   （`cxx-qt-lib-0.10.0/src/core/mod.rs` 已导出 `QHashPair_i32_QByteArray`）。
3. `createIndex` / `beginResetModel` / `endResetModel` / `dataChanged` 是基类的
   protected 成员：用 `#[inherit]` 在 bridge 里声明即可调用
   （`cxx-qt-gen-0.10.0/src/parser/cxxqtdata.rs` 的 `ParsedInheritedMethod`），
   不需要额外 C++ shim；原来 qmeta 的 `index.id()` 换成 `QModelIndex::internal_id()`。
4. 库模型直接持有 `AppRef` 调 `list_starmap_library_json`，不再经
   `backend_ptr` + `cpp!` + `QMetaObject::invokeMethod` 反射；全局库与作品库
   各一个实例（`starmapGlobalLibraryModel` / `starmapProjectLibraryModel`），
   由 `main.qml` 显式传给 `StarMapWorkspace`，再分发给两个
   `StarMapLibraryPanel`——rows 与 expanded_folders 是界面状态，不能共享。
   素材库模型是扁平列表，基类用 `QAbstractListModel`、只覆写
   `rowCount`/`data`/`roleNames`（`index`/`parent`/`columnCount` 交给基类，
   有效父索引下 `rowCount` 自然返回 0，符合 Qt 扁平模型契约）；reset 通知用
   `unsafe extern "RustQt"` 里的 `#[inherit]` `beginResetModel`/`endResetModel`，
   `QHash<i32, QByteArray>` 用 `QHashPair_i32_QByteArray`。
5. QML 侧两个模型都是直接实例化（`qml/StarMapLibraryPanel.qml:50`、
   `qml/StarMapNavigationTree.qml:68`），且各只有一处、各调一次
   `set_backend_ref(root.starmapBackendRef)`；cxx-qt 下没有 `qml_register_type`
   的等价物，走上下文属性最省事：`mod.rs` 建模型 + `engine.set_property`，
   QML 侧 `StarMapLibraryPanel` 改成 `required property var libraryModel`，
   再删 `main.rs:728-740` 的两处注册。

`qmetaobject` 的 `QString`/`QJson*` 与 `QmlEngine`
引导仍被大面积使用，不属于这轮对象模型迁移的范围。Issue #1072 修订后的迁移路线（能力已从 `cxx-qt-gen
0.10` 源码核实，不再是缺口）：

- **计算属性**：`#[qproperty(T, name, READ = getter, WRITE = setter, NOTIFY =
  signal, cxx_name = "旧QML名")]`。getter/setter/signal 都在 `extern "RustQt"`
  里声明、在 `impl qobject::X` 里实现，getter 每次从 `AppRef`/`DomainSnapshot`
  实时计算，所以 live getter 语义能原样保留，不必先改成缓存再发布。
- **共享通知**：同一个 `#[qsignal]` 可以同时作为多个属性的 NOTIFY；配合
  `cxx_name` 固定 Qt 侧信号名，QML 的 `Connections` / `onXxxChanged` 不用改。
- **可变 receiver**：只读方法用 `self: &X`，写方法用 `self: Pin<&mut X>`。
  旧 QML 函数名用 `#[cxx_name = "旧名"]` 固定。
- **模型**：cxx-qt-lib 只提供 `QModelIndex` / `QPersistentModelIndex`，基类
  要在 bridge 里声明 Qt 自己的头（`include!(<QtCore/QAbstractItemModel>)`）后
  用 `#[base = QAbstractItemModel]` + `#[cxx_override]` 实现虚函数；
  `#[inherit]` 生成的是**生成类的成员包装**，因此能调用 protected 的
  `createIndex` / `beginResetModel` / `dataChanged`，不需要额外 C++ shim。
- **静态守卫**：方法写进 `impl qobject::X` 却漏写 bridge 声明时 Rust 仍能编译，
  只在 QML 运行期报 “is not a function”；`tools/check_qt_cxxqt_surface.py`
  比对 QML 调用面与 bridge 声明，并检查迁移文件是否同时登记进 Linux/Windows
  的 `CxxQtBuilder::files([...])`（漏登记只在链接期报 undefined symbol）。
  运行期还有 `tests/qt_runtime_qml_context_properties.rs`：注入后按
  `QMetaObject::indexOfMethod/indexOfProperty/indexOfSignal` 逐个点名方法、
  属性与信号（属性名/信号名写错同样只在 QML 里静默失效）；再用真实
  `QQmlEngine` 按上下文名建组件，把 `qml/` 里实际用到的成员逐个绑定，
  缺失成员会读回 `missing`（`Component.onCompleted` 在测试线程没有事件
  循环，不能用）。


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
