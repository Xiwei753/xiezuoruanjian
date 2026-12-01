// =============================================================================
// stats_writer.rs — 异步串行统计写入器，避免统计 I/O 阻塞 UI 线程
// =============================================================================
//
// Issue #843: Linux_Qt 没有 Android 的 IO actor，StatsStore::record_event()
// 每条事件都做 create_dir_all -> open -> writeln -> close，每次按键都可能把
// 文件系统延迟塞回 UI 主线程。
//
// 解法：进程内唯一的串行 stats writer。UI 线程持有 sender（enqueue 立刻返回），
// 独立 worker thread 按顺序消费。worker 持有自己的 WriterCoreApi，不访问任何
// QObject/QML 对象。data root 变化时旧 writer 先 shutdown_and_join（drop sender
// 让 worker 消费完队列后退出，再 join 等待真正落盘），新 writer 用新 root 重建。
//
// Issue #843 复核评论 6045207375：两个生命周期问题修复。
// 问题1：spawn 返回的 JoinHandle 之前直接丢掉，drop Sender 只让 receiver.iter()
//         在消费完消息后退出，但没有等待 worker 真正退出，关程序时队列最后几条
//         统计事件可能来不及写盘。现在 handle 同时持有 sender 和 JoinHandle，
//         shutdown_and_join 先 drop sender 再 join worker，Drop 也调同一套。
// 问题2：写入在 worker thread，查询在 UI 线程用另一份 WriterCoreApi，两份 API
//         的内部锁不是同一把锁，对同一份 events.local/*.jsonl 没有顺序保证。
//         增加 Barrier 消息：查询前 UI 线程发 Barrier 并等 ack，worker 处理到
//         Barrier 时前面所有 Record 已落盘，回 ack，UI 线程再读磁盘。
//
// Issue #935：QML 统计页的一次性查询不再走「UI 线程 barrier().recv() 再读盘」，
// 而是把 QueryDashboard / QueryWritingStatus 排进同一条串行队列。worker 消费到
// 查询时，此前全部 Record 已处理完，它在 worker thread 里一次性生成快照/状态并
// 通过 completion 回报；completion 由上层用 queued_callback 投递回 GUI 线程。
// 写盘失败不伪装成查询成功，也不阻断查询（Issue #1075：单独记为写入错误状态）。
//
// Issue #935 复核：写盘失败不能只回报一次就假装成功。只有确实可重试的 I/O
// 失败命令保留在 worker 的待补写列表里，用首次入队就固定的 event_id /
// occurred_at_ms 在写入路径按顺序重放。
//
// Issue #1075：统计查询不再以「待补写列表非空」为全局阻断条件。查询直接从
// Core 读取已落盘事实；写入失败作为独立的写入错误状态（待补写条数、最近失败
// 原因）暴露给诊断，不再让统计页整体变成错误。Barrier 仍表达真实写入完成语义。

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::Mutex;
use writer_core::storage::git_repo_layout::GitRepoLayout;

/// 待补写编辑事实的近似字节数（Issue #1062 3.4：保存/证明队列字节）。
///
/// worker 每消费/补写一条命令后重算；UI 线程只读，不参与统计本身。
static PENDING_BYTES: AtomicUsize = AtomicUsize::new(0);

/// 待补写的可重试事实条数。与 [`PENDING_BYTES`] 一起作为独立的写入错误状态，
/// 不参与统计查询结果（Issue #1075）。
static PENDING_RECORDS: AtomicUsize = AtomicUsize::new(0);

/// 非可重试写入失败被丢弃的累计条数；只用于诊断，不重放。
static WRITE_FAILURES: AtomicUsize = AtomicUsize::new(0);

/// 最近一次统计写入失败的文案；成功写入后清空。
static LAST_WRITE_ERROR: Mutex<Option<String>> = Mutex::new(None);

/// 当前待补写编辑事实的近似占用字节。诊断线程读取，不阻塞 writer。
pub(crate) fn pending_bytes() -> usize {
    PENDING_BYTES.load(Ordering::Relaxed)
}

