# QML 业务桥与 QObject 生命周期

[BackendRuntime](mod.rs) 创建领域 QObject、星图列表和树模型，并在加载根 QML 前通过 `register_context_properties` 注入。Rust 侧 `cxx::UniquePtr` 持有对象，QML 的上下文引用随运行时使用。新增同类功能扩展对应领域的 QObject，经页面属性传入所需后端。新增桥源文件在[共享桥清单](../../cxxqt_bridge_files.txt)登记。

- [app_backend.rs](app_backend.rs) 和 [app_backend/](app_backend/) 维护桌面工作区上下文。多个领域通过 `AppRef` 调用共享状态。属性 getter 读取 `DomainSnapshot`，成功变更后刷新快照并发出相关 NOTIFY，避免 getter 重新借用正处于变更中的后端。[workspace_backend.rs](workspace_backend.rs) 服务打开工作区，[settings_backend.rs](settings_backend.rs) 服务设置。
- [editor_backend.rs](editor_backend.rs) 接收编辑事实，[chapter_draft.rs](chapter_draft.rs) 和 [chapter_save_queue/](chapter_save_queue/) 协调待存事实、冻结的保存作业以及 Core 回执；对照 session、generation 和 base revision 决定能否确认。写盘/恢复扩展沿用现有队列，持久化和冲突规则在 [Core](../../../../core/writer_core/README.md)。草稿恢复的基线/投影判定、Core ack 对账、归档事务消费与单篇决议按职责分在 [chapter_save_queue/restore_draft/](chapter_save_queue/restore_draft/)，进入项目的入口与活动草稿身份留在 [restore_draft.rs](chapter_save_queue/restore_draft.rs)。
- [project_backend.rs](project_backend.rs)、[annotation_backend.rs](annotation_backend.rs)、[starmap_backend.rs](starmap_backend.rs) 将 QML 的标量或 JSON 请求转换成 Core API 入参；返回使用调用方约定的 DTO/envelope。标注引用关系通过 `request_object_references` 投递到固定标注 worker，以请求 ID 回发 `object_references_ready`；查询合并出向链接与入向回链，QML 不本地拼第二份关系。[starmap_library_model.rs](starmap_library_model.rs)、[starmap_tree_model.rs](starmap_tree_model.rs) 向视图提供 Qt 模型。错误消息/UI 翻译键从 [message_key_mapper.rs](message_key_mapper.rs) 接入。
- [search_backend.rs](search_backend.rs) 在第一条搜索命令到来时启动 worker；搜索 QObject 与 AppBackend 共用这一个 worker，默认构造的空桥不启动线程。GUI 分配 request ID，通过 channel 把查询发给拥有索引的 worker，返回相同 ID；`qt_thread().queue` 将结果送回对象线程发信号。QObject 销毁后投递可以失败。同步、Agent 运行与统计写入分别在对应域管理作业及生命周期。新增异步操作时保留请求身份，QML 只更新对应的结果或模型。[CXX-Qt 0.10.0 CxxQtThread](https://docs.rs/cxx-qt/0.10.0/cxx_qt/struct.CxxQtThread.html) · [Qt 线程归属](https://doc.qt.io/qt-6.10/qobject.html#thread-affinity)
- [agent_runtime_backend.rs](agent_runtime_backend.rs) 和 [agent_runtime_backend/](agent_runtime_backend/) 服务 AI 面板：QML 属性/可调用方法包装与 pending 信号 flush 在 [qml_api.rs](agent_runtime_backend/qml_api.rs)，会话生命周期、Agent 选择与启动上下文、模型目录探测、MCP 作用域、轮次发送取消、运行时事件回投按职责分在其余子模块；CXX-Qt 桥接声明与业务状态结构留在后端文件。

## 星图目录刷新

同一根星图的目录在元信息与根图内容均可读后才替换。暂时读取失败时保留已有行与展开状态并通知界面；换根则先清空旧目录，避免串图。真正的空星图仍可正常加载。

星图写入回执只解析一次，用成功状态和数据决定索引增量刷新；成功但缺少增量所需数据时，仍按现有策略重建索引。

## 同步执行与诊断

桌面同步页使用实际同步与独立诊断入口。 同步历史使用 Core 已匹配的报告，不能把相邻时间的旧报告覆盖到新一轮；诊断归档单独保留原始报告。只读预演保留在 Core 公开动作 `sync.plan.preview`，Qt 不再维护一套未接入界面的预演任务与状态。

## 自动同步调度

同步配置和工作区切换的 Rust 回归测试在 [app_backend.rs](app_backend.rs) 的测试模块中，可用 `cargo test -p sujian-linux-qt --lib backend::app_backend::tests` 定向运行。

[main.qml](../../qml/main.qml) 的定时器每 30 秒唤醒一次；工作区首次打开和窗口从最小化或隐藏恢复可另发起检查。`auto_sync_due` 与 `start_auto_sync` 共用 [sync_operations.rs](sync_operations.rs) 的配置、工作区、凭据和单任务门禁，启动前再核对一次。定时触发遵守持久化间隔（至少 60 秒）；首次打开和交接只按对应条件绕过间隔，不绕过其他门禁。已有任务占用时，交接请求可在任务结束后重试，手动请求优先。

Core 账本无待上传变更且当前不在写作会话时，QML 可跳过写作区保存屏障，直接发起远端 HEAD/版本检查；若发现远端变化，后续仍由 Core 的正常同步处理。其他情况须等待 `preSyncBarrier` 完成正文、最近编辑和设置的保存，再把自动触发交给同一个同步入口。屏障失败不启动同步。当前操作身份、取消和结果仍由 [sync_backend.rs](sync_backend.rs) 与 Core 同步服务管理；新增触发条件应复用这条路径。[Core 同步规则](../../../../core/writer_core/src/sync/README.md)

章节与星图证明回放和导出直接传递 Core 生成的 JSON 文本，QML 解析一次，错误由同一条后端读取通路编码。回放使用工作区打开时的常驻读取 Core，关闭或切换时释放；不经过每次新建实例的普通 getter，也不等待统计时间切片。

[handdrawn_theme.rs](handdrawn_theme.rs) 在设备配置目录复用 Core 的手绘资源槽；设置桥在后台验证／落盘，随后回到 Qt 对象线程更新设置和图标。普通绘制不会重新打开或解析资源包文件。
