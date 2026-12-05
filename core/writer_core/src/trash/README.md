# 回收站与删除事实

[move_chapter_to_trash](mod.rs) 是只有 chapter ID 时的便捷入口。它从注入的作品根定位所属作品与卷，交给 [chapter::delete_chapter](../chapter/mod.rs)；查无目标返回 `ChapterNotFound`。已知完整键时从对应领域的计划/提交入口删除。

删除业务将目录移到应用数据根的 `sync/trash/<token>`。[generate_tombstones](mod.rs) 枚举文件，跳过内部 `app-meta/`，取原相对路径及 `known_files` 的摘要，按原路径、回收路径和种类去重。遍历错误向上返回，重放可复用已写的墓碑。这些记录让[同步](../sync/README.md)区分显式删除和本轮缺失。作品级删除还需持久化 journal、星图解绑及历史确认，见[作品模块](../project/README.md)。[walkdir 2.5.0](https://docs.rs/walkdir/2.5.0/walkdir/struct.WalkDir.html)
