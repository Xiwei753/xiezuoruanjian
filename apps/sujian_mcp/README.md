# 素笺本地 MCP 服务

外部 AI 客户端启动独立进程，通过 stdio 的 JSON-RPC 读取已授权的写作资料、编辑星图及注解元数据。正文读取和文本锚点是不同操作，后者以 UTF-8 字节范围标记现有正文。安装包的启动参数见[用户入口](../../README.md#linux-安装包中的-mcp)。

| 入口 | 调用链 |
| --- | --- |
| [main.rs](src/main.rs) | 解析数据根、独立作品根、授权作品及根画布/路径；校验后构造服务。stdio 的 stdout 留给协议，诊断写 stderr。Unix 的 broker 在 Unix socket 接受连接，每个连接产生独立 Tokio 任务；stdio bridge 转发字节。 |
| [server.rs](src/server.rs) | SujianMcpServer 持有可克隆的 McpContext，ServerHandler 声明 tools 能力与服务信息；连接交给 rmcp::serve_server。 |
| [tools.rs](src/tools.rs) | 带 JsonSchema 的参数结构定义输入，tool_router 与各方法的 tool 属性提供工具名称与说明。读工具包括作品、章节、检索和贡献统计；写工具包括节点、绑定、标签、链接及章节锚点。 |
| [context.rs](src/context.rs) | 根据固定根目录创建 WriterCoreApi；require_project_scope、require_starmap_scope 及 Core 的路由校验限制每次调用。route_key 用于诊断，活动画布由根和路径段解析。 |

以星图编辑为例，工具解析参数并验证目标，通过 write_audited 在 MutationContext::mcp 下调用 [Core API](../../core/writer_core/src/api/README.md)。成功提交后将对象 ID、revision、作用域、执行者和耗时追加至应用数据根的 `app-meta/mcp-audit.local.jsonl`。失败会尝试记录错误。审计追加失败写 stderr，已提交的业务事务不会回滚。Core 错误通过 api_error 转成 MCP ErrorData；输入格式和授权范围错误另有对应类型。新增同类工具沿这条链复用范围检查及审计。

新建或修改对象链接时，目标必须能在当前工作区解析；目标已删除或项目未下载会返回错误，原链接与正文不改动。历史断链可以换到有效目标或直接删除。

更新星图对象时，省略字段表示保留旧值。向节点的 `payload`、`portal`，边的 `label`、`payload`，子图入口或链接的 `label` 显式传入 `null` 表示清除。新增节点标签中的空白或含控制字符的名称会在写入之前返回参数错误。

## 搜索与贡献统计

MCP 在独立进程中按当前授权作品和图集读取搜索索引来源；星图专属查询不读取作品正文，也不依赖桌面内存索引。

`search` 在 `structuredContent` 返回 `{items, nextCursor}`。有下一页时，把 `nextCursor` 原样传为 `cursor`，保持查询和搜索范围不变；`null` 表示已到末页。文本内容首项仍为原有 JSON 结果数组，兼容只读取文本的客户端；翻页客户端应改读结构化内容。

`get_contribution_stats` 使用含首尾的本地日期区间（`YYYY-MM-DD`），非法日期或起日晚于结束日返回参数错误。 `total` 是区间内的历史操作量；`retainedTotalChars` 是当前仍保留的素材文字，不等同于这个区间新增的文字。MCP 的提交按 AI 操作记账，普通客户端的人类编辑按人类来源记账。模型请求输入和输出来自独立事件，不能由素材修改量反推。 素材本体新建、编辑和删除计对象操作和相应文字变动；投放或移除画布实例只计对象操作，当前保留文字按本体 ID 去重。文件夹、分类、读取和失败操作不另记创作。正文字数、输入法确认、粘贴、同步净变化与前台写作时长的详细口径见[写作统计](../../core/writer_core/src/writing_stats/README.md)。

在云端或本地开发环境构建后，可使用 `python3 apps/sujian_mcp/tests/stdio_read_smoke.py /path/to/sujian_mcp` 验证读取与分页。测试使用仓库合成样本，不调用正文写入。

## 作品标签

先用 `list_tags` 取授权作品的 `tagId`，再按 ID 修改或删除。工具限当前 MCP 会话授权的作品；标签和节点素材、章节正文各自独立。

| 工具 | 功能 |
| --- | --- |
| `create_tag` | 用 `projectId`、`name` 和可选 `color` 创建作品标签；同名会返回错误。 |
| `update_tag` | 用 `projectId`、`tagId` 更新名称和/或颜色。只传要改的字段，传 `color: null` 清除颜色。保留原标签 ID 和绑定。只改名称也可继续用 `rename_tag`。 |
| `delete_tag` | 删除指定标签及其绑定，保留原节点和正文。重复删除返回 `deleted: false`。 |

用 `python3 apps/sujian_mcp/tests/stdio_tag_crud.py /path/to/sujian_mcp` 验证真实 MCP 标签操作和作品隔离。

## 素材库本体

素材本体保存共享标题、摘要和节点正文，画布实例只引用它，并各自保存位置。改本体会更新现有实例的共享内容；删除一个实例不会删除本体。这里的节点正文与章节正文无关，后者仍只读。

| 工具 | 功能 |
| --- | --- |
| `list_starmap_library_materials` | 列出当前会话可见的项目库或全局库节点素材，返回 `assetId` 和 `revision`。需要观察授权画布上的既有素材时，传入 `starmapId`。 |
| `create_starmap_library_material` | 为 `project` 或 `global` 库新建节点本体，不自动放到画布上。 |
| `update_starmap_library_material` | 用 `assetId` 和最新 `expectedRevision` 改共享标题、摘要或节点正文；省略的字段保留，摘要和节点正文可用空串清除。关联内容只可在这里改标题。 |
| `insert_starmap_library_material_reference` | 将已可见的素材投放到授权画布，创建独立位置的新实例。 |
| `delete_starmap_library_material` | 删除无引用的节点本体；仍被画布、标签或链接引用时返回原因，不级联删除。 |

用 `library: "project"` 管理已授权作品库。仅授权某棵星图的会话只能管理本会话新建或从授权画布找到的素材。全局库也只允许管理本会话新建或从授权画布找到的素材，不提供整个全局库的浏览权限。全局素材若尚未投放且会话已结束，可以在素笺素材库里继续管理；若已投放，从授权画布重新列出即可。外部画布还在使用的共享素材不能从窄范围的会话改动。

用 `python3 apps/sujian_mcp/tests/stdio_material_crud.py /path/to/sujian_mcp` 验证两个库的本体增删改、引用保护、跨会话读回及贡献去重。

## 全局节点素材的登记与复用

“全局”是素材的**库归属**，不是 MCP 会话的授权范围。先用 `list_starmaps` 找到会话授权的画布，再在实际承载素材的画布上操作。

| 工具 | 契约 |
| --- | --- |
| `list_global_starmap_materials` | 列出指定授权画布上已有实例的全局节点素材，按共享本体去重；含来源节点、素材、文件夹和两个独立版本号。未登记复用的项也可见。 |
| `list_global_starmap_material_references` | 从已授权来源节点找同一素材的引用，只返回会话内的画布和节点实例。 |
| `create_global_starmap_material_folder` | 以授权画布为凭据新建全局顶层分类，返回其 ID；不枚举其他分类。 |
| `register_global_starmap_material` | 按来源节点、素材 ID、定义版本与库条目版本显式登记复用，可选指定全局分类；不复制本体、不改变作品库归属。 |
| `insert_global_starmap_material_reference` | 在同一授权范围内的目标画布放置已登记的素材，新实例拥有自己的位置与节点 ID，共享原 `assetId`。 |

素材写入在 Core 工作区锁内重新校验范围和身份，沿用原生库及引用操作。没有全库浏览或按裸 ID 引入素材，也不提供项目素材直接推广到全局或批量移目录的接口。整张星图仍使用原有的星图新建、重命名、删除工具。

[Cargo.toml](Cargo.toml) 启用 rmcp 的 server、transport-io、transport-async-rw、macros 与 schemars。[锁文件](../../Cargo.lock)解析为 rmcp 3.8.0、Tokio 1.52.3。协议处理由 SDK 实现：该版本的最新协议是 2026-07-28，仍使用 initialize 握手的最新版本是 2025-11-25。协议日期与服务自身的软件版本分别传递。[rmcp 3.8.0](https://docs.rs/rmcp/3.8.0/rmcp/) · [MCP 2026-07-28](https://modelcontextprotocol.io/specification/2026-07-28) · [2025-11-25 stdio](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports)
