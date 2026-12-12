//! 章节提交 journal：durable 决议、投影发布与崩溃恢复。
//!
//! 本模块只由 [`super`] 调用；所有路径都在 project root 的
//! `app-meta/chapter-commits/` 下。journal 是本地提交权威，`chapter.md`、
//! `chapter.meta.json` 与附加文件是可幂等重放的投影。

use std::fs;
use std::path::{Path, PathBuf};

use chrono::Utc;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::*;
use crate::chapter::calculate_word_count;

use super::publish::{publish_decided, publish_deleted};

mod commit_flow;
mod manifest;
mod recovery;

pub(crate) use commit_flow::{commit_chapter_with_guard, prepare_chapter_commit};
#[cfg(test)]
pub(crate) use ack::mark_chapter_commit_draft_ack;
pub(crate) use manifest::{
    AdditionalFilePlan, ChapterCommitManifest, ChapterCommitRecovery, ChapterSyncMutationPlan,
};
pub(crate) use recovery::pending_chapter_proof_payload;
pub(crate) use recovery::pending_chapter_proof_transactions_for_key;
pub(crate) use recovery::preserve_superseded_conflict;
use recovery::{
    chapter_transaction_manifests, project_manifest_sync_mutations,
    recover_pending_chapter_commits_for_key,
};
pub use recovery::{
    pending_chapter_draft_acks, pending_chapter_proof_transactions,
    recover_pending_chapter_commits,
};

/// journal 阶段。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChapterCommitPhase {
    /// 材料已落盘，尚未做提交决议；崩溃后可直接丢弃。
    Prepared,
    /// 决议已 durable；崩溃后按 before/after 摘要裁决。
    Decided,
    /// 正文/元数据/附加文件投影已发布。
    Applied,
    /// 所有投影完成，可清理。
    Finished,
    /// 决议期间发现更新版本，保留材料但绝不覆盖。
    Superseded,
}

pub(super) fn sha256_hex(text: &str) -> String {
    format!("{:x}", Sha256::digest(text.as_bytes()))
}

pub(super) fn md5_hex(text: &str) -> String {
    format!("{:x}", md5::compute(text.as_bytes()))
}

pub(super) fn journal_root(project_root: &Path) -> PathBuf {
    project_root.join(JOURNAL_DIR)
}

/// 每章事务目录：`chapter-commits/chapters/<volume>/<chapter>/<transaction>/`。
pub(super) fn chapter_transactions_dir(project_root: &Path, key: &ChapterKey) -> PathBuf {
    journal_root(project_root)
        .join(CHAPTERS_DIR)
        .join(&key.volume_id)
        .join(&key.chapter_id)
}

pub(super) fn chapter_transaction_dir(
    project_root: &Path,
    key: &ChapterKey,
    transaction_id: &str,
) -> PathBuf {
    chapter_transactions_dir(project_root, key).join(transaction_id)
}

/// 冲突回执文件名：只有 manifest 确定的材料全部 durable 后，归档路径才写入。
const CONFLICT_RECEIPT_FILE: &str = "conflict.json";

/// 一笔事务的冲突归档目录（normal 归档与恢复归档共用同一路径）。
pub(super) fn conflict_dir_path(project_root: &Path, transaction_id: &str) -> PathBuf {
    journal_root(project_root)
        .join(CONFLICT_DIR)
        .join(transaction_id)
}

fn project_id(project_root: &Path) -> String {
    project_root
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_string()
}

pub(super) fn chapter_relative_path(key: &ChapterKey) -> String {
    format!(
        "volumes/{}/chapters/{}/{}",
        key.volume_id, key.chapter_id, BODY_FILE
    )
}

