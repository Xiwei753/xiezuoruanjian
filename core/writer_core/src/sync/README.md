# 同步协议与提交路径

一次全量同步使用一份本机 [SyncConfig](types.rs)、一个选定远端与分支；App/Project 是扫描与路径路由的内部目标。保存章、修改设置只提交本地事实，平台的手动或自动调度另行启动同步。自动触发复用既有同步入口、保存屏障、取消与操作身份，不能把一次写盘等价成一次网络请求。[Qt 后端](../../../../apps/Linux_qt/src/backend/README.md)

## 版本、增量与发布

1. [full_sync](full_sync/mod.rs) 发现目标、规划、传输并汇总结果。[local_mutations.rs](local_mutations.rs) 记录本机已提交的 upsert/delete 及顺序；[staging/plan.rs](staging/plan.rs) 与 [manifest_delta.rs](manifest_delta.rs) 按本轮事实缩小传输范围。工作区保存与同步轮次有各自的提交边界。仓库身份一致且有上次成功同步保存的远端提交时（即使上一次尝试失败，变化路径与本地账本仍可安全重放），本轮用该基线到固定 HEAD 的比较路径裁剪目标（[incremental.rs](full_sync/incremental.rs)）：只处理变化路径命中的目标，以及待同步账本、墓碑/待采用远端状态、未解决冲突和当前本机统计分区对应的本地目标；未变目标不读远端清单。没有可信差异（首次、基线缺失、路径不属于已知目标、对比截断或历史分叉）保留完整目标计划。`force_sync` 只跳过 Core 同步周期防抖，不关闭增量目标选择。
2. [manifest v2](lww/manifest/store.rs) 在原清单父目录的 `manifest/` 保存 `root.json`、命名空间索引和不可变对象，切换根及退休记录后延迟 GC。旧 `manifest.sync.json` 是读取迁移源；v2 损坏应返回错误。分组自己的清单缺失时可只读筛选旧聚合清单，读取失败不以文件时间代替。
3. [staging/plan.rs](staging/plan.rs) 从固定 HEAD、已确认基线、未确认 mutation、磁盘与墓碑取得三侧事实。[compare_object](object_compare.rs) 输入均为 `Present(内容摘要)`、`Deleted`、`Absent`。相同内容跳过，双删确认，单方修改传播，双方不同修改或删改保留冲突。稀疏未传输、无权威索引和明确删除须分开。章节 meta 另有已确认业务字段投影，避免本机重建的 revision 等产生假变化。staging 不维护第二套提交分类；文件准入使用共享工作区路径规则。对象摘要与 Git blob OID、章节 SHA-256 有不同用途；设备时钟不决定本轮对象输赢。 路径分类只提供对象归类和准入，不维护旧的按时间戳取胜或校对专属合并规则。
4. [RoundProvider](provider/round.rs) 固定该轮基线，缓存列表和写入覆盖；flush 时用固定快照的 `path_version_in_snapshot` 消除空变更，批量 Provider 以计划基线提交加分支非快进/CAS 保护发布，不再逐路径点查远端前置条件。只按真实发布回执结算本地账本。[facade 提交](../facade/sync_ops/commit.rs) 将 staging 计划发布到 live，章节正文与元数据走版本化提交，记录 SyncRemote 证明；不能在失败或取消后推进已确认版本。
5. 已确认的远端章节正文与本机冲突时，[chapter_conflict_copies](commit_helpers/chapter_conflict_copies.rs) 在同卷保留可编辑副本，用原章和远端字节身份去重、避让同名编号；已确认/删除的副本有收据。冲突状态和对照材料由现有冲突入口读取，处理用户选择后才收敛。其他已完成目标可以成功，总体 `PartialConflict` 仍提示有冲突。读取、校验与写入失败向 [aggregate](full_sync/aggregate.rs) 汇总，区分暂时错误、致命失败、无变化与部分冲突。

远端章节的 `updated_at` 只有在来源 `chapter.meta.json` 与收到的正文摘要匹配时才作为正文编辑时间沿用；来源时间无法确认时留空，不使用本机下载或同步提交时刻。[章节版本](../chapter/README.md)

同步按已落盘的本地路径刷新搜索索引（含删除）。有搜索来源落盘时，即使其它对象仍有冲突或同步报告失败，也按当前磁盘内容刷新；仅更新同步清单、冲突材料等内部文件的未成功轮次不触发重建。成功轮次沿用已有刷新行为。

