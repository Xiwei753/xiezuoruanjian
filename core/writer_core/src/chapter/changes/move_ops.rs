//! 章节跨卷移动：计划计算、journal 事务与来源目录清理。
//!
//! 从 [`super`]（changes 门面）拆出，移动协议不变：先在 `SaveTransaction`
//! 之前算好完整计划（目标文件内容、两卷 order 重写、旧卷删除条目），再把
//! 计划写入 journal 后原子提交；中断恢复只重放 journal 记录的事务 ID。

use super::*;

/// 跨卷移动的完整计划（不触碰 live 文件）。
///
/// 在 `SaveTransaction` 建事务之前算好所有目标文件内容、两卷 order 重写和
/// 旧卷删除条目，供 live 前的 journal 落盘和随后的原子提交共用。
struct ChapterMovePlan {
    /// 旧卷章节目录（相对 project_root），整棵子树从该路径消失。
    source_chapter_dir_rel: String,
    /// 旧卷章节目录绝对路径，提交后用于 best-effort 删除空壳。
    source_dir: std::path::PathBuf,
    /// 新卷章节目录里由本次事务写入的文件 `(project_root 相对路径, 内容)`。
    target_files: Vec<(String, Vec<u8>)>,
    /// 新卷章节目录里由本次事务写入的每个文件（相对 project_root）。
    target_file_rels: Vec<String>,
    /// 两卷中 order 实际变化、被事务重写的 meta `(相对路径, 内容)`。
    reordered_meta_files: Vec<(String, String)>,
    /// 两卷中 order 实际变化、被事务重写的 `chapter.meta.json`（相对 project_root）。
    reordered_meta_rels: Vec<String>,
    /// 旧卷章节目录里每个文件的删除条目（相对 project_root）。
    source_delete_rels: Vec<String>,
}