/// 分配项目内单调提交序号。调用方必须持有章节写锁；序号只用于排序，
/// 不参与正文版本比较，因此即使回滚留下空洞也不影响正确性。
///
/// 计数器损坏或丢失时不能 `unwrap_or(0)` 重新从 1 开始，否则新 journal 会
/// 排到旧 journal 前面，证明投影顺序倒退。这里扫描已有 journal 的持久
/// 序号取最大值修复，再原子写回；扫描也只读取 manifest，不触碰正文。
fn next_commit_sequence(project_root: &Path) -> Result<u64> {
    let path = journal_root(project_root).join("sequence");
    let counter = match fs::read_to_string(&path) {
        Ok(raw) => match raw.trim().parse::<u64>() {
            Ok(value) => Some(value),
            Err(error) => {
                log::warn!(
                    "chapter commit sequence counter corrupt, rebuilding from journal: {}: {error}",
                    path.display()
                );
                None
            }
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(error.into()),
    };
    let next = match counter {
        Some(value) => value.saturating_add(1),
        // 计数器确实缺失/损坏时才扫 journal 重建；正常写入不清点全项目。
        None => max_journal_commit_sequence(project_root)?.saturating_add(1),
    };
    crate::storage::atomic_write_bytes(&path, next.to_string().as_bytes())?;
    Ok(next)
}

fn max_journal_commit_sequence(project_root: &Path) -> Result<u64> {
    let root = journal_root(project_root);
    let mut max_sequence = 0;
    for (_, manifest) in chapter_transaction_manifests(project_root)? {
        max_sequence = max_sequence.max(manifest.commit_sequence);
    }
    if !root.exists() {
        return Ok(max_sequence);
    }
    for entry in fs::read_dir(&root)? {
        let entry = entry?;
        if !entry.file_type()?.is_dir() {
            continue;
        }
        if entry.file_name().to_string_lossy() == CONFLICT_DIR {
            continue;
        }
        let manifest_path = entry.path().join("manifest.json");
        if !manifest_path.exists() {
            continue;
        }
        let Ok(manifest) =
            serde_json::from_str::<ChapterCommitManifest>(&fs::read_to_string(&manifest_path)?)
        else {
            continue;
        };
        max_sequence = max_sequence.max(manifest.commit_sequence);
    }
    Ok(max_sequence)
}

fn ensure_journal_dir(project_root: &Path) -> Result<()> {
    let root = journal_root(project_root);
    fs::create_dir_all(&root)?;
    Ok(())
}

pub(super) fn read_current(
    project_root: &Path,
    key: &ChapterKey,
) -> Result<(Chapter, String, ChapterVersion)> {
    let meta_path = key.meta_path(project_root);
    let body_path = key.body_path(project_root);
    let meta_content = match fs::read_to_string(&meta_path) {
        Ok(content) => content,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(Error::ChapterNotFound)
        }
        Err(error) => {
            return Err(Error::Other(format!(
                "failed to read chapter meta {}: {error}",
                meta_path.display()
            )))
        }
    };
    let content = match fs::read_to_string(&body_path) {
        Ok(content) => content,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(Error::ChapterNotFound)
        }
        Err(error) => {
            return Err(Error::Other(format!(
                "failed to read chapter body {}: {error}",
                body_path.display()
            )))
        }
    };
    let meta: Chapter = serde_json::from_str(&meta_content).map_err(|error| {
        Error::Other(format!(
            "invalid chapter meta {}: {error}",
            meta_path.display()
        ))
    })?;
    let version = ChapterVersion {
        object_generation: meta.object_generation.clone(),
        revision: meta.revision,
        content_sha256: sha256_hex(&content),
    };
    Ok((meta, content, version))
}

/// 读取当前章节版本。普通读取不承担 journal 恢复；恢复入口必须持有
/// workspace guard 并调用 [`read_chapter_state_recovering`]。
pub fn read_chapter_version(
    project_root: &Path,
    volume_id: &str,
    chapter_id: &str,
) -> Result<ChapterVersion> {
    read_chapter_state(project_root, volume_id, chapter_id).map(|(_, _, version)| version)
}

/// 读取正文、元数据和同一时刻的持久化版本。不会修改磁盘。
pub fn read_chapter_state(
    project_root: &Path,
    volume_id: &str,
    chapter_id: &str,
) -> Result<(Chapter, String, ChapterVersion)> {
    let key = ChapterKey::new(project_id(project_root), volume_id, chapter_id);
    read_current(project_root, &key)
}

/// 持有 workspace guard 的读取入口：先按 journal 决议恢复半提交，再读取。
pub fn read_chapter_state_recovering(
    project_root: &Path,
    guard: &crate::storage::WorkspaceWriteLock,
    volume_id: &str,
    chapter_id: &str,
) -> Result<(Chapter, String, ChapterVersion)> {
    let key = ChapterKey::new(project_id(project_root), volume_id, chapter_id);
    recover_pending_for_read(guard, project_root, &key)?;
    read_current_migrated(project_root, &key)
}

/// 持有 workspace guard 的版本读取。
pub fn read_chapter_version_recovering(
    project_root: &Path,
    guard: &crate::storage::WorkspaceWriteLock,
    volume_id: &str,
    chapter_id: &str,
) -> Result<ChapterVersion> {
    read_chapter_state_recovering(project_root, guard, volume_id, chapter_id)
        .map(|(_, _, version)| version)
}

