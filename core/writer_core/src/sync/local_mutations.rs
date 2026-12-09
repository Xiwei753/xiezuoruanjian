//! 本地对象变更事实账本。
//!
//! 成功的 Core 写事务在对象真正落盘后，把本次写过的同步对象记录到
//! `<sync_root>/app-meta/sync/local-mutations.jsonl`。这份账本是本机事实，
//! 不参与同步：同步清单投影用它取得真实的提交时间、设备身份和对象身份，
//! 不再依赖文件 mtime 猜测“这次修改是谁、什么时候写的”。
//!
//! 账本按 `path` 取最后一条记录：同一对象连续编辑在同步版本上聚合为最终
//! 内容，但每次事务的贡献事件仍由统计事件流独立保存。

use std::collections::{BTreeMap, HashMap};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::sync::types::{AppDataGroup, SyncScope};
use crate::sync::SyncService;

pub(crate) const LOCAL_MUTATIONS_PATH: &str = "app-meta/sync/local-mutations.jsonl";
/// 序号高水位：`seq` 只能单调递增，压缩/归档/重启都不得回退。
const MUTATION_SEQ_PATH: &str = "app-meta/sync/mutation-seq.json";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct MutationSeqState {
    /// 已分配过的最大序号；下一次分配从 `+1` 开始。
    #[serde(default)]
    high_watermark: u64,
    /// 当前对象最新事实的增量索引（Issue #1069）：append 只按 path 查这里，
    /// 不再每次重读整份历史账本。旧文件没有该字段时按账本一次性重建。
    #[serde(default)]
    latest: BTreeMap<String, LatestMutationFact>,
    /// 建立索引时账本的字节长度；与当前文件长度不一致说明账本被压缩、
    /// 归档或上次 append 后索引尚未保存，需要重新扫描一次。
    #[serde(default)]
    ledger_len: u64,
}

/// 增量索引里一条对象的最后事实，只保留判重/时序比较需要的字段。
#[derive(Debug, Clone, Serialize, Deserialize)]
struct LatestMutationFact {
    op: String,
    #[serde(default)]
    content_hash: String,
    #[serde(default)]
    object_revision: Option<u64>,
    updated_at_ms: i64,
    #[serde(default)]
    deleted_at_ms: Option<i64>,
}

impl LatestMutationFact {
    fn from_record(record: &LocalMutationRecord) -> Self {
        Self {
            op: record.op.clone(),
            content_hash: record.content_hash.clone(),
            object_revision: record.object_revision,
            updated_at_ms: record.updated_at_ms,
            deleted_at_ms: record.deleted_at_ms,
        }
    }

    fn business_time_ms(&self) -> i64 {
        self.deleted_at_ms.unwrap_or(self.updated_at_ms)
    }
}

fn seq_state_path(sync_root: &Path) -> PathBuf {
    sync_root.join(MUTATION_SEQ_PATH)
}

fn load_seq_state(sync_root: &Path) -> crate::error::Result<MutationSeqState> {
    let path = seq_state_path(sync_root);
    match fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str(&text).map_err(|error| {
            crate::Error::Io(std::io::Error::other(format!(
                "[sync] mutation seq state corrupt at {}: {error}",
                path.display()
            )))
        }),
        // 从未分配过序号是正常状态；其它读错误必须上报，不能当成 0。
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            Ok(MutationSeqState::default())
        }
        Err(error) => Err(crate::Error::Io(std::io::Error::other(format!(
            "[sync] mutation seq state unreadable at {}: {error}",
            path.display()
        )))),
    }
}

fn save_seq_state(sync_root: &Path, state: &MutationSeqState) -> crate::error::Result<()> {
    let path = seq_state_path(sync_root);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let text = serde_json::to_string(state)?;
    crate::storage::atomic_write_string(&path, &text)
}

fn build_latest_index(records: &[LocalMutationRecord]) -> BTreeMap<String, LatestMutationFact> {
    let mut latest = BTreeMap::new();
    for record in records {
        latest.insert(record.path.clone(), LatestMutationFact::from_record(record));
    }
    latest
}

/// 读取带最新事实索引的序号状态。
///
/// 正常会话只读 `mutation-seq.json`；只有旧文件没有索引、或账本长度与索引
/// 记录不一致（旧版迁移、外部压缩、append 后崩溃）时才扫描一次账本重建。
fn load_indexed_state(sync_root: &Path) -> crate::error::Result<MutationSeqState> {
    let mut state = load_seq_state(sync_root)?;
    let ledger_len = fs::metadata(ledger_path(sync_root))
        .map(|meta| meta.len())
        .unwrap_or(0);
    let needs_rebuild = if ledger_len == 0 {
        // 账本为空：索引也必须为空，避免残留已不存在的事实。
        !state.latest.is_empty()
    } else {
        state.latest.is_empty() || state.ledger_len != ledger_len
    };
    if needs_rebuild {
        let records = load_records(sync_root)?;
        let ledger_max = records.iter().map(|record| record.seq).max().unwrap_or(0);
        state.latest = build_latest_index(&records);
        state.ledger_len = ledger_len;
        // 旧账本没有 seq-state 时，索引重建同时把高水位抬到账本最大值，
        // 防止下一次分配覆盖已存在序号。
        state.high_watermark = state
            .high_watermark
            .max(ledger_max)
            .max(confirmed_watermark(sync_root));
        save_seq_state(sync_root, &state)?;
    }
    Ok(state)
}

