# 素笺本地 MCP 服务

外部 AI 客户端启动独立进程，通过 stdio 的 JSON-RPC 读取已授权的写作资料、编辑星图及注解元数据。正文读取和文本锚点是不同操作，后者以 UTF-8 字节范围标记现有正文。安装包的启动参数见[用户入口](../../README.md#linux-安装包中的-mcp)。

| 入口 | 调用链 |
| --- | --- |
| [main.rs](src/main.rs) | 解析数据根、独立作品根、授权作品及根画布/路径；校验后构造服务。stdio 的 stdout 留给协议，诊断写 stderr。Unix 的 broker 在 Unix socket 接受连接，每个连接产生独立 Tokio 任务；stdio bridge 转发字节。 |
| [server.rs](src/server.rs) | SujianMcpServer 持有可克隆的 McpContext，ServerHandler 声明 tools 能力与服务信息；连接交给 rmcp::serve_server。 |
| [tools.rs](src/tools.rs) | 带 JsonSchema 的参数结构定义输入，tool_router 与各方法的 tool 属性提供工具名称与说明。读工具包括作品、章节、检索和贡献统计；写工具包括节点、绑定、标签、链接及章节锚点。 |
| [context.rs](src/context.rs) | 根据固定根目录创建 WriterCoreApi；require_project_scope、require_starmap_scope 及 Core 的路由校验限制每次调用。route_key 用于诊断，活动画布由根和路径段解析。 |

以星图编辑为例，工具解析参数并验证目标，通过 write_audited 在 MutationContext::mcp 下调用 [Core API](../../core/writer_core/src/api/README.md)。成功提交后将对象 ID、revision、作用域、执行者和耗时追加至应用数据根的 `app-meta/mcp-audit.local.jsonl`。失败会尝试记录错误。审计追加失败写 stderr，已提交的业务事务不会回滚。Core 错误通过 api_error 转成 MCP ErrorData；输入格式和授权范围错误另有对应类型。新增同类工具沿这条链复用范围检查及审计。

[Cargo.toml](Cargo.toml) 启用 rmcp 的 server、transport-io、transport-async-rw、macros 与 schemars。[锁文件](../../Cargo.lock)解析为 rmcp 3.8.0、Tokio 1.52.3。协议处理由 SDK 实现：该版本的最新协议是 2026-07-28，仍使用 initialize 握手的最新版本是 2025-11-25。协议日期与服务自身的软件版本分别传递。[rmcp 3.8.0](https://docs.rs/rmcp/3.8.0/rmcp/) · [MCP 2026-07-28](https://modelcontextprotocol.io/specification/2026-07-28) · [2025-11-25 stdio](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports)
