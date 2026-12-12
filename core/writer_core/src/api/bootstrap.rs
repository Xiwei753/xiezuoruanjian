//! 应用服务启动入口。
//!
//! 提供从平台初始化信息构造 `WriterAppService` 的若干变体：
//! - `open_app_service`：仅传入根目录，不注入平台服务
//! - `open_app_service_with_init`：注入 `PlatformInitDto`（含网络状态）
//! - `open_app_service_with_secure_storage`：同时注入安全存储 callback
//!
//! 这些函数是平台客户端打开 Core 的统一入口，UniFFI 通过 `#[::uniffi::export]`
//! 暴露给各平台绑定层。

use std::path::Path;
use std::sync::Arc;

use writer_platform_api::{
    get_platform_services_resolver, ConfigStore, FileConfigStore, NetworkState, PlatformInit,
    PlatformServices, SecureStorage,
};

use super::secure_storage_bridge::{wrap_secure_storage, SecureStorageProvider};
use crate::api::error::WriterError;
use crate::api::service::WriterCoreApi;
use crate::api::types::PlatformInitDto;
use crate::app_service::WriterAppService;
use crate::storage::journal::starmap_delete::ensure_starmap_tombstones_persisted;

mod local_delete;
mod starmap_object_delete;
mod workspace_change_phase;

use local_delete::*;
use starmap_object_delete::*;
use workspace_change_phase::*;

///   启动时恢复待处理的删除事务。
///
/// 在创建 `WriterAppService` 之前调用，确保崩溃前的删除事务被完成。
/// 恢复失败返回 Err（用 `?` 严格返回），让调用方决定。
///
/// recover 返回 `Vec<RecoveredProjectDelete>`，
/// 每个含待补 history 的 change-set。bootstrap 用 layout 调
/// `record_workspace_change_set` 写本地 history，成功后调
/// `ack_project_delete_history` 推进 journal 到 `HistoryRecorded` → `Completed`
/// 并清 journal。history 失败时 log::warn 并保留 journal，下次启动 recover 补记。
fn recover_storage_transactions(
    app_data_root: &Path,
    layout: &crate::storage::git_repo_layout::GitRepoLayout,
) -> std::result::Result<(), WriterError> {
    // 恢复项目删除事务（project_delete journal）。
    let recovered_list =
        crate::storage::journal::project_delete::recover_pending_delete_transactions(
            app_data_root,
        )?;
    for rec in &recovered_list {
        match crate::storage::workspace_git::record_workspace_change_set(
            layout,
            &rec.changes,
            "recover_project_delete",
        ) {
            Ok(result) => {
                if result.oid.is_some() {
                    log::debug!(
                        "recover_storage_transactions: history committed for {} ({} staged)",
                        rec.journal_token,
                        result.staged_count
                    );
                }
                // history 成功，ack 推进 journal。
                if let Err(e) = crate::storage::journal::project_delete::ack_project_delete_history(
                    app_data_root,
                    &rec.journal_token,
                ) {
                    log::warn!(
                        "recover_storage_transactions: ack failed for {}: {} — journal retained",
                        rec.journal_token,
                        e
                    );
                }
            }
            Err(e) => {
                log::warn!(
                    "recover_storage_transactions: record_workspace_change_set failed for {}: {} \
                     — journal retained, history will be补 on next startup",
                    rec.journal_token,
                    e
                );
            }
        }
    }

    // 恢复统一 workspace 变更事务（workspace_change journal）。
    recover_workspace_change_transactions(app_data_root, layout)?;

    // 恢复章节提交 journal。只扫描默认 projects 根；自定义 projects_root
    // （Android 外置目录）由章节读取路径的 pending 探针按需恢复。
    recover_chapter_commit_journals(app_data_root);

    // 恢复方星图子嵌入事务（child_embed journal）。
    let recovered_child_embeds =
        crate::storage::journal::starmap_child_embed::recover_pending_child_embed_transactions(
            app_data_root,
        )?;
    for rec in &recovered_child_embeds {
        match crate::storage::workspace_git::record_workspace_change_set(
            layout,
            &rec.changes,
            "recover_starmap_child_embed",
        ) {
            Ok(result) => {
                if result.oid.is_some() {
                    log::debug!(
                        "recover_storage_transactions: history committed for child embed {} \
                         ({} staged)",
                        rec.journal_token,
                        result.staged_count
                    );
                }
                // history 成功，推进 journal 到 Completed 并清理。
                if let Err(e) =
                    crate::storage::journal::starmap_child_embed::ack_child_embed_history(
                        app_data_root,
                        &rec.journal_token,
                    )
                {
                    log::warn!(
                        "recover_storage_transactions: ack failed for child embed {}: {} \
                         — journal retained",
                        rec.journal_token,
                        e
                    );
                }
            }
            Err(e) => {
                log::warn!(
                    "recover_storage_transactions: record_workspace_change_set failed for \
                     child embed {}: {} — journal retained, history will be补 on next startup",
                    rec.journal_token,
                    e
                );
            }
        }
    }

    // 恢复星图对象级删除事务（starmap_object_delete journal）。
    //   恢复失败时 log::warn 但不阻塞启动（best-effort），journal 保留供下次重试。
    if let Err(e) = recover_starmap_object_delete_transactions(app_data_root) {
        log::warn!(
            "recover_storage_transactions: starmap_object_delete recover failed: {} — \
             journals retained, will retry on next startup",
            e
        );
    }

    Ok(())
}