/// 当前等待按顺序补写的可重试事实条数。
pub(crate) fn pending_records() -> usize {
    PENDING_RECORDS.load(Ordering::Relaxed)
}

/// 已丢弃的非可重试写入失败累计条数。
pub(crate) fn write_failures() -> usize {
    WRITE_FAILURES.load(Ordering::Relaxed)
}

/// 最近一次统计写入失败文案；没有失败时为 `None`。
pub(crate) fn last_write_error() -> Option<String> {
    LAST_WRITE_ERROR.lock().ok().and_then(|slot| slot.clone())
}

/// 记录一次真实写入失败：诊断/写入错误状态读取，不阻断统计查询。
fn note_write_error(message: &str) {
    log::error!("stats-writer: {message}");
    if let Ok(mut slot) = LAST_WRITE_ERROR.lock() {
        *slot = Some(message.to_string());
    }
}

fn clear_write_error() {
    if let Ok(mut slot) = LAST_WRITE_ERROR.lock() {
        *slot = None;
    }
}

fn command_bytes(cmd: &StatsWriteCommand) -> usize {
    match cmd {
        StatsWriteCommand::Editor(input) => {
            input.project_id.len()
                + input.volume_id.len()
                + input.chapter_id.len()
                + input.event_id.len()
                + input.session_id.len()
                + input.baseline_text.as_ref().map_or(0, String::len)
                + input.before_text_sha256.len()
                + input.after_text_sha256.len()
                + input.sync_source_device_id.len()
                + input.parent_event_id.len()
                + input
                    .changes
                    .iter()
                    .map(|change| change.text.len().saturating_add(8))
                    .sum::<usize>()
        }
        StatsWriteCommand::ActivitySegment(segment) => {
            segment.project_id.len()
                + segment.volume_id.len()
                + segment.chapter_id.len()
                + segment.starmap_id.len()
                + segment.session_id.len()
                + segment.event_id.len()
        }
    }
}

fn refresh_pending_bytes(pending_records: &[StatsWriteCommand]) {
    let bytes = pending_records.iter().map(command_bytes).sum();
    PENDING_BYTES.store(bytes, Ordering::Relaxed);
    PENDING_RECORDS.store(pending_records.len(), Ordering::Relaxed);
}

/// UI 线程构造的写统计命令。只带统计事实，不带 QObject/QML 引用。
pub(crate) enum StatsWriteCommand {
    /// 一次编辑事务（字数事实 + 逐字变更 + 稳定身份）。
    ///
    /// Issue #1075：UI 线程已在 `record_editor_change_stats` 入口完成一次
    /// `EditorChangeDto` 类型转换；worker 只消费已经解码的事实，不再解析 JSON。
    Editor(writer_core::api::EditorChangeStatsInputDto),
    /// Issue #981：一段已经测量完成的前台写作时长。
    ActivitySegment(writer_core::api::WritingActivitySegmentInputDto),
}

/// 统计查询完成回调：worker 在 worker thread 上调用，交回 `(request_id, 结果)`。
///
/// 实现方负责把结果投递回 GUI 线程（上层用 `qmetaobject::queued_callback` 包装），
/// 这里不接触任何 QObject/QML 对象。
pub(crate) type StatsQueryCallback = Box<dyn FnOnce(u32, Result<String, String>) + Send + Sync>;