/// 计算跨卷移动的完整计划，不做任何 live 文件写入。
///
/// 校验与文件内容读取都在这里完成：
/// - 源卷/目标卷存在且不是同一卷；
/// - 源卷确实包含该章节；
/// - 目标卷章节目录不存在（`allow_existing_target` 为恢复路径的重放开关）；
/// - 新卷每个章节文件的内容（`chapter.meta.json` 改写为目标 order）；
/// - 两卷 order 实际变化的 `chapter.meta.json` 内容；
/// - 旧卷章节文件的删除条目。
#[allow(
    clippy::too_many_lines,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap
)]
fn plan_move_chapter(
    project_root: &Path,
    source_volume_id: &str,
    target_volume_id: &str,
    chapter_id: &str,
    target_index: usize,
    allow_existing_target: bool,
) -> Result<ChapterMovePlan> {
    let source_volume_id = crate::delete_guard::validate_id_segment(source_volume_id)?;
    let target_volume_id = crate::delete_guard::validate_id_segment(target_volume_id)?;
    let chapter_id = crate::delete_guard::validate_id_segment(chapter_id)?;

    if source_volume_id == target_volume_id {
        return Err(crate::error::Error::Other(
            "move_chapter_to_volume: source and target volume are the same".to_string(),
        ));
    }

    let volumes_dir = project_root.join("volumes");
    if !volumes_dir
        .join(source_volume_id)
        .join("volume.json")
        .exists()
    {
        return Err(crate::error::Error::VolumeNotFound);
    }
    if !volumes_dir
        .join(target_volume_id)
        .join("volume.json")
        .exists()
    {
        return Err(crate::error::Error::VolumeNotFound);
    }

    let source_chapters = list_chapters(project_root, source_volume_id)?;
    let target_chapters = list_chapters(project_root, target_volume_id)?;
    if !source_chapters.iter().any(|c| c.id == chapter_id) {
        return Err(crate::error::Error::ChapterNotFound);
    }

    let source_dir = volumes_dir
        .join(source_volume_id)
        .join("chapters")
        .join(chapter_id);
    let target_dir = volumes_dir
        .join(target_volume_id)
        .join("chapters")
        .join(chapter_id);
    if target_dir.exists() && !allow_existing_target {
        return Err(crate::error::Error::Other(format!(
            "move_chapter_to_volume: target already exists: {chapter_id}"
        )));
    }

    // 章节目录内可能不止 chapter.md / chapter.meta.json：同步冲突副本
    // （chapter.md.remote-conflict-*）等同样是章节数据，必须整体迁移。
    let source_files = collect_chapter_dir_files(&source_dir)?;

    // 目标卷里若已经出现该章节（恢复路径的部分提交），先排除再按目标下标插入，
    // 保证重算出的目标顺序与首次计划一致，不产生重复章节。
    let mut target_ids: Vec<String> = target_chapters
        .iter()
        .map(|c| c.id.clone())
        .filter(|id| id != chapter_id)
        .collect();
    let insert_at = target_index.min(target_ids.len());
    target_ids.insert(insert_at, chapter_id.to_string());

    let mut target_files = Vec::with_capacity(source_files.len());
    let mut target_file_rels = Vec::with_capacity(source_files.len());

    // 1) 新卷章节目录：先准备全部文件，任何删除都排在这些写入之后。
    for (rel_in_chapter, source_path) in &source_files {
        let target_path = target_dir.join(rel_in_chapter);
        let target_rel = project_relative_string(&target_path, project_root);
        let bytes = if rel_in_chapter == Path::new("chapter.meta.json") {
            let meta_str = fs::read_to_string(source_path)?;
            let mut meta: Chapter = serde_json::from_str(&meta_str)?;
            if meta.order == insert_at as i32 {
                // order 不变时原样搬运，不额外改写 meta 字节。
                meta_str.into_bytes()
            } else {
                meta.order = insert_at as i32;
                serde_json::to_string_pretty(&meta)?.into_bytes()
            }
        } else {
            fs::read(source_path)?
        };
        target_file_rels.push(target_rel.clone());
        target_files.push((target_rel, bytes));
    }

    // 2) 源卷剩余章节：与 `reorder_chapters` 一样按磁盘当前 meta 判断，
    //    只重写 order 实际变化的章节。
    let mut reordered_meta_files = Vec::new();
    let mut reordered_meta_rels = Vec::new();
    for (index, chapter) in source_chapters
        .iter()
        .filter(|c| c.id != chapter_id)
        .enumerate()
    {
        let meta_rel = chapter_meta_relative(project_root, source_volume_id, &chapter.id);
        let meta_path = project_root.join(&meta_rel);
        let mut meta: Chapter = serde_json::from_str(&fs::read_to_string(&meta_path)?)?;
        if meta.order == index as i32 {
            continue;
        }
        meta.order = index as i32;
        reordered_meta_rels.push(meta_rel.clone());
        reordered_meta_files.push((meta_rel, serde_json::to_string_pretty(&meta)?));
    }

    // 3) 目标卷原有章节：被移动章节的 order 已在第 1 步随 meta 一起写入。
    for (index, id) in target_ids.iter().enumerate() {
        if id == chapter_id {
            continue;
        }
        let meta_rel = chapter_meta_relative(project_root, target_volume_id, id);
        let meta_path = project_root.join(&meta_rel);
        let mut meta: Chapter = serde_json::from_str(&fs::read_to_string(&meta_path)?)?;
        if meta.order == index as i32 {
            continue;
        }
        meta.order = index as i32;
        reordered_meta_rels.push(meta_rel.clone());
        reordered_meta_files.push((meta_rel, serde_json::to_string_pretty(&meta)?));
    }

    // 4) 旧卷章节目录的删除条目放在所有写入之后：崩溃或中途失败时最多出现
    //    "新卷文件已就位、旧卷仍有副本"，不会出现两卷都缺文件的窗口。
    let source_delete_rels = source_files
        .iter()
        .map(|(rel_in_chapter, _)| {
            project_relative_string(&source_dir.join(rel_in_chapter), project_root)
        })
        .collect();

    Ok(ChapterMovePlan {
        source_chapter_dir_rel: project_relative_string(&source_dir, project_root),
        source_dir,
        target_files,
        target_file_rels,
        reordered_meta_files,
        reordered_meta_rels,
        source_delete_rels,
    })
}