/// 恢复统一 workspace 变更事务（workspace_change journal）。
///
/// 按阶段区分处理：
/// - `Pending`: journal 落盘但本地删除未完成。先幂等完成本地删除（目标已不存在视为已完成），
///   推进到 LocalApplied，再补 history。
/// - `LocalApplied`: 本地删除已完成，补 history，推进到 HistoryRecorded，清 journal。
/// - `HistoryRecorded`: 已在 recover_unfinished 内部清理。
///
/// 不再让 Pending 直接进入 history——必须先完成本地删除。
fn recover_workspace_change_transactions(
    app_data_root: &Path,
    layout: &crate::storage::git_repo_layout::GitRepoLayout,
) -> std::result::Result<(), WriterError> {
    let recovered_changes =
        crate::storage::journal::workspace_change::recover_unfinished(app_data_root)?;
    for rec in &recovered_changes {
        let message = recover_message_for_op_type(&rec.op_type);

        // 阶段 1：如果是 Pending，先幂等完成本地删除。
        let should_continue = recover_pending_phase(app_data_root, rec);
        if !should_continue {
            continue;
        }

        // 阶段 2：LocalApplied，补 history。
        recover_local_applied_phase(app_data_root, layout, rec, message);
    }
    Ok(())
}

/// 按 journal 顺序恢复每个作品的章节提交事务。单个作品失败只记日志，
/// 不阻断工作区启动；读取该章节时 pending 探针仍会重试。
fn recover_chapter_commit_journals(app_data_root: &Path) {
    let projects_root = app_data_root.join("projects");
    let Ok(entries) = std::fs::read_dir(&projects_root) else {
        return;
    };
    for entry in entries.flatten() {
        let project_root = entry.path();
        if !project_root.is_dir() {
            continue;
        }
        match crate::chapter::commit::recover_pending_chapter_commits(&project_root) {
            Ok(recovered) => {
                for item in recovered {
                    log::info!(
                        "chapter commit recovery: tx={} chapter={}/{}/{}, after_revision={}, superseded={}, pending_projections={}, conflict_dir={}",
                        item.transaction_id,
                        item.key.project_id,
                        item.key.volume_id,
                        item.key.chapter_id,
                        item.after.revision,
                        item.superseded,
                        item.pending_projections.len(),
                        item.conflict_dir.as_deref().unwrap_or("")
                    );
                }
            }
            Err(error) => {
                log::warn!(
                    "chapter commit recovery failed for {}: {} — journal retained",
                    project_root.display(),
                    error
                );
            }
        }
    }
}

/// 应用打开 workspace 时初始化唯一 Git repo。
///
/// 本地 Git 仓库的生命周期独立于 SyncProvider — 只要 workspace 被打开，
/// Git 历史层就存在，不依赖有没有启用远端同步。
///
/// 返回对应的 `GitRepoLayout`，供调用方注入到 `WriterCoreApi`。
fn ensure_workspace_git(
    app_data_root: &Path,
) -> std::result::Result<crate::storage::git_repo_layout::GitRepoLayout, WriterError> {
    let layout = crate::storage::git_repo_layout::GitRepoLayout::new(app_data_root.to_path_buf());
    crate::storage::workspace_git::ensure_workspace_repo(&layout)?;
    // bootstrap 初始化后实际调用 recover_workspace_crash，
    // 确保打开 workspace 时自动恢复 HEAD/index 损坏。
    match crate::storage::workspace_git::recover_workspace_crash(&layout) {
        Ok(result) => {
            if result.head_was_recovered || result.index_corrupted {
                log::info!(
                    "ensure_workspace_git: recovery performed (head={}, index={})",
                    result.head_was_recovered,
                    result.index_corrupted
                );
            }
        }
        Err(e) => {
            log::warn!(
                "ensure_workspace_git: recover_workspace_crash failed: {}",
                e
            );
        }
    }
    Ok(layout)
}

