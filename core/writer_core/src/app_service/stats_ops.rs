use crate::api::{
    ChapterStatsSummaryDto, ContributionStatsDto, CurrentWritingSpeedDto, DeviceInfoDto,
    DeviceStatsSummaryDto, EditorChangeStatsInputDto, ProjectStatsSummaryDto,
    ProjectWritingLifetimeStatsDto, SpeedCurveSummaryDto, WriterError,
    WritingActivitySegmentInputDto, WritingStatsExplorerDto, WritingStatsHeatmapDto,
    WritingStatsSummaryDto,
};

impl super::WriterAppService {
    /// 「今天」的写作汇总。日历日由 Core 本地时区口径决定，平台端不传日期。
    pub fn get_today_writing_stats_summary(&self) -> Result<WritingStatsSummaryDto, WriterError> {
        self.api.get_today_writing_stats_summary()
    }

    #[allow(dead_code)] // 保留入口: 平台端按特性裁剪后仍保留的统计入口。
    pub(crate) fn get_today_project_writing_stats_summary(
        &self,
        project_id: &str,
    ) -> Result<serde_json::Value, WriterError> {
        self.api.get_today_project_writing_stats_summary(project_id)
    }

    pub fn get_writing_stats_summary(
        &self,
        start_date: String,
        end_date: String,
    ) -> Result<WritingStatsSummaryDto, WriterError> {
        self.api.get_writing_stats_summary(&start_date, &end_date)
    }

    pub fn get_writing_stats_by_project(
        &self,
        start_date: String,
        end_date: String,
    ) -> Result<ProjectStatsSummaryDto, WriterError> {
        self.api
            .get_writing_stats_by_project(&start_date, &end_date)
    }

    pub fn get_writing_stats_by_chapter(
        &self,
        start_date: String,
        end_date: String,
    ) -> Result<ChapterStatsSummaryDto, WriterError> {
        self.api
            .get_writing_stats_by_chapter(&start_date, &end_date)
    }

    pub fn get_writing_stats_by_device(
        &self,
        start_date: String,
        end_date: String,
    ) -> Result<DeviceStatsSummaryDto, WriterError> {
        self.api.get_writing_stats_by_device(&start_date, &end_date)
    }

    /// 贡献来源统计。返回 Core 序列化好的 JSON，平台端不重算。
    #[allow(clippy::too_many_arguments)]
    pub fn get_contribution_stats_json(
        &self,
        start_date: String,
        end_date: String,
        project_id: Option<String>,
        actor: Option<String>,
        object_type: Option<String>,
        device_id: Option<String>,
    ) -> Result<String, WriterError> {
        let stats = self.api.get_contribution_stats(
            &start_date,
            &end_date,
            project_id.as_deref(),
            actor.as_deref(),
            object_type.as_deref(),
            device_id.as_deref(),
        )?;
        serde_json::to_string(&stats).map_err(|error| WriterError::Json(error.to_string()))
    }

    pub fn get_writing_speed_curve(
        &self,
        start_date: String,
        end_date: String,
        bucket_minutes: u32,
    ) -> Result<SpeedCurveSummaryDto, WriterError> {
        self.api
            .get_writing_speed_curve(&start_date, &end_date, bucket_minutes)
    }

    #[allow(dead_code)] // 保留入口: 平台端按特性裁剪后仍保留的统计入口。
    pub(crate) fn sample_writing_session_pace(
        &self,
        launched_at_ms: i64,
    ) -> Result<crate::api::types::WritingSessionPaceDto, WriterError> {
        self.api
            .sample_and_checkpoint_writing_session_pace(launched_at_ms)
    }

    /// 实时写作速度（最近 `window_seconds` 秒）。
    pub fn get_current_writing_speed(
        &self,
        window_seconds: u32,
    ) -> Result<CurrentWritingSpeedDto, WriterError> {
        self.api.get_current_writing_speed(window_seconds)
    }