公开动作 `sync.plan.preview` 通过 Core 的只读预演入口生成计划；本地记录投影发现无删除证据的缺失文件时返回错误。实际同步的恢复与发布仍走独立 staging 流程。

## 同步范围与磁盘映射

| 目标 | 路由与有效内容 |
| --- | --- |
| Project | 本地 `projects_root/<id>/` → 远端 `projects/<id>/`。作品/卷/章元数据、纯文本、角色、注释五种独立记录、已发布的章节校对结果及协议清单。作品删除由生命周期清单和显式墓碑传播。 |
| App Global | 合规的 `agent/conversations/<id>.json`、`annotations/{tags,bindings,entries,anchors,links}/<id>.json` 全局注解记录，以及 `recent_edits/devices/<device>.json` 每设备最近编辑分区。本机设置（含字号）、`recent_edits.json` 聚合视图、日志、缓存、设备配色、密钥与同步配置都不在此组。`settings.sync.json` 仅作为旧文件保留在本机，不再进入同步扫描。 |
| App 星图 | 每图一组，包含 meta 与对象。聚合索引和素材库由 `starmap_index` 负责；图内 `graph.json` 和可重建的 library/references.json 排除。索引发布需考虑其他图组的完成状态。 |
| App 统计 | `stats_device:<id>` → `stats-device-<hex>`，只允许[设备分区](../writing_stats/README.md)定义的事件、计时、贡献、AI、检查点、缺口与归档。来源设备独占写入，下载到其他设备供读取。 |

[config_store.rs](config_store.rs) 管理 target 的允许/排除规则，[AppDataGroup](types.rs) 另检查组归属与可遍历路径。[分组扫描器](scanner.rs) 只经过扫描根的祖先并遍历扫描根的全部子目录；文件仍经过组白名单，不因位于同名路径前缀或派生目录而纳入同步。全局注解与作品注解共用五种独立记录的路径校验；全局记录归 Global 组，从应用数据根的 `annotations/` 扫描，既有记录在下次同步时作为独立对象纳入。最近编辑只同步 `recent_edits/devices/` 下的每设备分区，本机聚合 `recent_edits.json` 始终不同步；同步提交后 Core 失效最近编辑缓存，平台首页重读。新功能必须同时核对分类、组所有权、扫描根与本地 mutation。旧 Android 配色文件不生成远端清理墓碑。旧 `settings.sync.json` 中的设备色键、字号和主题模式只在本机迁移读取，不再计算同步摘要。

[AppDataGroupCatalog](app_data_group_catalog.rs) 当前 schema 3，`app/app-meta/sync/app_groups.sync.json` 记每组的当前布局。稳定组读写 `app/__groups__/<storage_key>/`；带旧 generation 的记录读对应 `__generations__/<generation>/`，旧 flat `app/` 仅在相应迁移状态下读取。升级应协调停用旧写端，保留旧布局作为迁移输入。各组有自己的 manifest、`state.local.json` 与 `conflicts.json`。本机全局配置在 `app-meta/sync/config.local.json`，最近报告和失败组影响统计历史范围。

统计日志的追加和封口不走普通对象 mutation 账本。提交计划每轮只枚举当前设备自己的统计分区，以文件内容摘要与已确认基线、远端索引比较，补传新文件和有追加的日志；已同步的其他设备副本不加入此枚举。文件缺失不会由此生成删除事实。

## 传输与扩展

同步报告分开记录数据组处理结果与整轮发布、回执或取消失败。全局失败进入报告明细，不计作另一个数据组，也不更新最近成功时间。 Core 为每次终态和报告写同一个本地回执标识；Qt 只展示与最新终态匹配的报告，缺失、写入中断或旧轮报告都退回状态概览。无回执的旧数据只在时间戳与结果一致时显示明细，诊断导出仍保留最后一份原始报告。

GitHub 的 Git 推送发生真实网络中断时，本轮最多切换一次 REST，从最新远端重新规划；不直接重放旧推送，未确认事实仍保留。同一逻辑轮的重试不受自动轮询退避限制。自动轮询在退避期不建立连接、不刷新最近成功时间，明确返回等待重试。 诊断 `trigger` 保留平台来源；旧触发名 `rebuild` 或 `full_scan` 仍执行同一增量流程，不表示重建索引。各次尝试已在本地应用的变更仍交给平台刷新。