/// 统一 workspace bootstrap 入口。
///
/// 封装 `ensure_workspace_git` + `recover_storage_transactions`，返回初始化好的
/// `GitRepoLayout`。`open_app_service*` 和 Linux_Qt 的 `create_core_api` 都调用
/// 这一入口，不允许桌面端自己再拼一套初始化。
///
/// - 确保 workspace Git 仓库存在（`.git`）
/// - 恢复 HEAD/index 损坏
/// - 恢复未完成的删除事务
///
/// 返回的 layout 供调用方注入到 `WriterCoreApi` / `WriterAppService`。
pub fn bootstrap_workspace(
    app_data_root: &Path,
) -> std::result::Result<crate::storage::git_repo_layout::GitRepoLayout, WriterError> {
    // 先取得工作区写锁并统一恢复 contribution transaction。恢复只在启动/
    // 工作区打开执行一次，编辑热路径取锁不再扫描目录。
    let _workspace_write_lock = crate::storage::WorkspaceWriteLock::acquire(app_data_root)?;
    let pending_histories =
        crate::writing_stats::contribution_transaction::recover_pending_contributions(
            app_data_root,
        )?;
    let layout = ensure_workspace_git(app_data_root)?;
    recover_storage_transactions(app_data_root, &layout)?;
    for history in pending_histories {
        history.complete(&layout)?;
    }
    Ok(layout)
}

/// 统一构造已 bootstrap 的 `WriterCoreApi`。
///
/// 供 Linux_Qt 等需要直接使用 `WriterCoreApi`（而非 `WriterAppService`）的
/// 平台端调用。内部走 `bootstrap_workspace` 确保 `.git` 存在、删除事务已恢复，
/// 并注入正确的 `GitRepoLayout`，不裸构造未 bootstrap 的 API。
pub fn bootstrap_core_api<P1: AsRef<Path>, P2: AsRef<Path>>(
    app_data_root: P1,
    projects_root: P2,
    sync_transport_factory: Option<writer_platform_api::SyncTransportFactory>,
    secure_storage: Option<std::sync::Arc<dyn writer_platform_api::SecureStorage>>,
) -> std::result::Result<WriterCoreApi, WriterError> {
    let app_data_root_path = app_data_root.as_ref();
    let layout = bootstrap_workspace(app_data_root_path)?;
    let api = WriterCoreApi::with_platform_services(
        app_data_root,
        projects_root,
        sync_transport_factory,
        secure_storage,
    );
    api.set_workspace_git_layout(layout);
    if let Err(e) = api.search_service_rebuild(None) {
        log::warn!("Failed to rebuild search index on bootstrap_core_api: {e}");
    }
    Ok(api)
}

/// 与 [`bootstrap_core_api`] 相同，但接受 `&PlatformInit` 以注入平台身份。
///
/// 在 API 已构造、Git layout 已注入后调用 `api.set_platform_identity`，
/// 确保写作统计事件分区和同步证明不退化为 `Desktop`。
pub fn bootstrap_core_api_with_init<P1: AsRef<Path>, P2: AsRef<Path>>(
    app_data_root: P1,
    projects_root: P2,
    sync_transport_factory: Option<writer_platform_api::SyncTransportFactory>,
    secure_storage: Option<std::sync::Arc<dyn writer_platform_api::SecureStorage>>,
    init: &writer_platform_api::PlatformInit,
) -> std::result::Result<WriterCoreApi, WriterError> {
    let app_data_root_path = app_data_root.as_ref();
    let layout = bootstrap_workspace(app_data_root_path)?;
    let api = WriterCoreApi::with_platform_services(
        app_data_root,
        projects_root,
        sync_transport_factory,
        secure_storage,
    );
    api.set_workspace_git_layout(layout);
    api.set_platform_identity(&init.device_id, init.platform);
    if let Err(e) = api.search_service_rebuild(None) {
        log::warn!("Failed to rebuild search index on bootstrap_core_api_with_init: {e}");
    }
    Ok(api)
}

