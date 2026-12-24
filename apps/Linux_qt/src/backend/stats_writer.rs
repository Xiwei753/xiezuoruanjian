// =============================================================================
// stats_writer.rs — 异步串行写作时间切片写入器，避免统计 I/O 阻塞 UI 线程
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
//         增加 Barrier 消息：退出流程发 Barrier 并等 ack，worker 处理到 Barrier
//         时前面所有时间切片已实际写盘，回 ack。
//
// Issue #935：QML 统计查询不再走「UI 线程 barrier().recv() 再读盘」，而是把
// QueryDashboard / QueryWritingStatus 等排进同一条串行队列。worker 消费到查询时
// 在 worker thread 里一次性生成快照并通过 completion 回报；completion 由上层用
// queued_callback 投递回 GUI 线程。查询只读 Core 已落盘统计。
//
// Issue #981 / #1075：stats writer 只负责前台写作时间切片。编辑字数与手写证明
// 由章节 actor 持久化原始事实，保存时经显式 proof batch 写入同一 journal；
// 这里不再接收编辑事实，也不再拿 Core 旧 pending proof map 当即时统计数据源。
//
// Issue #1075：待写队列只保留真实尚未写入的时间切片及其失败状态。Barrier 只在
// 仍有切片未写入时返回错误；已确认无法重试而丢弃的切片只保留诊断计数，不再让
// 未来 Barrier 永久失败，也不能把 join 成功等价于落盘成功。查询不因时间切片
// 积压而阻断历史统计读取。
//
// 统计页 Explorer 快照缓存挂在 writer handle 上：worker 在查询成功后写入，
// UI 线程可同步读取上次成功快照；workspace/data root 切换重建 writer 时随旧
// handle 一起失效，不跨工作区混用。

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use writer_core::api::WritingActivitySegmentInputDto;
use writer_core::storage::git_repo_layout::GitRepoLayout;

/// 待补写写作时间切片的近似字节数。
///
/// worker 在入队/出队时增量更新；UI 线程只读，不参与统计本身。
static PENDING_BYTES: AtomicUsize = AtomicUsize::new(0);

/// 待补写的写作时间切片条数。与 [`PENDING_BYTES`] 一起作为独立的写入错误状态，
/// 不参与统计查询结果（Issue #1075）。
static PENDING_RECORDS: AtomicUsize = AtomicUsize::new(0);

/// 已确认无法补写、实际丢失的时间切片累计条数。
///
/// 只用于诊断；不参与 Barrier 的未写入判定，也不随新 workspace 的 writer 启动而
/// 清零。当前待写队列是否为空与历史丢失是两个概念。
static WRITE_FAILURES: AtomicUsize = AtomicUsize::new(0);

/// 最近一次时间切片写入失败的文案。
///
/// 成功补写其它切片不会清空它：它代表最近一次真实失败，而不是“当前待写状态”。
static LAST_WRITE_ERROR: Mutex<Option<String>> = Mutex::new(None);

/// 当前待补写时间切片的近似占用字节。诊断线程读取，不阻塞 writer。
pub(crate) fn pending_bytes() -> usize {
    PENDING_BYTES.load(Ordering::Relaxed)
}

/// 当前等待按顺序补写的时间切片条数。
pub(crate) fn pending_records() -> usize {
    PENDING_RECORDS.load(Ordering::Relaxed)
}

/// 已确认无法补写而丢失的时间切片累计条数。
pub(crate) fn write_failures() -> usize {
    WRITE_FAILURES.load(Ordering::Relaxed)
}

/// 最近一次时间切片写入失败文案；没有失败时为 `None`。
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

fn segment_bytes(segment: &WritingActivitySegmentInputDto) -> usize {
    segment.project_id.len()
        + segment.volume_id.len()
        + segment.chapter_id.len()
        + segment.starmap_id.len()
        + segment.session_id.len()
        + segment.event_id.len()
}

/// 一条真实尚未写盘的时间切片，带预先算好的近似字节数。
struct PendingSegment {
    input: WritingActivitySegmentInputDto,
    bytes: usize,
}

