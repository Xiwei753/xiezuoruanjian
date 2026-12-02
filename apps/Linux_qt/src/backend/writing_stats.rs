// =============================================================================
// writing_stats.rs — 写作统计上报与查询（从 editor_backend.rs 拆分）
// =============================================================================

use super::*;

/// Issue #981：Linux Qt 前台写作会话运行时。
///
/// `WritingSessionClock` 只接收单调毫秒，这里用进程启动后的 `Instant` 提供；
/// 墙钟只在会话第一次输入时锚定一次。统计数据提交走异步串行 writer，不在输入
/// 热路径做磁盘 I/O。
pub(crate) struct LinuxWritingSession {
    clock: writer_core::writing_stats::WritingSessionClock,
    started_at: std::time::Instant,
    /// 正文页 + 应用/窗口当前是否在前台可写。后台迟到的 IME 提交不得重新开始计时。
    foreground: bool,
}

impl Default for LinuxWritingSession {
    fn default() -> Self {
        Self {
            clock: writer_core::writing_stats::WritingSessionClock::new(),
            started_at: std::time::Instant::now(),
            foreground: false,
        }
    }
}

impl LinuxWritingSession {
    fn now_mono_ms(&self) -> i64 {
        i64::try_from(self.started_at.elapsed().as_millis()).unwrap_or(i64::MAX)
    }

    fn now_wall_ms() -> i64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|elapsed| i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX))
            .unwrap_or(0)
    }
}

impl AppBackend {
    fn enqueue_writing_activity_segments(
        &self,
        segments: Vec<writer_core::writing_stats::WritingActivitySegment>,
    ) {
        let _ = self.try_enqueue_writing_activity_segments(segments);
    }

    /// 把计时切片排进 stats writer；失败时保留具体原因，供退出流程拒绝关窗。
    fn try_enqueue_writing_activity_segments(
        &self,
        segments: Vec<writer_core::writing_stats::WritingActivitySegment>,
    ) -> Result<(), String> {
        if segments.is_empty() {
            return Ok(());
        }
        let Some(ref writer) = self.stats_writer else {
            return Ok(());
        };
        for segment in segments {
            let starmap_id = segment.star_map_id().unwrap_or_default().to_string();
            let input = writer_core::api::WritingActivitySegmentInputDto {
                event_id: segment.event_id,
                platform: "linux".to_string(),
                project_id: segment.project_id,
                volume_id: segment.volume_id,
                chapter_id: segment.chapter_id,
                starmap_id,
                session_id: segment.session_id,
                start_at_ms: segment.start_at_ms,
                end_at_ms: segment.end_at_ms,
                pause_reason: segment.pause_reason,
            };
            if let Err(e) = writer.enqueue(input) {
                self.debug_error(
                    "stats",
                    "record_writing_activity_segment_enqueue_failed",
                    &e,
                );
                return Err(e);
            }
        }
        Ok(())
    }

    /// 星图第一次真实人工操作：开始/切换星图前台计时。
    ///
    /// 只有平台 UI 的成功写操作会调用；后台 MCP 写入不会走到这里，因此不能
    /// 冒充人工创作时间。星图没有所属项目时仍进入全局汇总。
    pub(crate) fn note_human_starmap_operation(&self, starmap_id: &str) {
        if starmap_id.is_empty() {
            return;
        }
        let project_id = self
            .core_api()
            .and_then(|api| api.get_starmap(starmap_id).ok())
            .and_then(|meta| meta.project_id);
        let segments = {
            let mut session = self
                .writing_session
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if !session.foreground {
                return;
            }
            let mono_ms = session.now_mono_ms();
            let wall_ms = LinuxWritingSession::now_wall_ms();
            session.clock.on_first_human_starmap_operation(
                mono_ms,
                wall_ms,
                project_id.as_deref(),
                starmap_id,
                "",
                writer_core::writing_stats::Platform::Desktop,
                "",
            )
        };
        self.enqueue_writing_activity_segments(segments);
    }

