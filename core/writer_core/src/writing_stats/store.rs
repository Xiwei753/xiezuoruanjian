//! # 写作统计数据存储模块
//!
//! 本模块只负责事件存储和按日期范围读取事件。所有统计计算（聚合、速度曲线等）
//! 已移至 [`crate::writing_stats::projection`] 模块。
//!
//! ## 存储结构
//!
//! ```text
//! stats/
//!   events/
//!     <origin_device_id>/
//!       2024-01-01.events.jsonl     # 原始输入事件（一天一个文件）
//!       2024-01-01.sessions.jsonl   # 已测量的前台写作计时切片（一天一个文件）
//! ```
//!
//! 两类文件同属该设备的同步分区，但事实含义不同：`.events.jsonl` 只回答
//! 「输入了多少字」，`.sessions.jsonl` 只回答「真实计时了多久」。读取时各自
//! 按 `event_id` 去重，绝不把事件时间差反推成会话时长。
//!
//! - 事件按 UTC 日期分文件存储；业务日历日（每日统计分桶、「今天」查询）走
//!   [`crate::writing_stats::calendar`] 模块，事件中的 `local_date` 保持事件
//!   发生地当时的值。
//! - 每台设备只向自己的 `origin_device_id` 分区追加事件；其他设备同步下载来的
//!   分区只读。读取时扫描全部分区，按 `event_id` 去重后组成同一份聚合输入。
//! - 旧版单分区事件库由 [`crate::writing_stats::migration`] 一次性迁入本结构。

use crate::editor::kernel::ContentDigest;
use crate::editor::{EditorChange, EditorSelection, Utf8ByteOffset};
use crate::error::Result;
use crate::writing_stats::calendar;
use crate::writing_stats::checkpoint::{self, ProofCheckpoint};
use crate::writing_stats::jsonl;
use crate::writing_stats::proof::{
    self, apply_changes, chain_content_hash, compute_event_hash, content_hash_of_text,
    text_digest_matches, text_sha256,
};
use crate::writing_stats::{WritingActivitySegment, WritingInputEvent};
use chrono::NaiveDate;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};

/// 统计事件根目录（相对 app_data_root）。
const EVENTS_ROOT: &str = "stats/events";
/// 每 800 个内容事件写一个完整正文 checkpoint；事件仍是长期事实。
const PERIODIC_CHECKPOINT_INTERVAL: u64 = 800;

/// 跨分区重复 `event_id` 的结构化诊断记录。
///
/// 只记录事实用于诊断，不覆盖任何原始行；聚合保留先出现的事件（本机分区优先）。
#[derive(Debug, Serialize)]
struct EventIdConflict {
    event_id: String,
    kept_origin_device_id: String,
    dropped_origin_device_id: String,
    dropped_file: String,
    detected_at_ms: i64,
}

/// 单个来源设备分区里的一个事件文件。
#[derive(Debug, Clone)]
struct EventFile {
    origin: String,
    date: String,
    path: PathBuf,
    /// 已封口的 zstd 归档段（`proof/archive/<date>.events.jsonl.zst`）。
    compressed: bool,
}

// Desktop edit, replay and sync workers own different Core instances. Retain
// only a weak handle here so closing the workspace releases its generation.
fn proof_generation_for_root(root: &Path) -> Arc<AtomicU64> {
    static GENERATIONS: OnceLock<Mutex<HashMap<PathBuf, Weak<AtomicU64>>>> = OnceLock::new();
    let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let mut generations = GENERATIONS
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(generation) = generations.get(&root).and_then(Weak::upgrade) {
        return generation;
    }
    generations.retain(|_, generation| generation.strong_count() != 0);
    let generation = Arc::new(AtomicU64::new(0));
    generations.insert(root, Arc::downgrade(&generation));
    generation
}

pub(crate) fn invalidate_proof_generation(root: &Path) {
    proof_generation_for_root(root).fetch_add(1, Ordering::SeqCst);
}

/// 写作统计事件存储。
pub struct StatsStore {
    app_data_root: PathBuf,
    /// 本机来源分区标识（懒解析后缓存）。
    origin_device_id: Mutex<Option<String>>,
    /// 按「分区/UTC 日期」缓存已持久化的 event_id，避免每次全量重扫。
    /// 缓存键（origin/date 或 sessions:origin/date）→ 已落盘 event_id → 原始行
    /// 指纹。指纹用于拒绝“同一 ID、不同 payload”的伪成功。
    written_ids: Mutex<HashMap<String, HashMap<String, u64>>>,
    /// 证明序号与每章节链头。首次写入时扫描已有事件重建。
    proof_state: Mutex<ProofStoreState>,
    /// 证明事件变化代数；回放缓存据此失效。
    proof_generation: Arc<AtomicU64>,
}

#[derive(Debug, Clone)]
struct ProofChainHead {
    seq: u64,
    event_hash: String,
    content_hash: String,
    text_sha256: String,
}

/// 章节最近一次已封存连续性缺口的基线。
///
/// 缺口记录内嵌完整正文，逐字事件热路径不能反复读取和反序列化。这里只缓存
/// 判断新链起点所需的最小事实；`None` 表示该章节已经检查过且没有缺口。
#[derive(Debug, Clone)]
struct ProofGapBaseline {
    baseline_seq: u64,
    baseline_text: String,
}

#[derive(Debug, Default, Clone)]
struct ProofStoreState {
    initialized: bool,
    /// 本实例 proof_state 最近一次初始化时观察到的共享代数；其他 Core
    /// 实例写入统计/证明事件后代数递增，写入前必须重建链头与序号。
    generation: u64,
    next_seq: u64,
    chains: HashMap<String, ProofChainHead>,
    /// 每章节链当前正文摘要（首次需要时从检查点/事件重建）。
    digests: HashMap<String, ContentDigest>,
    /// 每 `{origin}/{chapter_id}` 的最近缺口基线，按需从磁盘加载一次。
    gap_baselines: HashMap<String, Option<ProofGapBaseline>>,
}

impl StatsStore {
    pub fn new(app_data_root: &Path) -> Self {
        Self {
            app_data_root: app_data_root.to_path_buf(),
            origin_device_id: Mutex::new(None),
            written_ids: Mutex::new(HashMap::new()),
            proof_state: Mutex::new(ProofStoreState::default()),
            proof_generation: proof_generation_for_root(app_data_root),
        }
    }

    fn events_root(&self) -> PathBuf {
        self.app_data_root.join(EVENTS_ROOT)
    }

    /// 本机数据根路径（供同 crate 的统计覆盖范围查询读取同步状态）。
    pub(crate) fn app_data_root(&self) -> &Path {
        &self.app_data_root
    }

    fn event_file_path(&self, origin: &str, date: &str) -> PathBuf {
        self.events_root()
            .join(origin)
            .join(format!("{date}.events.jsonl"))
    }

    fn session_file_path(&self, origin: &str, date: &str) -> PathBuf {
        self.events_root()
            .join(origin)
            .join(format!("{date}.sessions.jsonl"))
    }

    /// 仅读取本机设备标识，不创建任何设备信息。
    pub fn load_origin_device_id(&self) -> Option<String> {
        match crate::settings::load_device_info(&self.app_data_root) {
            Ok(info) if validate_device_segment(&info.device_id) => Some(info.device_id),
            Ok(_) => None,
            Err(e) => {
                eprintln!("[writing_stats] load device info failed: {e}");
                None
            }
        }
    }

    /// 解析本机来源分区标识；设备信息缺失时按需生成本机设备身份。
    pub fn resolve_origin_device_id(&self) -> Result<String> {
        if let Some(id) = self.cached_origin_device_id() {
            return Ok(id);
        }
        if let Some(id) = self.load_origin_device_id() {
            self.cache_origin_device_id(&id);
            return Ok(id);
        }
        let info = crate::settings::ensure_device_info(&self.app_data_root, "", "", None)?;
        if !validate_device_segment(&info.device_id) {
            return Err(crate::Error::Other(format!(
                "invalid device id for stats event partition: {:?}",
                info.device_id
            )));
        }
        self.cache_origin_device_id(&info.device_id);
        Ok(info.device_id)
    }

    fn cached_origin_device_id(&self) -> Option<String> {
        self.origin_device_id
            .lock()
            .ok()
            .and_then(|guard| guard.clone())
    }

    fn cache_origin_device_id(&self, id: &str) {
        if let Ok(mut guard) = self.origin_device_id.lock() {
            *guard = Some(id.to_string());
        }
    }

    /// 已存在统计文件（输入事件或计时切片）的来源设备分区，按名称排序。
    pub fn list_event_origins(&self) -> Result<Vec<String>> {
        let mut origins: Vec<String> = self
            .list_event_files()?
            .into_iter()
            .map(|file| file.origin)
            .chain(
                self.list_session_files()?
                    .into_iter()
                    .map(|file| file.origin),
            )
            .collect();
        origins.sort();
        origins.dedup();
        Ok(origins)
    }

    /// 追加一批事件，只写入本机来源分区。按 `event_id` 幂等：已存在的事件跳过，
    /// 返回真正新写入的事件数。
    pub fn record_events(&self, events: Vec<WritingInputEvent>) -> Result<usize> {
        self.record_events_with_sync(events, true)
    }

    /// 追加事件；`sync` 为 false 时只写页缓存，由调用方在整批末尾统一
    /// `sync_all`，避免一条按键事件一次 fsync。
    fn record_events_with_sync(&self, events: Vec<WritingInputEvent>, sync: bool) -> Result<usize> {
        if events.is_empty() {
            return Ok(0);
        }
        let origin = self.resolve_origin_device_id()?;
        let has_proof = events.iter().any(|event| event.proof.is_some());

        let mut by_date: BTreeMap<String, Vec<WritingInputEvent>> = BTreeMap::new();
        for event in events {
            let date = self.timestamp_to_date(event.timestamp_ms)?;
            by_date.entry(date).or_default().push(event);
        }

        let partition_dir = self.events_root().join(&origin);
        fs::create_dir_all(&partition_dir)?;

        let mut written = 0usize;
        for (date, events) in by_date {
            match self.append_confirmed_events(&origin, &date, events, sync) {
                Ok(count) => written += count,
                Err(error) => {
                    // 写入失败后丢弃该日期的 ID 缓存：重试时以磁盘真值重新判重，
                    // 不能把「调用过写入」当成「持久化完成」而漏字。
                    self.invalidate_written_ids(&format!("{origin}/{date}"));
                    return Err(error);
                }
            }
        }
        // 同步导入的 proof 事件同样会让回放索引过期；按写入批次递增版本，
        // 避免 StatsApi 继续命中旧的内存回放会话。
        if written > 0 && has_proof {
            self.proof_generation.fetch_add(1, Ordering::SeqCst);
        }
        // UTC 日封口：切日后的第一次写入顺手把已关闭日期封成不可变 zstd 段。
        // 归档失败不否定已经落盘的统计事件，下次写入继续尝试。
        if let Err(error) = self.archive_closed_days(&origin) {
            log::warn!("proof archive maintenance failed: {error}");
        }
        Ok(written)
    }

    /// 追加一批新事件，并在**写入确认后**才登记 `event_id`。
    ///
    /// 筛选只读、不改缓存；整批序列化后一次写盘，成功后统一登记 ID。
    /// 失败时调用方丢弃该日期缓存，让重试从磁盘真值重新判重，
    /// `event_id` 不变且重试不会重复计数。
    fn append_confirmed_events(
        &self,
        origin: &str,
        date: &str,
        events: Vec<WritingInputEvent>,
        sync: bool,
    ) -> Result<usize> {
        if events.is_empty() {
            return Ok(0);
        }
        let path = self.event_file_path(origin, date);
        // 本批事件本身就是确定事实：尾部若是其中某条序列化行的前缀，可证明
        // 是上次中断的追加，截断后重写；其它残片保持原文件并报错。
        let all_lines: Vec<String> = events
            .iter()
            .map(serde_json::to_string)
            .collect::<std::result::Result<_, _>>()?;
        jsonl::repair_tail_fragment::<WritingInputEvent>(&path, &all_lines)?;
        let fresh = self.select_fresh_events(origin, date, events, &all_lines)?;
        if fresh.is_empty() {
            if sync {
                // 去重命中只说明读得到；必须对文件完成持久化确认后才能让
                // 调用方删除 pending/journal 责任。已封口归档段本身 durable。
                self.confirm_event_partition_durable(origin, date)?;
            }
            return Ok(0);
        }
        let lines: Vec<String> = fresh.iter().map(|(line, _)| line.clone()).collect();
        let ids: Vec<String> = fresh
            .iter()
            .map(|(_, event)| event.event_id.clone())
            .collect();
        if sync {
            jsonl::append_jsonl_lines(&path, &lines)?;
        } else {
            jsonl::append_jsonl_lines_deferred(&path, &lines)?;
        }

        let identities: Vec<u64> = fresh
            .iter()
            .map(|(_, event)| event.business_identity_fingerprint())
            .collect::<Result<_>>()?;
        let mut cache = self.lock_written_ids();
        let known = cache.entry(format!("{origin}/{date}")).or_default();
        for (id, identity) in ids.iter().zip(identities) {
            known.insert(id.clone(), identity);
        }
        Ok(ids.len())
    }