/// 读取路径的恢复入口：调用方必须持有覆盖该项目的 workspace guard。
fn recover_pending_for_read(
    _guard: &crate::storage::WorkspaceWriteLock,
    project_root: &Path,
    key: &ChapterKey,
) -> Result<()> {
    // 只读本章定位文件；不依赖全项目 pending 探针，也不枚举其它章。
    recover_pending_chapter_commits_for_key(project_root, key)?;
    Ok(())
}

/// 完整版本 CAS：generation、revision、正文摘要三项必须同时匹配。
///
/// 任一字段为空都视为旧客户端的不完整 base，直接拒绝；旧数据必须先经过
/// [`read_current_migrated`] 在锁内补全稳定 generation/digest。
fn expected_matches(expected: &ChapterVersion, current: &ChapterVersion) -> bool {
    !expected.object_generation.is_empty()
        && !expected.content_sha256.is_empty()
        && expected.object_generation == current.object_generation
        && expected.revision == current.revision
        && expected.content_sha256 == current.content_sha256
}

/// 旧章节的稳定 generation：由 project/volume/chapter 身份派生。
fn legacy_generation(key: &ChapterKey) -> String {
    let digest = Sha256::digest(
        format!(
            "sujian-chapter:{}/{}/{}",
            key.project_id, key.volume_id, key.chapter_id
        )
        .as_bytes(),
    );
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(&digest[..16]);
    // 标记为 RFC 4122 version 5 / variant 10xx，便于诊断时识别派生身份。
    bytes[6] = (bytes[6] & 0x0f) | 0x50;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    Uuid::from_bytes(bytes).to_string()
}

/// 在锁内一次性补齐旧 meta 的稳定 generation/revision/digest。
fn read_current_migrated(
    project_root: &Path,
    key: &ChapterKey,
) -> Result<(Chapter, String, ChapterVersion)> {
    let (mut meta, content, mut version) = read_current(project_root, key)?;
    let mut changed = false;
    if meta.object_generation.is_empty() {
        // 旧对象没有 generation。用稳定对象身份派生（而非随机 UUID），
        // 保证同一旧章节在不同设备迁移后得到同一个 generation。
        meta.object_generation = legacy_generation(key);
        changed = true;
    }
    if meta.content_sha256.is_empty() {
        meta.content_sha256 = sha256_hex(&content);
        changed = true;
    }
    // 迁移只补齐 generation/digest，不推进 revision 或 updated_at。
    if changed {
        version = ChapterVersion {
            object_generation: meta.object_generation.clone(),
            revision: meta.revision,
            content_sha256: meta.content_sha256.clone(),
        };
        let json = serde_json::to_string_pretty(&meta)?;
        crate::storage::atomic_write_bytes(&key.meta_path(project_root), json.as_bytes())?;
        crate::storage::sync_dir(&key.meta_path(project_root))?;
    }
    Ok((meta, content, version))
}

/// Superseded 冲突的 durable 回执（normal 归档与恢复归档共用这一份构造）。
///
/// `before`/`actual` 都取提交决议里的真实版本：`actual` 就是决议时 live 的
/// `before`，恢复入口不再重读 live 生成第二份“猜测”的 actual。`after` 是本次
/// 想发布、但被更新版本放弃的决议。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ChapterConflictReceipt {
    transaction_id: String,
    key: ChapterKey,
    before: ChapterVersion,
    after: ChapterVersion,
    actual: ChapterVersion,
    #[serde(default)]
    expected: Option<ChapterVersion>,
    #[serde(default)]
    reason: Option<String>,
    #[serde(default)]
    pending_projections: Vec<String>,
}

impl ChapterConflictReceipt {
    fn from_manifest(manifest: &ChapterCommitManifest) -> Self {
        Self {
            transaction_id: manifest.transaction_id.clone(),
            key: manifest.key.clone(),
            before: manifest.before.clone(),
            after: manifest.after.clone(),
            actual: manifest.before.clone(),
            expected: manifest.expected.clone(),
            reason: manifest.superseded_reason.clone(),
            pending_projections: manifest.pending_projections.clone(),
        }
    }

    /// 回执是否确实是同一笔 durable 决议的产物（旧失败留下的回执不算）。
    fn matches_manifest(&self, manifest: &ChapterCommitManifest) -> bool {
        self.transaction_id == manifest.transaction_id
            && self.key == manifest.key
            && self.before == manifest.before
            && self.after == manifest.after
            && self.actual == manifest.before
            && self.reason == manifest.superseded_reason
    }

