# 作品与作品树

Rust 模块的实现位于上一级 [project.rs](../project.rs)，本目录保存其测试与文档。`Project` 记录作品身份和顺序，`projects_root/<id>/project.json` 是作品元数据。作品根由调用方传入；显示标题与文件系统身份分开。新建作品同时创建默认卷。[卷模块](../volume/README.md)

列表按 order 提供作品；`list_project_summaries` 汇总卷章数量和字数。作品/卷的聚合更新时间取子章节最新值，无子章时取自身创建时间。排序产生实际被修改的元数据路径，调用者使用 `WorkspaceChangeSet` 更新历史。新增作品级服务应从 [project_ops](../api/service/project_ops/mod.rs) 接入，使用现有 `*_with_changes` 路径记录文件变化。

删除先校验 ID、目标范围与 `project.json`，枚举绑定星图，再由 `ProjectDeleteTransaction` 持久化准备、移入回收站、写墓碑并解绑。返回的 `ProjectDeleteOutcome` 带有同一批星图 ID、变更集和 journal token；上层记录历史后 ack。远端生命周期删除与用户删除携带不同 origin，后续远端删除队列据此处理。[删除 journal](../storage/journal/project_delete.rs)