/// 所有 target 状态里已确认过的最大序号。
///
/// 迁移旧账本、或账本被压缩/归档后重新开始时，新序号必须大于任何已确认序号，
/// 否则同一路径的新事实会被误判为"已确认"。
fn confirmed_watermark(sync_root: &Path) -> u64 {
    fn watermark_of(path: &Path) -> u64 {
        let Ok(text) = fs::read_to_string(path) else {
            return 0;
        };
        let Ok(state) = serde_json::from_str::<crate::sync::types::SyncState>(&text) else {
            return 0;
        };
        state
            .confirmed_mutation_seq
            .values()
            .copied()
            .max()
            .unwrap_or(0)
    }
    let mut highest = 0u64;
    for candidate in [
        sync_root.join("app-meta/sync/state.local.json"),
        sync_root.join("app-meta/sync/sync_state.json"),
    ] {
        highest = highest.max(watermark_of(&candidate));
    }
    if let Ok(entries) = fs::read_dir(sync_root.join("app-meta/sync/groups")) {
        for entry in entries.flatten() {
            let path = entry.path().join("state.local.json");
            highest = highest.max(watermark_of(&path));
        }
    }
    highest
}

/// 预留 count 个序号并**先持久化高水位**，再交给调用方使用。
///
/// Issue #1069：正常会话只读持久高水位 + 增量索引，不再每次全量重读历史账本；
/// 旧账本/索引缺失由 [`load_indexed_state`] 一次性重建。
fn reserve_sequences(sync_root: &Path, count: usize) -> crate::error::Result<Vec<u64>> {
    if count == 0 {
        return Ok(Vec::new());
    }
    let mut state = load_indexed_state(sync_root)?;
    reserve_sequences_from_state(sync_root, &mut state, count)
}

/// 在已加载并校验过的索引状态上预留序号；调用方负责随后把索引更新写回。
fn reserve_sequences_from_state(
    sync_root: &Path,
    state: &mut MutationSeqState,
    count: usize,
) -> crate::error::Result<Vec<u64>> {
    let count = u64::try_from(count).unwrap_or(u64::MAX);
    let floor = confirmed_watermark(sync_root);
    let start = state.high_watermark.max(floor) + 1;
    state.high_watermark = start.saturating_add(count).saturating_sub(1);
    save_seq_state(sync_root, state)?;
    Ok((start..=state.high_watermark).collect())
}

/// 账本的写入串行化：Append/Ack/压缩都在同一把工作区写锁内完成。
///
/// 业务事务本身已经持有工作区写锁时，这里复用它（同一根，嵌套获取是空操作），
/// 保证"确认"和并发 append 不会落在两把不同的锁上；没有外层事务时才用账本
/// 自己的同步根取锁。拿不到锁一律失败，不降级写（复审 #3）。
fn ledger_write_lock(sync_root: &Path) -> crate::error::Result<crate::storage::WorkspaceWriteLock> {
    let root = crate::storage::WorkspaceWriteLock::current_root()
        .unwrap_or_else(|| sync_root.to_path_buf());
    crate::storage::WorkspaceWriteLock::acquire(&root)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct LocalMutationRecord {
    #[serde(default = "schema_version")]
    pub schema_version: u32,
    pub transaction_id: String,
    /// 该记录所属同步根的绝对路径；仅用于崩溃恢复时定位账本。
    pub sync_root: String,
    /// 相对同步根的规范化路径。
    pub path: String,
    #[serde(default)]
    pub object_type: Option<String>,
    #[serde(default)]
    pub object_id: Option<String>,
    /// `upsert` 或 `delete`。
    pub op: String,
    #[serde(default)]
    pub base_hash: Option<String>,
    #[serde(default)]
    pub content_hash: String,
    pub updated_at_ms: i64,
    #[serde(default)]
    pub deleted_at_ms: Option<i64>,
    pub device_id: String,
    #[serde(default)]
    pub object_revision: Option<u64>,
    /// 该事实在账本内的单调序号；推送成功后按序号确认并压缩历史前缀。
    #[serde(default)]
    pub seq: u64,
}

fn schema_version() -> u32 {
    1
}

impl LocalMutationRecord {
    pub(crate) fn is_upsert(&self) -> bool {
        self.op == "upsert"
    }

    pub(crate) fn is_delete(&self) -> bool {
        self.op == "delete"
    }
}

pub(crate) fn ledger_path(sync_root: &Path) -> PathBuf {
    sync_root.join(LOCAL_MUTATIONS_PATH)
}

/// 按行读取账本事实。
///
/// 账本现在是增量调度的唯一依据：损坏行不能再被静默跳过，否则那条业务事实
/// 会永久漏同步。损坏由 [`repair_corrupt_ledger`] 显式归档并重建基线，
/// 这里只负责如实报错（Issue #1065 复审 #4）。
pub(crate) fn load_records(sync_root: &Path) -> crate::error::Result<Vec<LocalMutationRecord>> {
    let path = ledger_path(sync_root);
    let content = match fs::read_to_string(&path) {
        Ok(content) => content,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.into()),
    };
    let mut records = Vec::new();
    for (line_index, line) in content.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let record = serde_json::from_str::<LocalMutationRecord>(line).map_err(|error| {
            crate::Error::Other(format!(
                "local mutation ledger corrupt at line {}: {error}",
                line_index + 1
            ))
        })?;
        records.push(record);
    }
    Ok(records)
}