    /// 按编辑事务上报写作统计。平台端只透传编辑事实（cause + contentDelta），
    /// source 分类由 Core 从 cause 推导。
    ///
    /// `event_id` / `occurred_at_ms` 由平台端为编辑事务固定并原样重发；
    /// Core 幂等去重，重发不重复计字、也不把旧事件改记到今天。
    pub fn record_editor_change_stats(
        &self,
        input: EditorChangeStatsInputDto,
    ) -> Result<(), WriterError> {
        self.api.record_editor_change_stats(input)
    }

    /// 构造一次编辑事务的原始证明事实并返回 JSON，供平台持久化为可恢复草稿
    /// （Issue #1062 1.2）。不写全局 pending map，返回空串表示没有可回放证明。
    pub fn record_editor_proof_fact(
        &self,
        input: EditorChangeStatsInputDto,
    ) -> Result<String, WriterError> {
        self.api.record_editor_proof_fact(input)
    }

    /// 与 [`Self::record_editor_proof_fact`] 相同，但入参是 DTO 的 JSON。
    /// 跨端桥需要显式 DTO 时用类型化入口；JSON 变体只给已有 JSON 管线的平台。
    pub fn record_editor_proof_fact_json(&self, input_json: String) -> Result<String, WriterError> {
        let input: EditorChangeStatsInputDto =
            serde_json::from_str(&input_json).map_err(WriterError::from)?;
        self.api.record_editor_proof_fact(input)
    }

    /// 把平台冻结的编辑事实批次投影成 Core 定义的证明批次（Issue #1069）。
    ///
    /// 入参是 `[EditorChangeStatsInputDto]` 的 JSON，返回值是
    /// `[ChapterProofProjection]` 的 JSON（直接作为正文保存请求的
    /// `proofBatchJson`）。设备身份与投影都由 Core 生成，平台不手拼。
    pub fn build_editor_proof_batch_json(
        &self,
        events_json: String,
    ) -> Result<String, WriterError> {
        let inputs: Vec<EditorChangeStatsInputDto> =
            serde_json::from_str(&events_json).map_err(WriterError::from)?;
        let projections = self
            .api
            .core_write()
            .build_editor_proof_batch(&inputs)
            .map_err(WriterError::from)?;
        serde_json::to_string(&projections).map_err(|error| WriterError::Json(error.to_string()))
    }

    /// 从未提交草稿的原始证明批次 replay 出最终正文（Issue #1062 1.1）。
    pub fn replay_editor_proof_batch(
        &self,
        chapter_id: String,
        baseline: String,
        proof_batch_json: String,
    ) -> Result<String, WriterError> {
        self.api
            .replay_editor_proof_batch(&chapter_id, &baseline, &proof_batch_json)
    }

    /// Sync the platform's local display name independently of proof data.
    pub fn register_proof_device_system_name(&self, name: &str) -> Result<(), WriterError> {
        self.api.register_proof_device_system_name(name)
    }

    pub fn replay_chapter_proof_json(&self, request_json: String) -> Result<String, WriterError> {
        self.api.replay_chapter_proof_json(&request_json)
    }

    pub fn export_chapter_proof_json(
        &self,
        chapter_id: String,
        device_id: String,
    ) -> Result<String, WriterError> {
        self.api.export_chapter_proof_json(&chapter_id, &device_id)
    }

    pub fn list_proof_checkpoints_json(
        &self,
        device_id: String,
        chapter_id: String,
    ) -> Result<String, WriterError> {
        self.api
            .list_proof_checkpoints_json(&device_id, &chapter_id)
    }

    pub fn get_starmap_stats_json(
        &self,
        start_date: String,
        end_date: String,
        project_id: Option<String>,
    ) -> Result<String, WriterError> {
        self.api
            .get_starmap_stats_json(&start_date, &end_date, project_id.as_deref())
    }

    pub fn replay_starmap_proof_json(&self, request_json: String) -> Result<String, WriterError> {
        self.api.replay_starmap_proof_json(&request_json)
    }

