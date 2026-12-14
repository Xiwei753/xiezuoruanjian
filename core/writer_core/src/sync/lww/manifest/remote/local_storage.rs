//! 同步清单的本地存储规划与发布状态。

use super::*;

pub(crate) fn local_manifest_storage_with_base(
    store: &ManifestStore,
    manifest: Option<&SyncManifest>,
    previous_published_root: Option<&str>,
) -> crate::Result<Vec<ManifestStorageFile>> {
    let mut files = match manifest {
        Some(manifest) => {
            let plan = store.plan_write_all(manifest, "")?;
            storage_files_from_plan(store, &plan, previous_published_root)?
        }
        None => {
            // 严格按现有本地根读取；旧固定路径索引若尚未迁移，`load_publish_files`
            // 会把它的字节带回内容寻址路径，发布时一并完成迁移。
            let Some(view) = store.load_publish_files(previous_published_root)? else {
                return Err(crate::Error::Other(format!(
                    "manifest root {} missing — refusing to publish an empty authority",
                    store.sync_root().join(store.root_rel()).display()
                )));
            };
            view.into_iter()
                .map(|(rel, bytes)| ManifestStorageFile {
                    kind: storage_kind(store, &rel),
                    rel,
                    bytes,
                })
                .collect()
        }
    };
    files.sort_by(|a, b| {
        a.kind
            .rank()
            .cmp(&b.kind.rank())
            .then_with(|| a.rel.cmp(&b.rel))
    });
    Ok(files)
}

fn storage_files_from_plan(
    store: &ManifestStore,
    plan: &ManifestWritePlan,
    previous_published_root: Option<&str>,
) -> crate::Result<Vec<ManifestStorageFile>> {
    let writes: BTreeMap<&str, &[u8]> = plan
        .writes
        .iter()
        .map(|(rel, bytes)| (rel.as_str(), bytes.as_slice()))
        .collect();
    // 最终 namespace 映射：本计划写根时取新根字节，否则取当前本地根。
    let namespaces = match writes.get(plan.root_rel.as_str()) {
        Some(bytes) => {
            let root: ManifestRoot = serde_json::from_slice(bytes).map_err(|error| {
                crate::Error::Other(format!("manifest plan root is unreadable: {error}"))
            })?;
            root.namespaces
        }
        None => store
            .load_root()?
            .map(|root| root.namespaces)
            .unwrap_or_default(),
    };
    // 发布视图重新构造根：远端 base 身份只由发布决议填写，本地血缘剥离。
    let publish_root_bytes =
        ManifestRoot::published(namespaces, previous_published_root).canonical_bytes()?;
    let mut files: Vec<ManifestStorageFile> = plan
        .reachable
        .iter()
        .map(|rel| ManifestStorageFile {
            kind: storage_kind(store, rel),
            rel: rel.clone(),
            bytes: if rel == &plan.root_rel {
                Some(publish_root_bytes.clone())
            } else {
                writes.get(rel.as_str()).map(|bytes| (*bytes).to_vec())
            },
        })
        .collect();
    files.sort_by(|a, b| {
        a.kind
            .rank()
            .cmp(&b.kind.rank())
            .then_with(|| a.rel.cmp(&b.rel))
    });
    Ok(files)
}

fn storage_kind(store: &ManifestStore, rel: &str) -> ManifestStorageKind {
    if rel == store.root_rel() {
        return ManifestStorageKind::Root;
    }
    let index_prefix = format!("{}/{}/", store.storage_dir_rel(), INDEX_DIR_NAME);
    if rel.starts_with(&index_prefix) {
        ManifestStorageKind::Index
    } else {
        ManifestStorageKind::Object
    }
}

// ── 发布 ──

/// 远端当前根的可达集合（发布端回收旧对象/索引用），并保存本轮读取的固定
/// base 根身份。
pub(crate) struct RemoteManifestState {
    /// 本轮读取的远端根原始字节；语义未变化时用它确认远端根未被并发改写。
    pub(crate) root_bytes: Vec<u8>,
    /// 远端根 canonical bytes 的 sha256（发布根 `previousRoot` 的唯一来源）。
    pub(crate) root_sha256: String,
    /// 远端旧根解析结果（namespaces 等）。
    pub(crate) root: ManifestRoot,
    /// 相对 `remote_prefix` 的 root/index/object 路径（索引用内容寻址路径）。
    pub(crate) reachable: BTreeSet<String>,
}