/// 旧版账本（没有序号的事实）迁移：按文件顺序补齐 1..n 并原子重写。
///
/// 序号是确认与压缩的唯一依据；seq==0 的事实无法被推送回执确认，会永久留在
/// 待同步集合里。迁移只在检测到 0 时发生一次。
fn ensure_sequences(
    sync_root: &Path,
    records: &mut [LocalMutationRecord],
) -> crate::error::Result<bool> {
    let unnumbered = records.iter().filter(|record| record.seq == 0).count();
    if unnumbered == 0 {
        return Ok(false);
    }
    // 旧账本补号必须从持久高水位往上发，不能从 1 重排：已有确认水位属于
    // `confirmed_mutation_seq`，重排会把新事实落进已确认区间被误判为已同步。
    let mut reserved = reserve_sequences(sync_root, unnumbered)?.into_iter();
    for record in records.iter_mut().filter(|record| record.seq == 0) {
        if let Some(seq) = reserved.next() {
            // 按文件出现顺序取升序序号，保证"后写入的更大"。
            record.seq = seq;
        }
    }
    let mut output = String::new();
    for record in records.iter() {
        output.push_str(&serde_json::to_string(record)?);
        output.push('\n');
    }
    crate::storage::atomic_write_string(&ledger_path(sync_root), &output)?;
    log::info!("[sync] local mutation ledger migrated to sequential seq");
    Ok(true)
}

/// 账本写出中断/被外部改写后的恢复：归档损坏文件，按空账本重建。
///
/// 账本只是调度索引，不是业务事实来源：归档后 target 会走一次完整核对
/// （见 `version_snapshot` 的 `ledger_corrupt` 不 eligible），由真实磁盘内容
/// 建立新基线。返回是否发生了重建。
pub(crate) fn repair_corrupt_ledger(sync_root: &Path) -> crate::error::Result<bool> {
    let path = ledger_path(sync_root);
    // 区分"还没有账本"和"账本坏了"：前者不需要恢复责任，后者必须在归档之前
    // 先持久化恢复责任，避免归档成功后崩溃导致责任丢失（复审 #7213234617 第 3 项）。
    if !path.exists() {
        return Ok(false);
    }
    match load_records(sync_root) {
        Ok(_) => return Ok(false),
        Err(crate::Error::Io(error)) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(false)
        }
        Err(error) => {
            // 读不出来就无法证明账本健康：先登记恢复责任，再决定是否归档。
            mark_recovery_pending(sync_root, &format!("ledger-unreadable: {error}"));
        }
    }
    if path.exists() {
        let archived =
            path.with_extension(format!("corrupt-{}.jsonl", chrono::Utc::now().timestamp()));
        // 归档失败必须保留原文件并如实报错：删掉损坏账本会同时丢掉唯一能把
        // 重建基线关联到历史事实的线索。
        fs::rename(&path, &archived).map_err(|error| {
            crate::Error::Other(format!(
                "cannot archive corrupt local mutation ledger {}: {error}",
                path.display()
            ))
        })?;
        log::warn!(
            "[sync] local mutation ledger corrupt; archived to {} and rebuilt",
            archived.display()
        );
    }
    Ok(true)
}

/// 恢复未完成的持久标记：目标在下一轮必须完整核对，不能走无变化快速路径。
const RECOVERY_PENDING_PATH: &str = "app-meta/sync/recovery-pending.json";

/// 记录"这个同步根还有未完成的恢复"（投影/确认重放失败）。
pub(crate) fn mark_recovery_pending(sync_root: &Path, reason: &str) {
    let path = sync_root.join(RECOVERY_PENDING_PATH);
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let payload = serde_json::json!({
        "reason": reason,
        "generation": chrono::Utc::now().timestamp_millis(),
    });
    if let Err(error) = crate::storage::atomic_write_string(&path, &payload.to_string()) {
        log::warn!(
            "[sync] cannot persist recovery-pending marker at {}: {error}",
            path.display()
        );
    }
}

/// 清除恢复标记（本轮所有重放都成功）。
pub(crate) fn clear_recovery_pending(sync_root: &Path) {
    let path = sync_root.join(RECOVERY_PENDING_PATH);
    match fs::remove_file(&path) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => log::warn!(
            "[sync] cannot clear recovery-pending marker at {}: {error}",
            path.display()
        ),
    }
}

/// 当前恢复责任的代次；没有责任时返回 `None`。
///
/// 恢复开始时记下代次，全部结算成功后只在代次未变时清除：中途又产生新的
/// 责任时保留标记，下一轮继续。
pub(crate) fn recovery_pending_generation(sync_root: &Path) -> Option<i64> {
    let path = sync_root.join(RECOVERY_PENDING_PATH);
    let text = fs::read_to_string(path).ok()?;
    serde_json::from_str::<serde_json::Value>(&text)
        .ok()?
        .get("generation")?
        .as_i64()
}

/// 仅在代次未变时清除恢复标记。
pub(crate) fn clear_recovery_pending_if_generation(sync_root: &Path, generation: Option<i64>) {
    if generation.is_some() && recovery_pending_generation(sync_root) == generation {
        clear_recovery_pending(sync_root);
    }
}

/// 是否存在未完成的恢复；有则 target 不可增量。
pub(crate) fn recovery_pending(sync_root: &Path) -> bool {
    sync_root.join(RECOVERY_PENDING_PATH).exists()
}

