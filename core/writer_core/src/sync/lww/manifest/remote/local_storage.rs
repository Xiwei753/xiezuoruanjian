//! 同步清单的本地存储规划与发布状态。

use super::*;

/// 本轮读取的远端 base 根。
#[allow(dead_code)] // 保留入口: 协议/平台兼容保留。
pub(crate) fn local_manifest_storage(
    store: &ManifestStore,
    manifest: Option<&SyncManifest>,
) -> crate::Result<Vec<ManifestStorageFile>> {
    local_manifest_storage_with_base(store, manifest, None)
}

/// 完整发布视图，但根按本轮固定远端 base 根填写 `previousRoot`。
#[allow(dead_code)] // 保留入口: 协议/平台兼容保留。
pub(crate) fn local_manifest_storage_with_published_base(
    store: &ManifestStore,
    manifest: Option<&SyncManifest>,
    previous_published_root: Option<&str>,
) -> crate::Result<Vec<ManifestStorageFile>> {
    local_manifest_storage_with_base(store, manifest, previous_published_root)
}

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

/// 稀疏轮的增量发布视图：只返回本 delta 涉及的 objects/indexes 与根。
///
/// merge 已把 `ManifestDelta` 持久化进本地 [`ManifestStore`]（`apply_delta`
/// 并完成一次事务，本地根已指向新索引/对象。因此发布端不能再调
/// `plan_write_all` 展开完整可达集合，也不重新 `apply_delta`（那会重算全量
/// 可达集合、且只报告根变化）：这里只按 delta 涉及的 namespace/object_key
/// 从当前根取出变化文件的 identity 与字节。
///
/// - root 不存在 → `Err`（调用方回退完整入口，不发布空权威）；
/// - 只读 delta 涉及的索引与对象，未变化 object/index 不加载；
/// - 顺序 objects → indexes → root，根永远最后；
/// - 根是**发布视图**：`previousRoot` 只由远端发布决议填写，LWW batch 调用方
///   没有携带固定远端 base 根身份，因此这里不冒充任何已发布上一代（留空），
///   且不携带本地血缘（`localPreviousRoot` = None）；generation 由最终
///   namespace 映射内容派生，同一份清单内容稳定。
#[allow(dead_code)] // 保留入口: 协议/平台兼容保留。
pub(crate) fn local_manifest_storage_for_delta(
    store: &ManifestStore,
    delta: &ManifestDelta,
) -> crate::Result<Vec<ManifestStorageFile>> {
    local_manifest_storage_for_delta_with_base(store, delta, None)
}

