# 工作区内部服务

[WriterCore](mod.rs) 是 `WriterCoreApi` 长期持有的工作区实例。它拥有两个根路径、注入的传输 factory 和安全存储，`OnceLock<StatsApi>` 按需初始化统计，互斥锁分别保护搜索、注释匹配、已打开星图及路径依赖索引。公开给其他语言的 DTO 和错误转换集中在 [api](../api/README.md)。

领域文件按操作扩展。[project_ops.rs](project_ops.rs) 处理作品/卷/章，[starmap_ops](starmap_ops.rs) 管画布和共享库，[chapter_proof_batch.rs](chapter_proof_batch.rs) 处理正文的证明投影；[sync_ops](sync_ops/mod.rs) 分为 prepare / dry_run / commit。显式证明批次随本次正文快照校验；仍使用进程共享 pending 证明队列的调用从保存事务中确认已消费记录。

增加按域的入口时复用该实例及其锁；调用 [storage](../storage/README.md) 的多文件写入还需持有跨进程工作区锁。内存索引与持久工作区具有不同生命周期。[OnceLock](https://doc.rust-lang.org/std/sync/struct.OnceLock.html) · [RwLock](https://doc.rust-lang.org/std/sync/struct.RwLock.html)