/// 用已 bootstrap 的 layout 构造 `WriterCoreApi`，不执行 bootstrap。
///
/// 供平台端普通 getter 使用：用打开 workspace 时保存的 layout 快照构造 API，
/// 不再每次调用都 ensure .git + recover_storage_transactions。
/// 与 [`bootstrap_core_api`] 的区别：本函数不调用 [`bootstrap_workspace`]，
/// 调用方必须传入已 bootstrap 的 layout。
pub fn with_layout_core_api<P1: AsRef<Path>, P2: AsRef<Path>>(
    app_data_root: P1,
    projects_root: P2,
    layout: &crate::storage::git_repo_layout::GitRepoLayout,
    sync_transport_factory: Option<writer_platform_api::SyncTransportFactory>,
    secure_storage: Option<std::sync::Arc<dyn writer_platform_api::SecureStorage>>,
) -> WriterCoreApi {
    let api = WriterCoreApi::with_platform_services(
        app_data_root,
        projects_root,
        sync_transport_factory,
        secure_storage,
    );
    api.set_workspace_git_layout(layout.clone());
    api
}

/// 与 [`with_layout_core_api`] 相同，但接受 `&PlatformInit` 以注入平台身份。
///
/// 使用 `set_platform_identity_memory`（纯内存注入），不执行磁盘 I/O 或
/// 证明迁移。完整的持久化身份纠正只在 `bootstrap_core_api_with_init`
/// 或 `with_layout_core_api_with_init_persistent` 真正打开工作区时执行一次。
pub fn with_layout_core_api_with_init<P1: AsRef<Path>, P2: AsRef<Path>>(
    app_data_root: P1,
    projects_root: P2,
    layout: &crate::storage::git_repo_layout::GitRepoLayout,
    sync_transport_factory: Option<writer_platform_api::SyncTransportFactory>,
    secure_storage: Option<std::sync::Arc<dyn writer_platform_api::SecureStorage>>,
    init: &writer_platform_api::PlatformInit,
) -> WriterCoreApi {
    let api = WriterCoreApi::with_platform_services(
        app_data_root,
        projects_root,
        sync_transport_factory,
        secure_storage,
    );
    api.set_workspace_git_layout(layout.clone());
    api.set_platform_identity_memory(&init.device_id, init.platform);
    api
}

/// 与 [`with_layout_core_api_with_init`] 相同，但执行完整的持久化身份纠正
///（`set_platform_identity`，含 `reconcile_platform_identity` 和旧同步证明
/// 记录的一次性迁移）。
///
/// 只在打开/切换工作区时调用一次。热路径请用
/// [`with_layout_core_api_with_init`]（纯内存注入）。
pub fn with_layout_core_api_with_init_persistent<P1: AsRef<Path>, P2: AsRef<Path>>(
    app_data_root: P1,
    projects_root: P2,
    layout: &crate::storage::git_repo_layout::GitRepoLayout,
    sync_transport_factory: Option<writer_platform_api::SyncTransportFactory>,
    secure_storage: Option<std::sync::Arc<dyn writer_platform_api::SecureStorage>>,
    init: &writer_platform_api::PlatformInit,
) -> WriterCoreApi {
    let api = WriterCoreApi::with_platform_services(
        app_data_root,
        projects_root,
        sync_transport_factory,
        secure_storage,
    );
    api.set_workspace_git_layout(layout.clone());
    api.set_platform_identity(&init.device_id, init.platform);
    api
}

/// 仅凭根目录打开服务，不注入平台能力。
pub fn open_app_service(
    app_data_root: String,
    projects_root: String,
) -> std::result::Result<Arc<WriterAppService>, WriterError> {
    crate::storage::git_runtime::ensure_initialized()?;
    // 统一 workspace bootstrap：确保 .git 存在、恢复未完成删除事务。
    let layout = bootstrap_workspace(Path::new(&app_data_root))?;
    let service = Arc::new(WriterAppService::new(app_data_root, projects_root));
    // 注入 bootstrap 计算的 layout 到 API 层。
    service.set_workspace_git_layout(layout);
    if let Err(e) = service.rebuild_search_index(None) {
        log::warn!("Failed to rebuild search index on open_app_service: {e}");
    }
    Ok(service)
}

