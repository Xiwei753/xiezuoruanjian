# 最近编辑

[RecentEdit](mod.rs) 只记录作品、卷、章节 ID 和时间戳。应用在首页通过 [API](../api/service/recent_edits_ops.rs) 读取 `get_recent_edits`，编辑时调用 `record_recent_edit`。缓存键包含完整的 app_data_root 与 projects_root，避免切换工作区时复用旧入口。

## 存储与同步

```text
app_data_root/
  recent_edits.json                  # 本机聚合视图，不参与同步
  recent_edits/devices/<device>.json # 每设备分区，随 Global 组同步
```

`recent_edits.json` 保留为首页读取的聚合缓存，兼容旧版本并避免每次读取都合并多个文件。真正跨设备同步的是 `recent_edits/devices/` 下的设备分区：每台设备只写自己的文件，读取时把聚合文件和所有设备分区合并，按作品取时间戳最新的一条。这样两台设备分别编辑不同作品时不会互相覆盖；同一作品以最后编辑时间较新的一条为准。

设备分区在 `record_recent_edit` 时立即原子落盘，不能等 5 秒防抖，否则刚编辑完就触发同步会漏掉记录；`recent_edits.json` 仍按 5 秒防抖写。首次升级且没有任何设备分区时，旧聚合历史会迁移到当前设备分区；已有其他设备分区时不再复制聚合视图，避免把远端条目重复归到本机。

全量同步提交后调用 `invalidate_recent_edits_cache` 清空进程缓存，下一次首页读取才能看到其他设备写入的分区。本机聚合文件、设置、日志、缓存、设备配色和同步配置仍不进入同步扫描。

## 读取与校正

首次加载反序列化本地聚合文件和各设备分区，对照作品树规范化、去重和排序，必要时原子写回聚合文件；缺文件视为空，坏 JSON 或 I/O 错误返回给调用方，单个损坏的设备分区跳过并记录警告。缓存命中直接克隆有界列表。记录新编辑时解析章节当前归属、按作品去重、置顶，保留最近 20 项；关闭/切换时由宿主调用 `flush_recent_edits` 冲刷本机聚合的防抖窗口。

读取旧 ID/归属时，`resolve_current_chapter_owner` 先检查原三元组的 `chapter.meta.json`，未命中再按 chapter ID 在当前卷树定位；`normalize_recent_edits` 移除已不存在的章，并在同作品多个别名中保留时间戳最新的一条。作品树改动后由已有缓存失效/重新加载入口生效。[原子写](../storage/README.md)
