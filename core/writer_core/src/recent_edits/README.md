# 最近编辑

[RecentEdit](mod.rs) 只记录作品、卷、章节 ID 和时间戳。应用在首页通过 [API](../api/service/recent_edits_ops.rs) 读取 `get_recent_edits`，编辑时调用 `record_recent_edit`。缓存键包含完整的 app_data_root 与 projects_root，避免切换工作区时复用旧入口。

首次加载反序列化本地 `recent_edits.json`，对照作品树规范化、去重和排序，必要时原子写回；缺文件视为空，坏 JSON 或 I/O 错误返回给调用方。缓存命中直接克隆有界列表。记录新编辑时解析章节当前归属、按作品去重、置顶，保留最近 20 项。写盘间隔为 5 秒，关闭/切换时由宿主调用 `flush_recent_edits` 冲刷防抖窗口。这里没有正文和跨设备同步职责。[原子写](../storage/README.md)

读取旧 ID/归属时，`resolve_current_chapter_owner` 先检查原三元组的 `chapter.meta.json`，未命中再按 chapter ID 在当前卷树定位；`normalize_recent_edits` 移除已不存在的章，并在同作品多个别名中保留时间戳最新的一条。作品树改动后由已有缓存失效/重新加载入口生效。