/// 从已完成的计划构造 workspace-relative 变更集。
fn build_move_change_set(
    plan: &ChapterMovePlan,
    project_root: &Path,
    workspace_root: &Path,
) -> crate::storage::workspace_git::WorkspaceChangeSet {
    let workspace_rel = |rel: &str| {
        let absolute = project_root.join(rel);
        std::path::PathBuf::from(
            absolute
                .strip_prefix(workspace_root)
                .unwrap_or(&absolute)
                .to_string_lossy()
                .replace('\\', "/"),
        )
    };

    let mut change_set = crate::storage::workspace_git::WorkspaceChangeSet::new()
        .add_delete_tree(workspace_rel(&plan.source_chapter_dir_rel));
    for rel in &plan.target_file_rels {
        change_set = change_set.add_upsert(workspace_rel(rel));
    }
    for rel in &plan.reordered_meta_rels {
        change_set = change_set.add_upsert(workspace_rel(rel));
    }
    change_set
}

/// 用同一个 `SaveTransaction` 提交计划：先写新卷文件与两卷 order，再删旧卷文件。
///
/// manifest 在 live 文件改动前落盘；提交失败时 manifest 留在
/// `app-meta/transactions/<id>/`（Prepared），恢复扫描按它重放剩余条目。
fn apply_move_chapter_plan(project_root: &Path, plan: &ChapterMovePlan) -> Result<()> {
    let tx = move_chapter_transaction(project_root, plan)?;
    commit_move_chapter_plan(tx, plan)
}

/// 把移动计划写入 `SaveTransaction`（manifest 尚未落盘）。
///
/// 调用方可以先构造事务、拿到 `transaction_id` 写进 journal，再调用
/// [`commit_move_chapter_plan`]；这样 journal 与 manifest 在崩溃恢复时可以
/// 按同一个 ID 关联。
fn move_chapter_transaction(
    project_root: &Path,
    plan: &ChapterMovePlan,
) -> Result<crate::storage::transaction::SaveTransaction> {
    let mut tx = crate::storage::transaction::SaveTransaction::new(project_root);
    for (rel, bytes) in &plan.target_files {
        tx.add_bytes(rel, bytes)?;
    }
    for (rel, content) in &plan.reordered_meta_files {
        tx.add_file(rel, content)?;
    }
    for rel in &plan.source_delete_rels {
        tx.add_delete(rel)?;
    }
    Ok(tx)
}

/// 提交已准备好的移动事务，并尽力移除旧卷空目录。
fn commit_move_chapter_plan(
    mut tx: crate::storage::transaction::SaveTransaction,
    plan: &ChapterMovePlan,
) -> Result<()> {
    let transaction_id = tx.transaction_id().to_string();

    // 一次提交：manifest 先落盘，再写新卷文件、最后删旧卷文件。
    // 提交中途失败时 manifest 保留，恢复扫描（`scan_pending_transactions`）
    // 按它重放剩余条目即可收敛；失败前新卷文件已全部 staged，不会丢数据。
    if let Err(error) = tx.commit() {
        log::warn!(
            "move_chapter_to_volume: transaction {} commit failed, \
             prepared manifest kept under app-meta/transactions for recovery: {}",
            transaction_id,
            error
        );
        return Err(error);
    }

    // 业务事实已提交。旧目录内容已被逐文件删除，这里只清理已确认为空的
    // 目录树；源章节目录可能含嵌套子目录，必须自底向上逐层删除，否则单次
    // `remove_dir` 会因 `DirectoryNotEmpty` 永远清不掉。残留的非空内容
    // （例如并发写入的文件）保留并只记 warning，不回滚已提交的事务。
    if let Err(error) = prune_empty_source_chapter_dir(&plan.source_dir) {
        log::warn!(
            "move_chapter_to_volume: committed but failed to prune old chapter dir {}: {}",
            plan.source_dir.display(),
            error
        );
    }
    Ok(())
}

