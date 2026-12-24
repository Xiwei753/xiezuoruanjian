//! 待重放的同步确认意图。

use super::*;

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
            // 本地章节元数据成功发布后也要保留投影基线：元数据的大多数
            // 字段（正文版本、字数、摘要、落盘时间）会随后被本地章节事务
            // 自动重写，只有业务字段（标题/顺序/备注等）代表用户修改。
            // 缺少这条基线时，下一次同步会把纯自动重写误判为本地编辑并制造
            // both_changed 冲突。
            if entry.op != "delete" && entry.path.ends_with("/chapter.meta.json") {
                if let Ok(bytes) = fs::read(sync_root.join(&entry.path)) {
                    // 只有本地文件仍等于刚发布的字节时才能用当前文件计算业务
                    // 字段哈希；发布后用户又改了章节时不能把新改动用旧远端版本
                    // 的基线“吸收”掉。
                    if crate::sync::hash::content_md5(&bytes) == entry.content_hash {
                        if let Ok(meta) =
                            serde_json::from_slice::<crate::chapter::Chapter>(&bytes)
                        {
                            if let Ok(local_fields_hash) =
                                crate::sync::chapter_mutation_plan::chapter_meta_fields_hash(
                                    &meta, &meta,
                                )
                            {
                                state.chapter_meta_baselines.insert(
                                    entry.path.clone(),
                                    crate::sync::types::ChapterMetaBaseline {
                                        remote_hash: entry.content_hash.clone(),
                                        local_fields_hash,
                                    },
                                );
                            }
                        }
                    }
                }
            }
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