    /// Issue #981：首次人工输入开始计时；暂停后再次输入恢复计时。
    ///
    /// 只有真人输入/删除会走到这里；粘贴、撤销、格式化等事务不算人工输入，
    /// 也不启动写作计时。
    pub(crate) fn on_human_writing_edit(
        &self,
        project_id: &str,
        volume_id: &str,
        chapter_id: &str,
    ) {
        let segments = {
            let mut session = self
                .writing_session
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if !session.foreground {
                return;
            }
            let mono_ms = session.now_mono_ms();
            let wall_ms = LinuxWritingSession::now_wall_ms();
            session.clock.on_first_human_edit(
                mono_ms,
                wall_ms,
                project_id,
                volume_id,
                chapter_id,
                "",
                writer_core::writing_stats::Platform::Desktop,
                "",
            )
        };
        self.enqueue_writing_activity_segments(segments);
    }

    /// 当前真实写作会话 ID；未开始计时时为空。
    pub(crate) fn current_writing_session_id(&self) -> String {
        let session = self
            .writing_session
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        session.clock.session_id().to_string()
    }

    /// Issue #981：30 秒心跳把已完成切片异步落盘，保持会话继续。
    pub(crate) fn writing_session_heartbeat(&self) {
        let segments = {
            let mut session = self
                .writing_session
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let mono_ms = session.now_mono_ms();
            session.clock.on_heartbeat(
                mono_ms,
                "",
                writer_core::writing_stats::Platform::Desktop,
                "",
            )
        };
        self.enqueue_writing_activity_segments(segments);
    }

    /// Issue #981：切换应用/最小化/锁屏/离开正文/手动暂停，立即结束当前切片。
    pub(crate) fn pause_writing_session(&self, reason: &str) {
        let segments = {
            let mut session = self
                .writing_session
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            session.foreground = false;
            let mono_ms = session.now_mono_ms();
            session.clock.on_pause(
                mono_ms,
                reason,
                "",
                writer_core::writing_stats::Platform::Desktop,
                "",
            )
        };
        self.enqueue_writing_activity_segments(segments);
    }

    /// Issue #981：回到前台只解除暂停标记，不补算离开期间；等下一次输入/显式继续。
    pub(crate) fn resume_writing_session(&self) {
        let mut session = self
            .writing_session
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        session.foreground = true;
        session.clock.on_resume();
    }

    /// Issue #981：离开正文或退出应用，结束会话并落下最后一段切片。
    pub(crate) fn close_writing_session(&self, _reason: &str) {
        let segments = {
            let mut session = self
                .writing_session
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            session.foreground = false;
            let mono_ms = session.now_mono_ms();
            session.clock.on_close(
                mono_ms,
                "",
                writer_core::writing_stats::Platform::Desktop,
                "",
            )
        };
        self.enqueue_writing_activity_segments(segments);
    }

    /// Issue #981：正常退出时先结算当前切片并等 stats writer 落盘，确认成功后才
    /// 正式结束会话。barrier 失败时保持 Writing/Paused 状态与 foreground，用户继续
    /// 留在正文里仍会从刚才的结算点继续计时，不会因一次退出失败丢后续写作时长。
    pub(crate) fn close_writing_session_and_wait(&self, reason: &str) -> Result<(), String> {
        let mono_ms = {
            let session = self
                .writing_session
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            session.now_mono_ms()
        };
        let segments = {
            let mut session = self
                .writing_session
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            session.clock.flush(
                mono_ms,
                reason,
                "",
                writer_core::writing_stats::Platform::Desktop,
                "",
            )
        };
        self.try_enqueue_writing_activity_segments(segments)?;
        self.stats_barrier_result()?;

        // 前面已经用同一个单调时刻结算过当前片段，这里只做正式复位，不会再产生
        // 一段未确认的尾时长；若 Core 仍返回尾段，必须再 barrier 确认后才能退出。
        let tail = {
            let mut session = self
                .writing_session
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            session.foreground = false;
            session.clock.on_close(
                mono_ms,
                "",
                writer_core::writing_stats::Platform::Desktop,
                "",
            )
        };
        if !tail.is_empty() {
            self.try_enqueue_writing_activity_segments(tail)?;
            self.stats_barrier_result()?;
        }
        Ok(())
    }