/// 清理跨卷移动完成后已确认为空的源章节目录树。
///
/// 只从最深层子目录向上调用 `fs::remove_dir` 删除**空目录**；任何意外新增的
/// 非空内容（并发写入、未纳入事务的文件）都会保留，并在最后返回错误。绝不
/// 使用 `remove_dir_all` 删除未经事务覆盖的文件，也不重新猜测要删除哪些正文
/// 文件——删除范围始终来自 plan/journal 的 `change_set`。
pub fn prune_empty_source_chapter_dir(source_dir: &Path) -> Result<()> {
    let metadata = match fs::symlink_metadata(source_dir) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.into()),
    };
    if !metadata.is_dir() {
        return Err(crate::error::Error::Other(format!(
            "prune_empty_source_chapter_dir: {} is not a directory",
            source_dir.display()
        )));
    }

    let mut dirs = Vec::new();
    let mut pending = vec![source_dir.to_path_buf()];
    while let Some(dir) = pending.pop() {
        dirs.push(dir.clone());
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            // 符号链接等非目录项不跟随；它们会让父目录删除失败并保留下来。
            if entry.file_type()?.is_dir() {
                pending.push(entry.path());
            }
        }
    }
    // 最深层优先：子目录清空后父目录才可能变空。
    dirs.sort_by_key(|dir| std::cmp::Reverse(dir.components().count()));

    let mut leftovers = Vec::new();
    for dir in dirs {
        match fs::remove_dir(&dir) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => leftovers.push(format!("{}: {}", dir.display(), error)),
        }
    }
    if !leftovers.is_empty() {
        return Err(crate::error::Error::Other(format!(
            "prune_empty_source_chapter_dir: kept non-empty entries under {}: {}",
            source_dir.display(),
            leftovers.join("; ")
        )));
    }
    if let Err(error) = crate::storage::sync_parent(source_dir) {
        log::warn!(
            "prune_empty_source_chapter_dir: fsync parent of {} failed: {}",
            source_dir.display(),
            error
        );
    }
    Ok(())
}

/// 目录树下是否仍存在任何文件（含符号链接等非目录项）。
///
/// `DeleteTree` 的完成语义是“子树里不再有文件”；残留的空目录由
/// [`prune_empty_source_chapter_dir`] 收尾，不能据此判定文件事务未执行。
fn tree_has_remaining_files(path: &Path) -> bool {
    match fs::symlink_metadata(path) {
        Ok(metadata) => {
            if !metadata.is_dir() {
                return true;
            }
        }
        // 路径已不存在：子树没有文件。
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return false,
        // 读取失败时保守地当作仍有残留，避免误判移动完成。
        Err(_) => return true,
    }

    let mut pending = vec![path.to_path_buf()];
    while let Some(dir) = pending.pop() {
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(_) => return true,
        };
        for entry in entries {
            let Ok(entry) = entry else { return true };
            match entry.file_type() {
                Ok(file_type) if file_type.is_dir() => pending.push(entry.path()),
                // 文件、符号链接或无法判定的条目都算残留。
                Ok(_) | Err(_) => return true,
            }
        }
    }
    false
}

/// 从 project_root 提取作品 ID（与 `plan_delete_chapter` 一致）。
fn project_id_from_root(project_root: &Path) -> Result<String> {
    project_root
        .file_name()
        .and_then(|n| n.to_str())
        .map(ToString::to_string)
        .ok_or_else(|| {
            crate::error::Error::Other(format!(
                "plan_move_chapter: cannot extract project_id from project_root {}",
                project_root.display()
            ))
        })
}

