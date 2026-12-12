//! 章节提交主流程：版本裁决、冲突裁决与投影发布。
//!
//! 从 [`super`]（journal 门面）拆出，提交协议不变：调用方必须持有工作区
//! 写锁，journal 是本地提交权威，`chapter.md` / `chapter.meta.json` 与附加
//! 文件只是可幂等重放的投影。journal 的 durable 材料（提交清单、冲突回执、
//! 投影发布记录）留在父模块，本模块只负责一次提交的裁决与落盘。

use super::*;

/// 常规章节提交入口。调用方必须传入已持有的 workspace guard；`None` 仅用于
/// 测试/纯局部导入等没有跨进程锁的场景。
pub(crate) fn commit_chapter_with_guard(
    project_root: &Path,
    guard: Option<&crate::storage::WorkspaceWriteLock>,
    request: ChapterCommitRequest,
) -> Result<ChapterCommitOutcome> {
    let current = read_state_for_commit(project_root, guard, &request.key)?;
    commit_chapter_from_state(project_root, request, current)
}

type CurrentChapter = (Chapter, String, ChapterVersion);

fn read_state_for_commit(
    project_root: &Path,
    guard: Option<&crate::storage::WorkspaceWriteLock>,
    key: &ChapterKey,
) -> Result<Option<CurrentChapter>> {
    if let Some(guard) = guard {
        recover_pending_for_read(guard, project_root, key)?;
    }
    match read_current_migrated(project_root, key) {
        Ok(state) => Ok(Some(state)),
        Err(Error::ChapterNotFound) => Ok(None),
        Err(error) => Err(error),
    }
}

/// 同一把 workspace 锁内，裁决和提交复用一次恢复后的章节快照。
pub(crate) struct PreparedChapterCommit<'a> {
    project_root: &'a Path,
    _guard: &'a crate::storage::WorkspaceWriteLock,
    key: &'a ChapterKey,
    current: Option<CurrentChapter>,
}

pub(crate) fn prepare_chapter_commit<'a>(
    project_root: &'a Path,
    guard: &'a crate::storage::WorkspaceWriteLock,
    key: &'a ChapterKey,
) -> Result<PreparedChapterCommit<'a>> {
    let current = read_state_for_commit(project_root, Some(guard), key)?;
    Ok(PreparedChapterCommit {
        project_root,
        _guard: guard,
        key,
        current,
    })
}

impl PreparedChapterCommit<'_> {
    pub(crate) fn version(&self) -> Option<&ChapterVersion> {
        self.current.as_ref().map(|(_, _, version)| version)
    }

    pub(crate) fn commit(self, request: ChapterCommitRequest) -> Result<ChapterCommitOutcome> {
        if self.key != &request.key {
            return Err(Error::Other(
                "chapter commit request key differs from prepared key".into(),
            ));
        }
        commit_chapter_from_state(self.project_root, request, self.current)
    }
}

