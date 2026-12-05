# QML 业务桥与 QObject 生命周期

[BackendRuntime](mod.rs) 创建领域 QObject、星图列表和树模型，并在加载根 QML 前通过 `register_context_properties` 注入。Rust 侧 `cxx::UniquePtr` 持有对象，QML 的上下文引用随运行时使用。新增同类功能扩展对应领域的 QObject，经页面属性传入所需后端。新增桥源文件在[共享桥清单](../../cxxqt_bridge_files.txt)登记。

- [app_backend.rs](app_backend.rs) 和 [app_backend/](app_backend/) 维护桌面工作区上下文。多个领域通过 `AppRef` 调用共享状态。属性 getter 读取 `DomainSnapshot`，成功变更后刷新快照并发出相关 NOTIFY，避免 getter 重新借用正处于变更中的后端。[workspace_backend.rs](workspace_backend.rs) 服务打开工作区，[settings_backend.rs](settings_backend.rs) 服务设置。
- [editor_backend.rs](editor_backend.rs) 接收编辑事实，[chapter_draft.rs](chapter_draft.rs) 和 [chapter_save_queue/](chapter_save_queue/) 协调待存事实、冻结的保存作业以及 Core 回执；对照 session、generation 和 base revision 决定能否确认。写盘/恢复扩展沿用现有队列，持久化和冲突规则在 [Core](../../../../core/writer_core/README.md)。
- [project_backend.rs](project_backend.rs)、[annotation_backend.rs](annotation_backend.rs)、[starmap_backend.rs](starmap_backend.rs) 将 QML 的标量或 JSON 请求转换成 Core API 入参；返回使用调用方约定的 DTO/envelope。[starmap_library_model.rs](starmap_library_model.rs)、[starmap_tree_model.rs](starmap_tree_model.rs) 向视图提供 Qt 模型。错误消息/UI 翻译键从 [message_key_mapper.rs](message_key_mapper.rs) 接入。
- 以 [search_backend.rs](search_backend.rs) 为例，GUI 分配 request ID，通过 channel 把查询发给拥有索引的 worker，返回相同 ID；`qt_thread().queue` 将结果送回对象线程发信号。QObject 销毁后投递可以失败。同步、Agent 运行与统计写入分别在对应域管理作业及生命周期。新增异步操作时保留请求身份，QML 只更新对应的结果或模型。[CXX-Qt 0.10.0 CxxQtThread](https://docs.rs/cxx-qt/0.10.0/cxx_qt/struct.CxxQtThread.html) · [Qt 线程归属](https://doc.qt.io/qt-6.10/qobject.html#thread-affinity)
