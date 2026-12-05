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
5. [ProofReplaySession](replay.rs) 打开时校验设备分支全链，检查点只加快定位，按章节事件位置 0..N 返回帧，跨设备按分支展示。校验失败标在回放/导出结果。导出 JSON 包含格式、作品/章节、设备与会话、基线、事件、时长切片、检查点及最终 SHA-256，并标明 containsHistoricalText。平台导出前应提示包含历史正文。哈希验证的是既有记录与内容的一致性；人工、AI、同步等来源由实际事件表达。

星图对应入口在 [starmap_replay.rs](starmap_replay.rs)，按对象变化应用 delta 并核验分支状态。新增统计图应从投影扩展，新增证明字段同时检查写入、旧格式读取、回放校验、导出以及同步路径。[zstd 0.13.3](https://docs.rs/zstd/0.13.3/zstd/)