/// worker 消息：写入命令、barrier 同步点或一次性查询。
///
/// `Record` 携带一条写统计命令；`Barrier` 携带一个 ack sender，worker 处理到
/// 这条消息时说明前面所有 Record 已处理完，回 `ack.send(Ok(()))` 让 UI 线程继续；
/// 若补写后仍有失败命令，则回 `Err`，不能把失败当成写入完成。
/// `QueryDashboard` / `QueryWritingStatus`（Issue #935）与 Record 走同一条队列，
/// 消费到查询时此前全部编辑事实已处理完（成功落盘或已归入写入失败状态），
/// 查询只读 Core 已落盘事实；Issue #1075 起不再因待补写列表非空而阻断查询。
enum StatsWriterMessage {
    Record(StatsWriteCommand),
    Barrier(Sender<Result<(), String>>),
    QueryDashboard {
        request_id: u32,
        completion: StatsQueryCallback,
    },
    QueryWritingStatus {
        request_id: u32,
        window_seconds: u32,
        completion: StatsQueryCallback,
    },
    /// Issue #946：统计页 Explorer 快照（生涯摘要 + 四个时段卡 + 选中时段详情）。
    ///
    /// `preset` 为固定字符串（`last7Days` / `last30Days` / `last6Months` /
    /// `lifetime` / `custom`）；`custom` 必须同时携带 `start` / `end`
    /// （`YYYY-MM-DD`，两端包含），其余预设两端为 `None`。
    QueryStatsExplorer {
        request_id: u32,
        preset: String,
        start: Option<String>,
        end: Option<String>,
        completion: StatsQueryCallback,
    },
    /// Issue #960：统计页每日码字日历（指定公历年的逐日人工输入快照）。
    ///
    /// 与 Explorer 同队列：worker 消费到它时此前全部 Record 已处理完，
    /// 直接复用 Core 的 `get_writing_stats_heatmap_json`，不在 Qt 端重算每日字数。
    QueryStatsCalendar {
        request_id: u32,
        year: i32,
        completion: StatsQueryCallback,
    },
}

/// 一次统计写入失败。
///
/// 只有真正可重试的 I/O 失败才进入待补写列表；其它错误（无效事实、JSON
/// 契约错误等）重放也不会成功，记入写入错误状态后丢弃，不能永久阻塞队列。
struct StatsWriteFailure {
    message: String,
    retryable: bool,
}

fn is_retryable(error: &writer_core::api::error::WriterError) -> bool {
    matches!(
        error,
        writer_core::api::error::WriterError::Io(_)
            | writer_core::api::error::WriterError::RetryableIo(_)
    )
}

/// 把一条统计命令写进 Core；失败时返回分类结果，由调用方决定补写还是丢弃。
fn try_record_stats(
    api: &writer_core::api::WriterCoreApi,
    cmd: &StatsWriteCommand,
) -> Result<(), StatsWriteFailure> {
    match cmd {
        StatsWriteCommand::Editor(input) => api
            .record_editor_change_stats(input.clone())
            .map_err(|error| StatsWriteFailure {
                message: format!(
                    "record_editor_change_stats failed (event_id={}): {error}",
                    input.event_id
                ),
                retryable: is_retryable(&error),
            }),
        StatsWriteCommand::ActivitySegment(segment) => api
            .record_writing_activity_segment(segment.clone())
            .map_err(|error| StatsWriteFailure {
                message: format!(
                    "record_writing_activity_segment failed (event_id={}): {error}",
                    segment.event_id
                ),
                retryable: is_retryable(&error),
            }),
    }
}

/// 按入队顺序补写待补写命令，返回仍未成功的数量。
///
/// 遇到可重试失败后保持严格顺序：该条及其后的命令都不越过它重放，
/// 避免统计事件乱序；非可重试失败只记诊断并丢弃，不再反复重放。
fn flush_pending_records(
    api: &writer_core::api::WriterCoreApi,
    pending_records: &mut Vec<StatsWriteCommand>,
) -> usize {
    if pending_records.is_empty() {
        return 0;
    }
    let mut still_failed = Vec::new();
    let mut blocked = false;
    for cmd in pending_records.drain(..) {
        if blocked {
            still_failed.push(cmd);
            continue;
        }
        match try_record_stats(api, &cmd) {
            Ok(()) => clear_write_error(),
            Err(failure) => {
                note_write_error(&failure.message);
                if failure.retryable {
                    still_failed.push(cmd);
                    blocked = true;
                } else {
                    WRITE_FAILURES.fetch_add(1, Ordering::Relaxed);
                }
            }
        }
    }
    *pending_records = still_failed;
    refresh_pending_bytes(pending_records);
    pending_records.len()
}