    /// 只读筛选本机分区里尚未写入过的 `event_id`（含本批次内部重复）。
    fn select_fresh_events(
        &self,
        origin: &str,
        date: &str,
        events: Vec<WritingInputEvent>,
        lines: &[String],
    ) -> Result<Vec<(String, WritingInputEvent)>> {
        let mut cache = self.lock_written_ids();
        let cache_key = format!("{origin}/{date}");
        if !cache.contains_key(&cache_key) {
            let ids = self.scan_persisted_ids(origin, date)?;
            cache.insert(cache_key.clone(), ids);
        }
        let Some(ids) = cache.get(&cache_key) else {
            return Ok(Vec::new());
        };

        let mut batch_ids: HashMap<String, u64> = HashMap::new();
        let mut fresh = Vec::new();
        for (index, event) in events.into_iter().enumerate() {
            // 新写入必须带稳定非空 ID；旧格式空 ID 只供读取。
            if event.event_id.is_empty() {
                return Err(crate::Error::Other(
                    "refuse to append a new stats event without a stable event_id".to_string(),
                ));
            }
            if let Some(stored) = ids.get(&event.event_id) {
                if *stored != event.business_identity_fingerprint()? {
                    return Err(crate::Error::Other(format!(
                        "stats event {} is already persisted with different business facts",
                        event.event_id
                    )));
                }
                continue;
            }
            let identity = event.business_identity_fingerprint()?;
            if let Some(stored) = batch_ids.get(&event.event_id) {
                if *stored != identity {
                    return Err(crate::Error::Other(format!(
                        "stats batch contains event {} twice with different business facts",
                        event.event_id
                    )));
                }
                continue;
            }
            batch_ids.insert(event.event_id.clone(), identity);
            let line = lines.get(index).cloned().ok_or_else(|| {
                crate::Error::Other(format!(
                    "stats event {} is missing its serialized line",
                    event.event_id
                ))
            })?;
            fresh.push((line, event));
        }
        Ok(fresh)
    }

    fn publish_proof_state(&self, state: &mut ProofStoreState, working: ProofStoreState) {
        state.next_seq = working.next_seq;
        for (key, head) in working.chains {
            state.chains.insert(key, head);
        }
        for (key, digest) in working.digests {
            state.digests.insert(key, digest);
        }
        for (key, gap) in working.gap_baselines {
            state.gap_baselines.insert(key, gap);
        }
    }

    /// 流式取回本批真正需要的旧事件（原始段 + 归档段），不保留整日 Vec。
    fn load_events_by_ids(
        &self,
        origin: &str,
        date: &str,
        ids: &HashSet<String>,
    ) -> Result<Vec<WritingInputEvent>> {
        let mut events: Vec<WritingInputEvent> =
            jsonl::read_jsonl_matching_ids::<WritingInputEvent, _>(
                &self.event_file_path(origin, date),
                ids,
                |event| event.event_id.as_str(),
            )?
            .into_iter()
            .map(|record| record.value)
            .collect();
        let archive_path = self
            .app_data_root
            .join(checkpoint::archive_relative_path(origin, date));
        if archive_path.is_file() {
            let file = EventFile {
                origin: origin.to_string(),
                date: date.to_string(),
                path: archive_path,
                compressed: true,
            };
            for event in self.parse_events_file(&file)? {
                if ids.contains(&event.event_id)
                    && !events
                        .iter()
                        .any(|existing| existing.event_id == event.event_id)
                {
                    events.push(event);
                }
            }
        }
        Ok(events)
    }

    /// 丢弃某个缓存键的 ID 缓存，让下一次写入以磁盘真值重建。
    fn invalidate_written_ids(&self, cache_key: &str) {
        let mut cache = self.lock_written_ids();
        cache.remove(cache_key);
    }

    /// 事件 ID 缓存只是幂等去重的加速器，磁盘始终是事实源：
    /// 锁中毒时接管内部数据，不让缓存状态阻塞写入。值为该 ID 的业务事实
    /// 指纹（排除派生 seq/hash），用来识别“同一 ID、不同事实”不能被当作已写入。
    fn lock_written_ids(&self) -> std::sync::MutexGuard<'_, HashMap<String, HashMap<String, u64>>> {
        self.written_ids
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// 追加单个事件。
    pub fn record_event(&self, event: WritingInputEvent) -> Result<()> {
        self.record_events(vec![event]).map(|_| ())
    }

    /// 写入一条带证明的编辑事务。序号、前后链摘要和事件哈希由 Core 在这里补齐。
    ///
    /// - 同一 `event_id` 重发只落一条，返回 `false`；
    /// - 没有实际正文变更、没有 proof 细节的事件不写证明；
    /// - 写盘失败时不推进内存链状态，重试不会造成序号/哈希跳跃；
    /// - 首次记录时若提供 `baseline_text`，先写 seq=0 的基线 checkpoint。
    pub(crate) fn record_proof_event(
        &self,
        event: WritingInputEvent,
        baseline_text: Option<&str>,
    ) -> Result<bool> {
        Ok(self.record_proof_events(vec![(event, baseline_text.map(ToString::to_string))])? > 0)
    }

    /// 批量写入同一章 journal 的本批证明事件。
    ///
    /// 计算与落盘分成两步：先在内存工作状态上按因果顺序计算全部序号、前后
    /// 摘要与事件哈希，再按真实日分区一次打开/写入/同步；全部 durable 后才
    /// 发布内存链头，最后统一跑一次归档维护。任一步失败都丢弃工作状态，重试
    /// 从磁盘事实重新计算。
    pub(crate) fn record_proof_events(
        &self,
        items: Vec<(WritingInputEvent, Option<String>)>,
    ) -> Result<usize> {
        let mut state = self.lock_proof_state();
        self.refresh_proof_state_if_stale(&mut state)?;
        let involved: HashSet<String> = items
            .iter()
            .filter(|(event, _)| {
                event
                    .proof
                    .as_ref()
                    .is_some_and(|proof| proof.has_content_change())
            })
            .map(|(event, _)| format!("{}/{}", event.device_id, event.chapter_id))
            .collect();
        let mut working = ProofStoreState {
            initialized: true,
            generation: state.generation,
            next_seq: state.next_seq,
            chains: HashMap::new(),
            digests: HashMap::new(),
            gap_baselines: HashMap::new(),
        };
        for key in &involved {
            if let Some(head) = state.chains.get(key) {
                working.chains.insert(key.clone(), head.clone());
            }
            if let Some(digest) = state.digests.get(key) {
                working.digests.insert(key.clone(), digest.clone());
            }
            if let Some(gap) = state.gap_baselines.get(key) {
                working.gap_baselines.insert(key.clone(), gap.clone());
            }
        }
        // 本批事件 ID 按分区预先列出：只有判重命中旧 ID 时才流式取这些事件，
        // 正常保存不读取整天文件，也不把当天全部正文片段装进 Vec。
        let mut wanted: BTreeMap<(String, String), HashSet<String>> = BTreeMap::new();
        for (event, _) in &items {
            if event
                .proof
                .as_ref()
                .is_none_or(|proof| !proof.has_content_change())
            {
                continue;
            }
            let date = self.timestamp_to_date(event.timestamp_ms)?;
            wanted
                .entry((event.device_id.clone(), date))
                .or_default()
                .insert(event.event_id.clone());
        }
        // 未完成尾部不是事件；不能因为它保存的旧 seq/hash 与本次重算不同
        // 就永久拒绝恢复。完整 JSON 尾行保留，只有解析失败的残片被截断。
        for (origin, date) in wanted.keys() {
            jsonl::truncate_incomplete_tail::<WritingInputEvent>(
                &self.event_file_path(origin, date),
            )?;
        }
        let mut prepared: Vec<WritingInputEvent> = Vec::new();
        let mut touched: BTreeSet<(String, String)> = BTreeSet::new();
        let mut batch_ids: HashMap<String, u64> = HashMap::new();
        let mut actuals: BTreeMap<(String, String), HashMap<String, WritingInputEvent>> =
            BTreeMap::new();
        for (event, baseline_text) in items {
            if event
                .proof
                .as_ref()
                .is_none_or(|proof| !proof.has_content_change())
            {
                continue;
            }
            let origin = event.device_id.clone();
            if origin.is_empty() {
                return Err(crate::Error::Other("proof 事件缺少来源设备 ID".to_string()));
            }
            let date = self.timestamp_to_date(event.timestamp_ms)?;
            let identity = event.business_identity_fingerprint()?;
            if let Some(seen) = batch_ids.get(&event.event_id) {
                if *seen == identity {
                    continue;
                }
                return Err(crate::Error::Other(format!(
                    "stats batch contains event {} twice with different business facts",
                    event.event_id
                )));
            }
            batch_ids.insert(event.event_id.clone(), identity);
            let key = (origin.clone(), date.clone());
            if self.event_is_persisted(&origin, &date, &event.event_id)? {
                if !actuals.contains_key(&key) {
                    let ids = wanted.get(&key).cloned().unwrap_or_default();
                    let mut found = HashMap::new();
                    for record in self.load_events_by_ids(&origin, &date, &ids)? {
                        found.insert(record.event_id.clone(), record);
                    }
                    actuals.insert(key.clone(), found);
                }
                let actual = actuals
                    .get(&key)
                    .and_then(|events| events.get(&event.event_id))
                    .cloned();
                let Some(actual) = actual else {
                    self.reset_proof_state_for(&mut state, &involved);
                    return Err(crate::Error::Other(format!(
                        "stats event {} is indexed as persisted but cannot be read back",
                        event.event_id
                    )));
                };
                if actual.business_identity_fingerprint()? != identity {
                    self.reset_proof_state_for(&mut state, &involved);
                    return Err(crate::Error::Other(format!(
                        "stats event {} is already persisted with different business facts",
                        event.event_id
                    )));
                }
                self.advance_proof_state_from_persisted(&mut working, &actual);
                touched.insert(key);
                continue;
            }
            if let Some(prepared_event) =
                self.prepare_proof_event(&mut working, event, baseline_text.as_deref())?
            {
                prepared.push(prepared_event);
                touched.insert(key);
            }
        }
        if prepared.is_empty() {
            // 全部已落盘：只确认本批真实分区，不重新序列化当天所有事件。
            for (origin, date) in &touched {
                self.confirm_event_partition_durable(origin, date)?;
            }
            self.publish_proof_state(&mut state, working);
            return Ok(0);
        }

        // 事件已在上面按 ID 判重；这里直接写确定序列化行，不再走
        // select_fresh_events 的二次扫描/二次 repair。
        let mut by_partition: BTreeMap<(String, String), Vec<WritingInputEvent>> = BTreeMap::new();
        for event in &prepared {
            let date = self.timestamp_to_date(event.timestamp_ms)?;
            by_partition
                .entry((event.device_id.clone(), date))
                .or_default()
                .push(event.clone());
        }
        let mut written = 0usize;
        for ((origin, date), events) in &by_partition {
            let lines: Vec<String> = events
                .iter()
                .map(serde_json::to_string)
                .collect::<std::result::Result<_, _>>()?;
            if let Err(error) =
                jsonl::append_jsonl_lines_deferred(&self.event_file_path(origin, date), &lines)
            {
                for key in &touched {
                    self.invalidate_written_ids(&format!("{}/{}", key.0, key.1));
                }
                self.reset_proof_state_for(&mut state, &involved);
                return Err(error);
            }
            written += lines.len();
            let mut cache = self.lock_written_ids();
            let known = cache.entry(format!("{origin}/{date}")).or_default();
            for event in events {
                known.insert(
                    event.event_id.clone(),
                    event.business_identity_fingerprint()?,
                );
            }
        }
        for (origin, date) in &touched {
            if let Err(error) = self.confirm_event_partition_durable(origin, date) {
                for key in &touched {
                    self.invalidate_written_ids(&format!("{}/{}", key.0, key.1));
                }
                self.reset_proof_state_for(&mut state, &involved);
                return Err(error);
            }
        }
        self.publish_proof_state(&mut state, working);
        if written > 0 {
            state.generation =
                self.proof_generation.fetch_add(1, Ordering::SeqCst) + 1;
        }
        drop(state);

        for event in &prepared {
            let Some(proof) = event.proof.as_ref() else {
                continue;
            };
            if proof.seq > 0 && proof.seq % PERIODIC_CHECKPOINT_INTERVAL == 0 {
                if let Err(error) = self.write_periodic_checkpoint(
                    &event.chapter_id,
                    &event.device_id,
                    proof.seq,
                    event.timestamp_ms,
                    &proof.after_content_hash,
                    &proof.event_hash,
                ) {
                    log::warn!("proof periodic checkpoint failed: {error}");
                }
            }
        }
        let mut origins: HashSet<String> = prepared
            .iter()
            .map(|event| event.device_id.clone())
            .collect();
        for origin in origins.drain() {
            if let Err(error) = self.archive_closed_days(&origin) {
                log::warn!("proof archive maintenance failed: {error}");
            }
        }
        Ok(written)
    }