/// 跨卷移动章节并返回变更集与 journal token。
///
/// Issue #1051：移动现在把"新卷章节目录文件、旧卷目录文件删除、两卷 order
/// 重排"算成一个完整计划，并且**在触碰 live 文件之前**把计划写入
/// workspace change journal：
///
/// 1. 纯计算计划（校验 + 目标文件内容 + 两卷 order + 删除条目）；
/// 2. `WorkspaceChangeJournal::save_pending_move_with_token` 落盘 Pending
///    journal（含完整 `change_set` 与 `planned_move`）；
/// 3. 用同一个 `SaveTransaction` 提交文件移动；
/// 4. 提交成功后 journal 保持 `Pending`，由 API 层推进到 `LocalApplied`，
///    并在 workspace history 成功后再 `mark_history_recorded` + 清理。
///
/// 变更集只从**已计算的计划**生成，不在移动成功后重新扫盘：
///
/// - 旧卷章节目录整棵子树 `DeleteTree`；
/// - 新卷章节目录里事务真正写入的每个文件 `Upsert`（`chapter.meta.json` /
///   `chapter.md` / 同步冲突副本等）；
/// - 两卷中 order 实际被重写的 `chapter.meta.json` `Upsert`。
///
/// 提交失败时返回错误，Pending journal 与 SaveTransaction manifest 都保留，
/// 供 bootstrap 的恢复流程重放。
pub fn move_chapter_to_volume_with_changes(
    project_root: &Path,
    source_volume_id: &str,
    target_volume_id: &str,
    chapter_id: &str,
    target_index: usize,
    workspace_root: &Path,
) -> Result<(crate::storage::workspace_git::WorkspaceChangeSet, String)> {
    use crate::storage::journal::workspace_change::{
        new_token, PlannedChapterMove, WorkspaceChangeJournal,
    };

    let plan = plan_move_chapter(
        project_root,
        source_volume_id,
        target_volume_id,
        chapter_id,
        target_index,
        false,
    )?;
    let change_set = build_move_change_set(&plan, project_root, workspace_root);
    let project_id = project_id_from_root(project_root)?;
    let planned_move = PlannedChapterMove {
        project_id,
        source_volume_id: source_volume_id.to_string(),
        target_volume_id: target_volume_id.to_string(),
        chapter_id: chapter_id.to_string(),
        target_index,
    };

    let token = new_token();
    let device_id = crate::settings::load_device_info(workspace_root)
        .map(|info| info.device_id)
        .unwrap_or_default();
    // 先构造事务拿到 ID，再写 journal：恢复时 journal 与 manifest 通过同一个
    // transaction_id 关联，不能把同项目其他事务的完成状态误当本次移动完成。
    let tx = move_chapter_transaction(project_root, &plan)?;
    let transaction_id = tx.transaction_id().to_string();
    // live 前置：journal 必须早于 SaveTransaction 的第一次文件写入。
    let journal = WorkspaceChangeJournal::save_pending_move_with_token(
        workspace_root,
        &token,
        &change_set,
        &device_id,
        planned_move.clone(),
        Some(transaction_id.clone()),
    )?;

    if let Err(error) = commit_move_chapter_plan(tx, &plan) {
        log::warn!(
            "move_chapter_to_volume: file transaction failed after journal {} (Pending) \
             was written — attempting same-transaction recovery: {}",
            journal.token,
            error
        );
        // 1) 只重放与此次移动绑定的 manifest；部分条目可能已经落盘。
        // 同一作品的其他事务由各自的恢复入口处理。
        let scan =
            crate::storage::transaction::scan_pending_transaction(project_root, &transaction_id);
        for scan_error in &scan.errors {
            log::warn!(
                "move_chapter_to_volume: transaction replay for journal {}: {}",
                journal.token,
                scan_error.message
            );
        }
        // manifest 尚未完成，由同一 journal 继续重试；不能重算另一份事务，
        // 否则可能跳过存储层的快照冲突检查。
        if !scan.errors.is_empty()
            || scan
                .transactions
                .iter()
                .any(|tx| !tx.missing_files.is_empty())
        {
            return Err(error);
        }
        if recovered_move_settled(
            workspace_root,
            &change_set,
            &planned_move,
            project_root,
            &journal.token,
        ) {
            return Ok((change_set, token));
        }
        // 2) 源章节目录仍在时，按 journal 的同一计划再收敛一次；成功才允许
        //    调用方迁移编辑器身份，否则保持错误让上层拒绝继续编辑。
        let source_dir = project_root
            .join("volumes")
            .join(&planned_move.source_volume_id)
            .join("chapters")
            .join(&planned_move.chapter_id);
        if source_dir.exists() {
            if let Err(replay_error) = apply_planned_move_chapter(project_root, &planned_move) {
                log::warn!(
                    "move_chapter_to_volume: replay for journal {} failed: {}",
                    journal.token,
                    replay_error
                );
            } else if recovered_move_settled(
                workspace_root,
                &change_set,
                &planned_move,
                project_root,
                &journal.token,
            ) {
                return Ok((change_set, token));
            }
        }
        return Err(error);
    }

    Ok((change_set, token))
}