/// 进程内唯一的串行 stats writer handle。
///
/// UI 线程持有 sender（enqueue 立刻返回），独立 worker thread 按顺序消费。
/// worker 持有自己的 `WriterCoreApi`，不访问任何 QObject/QML 对象。
///
/// Issue #843 复核评论 6045207375：handle 同时持有 sender 和 worker JoinHandle。
/// `shutdown_and_join` 先 take/drop sender（让 receiver 在消费完队列后结束），
/// 再 join worker（等待尾部事件真正落盘）。`Drop` 也调同一套，保证即使忘记
/// 显式 shutdown 也不会丢统计。`sender`/`worker` 用 `Option` 是因为
/// `shutdown_and_join` 会 take 它们，Drop 时再次调用要能容忍已 take 的情况。
pub(crate) struct StatsWriterHandle {
    sender: Option<Sender<StatsWriterMessage>>,
    worker: Option<std::thread::JoinHandle<()>>,
}

impl StatsWriterHandle {
    /// 创建新 writer：启动 worker thread，worker 持有自己的 WriterCoreApi。
    pub(crate) fn start(data_root: String, projects_root: String, layout: GitRepoLayout) -> Self {
        // 新 worker 没有继承旧进程/旧 workspace 的内存待补写列表，写入错误状态
        // 也从零开始；已持久化的原始证明事实由章节草稿/保存链按事件 ID 承接。
        PENDING_BYTES.store(0, Ordering::Relaxed);
        PENDING_RECORDS.store(0, Ordering::Relaxed);
        WRITE_FAILURES.store(0, Ordering::Relaxed);
        clear_write_error();
        let (sender, receiver) = mpsc::channel::<StatsWriterMessage>();
        let worker = std::thread::Builder::new()
            .name("stats-writer".to_string())
            .spawn(move || {
                let api = crate::backend::app_backend::with_layout_core_api(
                    &data_root,
                    &projects_root,
                    &layout,
                );
                // Issue #935 复核 / Issue #1075：Record 写盘失败不吞掉——只把
                // 确实可重试的 I/O 失败保留在待补写列表里，用固定的
                // event_id / occurred_at_ms 在**写入路径**按顺序重放；
                // 查询路径直接从 Core 读取已落盘事实，不再重放整份失败列表。
                let mut pending_records: Vec<StatsWriteCommand> = Vec::new();
                for msg in receiver.iter() {
                    match msg {
                        StatsWriterMessage::Record(cmd) => {
                            // 先补写更早的失败事实，保持事件顺序；仍有可重试
                            // 失败时新事实排到队尾，等下一次写入或 barrier 再试。
                            let remaining = flush_pending_records(&api, &mut pending_records);
                            if remaining == 0 {
                                match try_record_stats(&api, &cmd) {
                                    Ok(()) => clear_write_error(),
                                    Err(failure) => {
                                        note_write_error(&failure.message);
                                        if failure.retryable {
                                            pending_records.push(cmd);
                                        } else {
                                            WRITE_FAILURES.fetch_add(1, Ordering::Relaxed);
                                        }
                                    }
                                }
                            } else {
                                pending_records.push(cmd);
                            }
                            refresh_pending_bytes(&pending_records);
                        }
                        StatsWriterMessage::Barrier(ack) => {
                            // Barrier 表达真实写入完成语义：先尽量补写前面的
                            // 失败事实；仍有失败时如实回传错误，不能用查询成功
                            // 或“已入队”冒充已落盘。
                            let remaining = flush_pending_records(&api, &mut pending_records);
                            let result = if remaining == 0 {
                                Ok(())
                            } else {
                                Err(format!("stats-writer: {remaining} 条编辑事实尚未写盘成功"))
                            };
                            let _ = ack.send(result);
                        }
                        StatsWriterMessage::QueryDashboard {
                            request_id,
                            completion,
                        } => {
                            // Issue #1075：查询只读 Core 已落盘事实。真实写入失败
                            // 走单独的写入错误状态，不再把整个统计页变成错误。
                            completion(
                                request_id,
                                api.get_writing_stats_dashboard_json()
                                    .map_err(|e| e.to_string()),
                            );
                        }
                        StatsWriterMessage::QueryWritingStatus {
                            request_id,
                            window_seconds,
                            completion,
                        } => {
                            let result = api
                                .get_current_writing_speed_json(window_seconds)
                                .and_then(|speed| {
                                    api.get_today_writing_stats_summary_json()
                                        .map(|today| (speed, today))
                                })
                                .map(|(speed, today)| {
                                    format!("{{\"currentSpeed\":{speed},\"today\":{today}}}")
                                })
                                .map_err(|e| e.to_string());
                            completion(request_id, result);
                        }
                        StatsWriterMessage::QueryStatsExplorer {
                            request_id,
                            preset,
                            start,
                            end,
                            completion,
                        } => {
                            // Issue #946 / Issue #1075：与 QueryDashboard 同口径，
                            // 直接生成 Explorer 快照，不因统计写入积压阻断查询。
                            completion(
                                request_id,
                                api.get_writing_stats_explorer_json(
                                    &preset,
                                    start.as_deref(),
                                    end.as_deref(),
                                )
                                .map_err(|e| e.to_string()),
                            );
                        }
                        StatsWriterMessage::QueryStatsCalendar {
                            request_id,
                            year,
                            completion,
                        } => {
                            // Issue #960 / Issue #1075：直接让 Core 生成该年的逐日
                            // 人工输入快照，不在查询时补写失败列表。
                            completion(
                                request_id,
                                api.get_writing_stats_heatmap_json(year)
                                    .map_err(|e| e.to_string()),
                            );
                        }
                    }
                }
                // 退出前最后再补写一次，尽量不丢尾部失败事实。
                let _ = flush_pending_records(&api, &mut pending_records);
            })
            .expect("failed to spawn stats-writer thread");
        Self {
            sender: Some(sender),
            worker: Some(worker),
        }
    }