    /// 在内存工作状态上计算一条事件的证明链字段（不写事件、不发布状态）。
    fn prepare_proof_event(
        &self,
        state: &mut ProofStoreState,
        mut event: WritingInputEvent,
        baseline_text: Option<&str>,
    ) -> Result<Option<WritingInputEvent>> {
        if event
            .proof
            .as_ref()
            .is_none_or(|proof| !proof.has_content_change())
        {
            return Ok(None);
        }
        let origin = event.device_id.clone();
        if origin.is_empty() {
            return Err(crate::Error::Other("proof 事件缺少来源设备 ID".to_string()));
        }
        let chain_key = format!("{origin}/{}", event.chapter_id);
        let head = state.chains.get(&chain_key).cloned();
        // 缺口记录是不可变的链起点：其 baseline_seq 位于旧链头之后时，
        // 新事件必须从缺口保存的正文快照开始，不能继续引用旧链。
        // 缺口记录内嵌完整正文，章节首次访问时读取一次并缓存；之后逐字事件
        // 只比较内存中的 baseline_seq，不再枚举目录或反序列化历史正文。
        // 链头已越过缺口时不克隆基线正文，只有缺口真正成为新链起点才复制。
        self.ensure_gap_baseline(state, &origin, &event.chapter_id)?;
        let gap_baseline = state
            .gap_baselines
            .get(&chain_key)
            .and_then(|cached| cached.as_ref())
            .filter(|gap| {
                head.as_ref()
                    .is_none_or(|current| gap.baseline_seq > current.seq)
            })
            .cloned();
        let latest_checkpoint = if head.is_none() && gap_baseline.is_none() {
            checkpoint::load_last_checkpoint(&self.app_data_root, &origin, &event.chapter_id)?
        } else {
            None
        };

        let mut baseline_seq = None;
        let (seq, before_digest, mut before_text, starts_new_chain, baseline_checkpoint) =
            if let Some(gap) = gap_baseline {
                let digest = ContentDigest::from_text(&gap.baseline_text);
                baseline_seq = Some(gap.baseline_seq);
                (
                    state.next_seq.max(gap.baseline_seq.saturating_add(1)),
                    digest,
                    Some(gap.baseline_text),
                    true,
                    None,
                )
            } else if let Some(head) = head.as_ref() {
                let seq = state.next_seq.max(head.seq.saturating_add(1));
                let legacy_head = !head.text_sha256.is_empty()
                    && !head.text_sha256.starts_with(proof::CONTENT_DIGEST_VERSION);
                let cached = if legacy_head {
                    None
                } else {
                    state.digests.get(&chain_key).cloned()
                };
                let (before_digest, frame_text) = if let Some(digest) = cached {
                    (digest, None)
                } else {
                    // 缓存缺失（或链头仍是旧完整 SHA）时，从已验证检查点 + 事件重建一次。
                    let frame = crate::writing_stats::replay::replay_chapter(
                        self,
                        &crate::writing_stats::replay::ProofReplayRequest {
                            chapter_id: event.chapter_id.clone(),
                            device_id: origin.clone(),
                            target_seq: Some(head.seq),
                            target_time_ms: None,
                            target_index: None,
                            baseline_text: baseline_text.map(ToString::to_string),
                        },
                    )?;
                    if !frame.valid {
                        return Err(crate::Error::Other(format!(
                            "无法重建章节 {} 的证明链正文: {}",
                            event.chapter_id,
                            frame.errors.join("; ")
                        )));
                    }
                    let digest = ContentDigest::from_text(&frame.text);
                    if !head.text_sha256.is_empty()
                        && !text_digest_matches(&head.text_sha256, &frame.text, &digest)
                    {
                        return Err(crate::Error::Other(format!(
                            "章节 {} 的证明链正文摘要与链头不一致",
                            event.chapter_id
                        )));
                    }
                    state.digests.insert(chain_key.clone(), digest.clone());
                    (digest, Some(frame.text))
                };
                (seq, before_digest, frame_text, false, None)
            } else {
                match latest_checkpoint {
                    Some(checkpoint) => {
                        if checkpoint.seq != 0 {
                            return Err(crate::Error::Other(format!(
                                "章节 {} 有检查点但没有事件链，拒绝从 seq {} 继续",
                                event.chapter_id, checkpoint.seq
                            )));
                        }
                        if checkpoint.text_sha256 != text_sha256(&checkpoint.text)
                            || checkpoint.content_hash != content_hash_of_text(&checkpoint.text)
                        {
                            return Err(crate::Error::Other(format!(
                                "章节 {} 的基线检查点校验失败",
                                event.chapter_id
                            )));
                        }
                        if let Some(given) = baseline_text {
                            if given != checkpoint.text {
                                return Err(crate::Error::Other(format!(
                                    "章节 {} 的正文基线已变化，不能沿用旧检查点；请记录外部变更事件",
                                    event.chapter_id
                                )));
                            }
                        }
                        let digest = ContentDigest::from_text(&checkpoint.text);
                        baseline_seq = Some(0);
                        (
                            state.next_seq.max(checkpoint.seq.saturating_add(1)),
                            digest,
                            Some(checkpoint.text),
                            true,
                            None,
                        )
                    }
                    None => {
                        let text = baseline_text.unwrap_or_default().to_string();
                        baseline_seq = Some(0);
                        let checkpoint = ProofCheckpoint::new(
                            &event.chapter_id,
                            &origin,
                            0,
                            "",
                            event.timestamp_ms,
                            &text,
                            &content_hash_of_text(&text),
                            "",
                            "baseline",
                        );
                        (
                            state.next_seq.max(1),
                            ContentDigest::from_text(&text),
                            Some(text),
                            true,
                            Some(checkpoint),
                        )
                    }
                }
            };

        if let Some(checkpoint) = baseline_checkpoint.as_ref() {
            // 先落基线再写事件：事件写失败时基线仍可复用，不会被伪造。
            checkpoint::append_checkpoint(&self.app_data_root, checkpoint)?;
        }

        let previous_event_hash = if starts_new_chain {
            String::new()
        } else {
            head.as_ref()
                .map_or_else(String::new, |head| head.event_hash.clone())
        };
        let baseline_id = if starts_new_chain {
            let baseline_seq = baseline_seq.ok_or_else(|| {
                crate::Error::Other(format!(
                    "章节 {} 开启新链时缺少真实基线序号",
                    event.chapter_id
                ))
            })?;
            format!("{origin}:{}:{baseline_seq}", event.chapter_id)
        } else {
            String::new()
        };
        let expected_before_content_hash = if starts_new_chain {
            content_hash_of_text(before_text.as_deref().unwrap_or_default())
        } else {
            head.as_ref().map_or_else(
                || content_hash_of_text(before_text.as_deref().unwrap_or_default()),
                |head| head.content_hash.clone(),
            )
        };
        let before_digest_value = before_digest.digest();

        let (changes_for_chain, after_digest) = {
            let draft = event
                .proof
                .as_mut()
                .ok_or_else(|| crate::Error::Other("proof 事件缺少 proof 细节".to_string()))?;
            if !draft.before_content_hash.is_empty()
                && draft.before_content_hash != expected_before_content_hash
            {
                return Err(crate::Error::Other(format!(
                    "章节 {} 的 before_content_hash 与链头不一致",
                    event.chapter_id
                )));
            }
            if draft.before_text_sha256.is_empty() != draft.after_text_sha256.is_empty() {
                return Err(crate::Error::Other(format!(
                    "章节 {} 的编辑前后正文摘要必须同时提供或同时省略",
                    event.chapter_id
                )));
            }

            let legacy_before = !draft.before_text_sha256.is_empty()
                && !draft
                    .before_text_sha256
                    .starts_with(proof::CONTENT_DIGEST_VERSION);
            let legacy_after = !draft.after_text_sha256.is_empty()
                && !draft
                    .after_text_sha256
                    .starts_with(proof::CONTENT_DIGEST_VERSION);
            if (legacy_before || legacy_after) && before_text.is_none() {
                let frame = crate::writing_stats::replay::replay_chapter(
                    self,
                    &crate::writing_stats::replay::ProofReplayRequest {
                        chapter_id: event.chapter_id.clone(),
                        device_id: origin.clone(),
                        target_seq: Some(seq.saturating_sub(1)),
                        target_time_ms: None,
                        target_index: None,
                        baseline_text: baseline_text.map(ToString::to_string),
                    },
                )?;
                if !frame.valid {
                    return Err(crate::Error::Other(format!(
                        "无法校验章节 {} 的旧正文摘要: {}",
                        event.chapter_id,
                        frame.errors.join("; ")
                    )));
                }
                before_text = Some(frame.text);
            }

            if !draft.before_text_sha256.is_empty()
                && !text_digest_matches(
                    &draft.before_text_sha256,
                    before_text.as_deref().unwrap_or_default(),
                    &before_digest,
                )
            {
                return Err(crate::Error::Other(format!(
                    "章节 {} 的内核 before_text_sha256 与证明链当前正文不一致（可能有漏记事件）",
                    event.chapter_id
                )));
            }
            let mut after_digest = before_digest.clone();
            after_digest.apply_changes(&draft.changes)?;
            if !draft.after_text_sha256.is_empty() {
                let matches = if draft
                    .after_text_sha256
                    .starts_with(proof::CONTENT_DIGEST_VERSION)
                {
                    draft.after_text_sha256 == after_digest.digest()
                } else {
                    let mut legacy_after_text = before_text.clone().unwrap_or_default();
                    apply_changes(&mut legacy_after_text, &draft.changes)?;
                    draft.after_text_sha256 == text_sha256(&legacy_after_text)
                };
                if !matches {
                    return Err(crate::Error::Other(format!(
                        "章节 {} 的内核 after_text_sha256 与变更应用结果不一致",
                        event.chapter_id
                    )));
                }
            }

            draft.format_version = proof::PROOF_FORMAT_VERSION;
            draft.seq = seq;
            draft.starts_new_chain = starts_new_chain;
            // 新链必须引用真实基线：缺口取 gap.baseline_seq，普通基线取 seq 0，
            // 不能用设备级事件序号减一猜测。续写旧链不产生新的 baseline_id。
            if !baseline_id.is_empty() {
                draft.baseline_id = baseline_id;
            }
            draft.before_content_hash = expected_before_content_hash.clone();
            draft.prev_event_hash = previous_event_hash;
            draft.before_text_sha256 = before_digest_value;
            draft.after_text_sha256 = after_digest.digest();
            draft.after_content_hash =
                chain_content_hash(&draft.before_content_hash, &draft.changes);
            (draft.changes.clone(), after_digest)
        };
        let after_content_hash =
            chain_content_hash(&expected_before_content_hash, &changes_for_chain);
        let after_text_sha256 = after_digest.digest();
        let event_hash = compute_event_hash(&event);
        if let Some(draft) = event.proof.as_mut() {
            draft.event_hash = event_hash.clone();
        }
        state.next_seq = seq.saturating_add(1);
        state.chains.insert(
            chain_key.clone(),
            ProofChainHead {
                seq,
                event_hash: event_hash.clone(),
                content_hash: after_content_hash.clone(),
                text_sha256: after_text_sha256,
            },
        );
        state.digests.insert(chain_key, after_digest);
        Ok(Some(event))
    }

    /// 批次失败后清掉本批章节的链头/摘要缓存，下一次从完整持久事件重建。
    fn reset_proof_state_for(&self, state: &mut ProofStoreState, involved: &HashSet<String>) {
        for key in involved {
            state.chains.remove(key);
            state.digests.remove(key);
            state.gap_baselines.remove(key);
        }
        state.initialized = false;
    }