    /// 退出流程专用：等 stats writer 把前台时间切片队列写到写不动为止。
    ///
    /// 统计查询不再调用 barrier——summary/by_project/by_chapter/by_device/
    /// speed_curve 等旧同步读入口已删除，实际界面读取（Explorer、写作状态、
    /// 手写证明回放）直接读 Core 已落盘统计，不会被时间切片积压阻断
    /// （Issue #1075）。
    ///
    /// 返回 `Ok(())` 表示没有未写盘或已丢失的切片；
    /// 返回 `Err` 表示 worker 已退出、仍有切片未写盘，或已有切片确认丢失。
    /// 退出流程必须把它当成真实写入结果，不能拿旧磁盘数据冒充最新结果。
    fn stats_barrier_result(&self) -> Result<(), String> {
        if let Some(ref writer) = self.stats_writer {
            writer.barrier()
        } else {
            Ok(())
        }
    }

    /// 手写证明回放：请求与结果均为 Core JSON，QML 只渲染返回的正文与选区。
    ///
    /// Issue #1075：这是实际被界面使用的历史读入口，直接读 Core 已落盘证明，
    /// 不再因为前台时间切片还在排队而返回空结果。
    pub(crate) fn replay_chapter_proof_object(&self, request_json: QString) -> QJsonObject {
        let Some(core) = self.core_api() else {
            return QJsonObject::default();
        };
        match core.replay_chapter_proof_json(&request_json.to_string()) {
            Ok(value) => qjson_object_from_json(&value),
            Err(error) => {
                self.debug_error("stats", "replay_chapter_proof_failed", &error.to_string());
                qjson_object_from_json(&format!(
                    "{{\"valid\":false,\"errors\":[\"{}\"]}}",
                    error.to_string().replace('\\', "\\\\").replace('"', "\\\"")
                ))
            }
        }
    }

    /// 导出手写证明包。导出包含历史正文，调用方必须先向用户确认。
    ///
    /// Issue #1075：与回放同一口径，直接读已经 durable 的证明链，不受时间切片
    /// 待写状态影响。
    pub(crate) fn export_chapter_proof_object(
        &self,
        chapter_id: QString,
        device_id: QString,
    ) -> QJsonObject {
        let Some(core) = self.core_api() else {
            return QJsonObject::default();
        };
        match core.export_chapter_proof_json(&chapter_id.to_string(), &device_id.to_string()) {
            Ok(value) => qjson_object_from_json(&value),
            Err(error) => {
                self.debug_error("stats", "export_chapter_proof_failed", &error.to_string());
                qjson_object_from_json(&format!(
                    "{{\"error\":\"{}\"}}",
                    error.to_string().replace('\\', "\\\\").replace('"', "\\\"")
                ))
            }
        }
    }

    /// 星图手写证明回放：按 starmapId + deviceId + position 取 Core 历史图状态。
    ///
    /// Issue #1072：返回 JSON 文本（QML 侧一次 JSON.parse），不再解析成 Qt JSON 对象。
    pub(crate) fn replay_starmap_proof_object_json(&self, request_json: QString) -> QString {
        let Some(core) = self.core_api() else {
            return "{}".into();
        };
        match core.replay_starmap_proof_json(&request_json.to_string()) {
            Ok(value) => value.into(),
            Err(error) => {
                self.debug_error("stats", "replay_starmap_proof_failed", &error.to_string());
                format!(
                    "{{\"valid\":false,\"errors\":[\"{}\"]}}",
                    error.to_string().replace('\\', "\\\\").replace('"', "\\\"")
                )
                .into()
            }
        }
    }

