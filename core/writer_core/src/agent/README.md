# Agent 会话

[AgentConversation](conversation.rs) 记录作品、Agent/模型偏好、原生会话身份和按 sequence 排列的轮次。每个 `AgentTurn` 保存用户输入、助手消息分段、工具事件、运行状态及时间；工具输入/输出 JSON 是协议载荷。轮次上的启动路径、协议、模型与 native session id 允许恢复该次执行的上下文。

[AgentConversationStore](conversation_store.rs) 接受应用数据根，按会话 ID 读写 `agent/conversations/<id>.json`；写入使用工作区锁与原子替换，列表可按作品过滤，并只在内存中迁移旧会话；单独打开时才写回转换后的记录。打开已有记录、保存和关闭通过 [agent_ops.rs](../api/service/agent_ops.rs)，进程退出/取消的终态由平台运行时与轮次状态对应。

同级 [ai_service.rs](../ai_service.rs) 定义 `AiProviderConfig`、消息/工具 DTO、请求载荷和流式缓冲。会话存储不启动外部进程；桌面的 [Agent CLI](../../../../apps/Linux_qt/src/agent_cli/README.md) 与[会话运行时](../../../../apps/Linux_qt/src/agent_runtime/README.md) 实现启动、协议读写与回调。新增持久字段时检查 serde 默认值及旧会话的读取路径。[Serde 容器与字段属性](https://serde.rs/attributes.html)
