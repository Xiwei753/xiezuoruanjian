# 搜索、索引与结果位置

[SearchIndexService](service.rs) 持有内存 [SearchBackend](backend.rs)、[更新队列](update_queue.rs) 和最近重建状态，服务实例由 [WriterCore](../facade/README.md) 共享。索引是业务事实的投影。写事务上报明确的增删动作：同一批按对象保留最后一次更新（包括删除），前缀删除独立生效并隔开前后两批。按项目或全量重建从 [extractor.rs](extractor.rs) 提取源数据，成功与失败来源分别处理，失败来源保留原索引并记录在状态中。

[types.rs](types.rs) 的 `SearchScope` 覆盖作品、卷、章节、星图、注释与设置。`SearchField` 区分正文/标题，命中起止是**原文** UTF-8 字节位置。大小写折叠会改变字节长度，backend 建立折叠文本到原始字节范围映射，允许重叠命中。分页和授权过滤由 `search_page_authorized` 进入同一个后端，平台按返回的身份、字段和范围导航。同一查询翻页时沿上页的排序键继续；若剩余命中已被删掉，则返回空页，不重复附加首页。

新增可搜索对象先补 scope、提取器及 [rebuild](rebuild.rs)，再在对应写 API 提交成功后投递事务更新；同时检查删除、改名、重建失败时的旧记录。平台入口在 [service/search_ops.rs](../api/service/search_ops.rs)。

MCP 使用独立的短生命周期 Core 实例，[按会话授权重建当前查询的临时索引](../api/service/mcp_ops.rs)；星图提取只打开授权画布，不读取其他作品和星图的业务内容。保留 Core 游标，不复用桌面进程的内存缓存。

画布绑定、解绑或删除所属作品时，按全量重建的节点来源刷新搜索。共享定义暂不可读时，不索引渲染占位，也不把旧范围缓存搬到新范围。同范围的提取失败仍保留既有索引。
