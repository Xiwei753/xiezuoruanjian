# 卷

[Volume 和 CRUD](mod.rs) 操作 `<project_root>/volumes/<id>/volume.json`，卷持有顺序、标题与时间戳，正文和章节元数据属于下级 [chapter](../chapter/README.md)。`list_volumes` 返回按 order 排序的拥有值，`create_volume` 取最大顺序后追加，恢复入口 `create_volume_with_id` 保留显式 ID 与 order。

排序用 `reorder_volumes_with_changes` 校验传入 ID 是当前卷的完整排列，只改 order 发生变化的文件，返回 `WorkspaceChangeSet`。删除从 `plan_delete_volume` 记录路径与墓碑事实，再由 `apply_planned_delete_volume` 移动目录。新增卷操作通过 [应用服务](../app_service/volume_chapter_ops.rs) 和领域函数传递显式项目路径；ID 校验与删除目标保护沿用 [delete_guard](../delete_guard.rs)。