#[allow(clippy::too_many_lines)]
fn commit_chapter_from_state(
    project_root: &Path,
    request: ChapterCommitRequest,
    current: Option<CurrentChapter>,
) -> Result<ChapterCommitOutcome> {
    let key = request.key.clone();
    let (mut meta, current, before) = match current {
        Some(state) => state,
        None if request.mutation == ChapterMutationKind::Create => {
            let mut meta = request.meta_template.clone().ok_or_else(|| {
                Error::Other(format!(
                    "chapter create requires meta template: {}/{}",
                    key.volume_id, key.chapter_id
                ))
            })?;
            meta.id = key.chapter_id.clone();
            if meta.created_at.is_empty() {
                meta.created_at = Utc::now().to_rfc3339();
            }
            meta.updated_at = request.body_updated_at.clone().unwrap_or_else(|| {
                if request.source == super::ChapterCommitSource::Sync {
                    meta.updated_at.clone()
                } else {
                    String::new()
                }
            });
            if meta.object_generation.is_empty() {
                meta.object_generation = Uuid::new_v4().to_string();
            }
            meta.revision = 0;
            meta.word_count = 0;
            meta.hash = md5_hex("");
            meta.content_sha256 = sha256_hex("");
            let before = ChapterVersion {
                object_generation: meta.object_generation.clone(),
                revision: 0,
                content_sha256: sha256_hex(""),
            };
            (meta, String::new(), before)
        }
        None => return Err(Error::ChapterNotFound),
    };
    ensure_empty_overwrite_allowed(
        &key.chapter_id,
        &current,
        &request.content,
        request.allow_empty_overwrite,
    )?;

    let transaction_id = request
        .transaction_id
        .clone()
        .unwrap_or_else(|| Uuid::new_v4().to_string());
    let deleting = request.mutation == ChapterMutationKind::Delete;
    let content_changed = deleting || current != request.content;
    let meta_changed = request
        .meta_title
        .as_ref()
        .is_some_and(|title| title != &meta.title)
        || request.meta_order.is_some_and(|order| order != meta.order)
        || request
            .meta_note
            .as_ref()
            .is_some_and(|update| update.note != meta.note);

    if let Some(expected) = request.expected.as_ref() {
        if !expected_matches(expected, &before) {
            let conflict_dir = write_conflict_material(
                project_root,
                &request,
                &current,
                &before,
                &transaction_id,
            )?;
            return Ok(ChapterCommitOutcome::Conflict(ChapterConflict {
                key,
                expected: Some(expected.clone()),
                actual: before,
                transaction_id,
                conflict_dir,
            }));
        }
    }

    let changed_additional = request
        .additional_files
        .iter()
        .filter(|(relative_path, content)| {
            additional_file_changed(project_root, relative_path, content)
        })
        .cloned()
        .collect::<Vec<_>>();

    if request.mutation != ChapterMutationKind::Create
        && !deleting
        && !content_changed
        && !meta_changed
        && changed_additional.is_empty()
        && request.proof_events.is_empty()
        && request.sync_proof_facts.is_empty()
    {
        // 纯 no-op：不创建 journal、不推进 revision/updated_at，返回磁盘真实现状。
        // 有证明事件时仍要建仅事件 journal，否则输入后还原的编辑会丢失。
        let meta_hash = md5_hex(&serde_json::to_string_pretty(&meta)?);
        return Ok(ChapterCommitOutcome::Committed(ChapterCommitReceipt {
            transaction_id,
            key,
            before: before.clone(),
            after: before,
            content_changed: false,
            content_len: current.len(),
            content_hash: md5_hex(&current),
            meta_hash,
            updated_at: meta.updated_at.clone(),
            word_count: meta.word_count,
            written_files: Vec::new(),
            pending_projections: Vec::new(),
            commit_sequence: 0,
        }));
    }

    let generation = if before.object_generation.is_empty() {
        Uuid::new_v4().to_string()
    } else {
        before.object_generation.clone()
    };
    let after = ChapterVersion {
        object_generation: generation,
        revision: if content_changed || meta_changed || deleting {
            before.revision.saturating_add(1)
        } else {
            before.revision
        },
        content_sha256: sha256_hex(&request.content),
    };
    let word_count = calculate_word_count(&request.content);
    let updated_at = if content_changed && !deleting {
        match request.body_updated_at {
            Some(ref updated_at) => updated_at.clone(),
            None if request.source == super::ChapterCommitSource::Sync
                && request.mutation == ChapterMutationKind::Create =>
            {
                meta.updated_at.clone()
            }
            None if matches!(
                request.source,
                super::ChapterCommitSource::Sync | super::ChapterCommitSource::Restore
            ) =>
            {
                String::new()
            }
            None => Utc::now().to_rfc3339(),
        }
    } else {
        meta.updated_at.clone()
    };
    meta.word_count = word_count;
    meta.hash = md5_hex(&request.content);
    meta.content_sha256 = after.content_sha256.clone();
    meta.revision = after.revision;
    if meta.object_generation.is_empty() {
        meta.object_generation = after.object_generation.clone();
    }
    meta.updated_at.clone_from(&updated_at);
    if let Some(title) = request.meta_title.as_ref() {
        meta.title = title.clone();
    }
    if let Some(order) = request.meta_order {
        meta.order = order;
    }
    if let Some(update) = &request.meta_note {
        meta.note.clone_from(&update.note);
    }

    ensure_journal_dir(project_root)?;
    let commit_sequence = next_commit_sequence(project_root)?;
    let tx_dir = chapter_transaction_dir(project_root, &key, &transaction_id);
    fs::create_dir_all(&tx_dir)?;

    // 1) 先把所有提交材料 durable 落盘（未决议，崩溃可丢弃）。
    let after_content_path = tx_dir.join(BODY_FILE);
    crate::storage::atomic_write_bytes(&after_content_path, request.content.as_bytes())?;
    let mut additional_plans = Vec::new();
    for (index, (target_relative, content)) in changed_additional.iter().enumerate() {
        let staging_filename = format!("additional_{index}");
        crate::storage::atomic_write_bytes(&tx_dir.join(&staging_filename), content.as_bytes())?;
        let target = project_root.join(target_relative);
        let before_sha256 = match fs::read(&target) {
            Ok(existing) => Some(sha256_hex(&String::from_utf8_lossy(&existing))),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => return Err(error.into()),
        };
        additional_plans.push(AdditionalFilePlan {
            target_relative: target_relative.clone(),
            staging_filename,
            before_sha256,
            sha256: sha256_hex(content),
        });
    }
    crate::storage::sync_dir(&tx_dir)?;

    // Issue #1062 1.4：删除决议必须拿到调用方传入的真实 app data root / trash
    // 路径；不再从 `project_root.ancestors()` 推断（独立 projects_root 会推错）。
    let deletion_app_data_root = if deleting {
        Some(request.app_data_root.clone().ok_or_else(|| {
            Error::Other(format!(
                "chapter delete commit has no app_data_root: tx={}, key={}/{}/{}",
                request.transaction_id.as_deref().unwrap_or("<new>"),
                key.project_id,
                key.volume_id,
                key.chapter_id
            ))
        })?)
    } else {
        None
    };
    let trash_path = if let Some(app_data_root) = deletion_app_data_root.as_ref() {
        Some(
            request
                .trash_path
                .clone()
                .unwrap_or_else(|| {
                    app_data_root.join("sync/trash").join(format!(
                        "{}_{}_{}",
                        Utc::now().timestamp_millis(),
                        Uuid::new_v4(),
                        key.chapter_id
                    ))
                })
                .to_string_lossy()
                .to_string(),
        )
    } else {
        None
    };
    // 平台草稿负责确认的原始证明事件：同一 durable 决议保存，不进入
    // pending_projections（那套由 Core 自己写统计）。只有确实存在外部持久
    // 草稿的平台（Qt）才要求 ack；Harmony 由 Core 完成投影后自行清理。
    let mut draft_ack_ids: Vec<String> = if request.draft_ack_required {
        request
            .proof_events
            .iter()
            .map(|fact| fact.event_id().to_string())
            .filter(|event_id| !event_id.is_empty())
            .collect()
    } else {
        Vec::new()
    };
    draft_ack_ids.sort();
    draft_ack_ids.dedup();
    let mut pending_projections = request.projection_ids.clone();
    for fact in &request.sync_proof_facts {
        if !pending_projections.contains(&fact.event_id) {
            pending_projections.push(fact.event_id.clone());
        }
    }
    // Issue #1065 复审 #1：同步投影材料与提交决议同时形成（Decided 之前）。
    // 只记录对象路径/op/业务版本/事务 ID；发布字节的摘要由投影时读取已落盘
    // 的目标文件得到（那正是本次决议发布的内容），不另起第二份 outbox 文件。
    let device_id = crate::sync::SyncService::load_sync_state_read_only(project_root, None)
        .map(|state| state.device_id)
        .unwrap_or_default();
    let occurred_at_ms = Utc::now().timestamp_millis();
    let sync_mutations = build_chapter_sync_mutations(
        &key,
        &request,
        &after,
        &additional_plans,
        deleting,
        content_changed,
        meta_changed,
        occurred_at_ms,
        &device_id,
    );
    let mut manifest = ChapterCommitManifest {
        schema_version: 1,
        transaction_id: transaction_id.clone(),
        project_root: project_root.to_string_lossy().to_string(),
        key: key.clone(),
        mutation: request.mutation,
        source: request.source,
        created_at_ms: occurred_at_ms,
        occurred_at_ms,
        commit_sequence,
        event_ids: request.event_ids.clone(),
        proof_events: request.proof_events.clone(),
        sync_proof_facts: request.sync_proof_facts.clone(),
        expected: request.expected.clone(),
        before: before.clone(),
        after: after.clone(),
        body_changed: content_changed,
        content_len: request.content.len(),
        content_md5: meta.hash.clone(),
        word_count,
        updated_at: updated_at.clone(),
        additional_files: additional_plans,
        phase: ChapterCommitPhase::Prepared,
        pending_projections,
        draft_ack_projections: draft_ack_ids,
        created_meta: (request.mutation == ChapterMutationKind::Create).then(|| meta.clone()),
        meta_title: request.meta_title.clone(),
        meta_order: request.meta_order,
        meta_note: request.meta_note.clone(),
        created: request.mutation == ChapterMutationKind::Create,
        deleted: deleting,
        app_data_root: deletion_app_data_root
            .as_ref()
            .map(|path| path.to_string_lossy().into_owned()),
        trash_path,
        superseded_reason: None,
        sync_mutations,
        sync_projection_done: false,
    };
    write_manifest(&tx_dir, &manifest)?;

    // 2) 决议 durable。只有这一步成功后才允许触碰 live；事务目录本身
    // 就是恢复入口，不再维护单独定位。
    manifest.phase = ChapterCommitPhase::Decided;
    write_manifest(&tx_dir, &manifest)?;

    // 3) 发布正文/元数据/附加文件投影；删除提交单独发布 trash+tombstone。
    let published = if deleting {
        publish_deleted(project_root, &tx_dir, &mut manifest)?
    } else {
        publish_decided(project_root, &tx_dir, &mut manifest)?
    };
    if !published {
        // Superseded 回执（conflict.json）已由 mark_superseded 按同一份 durable
        // manifest 归档，这里只补三方合并材料，不再另写一份 before/actual。
        let conflict_dir = conflict_dir_path(project_root, &transaction_id);
        write_conflict_material_files(
            &conflict_dir,
            request.base_content.as_deref(),
            &current,
            &request.content,
        )?;
        crate::storage::sync_dir(&conflict_dir)?;
        // 回执即将返回调用方；归档目录已 durable，源事务不再保留。
        if let Err(error) = remove_transaction_dir(project_root, &key, &transaction_id) {
            log::warn!(
                "failed to clean delivered superseded chapter commit {}: {error}",
                tx_dir.display()
            );
        }
        return Ok(ChapterCommitOutcome::Conflict(ChapterConflict {
            key,
            expected: request.expected,
            actual: before,
            transaction_id,
            conflict_dir: conflict_dir.to_string_lossy().to_string(),
        }));
    }

    // 正文已发布；仍有证明投影时定位继续指向本事务，供本次/后续该章保存
    // 按最早顺序补投影。没有待投影时才清掉正文定位。

    // 4) 先把同步投影按同一决议落进账本；投影未 durable 时 journal 保持
    //    Applied 且不删除，恢复入口用同一份 manifest.sync_mutations 重放。
    let sync_projected = project_manifest_sync_mutations(project_root, &tx_dir, &mut manifest)?;

    // 5) 无滞后投影（Core 统计投影 + 平台草稿 ack）时立即清理；否则保留
    // journal，由调用方逐条确认后清除。
    let mut pending = manifest.pending_projections.clone();
    if sync_projected && pending.is_empty() && manifest.draft_ack_projections.is_empty() {
        manifest.phase = ChapterCommitPhase::Finished;
        write_manifest(&tx_dir, &manifest)?;
        let _ = remove_transaction_dir(project_root, &key, &transaction_id);
    } else {
        // 去重，事件 ID 重发不会制造第二份 pending。
        pending.sort();
        pending.dedup();
        manifest.pending_projections = pending.clone();
        // journal 本身就是这笔事务的 durable 恢复入口：写失败直接返回，
        // 由调用方保留事务目录。
        write_manifest(&tx_dir, &manifest)?;
    }

    let written_files = {
        let mut files = Vec::new();
        if content_changed || request.mutation == ChapterMutationKind::Create {
            files.push(chapter_relative_path(&key));
        }
        if content_changed || meta_changed || request.mutation == ChapterMutationKind::Create {
            files.push(format!(
                "volumes/{}/chapters/{}/{}",
                key.volume_id, key.chapter_id, META_FILE
            ));
        }
        for plan in &manifest.additional_files {
            files.push(plan.target_relative.clone());
        }
        files
    };
    let meta_hash = if deleting {
        String::new()
    } else {
        md5_hex(&fs::read_to_string(key.meta_path(project_root))?)
    };

    Ok(ChapterCommitOutcome::Committed(ChapterCommitReceipt {
        transaction_id,
        key,
        before,
        after,
        content_changed,
        content_len: request.content.len(),
        content_hash: manifest.content_md5,
        meta_hash,
        updated_at: manifest.updated_at,
        word_count,
        written_files,
        pending_projections: pending,
        commit_sequence: manifest.commit_sequence,
    }))
}