    /// 崩溃重试时事件已落盘但内存状态未发布：必须用从磁盘读回的完整事件
    /// （含真实 seq/event_hash）推进工作状态，不能拿 journal 原始事件猜。
    fn advance_proof_state_from_persisted(
        &self,
        state: &mut ProofStoreState,
        event: &WritingInputEvent,
    ) {
        let Some(proof) = event.proof.as_ref() else {
            return;
        };
        state.next_seq = state.next_seq.max(proof.seq.saturating_add(1));
        let chain_key = format!("{}/{}", event.device_id, event.chapter_id);
        let stale = state
            .chains
            .get(&chain_key)
            .is_none_or(|head| head.seq < proof.seq);
        if stale {
            state.chains.insert(
                chain_key.clone(),
                ProofChainHead {
                    seq: proof.seq,
                    event_hash: proof.event_hash.clone(),
                    content_hash: proof.after_content_hash.clone(),
                    text_sha256: proof.after_text_sha256.clone(),
                },
            );
            // 没有完整正文摘要时丢弃缓存，下一条事件会从检查点/事件重建。
            state.digests.remove(&chain_key);
        }
    }

    /// 从最近 checkpoint 回放到当前序号，写一个周期正文检查点。
    fn write_periodic_checkpoint(
        &self,
        chapter_id: &str,
        device_id: &str,
        seq: u64,
        timestamp_ms: i64,
        content_hash: &str,
        event_hash: &str,
    ) -> Result<()> {
        let request = crate::writing_stats::replay::ProofReplayRequest {
            chapter_id: chapter_id.to_string(),
            device_id: device_id.to_string(),
            target_seq: Some(seq),
            target_time_ms: None,
            target_index: None,
            baseline_text: None,
        };
        let frame = crate::writing_stats::replay::replay_chapter(self, &request)?;
        if !frame.valid {
            log::warn!(
                "proof periodic checkpoint skipped for {chapter_id}: {}",
                frame.errors.join("; ")
            );
            return Ok(());
        }
        let checkpoint = ProofCheckpoint::new(
            chapter_id,
            device_id,
            seq,
            "",
            timestamp_ms,
            &frame.text,
            content_hash,
            event_hash,
            "periodic",
        );
        checkpoint::append_checkpoint(&self.app_data_root, &checkpoint)
    }

    /// 保存正文后写一个完整正文 checkpoint，作为后续回放加速索引。
    ///
    /// `chapters` 由保存事务提供完整正文，因此检查点不需要重新回放事件；
    /// 无证明事件时写 seq=0 基线，之后第一条证明事件会复用它。
    pub(crate) fn record_chapter_checkpoints(
        &self,
        project_id: &str,
        volume_id: &str,
        chapter_id: &str,
        text: &str,
        session_id: &str,
    ) -> Result<()> {
        let origin = self.resolve_origin_device_id()?;
        let saved_text_sha256 = text_sha256(text);

        let find_last = |events: &[WritingInputEvent]| -> Option<WritingInputEvent> {
            events
                .iter()
                .filter(|event| {
                    event.device_id == origin
                        && event.project_id == project_id
                        && event.volume_id == volume_id
                        && event.chapter_id == chapter_id
                        && event.proof.is_some()
                })
                .max_by_key(|event| event.proof.as_ref().map_or(0, |proof| proof.seq))
                .cloned()
        };

        let all_events = self.load_all_events()?;
        let mut last = find_last(&all_events);
        let mut repaired_external = false;
        if let Some(event) = last.as_ref() {
            let proof = event
                .proof
                .as_ref()
                .ok_or_else(|| crate::Error::Other("proof 事件缺少 proof 细节".to_string()))?;
            let frame = crate::writing_stats::replay::replay_chapter(
                self,
                &crate::writing_stats::replay::ProofReplayRequest {
                    chapter_id: chapter_id.to_string(),
                    device_id: origin.clone(),
                    target_seq: Some(proof.seq),
                    target_time_ms: None,
                    target_index: None,
                    baseline_text: None,
                },
            )?;
            if !frame.valid {
                return Err(crate::Error::Other(format!(
                    "保存前无法验证章节 {chapter_id} 的证明链: {}",
                    frame.errors.join("; ")
                )));
            }
            if text_sha256(&frame.text) != saved_text_sha256 {
                // 磁盘正文与事件重建结果不一致（同步、外部编辑、队列滞后）。
                // 不能把保存正文硬盖到旧 seq 上；记录一条明确的程序性变更事件，
                // 由 Core 从旧链正文应用变更并生成新的可验证链头。
                let external = self.build_external_change_event(
                    &origin,
                    project_id,
                    volume_id,
                    chapter_id,
                    &frame.text,
                    text,
                    session_id,
                    Some(event),
                );
                if !self.record_proof_event(external, Some(&frame.text))? {
                    return Err(crate::Error::Other(format!(
                        "章节 {chapter_id} 的外部变更事件未写入"
                    )));
                }
                let refreshed = self.load_all_events()?;
                last = find_last(&refreshed);
                repaired_external = true;
            }
        }

        let now = chrono::Utc::now().timestamp_millis();
        if let Some(event) = last.as_ref() {
            let proof = event
                .proof
                .as_ref()
                .ok_or_else(|| crate::Error::Other("proof 事件缺少 proof 细节".to_string()))?;
            let frame = crate::writing_stats::replay::replay_chapter(
                self,
                &crate::writing_stats::replay::ProofReplayRequest {
                    chapter_id: chapter_id.to_string(),
                    device_id: origin.clone(),
                    target_seq: Some(proof.seq),
                    target_time_ms: None,
                    target_index: None,
                    baseline_text: None,
                },
            )?;
            if !frame.valid || text_sha256(&frame.text) != saved_text_sha256 {
                return Err(crate::Error::Other(format!(
                    "章节 {chapter_id} 保存后的证明链仍无法对应正文"
                )));
            }
            let checkpoint = ProofCheckpoint::new(
                chapter_id,
                &origin,
                proof.seq,
                session_id,
                event.timestamp_ms,
                text,
                &proof.after_content_hash,
                &proof.event_hash,
                if repaired_external {
                    "external"
                } else {
                    "save"
                },
            );
            return checkpoint::append_checkpoint(&self.app_data_root, &checkpoint);
        }

        match checkpoint::load_last_checkpoint(&self.app_data_root, &origin, chapter_id)? {
            Some(checkpoint) => {
                if checkpoint.seq != 0 {
                    return Err(crate::Error::Other(format!(
                        "章节 {chapter_id} 有检查点 seq {} 却没有事件链",
                        checkpoint.seq
                    )));
                }
                if checkpoint.text_sha256 == saved_text_sha256 {
                    return Ok(());
                }
                let external = self.build_external_change_event(
                    &origin,
                    project_id,
                    volume_id,
                    chapter_id,
                    &checkpoint.text,
                    text,
                    session_id,
                    None,
                );
                if !self.record_proof_event(external, Some(&checkpoint.text))? {
                    return Err(crate::Error::Other(format!(
                        "章节 {chapter_id} 的基线外部变更事件未写入"
                    )));
                }
                let refreshed = self.load_all_events()?;
                let last = find_last(&refreshed).ok_or_else(|| {
                    crate::Error::Other(format!("章节 {chapter_id} 的外部变更事件写入后缺少证明链"))
                })?;
                let proof = last
                    .proof
                    .as_ref()
                    .ok_or_else(|| crate::Error::Other("proof 事件缺少 proof 细节".to_string()))?;
                let frame = crate::writing_stats::replay::replay_chapter(
                    self,
                    &crate::writing_stats::replay::ProofReplayRequest {
                        chapter_id: chapter_id.to_string(),
                        device_id: origin.clone(),
                        target_seq: Some(proof.seq),
                        target_time_ms: None,
                        target_index: None,
                        baseline_text: None,
                    },
                )?;
                if !frame.valid || text_sha256(&frame.text) != saved_text_sha256 {
                    return Err(crate::Error::Other(format!(
                        "章节 {chapter_id} 的外部变更无法通过回放校验"
                    )));
                }
                let checkpoint = ProofCheckpoint::new(
                    chapter_id,
                    &origin,
                    proof.seq,
                    session_id,
                    last.timestamp_ms,
                    text,
                    &proof.after_content_hash,
                    &proof.event_hash,
                    "external",
                );
                checkpoint::append_checkpoint(&self.app_data_root, &checkpoint)
            }
            None => {
                let checkpoint = ProofCheckpoint::new(
                    chapter_id,
                    &origin,
                    0,
                    session_id,
                    now,
                    text,
                    &content_hash_of_text(text),
                    "",
                    "baseline",
                );
                checkpoint::append_checkpoint(&self.app_data_root, &checkpoint)
            }
        }
    }

    fn build_external_change_event(
        &self,
        origin: &str,
        project_id: &str,
        volume_id: &str,
        chapter_id: &str,
        old_text: &str,
        new_text: &str,
        session_id: &str,
        template: Option<&WritingInputEvent>,
    ) -> WritingInputEvent {
        let now = chrono::Utc::now().timestamp_millis();
        let platform = template
            .map(|event| event.platform)
            .unwrap_or(writer_platform_api::PlatformKind::Desktop);
        let device_class = template.map_or("desktop", |event| event.device_class.as_str());
        let mut event = WritingInputEvent::with_identity(
            uuid::Uuid::new_v4().to_string(),
            now,
            origin,
            platform,
            device_class,
            project_id,
            volume_id,
            chapter_id,
            crate::writing_stats::EventSource::Unknown,
            0,
            0,
            0,
            0,
            0,
            session_id,
        );
        let mut changes = Vec::new();
        if !old_text.is_empty() {
            changes.push(EditorChange::Delete {
                index: Utf8ByteOffset::unchecked(0),
                text: old_text.to_string(),
            });
        }
        if !new_text.is_empty() {
            changes.push(EditorChange::Insert {
                index: Utf8ByteOffset::unchecked(0),
                text: new_text.to_string(),
            });
        }
        event.proof = Some(proof::ProofEditPayload {
            format_version: 0,
            seq: 0,
            session_id: session_id.to_string(),
            baseline_id: String::new(),
            starts_new_chain: false,
            base_revision: template.map_or(0, |event| {
                event.proof.as_ref().map_or(0, |proof| proof.new_revision)
            }),
            new_revision: template.map_or(0, |event| {
                event.proof.as_ref().map_or(0, |proof| proof.new_revision)
            }) + 1,
            cause: crate::editor::EditorTransactionCause::Programmatic,
            changes,
            old_selection: EditorSelection::collapsed(old_text, old_text.len()),
            new_selection: EditorSelection::collapsed(new_text, new_text.len()),
            before_content_hash: String::new(),
            after_content_hash: String::new(),
            before_text_sha256: proof::content_digest_of_text(old_text),
            after_text_sha256: proof::content_digest_of_text(new_text),
            prev_event_hash: String::new(),
            event_hash: String::new(),
            sync_source_device_id: String::new(),
            parent_event_id: template.map_or_else(String::new, |event| event.event_id.clone()),
        });
        event
    }

    /// 本机某章节是否已有逐字证明事件。
    pub(crate) fn has_chapter_proof(
        &self,
        origin_device_id: &str,
        chapter_id: &str,
    ) -> Result<bool> {
        Ok(self.load_all_events()?.iter().any(|event| {
            event.device_id == origin_device_id
                && event.chapter_id == chapter_id
                && event.proof.is_some()
        }))
    }

    /// 首次从 Git/同步导入章节、且本机没有逐字历史时，写一个有来源标记的
    /// `sync_import` 基线。基线声明「此前没有本机逐字记录」，不是人工输入事件。
    pub(crate) fn record_sync_import_baseline(
        &self,
        chapter_id: &str,
        text: &str,
        sync_event_id: &str,
        source_device_id: &str,
    ) -> Result<()> {
        if chapter_id.is_empty() {
            return Err(crate::Error::Other("同步证明基线缺少章节 ID".to_string()));
        }
        let origin = self.resolve_origin_device_id()?;
        if self.has_chapter_proof(&origin, chapter_id)? {
            return Err(crate::Error::Other(format!(
                "章节 {chapter_id} 已有本机证明事件，不能再写同步导入基线"
            )));
        }
        if let Some(last) =
            checkpoint::load_last_checkpoint(&self.app_data_root, &origin, chapter_id)?
        {
            if last.seq != 0 {
                return Err(crate::Error::Other(format!(
                    "章节 {chapter_id} 的证明链已从 seq {} 开始，不能写同步导入基线",
                    last.seq
                )));
            }
            if last.text != text {
                return Err(crate::Error::Other(format!(
                    "章节 {chapter_id} 的同步前置正文与已有基线不一致"
                )));
            }
            return Ok(());
        }
        let mut checkpoint = ProofCheckpoint::new(
            chapter_id,
            &origin,
            0,
            sync_event_id,
            chrono::Utc::now().timestamp_millis(),
            text,
            &content_hash_of_text(text),
            "",
            "sync_import",
        );
        checkpoint.source_device_id = source_device_id.to_string();
        checkpoint::append_checkpoint(&self.app_data_root, &checkpoint)?;
        self.proof_generation.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }

    /// 为无法重建原始事实的旧事务封存“证明连续性缺口”，并以当前真实正文
    /// 建立新的证明链基线。
    ///
    /// 缺口、基线正文和摘要写在同一个原子 JSON 记录里，按事务/事件 ID 定址；
    /// 写入完成后即可被回放和后续同步读取，不存在 checkpoint/缺口两文件半事务。
    pub(crate) fn seal_proof_continuity_gap(
        &self,
        project_id: &str,
        volume_id: &str,
        chapter_id: &str,
        transaction_id: &str,
        event_id: &str,
        missing_fields: &[String],
        phase: &str,
        text: &str,
    ) -> Result<()> {
        if chapter_id.is_empty() || event_id.is_empty() {
            return Err(crate::Error::Other(
                "封存证明连续性缺口需要非空章节和事件 ID".to_string(),
            ));
        }
        let origin = self.resolve_origin_device_id()?;

        // 序号分配与持久化必须在同一 proof_state 锁内完成，否则两个章节
        // 同时封存缺口会从同一个 next_seq 分到相同的基线序号。
        let mut state = self.lock_proof_state();
        self.refresh_proof_state_if_stale(&mut state)?;
        let mut device_gaps =
            checkpoint::load_device_continuity_gaps(&self.app_data_root, &origin)?;
        // 已持久化缺口可能来自上一进程；先把分配器推进到它们之后。
        for gap in &device_gaps {
            state.next_seq = state.next_seq.max(gap.baseline_seq.saturating_add(1));
        }

        if let Some(existing) = device_gaps
            .iter()
            .find(|gap| gap.transaction_id == transaction_id && gap.event_id == event_id)
        {
            if existing.project_id != project_id
                || existing.volume_id != volume_id
                || existing.chapter_id != chapter_id
            {
                return Err(crate::Error::Other(format!(
                    "连续性缺口 {} 已存在，但章节身份不一致，拒绝覆盖",
                    event_id
                )));
            }
            self.cache_gap_baseline_locked(&mut state, &origin, chapter_id, &device_gaps);
            return Ok(());
        }

        let now = chrono::Utc::now().timestamp_millis();
        let text_sha256_value = text_sha256(text);
        let content_hash = content_hash_of_text(text);
        let checkpoints = checkpoint::load_checkpoints(&self.app_data_root, &origin, chapter_id)?;
        let latest_checkpoint_seq = checkpoints
            .iter()
            .map(|checkpoint| checkpoint.seq)
            .max()
            .unwrap_or(0);
        let latest_gap_seq = device_gaps
            .iter()
            .map(|gap| gap.baseline_seq)
            .max()
            .unwrap_or(0);
        let baseline_seq = state
            .next_seq
            .max(latest_gap_seq.saturating_add(1))
            .max(latest_checkpoint_seq.saturating_add(1))
            .max(1);
        let gap = proof::ProofContinuityGap {
            format_version: proof::PROOF_FORMAT_VERSION,
            transaction_id: transaction_id.to_string(),
            event_id: event_id.to_string(),
            project_id: project_id.to_string(),
            volume_id: volume_id.to_string(),
            chapter_id: chapter_id.to_string(),
            device_id: origin.clone(),
            missing_fields: missing_fields.to_vec(),
            phase: phase.to_string(),
            recovered_at_ms: now,
            baseline_seq,
            baseline_text: text.to_string(),
            baseline_text_sha256: text_sha256_value,
            baseline_content_hash: content_hash,
            verifiable: false,
        };
        let written = checkpoint::append_continuity_gap(&self.app_data_root, &gap)?;
        device_gaps.push(gap);
        state.next_seq = state.next_seq.max(baseline_seq.saturating_add(1));
        self.cache_gap_baseline_locked(&mut state, &origin, chapter_id, &device_gaps);
        if written {
            state.generation =
                self.proof_generation.fetch_add(1, Ordering::SeqCst) + 1;
        }
        drop(state);
        Ok(())
    }

    /// 其他 Core 实例写入证明事件/缺口/检查点后，共享代数已经变化。
    /// 写入前重新从磁盘建立完整链头，避免用旧缓存校验 before 摘要或分配
    /// 重复的证明序号。初始化期间若又发生并发写入，继续重试直到观察到稳定代数。
    fn refresh_proof_state_if_stale(&self, state: &mut ProofStoreState) -> Result<()> {
        loop {
            let generation = self.proof_generation();
            if state.initialized && state.generation == generation {
                return Ok(());
            }
            let mut fresh = ProofStoreState::default();
            self.initialize_proof_state(&mut fresh)?;
            if self.proof_generation() != generation {
                continue;
            }
            fresh.generation = generation;
            *state = fresh;
            return Ok(());
        }
    }

    fn initialize_proof_state(&self, state: &mut ProofStoreState) -> Result<()> {
        let origin = self.resolve_origin_device_id()?;
        let mut local_event_seqs: HashMap<u64, String> = HashMap::new();
        // 初始化只消费完整事件：合法中断留下的未完成尾行由追加路径按本批
        // 确定序列化行证明后修复，不能让严格读取把后续编辑永久堵死。
        for event in self.load_events_for_proof_state()? {
            let Some(proof) = event.proof.as_ref() else {
                continue;
            };
            if event.device_id == origin {
                // 证明序号只在来源设备内递增；其他设备的 seq 不能推进本机
                // 分配器，否则本机下一次编辑会跳到远端设备的序号区间。
                state.next_seq = state.next_seq.max(proof.seq.saturating_add(1));
                let identity = format!("事件 {}", event.event_id);
                if let Some(previous) = local_event_seqs.insert(proof.seq, identity.clone()) {
                    log::warn!(
                        "[writing_stats] 本机证明序号 {} 同时被 {} 和 {} 使用，保留历史事实",
                        proof.seq,
                        previous,
                        identity
                    );
                }
            }
            let key = format!("{}/{}", event.device_id, event.chapter_id);
            let replace = state
                .chains
                .get(&key)
                .is_none_or(|head| proof.seq > head.seq);
            if replace {
                state.chains.insert(
                    key,
                    ProofChainHead {
                        seq: proof.seq,
                        event_hash: proof.event_hash.clone(),
                        content_hash: proof.after_content_hash.clone(),
                        text_sha256: proof.after_text_sha256.clone(),
                    },
                );
            }
        }

        // 缺口与编辑事件共用同一设备级序号空间。初始化时只读扫描本机全部
        // 原子缺口记录（包括从旧格式迁移来的记录），恢复分配器下界；之后
        // 逐字编辑热路径只读内存状态。
        let mut gap_seqs: HashMap<u64, String> = HashMap::new();
        for gap in checkpoint::load_device_continuity_gaps(&self.app_data_root, &origin)? {
            state.next_seq = state.next_seq.max(gap.baseline_seq.saturating_add(1));
            let identity = format!("连续性缺口 {}", gap.event_id);
            if let Some(previous) = local_event_seqs.get(&gap.baseline_seq) {
                log::warn!(
                    "[writing_stats] 本机证明序号 {} 同时被 {} 和 {} 使用，保留历史事实",
                    gap.baseline_seq,
                    previous,
                    identity
                );
            }
            if let Some(previous) = gap_seqs.insert(gap.baseline_seq, identity.clone()) {
                log::warn!(
                    "[writing_stats] 本机证明序号 {} 同时被 {} 和 {} 使用，保留历史事实",
                    gap.baseline_seq,
                    previous,
                    identity
                );
            }
        }
        state.initialized = true;
        Ok(())
    }

    /// 确保章节的最近缺口基线已经进入内存缓存。
    ///
    /// 章节首次访问读取一次磁盘；缓存未命中时仍严格解析，损坏记录按现有错误
    /// 语义返回，不会被当成“没有缺口”继续写链。正常逐字事件只查询缓存，
    /// 不在这里克隆完整基线正文。
    fn ensure_gap_baseline(
        &self,
        state: &mut ProofStoreState,
        origin: &str,
        chapter_id: &str,
    ) -> Result<()> {
        let key = format!("{origin}/{chapter_id}");
        if state.gap_baselines.contains_key(&key) {
            return Ok(());
        }
        let latest = checkpoint::load_continuity_gaps(&self.app_data_root, origin, chapter_id)?
            .into_iter()
            .max_by_key(|gap| gap.baseline_seq)
            .map(|gap| ProofGapBaseline {
                baseline_seq: gap.baseline_seq,
                baseline_text: gap.baseline_text,
            });
        state.gap_baselines.insert(key, latest);
        Ok(())
    }

    /// 在已持有 `proof_state` 锁时更新章节的缺口缓存。
    ///
    /// 只允许向更晚的基线推进：并发封存旧缺口时不能覆盖已经看到的更新缺口。
    fn cache_gap_baseline_locked(
        &self,
        state: &mut ProofStoreState,
        origin: &str,
        chapter_id: &str,
        gaps: &[proof::ProofContinuityGap],
    ) {
        let key = format!("{origin}/{chapter_id}");
        let latest = gaps
            .iter()
            .filter(|gap| gap.device_id == origin && gap.chapter_id == chapter_id)
            .max_by_key(|gap| gap.baseline_seq)
            .map(|gap| ProofGapBaseline {
                baseline_seq: gap.baseline_seq,
                baseline_text: gap.baseline_text.clone(),
            });
        match latest {
            Some(latest) => {
                let replace = state
                    .gap_baselines
                    .get(&key)
                    .and_then(|cached| cached.as_ref())
                    .is_none_or(|cached| latest.baseline_seq >= cached.baseline_seq);
                if replace {
                    state.gap_baselines.insert(key, Some(latest));
                }
            }
            None => {
                state.gap_baselines.entry(key).or_insert(None);
            }
        }
    }

    /// 证明事件变化代数，供回放缓存失效。
    pub(crate) fn proof_generation(&self) -> u64 {
        self.proof_generation.load(Ordering::SeqCst)
    }

    fn lock_proof_state(&self) -> std::sync::MutexGuard<'_, ProofStoreState> {
        self.proof_state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// 扫描某设备某个 UTC 日期的原始 JSONL 与已封口归档，按 event_id
    /// 记录业务事实指纹（不记录派生 seq/hash）。
    fn scan_persisted_ids(&self, origin: &str, date: &str) -> Result<HashMap<String, u64>> {
        // 判重容忍未写完的尾行：追加路径会用本批确定事件行证明后修复。
        let mut ids = jsonl::read_jsonl_identities_tolerant_tail::<WritingInputEvent, _, _>(
            &self.event_file_path(origin, date),
            |event| event.event_id.as_str(),
            |event| event.business_identity_fingerprint(),
        )?;
        let archive_path = self
            .app_data_root
            .join(checkpoint::archive_relative_path(origin, date));
        if archive_path.is_file() {
            let file = EventFile {
                origin: origin.to_string(),
                date: date.to_string(),
                path: archive_path,
                compressed: true,
            };
            for event in self.parse_events_file(&file)? {
                if event.event_id.is_empty() {
                    continue;
                }
                let identity = event.business_identity_fingerprint()?;
                match ids.get(&event.event_id).copied() {
                    Some(stored) if stored == identity => {}
                    Some(_) => {
                        return Err(crate::Error::Other(format!(
                            "stats event {} is stored with conflicting business facts in the archive for {origin}/{date}",
                            event.event_id
                        )))
                    }
                    None => {
                        ids.insert(event.event_id.clone(), identity);
                    }
                }
            }
        }
        Ok(ids)
    }

    /// 把本机分区中早于今天（UTC）且尚未归档的事件日封口。
    fn archive_closed_days(&self, origin: &str) -> Result<()> {
        let today = chrono::Utc::now().format("%Y-%m-%d").to_string();
        let files = list_origin_files(&self.events_root(), origin, ".events.jsonl")?;
        for file in files {
            if file.date.as_str() >= today.as_str() {
                continue;
            }
            let archive = self
                .app_data_root
                .join(checkpoint::archive_relative_path(origin, &file.date));
            if archive.is_file() {
                // 归档不可改写；如果封口后又有迟到事件形成新的原始段，保留两者，
                // 读取与去重仍以 event_id 为准。
                continue;
            }
            checkpoint::archive_event_day(&self.app_data_root, origin, &file.date)?;
        }
        Ok(())
    }