    /// UI 线程调用：把命令放进 channel，立刻返回。
    ///
    /// Issue #935：发送失败（worker 已退出）不再静默丢弃，明确返回上层，
    /// 由调用方决定显示错误还是降级，避免统计事实无声丢失。
    pub(crate) fn enqueue(&self, cmd: StatsWriteCommand) -> Result<(), String> {
        let Some(sender) = self.sender.as_ref() else {
            return Err("stats writer is shut down".to_string());
        };
        sender
            .send(StatsWriterMessage::Record(cmd))
            .map_err(|_| "stats writer worker has exited".to_string())
    }

    /// Issue #935：把「统计面板快照」查询排进同一条串行队列。
    ///
    /// worker 消费到这条消息时，之前全部 Record 已处理完，它在 worker thread
    /// 里一次性生成快照并通过 completion 回报；UI 线程不再 `barrier().recv()`。
    pub(crate) fn query_dashboard(
        &self,
        request_id: u32,
        completion: StatsQueryCallback,
    ) -> Result<(), String> {
        let Some(sender) = self.sender.as_ref() else {
            return Err("stats writer is shut down".to_string());
        };
        sender
            .send(StatsWriterMessage::QueryDashboard {
                request_id,
                completion,
            })
            .map_err(|_| "stats writer worker has exited".to_string())
    }

    /// Issue #935：把「实时速度 + 今日汇总」查询排进同一条串行队列。
    pub(crate) fn query_writing_status(
        &self,
        request_id: u32,
        window_seconds: u32,
        completion: StatsQueryCallback,
    ) -> Result<(), String> {
        let Some(sender) = self.sender.as_ref() else {
            return Err("stats writer is shut down".to_string());
        };
        sender
            .send(StatsWriterMessage::QueryWritingStatus {
                request_id,
                window_seconds,
                completion,
            })
            .map_err(|_| "stats writer worker has exited".to_string())
    }