/// 注入平台初始化信息打开服务。
pub fn open_app_service_with_init(
    app_data_root: String,
    projects_root: String,
    init: PlatformInitDto,
) -> std::result::Result<Arc<WriterAppService>, WriterError> {
    let platform_init: PlatformInit = init.clone().into();
    crate::storage::git_runtime::ensure_initialized()?;
    crate::storage::git_runtime::set_platform_tls_trust(
        platform_init.tls_ca_bundle.clone(),
        platform_init.tls_ca_dir.clone(),
        platform_init.tls_ca_required,
    );
    // 统一 workspace bootstrap：确保 .git 存在、恢复未完成删除事务。
    let layout = bootstrap_workspace(Path::new(&app_data_root))?;
    let network_state: NetworkState = init.into();

    let services = if let Some(resolver) = get_platform_services_resolver() {
        resolver.resolve(&platform_init, &network_state)
    } else {
        let config_dir = platform_init.app_data_dir.join("config");
        let config_store: Option<Box<dyn ConfigStore>> =
            Some(Box::new(FileConfigStore::new(config_dir)));

        PlatformServices {
            init: platform_init,
            config_store,
            secure_storage: None,
            network_state: Some(network_state),
            sync_transport_factory: None,
        }
    };

    let service = Arc::new(WriterAppService::with_platform_services(
        app_data_root,
        projects_root,
        services,
    ));
    // 注入 bootstrap 计算的 layout 到 API 层。
    service.set_workspace_git_layout(layout);
    if let Err(e) = service.rebuild_search_index(None) {
        log::warn!("Failed to rebuild search index on open_app_service_with_init: {e}");
    }
    Ok(service)
}

/// 注入完整 `PlatformServices` 打开服务。
///
/// 供 Harmony 等需要直接注入已组装 `PlatformServices`（含 `SyncTransportFactory`）
/// 的平台端调用。内部走 `bootstrap_workspace` 确保 `.git` 存在、删除事务已恢复，
/// 并注入正确的 `GitRepoLayout`，不裸构造未 bootstrap 的服务。
pub fn open_app_service_with_services(
    app_data_root: String,
    projects_root: String,
    services: PlatformServices,
) -> std::result::Result<Arc<WriterAppService>, WriterError> {
    crate::storage::git_runtime::ensure_initialized()?;
    crate::storage::git_runtime::set_platform_tls_trust(
        services.init.tls_ca_bundle.clone(),
        services.init.tls_ca_dir.clone(),
        services.init.tls_ca_required,
    );
    let layout = bootstrap_workspace(Path::new(&app_data_root))?;
    let service = Arc::new(WriterAppService::with_platform_services(
        app_data_root,
        projects_root,
        services,
    ));
    service.set_workspace_git_layout(layout);
    if let Err(e) = service.rebuild_search_index(None) {
        log::warn!("Failed to rebuild search index on open_app_service_with_services: {e}");
    }
    Ok(service)
}

/// 注入平台初始化信息与安全存储 callback 打开服务。
#[::uniffi::export]
pub fn open_app_service_with_secure_storage(
    app_data_root: String,
    projects_root: String,
    init: PlatformInitDto,
    secure_storage: Option<Box<dyn SecureStorageProvider>>,
) -> std::result::Result<Arc<WriterAppService>, WriterError> {
    let platform_init: PlatformInit = init.clone().into();
    crate::storage::git_runtime::ensure_initialized()?;
    crate::storage::git_runtime::set_platform_tls_trust(
        platform_init.tls_ca_bundle.clone(),
        platform_init.tls_ca_dir.clone(),
        platform_init.tls_ca_required,
    );
    // 统一 workspace bootstrap：确保 .git 存在、恢复未完成删除事务。
    let layout = bootstrap_workspace(Path::new(&app_data_root))?;
    let network_state: NetworkState = init.into();

    let secure_storage_impl: Option<Box<dyn SecureStorage>> =
        secure_storage.map(wrap_secure_storage);

    let config_dir = platform_init.app_data_dir.join("config");
    let config_store: Option<Box<dyn ConfigStore>> =
        Some(Box::new(FileConfigStore::new(config_dir)));

    let services = if let Some(resolver) = get_platform_services_resolver() {
        let mut resolved = resolver.resolve(&platform_init, &network_state);
        if secure_storage_impl.is_some() {
            resolved.secure_storage = secure_storage_impl;
        }
        resolved
    } else {
        PlatformServices {
            init: platform_init,
            config_store,
            secure_storage: secure_storage_impl,
            network_state: Some(network_state),
            sync_transport_factory: None,
        }
    };

    let service = Arc::new(WriterAppService::with_platform_services(
        app_data_root,
        projects_root,
        services,
    ));
    // 注入 bootstrap 计算的 layout 到 API 层。
    service.set_workspace_git_layout(layout);
    if let Err(e) = service.rebuild_search_index(None) {
        log::warn!("Failed to rebuild search index on open_app_service_with_secure_storage: {e}");
    }
    Ok(service)
}