fn push_pending(queue: &mut VecDeque<PendingSegment>, input: WritingActivitySegmentInputDto) {
    let bytes = segment_bytes(&input);
    PENDING_BYTES.fetch_add(bytes, Ordering::Relaxed);
    PENDING_RECORDS.fetch_add(1, Ordering::Relaxed);
    queue.push_back(PendingSegment { input, bytes });
}

/// 只在切片的写入真正成功后才出队并扣减计数。
fn pop_pending(queue: &mut VecDeque<PendingSegment>) -> Option<PendingSegment> {
    let segment = queue.pop_front()?;
    let mut current = PENDING_BYTES.load(Ordering::Relaxed);
    loop {
        let next = current.saturating_sub(segment.bytes);
        match PENDING_BYTES.compare_exchange_weak(
            current,
            next,
            Ordering::Relaxed,
            Ordering::Relaxed,
        ) {
            Ok(_) => break,
            Err(actual) => current = actual,
        }
    }
    let mut current = PENDING_RECORDS.load(Ordering::Relaxed);
    loop {
        let next = current.saturating_sub(1);
        match PENDING_RECORDS.compare_exchange_weak(
            current,
            next,
            Ordering::Relaxed,
            Ordering::Relaxed,
        ) {
            Ok(_) => break,
            Err(actual) => current = actual,
        }
    }
    Some(segment)
}

/// 统计查询完成回调：worker 在 worker thread 上调用，交回 `(request_id, 结果)`。
///
/// 实现方负责把结果投递回 GUI 线程（上层用 `qmetaobject::queued_callback` 包装），
/// 这里不接触任何 QObject/QML 对象。
pub(crate) type StatsQueryCallback = Box<dyn FnOnce(u32, Result<String, String>) + Send + Sync>;

/// Explorer 快照缓存键：请求预设 + 自选区间两端。
///
/// 与 [`StatsWriterMessage::QueryStatsExplorer`] 的查询参数一一对应，保证同一
/// 时间段与预设只命中同一条缓存，`custom` 不同起止日期不会互相覆盖。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct StatsExplorerCacheKey {
    preset: String,
    start: Option<String>,
    end: Option<String>,
}

/// 单个 stats writer 生命周期内的 Explorer 快照缓存（有上限的 FIFO）。
///
/// 缓存随 [`StatsWriterHandle::start`] 创建、随 handle 一起释放；workspace / data
/// root 切换时旧 writer 先 `shutdown_and_join` 再整体替换，所以缓存天然按工作区
/// 代际隔离，不需要额外把 data root 拼进键里。只保存成功查询的 JSON 文本，失败
/// 响应不覆盖旧快照。
const STATS_EXPLORER_CACHE_CAPACITY: usize = 32;

struct StatsExplorerCache {
    entries: HashMap<StatsExplorerCacheKey, String>,
    order: VecDeque<StatsExplorerCacheKey>,
}

impl StatsExplorerCache {
    fn new() -> Self {
        Self {
            entries: HashMap::new(),
            order: VecDeque::new(),
        }
    }

    fn get(&self, key: &StatsExplorerCacheKey) -> Option<String> {
        self.entries.get(key).cloned()
    }

    fn insert(&mut self, key: StatsExplorerCacheKey, json: String) {
        if !self.entries.contains_key(&key) {
            while self.order.len() >= STATS_EXPLORER_CACHE_CAPACITY {
                let Some(oldest) = self.order.pop_front() else {
                    break;
                };
                self.entries.remove(&oldest);
            }
            self.order.push_back(key.clone());
        }
        self.entries.insert(key, json);
    }
}