    /// Issue #946：把「统计页 Explorer 快照」查询排进同一条串行队列。
    ///
    /// 与 [`Self::query_dashboard`] 同一队列口径：worker 消费到它时此前全部
    /// Record 已处理完，在 worker thread 里调用 Core 的 Explorer 入口，
    /// UI 线程不阻塞。
    pub(crate) fn query_stats_explorer(
        &self,
        request_id: u32,
        preset: String,
        start: Option<String>,
        end: Option<String>,
        completion: StatsQueryCallback,
    ) -> Result<(), String> {
        let Some(sender) = self.sender.as_ref() else {
            return Err("stats writer is shut down".to_string());
        };
        sender
            .send(StatsWriterMessage::QueryStatsExplorer {
                request_id,
                preset,
                start,
                end,
                completion,
            })
            .map_err(|_| "stats writer worker has exited".to_string())
    }

    /// Issue #960：把「指定公历年的每日码字日历」查询排进同一条串行队列。
    ///
    /// 与 [`Self::query_stats_explorer`] 同一队列口径：worker 消费到它时此前全部
    /// Record 已处理完，在 worker thread 里调用 Core 的每日快照入口。
    pub(crate) fn query_stats_calendar(
        &self,
        request_id: u32,
        year: i32,
        completion: StatsQueryCallback,
    ) -> Result<(), String> {
        let Some(sender) = self.sender.as_ref() else {
            return Err("stats writer is shut down".to_string());
        };
        sender
            .send(StatsWriterMessage::QueryStatsCalendar {
                request_id,
                year,
                completion,
            })
            .map_err(|_| "stats writer worker has exited".to_string())
    }

    /// 同步 barrier：等 worker 把前面所有 Record 落盘后再返回。
    ///
    /// 只在查询统计时调用，不在输入热路径调用。worker 串行消费，处理到 Barrier
    /// 时前面所有 Record 已落盘，回 ack 后 UI 线程再读磁盘，保证查询看到最新数据。
    ///
    /// 返回 `Ok(())` 表示 barrier 成功（或没有 writer，直接通过）；
    /// 返回 `Err(String)` 表示 worker 已退出，或补写后仍有失败命令。
    /// 调用方应走明确错误/空结果，不能拿旧磁盘数据冒充最新结果。
    pub(crate) fn barrier(&self) -> Result<(), String> {
        if let Some(ref sender) = self.sender {
            let (ack_tx, ack_rx) = std::sync::mpsc::channel::<Result<(), String>>();
            if sender.send(StatsWriterMessage::Barrier(ack_tx)).is_err() {
                return Err("stats writer worker has exited".to_string());
            }
            ack_rx
                .recv()
                .map_err(|_| "stats writer worker dropped barrier ack".to_string())?
        } else {
            Ok(()) // sender 已被 take（shutdown 过），按无 writer 处理
        }
    }

    /// 先 drop sender 让 worker 消费完队列后退出，再 join worker 等待尾部事件落盘。
    ///
    /// 幂等：多次调用安全，第二次 take 拿到 None 直接跳过。
    /// `reset_workspace_state` / `internal_open_data_root` 切换 workspace 时显式
    /// 调用，避免两个 writer 生命周期重叠或丢统计；`Drop` 也调同一套兜底。
    pub(crate) fn shutdown_and_join(&mut self) {
        // 先 take/drop sender，让 receiver 在消费完队列后结束。
        if let Some(sender) = self.sender.take() {
            drop(sender);
        }
        // 再 join worker，等待尾部事件落盘。
        if let Some(worker) = self.worker.take() {
            if let Err(e) = worker.join() {
                log::error!("stats-writer: worker thread join failed: {:?}", e);
            }
        }
    }
}

impl Drop for StatsWriterHandle {
    fn drop(&mut self) {
        // 兜底：即使上层忘记显式 shutdown_and_join，drop 时也等 worker 把尾部
        // 事件落盘，避免关程序时丢统计。
        self.shutdown_and_join();
    }
}
