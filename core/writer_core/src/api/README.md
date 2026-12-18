# 公共业务 API

[WriterCoreApi](service/mod.rs) 用显式数据根、作品根、平台服务构造，长期持有 `RwLock<WriterCore>`、工作区 Git 布局及进程内凭据覆盖。新工作区从 [bootstrap.rs](bootstrap.rs) 完成 Git 初始化与事务恢复；恢复本身按职责拆在 [starmap_object_delete.rs](bootstrap/starmap_object_delete.rs)（星图对象删除）、[workspace_change_phase.rs](bootstrap/workspace_change_phase.rs)（统一变更事务的阶段推进）和 [local_delete.rs](bootstrap/local_delete.rs)（本地删除落地与目标迁移）。公开服务按域组织于 [service](service/)，章节、设置、同步、诊断各有相邻的 API 文件；[writing_stats_ops.rs](service/writing_stats_ops.rs) 只保留子模块声明与回归测试，编辑事实与证明、统计查询、贡献与星图统计分别在 [editor_facts](service/writing_stats_ops/editor_facts.rs)、[stats_query](service/writing_stats_ops/stats_query.rs)、[contribution_starmap](service/writing_stats_ops/contribution_starmap.rs)。

[types](types/mod.rs) 定义跨端 DTO，领域结构体在公共边界转换，`ApiResult<T>` 使用 [WriterError](error.rs) 向客户端提供错误码、消息键与上下文。`list_reference_neighbors` 把一组对象的出向链接与入向回链合并为对端列表，供各端在选中对象时统一展示引用关系；画布导航路由目标没有稳定对象引用，不参与合并。需要 JSON 响应的绑定使用 [envelope.rs](envelope.rs)。鸿蒙端消费的线路类型在 [wire_schema.rs](wire_schema.rs) 登记，由 `wire-schema` feature 导出 Schema，供 [bridge_codegen](../../../../tools/bridge_codegen/README.md) 生成 ArkTS DTO/decoder。例如平台冻结正文和证明批次 → [chapter_proof_save.rs](chapter_proof_save.rs) → [章节提交](../chapter/README.md) → 版本回执；跨卷移动的 `MoveChapterOutcome` 分开表达目录已移动与历史待补记。 搜索投影先清理源卷的标题、正文及备注，再按目标卷重建；读取目标章节的锁在写索引前释放。

新增接口时先确定领域提交和错误语义，扩展已有 service/DTO，再由[应用服务](../app_service/README.md)或[绑定](../ffi/README.md)暴露；外部安全存储走 [secure_storage_bridge.rs](secure_storage_bridge.rs)。[UniFFI 0.28.3](https://docs.rs/uniffi/0.28.3/uniffi/)

[MCP 全局节点素材](service/mcp_ops/materials.rs)沿用会话作品及根图的 Embed 可达集合：来源节点和目标画布必须已授权，反向引用也按同一集合过滤。登记和放置在工作区锁内核对稳定资产 ID 与版本号，再调用现有库登记或原生实例创建，不改正文和项目素材归属。

MCP 对象链接的新建与更新由 [mcp_ops.rs](service/mcp_ops.rs) 在工作区锁内校验目标可解析，再复用注解写入 API。常规客户端的离线链接语义不受影响。

[MCP 节点素材本体](service/mcp_ops/node_materials.rs)把目录归属、定义、实例和贡献记录分别交给现有 Core 边界；删除前核对实例与注解引用，事务完成后才返回成功。

统计读取沿用各端实际接入的 Explorer、状态栏和类型化接口；不再维护没有调用者的旧 JSON 查询包装。

MCP 搜索临时索引按会话授权与请求分类提取数据。作品、卷和章节标题只读取当前层及路径所需的标题资料；章节备注只读元数据，正文只在正文或全部分类下读取。星图标题分类仅打开授权画布的标题元数据；其余单一星图分类只打开对应内容目录和标题。

正文已持久化后，派生索引、标注会话和贡献记录按各自义务收尾；收尾失败不能改写已提交正文的保存回执。标注本体仍随正文事务持久化，后续统计失败只记稳定错误码。