    fn write(&self, conflict_dir: &Path) -> Result<()> {
        crate::storage::atomic_write_bytes(
            &conflict_dir.join(CONFLICT_RECEIPT_FILE),
            serde_json::to_string_pretty(self)?.as_bytes(),
        )?;
        Ok(())
    }

    /// 读取归档回执；缺失或损坏都按“尚未完成归档”处理（由归档路径覆盖重建）。
    fn read(conflict_dir: &Path) -> Result<Option<Self>> {
        match fs::read_to_string(conflict_dir.join(CONFLICT_RECEIPT_FILE)) {
            Ok(raw) => Ok(serde_json::from_str(&raw).ok()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.into()),
        }
    }
}

fn write_conflict_material(
    project_root: &Path,
    request: &ChapterCommitRequest,
    current: &str,
    actual: &ChapterVersion,
    transaction_id: &str,
) -> Result<String> {
    let root = conflict_dir_path(project_root, transaction_id);
    write_conflict_material_files(
        &root,
        request.base_content.as_deref(),
        current,
        &request.content,
    )?;
    // 没有 journal 决议的 CAS 冲突没有 manifest，只能在材料目录里留版本快照；
    // Superseded 冲突的 before/actual 只由 ChapterConflictReceipt 生成一份。
    if let Some(expected) = request.expected.as_ref() {
        crate::storage::atomic_write_bytes(
            &root.join("expected.json"),
            serde_json::to_string_pretty(expected)?.as_bytes(),
        )?;
    }
    crate::storage::atomic_write_bytes(
        &root.join("actual.json"),
        serde_json::to_string_pretty(actual)?.as_bytes(),
    )?;
    crate::storage::sync_dir(&root)?;
    Ok(root.to_string_lossy().to_string())
}

/// 只写三方正文材料，不碰 CAS/空覆盖/正文投影。
fn write_conflict_material_files(
    root: &Path,
    base: Option<&str>,
    local: &str,
    incoming: &str,
) -> Result<()> {
    fs::create_dir_all(root)?;
    if let Some(base) = base {
        crate::storage::atomic_write_bytes(&root.join("base.md"), base.as_bytes())?;
    }
    crate::storage::atomic_write_bytes(&root.join("local.md"), local.as_bytes())?;
    crate::storage::atomic_write_bytes(&root.join("incoming.md"), incoming.as_bytes())?;
    Ok(())
}

/// 编辑会话冲突材料入口：只保存 Core 当前正文（local.md）、原生正文（incoming.md）、
/// 共同基线（base.md，空串也保留）与会话/版本身份，不发布正文、不做版本 CAS。
pub(crate) fn write_editor_conflict_material(
    project_root: &Path,
    request: &EditorConflictMaterialRequest,
) -> Result<EditorConflictMaterialReceipt> {
    let transaction_id = Uuid::new_v4().to_string();
    let root = journal_root(project_root)
        .join(CONFLICT_DIR)
        .join(&transaction_id);
    write_conflict_material_files(
        &root,
        request.base_content.as_deref(),
        &request.core_content,
        &request.native_content,
    )?;
    let metadata = serde_json::json!({
        "kind": "editor-session",
        "projectId": request.key.project_id,
        "volumeId": request.key.volume_id,
        "chapterId": request.key.chapter_id,
        "coreContentLen": request.core_content.len(),
        "nativeContentLen": request.native_content.len(),
        "baseContentLen": request.base_content.as_ref().map(String::len),
        "coreVersion": request.core_version,
        "localVersion": request.local_version,
        "coreSessionId": request.core_session_id,
        "localSessionId": request.local_session_id,
        "coreRevision": request.core_revision,
        "baseRevision": request.base_revision,
        "changeSequence": request.change_sequence,
        "detail": request.detail,
        "createdAt": Utc::now().to_rfc3339(),
    });
    crate::storage::atomic_write_bytes(
        &root.join("editor-session.json"),
        serde_json::to_string_pretty(&metadata)?.as_bytes(),
    )?;
    crate::storage::sync_dir(&root)?;
    Ok(EditorConflictMaterialReceipt {
        transaction_id,
        conflict_dir: root.to_string_lossy().to_string(),
        core_content_sha256: sha256_hex(&request.core_content),
        native_content_sha256: sha256_hex(&request.native_content),
    })
}

fn ensure_empty_overwrite_allowed(
    chapter_id: &str,
    old_content: &str,
    content: &str,
    allow_empty_overwrite: bool,
) -> Result<()> {
    if allow_empty_overwrite || old_content.is_empty() || !content.is_empty() {
        return Ok(());
    }
    let reason = "new_content_empty_without_allow_empty_overwrite".to_string();
    log::warn!(
        "blocked_empty_overwrite chapter_id={} old_len={} new_len={} reason={}",
        chapter_id,
        old_content.len(),
        content.len(),
        reason
    );
    Err(Error::EmptyOverwriteBlocked {
        chapter_id: chapter_id.to_string(),
        old_len: old_content.len(),
        new_len: content.len(),
        reason,
    })
}

