# 写作事件、计时与创作证明

[StatsApi](api.rs) 是写入/聚合/回放/导出的入口，[StatsStore](store.rs) 按来源设备管理 JSONL 原始事实。一个设备独占写入自己的分区，来自其他设备的记录只读。对象贡献、AI 使用分别见 [ContributionStore](contribution_store.rs)、[AiUsageStore](ai_usage_store.rs)；贡献事务在工作区锁和 journal 下与相关对象变更衔接。[contribution_transaction.rs](contribution_transaction.rs)

## 数据目录与历史范围

`<app_data_root>/stats/events/<device_id>/` 下按 UTC 日期命名活跃日志。事件字段 local_date 仍指发生地业务日。支持的文件以[统计同步路径解析](../sync/types.rs)为准。

| 相对设备目录 | 内容 |
| --- | --- |
| `YYYY-MM-DD.events.jsonl` | `WritingInputEvent`；有逐字证明的事件携带 `proof`，旧事件仍可统计 |
| `YYYY-MM-DD.sessions.jsonl` | 前台活动切片，带 event_id、session_id、作品/卷/章、起止毫秒、本地日及暂停原因 |
| `YYYY-MM-DD.objects.jsonl`、`YYYY-MM-DD.ai.jsonl` | 作品/星图等对象贡献事件、AI 输入输出事实。星图有自己的对象基线、变更及状态哈希链。[星图证明](starmap_proof.rs) |
| `proof/<章>.checkpoints.jsonl`、`proof/<章>.gaps/<记录ID>.json` | 带 seq 的完整章节快照、不可恢复区间的独立缺口记录 |
| `proof/archive/YYYY-MM-DD.events.jsonl.zst` | 已封口的不可变压缩事件段，活跃日继续追加 JSONL |
| `starmap/<图>.checkpoints.index.json`、`starmap/<图>.checkpoints/<位置>.json` | 星图检查点索引及快照，旧同名 checkpoints.jsonl 仍可读。[星图检查点](starmap_checkpoint.rs) |

[projection.rs](projection.rs) 从输入事实派生字数，从实测会话切片派生时长、速度。按 event_id 去重，本机优先；同设备重叠计时取区间并集，查询窗口和本地午夜处裁剪，跨设备分别累加。旧事件缺计时时不按键间隔反推。重复 event_id 的冲突诊断可留在 `app-meta/stats/event_conflicts.local.jsonl`。对旧 `app-meta/stats/events.local/`，迁移保留原身份、时间、来源和计数，完成后写 `events.device_partitions.v1` 标记。[migration.rs](migration.rs) 及 [session.rs](session.rs) 处理这些边界。

分组同步 ID 为 `stats_device:<id>`。historyScope 区分 localEvents、已收到其他来源且状态允许的 syncedDevices、分区失败的 partialSync。删除作品不连带清除设备分区的历史事实。[同步](../sync/README.md)

## 一次编辑如何成为可回放事件

1. 编辑器给出成功提交事务的有序实际 changes、原因、前后选区和 revision。预编辑或失败事务不产生逐字变更。平台冻结保存快照与证明批次，经 [chapter_proof_save.rs](../api/chapter_proof_save.rs) 校验重放、放入同一[章节 journal](../chapter/README.md)，正文成功提交后按已记录进度发布事实。旧无 proof 记录不能据当前正文补造按键。
2. [ProofEditPayload](proof.rs) 的 seq 在来源设备内递增，sessionId 与 baselineId 标明回放边界。before/after_content_hash 是依赖前序的命令链摘要；before/after_text_sha256 存真实正文内容摘要，新事件为 `content-v1:` 增量树根，旧事件可能为 `sha256:v1:` 全文摘要。编辑内核按 UTF-8 边界切分最多 4 KiB 的叶子，局部编辑更新树路径，避免每键复制全文。[content_digest.rs](../editor/kernel/content_digest.rs)
3. [checkpoint.rs](checkpoint.rs) 保存全文、seq、真实 SHA-256 与覆盖位置。重放时用事件/摘要核对基线，同序号不同正文不能互相覆盖。首次同步导入或无先前逐字事实时，保留真实 before（含不存在状态），写 sync_import 基线，随后将远端变更按 `SyncRemote` 标注及保存来源/父事件；apply 从已提交的作品文件取得 after，delete 保留删除事实。事务身份区分重试和 A→B→A→B 的再次编辑。来源不明须明示。
4. 无法修复的历史区间由 `seal_proof_continuity_gap` 写单个原子 JSON，封存缺失字段、身份、发现时间、真实基线及摘要，重试沿用原始快照。旧 gaps.jsonl 与其匹配的 continuity_gap 检查点是迁移输入，核对摘要后才转换。
5. [ProofReplaySession](replay.rs) 校验各来源链，检查点只加快定位。[章节时间线](replay/timeline.rs) 默认投影该章节的原始步骤，设备只作为本步来源显示。导出本步记录时仍使用原来的单设备校验包，包含基线、事件、计时、检查点和最终摘要；导出前提示包含历史正文。时间线不改原始证明、也不充当一条重新签发的哈希链。