/// worker 消息：写入命令、barrier 同步点或一次性查询。
///
/// `Record` 携带一段已经测量完成的前台写作时间切片；`Barrier` 携带一个 ack
/// sender，worker 处理到这条消息时先把待写队列按顺序写到写不动为止，再回报：
/// 仍有切片未写盘时回 `Err`，不能把入队/join 成功当成写入完成。已确认无法重试
/// 的历史丢失只记诊断，不参与 Barrier 判定。查询消息与 Record 走同一条队列，
/// 但只读 Core 已落盘统计，不等待、也不补写时间切片（Issue #1075）。
enum StatsWriterMessage {
    Record(WritingActivitySegmentInputDto),
    Barrier(Sender<Result<(), String>>),
    QueryDashboard {
        request_id: u32,
        completion: StatsQueryCallback,
    },
    QueryWritingStatus {
        request_id: u32,
        project_id: String,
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
    /// 与 Explorer 同队列：worker 消费到它时直接复用 Core 的
    /// `get_writing_stats_heatmap_json`，不在 Qt 端重算每日字数。
    QueryStatsCalendar {
        request_id: u32,
        year: i32,
        completion: StatsQueryCallback,
    },
}

/// 一次时间切片写入失败。
///
/// 只有真正可重试的 I/O 失败留在队首继续按 event_id 重试；其它错误重放也不会
/// 成功，计入诊断后丢弃，不再阻塞当前待写队列或未来 Barrier。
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

/// 把一段写作时间切片写进 Core。
fn try_record_segment(
    api: &writer_core::api::WriterCoreApi,
    segment: &WritingActivitySegmentInputDto,
) -> Result<(), StatsWriteFailure> {
    api.record_writing_activity_segment(segment.clone())
        .map_err(|error| StatsWriteFailure {
            message: format!(
                "record_writing_activity_segment failed (event_id={}): {error}",
                segment.event_id
            ),
            retryable: is_retryable(&error),
        })
}

/// 从队首按顺序补写，返回仍未写盘的时间切片条数。
///
/// 健康队列为空时只做一次 O(1) 检查，不遍历历史；有积压时只尝试队首，
/// 可重试失败立即停止（保序），非可重试失败记诊断后继续处理下一条。
#[allow(clippy::while_let_loop)]
fn flush_pending_segments(
    api: &writer_core::api::WriterCoreApi,
    pending: &mut VecDeque<PendingSegment>,
) -> usize {
    loop {
        let Some(front) = pending.front() else {
            break;
        };
        match try_record_segment(api, &front.input) {
            Ok(()) => {
                let _ = pop_pending(pending);
            }
            Err(failure) => {
                note_write_error(&failure.message);
                if failure.retryable {
                    break;
                }
                // 非可重试：该切片真实丢失，只记诊断并出队，不再参与未来 Barrier。
                let _ = pop_pending(pending);
                WRITE_FAILURES.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
    pending.len()
}

/// 进程内唯一的串行 stats writer handle。
///
/// UI 线程持有 sender（enqueue 立刻返回），独立 worker thread 按顺序消费。
/// worker 持有自己的 `WriterCoreApi`，不访问任何 QObject/QML 对象。
///
/// Issue #843 复核评论 6045207375：handle 同时持有 sender 和 worker JoinHandle。
/// `shutdown_and_join` 先 take/drop sender（让 receiver 在消费完队列后结束），
/// 再 join worker 并返回尾部切片的真实落盘结果。`Drop` 也调同一套，保证即使
/// 忘记显式 shutdown 也不会丢统计。`sender`/`worker` 用 `Option` 是因为
/// `shutdown_and_join` 会 take 它们，Drop 时再次调用要能容忍已 take 的情况。
pub(crate) struct StatsWriterHandle {
    sender: Option<Sender<StatsWriterMessage>>,
    worker: Option<std::thread::JoinHandle<Result<(), String>>>,
    /// 与 worker 共享的 Explorer 快照缓存：worker 在查询成功后写入，UI 线程在
    /// 打开统计页/切换时段时同步读取。随 handle 生命周期按 workspace 隔离。
    explorer_cache: Arc<Mutex<StatsExplorerCache>>,
    /// `shutdown_and_join` 的最终落盘结果；writer 关闭后 barrier 必须回复它，
    /// 不能因为 sender 已关闭就默认写入成功。
    shutdown_result: Option<Result<(), String>>,
}

impl StatsWriterHandle {
    /// 创建新 writer：启动 worker thread，worker 持有自己的 WriterCoreApi。
    pub(crate) fn start(data_root: String, projects_root: String, layout: GitRepoLayout) -> Self {
        // 新 worker 有自己的空待写队列，所以 pending 统计归零；累计失败计数与
        // 最近失败原因不随 workspace 切换重置，退出/切换流程仍能看到历史失败。
        PENDING_BYTES.store(0, Ordering::Relaxed);
        PENDING_RECORDS.store(0, Ordering::Relaxed);
        // 初始化早于写作输入。切换作品或重建工作区写入器不重置进程时钟。
        static LAUNCHED_AT_MS: std::sync::OnceLock<i64> = std::sync::OnceLock::new();
        let launched_at_ms = *LAUNCHED_AT_MS.get_or_init(|| chrono::Utc::now().timestamp_millis());
        let (sender, receiver) = mpsc::channel::<StatsWriterMessage>();
        let explorer_cache = Arc::new(Mutex::new(StatsExplorerCache::new()));
        let worker_explorer_cache = Arc::clone(&explorer_cache);
        let worker = std::thread::Builder::new()
            .name("stats-writer".to_string())
            .spawn(move || -> Result<(), String> {
                let api = crate::backend::app_backend::with_layout_core_api(
                    &data_root,
                    &projects_root,
                    &layout,
                );
                // 待写队列只保存真实尚未写盘的时间切片；失败状态按 event_id 保留，
                // 写入路径从队首按顺序补写，不在查询路径重放（Issue #1075）。
                let mut pending_segments: VecDeque<PendingSegment> = VecDeque::new();
                let checkpoint = || {
                    if let Err(error) = api.checkpoint_writing_session_pace(launched_at_ms) {
                        note_write_error(&format!("checkpoint writing pace: {error}"));
                    }
                };
                let interval = std::time::Duration::from_secs(60);
                let mut next_checkpoint = std::time::Instant::now() + interval;
                loop {
                    let now = std::time::Instant::now();
                    if now >= next_checkpoint {
                        checkpoint();
                        next_checkpoint = now + interval;
                    }
                    let msg = match receiver
                        .recv_timeout(next_checkpoint.saturating_duration_since(now))
                    {
                        Ok(msg) => msg,
                        Err(mpsc::RecvTimeoutError::Timeout) => continue,
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    };
                    match msg {
                        StatsWriterMessage::Record(input) => {
                            // 先补写更早的失败切片，保持事件顺序；仍有可重试
                            // 失败时新切片排到队尾，等下一次写入或 barrier 再试。
                            let remaining = flush_pending_segments(&api, &mut pending_segments);
                            if remaining == 0 {
                                match try_record_segment(&api, &input) {
                                    Ok(()) => {}
                                    Err(failure) => {
                                        note_write_error(&failure.message);
                                        if failure.retryable {
                                            push_pending(&mut pending_segments, input);
                                        } else {
                                            WRITE_FAILURES.fetch_add(1, Ordering::Relaxed);
                                        }
                                    }
                                }
                            } else {
                                push_pending(&mut pending_segments, input);
                            }
                        }
                        StatsWriterMessage::Barrier(ack) => {
                            // Barrier 只表达“当前待写队列是否已经写盘”：历史丢失
                            // 只记诊断，不能让后续 Barrier 永久失败、锁死退出。
                            let remaining = flush_pending_segments(&api, &mut pending_segments);
                            let result = if remaining > 0 {
                                Err(format!(
                                    "stats-writer: {remaining} 条写作时间切片尚未写盘成功"
                                ))
                            } else {
                                Ok(())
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
                            project_id,
                            completion,
                        } => {
                            let result = api
                                .get_writing_session_pace_json(launched_at_ms)
                                .and_then(|pace| {
                                    api.get_today_project_writing_stats_summary_json(&project_id)
                                        .map(|today| (pace, today))
                                })
                                .map(|(pace, today)| {
                                    format!("{{\"sessionPace\":{pace},\"today\":{today}}}")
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
                            // 直接生成 Explorer 快照，不因时间切片积压阻断查询。
                            checkpoint();
                            next_checkpoint = std::time::Instant::now() + interval;
                            let result = api
                                .get_elapsed_writing_stats_explorer_json(
                                    &preset,
                                    start.as_deref(),
                                    end.as_deref(),
                                )
                                .map_err(|e| e.to_string());
                            if let Ok(ref json) = result {
                                let key = StatsExplorerCacheKey {
                                    preset,
                                    start,
                                    end,
                                };
                                let mut cache = worker_explorer_cache
                                    .lock()
                                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                                cache.insert(key, json.clone());
                            }
                            completion(request_id, result);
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
                // 退出前最后再补写一次；仍写不进去的切片必须把真实失败返回给
                // 退出流程。已丢弃切片只留在诊断计数里，不作为永久失败条件。
                let remaining = flush_pending_segments(&api, &mut pending_segments);
                checkpoint();
                if remaining > 0 {
                    WRITE_FAILURES.fetch_add(remaining, Ordering::Relaxed);
                    Err(format!(
                        "stats writer stopped with {remaining} activity segment(s) unwritten"
                    ))
                } else {
                    Ok(())
                }
            })
            .expect("failed to spawn stats-writer thread");
        Self {
            sender: Some(sender),
            worker: Some(worker),
            explorer_cache,
            shutdown_result: None,
        }
    }

    /// UI 线程调用：把一段写作时间切片放进 channel，立刻返回。
    ///
    /// Issue #935：发送失败（worker 已退出）不再静默丢弃，明确返回上层，
    /// 由调用方决定显示错误还是降级，避免统计事实无声丢失。
    pub(crate) fn enqueue(&self, input: WritingActivitySegmentInputDto) -> Result<(), String> {
        let Some(sender) = self.sender.as_ref() else {
            return Err("stats writer is shut down".to_string());
        };
        sender
            .send(StatsWriterMessage::Record(input))
            .map_err(|_| "stats writer worker has exited".to_string())
    }

    /// Issue #935：把「统计面板快照」查询排进同一条串行队列。
    ///
    /// worker 消费到这条消息时直接读 Core 已落盘统计生成快照并通过 completion
    /// 回报；UI 线程不再 `barrier().recv()`，查询也不等待时间切片积压。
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
        project_id: String,
        completion: StatsQueryCallback,
    ) -> Result<(), String> {
        let Some(sender) = self.sender.as_ref() else {
            return Err("stats writer is shut down".to_string());
        };
        sender
            .send(StatsWriterMessage::QueryWritingStatus {
                request_id,
                project_id,
                completion,
            })
            .map_err(|_| "stats writer worker has exited".to_string())
    }

    /// Issue #946：把「统计页 Explorer 快照」查询排进同一条串行队列。
    ///
    /// 与 [`Self::query_dashboard`] 同一队列口径：worker 消费到它时直接读 Core
    /// 已落盘统计并在 worker thread 里生成 Explorer 快照，不等待时间切片积压。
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

    /// 同步读取指定 preset/区间的最近一次成功 Explorer 快照。
    ///
    /// 只读内存缓存，不排队、不触碰磁盘，供统计页打开或切换时段时先展示旧快照，
    /// 随后仍由调用方发起一次 [`Self::query_stats_explorer`] 拉取最新数据。
    /// 未命中（含缓存尚未填充）返回 `None`；writer 已 shutdown 时缓存仍可读到
    /// 同一 workspace 的上次成功结果，直到 handle 被替换/释放。
    pub(crate) fn cached_stats_explorer(
        &self,
        preset: &str,
        start: Option<&str>,
        end: Option<&str>,
    ) -> Option<String> {
        let key = StatsExplorerCacheKey {
            preset: preset.to_string(),
            start: start.map(str::to_string),
            end: end.map(str::to_string),
        };
        self.explorer_cache
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(&key)
    }

    /// Issue #960：把「指定公历年的每日码字日历」查询排进同一条串行队列。
    ///
    /// 与 [`Self::query_stats_explorer`] 同一队列口径：直接读 Core 已落盘统计，
    /// 在 worker thread 里调用 Core 的每日快照入口，不等待时间切片积压。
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

    /// 同步 barrier：等 worker 把待写时间切片按顺序写到写不动为止。
    ///
    /// 只在退出流程调用，不在输入热路径调用。worker 串行消费，处理到 Barrier
    /// 时队首能写的切片都已实际落盘。
    ///
    /// 返回 `Ok(())` 表示当前没有未写盘的时间切片（或没有 writer，直接通过）；
    /// 返回 `Err(String)` 表示 worker 已退出，或仍有切片未写盘。历史丢失只记
    /// 诊断，不影响之后的 Barrier 结果。
    /// 调用方必须把它当成真实写入结果，不能拿旧磁盘数据冒充最新结果。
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
            // writer 已 shutdown：返回当时 join 得到的真实落盘结果，不能默认成功。
            self.shutdown_result.clone().unwrap_or(Ok(()))
        }
    }

    /// 先 drop sender 让 worker 消费完队列后退出，再 join worker 并返回尾部切片的
    /// 真实落盘结果。
    ///
    /// 幂等：多次调用安全，第二次直接返回首次结果。
    /// `reset_workspace_state` / `internal_open_data_root` 切换 workspace 时显式
    /// 调用，避免两个 writer 生命周期重叠或丢统计；`Drop` 也调同一套兜底。
    pub(crate) fn shutdown_and_join(&mut self) -> Result<(), String> {
        if let Some(result) = self.shutdown_result.clone() {
            return result;
        }
        // 先 take/drop sender，让 receiver 在消费完队列后结束。
        if let Some(sender) = self.sender.take() {
            drop(sender);
        }
        // 再 join worker，等待尾部切片真正落盘，并把失败结果保留给之后的 barrier。
        let result = match self.worker.take() {
            Some(worker) => match worker.join() {
                Ok(result) => result,
                Err(_) => {
                    Err("stats writer worker panicked before confirming durability".to_string())
                }
            },
            None => Ok(()),
        };
        self.shutdown_result = Some(result.clone());
        result
    }
}

impl Drop for StatsWriterHandle {
    fn drop(&mut self) {
        // 兜底：即使上层忘记显式 shutdown_and_join，drop 时也等 worker 把尾部
        // 切片落盘；失败不能再静默吞掉，至少写诊断。
        if let Err(error) = self.shutdown_and_join() {
            log::error!("stats-writer: shutdown left unwritten activity segments: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(preset: &str, start: Option<&str>, end: Option<&str>) -> StatsExplorerCacheKey {
        StatsExplorerCacheKey {
            preset: preset.to_string(),
            start: start.map(str::to_string),
            end: end.map(str::to_string),
        }
    }

    #[test]
    fn explorer_cache_keys_separate_preset_and_custom_ranges() {
        let mut cache = StatsExplorerCache::new();
        cache.insert(key("last7Days", None, None), "week".to_string());
        cache.insert(
            key("custom", Some("2025-01-01"), Some("2025-01-31")),
            "january".to_string(),
        );
        cache.insert(
            key("custom", Some("2025-02-01"), Some("2025-02-28")),
            "february".to_string(),
        );

        assert_eq!(
            cache.get(&key("last7Days", None, None)),
            Some("week".to_string())
        );
        assert_eq!(
            cache.get(&key("custom", Some("2025-01-01"), Some("2025-01-31"))),
            Some("january".to_string())
        );
        assert_eq!(
            cache.get(&key("custom", Some("2025-02-01"), Some("2025-02-28"))),
            Some("february".to_string())
        );
        assert_eq!(
            cache.get(&key("custom", Some("2025-01-01"), Some("2025-02-28"))),
            None
        );
    }

    #[test]
    fn explorer_cache_replaces_existing_key_and_evicts_oldest() {
        let mut cache = StatsExplorerCache::new();
        for index in 0..STATS_EXPLORER_CACHE_CAPACITY {
            let date = format!("2025-01-{index:02}");
            cache.insert(
                key("custom", Some(date.as_str()), None),
                format!("value-{index}"),
            );
        }
        // 更新已存在的键不增加条目数，也不应提前驱逐旧条目。
        cache.insert(key("custom", Some("2025-01-00"), None), "updated".to_string());
        assert_eq!(cache.entries.len(), STATS_EXPLORER_CACHE_CAPACITY);
        assert_eq!(
            cache.get(&key("custom", Some("2025-01-00"), None)),
            Some("updated".to_string())
        );

        // 插入新键驱逐最旧条目，容量保持上限。
        let overflow_key = key("custom", Some("2025-12-31"), None);
        cache.insert(overflow_key.clone(), "overflow".to_string());
        assert_eq!(cache.entries.len(), STATS_EXPLORER_CACHE_CAPACITY);
        assert_eq!(cache.get(&key("custom", Some("2025-01-00"), None)), None);
        assert_eq!(cache.get(&overflow_key), Some("overflow".to_string()));
    }
}
