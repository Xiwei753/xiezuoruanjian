//! 对象变更与来源事件的跨文件事务。
//!
//! 星图对象和项目注释落在不同根目录，单个 `SaveTransaction` 无法同时覆盖；
//! 这里在修改对象前备份受影响目录，并把待写事件写入同一事务清单。只有对象
//! 已经持久化后才把清单推进到 `object_applied`，随后幂等追加事件并标记
//! `committed`。进程在提交前退出时，恢复逻辑会回到修改前的对象状态；已经
//! 推进到 `object_applied` 的事务则补写事件，避免“对象已改、来源丢失”。

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::storage::atomic_write_string;
use crate::storage::git_repo_layout::GitRepoLayout;
use crate::storage::journal::starmap_child_embed::StarMapChildEmbedJournal;
use crate::storage::workspace_git::{record_workspace_change_set, WorkspaceChangeSet};
use crate::sync::local_mutations::{self, LocalMutationRecord};
use crate::sync::types::{AppDataGroup, SyncScope, SyncState};
use crate::writing_stats::contribution::ContributionEvent;
use crate::writing_stats::contribution_store::ContributionStore;

const TRANSACTIONS_ROOT: &str = "app-meta/transactions/contributions";
const MANIFEST_FILE: &str = "manifest.json";