/// 恢复 Pending 的章节跨卷移动：按 journal 的 `planned_move` 重新执行文件事务。
///
/// 只允许在“源卷章节 meta 仍在、目标卷章节 meta 尚未出现”时调用。
/// 计划按当前磁盘快照重新计算，目标目录已存在时允许覆盖（部分提交后重放）；
/// 旧卷删除条目仍排在所有写入之后，重复执行收敛到同一结果。
pub fn apply_planned_move_chapter(
    project_root: &Path,
    planned: &crate::storage::journal::workspace_change::PlannedChapterMove,
) -> Result<()> {
    let plan = plan_move_chapter(
        project_root,
        &planned.source_volume_id,
        &planned.target_volume_id,
        &planned.chapter_id,
        planned.target_index,
        true,
    )?;
    apply_move_chapter_plan(project_root, &plan)
}

/// 收尾一次已完成的跨卷移动：只清理源章节的**空目录树**。
///
/// 恢复路径在 `move_change_set_complete()` 判定文件与两卷 order 均已完整后
/// 调用；残留的非空内容保留并返回错误，不重新猜测要删除哪些正文文件。
pub fn prune_planned_move_source_dir(
    project_root: &Path,
    planned: &crate::storage::journal::workspace_change::PlannedChapterMove,
) -> Result<()> {
    let source_dir = project_root
        .join("volumes")
        .join(&planned.source_volume_id)
        .join("chapters")
        .join(&planned.chapter_id);
    prune_empty_source_chapter_dir(&source_dir)
}

/// 恢复路径的完成判定：change_set 完整时顺带清理残留的空源章节目录。
///
/// 清理失败只记 warning，不回退“文件事务已完成”的事实——残留内容不会被
/// 删除，下一次启动仍会按 journal 重试收尾。
fn recovered_move_settled(
    workspace_root: &Path,
    change_set: &crate::storage::workspace_git::WorkspaceChangeSet,
    planned: &crate::storage::journal::workspace_change::PlannedChapterMove,
    project_root: &Path,
    journal_token: &str,
) -> bool {
    if !move_change_set_complete(workspace_root, change_set, planned) {
        return false;
    }
    if let Err(error) = prune_planned_move_source_dir(project_root, planned) {
        log::warn!(
            "move_chapter_to_volume: journal {} recovered but old chapter dir still has \
             contents: {}",
            journal_token,
            error
        );
    }
    true
}