/// 是否需要一次显式账本恢复（旧账本还没补序号/高水位）。
///
/// 只做两次 stat，供同步入口在空闲轮快速判定，不必读取整份账本。
pub(crate) fn needs_ledger_recovery(sync_root: &Path) -> bool {
    ledger_path(sync_root).exists() && !seq_state_path(sync_root).exists()
}

/// 显式恢复入口：归档损坏账本、补齐旧账本序号。
///
/// 只在同步入口（任何 fast path / target 过滤之前）调用，并且持账本写锁；
/// 普通读取查询一律不做恢复。返回是否发生了重建，调用方据此把相关 target
/// 当作"需要完整核对"。
pub(crate) fn recover_ledger(sync_root: &Path) -> crate::error::Result<bool> {
    let _lock = ledger_write_lock(sync_root)?;
    let rebuilt = repair_corrupt_ledger(sync_root)?;
    let mut records = load_records(sync_root)?;
    ensure_sequences(sync_root, &mut records)?;
    Ok(rebuilt)
}

/// 读取账本最新事实（按 path 取最后一条）。
///
/// 只读：损坏如实返回错误，由调用方决定是"该 target 不可增量"还是"写路径
/// 继续但记录恢复待办"，绝不在这里悄悄重建（复审 #3）。
pub(crate) fn load_latest(
    sync_root: &Path,
) -> crate::error::Result<HashMap<String, LocalMutationRecord>> {
    let records = load_records(sync_root)?;
    let mut latest = HashMap::new();
    for record in records {
        latest.insert(record.path.clone(), record);
    }
    Ok(latest)
}

pub(crate) fn append_batch(
    sync_root: &Path,
    records: &[LocalMutationRecord],
) -> crate::error::Result<()> {
    if records.is_empty() {
        return Ok(());
    }
    // Append 与确认/压缩共用同一把工作区写锁：并发 MCP/编辑写入不能把刚确认
    // 的历史又写回去，序号分配也不能与压缩交错。拿不到锁直接失败，不降级写。
    let _lock = ledger_write_lock(sync_root)?;
    // 账本损坏时先归档重建：写入路径不能因为历史损坏而拒绝记录新的业务事实。
    repair_corrupt_ledger(sync_root)?;
    // 旧账本（还没有 seq-state / 存在未编号事实）只在检测到该状态时迁移一次；
    // 正常会话不再全量读取账本。
    if needs_ledger_recovery(sync_root) {
        let mut existing = load_records(sync_root)?;
        ensure_sequences(sync_root, &mut existing)?;
    }
    let mut state = load_indexed_state(sync_root)?;
    // 同一对象重复写入同一内容不产生新的待同步事实。增量索引只保留每个
    // path 的最后一条事实；同一批内 later 记录覆盖 earlier，与原全量扫描
    // 的判重口径一致。peers 只用于本批次内比较，不改动已持久化的索引。
    let mut prospective: BTreeMap<String, LatestMutationFact> = BTreeMap::new();
    let mut fresh: Vec<LocalMutationRecord> = Vec::new();
    for record in records {
        let previous = state
            .latest
            .get(&record.path)
            .or_else(|| prospective.get(&record.path));
        let unchanged = previous.is_some_and(|previous| {
            previous.op == record.op
                && previous.content_hash == record.content_hash
                && previous.object_revision == record.object_revision
        });
        if unchanged {
            continue;
        }
        // 旧事务迟到的重放不能覆盖更新的业务事实：按真实业务时间比较，
        // 落后于账本最后一条就直接丢弃，不分配新序号（复审 #1）。
        if let Some(previous) = previous {
            let previous_time = previous.business_time_ms();
            let incoming_time = record.deleted_at_ms.unwrap_or(record.updated_at_ms);
            if incoming_time < previous_time {
                log::info!(
                    "[sync] drop stale mutation replay: path={} incoming={}ms latest={}ms",
                    record.path,
                    incoming_time,
                    previous_time
                );
                continue;
            }
        }
        let mut record = record.clone();
        record.seq = 0;
        prospective.insert(
            record.path.clone(),
            LatestMutationFact::from_record(&record),
        );
        fresh.push(record);
    }
    if fresh.is_empty() {
        return Ok(());
    }
    // 先按去重后的真实条数预留序号并持久化高水位，再落盘事实。
    let mut reserved =
        reserve_sequences_from_state(sync_root, &mut state, fresh.len())?.into_iter();
    for record in &mut fresh {
        record.seq = reserved.next().unwrap_or(0);
    }
    let path = ledger_path(sync_root);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut lines = String::new();
    for record in &fresh {
        lines.push_str(&serde_json::to_string(record)?);
        lines.push('\n');
    }
    // 写不进去就如实返回错误：调用方的 durable 事务决议仍持有这批事实，
    // 由既有 journal 重放投影，不再维护第二份账本补丁（复审 #3）。
    let mut file = OpenOptions::new().create(true).append(true).open(&path)?;
    file.write_all(lines.as_bytes())?;
    file.sync_data()?;
    // 账本已 durable，再把索引与它对齐。若这里失败，下次加载会因
    // ledger_len 不一致而按账本重建，不会长期留下超前/滞后的假事实。
    for record in &fresh {
        state
            .latest
            .insert(record.path.clone(), LatestMutationFact::from_record(record));
    }
    state.ledger_len = fs::metadata(&path)?.len();
    save_seq_state(sync_root, &state)?;
    Ok(())
}