    fn event_is_persisted(&self, origin: &str, date: &str, event_id: &str) -> Result<bool> {
        if event_id.is_empty() {
            return Ok(false);
        }
        let mut cache = self.lock_written_ids();
        let cache_key = format!("{origin}/{date}");
        if !cache.contains_key(&cache_key) {
            let ids = self.scan_persisted_ids(origin, date)?;
            cache.insert(cache_key.clone(), ids);
        }
        Ok(cache
            .get(&cache_key)
            .is_some_and(|ids| ids.contains_key(event_id)))
    }

    /// 确认某个事件分区已经 durable：当天原始段要求文件级同步；已封口
    /// 归档段是归档时完成持久化的不可变事实，不需要再次同步。
    fn confirm_event_partition_durable(&self, origin: &str, date: &str) -> Result<()> {
        let raw = self.event_file_path(origin, date);
        match fs::metadata(&raw) {
            Ok(metadata) if metadata.is_file() => return jsonl::confirm_durable(&raw),
            Ok(_) => {
                return Err(crate::Error::Other(format!(
                    "stats event partition {} is not a regular file while confirming durability",
                    raw.display()
                )))
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(crate::Error::Other(format!(
                    "failed to stat stats event partition {} while confirming durability: {error}",
                    raw.display()
                )))
            }
        }
        let archive = self
            .app_data_root
            .join(checkpoint::archive_relative_path(origin, date));
        match fs::metadata(&archive) {
            // 已封口归档是归档时完成持久化的不可变事实。
            Ok(metadata) if metadata.is_file() => Ok(()),
            Ok(_) => Err(crate::Error::Other(format!(
                "stats archive {} is not a regular file while confirming durability",
                archive.display()
            ))),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                Err(crate::Error::Other(format!(
                    "stats event partition {origin}/{date} is missing while confirming a previously written event"
                )))
            }
            Err(error) => Err(crate::Error::Other(format!(
                "failed to stat stats archive {} while confirming durability: {error}",
                archive.display()
            ))),
        }
    }

    /// 判断一条同步证明事件是否已经按原始事件时间落盘。
    ///
    /// 崩溃恢复必须使用意图日志里固定的事件时间来判断日期分区，不能拿
    /// “现在”重新计算，否则跨 UTC 日恢复会把同一事件写到另一个日期。
    pub(crate) fn proof_event_persisted(
        &self,
        event_id: &str,
        occurred_at_ms: i64,
    ) -> Result<bool> {
        let origin = self.resolve_origin_device_id()?;
        let date = self.timestamp_to_date(occurred_at_ms)?;
        if self.event_is_persisted(&origin, &date, event_id)? {
            // 读得到不代表上次 write_all 后的 sync_all 成功；同步事实在这里
            // 立即确认，只有确认后才允许调用方提前返回。
            self.confirm_event_partition_durable(&origin, &date)?;
            return Ok(true);
        }
        Ok(false)
    }

    /// 按稳定事件 ID 批量查找本机已落盘事件。
    ///
    /// 事务恢复只持有 `event_id`，可能已经丢失原意图文件（及其时间）。
    /// 该查询只遍历一次本机原始段与归档段，返回真实事件及其原始
    /// `timestamp_ms`，不按“当前时间”重建事件。恢复流程必须先把本轮所有
    /// 意图/事务链接的事件 ID 汇总后调用一次，避免每个事件重复解压历史归档。
    pub(crate) fn find_events_by_ids(
        &self,
        event_ids: &HashSet<String>,
    ) -> Result<HashMap<String, WritingInputEvent>> {
        let mut found = HashMap::new();
        if event_ids.is_empty() {
            return Ok(found);
        }
        let origin = self.resolve_origin_device_id()?;
        let root = self.events_root();
        let mut files = Vec::new();
        if root.join(&origin).is_dir() {
            files.extend(list_origin_files(&root, &origin, ".events.jsonl")?);
        }
        files.extend(list_archive_files(&root, &origin)?);
        for file in files {
            for event in self.parse_events_file(&file)? {
                if event_ids.contains(&event.event_id) {
                    found.entry(event.event_id.clone()).or_insert(event);
                }
            }
            if found.len() == event_ids.len() {
                break;
            }
        }
        Ok(found)
    }

    /// 追加一批已测量的前台写作计时切片，只写入本机来源分区。
    ///
    /// 切片先按写作设备本地日期切开，再按切片起点的 UTC 日期落到
    /// `.sessions.jsonl`。派生 ID 由切片原始 `event_id` 与本地日期确定，
    /// 同一批数据重发时不会重复累计时长。
    pub fn record_activity_segments(&self, segments: Vec<WritingActivitySegment>) -> Result<usize> {
        if segments.is_empty() {
            return Ok(0);
        }
        let origin = self.resolve_origin_device_id()?;
        let mut by_date: BTreeMap<String, Vec<WritingActivitySegment>> = BTreeMap::new();
        for segment in segments {
            for slice in segment.split_by_local_date()? {
                let date = self.timestamp_to_date(slice.start_at_ms)?;
                by_date.entry(date).or_default().push(slice);
            }
        }
        if by_date.is_empty() {
            return Ok(0);
        }

        let partition_dir = self.events_root().join(&origin);
        fs::create_dir_all(&partition_dir)?;

        let mut written = 0usize;
        for (date, segments) in by_date {
            match self.append_confirmed_segments(&origin, &date, segments) {
                Ok(count) => written += count,
                Err(error) => {
                    self.invalidate_written_ids(&format!("sessions:{origin}/{date}"));
                    return Err(error);
                }
            }
        }
        Ok(written)
    }

    /// 追加一批新计时切片，写入确认后才登记 `event_id`。
    fn append_confirmed_segments(
        &self,
        origin: &str,
        date: &str,
        segments: Vec<WritingActivitySegment>,
    ) -> Result<usize> {
        if segments.is_empty() {
            return Ok(0);
        }
        let path = self.session_file_path(origin, date);
        let all_lines: Vec<String> = segments
            .iter()
            .map(serde_json::to_string)
            .collect::<std::result::Result<_, _>>()?;
        jsonl::repair_tail_fragment::<WritingActivitySegment>(&path, &all_lines)?;
        let fresh = self.select_fresh_segments(origin, date, segments, &all_lines)?;
        if fresh.is_empty() {
            jsonl::confirm_durable(&path)?;
            return Ok(0);
        }
        let lines: Vec<String> = fresh.iter().map(|(line, _)| line.clone()).collect();
        let ids: Vec<String> = fresh
            .iter()
            .map(|(_, segment)| segment.event_id.clone())
            .collect();
        jsonl::append_jsonl_lines(&path, &lines)?;

        let mut cache = self.lock_written_ids();
        let known = cache
            .entry(format!("sessions:{origin}/{date}"))
            .or_default();
        for (id, line) in ids.iter().zip(lines.iter()) {
            known.insert(id.clone(), jsonl::line_fingerprint(line.as_bytes()));
        }
        Ok(ids.len())
    }

    fn select_fresh_segments(
        &self,
        origin: &str,
        date: &str,
        segments: Vec<WritingActivitySegment>,
        lines: &[String],
    ) -> Result<Vec<(String, WritingActivitySegment)>> {
        let mut cache = self.lock_written_ids();
        let cache_key = format!("sessions:{origin}/{date}");
        if !cache.contains_key(&cache_key) {
            let scan = jsonl::read_jsonl_ids_tolerant_tail::<WritingActivitySegment, _>(
                &self.session_file_path(origin, date),
                |segment| segment.event_id.as_str(),
            )?;
            cache.insert(cache_key.clone(), scan.fingerprints);
        }
        let Some(ids) = cache.get(&cache_key) else {
            return Ok(Vec::new());
        };

        let mut batch_ids: HashSet<String> = HashSet::new();
        let mut fresh = Vec::new();
        for (index, segment) in segments.into_iter().enumerate() {
            if segment.event_id.is_empty() {
                return Err(crate::Error::Other(
                    "refuse to append a new timing segment without a stable event_id".to_string(),
                ));
            }
            if let Some(stored) = ids.get(&segment.event_id) {
                let line = lines.get(index).map(String::as_str).unwrap_or_default();
                if *stored != 0 && *stored != jsonl::line_fingerprint(line.as_bytes()) {
                    return Err(crate::Error::Other(format!(
                        "timing segment {} is already persisted with a different payload",
                        segment.event_id
                    )));
                }
                continue;
            }
            if !batch_ids.insert(segment.event_id.clone()) {
                continue;
            }
            let line = lines.get(index).cloned().ok_or_else(|| {
                crate::Error::Other(format!(
                    "timing segment {} is missing its serialized line",
                    segment.event_id
                ))
            })?;
            fresh.push((line, segment));
        }
        Ok(fresh)
    }

    /// 读取某个 UTC 日期在全部来源分区中的事件（按 `event_id` 去重）。
    pub fn load_events_for_date(&self, date: &str) -> Result<Vec<WritingInputEvent>> {
        let files: Vec<EventFile> = self
            .list_event_files()?
            .into_iter()
            .filter(|file| file.date == date)
            .collect();
        self.load_merged_files(files)
    }

    /// 读取全部来源分区的事件（按 `event_id` 去重）。
    pub fn load_all_events(&self) -> Result<Vec<WritingInputEvent>> {
        let files = self.list_event_files()?;
        self.load_merged_files(files)
    }

    /// 读取全部事件，用于证明状态初始化：只忽略末尾未写完的原始分区尾行。
    ///
    /// 完整行仍严格解析；归档段不可变，任何损坏都报错。
    fn load_events_for_proof_state(&self) -> Result<Vec<WritingInputEvent>> {
        let mut files = self.list_event_files()?;
        files.sort_by(|a, b| a.origin.cmp(&b.origin).then_with(|| a.date.cmp(&b.date)));
        let mut merged = MergeAccumulator::default();
        for file in &files {
            for event in self.parse_events_file_tolerant_tail(file)? {
                merged.ingest(file, event);
            }
        }
        if let Err(error) = self.append_conflicts(&merged.conflicts) {
            log::warn!("[writing_stats] failed to append event id conflicts: {error}");
        }
        Ok(merged.events)
    }

    /// 读取全部来源分区的已测量写作计时切片（按 `event_id` 去重）。
    pub fn load_all_segments(&self) -> Result<Vec<WritingActivitySegment>> {
        let files = self.list_session_files()?;
        self.load_merged_segments(files)
    }

    /// 读取业务日期 `[start_date, end_date]`（含两端）内的计时切片。
    ///
    /// 切片在写入时已按本地午夜切开，所以按切片的 `local_date` 过滤即可；
    /// 仍按 UTC 文件日期前后各扩一天，覆盖时区差异。
    pub fn load_segments_range(
        &self,
        start_date: &str,
        end_date: &str,
    ) -> Result<Vec<WritingActivitySegment>> {
        let start = calendar::parse_date(start_date)
            .map_err(|e| crate::Error::Other(format!("Invalid start date: {e}")))?;
        let end = calendar::parse_date(end_date)
            .map_err(|e| crate::Error::Other(format!("Invalid end date: {e}")))?;
        if start > end {
            return Ok(Vec::new());
        }
        let utc_start = start.pred_opt().unwrap_or(start);
        let utc_end = end.succ_opt().unwrap_or(end);

        let files: Vec<EventFile> = self
            .list_session_files()?
            .into_iter()
            .filter(|file| {
                NaiveDate::parse_from_str(&file.date, "%Y-%m-%d")
                    .map(|date| date >= utc_start && date <= utc_end)
                    .unwrap_or(false)
            })
            .collect();
        let mut segments = self.load_merged_segments(files)?;
        segments.retain(|segment| {
            let date = segment.business_date();
            !date.is_empty() && date.as_str() >= start_date && date.as_str() <= end_date
        });
        Ok(segments)
    }

    /// 读取指定作品的全部事件。
    pub fn load_events_for_project(&self, project_id: &str) -> Result<Vec<WritingInputEvent>> {
        let events = self.load_all_events()?;
        Ok(events
            .into_iter()
            .filter(|event| event.project_id == project_id)
            .collect())
    }

    /// 读取业务日期 `[start_date, end_date]`（含两端）的事件。
    pub fn load_events_range(
        &self,
        start_date: &str,
        end_date: &str,
    ) -> Result<Vec<WritingInputEvent>> {
        let start = calendar::parse_date(start_date)
            .map_err(|e| crate::Error::Other(format!("Invalid start date: {e}")))?;
        let end = calendar::parse_date(end_date)
            .map_err(|e| crate::Error::Other(format!("Invalid end date: {e}")))?;
        if start > end {
            return Ok(Vec::new());
        }
        // 事件的存储分区按 UTC 日期：本地日期会在 UTC 日期前后一天内浮动。
        let mut events = self.load_events_from_utc_partitions(
            start.pred_opt().unwrap_or(start),
            end.succ_opt().unwrap_or(end),
            None,
        )?;
        events.retain(|event| {
            let date = event.business_date();
            !date.is_empty() && date.as_str() >= start_date && date.as_str() <= end_date
        });
        Ok(events)
    }

    /// 读取发生时间在 `[start_ms, end_ms]`（含两端）的事件，按时间升序。
    pub fn load_events_in_window(
        &self,
        start_ms: i64,
        end_ms: i64,
    ) -> Result<Vec<WritingInputEvent>> {
        self.load_events_in_window_for_origin(start_ms, end_ms, None)
    }

    pub(crate) fn load_events_in_window_for_origin(
        &self,
        start_ms: i64,
        end_ms: i64,
        origin: Option<&str>,
    ) -> Result<Vec<WritingInputEvent>> {
        let start_date = chrono::DateTime::from_timestamp_millis(start_ms)
            .ok_or_else(|| crate::Error::Other("Invalid timestamp".to_string()))?
            .date_naive();
        let end_date = chrono::DateTime::from_timestamp_millis(end_ms)
            .ok_or_else(|| crate::Error::Other("Invalid timestamp".to_string()))?
            .date_naive();
        let mut events = self.load_events_from_utc_partitions(start_date, end_date, origin)?;
        events.retain(|event| event.timestamp_ms >= start_ms && event.timestamp_ms <= end_ms);
        events.sort_by_key(|event| event.timestamp_ms);
        Ok(events)
    }

    fn load_events_from_utc_partitions(
        &self,
        start: NaiveDate,
        end: NaiveDate,
        origin: Option<&str>,
    ) -> Result<Vec<WritingInputEvent>> {
        let files = self
            .list_event_files()?
            .into_iter()
            .filter(|file| {
                origin.is_none_or(|origin| file.origin == origin)
                    && NaiveDate::parse_from_str(&file.date, "%Y-%m-%d")
                        .is_ok_and(|date| date >= start && date <= end)
            })
            .collect();
        self.load_merged_files(files)
    }

    /// 把时间戳转换为存储分区使用的 UTC 日期。
    pub fn timestamp_to_date(&self, timestamp_ms: i64) -> Result<String> {
        calendar::utc_date_at(timestamp_ms)
    }

    /// 回放重查时跟踪事件以及目标章的检查点和连续性缺口。
    pub(crate) fn replay_storage_fingerprint(
        &self,
        chapter_id: &str,
        device_id: &str,
    ) -> Result<u64> {
        let mut paths: Vec<_> = self
            .list_event_files()?
            .into_iter()
            .map(|file| file.path)
            .collect();
        let devices = if device_id.is_empty() {
            checkpoint::list_proof_devices(&self.app_data_root, chapter_id)?
        } else {
            vec![device_id.to_owned()]
        };
        for device in devices {
            paths.push(checkpoint::checkpoint_path(
                &self.app_data_root,
                &device,
                chapter_id,
            ));
            paths.extend(checkpoint::continuity_gap_record_paths(
                &self.app_data_root,
                &device,
                chapter_id,
            )?);
        }
        paths.sort_unstable();
        let mut hash = 0xcbf29ce484222325u64;
        for path in paths {
            let metadata = match fs::metadata(&path) {
                Ok(metadata) => metadata,
                // An atomic replace, archive rotation, or delete may race enumeration.
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                Err(error) => return Err(error.into()),
            };
            let modified = metadata
                .modified()
                .ok()
                .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |duration| {
                    u64::try_from(duration.as_nanos()).unwrap_or(u64::MAX)
                });
            for byte in path
                .to_string_lossy()
                .as_bytes()
                .iter()
                .copied()
                .chain(metadata.len().to_le_bytes())
                .chain(modified.to_le_bytes())
            {
                hash ^= u64::from(byte);
                hash = hash.wrapping_mul(0x100000001b3);
            }
        }
        Ok(hash)
    }

    /// 扫描事件库里的全部 `<origin>/<date>.events.jsonl` 文件。
    fn list_event_files(&self) -> Result<Vec<EventFile>> {
        let root = self.events_root();
        if !root.is_dir() {
            return Ok(Vec::new());
        }
        let mut files = Vec::new();
        for origin in list_origin_dirs(&root)? {
            files.extend(list_origin_files(&root, &origin, ".events.jsonl")?);
            files.extend(list_archive_files(&root, &origin)?);
        }
        Ok(files)
    }

    /// 扫描事件库里的全部 `<origin>/<date>.sessions.jsonl` 文件。
    fn list_session_files(&self) -> Result<Vec<EventFile>> {
        let root = self.events_root();
        if !root.is_dir() {
            return Ok(Vec::new());
        }
        let mut files = Vec::new();
        for origin in list_origin_dirs(&root)? {
            files.extend(list_origin_files(&root, &origin, ".sessions.jsonl")?);
        }
        Ok(files)
    }

    /// 严格读取单个事件文件（任何一行解析失败都报错）。
    /// 初始化专用：原始分区末尾未写完的行忽略；其余严格解析。
    fn parse_events_file_tolerant_tail(&self, file: &EventFile) -> Result<Vec<WritingInputEvent>> {
        let handle = File::open(&file.path)?;
        let mut reader: Box<dyn BufRead> = if file.compressed {
            Box::new(BufReader::new(
                zstd::stream::read::Decoder::new(handle).map_err(|error| {
                    crate::Error::Other(format!(
                        "Open proof archive stats/events/{}/proof/archive/{}.events.jsonl.zst: {}",
                        file.origin, file.date, error
                    ))
                })?,
            ))
        } else {
            Box::new(BufReader::new(handle))
        };
        let mut events = Vec::new();
        let mut buffer: Vec<u8> = Vec::new();
        let mut line_number = 0usize;
        loop {
            buffer.clear();
            let read = reader.read_until(b'\n', &mut buffer)?;
            if read == 0 {
                break;
            }
            line_number += 1;
            let complete = buffer.last() == Some(&b'\n');
            let raw: &[u8] = if complete {
                &buffer[..buffer.len() - 1]
            } else {
                &buffer[..]
            };
            if raw.iter().all(|byte| byte.is_ascii_whitespace()) {
                continue;
            }
            match serde_json::from_slice::<WritingInputEvent>(raw) {
                Ok(event) => events.push(event),
                Err(_) if !complete && !file.compressed => {
                    // 未写完的尾行不是完整事件；保留原始字节，等追加路径
                    // 用确定事件序列化行证明后再截断。
                }
                Err(error) => {
                    return Err(crate::Error::Other(format!(
                        "Corrupt event at {}:{}: {error}",
                        file.path.display(),
                        line_number
                    )))
                }
            }
        }
        Ok(events)
    }

    fn parse_events_file(&self, file: &EventFile) -> Result<Vec<WritingInputEvent>> {
        let handle = File::open(&file.path)?;
        let reader: Box<dyn BufRead> = if file.compressed {
            Box::new(BufReader::new(
                zstd::stream::read::Decoder::new(handle).map_err(|error| {
                    crate::Error::Other(format!(
                        "Open proof archive stats/events/{}/proof/archive/{}.events.jsonl.zst: {}",
                        file.origin, file.date, error
                    ))
                })?,
            ))
        } else {
            Box::new(BufReader::new(handle))
        };
        let mut events = Vec::new();
        for (idx, line) in reader.lines().enumerate() {
            let line = line?;
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let event: WritingInputEvent = serde_json::from_str(trimmed).map_err(|e| {
                crate::Error::Other(format!(
                    "Corrupt event at stats/events/{}/{}.events.jsonl:{}: {}",
                    file.origin,
                    file.date,
                    idx + 1,
                    e
                ))
            })?;
            events.push(event);
        }
        Ok(events)
    }

    /// 合并多个分区的事件并按 `event_id` 去重。
    ///
    /// 选择顺序与本机身份无关（来源设备 ID、UTC 日期），两台设备拿到相同
    /// 文件集合时对同 ID 冲突会保留同一条事实，聚合结果一致。跨分区重复
    /// 写一次性冲突诊断，不在每次读取时重复追加。
    fn load_merged_files(&self, mut files: Vec<EventFile>) -> Result<Vec<WritingInputEvent>> {
        files.sort_by(|a, b| a.origin.cmp(&b.origin).then_with(|| a.date.cmp(&b.date)));

        let mut merged = MergeAccumulator::default();
        for file in &files {
            for event in self.parse_events_file(file)? {
                merged.ingest(file, event);
            }
        }

        if let Err(e) = self.append_conflicts(&merged.conflicts) {
            log::warn!("[writing_stats] failed to append event id conflicts: {e}");
        }
        Ok(merged.events)
    }

    /// 把跨分区重复 `event_id` 的结构化事实追加到本机诊断日志（best-effort）。
    ///
    /// 先读出日志里已记录过的 `event_id`，同一次冲突只写一次，避免统计查询
    /// 越频繁日志越大。
    fn append_conflicts(&self, conflicts: &[EventIdConflict]) -> Result<()> {
        if conflicts.is_empty() {
            return Ok(());
        }
        let dir = self.app_data_root.join("app-meta/stats");
        fs::create_dir_all(&dir)?;
        let path = dir.join("event_conflicts.local.jsonl");
        let logged = load_logged_conflict_ids(&path)?;

        let mut batch_seen: HashSet<&str> = HashSet::new();
        let mut lines = Vec::new();
        for conflict in conflicts {
            let event_id = conflict.event_id.as_str();
            if event_id.is_empty() || logged.contains(event_id) || !batch_seen.insert(event_id) {
                continue;
            }
            lines.push(serde_json::to_string(conflict)?);
        }
        jsonl::append_jsonl_lines(&path, &lines)
    }

    /// 严格读取单个计时切片文件（任何一行解析失败都报错）。
    fn parse_session_file(&self, file: &EventFile) -> Result<Vec<WritingActivitySegment>> {
        let handle = File::open(&file.path)?;
        let reader = BufReader::new(handle);
        let mut segments = Vec::new();
        for (idx, line) in reader.lines().enumerate() {
            let line = line?;
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let segment: WritingActivitySegment = serde_json::from_str(trimmed).map_err(|e| {
                crate::Error::Other(format!(
                    "Corrupt writing activity segment at {}:{}: {}",
                    file.path.display(),
                    idx + 1,
                    e
                ))
            })?;
            segments.push(segment);
        }
        Ok(segments)
    }

    /// 合并多个分区的计时切片并按 `event_id` 去重。
    fn load_merged_segments(
        &self,
        mut files: Vec<EventFile>,
    ) -> Result<Vec<WritingActivitySegment>> {
        files.sort_by(|a, b| a.origin.cmp(&b.origin).then_with(|| a.date.cmp(&b.date)));
        let mut seen: HashSet<String> = HashSet::new();
        let mut merged = Vec::new();
        for file in &files {
            for segment in self.parse_session_file(file)? {
                if segment.event_id.is_empty() || seen.insert(segment.event_id.clone()) {
                    merged.push(segment);
                }
            }
        }
        Ok(merged)
    }
}