    pub fn export_starmap_proof_json(
        &self,
        starmap_id: String,
        device_id: String,
    ) -> Result<String, WriterError> {
        self.api.export_starmap_proof_json(&starmap_id, &device_id)
    }

    pub fn list_starmap_proof_checkpoints_json(
        &self,
        device_id: String,
        starmap_id: String,
    ) -> Result<String, WriterError> {
        self.api
            .list_starmap_proof_checkpoints_json(&device_id, &starmap_id)
    }

    /// 上报一段平台已测量的前台写作计时切片。
    pub fn record_writing_activity_segment(
        &self,
        input: WritingActivitySegmentInputDto,
    ) -> Result<(), WriterError> {
        self.api.record_writing_activity_segment(input)
    }

    pub fn calculate_word_count(&self, text: String) -> u32 {
        self.api.calculate_word_count(&text)
    }

    pub fn ensure_device_info(
        &self,
        platform: String,
        device_class: String,
    ) -> Result<bool, WriterError> {
        let preferred_id = self.device_id().map(|s| s.to_string());
        self.api
            .core_write()
            .ensure_device_info(&platform, &device_class, preferred_id.as_deref())
            .map(|_| true)
            .map_err(WriterError::from)
    }

    pub fn load_device_info(&self) -> Result<DeviceInfoDto, WriterError> {
        self.api.load_device_info()
    }

    /// 单作品写作档案（#934）：开写日期、累计人工码字、单日最高纪录。
    ///
    /// `history_scope` 说明历史只覆盖本地可读事件（`events.local` 不同步）。
    pub fn get_project_writing_lifetime_stats(
        &self,
        project_id: String,
    ) -> Result<ProjectWritingLifetimeStatsDto, WriterError> {
        self.api.get_project_writing_lifetime_stats(&project_id)
    }

    /// 统计页 Explorer 一次性快照（#944）：生涯摘要 + 四张时段卡 + 选中时段详情。
    ///
    /// 日期口径、纪录与趋势全在 Core；C ABI 的 `preset` / 日期参数非法
    /// 由 FFI 边界按同一份校验规则返回 `INVALID_ARGUMENT`。
    pub fn get_writing_stats_explorer(
        &self,
        preset: String,
        custom_start: Option<String>,
        custom_end: Option<String>,
    ) -> Result<WritingStatsExplorerDto, WriterError> {
        self.api
            .get_writing_stats_explorer(&preset, custom_start.as_deref(), custom_end.as_deref())
    }

    #[allow(dead_code)] // 保留入口: 平台端按特性裁剪后仍保留的统计入口。
    pub(crate) fn get_elapsed_writing_stats_explorer(
        &self,
        preset: &str,
        custom_start: Option<&str>,
        custom_end: Option<&str>,
    ) -> Result<WritingStatsExplorerDto, WriterError> {
        self.api
            .writing_stats_explorer(preset, custom_start, custom_end, true)
    }

    /// 每日码字日历（#956）：指定公历年的逐日人工输入真值。
    ///
    /// 与 Explorer 同源（本机 + 已同步设备事件分区去重后的全部已到达事件）；
    /// 非法年份由 Core 返回结构化错误，C ABI 边界映射为 `INVALID_ARGUMENT`。
    pub fn get_writing_stats_heatmap(
        &self,
        year: i32,
    ) -> Result<WritingStatsHeatmapDto, WriterError> {
        self.api.get_writing_stats_heatmap(year)
    }

    /// 贡献来源统计：历史操作量与当前保留内容来源。
    #[allow(clippy::too_many_arguments)]
    pub fn get_contribution_stats(
        &self,
        start_date: String,
        end_date: String,
        project_id: Option<String>,
        actor: Option<String>,
        object_type: Option<String>,
        device_id: Option<String>,
    ) -> Result<ContributionStatsDto, WriterError> {
        self.api.get_contribution_stats(
            &start_date,
            &end_date,
            project_id.as_deref(),
            actor.as_deref(),
            object_type.as_deref(),
            device_id.as_deref(),
        )
    }
}