/// 从一次已 durable 提交投影出待同步事实。
///
/// 业务事务（章节提交、设置、星图、校对结果）只把"已落盘的文件"和"已确认的
/// 删除事实"交给这里，不引入第二套事务系统：内容哈希取落盘后的真实文件，
/// 删除必须由调用方显式声明。序号由 [`append_batch`] 统一分配。
pub(crate) fn records_for_committed_paths(
    sync_root: &Path,
    transaction_id: &str,
    device_id: &str,
    upserted: &[String],
    deleted: &[String],
    now_ms: i64,
) -> crate::error::Result<Vec<LocalMutationRecord>> {
    let sync_root_text = sync_root.to_string_lossy().into_owned();
    let mut records = Vec::new();
    for rel_path in upserted {
        let path = sync_root.join(rel_path);
        // 已提交的对象必须在账本里有事实：读不到就返回真实 IO 错误，由调用方
        // 标记恢复待处理，不能静默丢掉这一项（Issue #1066 评论 #7237527352）。
        let content = fs::read(&path).map_err(|error| {
            crate::Error::Io(std::io::Error::other(format!(
                "[sync] committed object missing after commit: {} : {error}",
                path.display()
            )))
        })?;
        let (object_type, object_id) = object_identity(rel_path);
        records.push(LocalMutationRecord {
            schema_version: 1,
            transaction_id: transaction_id.to_string(),
            sync_root: sync_root_text.clone(),
            path: rel_path.clone(),
            object_type,
            object_id,
            op: "upsert".to_string(),
            base_hash: None,
            content_hash: crate::sync::hash::content_md5(&content),
            updated_at_ms: now_ms,
            deleted_at_ms: None,
            device_id: device_id.to_string(),
            object_revision: object_revision(&path),
            seq: 0,
        });
    }
    for rel_path in deleted {
        let (object_type, object_id) = object_identity(rel_path);
        records.push(LocalMutationRecord {
            schema_version: 1,
            transaction_id: transaction_id.to_string(),
            sync_root: sync_root_text.clone(),
            path: rel_path.clone(),
            object_type,
            object_id,
            op: "delete".to_string(),
            base_hash: None,
            content_hash: String::new(),
            updated_at_ms: now_ms,
            deleted_at_ms: Some(now_ms),
            device_id: device_id.to_string(),
            object_revision: None,
            seq: 0,
        });
    }
    Ok(records)
}

/// 显式修复：把"已落盘但没有进账本"的**内容变化**补成待同步事实。
///
/// 只在恢复入口（持久 recovery 标记存在）或初始化/迁移时调用，正常增量路径
/// 由业务事务投影驱动，不扫描目录。
///
/// 只补 upsert：`known_files` 里有、磁盘上找不到的路径**不能**推断成用户删除
/// —— 那可能是下载不完整/手工清理/索引损坏；真实删除必须来自 durable 删除
/// 事务或显式 tombstone（复审 #7213115893 第 4 项）。业务时间取文件真实
/// 修改时间，不用"恢复时刻"制造一次普通编辑。
pub(crate) fn rebuild_pending_from_disk(
    sync_root: &Path,
    scope: SyncScope,
    app_group: Option<&crate::sync::types::AppDataGroup>,
) -> crate::error::Result<usize> {
    // 读 state、扫描内容、追加事实必须在同一把工作区写锁内完成：否则并发
    // 业务写入会在"读基线"和"写事实"之间改变磁盘，重建结果与真实内容错配
    // （复审 #7213234617 第 3 项）。append_batch 内部嵌套取同一把锁是空操作。
    let _lock = ledger_write_lock(sync_root)?;
    let state = match app_group {
        Some(group) => {
            crate::sync::SyncService::load_sync_state_read_only_for_group(sync_root, group, None)?
        }
        None => crate::sync::SyncService::load_sync_state_read_only(sync_root, None)?,
    };
    let entries = crate::sync::scanner::scan_for_sync_group(sync_root, scope, app_group)?;
    let sync_root_text = sync_root.to_string_lossy().into_owned();
    let mut records = Vec::new();
    for entry in entries {
        if !is_sync_business_path(&entry.relative_path, scope) || entry.file_hash.is_empty() {
            continue;
        }
        if state
            .known_files
            .get(&entry.relative_path)
            .is_some_and(|known| known == &entry.file_hash)
        {
            continue;
        }
        let (object_type, object_id) = object_identity(&entry.relative_path);
        // 业务时间用文件真实修改时间；读不到才退化为条目时间。
        let updated_at_ms = std::fs::metadata(sync_root.join(&entry.relative_path))
            .ok()
            .and_then(|metadata| metadata.modified().ok())
            .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|duration| i64::try_from(duration.as_millis()).unwrap_or(i64::MAX))
            .unwrap_or(entry.modified_time);
        records.push(LocalMutationRecord {
            schema_version: 1,
            transaction_id: format!("recovery-scan-{updated_at_ms}"),
            sync_root: sync_root_text.clone(),
            path: entry.relative_path.clone(),
            object_type,
            object_id,
            op: "upsert".to_string(),
            base_hash: state.known_files.get(&entry.relative_path).cloned(),
            content_hash: entry.file_hash,
            updated_at_ms,
            deleted_at_ms: None,
            device_id: state.device_id.clone(),
            object_revision: object_revision(&sync_root.join(&entry.relative_path)),
            seq: 0,
        });
    }
    let count = records.len();
    append_batch(sync_root, &records)?;
    Ok(count)
}

