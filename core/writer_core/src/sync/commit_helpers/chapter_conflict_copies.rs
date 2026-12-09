//! 把真正的正文双改冲突保留为同卷下的独立章节。仅产生决定，不在这里写 live。

use super::*;
use crate::sync::path::ValidatedSyncPath;
use sha2::{Digest, Sha256};

#[derive(Default)]
pub(super) struct ConflictCopies {
    pub actions: Vec<CommitAction>,
    pub sources: ChapterSourceMap,
    /// 普通同步已带来副本或其删除事实；仅补本机回执。
    pub settled_ids: Vec<String>,
}

pub(super) fn receipt_path(chapter_id: &str) -> String {
    format!("app-meta/sync/chapter-conflict-copies/{chapter_id}.local")
}

fn copy_id(project_id: &str, original_path: &str, remote_body: &[u8]) -> String {
    let mut hash = Sha256::new();
    hash.update(b"sujian/chapter-conflict-copy/v1\0");
    hash.update(project_id.as_bytes());
    hash.update(b"\0");
    hash.update(original_path.as_bytes());
    hash.update(b"\0");
    hash.update(remote_body);
    let digest = hash.finalize();
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(&digest[..16]);
    bytes[6] = (bytes[6] & 0x0f) | 0x80; // UUID v8, SHA-256 派生身份。
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    uuid::Uuid::from_bytes(bytes).to_string()
}

fn read_if_present(path: &Path) -> crate::error::Result<Option<Vec<u8>>> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

fn matching_body(bytes: Option<Vec<u8>>, remote_hash: &str) -> Option<Vec<u8>> {
    bytes.filter(|bytes| crate::sync::hash::content_md5(bytes) == remote_hash)
}

fn remote_body(
    staging_root: &Path,
    live_root: &Path,
    path: &str,
    records: &[&SyncConflict],
) -> crate::error::Result<Option<Vec<u8>>> {
    let Some(current) = records.last() else {
        return Ok(None);
    };
    if let Some(bytes) = matching_body(
        read_if_present(&staging_root.join(path))?,
        &current.remote_hash,
    ) {
        return Ok(Some(bytes));
    }
    for record in records.iter().rev() {
        if record.remote_hash == current.remote_hash {
            if let Some(snapshot) = record.remote_snapshot_path.as_deref() {
                let snapshot = ValidatedSyncPath::new(snapshot)?;
                if let Some(bytes) = matching_body(
                    read_if_present(&live_root.join(snapshot.as_str()))?,
                    &current.remote_hash,
                ) {
                    return Ok(Some(bytes));
                }
            }
        }
    }
    Ok(None)
}

#[derive(Default)]
struct VolumeNames {
    titles: HashSet<String>,
    last_order: i32,
}

impl VolumeNames {
    fn reserve(&mut self, original: &str) -> String {
        for number in 1_u64.. {
            let title = format!("{original}（{number}）");
            if self.titles.insert(title.clone()) {
                self.last_order = self.last_order.saturating_add(1);
                return title;
            }
        }
        unreachable!("the set of chapter titles cannot exhaust u64")
    }
}

