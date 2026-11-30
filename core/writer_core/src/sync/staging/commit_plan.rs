use std::path::PathBuf;

/// Commit plan — Commit 阶段对每个 staging 变化的处理决策。
///
///   拆 `content_actions` `engine_state_actions`。
/// - `content_actions`：用户内容（正文、元数据、缓存）的写回动作。
/// - `engine_state_actions`：同步引擎自身状态（最终对象索引）的写回动作。
///   `state.local.json` / `conflicts.json` 永不从 staging 复制或三方合并；
///   提交阶段只写本轮真实裁决产生的记录（Issue #1066）。
///
/// 两类最后用同一个 `SaveTransaction` 一次写回 live，不另起第二套保存路径。
#[derive(Default, Debug)]
pub struct CommitPlan {
    /// 用户内容写回动作：本地未改时应用远端内容/删除（含远端独有新增）。
    pub content_actions: Vec<CommitAction>,
    /// 引擎状态写回动作：最终对象索引（manifest，canonical JSON）。
    /// 提交阶段与正文内容在同一个 `SaveTransaction` 写回 live。
    pub engine_state_actions: Vec<CommitAction>,
    /// 需要上传的本地对象及冻结版本事实。
    ///
    /// 比较阶段一次给出基线、最终哈希、真实 mutation 序号/事务；
    /// 提交阶段只读一次内容生成发布决议，不再重新加载状态。
    pub uploads: Vec<PublishObject>,
    /// 已一致对象的基线确认：内容哈希 → 推进已确认版本；`None` → 记录删除事实。
    pub confirmations: Vec<BaselineUpdate>,
    /// 本轮裁决已经确认、不需要再发布的本地账本事实（相同内容 / 双删 /
    /// 被远端覆盖）。与内容/索引在同一个 SaveTransaction 里结算序号。
    pub settlements: Vec<crate::sync::local_mutations::PublishedMutation>,
    /// 本轮要发布删除的账本事实元数据（与 `publish_deletes` 一一对应），
    /// 推送回执确认后用于结算序号。
    pub delete_facts: Vec<crate::sync::local_mutations::PublishedMutation>,
    /// 本轮提交后远端应具有的对象索引（固定远端索引 + 本次真实决议）。
    /// 发布阶段直接用它生成远端清单，不再从 live 存储反推。
    pub remote_manifest: Option<crate::sync::types::SyncManifest>,
    /// 需要把本地删除传播到远端的对象（本地相对路径）。
    pub publish_deletes: Vec<PathBuf>,
    /// 只有本地有变化、远端未参与：保留本地（无需写盘，上传由 `uploads` 表达）。
    pub keep_local: Vec<PathBuf>,
    /// 双侧内容相同，无需操作。
    pub noop: Vec<PathBuf>,
    /// 双侧都改变且结果不同：保留双方原始内容，交给用户选择。
    pub conflict: Vec<StagingConflict>,
    /// 每个参与比较对象的最终裁决事实（Issue #1073 诊断用）。
    ///
    /// 与 `content_actions`/`uploads` 同源，提交 durable 后按这份记录发布
    /// `sync.object.result`，不再在 transfer 阶段就宣称对象已删除。
    pub decisions: Vec<ObjectDecision>,
}

/// 单个对象的最终裁决事实，供诊断导出按对象身份追踪。
#[derive(Debug, Clone)]
pub struct ObjectDecision {
    pub rel_path: PathBuf,
    /// `noop` / `publish_upsert` / `publish_delete` / `apply_remote_upsert` /
    /// `apply_remote_delete` / `confirm_delete` / `merge_graph_members` /
    /// `conflict` / `unparticipated`。
    pub action: &'static str,
    pub base_hash: Option<String>,
    pub local_hash: Option<String>,
    pub remote_hash: Option<String>,
    /// 本地对象业务版本（节点 definitionRevision / 章节 revision 等实体 JSON 的
    /// `revision`/`updatedAt`）；用于把诊断事件与 Core 决策版本对齐。
    pub object_revision: Option<u64>,
    /// 删除事实来源：`local_tombstone` / `remote_index_delete` /
    /// `remote_index_missing` / `remote_absent`；非删除裁决为 `None`。
    pub deletion_source: Option<&'static str>,
    /// 冲突语义：`both_changed` / `remote_deleted` / `local_deleted`。
    pub conflict_kind: Option<&'static str>,
}

/// 待发布对象的冻结版本事实。
#[derive(Debug, Clone)]
pub struct PublishObject {
    pub rel_path: PathBuf,
    /// 比较阶段冻结的本地内容；提交成功后同一字节进入发布决议，
    /// 不再按路径回读 live 猜内容。
    pub content: std::sync::Arc<[u8]>,
    /// 上次双方确认的内容摘要（上传决议的 precondition 基线）。
    pub base_hash: Option<String>,
    /// 本次要发布的本地内容摘要。
    pub final_hash: String,
    /// 产生该版本的本地 mutation 序号；没有账本记录时为 0。
    pub mutation_seq: u64,
    /// 该账本事实的业务修改时间；没有账本记录时取文件时间。
    pub updated_at_ms: i64,
    /// 删除时间（仅删除事实有值）。
    pub deleted_at_ms: Option<i64>,
    pub transaction_id: String,
}

