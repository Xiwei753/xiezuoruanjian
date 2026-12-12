# 磁盘布局、工作区历史和恢复

平台分别向服务构造入口传入 app_data_root 和 projects_root，作品根可以单独配置。[PlatformInit](../../../writer_platform_api/src/platform_init.rs) 另携带 app_data_dir、cache_dir、log_dir、可选 no_backup_dir 与身份等系统信息。标准启动通过 [bootstrap_workspace](../api/bootstrap.rs) 在应用数据根打开**一个本地工作区 Git 仓库**，各作品在该工作区的变更集中记录历史。远端同步另按 App/Project target 路由。

| 根 | 相对路径 | 格式及所有者 |
| --- | --- | --- |
| 作品根 | `<项目>/project.json`、`<项目>/volumes/<卷>/volume.json` | [作品](../project/README.md)及[卷](../volume/README.md)元数据，路径使用稳定 ID |
| 作品目录 | `volumes/<卷>/chapters/<章>/{chapter.md,chapter.meta.json}` | [纯文本与版本](../chapter/README.md)；`app-meta/chapter-commits/` 内的提交决议、确认和冲突材料约束恢复 |
| 作品目录 | `characters/`、`annotations/`、`correction/{pending,results}/` | 角色对象、[标签与链接](../annotations/README.md)、[校对](../correction/README.md)；pending 只在本机发布 |
| 应用数据根 | `.git/`、`workspace.write.lock`、`app-meta/transactions/`、`app-meta/delete-journals/`、`sync/trash/` | 本地 Git、进程间写锁、事务与回收目录 |
| 应用数据根 | `settings.local.json`、旧 `settings.sync.json`、`device/current_device.json`、`recent_edits.json`、`recent_edits/devices/<device>.json` | [设置与设备](../settings/README.md)，最近编辑见[本机聚合与设备分区](../recent_edits/README.md) |
| 应用数据根 | `starmaps/index.json`、`starmaps/<id>.meta.json`、`starmaps/<id>/{graph.json,nodes/,edges/,embeds/}`、`starmaps/library/`、`annotations/` | [星图](../starmap/README.md)逐对象写入，本体、实例与仓库域的链接各有所有者 |
| 应用数据根 | `agent/conversations/<id>.json`、`stats/events/<设备>/`、`app-meta/stats/` | [Agent 会话](../agent/README.md)、[写作事件与证明](../writing_stats/README.md)；旧统计迁移标记、本机冲突诊断与统计分区分开 |
| 应用/作品目录 | `app-meta/sync/` | 各 target 的状态、冲突和 manifest；全局用户配置、分组目录 `groups/<key>/` 与最近总体报告在应用根。`gc_maintenance.local.json` 记本机 Git 对象库整理时间，`git-cache/<url 哈希>/` 是可重建的 bare 缓存仓库。路径规则、远端映射和清单 v2 见[同步](../sync/README.md) |

`chapter.meta.json` 的 `updated_at` 供界面显示正文最后编辑时间。同步只有在来源元数据与收到的正文摘要匹配时才沿用该时间；未写正文或无可确认的来源时间时留空。改名、备注、排序和下载落盘不计作正文编辑。

## 一次提交怎样恢复

1. [WorkspaceWriteLock](workspace_lock.rs) 先取进程互斥锁，再用 `fs2::FileExt` 独占锁住应用数据根的文件。同线程只能嵌套进入同一根，最外层 guard 析构时解锁。日常 `acquire` 不扫描 journal。桌面 GUI 与 MCP 写同一工作区时也走此边界。[fs2 0.4.3](https://docs.rs/fs2/0.4.3/fs2/trait.FileExt.html)
2. 单文件走 [atomic_write_bytes](transaction/atomic_write.rs)，在同目录写临时文件、flush、sync_all、rename。Unix 另同步父目录；Windows 的目录耐久语义见该文件的条件编译实现。多个关联文件使用 [SaveTransaction](transaction/mod.rs) 的准备/发布事实，章节另用 [chapter::commit](../chapter/commit.rs) 管理正文版本。
3. 跨领域的删除、建立子图入口与工作区变更有各自的 [journal](journal/mod.rs)。保存阶段写入所需事实，后续历史、墓碑和贡献事件按 token/进度确认，恢复依据已落盘状态幂等重放；发生内容冲突时保留材料。通用事务检查快照，按提交顺序重放并在首个写入错误后保留余项，[章节恢复](../chapter/commit/journal/recovery.rs) 核对 before/after 摘要。
4. 启动从 bootstrap 在工作区锁内恢复待处理贡献、确保本地 Git、处理存储 journal，再补记待确认的历史。[workspace_git](workspace_git/mod.rs) 区分 HEAD/index 恢复、提交与回滚。部分恢复失败会保留 journal 并写诊断，下次打开可重试；应看具体返回/报告判断完成状态。

新增历史与 staging 路径复用 [workspace_paths](workspace_paths/mod.rs) 分类。用户内容和两类设置可以进入本地历史，运行态、凭据和缓存排除；同步引擎状态可供 staging 使用。远端业务白名单另由 sync 按 target 过滤。`git_runtime` 配置 vendored libgit2，Git 操作使用 [git2 0.21.0 Repository](https://docs.rs/git2/0.21.0/git2/struct.Repository.html)，升级时同时核对[本仓系统库补丁](../../../../third_party/README.md)。libgit2 不提供 `git gc`，[git_gc](git_gc.rs) 用同一套对象库把 refs 可达对象重新打成一个 pack，只删除已被这个新 pack 完全覆盖的旧 pack 与 loose 副本；调用时机与节流见[同步本地维护](../sync/README.md)。

[workspace_paths](workspace_paths/mod.rs) 对已经使用 `/` 的路径借用 `str`，只有输入含反斜杠时构造规范化字符串；本地历史与 staging 共用同一分类入口，减少扫描一棵作品树时的重复分配。[Cow](https://doc.rust-lang.org/std/borrow/enum.Cow.html)
