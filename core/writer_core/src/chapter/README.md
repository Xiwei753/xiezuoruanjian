# 章节与版本化提交

[mod.rs](mod.rs) 定义 `Chapter`、`ChapterContent`、字数计算和列表/增删改入口。每章在卷下用稳定 ID 寻址，纯 UTF-8 正文存 `chapter.md`，标题、顺序、字数和版本等元数据存 `chapter.meta.json`。读入口返回拥有数据的结构体，调用方渲染与排版时保留原文。

[commit.rs](commit.rs) 定义 `ChapterKey`、`ChapterVersion`、`ChapterCommitRequest` 与回执。版本同时含对象 generation、revision 和正文摘要，用于区分删除后重建、同章新提交和正文差异。[save.rs](save.rs) 将编辑器保存路由到 `commit_chapter`，在工作区写锁内核对期望版本、空覆盖许可和 no-op。版本冲突保留双方处理所需材料，由服务层向平台返回；合法清空走显式入口。

实际写入顺序从 [journal](commit/journal.rs) 到 [publish](commit/publish.rs)。journal 保存 before/after 事实及待发布的附件、证明和 ack；重启时按摘要与进度重放，避免旧暂存覆盖更新的正文。journal 门面保留 durable 清单、阶段发布与恢复入口，提交主流程在 [commit_flow.rs](commit/journal/commit_flow.rs) 里裁决并落盘，投影确认在 [ack.rs](commit/journal/ack.rs)。[changes.rs](changes.rs) 将已改变的路径交给工作区历史，跨卷移动的完整计划、journal 事务与来源目录清理在 [move_ops.rs](changes/move_ops.rs)。扩展写入口时应复用这个协议，同时考虑 no-op、失败重试与调用侧的草稿确认。[存储与恢复](../storage/README.md) · [写作证明](../writing_stats/README.md)

跨卷移动提交失败时，原地恢复只重放移动 journal 记录的事务 ID；目标文件未持久化时不删除源文件或另开事务重放，作品内其他待恢复事务由各自入口处理。

章节备注是 `Chapter.note: Option<String>`，保存在 `chapter.meta.json`，`update_chapter_note` 单独更新；在作品树中移动或重排章节时仍按稳定 chapter ID 定位。正文的 `word_count` 统计非空白字符，revision 随正文真实变化推进。`ChapterSaveReceipt` 携带提交序号、版本、长度、正文与元数据摘要、尚待完成的投影，供平台区分正文已提交与附加工作待确认。

`chapter.meta.json` 的 `updated_at` 表示最后一次可确认的正文编辑时间。正文不变的改名、备注和排序不更新它；同步提交仅在来源元数据与正文摘要相符时沿用来源时间，否则不把下载落盘时间伪装成编辑时间。[同步提交](../sync/README.md)

旧清单把发生时间记为 0 时，正文同步回放事件优先复用上述已核对的来源时间；清单非零时间保留原值，来源设备仍取正文记录。