/// 去重合并的中间状态：保留每个 `event_id` 的首次出现，记录跨分区重复。
#[derive(Default)]
struct MergeAccumulator {
    seen: HashMap<String, String>,
    events: Vec<WritingInputEvent>,
    conflicts: Vec<EventIdConflict>,
}

impl MergeAccumulator {
    fn ingest(&mut self, file: &EventFile, event: WritingInputEvent) {
        if event.event_id.is_empty() {
            self.events.push(event);
            return;
        }
        match self.seen.get(&event.event_id) {
            Some(kept_origin) => {
                if kept_origin != &file.origin {
                    self.conflicts.push(EventIdConflict {
                        event_id: event.event_id.clone(),
                        kept_origin_device_id: kept_origin.clone(),
                        dropped_origin_device_id: file.origin.clone(),
                        dropped_file: format!(
                            "stats/events/{}/{}.events.jsonl",
                            file.origin, file.date
                        ),
                        detected_at_ms: chrono::Utc::now().timestamp_millis(),
                    });
                }
            }
            None => {
                self.seen
                    .insert(event.event_id.clone(), file.origin.clone());
                self.events.push(event);
            }
        }
    }
}

/// 事件根目录下合法的来源设备分区名（按名称排序）。
fn list_origin_dirs(root: &Path) -> Result<Vec<String>> {
    let mut origins: Vec<String> = Vec::new();
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        if !entry.file_type()?.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if validate_device_segment(&name) {
            origins.push(name);
        }
    }
    origins.sort();
    Ok(origins)
}

