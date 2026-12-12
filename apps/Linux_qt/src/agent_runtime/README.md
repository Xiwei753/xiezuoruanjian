# 桌面 Agent 会话与进程

[AgentRuntimeBackend](../backend/agent_runtime_backend.rs) 接收 QML 的对话操作，从[发现清单](../agent_cli/README.md)取得实际启动路径，并为当前工作区、作品和会话准备 `AgentLaunchContext`。QML 包装与信号 flush 在 [qml_api.rs](../backend/agent_runtime_backend/qml_api.rs)，运行时事件落库与 Qt 回投在 [events.rs](../backend/agent_runtime_backend/events.rs)，其余业务职责见 [agent_runtime_backend/](../backend/agent_runtime_backend/)。[AgentSessionManager](session.rs) 的 `ensure_session` 核对执行者及会话身份，决定复用、恢复或关闭旧适配器；模型可在复用的会话中按轮更新。

| 边界 | 实现与接口 |
| --- | --- |
| 协议及请求 | [AgentAdapter](adapter.rs) 定义 prompt、cancel、权限答复与关闭。[acp.rs](acp.rs) 驱动 OpenCode 的 ACP `session/new`、`session/load`、`session/prompt`：会话建立与轮次状态在 [acp.rs](acp.rs)，模型配置解析与发布在 [acp/session_config.rs](acp/session_config.rs)，`AgentAdapter` 的按轮次协议在 [acp/adapter_impl.rs](acp/adapter_impl.rs)；[codex.rs](codex.rs) 驱动 Codex app-server 的 thread/turn 接口。两个适配器共用 [rpc.rs](rpc.rs) 的 stdio JSON-RPC。外部 CLI 独立安装，能力要以实际探测和握手为准。[ACP 会话规范](https://agentclientprotocol.com/protocol/session-setup) · [Codex app-server](https://developers.openai.com/codex/app-server/) |
| 事件与历史 | [events.rs](events.rs) 定义 `RuntimeEvent`、`EventSink`、MCP 启动描述等。回调携带固定 turn ID、conversation ID、执行者和会话 generation，让后端区分迟到的事件。会话记录/轮次由 [Core agent](../../../../core/writer_core/src/agent/README.md) 管理。 |
| 进程 | [process_supervisor.rs](process_supervisor.rs) 的所有者线程负责 spawn、等待及回收子进程。会话退出、替换或析构走 `shutdown(CloseReason)`；取消通过指定 turn ID 交给适配器，区分已结束和等待远端确认。 |
| 工具与文件访问 | [mcp_binding.rs](mcp_binding.rs) 为当前作品准备 MCP scope 与 broker，[workspace_access.rs](workspace_access.rs) 管理 Linux 会话的工作目录及访问范围。Windows 在自己的覆盖目录提供宿主及 MCP 传输适配；工具实现见 [sujian-mcp](../../../sujian_mcp/README.md)。 |