/// 当前同步根下尚未被确认的本地业务变更事实（按 path 取最后一条）。
///
/// 这是同步调度的持久化脏对象索引：调度只读这份索引，不再为"有没有本地修改"
/// 重新扫描磁盘。外部工具绕过 Core 事务直接改文件不会出现在这里，由显式校验/
/// 导入事务建立真实基线（见 `version_snapshot`）。
pub(crate) fn pending_records(
    sync_root: &Path,
    scope: SyncScope,
    app_group: Option<&AppDataGroup>,
) -> crate::error::Result<BTreeMap<String, LocalMutationRecord>> {
    // 不在这里修复：恢复统一由同步入口的显式 [`recover_ledger`] 完成，避免
    // 读取路径悄悄重写账本、也避免拿空索引当作"没有待同步事实"（复审 #3）。
    let ledger = latest_ledger(sync_root)?;
    let state = match app_group {
        Some(group) => {
            crate::sync::SyncService::load_sync_state_read_only_for_group(sync_root, group, None)?
        }
        None => crate::sync::SyncService::load_sync_state_read_only(sync_root, None)?,
    };
    pending_records_in(&ledger, &state.confirmed_mutation_seq, scope, app_group)
}

/// 读取并修复账本，返回"路径 → 最新事实"的索引（已补序号）。
///
/// App 数据组共享同一份账本：一轮调度里只读一次，再按 group 过滤，
/// 不能在每个 group 上重复加载同一个 JSONL（复审 #5）。
pub(crate) fn latest_ledger(
    sync_root: &Path,
) -> crate::error::Result<HashMap<String, LocalMutationRecord>> {
    // 读取查询不修复、不重写账本，也不迁移序号：损坏或待迁移时如实返回错误，
    // 由调用方把 target 判为不可增量；归档重建与补号由显式加锁的
    // [`recover_ledger`] 完成（复审 #3）。
    let records = load_records(sync_root)?;
    if records.iter().any(|record| record.seq == 0) {
        return Err(crate::Error::Other(
            "local mutation ledger needs sequence migration".to_string(),
        ));
    }
    let mut latest: HashMap<String, LocalMutationRecord> = HashMap::new();
    for record in records {
        latest.insert(record.path.clone(), record);
    }
    Ok(latest)
}

/// 从一个已读入的账本索引里挑出某个 target 的待同步事实。
pub(crate) fn pending_records_in(
    ledger: &HashMap<String, LocalMutationRecord>,
    confirmed_seq: &BTreeMap<String, u64>,
    scope: SyncScope,
    app_group: Option<&AppDataGroup>,
) -> crate::error::Result<BTreeMap<String, LocalMutationRecord>> {
    // 调用方已持有本轮读取的权威状态：确认序号直接从这里取，不重复读
    // state.local.json，也不把读取失败降级成"没有已确认事实"。
    let mut pending = BTreeMap::new();
    for (path, record) in ledger {
        if !is_sync_business_path(path, scope) {
            continue;
        }
        if let Some(group) = app_group {
            if !group.owns_path(path) {
                continue;
            }
        }
        // seq == 0 是旧版本账本（尚未分配序号）写入的事实，永远不能被判为已确认。
        if record.seq != 0 && record.seq <= confirmed_seq.get(path).copied().unwrap_or(0) {
            continue;
        }
        pending.insert(path.clone(), record.clone());
    }
    Ok(pending)
}

/// 待同步对象的稳定代次：路径 + op + 内容哈希的 SHA-256。
///
/// 平台把它当作"还有没有未确认修改"的轻量判据，不需要理解对象内容；
/// 同一批待同步事实在任意一轮调度里得到同一个代次。
pub(crate) fn pending_digest(records: &BTreeMap<String, LocalMutationRecord>) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    for (path, record) in records {
        hasher.update(path.as_bytes());
        hasher.update(b"\0");
        hasher.update(record.op.as_bytes());
        hasher.update(b"\0");
        hasher.update(record.content_hash.as_bytes());
        hasher.update(b"\0");
    }
    format!("{:x}", hasher.finalize())
}

/// 文件路径是否属于账本自身；扫描/事务捕获都必须忽略它。
pub(crate) fn is_ledger_path(rel_path: &str) -> bool {
    rel_path.replace('\\', "/") == LOCAL_MUTATIONS_PATH
}

/// 推送回执里的一条已发布对象事实。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PublishedMutation {
    pub path: String,
    /// `upsert` / `delete` / `superseded`。
    ///
    /// `superseded` 表示这条本地事实已被远端胜出覆盖（合并决议），不再作为
    /// 待上传事实回推；只推进确认序号，不改动 known_files / 墓碑。
    pub op: String,
    pub content_hash: String,
    /// 构建发布批次时读取的那条账本事实的序号。
    pub seq: u64,
    /// 业务修改时间（取自账本事实，不用确认时刻冒充）。
    pub updated_at_ms: i64,
    /// 删除发生时间（仅 delete 事实有值）。
    pub deleted_at_ms: Option<i64>,
}