/// 单个来源分区内合法的 `<date><suffix>` 文件（按日期升序）。
fn list_origin_files(root: &Path, origin: &str, suffix: &str) -> Result<Vec<EventFile>> {
    let dir = root.join(origin);
    let mut dates: Vec<(String, PathBuf)> = Vec::new();
    for entry in fs::read_dir(&dir)? {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(date) = name.strip_suffix(suffix) else {
            continue;
        };
        if NaiveDate::parse_from_str(date, "%Y-%m-%d").is_err() {
            continue;
        }
        dates.push((date.to_string(), entry.path()));
    }
    dates.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(dates
        .into_iter()
        .map(|(date, path)| EventFile {
            origin: origin.to_string(),
            date,
            path,
            compressed: false,
        })
        .collect())
}

/// 列出 `proof/archive/<date>.events.jsonl.zst` 封口段（按日期升序）。
fn list_archive_files(root: &Path, origin: &str) -> Result<Vec<EventFile>> {
    let dir = root.join(origin).join("proof/archive");
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut dates: Vec<(String, PathBuf)> = Vec::new();
    for entry in fs::read_dir(&dir)? {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(date) = name.strip_suffix(".events.jsonl.zst") else {
            continue;
        };
        if NaiveDate::parse_from_str(date, "%Y-%m-%d").is_err() {
            continue;
        }
        dates.push((date.to_string(), entry.path()));
    }
    dates.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(dates
        .into_iter()
        .map(|(date, path)| EventFile {
            origin: origin.to_string(),
            date,
            path,
            compressed: true,
        })
        .collect())
}

/// 设备标识必须是单个安全路径 segment。
fn validate_device_segment(id: &str) -> bool {
    !id.is_empty() && id != "." && id != ".." && !id.contains('/') && !id.contains('\\')
}

/// 读出冲突诊断日志里已经记录过的 `event_id`（best-effort，坏行跳过）。
fn load_logged_conflict_ids(path: &Path) -> Result<HashSet<String>> {
    let mut ids = HashSet::new();
    if !path.is_file() {
        return Ok(ids);
    }
    let handle = File::open(path)?;
    for line in BufReader::new(handle).lines() {
        let Ok(line) = line else {
            continue;
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(value) = serde_json::from_str::<serde_json::Value>(trimmed) else {
            continue;
        };
        let Some(id) = value.get("event_id").and_then(|value| value.as_str()) else {
            continue;
        };
        if !id.is_empty() {
            ids.insert(id.to_string());
        }
    }
    Ok(ids)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::writing_stats::{EventSource, Platform};
    use std::fs::OpenOptions;
    use std::io::Write;
    use tempfile::TempDir;

    fn create_mock_store() -> (TempDir, StatsStore) {
        let tmp = tempfile::tempdir().unwrap();
        crate::settings::ensure_device_info(tmp.path(), "", "", Some("device_1")).unwrap();
        let store = StatsStore::new(tmp.path());
        (tmp, store)
    }

    fn create_mock_event() -> WritingInputEvent {
        WritingInputEvent::new(
            "device_1",
            Platform::Desktop,
            "desktop",
            "proj_1",
            "vol_1",
            "ch_1",
            EventSource::HumanTyped,
            10,
            0,
            0,
            0,
            0,
            "session_1",
        )
    }

    #[test]
    fn test_record_event_direct_append() {
        let (tmp, store) = create_mock_store();
        let event = create_mock_event();
        let date = store.timestamp_to_date(event.timestamp_ms).unwrap();
        store.record_event(event).unwrap();

        let path = tmp
            .path()
            .join("stats/events/device_1")
            .join(format!("{date}.events.jsonl"));
        assert!(path.exists());
        let events = store.load_events_for_date(&date).unwrap();
        assert_eq!(events.len(), 1);
    }

    #[test]
    fn test_record_event_multiple() {
        let (_tmp, store) = create_mock_store();
        store.record_event(create_mock_event()).unwrap();
        let other = {
            let mut event = create_mock_event();
            event.event_id = "event-2".to_string();
            event
        };
        store.record_event(other).unwrap();
        assert_eq!(store.load_all_events().unwrap().len(), 2);
    }

    #[test]
    fn test_load_events_for_date_corrupt_line() {
        let (tmp, store) = create_mock_store();
        let event = create_mock_event();
        let date = store.timestamp_to_date(event.timestamp_ms).unwrap();
        store.record_event(event).unwrap();

        let path = tmp
            .path()
            .join("stats/events/device_1")
            .join(format!("{date}.events.jsonl"));
        let mut file = OpenOptions::new().append(true).open(&path).unwrap();
        writeln!(file, "{{\"bad\":}}").unwrap();

        let err = store.load_events_for_date(&date).unwrap_err();
        assert!(err.to_string().contains("Corrupt event at stats/events/"));
    }

    #[test]
    fn test_list_event_origins() {
        let (_tmp, store) = create_mock_store();
        store.record_event(create_mock_event()).unwrap();
        assert_eq!(store.list_event_origins().unwrap(), vec!["device_1"]);
    }

    #[test]
    fn test_record_events_dedup_by_event_id() {
        let (_tmp, store) = create_mock_store();
        let mut event = create_mock_event();
        event.event_id = "evt-1".to_string();

        store.record_event(event.clone()).unwrap();
        store.record_event(event.clone()).unwrap();
        store.record_event(event.clone()).unwrap();
        assert_eq!(store.load_all_events().unwrap().len(), 1);

        // 冷缓存（模拟重启）后再次写入仍不会重复。
        let cold = StatsStore::new(&store.app_data_root);
        cold.record_event(event).unwrap();
        assert_eq!(cold.load_all_events().unwrap().len(), 1);
    }

    #[test]
    fn test_record_events_resend_keeps_original_storage_date() {
        let (tmp, store) = create_mock_store();
        let yesterday_ms = chrono::Utc::now().timestamp_millis() - 86_400_000;
        let mut event = create_mock_event();
        event.event_id = "old-event-id".to_string();
        event.timestamp_ms = yesterday_ms;
        event.local_date = String::new();

        let yesterday = store.timestamp_to_date(yesterday_ms).unwrap();
        let today = store
            .timestamp_to_date(chrono::Utc::now().timestamp_millis())
            .unwrap();

        store.record_event(event.clone()).unwrap();
        store.record_event(event).unwrap();

        // 新契约：已关闭的业务日以 zstd 归档段持久化，明文 .events.jsonl 只在
        // 当天开放；重发旧事件必须落在其原始归档日，不能漂移到今天。
        let yesterday_archive = tmp
            .path()
            .join(checkpoint::archive_relative_path("device_1", &yesterday));
        assert!(yesterday_archive.exists());
        assert!(!tmp
            .path()
            .join("stats/events/device_1")
            .join(format!("{today}.events.jsonl"))
            .exists());
        assert_eq!(store.load_events_for_date(&yesterday).unwrap().len(), 1);
    }

    #[test]
    fn test_record_events_counts_only_new_writes() {
        let (_tmp, store) = create_mock_store();
        let first = create_mock_event();
        assert_eq!(store.record_events(vec![first.clone()]).unwrap(), 1);

        let mut fresh = create_mock_event();
        fresh.event_id = "event-new".to_string();
        assert_eq!(store.record_events(vec![first, fresh]).unwrap(), 1);
    }

    #[test]
    fn test_record_events_reports_corrupt_history_lines() {
        let (tmp, store) = create_mock_store();
        let event = create_mock_event();
        let date = store.timestamp_to_date(event.timestamp_ms).unwrap();
        let dir = tmp.path().join("stats/events/device_1");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!("{date}.events.jsonl"));
        fs::write(&path, "{\"bad\":}\n").unwrap();

        let mut fresh = create_mock_event();
        fresh.event_id = "event-after-corrupt".to_string();
        // 写入路径不得把读取/解析失败当成“没有历史”继续追加；错误带路径与行号，
        // 原文件保持原样，修好历史后再重试仍能落盘。
        let error = store.record_events(vec![fresh.clone()]).unwrap_err();
        assert!(
            error.to_string().contains(&path.display().to_string()),
            "{error}"
        );
        assert!(error.to_string().contains("line 1"), "{error}");
        assert_eq!(fs::read_to_string(&path).unwrap(), "{\"bad\":}\n");

        fs::write(&path, "").unwrap();
        assert_eq!(store.record_events(vec![fresh]).unwrap(), 1);
        assert!(fs::read_to_string(&path)
            .unwrap()
            .contains("event-after-corrupt"));
    }

    #[test]
    fn test_cross_partition_dedup_uses_deterministic_order_and_logs_conflict_once() {
        let (tmp, store) = create_mock_store();
        let dir = tmp.path().join("stats/events");
        let date = "2024-05-01";

        let mut remote_event = create_mock_event();
        remote_event.event_id = "shared-event".to_string();
        remote_event.timestamp_ms = 1_714_550_400_000;
        remote_event.local_date = String::new();
        remote_event.device_id = "device-remote".to_string();
        remote_event.inserted_chars = 30;

        let mut local_event = remote_event.clone();
        local_event.device_id = "device_1".to_string();
        local_event.inserted_chars = 20;

        let remote_dir = dir.join("device-remote");
        fs::create_dir_all(&remote_dir).unwrap();
        fs::write(
            remote_dir.join(format!("{date}.events.jsonl")),
            format!("{}\n", serde_json::to_string(&remote_event).unwrap()),
        )
        .unwrap();
        let local_dir = dir.join("device_1");
        fs::create_dir_all(&local_dir).unwrap();
        fs::write(
            local_dir.join(format!("{date}.events.jsonl")),
            format!("{}\n", serde_json::to_string(&local_event).unwrap()),
        )
        .unwrap();

        let events = store.load_events_for_date(date).unwrap();
        assert_eq!(events.len(), 1);
        // 与本机身份无关的确定性顺序：origin 字典序在前的分区胜出。
        // "device-remote" < "device_1"，两台设备读到同一份同步输入必得同一结果。
        assert_eq!(events[0].inserted_chars, 30);
        assert_eq!(events[0].device_id, "device-remote");

        // 同一冲突只在首次发现时写一次诊断日志，重复读取不追加。
        let again = store.load_events_for_date(date).unwrap();
        assert_eq!(again.len(), 1);
        let log = fs::read_to_string(
            tmp.path()
                .join("app-meta/stats/event_conflicts.local.jsonl"),
        )
        .unwrap();
        assert!(log.contains("shared-event"));
        assert!(log.contains("device-remote"));
        assert_eq!(log.lines().count(), 1);
    }

    #[test]
    fn test_write_failure_does_not_mark_event_written_so_retry_persists() {
        let (tmp, store) = create_mock_store();
        let mut event = create_mock_event();
        event.event_id = "retry-event".to_string();
        let date = store.timestamp_to_date(event.timestamp_ms).unwrap();
        let partition = tmp.path().join("stats/events/device_1");
        fs::create_dir_all(&partition).unwrap();
        // 在目标文件路径上放一个目录，强制追加打开失败。
        let blocked_path = partition.join(format!("{date}.events.jsonl"));
        fs::create_dir_all(&blocked_path).unwrap();

        assert!(store.record_event(event.clone()).is_err());

        // 障碍移除后原样重发：必须真正落盘，且不重复计数。
        fs::remove_dir(&blocked_path).unwrap();
        store.record_event(event.clone()).unwrap();
        store.record_event(event).unwrap();
        let events = store.load_events_for_date(&date).unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].event_id, "retry-event");
    }

    #[test]
    fn test_load_origin_device_id_without_device_info_is_none() {
        let tmp = tempfile::tempdir().unwrap();
        let store = StatsStore::new(tmp.path());
        assert!(store.load_origin_device_id().is_none());
        assert!(store.list_event_origins().unwrap().is_empty());
        assert!(store.load_all_events().unwrap().is_empty());
        assert!(!tmp.path().join("device").exists());
    }

    #[test]
    fn test_resolve_origin_device_id_creates_device_info() {
        let tmp = tempfile::tempdir().unwrap();
        let store = StatsStore::new(tmp.path());
        let origin = store.resolve_origin_device_id().unwrap();
        assert!(!origin.is_empty());
        assert!(tmp.path().join("device/current_device.json").exists());
    }
}