/// 稀疏发布视图；`previous_published_root` 为本轮固定远端 base 根的 sha256。
#[allow(dead_code)] // 保留入口: 协议/平台兼容保留。
pub(crate) fn local_manifest_storage_for_delta_with_base(
    store: &ManifestStore,
    delta: &ManifestDelta,
    previous_published_root: Option<&str>,
) -> crate::Result<Vec<ManifestStorageFile>> {
    let Some(root) = store.load_root()? else {
        return Err(crate::Error::Other(format!(
            "manifest root {} is missing — refusing to publish a delta without authority",
            store.sync_root().join(store.root_rel()).display()
        )));
    };

    // namespace → 受影响 object_key 集合。upsert 与 delete 都可能让对象/
    // 索引换内容；不在 delta 里的 namespace/object 一律不碰。
    let mut affected: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut upserted: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for path in delta.upserts.keys() {
        let namespace = namespace_for_path(path);
        let key = object_key(path);
        affected
            .entry(namespace.clone())
            .or_default()
            .insert(key.clone());
        upserted.entry(namespace).or_default().insert(key);
    }
    for path in &delta.deletes {
        affected
            .entry(namespace_for_path(path))
            .or_default()
            .insert(object_key(path));
    }

    let mut files: BTreeMap<String, ManifestStorageFile> = BTreeMap::new();
    for (namespace, keys) in &affected {
        let Some(index_sha) = root.namespaces.get(namespace) else {
            if upserted.get(namespace).is_some_and(|keys| !keys.is_empty()) {
                // upsert 的 namespace 不在当前根里：本地 store 不是 delta 的
                // 超集（未应用或已损坏），发布根会丢数据 → 回退完整入口。
                return Err(crate::Error::Other(format!(
                    "manifest delta upserts namespace {namespace} that is missing from the local \
                     root — local store does not reflect the delta"
                )));
            }
            // namespace 被整段删除（对象为空）：新根不再引用它，没有索引要发布。
            continue;
        };
        let index_rel = store.index_rel(namespace, index_sha);
        let (index, index_bytes, _) = store.load_publish_index(namespace, index_sha)?;
        files.insert(
            index_rel.clone(),
            ManifestStorageFile {
                rel: index_rel,
                kind: ManifestStorageKind::Index,
                bytes: Some(index_bytes),
            },
        );
        for key in keys {
            let Some(object_sha) = index.objects.get(key) else {
                if upserted
                    .get(namespace)
                    .is_some_and(|keys| keys.contains(key))
                {
                    return Err(crate::Error::Other(format!(
                        "manifest delta upserts object key {key} (namespace {namespace}) that is \
                         missing from the local index — local store does not reflect the delta"
                    )));
                }
                // 对象被删空：索引不再引用，发布端不做任何回收。
                continue;
            };
            let rel = store.object_rel(object_sha);
            let path = store.sync_root().join(&rel);
            let bytes = std::fs::read(&path).map_err(|error| {
                crate::Error::Io(std::io::Error::new(
                    error.kind(),
                    format!(
                        "manifest object {} referenced by namespace {namespace} is not readable: \
                         {error}",
                        path.display()
                    ),
                ))
            })?;
            // 对象必须已经反映 delta：upsert 记录在、delete 路径不在。否则本地
            // store 不是 delta 的超集（merge 未持久化或存储损坏），发布根会
            // 指向旧内容 → 回退完整入口。
            let object: ManifestObject = serde_json::from_slice(&bytes).map_err(|error| {
                crate::Error::Other(format!(
                    "manifest object {} is corrupt: {error}",
                    path.display()
                ))
            })?;
            for record in delta.upserts.values() {
                if object_key(&record.path) != *key {
                    continue;
                }
                if !object.files.iter().any(|existing| existing == record) {
                    return Err(crate::Error::Other(format!(
                        "manifest object {} does not reflect delta upsert {} — local store does \
                         not reflect the delta",
                        path.display(),
                        record.path
                    )));
                }
            }
            if object.files.iter().any(|existing| {
                delta.deletes.contains(&existing.path) && object_key(&existing.path) == *key
            }) {
                return Err(crate::Error::Other(format!(
                    "manifest object {} still contains a delta delete — local store does not \
                     reflect the delta",
                    path.display()
                )));
            }
            files.insert(
                rel.clone(),
                ManifestStorageFile {
                    rel,
                    kind: ManifestStorageKind::Object,
                    bytes: Some(bytes),
                },
            );
        }
    }

    // 根是提交点，最后一项。发布视图不冒充"已发布上一代"：previousRoot 只由
    // 远端发布决议（publish_remote_manifest）按本轮读取的远端 base 根填写，
    // 这里留空；localPreviousRoot 不得进入发布视图。generation 由最终
    // namespace 映射内容派生（同内容稳定，不因随机串每轮制造伪提交）。
    let new_root = ManifestRoot::published(root.namespaces.clone(), previous_published_root);
    let root_rel = store.root_rel();
    files.insert(
        root_rel.clone(),
        ManifestStorageFile {
            rel: root_rel,
            kind: ManifestStorageKind::Root,
            bytes: Some(new_root.canonical_bytes()?),
        },
    );

    let mut files: Vec<ManifestStorageFile> = files.into_values().collect();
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