/// 待重放的确认意图（推送已成功但本地状态还没落盘时崩溃/失败）。
const PENDING_ACK_PATH: &str = "app-meta/sync/pending-acks.json";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct PendingAcks {
    #[serde(default)]
    entries: Vec<PendingAckEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PendingAckEntry {
    /// `app` 或 `project`。
    target_kind: String,
    /// App 数据组 id 或作品 id。
    target_id: String,
    /// 产生这条确认意图的同步轮次；用于日志与去重，不参与排序。
    #[serde(default)]
    round_id: String,
    /// 推送成功后固定的远端 revision（结果未知时用来核对固定 tree）。
    #[serde(default)]
    revision: Option<String>,
    published: Vec<PublishedMutation>,
}

fn load_pending_acks(sync_root: &Path) -> crate::error::Result<PendingAcks> {
    let path = pending_ack_path(sync_root);
    match fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str(&text).map_err(|error| {
            crate::Error::Other(format!(
                "pending mutation acks corrupt at {}: {error}",
                path.display()
            ))
        }),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(PendingAcks::default()),
        Err(error) => Err(crate::Error::Io(error)),
    }
}

fn pending_ack_path(sync_root: &Path) -> PathBuf {
    sync_root.join(PENDING_ACK_PATH)
}

/// 追加一条确认意图（不覆盖其它轮次/其它 target 的旧意图）。
///
/// 必须在持有账本写锁时调用：读、改、写不能与并发 append 交错。
fn push_pending_ack(
    sync_root: &Path,
    target: &crate::sync::types::SyncTarget,
    published: &[PublishedMutation],
    round_id: &str,
    revision: Option<&str>,
) -> crate::error::Result<()> {
    let (kind, id) = pending_ack_identity(target);
    let mut acks = load_pending_acks(sync_root)?;
    acks.entries.push(PendingAckEntry {
        target_kind: kind.clone(),
        target_id: id.clone(),
        round_id: round_id.to_string(),
        revision: revision.map(str::to_string),
        published: published.to_vec(),
    });
    let text = serde_json::to_string(&acks)?;
    crate::storage::atomic_write_string(&pending_ack_path(sync_root), &text)
}

/// 从确认意图文件里移除一条已经结算成功的意图（按 target + round 精确匹配）。
fn remove_pending_ack(
    sync_root: &Path,
    target: &crate::sync::types::SyncTarget,
    round_id: &str,
) -> crate::error::Result<()> {
    let (kind, id) = pending_ack_identity(target);
    let mut acks = load_pending_acks(sync_root)?;
    let before = acks.entries.len();
    acks.entries.retain(|entry| {
        !(entry.target_kind == kind && entry.target_id == id && entry.round_id == round_id)
    });
    if acks.entries.len() == before {
        return Ok(());
    }
    let path = pending_ack_path(sync_root);
    if acks.entries.is_empty() {
        fs::remove_file(path).or_else(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                Ok(())
            } else {
                Err(error)
            }
        })?;
        return Ok(());
    }
    let text = serde_json::to_string(&acks)?;
    crate::storage::atomic_write_string(&path, &text)
}

/// 确认一批已发布的本地更改：先登记确认意图，再推进 known_files，
/// 成功后移除意图（幂等；失败保留意图供下次重放）。
pub(crate) fn mark_confirmed(
    sync_root: &Path,
    target: &crate::sync::types::SyncTarget,
    published: &[PublishedMutation],
    round_id: &str,
    revision: Option<&str>,
) -> crate::error::Result<usize> {
    if published.is_empty() {
        return Ok(0);
    }
    let _lock = ledger_write_lock(sync_root)?;
    push_pending_ack(sync_root, target, published, round_id, revision)?;
    let count = apply_published(sync_root, target, published)?;
    remove_pending_ack(sync_root, target, round_id)?;
    Ok(count)
}

fn pending_ack_identity(target: &crate::sync::types::SyncTarget) -> (String, String) {
    match target.app_group.as_ref() {
        Some(group) => ("app".to_string(), group.id()),
        None => (
            "project".to_string(),
            target
                .remote_prefix
                .strip_prefix("projects/")
                .unwrap_or(target.remote_prefix.as_str())
                .trim_end_matches('/')
                .to_string(),
        ),
    }
}

/// 应用一条确认：推进 known_files / 墓碑 / 确认序号并压缩历史前缀。
///
/// 返回实际应用的条数。任何 known_files/墓碑修改之前先拒绝"已确认或被更新
/// 基线超越"的旧 ack：旧事务重放不能覆盖更新事实（复审 #3）。
fn apply_published(
    sync_root: &Path,
    target: &crate::sync::types::SyncTarget,
    published: &[PublishedMutation],
) -> crate::error::Result<usize> {
    let mut state = crate::sync::SyncService::load_sync_state_for_target(sync_root, target)?;
    let mut applied: Vec<PublishedMutation> = Vec::new();
    for entry in published {
        let confirmed = state
            .confirmed_mutation_seq
            .get(&entry.path)
            .copied()
            .unwrap_or(0);
        if entry.seq != 0 && entry.seq <= confirmed {
            // 已经确认过：幂等跳过。
            continue;
        }
        // 实际 Git 发布的版本就是新的共同基线；本地之后的新编辑有更大的
        // 未确认序号，下一轮自然会重新出现。这里不做业务时间比较，也不回查
        // 账本猜测，只按本轮真实发布事实推进。
        if entry.op != "superseded" {
            let update = crate::sync::staging::BaselineUpdate {
                rel_path: std::path::PathBuf::from(&entry.path),
                content_hash: if entry.op == "delete" {
                    None
                } else {
                    Some(entry.content_hash.clone())
                },
            };
            crate::sync::commit_helpers::apply_baseline_updates(
                &mut state,
                std::slice::from_ref(&update),
            );
        }
        let current = state
            .confirmed_mutation_seq
            .get(&entry.path)
            .copied()
            .unwrap_or(0);
        if entry.seq > current {
            state
                .confirmed_mutation_seq
                .insert(entry.path.clone(), entry.seq);
        }
        applied.push(entry.clone());
    }
    if applied.is_empty() {
        return Ok(0);
    }
    crate::sync::SyncService::save_sync_state_for_target(sync_root, target, &state)?;
    compact_confirmed_prefix(sync_root, &applied)?;
    Ok(applied.len())
}