/// 一次提交冻结的发布事实：上传对象、远端删除与最终远端索引。
#[derive(Debug, Default)]
pub struct PublishBatch {
    pub objects: Vec<PublishObject>,
    pub deletes: Vec<PathBuf>,
    /// 与 `deletes` 对应的账本事实（回执确认后结算序号）。
    pub delete_mutations: Vec<crate::sync::local_mutations::PublishedMutation>,
    pub manifest: Option<crate::sync::types::SyncManifest>,
}

/// 已一致对象的基线推进。
#[derive(Debug, Clone)]
pub struct BaselineUpdate {
    pub rel_path: PathBuf,
    /// `Some(hash)`：双方已确认该内容；`None`：双方已确认删除。
    pub content_hash: Option<String>,
}

/// 三方冲突的完整信息。
///
/// 保留 `rel_path` + 三方哈希，Commit 阶段映射成 `SyncConflict` 时不再丢失信息。
///
/// 字段语义：
/// - `rel_path`：incoming 内容在 staging_root 下的相对路径（也是 live target 下的相对路径）。
/// - `kind`：冲突语义（`BothChanged` 双端修改 / `RemoteDeleted` 远端删除+本地修改）。
///   `compute_commit_plan` 在 `ThreeWayResult::BothChanged` 分支按 `incoming.is_some()`
///   显式区分，不再靠 `remote_snapshot_path` 是否存在猜语义（#757）。
/// - `remote_snapshot_path`：在 commit_helpers 的 `run.cleanup()` 之前由
///   `save_conflict_copy` 填入，是相对 live_root 的快照路径（如
///   `volumes/v1/chapters/c1/chapter.md.remote-conflict-20260925-012345`）。
///   `record_staging_conflicts` 据此填 `SyncConflict.remote_snapshot_path`，
///   让 #757 冲突侧栏"用户看到什么就选择什么"——预览展示的远端正文与
///   `take_remote` 实际采用的正文是同一份。`None` 表示未保存快照（老数据兼容，
///   `take_remote` 回退 `pending_take_remote`）。`RemoteDeleted` 时恒为 `None`
///   （远端已删除，无 incoming 正文可保存）。
#[derive(Debug, Clone)]
pub struct StagingConflict {
    pub rel_path: PathBuf,
    pub base_hash: String,
    pub local_hash: String,
    pub incoming_hash: String,
    /// 冲突语义：BothChanged（双端修改）或 RemoteDeleted（远端删除+本地修改）。
    /// 不再靠 remote_snapshot_path 是否存在猜语义。
    pub kind: crate::sync::types::SyncConflictKind,
    pub remote_snapshot_path: Option<String>,
    /// graph 级 BothChanged 冲突时保存的远端整图快照目录（相对 sync_root）。
    ///
    /// **issue #902 第十四轮复核**：当 `rel_path` 是 `starmaps/<id>/graph.json`
    /// 且 `kind == BothChanged`（本地删除远端修改，用户选远端 = 恢复远端整图），
    /// `save_conflict_snapshots` 会把 staging_root 下该星图的**所有子对象文件**
    /// 复制到 `<sync_root>/.conflict-snapshot/starmaps/<id>/` 下，本字段记录该
    /// 目录相对 sync_root 的路径。`apply_starmap_graph_remote_modify` 据此恢复
    /// 远端整图。非 graph 级冲突或 `RemoteDeleted` 时为 `None`。
    pub remote_graph_snapshot_dir: Option<String>,
}

/// 单个文件的 commit 动作。
#[derive(Debug, Clone)]
pub enum CommitAction {
    /// 把 `content` 写到 `rel_path`（相对 target_root）。
    Apply { rel_path: PathBuf, content: Vec<u8> },
    /// 删除 `rel_path`（远端删除，local 没改）。
    Delete { rel_path: PathBuf },
}

///   staging commit 写回语义分类。
///
/// 与 [`ContentClass`]（远端同步语义）正交。决定 Transfer 在 staging 里产生的
/// 哪些本地状态必须写回 live：
/// - `Content`：用户内容，走三方比较/LWW 决策。
/// - `EngineState`：同步引擎自身状态（`manifest.sync.json`），直接写回 live。
/// - `Skip`：永不进 commit（.git/、full-sync-staging/、app-meta/transactions/、
///   config.local.json、secrets）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StagingCommitClass {
    /// 用户内容：正文、元数据、缓存。走三方比较/LWW 决策。
    Content,
    /// 引擎状态：`manifest.sync.json`。Transfer 在 staging 里更新了它，
    /// Commit 必须写回 live。
    EngineState,
    /// 永不进 commit：.git/、full-sync-staging/、app-meta/transactions/、
    /// config.local.json、secrets。
    Skip,
}