    /// 导出星图证明包；包含历史图结构，UI 必须先提示用户。
    pub(crate) fn export_starmap_proof_object_json(
        &self,
        starmap_id: QString,
        device_id: QString,
    ) -> QString {
        let Some(core) = self.core_api() else {
            return "{}".into();
        };
        match core.export_starmap_proof_json(&starmap_id.to_string(), &device_id.to_string()) {
            Ok(value) => value.into(),
            Err(error) => {
                self.debug_error("stats", "export_starmap_proof_failed", &error.to_string());
                format!(
                    "{{\"error\":\"{}\"}}",
                    error.to_string().replace('\\', "\\\\").replace('"', "\\\"")
                )
                .into()
            }
        }
    }

    pub(crate) fn flush_recent_edits(&self) {
        if let Some(core) = self.core_api() {
            let _ = core.flush_recent_edits();
        }
    }

    /// Issue #935：异步请求统计面板快照。
    ///
    /// 查询排进与时间切片写入相同的串行队列，但只读 Core 已落盘统计，不等待
    /// 待写切片，也不触发补写（Issue #1075）。一次性生成快照后通过 completion
    /// 交回；本方法立即返回，UI 线程不再 `barrier().recv()` 阻塞等写盘。
    /// completion 在 worker thread 上执行，调用方（editor_backend）负责用
    /// `queued_callback` 把结果投递回 GUI 线程。
    pub(crate) fn request_writing_stats_dashboard(
        &self,
        request_id: u32,
        completion: crate::backend::stats_writer::StatsQueryCallback,
    ) -> Result<(), String> {
        let Some(writer) = self.stats_writer.as_ref() else {
            return Err("stats writer is not available".to_string());
        };
        writer.query_dashboard(request_id, completion)
    }

    /// Issue #935：异步请求「实时速度 + 今日汇总」。
    ///
    /// 与 [`Self::request_writing_stats_dashboard`] 同一队列口径；worker 返回
    /// `{"currentSpeed": {...}, "today": {...}}` 的组合快照。
    pub(crate) fn request_writing_status(
        &self,
        request_id: u32,
        window_seconds: u32,
        completion: crate::backend::stats_writer::StatsQueryCallback,
    ) -> Result<(), String> {
        let Some(writer) = self.stats_writer.as_ref() else {
            return Err("stats writer is not available".to_string());
        };
        writer.query_writing_status(request_id, window_seconds, completion)
    }

    /// Issue #946：异步请求统计页 Explorer 快照。
    ///
    /// 查询排进同一条串行队列，worker 消费到它时直接读 Core 已落盘统计，一次性
    /// 生成「生涯摘要 + 四个时段卡 + 选中时段详情」后通过 completion 交回。
    /// 本方法立即返回；completion 在 worker thread 上执行，调用方
    /// （editor_backend）负责用 `queued_callback` 把结果投递回 GUI 线程。
    ///
    /// `custom` 必须携带 `start_date` / `end_date`（`YYYY-MM-DD`，两端包含）；
    /// 其余预设两端为 `None`。统计口径（预设范围、纪录、趋势）全在 Core。
    pub(crate) fn request_writing_stats_explorer(
        &self,
        request_id: u32,
        preset: String,
        start_date: Option<String>,
        end_date: Option<String>,
        completion: crate::backend::stats_writer::StatsQueryCallback,
    ) -> Result<(), String> {
        let Some(writer) = self.stats_writer.as_ref() else {
            return Err("stats writer is not available".to_string());
        };
        writer.query_stats_explorer(request_id, preset, start_date, end_date, completion)
    }

    /// Issue #960：异步请求指定公历年的每日码字日历快照。
    ///
    /// 与 [`Self::request_writing_stats_explorer`] 同一串行队列；Core 返回
    /// 该年 365/366 个真实业务日的 `humanTypedChars` / `intensity` / `status`，
    /// Qt 只用 Canvas 绘制，不在端侧重算每日字数。
    pub(crate) fn request_writing_stats_calendar(
        &self,
        request_id: u32,
        year: i32,
        completion: crate::backend::stats_writer::StatsQueryCallback,
    ) -> Result<(), String> {
        let Some(writer) = self.stats_writer.as_ref() else {
            return Err("stats writer is not available".to_string());
        };
        writer.query_stats_calendar(request_id, year, completion)
    }
}