fn additional_file_changed(project_root: &Path, relative_path: &str, content: &str) -> bool {
    let path = project_root.join(relative_path);
    match fs::read(&path) {
        Ok(existing) => existing != content.as_bytes(),
        Err(error) => {
            if error.kind() != std::io::ErrorKind::NotFound {
                log::warn!(
                    "chapter additional file read failed, rewriting: path={} error={}",
                    path.display(),
                    error
                );
            }
            true
        }
    }
}

pub(super) fn write_manifest(tx_dir: &Path, manifest: &ChapterCommitManifest) -> Result<()> {
    let json = serde_json::to_string_pretty(manifest)?;
    crate::storage::atomic_write_bytes(&tx_dir.join("manifest.json"), json.as_bytes())?;
    crate::storage::sync_dir(tx_dir)?;
    Ok(())
}

fn remove_transaction_dir(
    project_root: &Path,
    key: &ChapterKey,
    transaction_id: &str,
) -> Result<()> {
    let tx_dir = chapter_transaction_dir(project_root, key, transaction_id);
    match fs::remove_dir_all(&tx_dir) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(Error::Other(format!(
            "failed to remove chapter commit transaction {}: {error}",
            tx_dir.display()
        ))),
    }
}

mod ack;
pub use ack::{
    mark_chapter_commit_draft_acks,
    mark_chapter_commit_projections,
};

/// 把一次提交决议要投影的同步对象整理成 durable 材料（复审 #1）。
///
/// 远程同步提交（`ChapterCommitSource::Sync`）是远端内容在本地落地，不是本地
/// 业务变更，不产生任何待上传事实；纯远端删除同理，不再生成 committed deletes。
fn build_chapter_sync_mutations(
    key: &ChapterKey,
    request: &ChapterCommitRequest,
    after: &ChapterVersion,
    additional: &[AdditionalFilePlan],
    deleting: bool,
    content_changed: bool,
    meta_changed: bool,
    occurred_at_ms: i64,
    device_id: &str,
) -> Vec<ChapterSyncMutationPlan> {
    if request.source == crate::chapter::ChapterCommitSource::Sync {
        return Vec::new();
    }
    let mut plans = Vec::new();
    let body_path = chapter_relative_path(key);
    let meta_path = format!(
        "volumes/{}/chapters/{}/{}",
        key.volume_id, key.chapter_id, META_FILE
    );
    if deleting {
        for path in [body_path, meta_path] {
            plans.push(ChapterSyncMutationPlan {
                path,
                op: "delete".to_string(),
                content_hash: String::new(),
                object_revision: None,
                updated_at_ms: occurred_at_ms,
                deleted_at_ms: Some(occurred_at_ms),
                device_id: device_id.to_string(),
            });
        }
        return plans;
    }
    let created = request.mutation == ChapterMutationKind::Create;
    if content_changed || created {
        plans.push(ChapterSyncMutationPlan {
            path: body_path,
            op: "upsert".to_string(),
            content_hash: crate::sync::hash::content_md5(request.content.as_bytes()),
            object_revision: Some(after.revision),
            updated_at_ms: occurred_at_ms,
            deleted_at_ms: None,
            device_id: device_id.to_string(),
        });
    }
    if content_changed || meta_changed || created {
        plans.push(ChapterSyncMutationPlan {
            path: meta_path,
            op: "upsert".to_string(),
            // meta JSON 由发布路径按 live 当前值构造，摘要由投影时读取已落盘
            // 文件得到；决议里固定的是对象与业务版本。
            content_hash: String::new(),
            object_revision: Some(after.revision),
            updated_at_ms: occurred_at_ms,
            deleted_at_ms: None,
            device_id: device_id.to_string(),
        });
    }
    for plan in additional {
        if !crate::sync::local_mutations::is_sync_business_path(
            &plan.target_relative,
            crate::sync::types::SyncScope::Project,
        ) {
            continue;
        }
        plans.push(ChapterSyncMutationPlan {
            path: plan.target_relative.clone(),
            op: "upsert".to_string(),
            content_hash: String::new(),
            object_revision: None,
            updated_at_ms: occurred_at_ms,
            deleted_at_ms: None,
            device_id: device_id.to_string(),
        });
    }
    plans
}