/// 判断路径是否为内部 Git 工件（不应被当成用户内容同步）。
///
///   规则统一到
/// [`crate::storage::workspace_paths::is_internal_git_artifact`]，
/// 本函数保留为薄包装（sync 内部仍在用），不再持有规则副本，
/// 消除 `storage/workspace_git -> sync/staging` 反向依赖。
pub(crate) fn is_internal_git_artifact(path: &str) -> bool {
    crate::storage::workspace_paths::is_internal_git_artifact(path)
}

///   按 staging commit 写回语义分类。
///
/// 与 [`crate::sync::content_class::classify_content_path`]（远端同步语义）正交。
/// `app-meta/` 下只有 `sync/manifest.sync.json`、`sync/state.local.json`、
/// `sync/conflicts.json` 是 EngineState，其余 app-meta 内容（如 transactions/、
/// logs/）不进 commit。
pub(crate) fn classify_staging_commit_path(raw_path: &str) -> StagingCommitClass {
    // Normalize backslashes to forward slashes for consistent matching on Windows
    let path = if raw_path.contains('\\') {
        std::borrow::Cow::Owned(raw_path.replace('\\', "/"))
    } else {
        std::borrow::Cow::Borrowed(raw_path)
    };

    // 永不进 commit 的内部目录（walk_commit_candidates 已跳过，这里兜底）。
    // 使用统一过滤函数判断 Git 工件。
    if is_internal_git_artifact(&path) {
        return StagingCommitClass::Skip;
    }
    if path.starts_with("full-sync-staging/") || path == "full-sync-staging" {
        return StagingCommitClass::Skip;
    }
    if path.starts_with("app-meta/transactions/") {
        return StagingCommitClass::Skip;
    }

    // EngineState：同步引擎自身状态，Transfer 在 staging 里更新了它们，Commit 必须写回 live。
    // manifest.sync.json 继续走 EngineState 直接写回（同步引擎管理的远端 LWW 元数据）。
    if path == "app-meta/sync/manifest.sync.json" {
        return StagingCommitClass::EngineState;
    }
    // state.local.json / conflicts.json 只由提交阶段按本轮真实裁决写入，
    // 永不从 staging 复制或做三方合并（Issue #1066）。
    if path == "app-meta/sync/state.local.json" || path == "app-meta/sync/conflicts.json" {
        return StagingCommitClass::Skip;
    }

    // 平台配置/凭证：不从 staging 覆盖 live（设备专属）。
    if path == "app-meta/sync/config.local.json" || path.starts_with("app-meta/sync/secrets") {
        return StagingCommitClass::Skip;
    }

    // 其余 app-meta/ 内容（logs/、stats/ 等）不进 commit。
    if path.starts_with("app-meta/") {
        return StagingCommitClass::Skip;
    }

    StagingCommitClass::Content
}

/// App group variant of the staging classifier. Group-local manifest/state/conflicts
/// are routed through this run, while the old aggregate App metadata remains a
/// read-only migration input and is never replayed by a group commit.
pub(crate) fn classify_staging_commit_path_for_group(
    raw_path: &str,
    group: &crate::sync::types::AppDataGroup,
) -> StagingCommitClass {
    let path = raw_path.replace('\\', "/");
    if path == group.local_manifest_path() {
        return StagingCommitClass::EngineState;
    }
    if path == group.local_state_path() || path == group.local_conflicts_path() {
        return StagingCommitClass::Skip;
    }

    // Legacy aggregate files can be read by group migration code but are not owned
    // by a single group and must not be written back from this staging run.
    if path == "app-meta/sync/manifest.sync.json"
        || path == "app-meta/sync/state.local.json"
        || path == "app-meta/sync/conflicts.json"
    {
        return StagingCommitClass::Skip;
    }

    if group.owns_path(&path) {
        classify_staging_commit_path(&path)
    } else {
        StagingCommitClass::Skip
    }
}

/// 比较两个 `Option<Vec<u8>>` 是否相等。
/// `None == None` → true，`None == Some(_)` → false。
pub(crate) fn opt_bytes_eq(a: &Option<Vec<u8>>, b: &Option<Vec<u8>>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => a == b,
        (None, None) => true,
        _ => false,
    }
}

/// 把 incoming 内容推入 plan 的 actions 列表。
///
/// `incoming = Some` → [`CommitAction::Apply`]；`incoming = None`（远端删除）→
/// [`CommitAction::Delete`]。按 `class` 决定推入 `content_actions` 还是
/// `engine_state_actions`。
pub(crate) fn apply_incoming(
    plan: &mut CommitPlan,
    rel: PathBuf,
    incoming: Option<Vec<u8>>,
    class: StagingCommitClass,
) {
    let action = match incoming {
        Some(content) => CommitAction::Apply {
            rel_path: rel,
            content,
        },
        None => CommitAction::Delete { rel_path: rel },
    };
    match class {
        StagingCommitClass::EngineState => plan.engine_state_actions.push(action),
        StagingCommitClass::Content => plan.content_actions.push(action),
        StagingCommitClass::Skip => {
            // classify_staging_commit_path 已过滤 Skip，不应到达此处。
            // 防御性丢弃，不写回 live。
        }
    }
}