章节回放未指定设备且不存在已保存的证明事件、检查点或连续性缺口时，JSON 接口返回 `{"noProofRecords":true}`，供播放器显示空态。指定设备无记录或文件读取失败时仍走错误分支，不返回空回放。

默认时间线不受查看设备影响。按各来源序列和可识别的同步前后关系排序，只有能对应原始事件的导入镜像才去重。没有原始记录时保留实际导入帧；相邻正文摘要无法衔接时提示版本跳转，按各步真实记录显示，不把并行修改当成连续输入。底层分区同时服务统计同步和本地证明写入，分区归属不决定时间线。

设备类型优先取原始编辑上的记录；后来的同步导入回执不会覆盖已有来源类型。

星图对应入口在 [starmap_replay.rs](starmap_replay.rs)，按对象变化应用 delta 并核验分支状态。新增统计图应从投影扩展，新增证明字段同时检查写入、旧格式读取、回放校验、导出以及同步路径。[zstd 0.13.3](https://docs.rs/zstd/0.13.3/zstd/)

## 统计口径

Qt 写作底栏的每日进度只按当前作品累计，仍沿用 Core 本地日历的真人输入统计。每部作品独立设置目标，未设时为 2,000 字；目标存于本机偏好，不写入作品数据或参与同步。

统计 Explorer 在一次请求中读取并合并同一份贡献事件，生涯总览、贡献明细与星图明细共用这份历史。保留文字仍分别按素材本体与实际画布实例核对；独立查询仍读取各自的最新数据。不跨请求缓存。

| 操作或数据 | 如何统计 |
| --- | --- |
| 章节正文编辑 | 保存成功的新增、删除和变更按真实输入事件；手打和输入法确认提交归人工输入，与粘贴、AI 插入分开。远端同步或无法确认来源只保留净变化，不计作本机输入；纯手打排行与速度不从当前正文字数反推。 |
| 作品的当前正文字数 | 按实际保存的章节正文读取，是当前存量；删除字数、粘贴和同步等的历史不会反推成手打量。 |
| 正文、星图前台时长 | 按各自的实测活动切片、设备和业务日汇总；后台处理、MCP 工具调用及没有切片的旧日志不补造时长。 |
| 星图对象 | 图和节点、边、子图入口、图内链接的已提交增删改，以及绑定、解绑、复制，记相应对象操作；MCP 记为 AI，界面操作默认人工。节点标题、简介和内容才参与节点文字变化，移动位置或边/链接标签不另计文字。 |
| 节点素材本体 | 以稳定本体 ID 记一次真实新增、修改、删除，没投放到画布也算；贡献总览中的当前存量按库归属，同一个本体只算一次。旧版能从回放确认本体身份的编辑仍保留原作者；没有证据的保留字归来源未知。单张星图的当前字数仍按该图上实际显示的节点统计。 |
| 投放、传播或移除素材实例 | 仍计对象操作并保留图回放；投放参考、共享修改传播及移除单个实例不会再计新增、修改或删除本体文字。复制已有素材也不算重新写出旧文字。文件夹或入库登记改变归属/目录，不算再次创作素材本体。 |
| 标签、绑定、锚点、名称条目、对象链接 | 成功持久化的对象、关系操作走独立贡献事件；标签名、锚点选区和链接本身不算撰写正文。 |
| Agent 请求输入与模型响应输出 | 只统计实际接入 Agent 的独立输入/输出事件，分别按发生时间和方向幂等累计。外部 MCP 看不到客户端整轮对话，不从工具次数或对象修改字数反推对话量。 |

贡献历史按照事件发生时的项目、来源和设备过滤；保留来源按当前内容的库归属对账，所查日期和设备不会把原作者洗掉。失败、查询只读、搜索/诊断、修复缓存、同步转运既有事实不另外计作人工或 AI 创作。以上是不同口径，不能把对象字数、正文字数和对话输入输出当作同一总量相加。

Qt 的星图创作记录走 [starmap_creation_history.rs](starmap_creation_history.rs) 的只读聚合投影。
以根图的历史可达关系筛选操作、融合各设备的已落盘事件，每帧保留原设备和本次操作的画布。
这不是合并后的手写证明；单设备校验链、旧格式读取和导出仍走原接口。

正文回放从检查点恢复文本时，若检查点确切匹配非零序号的编辑事件，帧的事件 ID、发生时间、来源和选区仍取自该事件。无对应编辑事件的基线及连续性缺口保留各自语义；设备显示名不参与上述事实。

回放请求同时给出事件位置和序号时，位置优先；序号不额外跨越缺口。按缺口序号或封存时间主动跳转仍可查看缺口基线。
