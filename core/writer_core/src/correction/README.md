# 中文校对的工作区适配

[CorrectionStore](mod.rs) 管理已配置的模型路径、项目词典、实体名、忽略选择与模型资源状态。新入口传入实际 app_data_root / projects_root，经 [correction_ops.rs](../api/service/correction_ops.rs) 暴露给平台。推理、tokenizer、切句与规则实现见 [sujian-proof](../../../../crates/sujian-proof/README.md)，模型文件、许可及随包装配见[模型资产](../../../../packaging/correction/README.md)。

[CorrectionScanner](engine.rs) 绑定项目、章节、会话和文本 revision。`CorrectionCheckRequest` 区分只恢复、应用已知编辑、扫描 pending、指定字节范围和全章。缓存建议用段内字节偏移，在边界换算绝对范围；段缓存、词典和扫描器身份共同判断命中。[result_cache.rs](result_cache.rs) 保存可重建显示索引，新的模型请求复用按 key 共享的加载槽与 `Arc`。离开编辑器触发资源生命周期管理，当前空闲宽限值为 120 秒。并发扫描通过章槽和扫描 lease 协调，预测在平台安排的执行线程上运行。

可同步的结果记录与本机缓存有不同用途。[publication.rs](publication.rs) 将每个不可变 key 的发布待办写入作品 `correction/pending/<chapter_id>/`，冻结一批后发布，成功才删该批；坏记录保留并返回错误。[synced_results.rs](synced_results.rs) 维护作品结果对象、去重和重用索引。扩展诊断时同时检查旧 revision、待办重试与多扫描器并发，避免把缓存命中视作持久发布成功。

精确忽略键是 `(ruleId, original)`。一次忽略绑定会话中的章节版本和位置；本章、停用整条规则及旧作品范围维持原有语义。旧 `ignoredPermanently` 仍只属于其作品；本工作区的 `ignoredGlobally` 无旧数据时默认为空。两者都写入本机 `correction.local.json`，不写作品同步记录。管理入口在当前作品上下文按范围列出、删除，恢复后下一份校对结果重新使用规则；缓存内候选从未因忽略而被删除。