/// 核对一次跨卷移动的最终磁盘状态是否与 journal/change_set 完全一致。
///
/// 不能只看两个 `chapter.meta.json` 是否存在：章节目录内可能有同步冲突副本，
/// 两卷 order 也可能只写了一部分。这里逐条检查 `Upsert` 目标存在、`Delete`
/// 目标消失、`DeleteTree` 子树里不再有文件，再验证两卷 order 连续、章节位于
/// 目标下标。`DeleteTree` 残留的空目录由
/// [`prune_empty_source_chapter_dir`] 收尾，不参与“文件事务是否完成”的判断。
///
/// `workspace_root` 是 journal 里 workspace-relative 路径的根（即 app_data_root）。
pub fn move_change_set_complete(
    workspace_root: &Path,
    change_set: &crate::storage::workspace_git::WorkspaceChangeSet,
    planned: &crate::storage::journal::workspace_change::PlannedChapterMove,
) -> bool {
    use crate::storage::workspace_git::WorkspaceHistoryChange;

    for change in &change_set.changes {
        match change {
            WorkspaceHistoryChange::Upsert(rel) => {
                if !workspace_root.join(rel).exists() {
                    return false;
                }
            }
            WorkspaceHistoryChange::Delete(rel) => {
                if workspace_root.join(rel).exists() {
                    return false;
                }
            }
            WorkspaceHistoryChange::DeleteTree(rel) => {
                if tree_has_remaining_files(&workspace_root.join(rel)) {
                    return false;
                }
            }
        }
    }

    let project_root = workspace_root.join("projects").join(&planned.project_id);
    let Ok(source_chapters) = list_chapters(&project_root, &planned.source_volume_id) else {
        return false;
    };
    if source_chapters
        .iter()
        .any(|chapter| chapter.id == planned.chapter_id)
        || !chapter_orders_are_contiguous(&source_chapters)
    {
        return false;
    }
    let Ok(target_chapters) = list_chapters(&project_root, &planned.target_volume_id) else {
        return false;
    };
    if !chapter_orders_are_contiguous(&target_chapters) {
        return false;
    }
    let Some(position) = target_chapters
        .iter()
        .position(|chapter| chapter.id == planned.chapter_id)
    else {
        return false;
    };
    // 计划阶段会把越界下标钳到末尾；恢复核验按同一规则计算期望位置。
    let expected_position = planned
        .target_index
        .min(target_chapters.len().saturating_sub(1));
    position == expected_position
}

fn chapter_orders_are_contiguous(chapters: &[crate::chapter::Chapter]) -> bool {
    chapters
        .iter()
        .enumerate()
        .all(|(index, chapter)| chapter.order == i32::try_from(index).unwrap_or(i32::MAX))
}

/// 递归列出章节目录下的所有文件，返回 `(章节目录内相对路径, 绝对路径)`。
///
/// 结果按相对路径排序，保证同一个目录快照生成的事务条目顺序稳定。
/// 非目录项一律按文件处理：符号链接等读取失败时显式返回错误，
/// 不静默跳过——跳过会让该文件在移动后从两卷都消失。
fn collect_chapter_dir_files(
    chapter_dir: &Path,
) -> Result<Vec<(std::path::PathBuf, std::path::PathBuf)>> {
    let mut files = Vec::new();
    let mut pending_dirs = vec![std::path::PathBuf::new()];
    while let Some(rel_dir) = pending_dirs.pop() {
        let abs_dir = chapter_dir.join(&rel_dir);
        for entry in fs::read_dir(&abs_dir)? {
            let entry = entry?;
            let rel_path = rel_dir.join(entry.file_name());
            if entry.file_type()?.is_dir() {
                pending_dirs.push(rel_path);
            } else {
                files.push((rel_path, entry.path()));
            }
        }
    }
    files.sort_by(|left, right| left.0.cmp(&right.0));
    Ok(files)
}

/// 把绝对路径转成相对 `project_root`、以 `/` 分隔的字符串。
///
/// `SaveTransaction` 的条目路径与包内其它调用方一致，都是相对事务根的字符串。
fn project_relative_string(path: &Path, project_root: &Path) -> String {
    path.strip_prefix(project_root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

/// 章节 `chapter.meta.json` 相对 project_root 的路径。
fn chapter_meta_relative(project_root: &Path, volume_id: &str, chapter_id: &str) -> String {
    project_relative_string(
        &project_root
            .join("volumes")
            .join(volume_id)
            .join("chapters")
            .join(chapter_id)
            .join("chapter.meta.json"),
        project_root,
    )
}