Qt 和鸿蒙的默认诊断按同一个操作 ID 记录 Git 探测、GitHub API 初始化、远端目录、整轮分组传输、落盘及发布。分组传输及落盘总耗时包含各组明细，不重复相加。GitHub API 的 `http_execute_ms` 累计平台 HTTP 调用耗时（包括失败），可与阶段耗时一起看；它不是纯网络耗时，也不可与 Git 的操作次数直接比较。跳过 Git 探测的重规划不写探测事件。

Git HTTPS 复用路由读取的分支引用；本轮确认分支存在后，直接抓取，实际抓取的提交仍是本轮快照。诊断分别记录 refs、fetch 第一次收到字节、接收完对象与随后完成的耗时；接收与索引可能重叠，不能把前段全算作网络耗时。

[router.rs](provider/router.rs) 优先标准 Git HTTPS（[git2 0.21.0](https://docs.rs/git2/0.21.0/git2/)）；对官方 github.com 的传输不可达，启用 github-api 的构建可重新规划并选 REST。认证、证书、权限、non-fast-forward 保留实际错误。一次轮次固定一种传输。GitHub 后端通过平台注入 HTTP 服务操作 blobs/tree/commit/ref；Git HTTPS 在自己的缓存仓库操作。远端格式由 Git 协议或 GitHub 仓库元数据确认，缓存、读写及批次去重都按该格式使用完整 SHA-1/SHA-256 对象 ID；内容 MD5、章节摘要及本地历史格式独立不变。同一目标的版本前置条件和错误分类在 [provider](provider/mod.rs) 统一，新增传输沿用该接口与取消机制。Provider 提供只读 `path_version_in_snapshot` 返回固定快照中路径的 blob OID 而不读取正文：Git 沿本地快照树，GitHub 按非递归目录 tree 逐层解析并复用目录缓存。作品发现调用 provider 的 `list_project_ids`：GitHub REST 先读根树定位 `projects`，再逐个读取项目目录的非递归树并过滤同步元数据；增量轮只从变化路径提取远端作品 id，不再为发现作品拉取整个仓库。发布清单通过对象层 `list_objects` 只读本目标 `app-meta/sync` 窄前缀，不再逐目标预热目录树或维护逐目标本地缓存。批量发布在固定 base tree 上生成新 tree/commit，并以非快进 ref 更新做 CAS；[RoundProvider](provider/round.rs) 已在固定快照上校验写入前置条件（传输接口实现见 [provider_impl.rs](provider/round/provider_impl.rs)），批量 Provider 不再逐路径发送 `CheckObject` 点查 Contents API，只有非批处理回退或显式 `CheckPrefix` 验证才读取目录对象。GitHub compare 只在 `base` 本身是 `head` 的共同祖先且文件列表完整时作为增量差异，回退、分叉或截断返回 `None` 走完整扫描。[GitHub Git Database API](https://docs.github.com/en/rest/git) · [引用更新](https://docs.github.com/en/rest/git/refs)

Git HTTPS 会在首次推送前协商仓库格式，空库也适用。GitHub REST 若没有格式查询接口，只有确认仓库本身可访问时才继续：直接沿用服务返回的对象 ID，并跳过依赖对象格式的批次去重。无需迁移已有 SHA-1 仓库。

GitHub REST 在固定的远端提交上读取清单与文件。清单根按路径与提交缓存在 `github-manifests` 缓存目录的本地索引中，未变动的根直接复用；内容寻址的索引和对象按路径中的内容 sha256 命中本地清单缓存，不再依赖整仓递归树。只有 compare 的共同祖先等于旧提交时，才按变更路径增量失效根缓存；回退、分叉或拿不到可靠变更集时，按固定的目标提交重新读取。根索引使用[运行时生成的 v2 根索引文件](provider/github/mod.rs)，不再读取可能被旧逻辑标错版本的旧根索引；已缓存的内容仍可复用。Contents API 未内联文件内容时（例如较大的统计日志），从同一提交读取原始字节，并核对响应长度，避免把缺失内容当成空文件。

同步先拉取远端快照并应用变更，再批量发布本地变更。远端分支在发布前移动时，重新拉取并规划。无实际文件变更时只做必要的远端版本检查，不创建空提交；即使批次有写入候选，生成的树与远端一致时也不推进分支。

推送中断且没收到远端回执时，结果标为远端发布未确认，上传与远端删除只统计已收到回执的实际变更。重试重新读取远端快照；若本地字节已与远端记录一致，直接复用本地副本，不再拉回自己的对象。缺文件或明确选择采用远端时仍会下载。

## 已确认版本与冲突选择

附近设备同步使用 [peer.rs](peer.rs) 的独立共同基线 `app-meta/peer/agreements.local.json`。鸿蒙传入已完成传输校验的对象，Core 在工作区锁内重读 live、按 Peer 基线比较版本，再提交文件和旧版对象清单，或把远端快照写入 `app-meta/peer/`。冲突列表以 `peer_app` / `peer_project` 标识来源；用户选择只处理 Peer 冲突，采用远端前核对本地哈希，章节正文走版本化提交，删除走章节删除或回收站。ACK 后才确认 Peer 基线，不读写 Git 的 `known_files`。旧鸿蒙误写进 Git 冲突文件的 Peer 记录在首次读取列表时迁移，迁移失败则返回错误并保留原记录。星图稳定 ID 合并候选由鸿蒙计算，Core 校验候选依赖的 Peer 基线和本地哈希后才落盘。

`ManifestRoot.namespaces` 引用命名空间 index 的 SHA-256，index 再引用对象；本地写根的 `localPreviousRoot` 记录本机前代，远端发布根的 `previousRoot` 记录该轮固定远端根。`updated_at_ms`、`deleted_at_ms` 和设备 ID 随记录保存，用于追溯、兼容与诊断；不据本机时钟给冲突的一方排序。[manifest/root.rs](lww/manifest/root.rs)

Git 同步的提交阶段把远端冲突快照与冲突记录一并发布；预览和采用远端继续读取记录里的快照路径，既有记录无需迁移。

`conflicts.json` 是可操作的冲突记录；`state.conflicts`、`conflicted_files` 根据它重建。用户选择保留本地或标记已合并后，Core 只按该对象更新已确认事实并登记本地 mutation；若远端已删，则保留的本地版本可在下一轮重新发布。旧记录的 Git blob SHA 不能当成内容 MD5，须用可核对的远端快照恢复基线。选择远端但缺少可用内容时保留队列和冲突，获取并实际应用后才清理。显式删除与另一方不同的修改仍是冲突，两个已删除版本才确认删除。不能因稀疏下载没有文件而删除 live。[conflict.rs](conflict.rs) · [staging/plan.rs](staging/plan.rs)

Git 冲突决议失败会在共用诊断日志留下 `sync.conflict.resolve_failed`，记录操作、失败阶段、错误码及适用的 I/O 类型；不记录对象路径或内容。星图刷新失败与文件应用失败分别记录，便于判断错误发生在落盘前还是落盘后。

同步中断后的启动恢复以持久同步状态和 commit decision 为准，不再读取旧的 dirty index。公开回归验证启动时标记可重试错误、保留最近成功时间，以及禁用同步时不发起网络操作。

## 本地维护与空间回收

每轮 full sync 在终态之后、同一同步线程内调用 [maintenance.rs](maintenance.rs) 做一次本地维护。维护失败只记日志，不改变同步结果，也不把同步标成失败。整理对象是工作区本地历史仓库、`app-meta/sync/git-cache/<url 哈希>` 下的同步缓存仓库，以及 `full-sync-staging/<run_id>` 里超过 24 小时的遗留 run；作品正文、用户设置和本地历史提交都不在其中。

[storage::git_gc](../storage/git_gc.rs) 补上 libgit2 没有的 `git gc`：把对象库里的对象（可达对象按 revwalk 顺序、其余合并进去）重新打成一个 pack，再删除对象全集已被这个新 pack 覆盖的旧 pack（连同 `.idx`/`.rev`）与新 pack 里已有的 loose 副本。不可达对象只被合并、不被删除，等价于 `git repack -a -d` 而不做 `git prune`。判断依据只有对象身份，不按"看起来不可达"猜删除，任何一步失败都停在删除之前。没有这一步时，每次保存提交的 loose object 与每轮 fetch 追加的 pack 会一直累积，工作区和缓存仓库会持续膨胀。

整理时机与 `git gc --auto` 的 `gc.auto` 同一思路，按 loose object 数量而不是天数：每轮同步结束只做一次便宜的目录计数（`objects/` 下 256 个散列目录的 readdir，不读对象），达到阈值才整库重新打包，两次重新打包之间至少间隔 1 小时。仓库体积的上界因此是“阈值个 loose object”，不是“多少天没整理”。最近一次实际重新打包时间记在 `app-meta/sync/gc_maintenance.local.json`（本机同步运行态，不参与同步与本地历史）；只有真的打包过才更新它，避免最小间隔把下一次整理挡在门外。