pub(super) fn prepare(
    run: &StagingRun,
    target: &TargetSyncResult,
    guard: &crate::storage::WorkspaceWriteLock,
    conflicts: &ConflictDecision,
    plan: &CommitPlan,
    sources: &ChapterSourceMap,
    decided_at_ms: i64,
) -> crate::error::Result<ConflictCopies> {
    let mut copies = ConflictCopies::default();
    let Some(project_id) = target
        .project_id
        .as_deref()
        .filter(|_| target.target_kind == "project")
    else {
        return Ok(copies);
    };
    // 同路径新决定在后，旧记录只为同一个远端版本提供已保存的快照。
    let mut by_path = std::collections::BTreeMap::<String, Vec<&SyncConflict>>::new();
    for record in conflicts
        .canonical
        .iter()
        .chain(&conflicts.existing)
        .chain(&conflicts.staging)
    {
        by_path
            .entry(record.local_path.replace('\\', "/"))
            .or_default()
            .push(record);
    }
    let live_root = run.target_live_root();
    let staging_root = run.staging_root();
    let pending_actions = &plan.content_actions;
    let mut volume_names = HashMap::<String, VolumeNames>::new();
    for (path, records) in by_path {
        let components = path.split('/').collect::<Vec<_>>();
        let ["volumes", volume_id, "chapters", chapter_id, "chapter.md"] = components.as_slice()
        else {
            continue;
        };
        ValidatedSyncPath::new(&path)?;
        if !records
            .last()
            .is_some_and(|record| record.kind == SyncConflictKind::BothChanged)
            || pending_actions.iter().any(|action| {
                matches!(action,
                CommitAction::Apply { rel_path, .. } | CommitAction::Delete { rel_path }
                if rel_path.as_path() == Path::new(&path))
            })
        {
            continue;
        }
        let Some(body) = remote_body(&staging_root, live_root, &path, &records)? else {
            continue; // 无法证明是哪一版远端正文，保留现有冲突记录。
        };
        let Ok(body_text) = std::str::from_utf8(&body) else {
            continue;
        };
        let id = copy_id(project_id, &path, &body);
        if live_root.join(receipt_path(&id)).try_exists()? {
            continue; // 用户已改名、合并或删除的副本也不重建。
        }
        let copy_path = format!("volumes/{volume_id}/chapters/{id}");
        let copy_body_path = PathBuf::from(format!("{copy_path}/chapter.md"));
        let copy_deleted = plan.decisions.iter().any(|decision| {
            decision.rel_path == copy_body_path
                && matches!(
                    decision.action,
                    "publish_delete" | "apply_remote_delete" | "confirm_delete"
                )
        }) || plan.remote_manifest.as_ref().is_some_and(|manifest| {
            manifest.files.iter().any(|record| {
                record.op == "delete" && Path::new(&record.path) == copy_body_path.as_path()
            })
        });
        if copy_deleted {
            copies.settled_ids.push(id);
            continue;
        }
        if live_root.join(&copy_path).try_exists()? {
            copies.settled_ids.push(id);
            continue;
        }
        if pending_actions.iter().any(|action| {
            matches!(action, CommitAction::Apply { rel_path, .. }
            if rel_path == &copy_body_path)
        }) {
            // 同一稳定 ID 正在随正常同步下载，不再生成第二份。
            copies.settled_ids.push(id);
            continue;
        }
        let (original, local_body, _) = match crate::chapter::commit::read_chapter_state_recovering(
            live_root, guard, volume_id, chapter_id,
        ) {
            Ok(state) => state,
            Err(crate::Error::ChapterNotFound) => continue, // 只有一份正文，仍走删除冲突处理。
            Err(error) => return Err(error),
        };
        if body_text == local_body.as_str() {
            continue;
        }
        if !volume_names.contains_key(*volume_id) {
            let mut names = VolumeNames::default();
            for chapter in crate::chapter::list_chapters(live_root, volume_id)? {
                names.titles.insert(chapter.title);
                names.last_order = names.last_order.max(chapter.order);
            }
            let volume_prefix = format!("volumes/{volume_id}/chapters/");
            for action in pending_actions {
                if let CommitAction::Apply { rel_path, content } = action {
                    if rel_path.to_str().is_some_and(|rel| {
                        rel.starts_with(&volume_prefix) && rel.ends_with("/chapter.meta.json")
                    }) {
                        let chapter: Chapter = serde_json::from_slice(content)?;
                        names.titles.insert(chapter.title);
                        names.last_order = names.last_order.max(chapter.order);
                    }
                }
            }
            volume_names.insert((*volume_id).to_string(), names);
        }
        let Some(names) = volume_names.get_mut(*volume_id) else {
            continue;
        };
        let original_meta_path = PathBuf::from(format!(
            "volumes/{volume_id}/chapters/{chapter_id}/chapter.meta.json"
        ));
        let body_sha256 = crate::chapter::content_sha256(body_text);
        let mut original_title = original.title;
        let mut body_updated_at = None;
        for action in pending_actions {
            if let CommitAction::Apply { rel_path, content } = action {
                if rel_path == &original_meta_path {
                    let incoming = serde_json::from_slice::<Chapter>(content)?;
                    body_updated_at = source_body_updated_at(&incoming, body_text, &body_sha256);
                    original_title = incoming.title;
                    break;
                }
            }
        }
        let title = names.reserve(&original_title);
        let now = chrono::Utc::now().to_rfc3339();
        let meta = Chapter {
            id: id.clone(),
            title,
            created_at: now.clone(),
            updated_at: body_updated_at
                .or_else(|| {
                    staged_body_updated_at(
                        &staging_root,
                        &original_meta_path,
                        body_text,
                        &body_sha256,
                    )
                })
                .unwrap_or_default(),
            order: names.last_order,
            word_count: crate::chapter::calculate_word_count(body_text),
            hash: crate::sync::hash::content_md5(&body),
            note: None,
            object_generation: id.clone(),
            revision: 0,
            content_sha256: body_sha256,
        };
        let source = sources
            .get(&(
                project_id.to_string(),
                (*volume_id).to_string(),
                (*chapter_id).to_string(),
            ))
            .cloned()
            .unwrap_or_else(|| (String::new(), decided_at_ms));
        copies.sources.insert(
            (project_id.to_string(), (*volume_id).to_string(), id),
            source,
        );
        copies.actions.push(CommitAction::Apply {
            rel_path: PathBuf::from(format!("{copy_path}/chapter.meta.json")),
            content: serde_json::to_vec_pretty(&meta)?,
        });
        copies.actions.push(CommitAction::Apply {
            rel_path: copy_body_path,
            content: body,
        });
    }
    Ok(copies)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn id_is_stable_for_a_saved_remote_version_but_changes_with_the_version_or_owner() {
        let path = "volumes/v1/chapters/c1/chapter.md";
        let first = copy_id("p1", path, b"remote");
        assert_eq!(first, copy_id("p1", path, b"remote"));
        assert_ne!(first, copy_id("p1", path, b"new remote"));
        assert_ne!(first, copy_id("p2", path, b"remote"));
        assert!(uuid::Uuid::parse_str(&first).is_ok());
    }

    #[test]
    fn numbering_does_not_reuse_an_existing_title() {
        let mut names = VolumeNames {
            titles: ["第一章", "第一章（1）", "第一章（3）"]
                .into_iter()
                .map(str::to_string)
                .collect(),
            last_order: 8,
        };
        assert_eq!(names.reserve("第一章"), "第一章（2）");
        assert_eq!(names.reserve("第一章"), "第一章（4）");
        assert_eq!(names.last_order, 10);
    }

    #[test]
    fn durable_commit_preserves_both_chapters_and_does_not_recreate_removed_copy() {
        use crate::sync::staging::StagingConflict;
        use crate::sync::types::SyncResult;

        let app = tempfile::tempdir().unwrap();
        let project = app.path().join("projects/p1");
        let original = crate::chapter::create_chapter(&project, "v1", "第一章").unwrap();
        crate::chapter::save_chapter(&project, "v1", &original.id, "本地正文").unwrap();
        let path = format!("volumes/v1/chapters/{}/chapter.md", original.id);
        let remote = "远端正文".as_bytes();
        let run = StagingRun::create(app.path(), project.clone()).unwrap();
        let incoming = run.staging_root().join(&path);
        crate::storage::atomic_write_bytes(&incoming, remote).unwrap();
        let plan = CommitPlan {
            conflict: vec![StagingConflict {
                rel_path: PathBuf::from(&path),
                base_hash: crate::sync::hash::content_md5(b"base"),
                local_hash: crate::sync::hash::content_md5("本地正文".as_bytes()),
                incoming_hash: crate::sync::hash::content_md5(remote),
                kind: SyncConflictKind::BothChanged,
                remote_snapshot_path: None,
                remote_graph_snapshot_dir: None,
            }],
            ..CommitPlan::default()
        };
        let target = TargetSyncResult {
            target_kind: "project".to_string(),
            project_id: Some("p1".to_string()),
            remote_prefix: "projects/p1".to_string(),
            group_id: None,
            failure_path: None,
            failure_phase: None,
            result: SyncResult::success(),
        };
        let guard = crate::storage::WorkspaceWriteLock::acquire(app.path()).unwrap();
        let first = super::super::commit_object_plan(&run, &target, &plan, &guard, "op-1").unwrap();
        assert!(matches!(first.result, TargetCommitResult::Ok));
        let id = copy_id("p1", &path, remote);
        let current = crate::chapter::read_chapter(&project, "v1", &original.id).unwrap();
        let copy = crate::chapter::read_chapter(&project, "v1", &id).unwrap();
        assert_eq!(current.content, "本地正文");
        assert_eq!(copy.content, "远端正文");
        assert_eq!(copy.meta.title, "第一章（1）");
        assert_ne!(current.meta.object_generation, copy.meta.object_generation);
        assert!(first
            .chapter_changes
            .iter()
            .any(|change| change.key.chapter_id == id));
        assert!(project.join(receipt_path(&id)).is_file());
        let latest = crate::sync::local_mutations::latest_ledger(&project).unwrap();
        assert!(latest.contains_key(&format!("volumes/v1/chapters/{id}/chapter.md")));
        assert!(latest.contains_key(&format!("volumes/v1/chapters/{id}/chapter.meta.json")));
        assert!(!latest.contains_key(&receipt_path(&id)));

        let second =
            super::super::commit_object_plan(&run, &target, &plan, &guard, "op-2").unwrap();
        assert!(matches!(second.result, TargetCommitResult::Ok));
        assert!(second.chapter_changes.is_empty());

        // 模拟用户已经移除这份副本，即使旧冲突仍存在也不重新创建。
        std::fs::remove_dir_all(project.join(format!("volumes/v1/chapters/{id}"))).unwrap();
        let third = super::super::commit_object_plan(&run, &target, &plan, &guard, "op-3").unwrap();
        assert!(matches!(third.result, TargetCommitResult::Ok));
        assert!(third.chapter_changes.is_empty());
        assert_eq!(
            crate::chapter::list_chapters(&project, "v1").unwrap().len(),
            1
        );
    }
}
