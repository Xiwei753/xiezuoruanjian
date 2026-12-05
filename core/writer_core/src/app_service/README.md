# 面向平台的应用服务

[WriterAppService](mod.rs) 拥有 `WriterCoreApi`、互斥保护的 `TextEditSessionRegistry` 和可更新的网络状态；带能力的构造入口还接收 `PlatformInit` 与传输/安全存储实现。路径、设备 ID 和网络状态从同一服务实例读取。绑定应保留此实例，使连续编辑命中同一会话。

[text_edit_session_ops.rs](text_edit_session_ops.rs) 将打开、编辑和重置请求分派给注册表并返回 DTO。普通业务操作按域转发，例如 [volume_chapter_ops.rs](volume_chapter_ops.rs) 连接章节持久化，[sync_ops.rs](sync_ops.rs) 连接全量同步，[annotation_ops.rs](annotation_ops.rs) 连接对象引用。输入、锁和 I/O 错误以 `WriterError` 返回。平台线程归属由绑定负责；会话注册表的锁仅保护其内部状态。

新增平台调用优先检查[公共 API](../api/README.md)及相邻 `*_ops.rs`；生成接口与特例见[生成器说明](../../../../tools/bridge_codegen/README.md)。