/// 账本里该路径当前最大的序号；没有记录时返回 0。
pub(crate) fn latest_ledger_seq(sync_root: &Path, path: &str) -> crate::error::Result<u64> {
    let records = load_records(sync_root)?;
    Ok(records
        .iter()
        .filter(|record| record.path == path)
        .map(|record| record.seq)
        .max()
        .unwrap_or(0))
}

/// 按已确认序号压缩账本历史前缀。
///
/// 只逐条删除"hash 相同"的行会让同一路径上更早的旧事实复活（复审 #3）：
/// 确认是单调的序号事实，因此删掉该路径上 seq <= 已确认序号的整段历史。
fn compact_confirmed_prefix(
    sync_root: &Path,
    published: &[PublishedMutation],
) -> crate::error::Result<()> {
    let confirmed: HashMap<&str, u64> = published
        .iter()
        .map(|entry| (entry.path.as_str(), entry.seq))
        .collect();
    let records = load_records(sync_root)?;
    let mut kept: Vec<LocalMutationRecord> = Vec::with_capacity(records.len());
    let mut changed = false;
    for record in records {
        let confirmed_seq = confirmed.get(record.path.as_str()).copied().unwrap_or(0);
        if record.seq != 0 && record.seq <= confirmed_seq {
            changed = true;
            continue;
        }
        kept.push(record);
    }
    if !changed {
        return Ok(());
    }
    let mut output = String::new();
    for record in &kept {
        output.push_str(&serde_json::to_string(record)?);
        output.push('\n');
    }
    crate::storage::atomic_write_string(&ledger_path(sync_root), &output)
}

/// 从同步对象相对路径解析稳定对象身份。
pub(crate) fn object_identity(rel_path: &str) -> (Option<String>, Option<String>) {
    let path = rel_path.replace('\\', "/");
    let parts: Vec<&str> = path.split('/').collect();
    if parts.len() == 2 && parts[0] == "starmaps" {
        if let Some(starmap_id) = parts[1].strip_suffix(".meta.json") {
            return (Some("starmap".to_string()), Some(starmap_id.to_string()));
        }
    }
    if parts.len() == 3 && parts[0] == "starmaps" && parts[2] == "graph.json" {
        return (Some("starmap".to_string()), Some(parts[1].to_string()));
    }
    if parts.len() >= 3 && parts[0] == "starmaps" {
        if parts.len() == 3 && parts[1] == "library" && parts[2] == "index.json" {
            return (None, None);
        }
        if parts[1] == "library" && parts.len() >= 4 && parts[2] == "nodes" {
            if let Some(id) = parts.last().and_then(|name| name.strip_suffix(".json")) {
                return (Some("starmapLibraryNode".to_string()), Some(id.to_string()));
            }
        }
        if parts.len() >= 5 {
            // Issue #1060：链接唯一所有者在 annotations 仓库，
            // `starmaps/<id>/links/*.json` 不再产生，只保留 node/edge/embed。
            let object_type = match parts[2] {
                "nodes" => Some("starmapNode"),
                "edges" => Some("starmapEdge"),
                "embeds" => Some("starmapEmbed"),
                _ => None,
            };
            if let Some(object_type) = object_type {
                if let Some(id) = parts.last().and_then(|name| name.strip_suffix(".json")) {
                    return (Some(object_type.to_string()), Some(id.to_string()));
                }
            }
        }
    }
    if parts.len() == 3 && parts[0] == "annotations" {
        let object_type = match parts[1] {
            "tags" => Some("tag"),
            "bindings" => Some("tagBinding"),
            "entries" => Some("namedEntry"),
            "anchors" => Some("textAnchor"),
            "links" => Some("objectLink"),
            _ => None,
        };
        if let Some(object_type) = object_type {
            if let Some(id) = parts[2].strip_suffix(".json") {
                return (Some(object_type.to_string()), Some(id.to_string()));
            }
        }
    }
    (None, None)
}

/// 读取对象 JSON 的修改版本（优先 `revision`，其次 `updatedAt`/`updated_at`）。
pub(crate) fn object_revision(path: &Path) -> Option<u64> {
    let content = fs::read(path).ok()?;
    let value: serde_json::Value = serde_json::from_slice(&content).ok()?;
    value
        .get("revision")
        .and_then(serde_json::Value::as_u64)
        .or_else(|| value.get("updatedAt").and_then(serde_json::Value::as_u64))
        .or_else(|| value.get("updated_at").and_then(serde_json::Value::as_u64))
}

/// 该相对路径是否属于同步业务对象（排除同步自身状态与账本）。
pub(crate) fn is_sync_business_path(rel_path: &str, scope: SyncScope) -> bool {
    if is_ledger_path(rel_path) {
        return false;
    }
    SyncService::is_whitelisted_path(rel_path, scope)
        && !SyncService::is_blacklisted_path(rel_path, scope)
}