mod restore;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum TransactionPhase {
    BackingUp,
    Prepared,
    ObjectApplied,
    Committed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct BackupRoot {
    source: String,
    backup: String,
    existed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ChildEmbedIntent {
    embed: StarMapChildEmbedJournal,
    library_entry_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ContributionTransactionManifest {
    transaction_id: String,
    /// 事务开始时间（毫秒）。恢复时用于区分“事务之前就存在的 tombstone”
    /// 与“事务之后的外部删除事实”；旧清单缺字段时为 0（按未知时间处理）。
    #[serde(default)]
    created_at_ms: i64,
    phase: TransactionPhase,
    roots: Vec<BackupRoot>,
    events: Vec<ContributionEvent>,
    /// 对象真正落盘后计算出的本地同步变更事实；与事件一起在恢复时补写。
    #[serde(default)]
    mutations: Vec<LocalMutationRecord>,
    /// 子图的 Git 投影与对象提交共用这份清单；旧来源事务没有此字段。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    child_embed_history: Option<WorkspaceChangeSet>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    child_embed_intent: Option<ChildEmbedIntent>,
}

#[derive(Debug, Clone)]
struct SyncRoot {
    root: PathBuf,
    scope: SyncScope,
}

thread_local! {
    static ACTIVE_EVENTS: RefCell<Option<Vec<ContributionEvent>>> = const { RefCell::new(None) };
}

pub(crate) struct ContributionTransaction {
    app_data_root: PathBuf,
    transaction_id: String,
    created_at_ms: i64,
    dir: PathBuf,
    roots: Vec<BackupRoot>,
    phase: TransactionPhase,
    owns_transaction: bool,
    /// 本次事务涉及的同步根（App 根 + 可选的独立作品根）。
    sync_roots: Vec<SyncRoot>,
    /// 本次事务修改过的画布。文件回滚后，API 层据此直接淘汰已加载 Store，
    /// 防止内存继续暴露失败修改；提交成功时保留 Store 的最终状态。
    affected_starmaps: Vec<String>,
    child_embed_intent: Option<ChildEmbedIntent>,
}

impl ContributionTransaction {
    pub(crate) fn begin(app_data_root: &Path, roots: Vec<PathBuf>) -> Result<Self> {
        Self::begin_with_sync_roots(
            app_data_root,
            roots,
            vec![SyncRoot {
                root: app_data_root.to_path_buf(),
                scope: SyncScope::App,
            }],
        )
    }

    /// 作品注释事务同时覆盖 App 根和独立作品根，变更事实必须落到各自的账本。
    pub(crate) fn begin_with_project_root(
        app_data_root: &Path,
        roots: Vec<PathBuf>,
        project_root: &Path,
    ) -> Result<Self> {
        let mut sync_roots = vec![SyncRoot {
            root: app_data_root.to_path_buf(),
            scope: SyncScope::App,
        }];
        if project_root != app_data_root {
            sync_roots.push(SyncRoot {
                root: project_root.to_path_buf(),
                scope: SyncScope::Project,
            });
        }
        Self::begin_with_sync_roots(app_data_root, roots, sync_roots)
    }

    fn begin_with_sync_roots(
        app_data_root: &Path,
        roots: Vec<PathBuf>,
        sync_roots: Vec<SyncRoot>,
    ) -> Result<Self> {
        let nested = ACTIVE_EVENTS.with(|slot| slot.borrow().is_some());
        if nested {
            return Ok(Self::noop(app_data_root));
        }

        let transaction_id = uuid::Uuid::new_v4().to_string();
        let dir = app_data_root.join(TRANSACTIONS_ROOT).join(&transaction_id);
        fs::create_dir_all(&dir)?;

        let roots: Vec<BackupRoot> = roots
            .into_iter()
            .enumerate()
            .map(|(index, source)| BackupRoot {
                source: source.to_string_lossy().into_owned(),
                backup: dir
                    .join("backup")
                    .join(index.to_string())
                    .to_string_lossy()
                    .into_owned(),
                existed: source.exists(),
            })
            .collect();

        let mut transaction = Self {
            app_data_root: app_data_root.to_path_buf(),
            transaction_id,
            created_at_ms: chrono::Utc::now().timestamp_millis(),
            dir,
            roots,
            phase: TransactionPhase::BackingUp,
            owns_transaction: true,
            sync_roots,
            affected_starmaps: Vec::new(),
            child_embed_intent: None,
        };
        transaction.write_manifest(Vec::new())?;
        transaction.copy_backups()?;
        transaction.phase = TransactionPhase::Prepared;
        transaction.write_manifest(Vec::new())?;
        ACTIVE_EVENTS.with(|slot| {
            *slot.borrow_mut() = Some(Vec::new());
        });
        Ok(transaction)
    }

    fn noop(app_data_root: &Path) -> Self {
        Self {
            app_data_root: app_data_root.to_path_buf(),
            transaction_id: String::new(),
            created_at_ms: 0,
            dir: PathBuf::new(),
            roots: Vec::new(),
            phase: TransactionPhase::Committed,
            owns_transaction: false,
            sync_roots: Vec::new(),
            affected_starmaps: Vec::new(),
            child_embed_intent: None,
        }
    }

    /// 登记本次事务会修改内存与磁盘的画布集合。回滚时由 API 层统一淘汰这些
    /// Store；事务成功提交后则保留它们的最终内存状态。
    pub(crate) fn register_affected_starmaps(&mut self, starmap_ids: &[String]) {
        if !self.owns_transaction {
            return;
        }
        self.affected_starmaps.extend(starmap_ids.iter().cloned());
        self.affected_starmaps.sort();
        self.affected_starmaps.dedup();
    }

    pub(crate) fn affected_starmaps(&self) -> &[String] {
        &self.affected_starmaps
    }

    /// 对象文件是否已经真正落盘。`Prepared` 尚未写入，`ObjectApplied` 已写入
    /// 但事件可能待补写，两者必须区分处理搜索索引等派生内存状态。
    pub(crate) fn objects_persisted(&self) -> bool {
        matches!(
            self.phase,
            TransactionPhase::ObjectApplied | TransactionPhase::Committed
        )
    }

    fn write_manifest(&self, events: Vec<ContributionEvent>) -> Result<()> {
        self.write_manifest_for_phase(self.phase, events, Vec::new(), None)
    }

    pub(crate) fn prepare_child_embed(
        &mut self,
        host_starmap_id: &str,
        child_starmap_id: &str,
        embed_instance_id: &str,
        library_entry_id: &str,
        title: &str,
        position: crate::starmap::types::StarMapPoint,
    ) -> Result<()> {
        use crate::storage::journal::starmap_child_embed::StarMapChildEmbedPhase;
        if !self.owns_transaction {
            return Err(Error::Other(
                "child embed must own its contribution transaction".into(),
            ));
        }
        self.child_embed_intent = Some(ChildEmbedIntent {
            embed: StarMapChildEmbedJournal {
                tx_id: self.transaction_id.clone(),
                host_starmap_id: host_starmap_id.to_string(),
                child_starmap_id: child_starmap_id.to_string(),
                embed_instance_id: Some(embed_instance_id.to_string()),
                title: title.to_string(),
                position,
                change_set: None,
                phase: StarMapChildEmbedPhase::Pending,
            },
            library_entry_id: library_entry_id.to_string(),
        });
        self.write_manifest(Vec::new())
    }

    fn write_manifest_for_phase(
        &self,
        phase: TransactionPhase,
        events: Vec<ContributionEvent>,
        mutations: Vec<LocalMutationRecord>,
        child_embed_history: Option<WorkspaceChangeSet>,
    ) -> Result<()> {
        let manifest = ContributionTransactionManifest {
            transaction_id: self.transaction_id.clone(),
            created_at_ms: self.created_at_ms,
            phase,
            roots: self.roots.clone(),
            events,
            mutations,
            child_embed_history,
            child_embed_intent: if phase == TransactionPhase::Prepared {
                self.child_embed_intent.clone()
            } else {
                None
            },
        };
        fs::create_dir_all(&self.dir)?;
        atomic_write_string(
            &self.dir.join(MANIFEST_FILE),
            &serde_json::to_string(&manifest)?,
        )
    }

    fn copy_backups(&self) -> Result<()> {
        for root in &self.roots {
            if root.existed {
                copy_path(Path::new(&root.source), Path::new(&root.backup))?;
                if !Path::new(&root.backup).exists() {
                    return Err(Error::Other(format!(
                        "contribution backup missing after copy: {}",
                        root.backup
                    )));
                }
            }
        }
        Ok(())
    }

    /// 延迟准备事务：先建立 Prepared 空清单，等对象变更写入前再登记具体文件。
    pub(crate) fn begin_deferred(app_data_root: &Path) -> Result<Self> {
        Self::begin(app_data_root, Vec::new())
    }

    /// 在真正写对象文件前登记具体路径，只备份这些文件/目录，不复制整棵图。
    pub(crate) fn prepare_paths(&mut self, paths: &[PathBuf]) -> Result<()> {
        if !self.owns_transaction || self.phase != TransactionPhase::Prepared {
            return Ok(());
        }
        let mut changed = false;
        for path in paths {
            let source = path.to_string_lossy().into_owned();
            if self.roots.iter().any(|root| root.source == source) {
                continue;
            }
            // 已被某个目录根覆盖的路径无需重复备份。
            if self.roots.iter().any(|root| {
                let existing = Path::new(&root.source);
                existing != path && path.starts_with(existing)
            }) {
                continue;
            }
            let existed = path.exists();
            let backup = if existed {
                let backup = self.dir.join("backup").join(self.roots.len().to_string());
                copy_path(path, &backup)?;
                backup.to_string_lossy().into_owned()
            } else {
                String::new()
            };
            self.roots.push(BackupRoot {
                source,
                backup,
                existed,
            });
            changed = true;
        }
        if self.child_embed_intent.is_some() {
            // API 调用在 flush 前已收集的来源事件可在恢复时继续提交。
            let events = ACTIVE_EVENTS.with(|slot| slot.borrow().clone().unwrap_or_default());
            self.write_manifest(events)?;
        } else if changed {
            self.write_manifest(Vec::new())?;
        }
        Ok(())
    }

    /// 进程内 Prepared 回滚。事务仍持有对象所有权（调用方在工作区写锁内），
    /// 这里的差异只可能由本事务写入，因此按根恢复是确定的；崩溃恢复不在锁内，
    /// 用户可能已继续编辑，必须走 [`restore::restore_manifest`] 的对象级版本
    /// 协调，绝不能复用这个整树覆盖。
    fn restore(&self) -> Result<()> {
        for root in &self.roots {
            if root.existed && (root.backup.is_empty() || !Path::new(&root.backup).exists()) {
                return Err(Error::Other(format!(
                    "contribution backup missing during rollback: {}",
                    root.source
                )));
            }
        }
        for root in &self.roots {
            remove_path(Path::new(&root.source))?;
            if root.existed {
                copy_path(Path::new(&root.backup), Path::new(&root.source))?;
            }
        }
        Ok(())
    }

    /// Prepared 阶段主动回滚。返回 `true` 表示文件已恢复到事务开始前，调用方
    /// 必须同步淘汰受影响的已加载 Store；`ObjectApplied` 阶段不在这里回滚，
    /// 继续沿用“对象已生效、事件待恢复”的既有语义。
    pub(crate) fn rollback_prepared(&mut self) -> Result<bool> {
        if !self.owns_transaction {
            return Ok(false);
        }
        ACTIVE_EVENTS.with(|slot| {
            slot.borrow_mut().take();
        });
        if self.phase != TransactionPhase::Prepared {
            return Ok(false);
        }
        self.restore()?;
        let _ = fs::remove_dir_all(&self.dir);
        self.owns_transaction = false;
        Ok(true)
    }

    /// 对比事务备份与当前磁盘，生成对象级本地变更事实。
    ///
    /// 事务在写对象前已登记并备份根路径，因此提交时无需再依赖调用方逐个上报：
    /// 文件新增/内容变化 → upsert，备份存在但当前文件消失 → delete。基线取
    /// `state.known_files`（最后一次同步的共同基线），不拿事务前本地内容冒充基线。
    fn capture_mutations(
        app_data_root: &Path,
        roots: &[BackupRoot],
        transaction_id: &str,
        sync_roots: &[SyncRoot],
    ) -> Result<Vec<LocalMutationRecord>> {
        let device_id = ContributionStore::new(app_data_root).resolve_origin_device_id()?;
        let now_ms = chrono::Utc::now().timestamp_millis();
        let mut state_cache: HashMap<(String, String), SyncState> = HashMap::new();
        let mut captured: HashMap<(String, String), LocalMutationRecord> = HashMap::new();

        for root in roots {
            let source = Path::new(&root.source);
            let Some((sync_root, base_rel)) = Self::sync_root_for(sync_roots, source) else {
                continue;
            };
            let key = sync_root.root.to_string_lossy().into_owned();
            // 每个文件按自己的 AppDataGroup 读取基线；不能拿聚合 state 冒充
            // 星图/统计分组的 known_files，否则已同步对象的删除事实会丢失。
            let mut base_hash_for = |rel_path: &str| -> Result<Option<String>> {
                let group = if sync_root.scope == SyncScope::App {
                    crate::sync::config_store::app_data_group_for_path(rel_path)
                } else {
                    None
                };
                let group_key = group.as_ref().map(AppDataGroup::id).unwrap_or_default();
                let cache_key = (key.clone(), group_key);
                if !state_cache.contains_key(&cache_key) {
                    let state = match group.as_ref() {
                        Some(group) => {
                            crate::sync::SyncService::load_sync_state_read_only_for_group(
                                &sync_root.root,
                                group,
                                Some(&device_id),
                            )?
                        }
                        None => crate::sync::SyncService::load_sync_state_read_only(
                            &sync_root.root,
                            Some(&device_id),
                        )?,
                    };
                    state_cache.insert(cache_key.clone(), state);
                }
                Ok(state_cache
                    .get(&cache_key)
                    .and_then(|state| state.known_files.get(rel_path).cloned()))
            };
            let records = capture_root_mutations(
                root,
                &sync_root.root,
                sync_root.scope,
                &base_rel,
                transaction_id,
                &device_id,
                &mut base_hash_for,
                now_ms,
            )?;
            for record in records {
                captured.insert((key.clone(), record.path.clone()), record);
            }
        }

        let mut records: Vec<LocalMutationRecord> = captured.into_values().collect();
        records.sort_by(|left, right| {
            left.sync_root
                .cmp(&right.sync_root)
                .then_with(|| left.path.cmp(&right.path))
        });
        Ok(records)
    }

    fn sync_root_for<'a>(
        sync_roots: &'a [SyncRoot],
        path: &Path,
    ) -> Option<(&'a SyncRoot, String)> {
        let mut best: Option<(&SyncRoot, String)> = None;
        for sync_root in sync_roots {
            let Ok(relative) = path.strip_prefix(&sync_root.root) else {
                continue;
            };
            if relative.as_os_str().is_empty() {
                continue;
            }
            let relative = relative.to_string_lossy().replace('\\', "/");
            // 作品根位于 App 根之下时，取更精确（相对路径更短）的根。
            if best
                .as_ref()
                .is_none_or(|(_, existing)| relative.len() < existing.len())
            {
                best = Some((sync_root, relative));
            }
        }
        best
    }

    /// 对象已经持久化后调用：先写 `object_applied` 清单，再幂等追加事件。
    /// 事件追加失败时清单保留，下次工作区写入通过恢复流程补写；对象本身不回滚。
    pub(crate) fn commit(&mut self) -> Result<()> {
        self.commit_inner(None).map(|_| ())
    }

    /// 返回 Git 投影是否仍待恢复。落盘对象与来源事件不因 Git 失败回滚。
    pub(crate) fn commit_with_child_embed_history(
        &mut self,
        change_set: &WorkspaceChangeSet,
        layout: &GitRepoLayout,
    ) -> Result<bool> {
        self.commit_inner(Some((change_set, layout)))
    }

    fn commit_inner(
        &mut self,
        child_embed_history: Option<(&WorkspaceChangeSet, &GitRepoLayout)>,
    ) -> Result<bool> {
        if !self.owns_transaction {
            return Ok(false);
        }
        let events = ACTIVE_EVENTS
            .with(|slot| slot.borrow_mut().take())
            .unwrap_or_default();
        let mutations = Self::capture_mutations(
            &self.app_data_root,
            &self.roots,
            &self.transaction_id,
            &self.sync_roots,
        )?;
        // 只有 ObjectApplied 清单真正落盘后才能把内存阶段推进；否则写盘失败时
        // Drop 仍必须按 Prepared 回滚对象，不能因为内存阶段提前改变而漏回滚。
        self.write_manifest_for_phase(
            TransactionPhase::ObjectApplied,
            events.clone(),
            mutations.clone(),
            child_embed_history.map(|(changes, _)| changes.clone()),
        )?;
        self.phase = TransactionPhase::ObjectApplied;

        if let Err(error) = append_mutation_facts(&mutations) {
            log::warn!(
                "contribution transaction {} could not append local mutation facts yet: {error}",
                self.transaction_id
            );
            self.owns_transaction = false;
            return Err(error);
        }

        let store = ContributionStore::new(&self.app_data_root);
        if let Err(error) = store.record_events(events.clone()) {
            log::warn!(
                "contribution transaction {} could not append events yet: {error}",
                self.transaction_id
            );
            self.owns_transaction = false;
            return Err(error);
        }

        self.write_manifest_for_phase(
            TransactionPhase::Committed,
            events,
            mutations,
            child_embed_history.map(|(changes, _)| changes.clone()),
        )?;
        self.phase = TransactionPhase::Committed;
        let history_pending = child_embed_history.is_some_and(|(changes, layout)| {
            !project_child_embed_history(layout, changes, "create_starmap_child_embed")
        });
        if !history_pending {
            let _ = fs::remove_dir_all(&self.dir);
        }
        self.owns_transaction = false;

        if let Err(error) = crate::storage::workspace_events::append_stats_event(
            &self.app_data_root,
            &self.transaction_id,
            store.replay_generation(),
        ) {
            log::warn!("failed to append stats workspace change event: {error}");
        }
        Ok(history_pending)
    }
}

fn project_child_embed_history(
    layout: &GitRepoLayout,
    changes: &WorkspaceChangeSet,
    message: &str,
) -> bool {
    match record_workspace_change_set(layout, changes, message) {
        Ok(_) => true,
        Err(error) => {
            log::warn!("child embed history projection pending: {error}");
            false
        }
    }
}

fn capture_recovered_child_embed_mutations(
    app_data_root: &Path,
    manifest: &ContributionTransactionManifest,
) -> Result<Vec<LocalMutationRecord>> {
    ContributionTransaction::capture_mutations(
        app_data_root,
        &manifest.roots,
        &manifest.transaction_id,
        &[SyncRoot {
            root: app_data_root.to_path_buf(),
            scope: SyncScope::App,
        }],
    )
}

impl Drop for ContributionTransaction {
    fn drop(&mut self) {
        if let Err(error) = self.rollback_prepared() {
            log::error!(
                "contribution transaction {} rollback failed: {error}",
                self.transaction_id
            );
        }
    }
}

fn append_mutation_facts(records: &[LocalMutationRecord]) -> Result<()> {
    let mut grouped: HashMap<String, Vec<LocalMutationRecord>> = HashMap::new();
    for record in records {
        grouped
            .entry(record.sync_root.clone())
            .or_default()
            .push(record.clone());
    }
    for (sync_root, records) in grouped {
        local_mutations::append_batch(Path::new(&sync_root), &records)?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn capture_root_mutations(
    root: &BackupRoot,
    sync_root: &Path,
    scope: SyncScope,
    base_rel: &str,
    transaction_id: &str,
    device_id: &str,
    base_hash_for: &mut dyn FnMut(&str) -> Result<Option<String>>,
    now_ms: i64,
) -> Result<Vec<LocalMutationRecord>> {
    let source = Path::new(&root.source);
    let backup = Path::new(&root.backup);
    let source_is_dir = source.is_dir();
    let backup_is_dir = root.existed && backup.is_dir();

    let mut records = Vec::new();
    if source_is_dir || backup_is_dir {
        let current = if source_is_dir {
            walk_relative_files(source)?
        } else {
            HashMap::new()
        };
        let previous = if backup_is_dir {
            walk_relative_files(backup)?
        } else {
            HashMap::new()
        };
        let mut paths: HashSet<String> = current.keys().cloned().collect();
        paths.extend(previous.keys().cloned());
        for sub_path in paths {
            let rel_path = if sub_path.is_empty() {
                base_rel.to_string()
            } else if base_rel.is_empty() {
                sub_path.clone()
            } else {
                format!("{base_rel}/{sub_path}")
            };
            if rel_path.is_empty() || !local_mutations::is_sync_business_path(&rel_path, scope) {
                continue;
            }
            let current_file = current.get(&sub_path);
            let previous_file = previous.get(&sub_path);
            let current_hash = current_file.map(|path| hash_file(path)).transpose()?;
            let previous_hash = previous_file.map(|path| hash_file(path)).transpose()?;
            if current_hash == previous_hash {
                continue;
            }
            let base_hash = base_hash_for(&rel_path)?;
            match current_hash {
                Some(content_hash) => records.push(make_mutation_record(
                    transaction_id,
                    sync_root,
                    &rel_path,
                    "upsert",
                    base_hash,
                    content_hash,
                    device_id,
                    now_ms,
                    current_file.and_then(|path| local_mutations::object_revision(path)),
                )),
                None => {
                    // 没有共同基线时不能把“本地曾经存在的文件消失”传给远端；
                    // 远端可能从未见过它，凭空 delete 会误删或制造假删除。
                    if base_hash.is_some() {
                        records.push(make_mutation_record(
                            transaction_id,
                            sync_root,
                            &rel_path,
                            "delete",
                            base_hash,
                            String::new(),
                            device_id,
                            now_ms,
                            None,
                        ));
                    }
                }
            }
        }
        return Ok(records);
    }

    if !local_mutations::is_sync_business_path(base_rel, scope) {
        return Ok(records);
    }
    let current_hash = source.is_file().then(|| hash_file(source)).transpose()?;
    let previous_hash = if root.existed && backup.is_file() {
        Some(hash_file(backup)?)
    } else {
        None
    };
    if current_hash == previous_hash {
        return Ok(records);
    }
    let base_hash = base_hash_for(base_rel)?;
    match current_hash {
        Some(content_hash) => records.push(make_mutation_record(
            transaction_id,
            sync_root,
            base_rel,
            "upsert",
            base_hash,
            content_hash,
            device_id,
            now_ms,
            source
                .is_file()
                .then(|| local_mutations::object_revision(source))
                .flatten(),
        )),
        None => {
            if base_hash.is_some() {
                records.push(make_mutation_record(
                    transaction_id,
                    sync_root,
                    base_rel,
                    "delete",
                    base_hash,
                    String::new(),
                    device_id,
                    now_ms,
                    None,
                ));
            }
        }
    }
    Ok(records)
}

fn make_mutation_record(
    transaction_id: &str,
    sync_root: &Path,
    rel_path: &str,
    op: &str,
    base_hash: Option<String>,
    content_hash: String,
    device_id: &str,
    now_ms: i64,
    object_revision: Option<u64>,
) -> LocalMutationRecord {
    let (object_type, object_id) = local_mutations::object_identity(rel_path);
    LocalMutationRecord {
        schema_version: 1,
        transaction_id: transaction_id.to_string(),
        sync_root: sync_root.to_string_lossy().into_owned(),
        path: rel_path.to_string(),
        object_type,
        object_id,
        op: op.to_string(),
        base_hash,
        content_hash,
        updated_at_ms: now_ms,
        deleted_at_ms: (op == "delete").then_some(now_ms),
        device_id: device_id.to_string(),
        object_revision,
        // 序号由账本在追加时统一分配；这里只是待追加的事实。
        seq: 0,
    }
}

fn walk_relative_files(root: &Path) -> Result<HashMap<String, PathBuf>> {
    let mut files = HashMap::new();
    for entry in walkdir::WalkDir::new(root).into_iter() {
        let entry = entry.map_err(|error| {
            Error::Io(std::io::Error::other(format!(
                "contribution transaction walk failed under {}: {error}",
                root.display()
            )))
        })?;
        if !entry.file_type().is_file() {
            continue;
        }
        let relative = entry
            .path()
            .strip_prefix(root)
            .map_err(|error| {
                Error::Io(std::io::Error::other(format!(
                    "contribution transaction path normalization failed: {error}"
                )))
            })?
            .to_string_lossy()
            .replace('\\', "/");
        files.insert(relative, entry.path().to_path_buf());
    }
    Ok(files)
}

fn hash_file(path: &Path) -> Result<String> {
    crate::sync::hash::content_md5_file(path).map_err(|error| {
        Error::Io(std::io::Error::other(format!(
            "contribution transaction hash failed for {}: {error}",
            path.display()
        )))
    })
}

/// 当前事务内暂存事件；没有活动事务时返回 `false`。
pub(crate) fn queue_active_events(events: Vec<ContributionEvent>) -> bool {
    ACTIVE_EVENTS.with(|slot| {
        let mut slot = slot.borrow_mut();
        let Some(queued) = slot.as_mut() else {
            return false;
        };
        queued.extend(events);
        true
    })
}

/// 工作区锁内恢复未完成事务。
pub(crate) fn recover_pending(app_data_root: &Path) -> Result<()> {
    let histories = recover_pending_contributions(app_data_root)?;
    let layout = GitRepoLayout::new(app_data_root.to_path_buf());
    for history in histories {
        history.complete(&layout)?;
    }
    Ok(())
}

pub(crate) struct PendingChildEmbedHistory {
    dir: PathBuf,
    changes: WorkspaceChangeSet,
}

impl PendingChildEmbedHistory {
    pub(crate) fn complete(self, layout: &GitRepoLayout) -> Result<()> {
        if project_child_embed_history(layout, &self.changes, "recover_starmap_child_embed") {
            fs::remove_dir_all(&self.dir)?;
        }
        Ok(())
    }
}

/// 先恢复对象/统计，Git 投影交给仓库初始化完成后的启动流程。
pub(crate) fn recover_pending_contributions(
    app_data_root: &Path,
) -> Result<Vec<PendingChildEmbedHistory>> {
    let root = app_data_root.join(TRANSACTIONS_ROOT);
    let mut pending_histories = Vec::new();
    if !root.is_dir() {
        return Ok(pending_histories);
    }
    let mut dirs: Vec<PathBuf> = Vec::new();
    for entry in fs::read_dir(&root)? {
        let entry = entry.map_err(|error| {
            Error::Other(format!(
                "failed to read contribution transaction directory {}: {error}",
                root.display()
            ))
        })?;
        let path = entry.path();
        if path.is_dir() {
            dirs.push(path);
        }
    }
    dirs.sort();
    for dir in dirs {
        let manifest_path = dir.join(MANIFEST_FILE);
        // 清单读取/解析失败不能猜成“未完成备份”直接删除：事务目录是唯一能
        // 解释对象备份状态的凭据，必须保留并把真实错误交回调用方。
        let content = fs::read_to_string(&manifest_path).map_err(|error| {
            Error::Other(format!(
                "failed to read contribution transaction manifest {}: {error}",
                manifest_path.display()
            ))
        })?;
        let mut manifest: ContributionTransactionManifest = serde_json::from_str(&content)
            .map_err(|error| {
                Error::Other(format!(
                    "corrupt contribution transaction manifest {}: {error}",
                    manifest_path.display()
                ))
            })?;
        match manifest.phase {
            TransactionPhase::BackingUp => {
                // 备份尚未完成，对象还没有开始修改；只清理不完整备份，
                // 绝不能拿不完整备份覆盖原始对象。删除失败说明目录仍可能
                // 有用，保留并报告。
                fs::remove_dir_all(&dir).map_err(|error| {
                    Error::Other(format!(
                        "failed to clean incomplete contribution backup {}: {error}",
                        dir.display()
                    ))
                })?;
            }
            TransactionPhase::Prepared => {
                let report = restore::restore_manifest(app_data_root, &dir, &manifest)?;
                if let Some(intent) = &manifest.child_embed_intent {
                    if let Some(changes) = intent.embed.resume_contribution_embed(
                        app_data_root,
                        &intent.library_entry_id,
                        manifest.created_at_ms,
                    )? {
                        manifest.mutations =
                            capture_recovered_child_embed_mutations(app_data_root, &manifest)?;
                        manifest.phase = TransactionPhase::ObjectApplied;
                        manifest.child_embed_history = Some(changes);
                        manifest.child_embed_intent = None;
                        atomic_write_string(&manifest_path, &serde_json::to_string(&manifest)?)?;
                        if let Some(history) = recover_applied_contribution(
                            app_data_root,
                            dir,
                            manifest_path,
                            manifest,
                        )? {
                            pending_histories.push(history);
                        }
                        continue;
                    }
                }
                if report.has_conflicts() {
                    // 不能证明如何协调的对象保留 source 与事务目录；恢复材料
                    // 是唯一能解释“备份时对象是什么”的凭据，冲突时绝不清理。
                    log::warn!(
                        "contribution transaction {} recovery kept {} conflict(s) and \
                         preserved transaction materials at {} (details in {}): {}",
                        manifest.transaction_id,
                        report.conflicts.len(),
                        dir.display(),
                        dir.join("recovery-conflicts.json").display(),
                        report.conflict_message()
                    );
                    continue;
                }
                if !report.preserved.is_empty() {
                    log::warn!(
                        "contribution transaction {} recovery restored {} object(s) and \
                         preserved {} newer/created object(s) instead of overwriting them",
                        manifest.transaction_id,
                        report.restored.len(),
                        report.preserved.len()
                    );
                }
                fs::remove_dir_all(&dir).map_err(|error| {
                    Error::Other(format!(
                        "failed to clean recovered contribution transaction {}: {error}",
                        dir.display()
                    ))
                })?;
            }
            TransactionPhase::ObjectApplied => {
                if let Some(history) =
                    recover_applied_contribution(app_data_root, dir, manifest_path, manifest)?
                {
                    pending_histories.push(history);
                }
            }
            TransactionPhase::Committed => {
                if let Some(changes) = manifest.child_embed_history {
                    pending_histories.push(PendingChildEmbedHistory { dir, changes });
                    continue;
                }
                fs::remove_dir_all(&dir).map_err(|error| {
                    Error::Other(format!(
                        "failed to clean committed contribution transaction {}: {error}",
                        dir.display()
                    ))
                })?;
            }
        }
    }
    Ok(pending_histories)
}

fn recover_applied_contribution(
    app_data_root: &Path,
    dir: PathBuf,
    manifest_path: PathBuf,
    mut manifest: ContributionTransactionManifest,
) -> Result<Option<PendingChildEmbedHistory>> {
    append_mutation_facts(&manifest.mutations)?;
    let store = ContributionStore::new(app_data_root);
    store.record_events(std::mem::take(&mut manifest.events))?;
    if let Err(error) = crate::storage::workspace_events::append_stats_event(
        app_data_root,
        &manifest.transaction_id,
        store.replay_generation(),
    ) {
        log::warn!("failed to append recovered stats workspace event: {error}");
    }
    if let Some(changes) = manifest.child_embed_history.clone() {
        manifest.phase = TransactionPhase::Committed;
        atomic_write_string(&manifest_path, &serde_json::to_string(&manifest)?)?;
        return Ok(Some(PendingChildEmbedHistory { dir, changes }));
    }
    fs::remove_dir_all(&dir).map_err(|error| {
        Error::Other(format!(
            "failed to clean applied contribution transaction {}: {error}",
            dir.display()
        ))
    })?;
    Ok(None)
}

fn copy_path(source: &Path, target: &Path) -> Result<()> {
    if source.is_dir() {
        fs::create_dir_all(target)?;
        for entry in fs::read_dir(source)? {
            let entry = entry?;
            copy_path(&entry.path(), &target.join(entry.file_name()))?;
        }
    } else {
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(source, target)?;
    }
    Ok(())
}

fn remove_path(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_dir() => {
            fs::remove_dir_all(path)?;
        }
        Ok(_) => {
            fs::remove_file(path)?;
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    Ok(())
}

#[cfg(test)]
mod child_embed_tests {
    use super::*;
    use crate::api::WriterCoreApi;
    use crate::starmap::types::StarMapPoint;

    #[test]
    fn prepared_child_embed_recovers_using_only_contribution_manifest() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let api = WriterCoreApi::new(root, root.join("projects"));
        let host = api.create_starmap("宿主", "", None).unwrap();
        let child = "sm_prepared_child";
        let embed = crate::storage::journal::starmap_child_embed::new_embed_instance_id();
        let entry = crate::starmap::library::new_entry_id();
        let lock = crate::storage::WorkspaceWriteLock::acquire(root).unwrap();
        let mut transaction = api
            .begin_starmap_child_embed_contribution_transaction(
                &host.starmap_id,
                child,
                &embed,
                &entry,
            )
            .unwrap();
        transaction
            .prepare_child_embed(
                &host.starmap_id,
                child,
                &embed,
                &entry,
                "子图",
                StarMapPoint { x: 4.0, y: 8.0 },
            )
            .unwrap();
        crate::starmap::create_nested_starmap_with_asset_entry(
            root,
            child,
            "子图",
            "",
            None,
            Some(&entry),
        )
        .unwrap();

        // 模拟子图写盘后、宿主还未 flush 时进程退出，不触发进程内 Drop 回滚。
        let dir = transaction.dir.clone();
        transaction.owns_transaction = false;
        ACTIVE_EVENTS.with(|events| events.borrow_mut().take());
        drop(transaction);
        drop(lock);

        let layout = crate::api::bootstrap::bootstrap_workspace(root).unwrap();
        let embed_path = crate::starmap::package_storage::embed_rel_path(&host.starmap_id, &embed);
        assert!(root.join(&embed_path).is_file());
        assert!(!dir.exists());
        assert!(!root.join("app-meta/child-embed-journals").exists());
        let repo = crate::storage::git_repo_layout::open_repo(&layout).unwrap();
        let tree = repo.head().unwrap().peel_to_tree().unwrap();
        assert!(tree.get_path(&embed_path).is_ok());
    }
}
