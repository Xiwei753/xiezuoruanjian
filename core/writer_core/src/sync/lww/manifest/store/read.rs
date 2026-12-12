//! 同步清单的读取、校验与删除规划。

use super::*;

impl ManifestStore {
    pub(crate) fn read_optional_bytes(&self, rel: &str) -> crate::Result<Option<Vec<u8>>> {
        let path = self.sync_root.join(rel);
        match std::fs::read(&path) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(crate::Error::Io(std::io::Error::new(
                error.kind(),
                format!("read manifest storage file {}: {error}", path.display()),
            ))),
        }
    }

    pub(crate) fn read_required_bytes(&self, rel: &str, kind: &str) -> crate::Result<Vec<u8>> {
        match self.read_optional_bytes(rel)? {
            Some(bytes) => Ok(bytes),
            None => Err(crate::Error::Other(format!(
                "manifest {kind} {} is missing",
                self.sync_root.join(rel).display()
            ))),
        }
    }

    pub(crate) fn read_verified_index(
        &self,
        namespace: &str,
        expected_sha: &str,
    ) -> crate::Result<ManifestIndex> {
        self.read_verified_index_with_bytes(namespace, expected_sha)
            .map(|(index, _, _)| index)
    }

    /// 读取索引并校验 sha256 / 结构；同时返回原始字节与是否来自旧固定路径。
    pub(crate) fn read_verified_index_with_bytes(
        &self,
        namespace: &str,
        expected_sha: &str,
    ) -> crate::Result<(ManifestIndex, Vec<u8>, bool)> {
        let (bytes, path, used_legacy) = self.read_index_bytes(namespace, expected_sha)?;
        let origin = path.display().to_string();
        let index: ManifestIndex = serde_json::from_slice(&bytes).map_err(|error| {
            crate::Error::Other(format!(
                "manifest index {origin} (namespace {namespace}, sha256 {expected_sha}) is corrupt: {error}"
            ))
        })?;
        index.validate(&origin, namespace)?;
        Ok((index, bytes, used_legacy))
    }

    /// 内容寻址路径优先；缺失时回退 87b15f2 的固定路径（一次性迁移读取）。
    ///
    /// 两种布局都必须让内容 sha256 等于 root 记录的 sha，否则 `Err`；都找不到
    /// 同样 `Err`（消息带 namespace、sha、两条路径），绝不静默当成空索引。
    pub(crate) fn read_index_bytes(
        &self,
        namespace: &str,
        expected_sha: &str,
    ) -> crate::Result<(Vec<u8>, PathBuf, bool)> {
        if !is_sha256_hex(expected_sha) {
            return Err(crate::Error::Other(format!(
                "manifest root references invalid index sha256 for namespace {namespace}: {expected_sha}"
            )));
        }
        let hashed_path = self.sync_root.join(self.index_rel(namespace, expected_sha));
        match std::fs::read(&hashed_path) {
            Ok(bytes) => {
                self.verify_index_sha(namespace, expected_sha, &bytes, &hashed_path)?;
                Ok((bytes, hashed_path, false))
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                let legacy_path = self.sync_root.join(self.legacy_index_rel(namespace));
                match std::fs::read(&legacy_path) {
                    Ok(bytes) => {
                        self.verify_index_sha(namespace, expected_sha, &bytes, &legacy_path)?;
                        Ok((bytes, legacy_path, true))
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                        Err(crate::Error::Other(format!(
                            "manifest index for namespace {namespace} with sha256 {expected_sha} is \
                             missing: {} and {}",
                            hashed_path.display(),
                            legacy_path.display()
                        )))
                    }
                    Err(error) => Err(crate::Error::Io(std::io::Error::new(
                        error.kind(),
                        format!("read manifest index {}: {error}", legacy_path.display()),
                    ))),
                }
            }
            Err(error) => Err(crate::Error::Io(std::io::Error::new(
                error.kind(),
                format!("read manifest index {}: {error}", hashed_path.display()),
            ))),
        }
    }

    pub(crate) fn verify_index_sha(
        &self,
        namespace: &str,
        expected_sha: &str,
        bytes: &[u8],
        path: &Path,
    ) -> crate::Result<()> {
        let actual_sha = sha256_hex(bytes);
        if actual_sha != expected_sha {
            return Err(crate::Error::Other(format!(
                "manifest index {} sha256 mismatch for namespace {namespace}: root expects \
                 {expected_sha}, actual {actual_sha}",
                path.display()
            )));
        }
        Ok(())
    }

    pub(crate) fn read_verified_object(
        &self,
        key: &str,
        expected_sha: &str,
    ) -> crate::Result<ManifestObject> {
        if !is_sha256_hex(expected_sha) {
            return Err(crate::Error::Other(format!(
                "manifest object key {key} references invalid sha256 {expected_sha}"
            )));
        }
        let rel = self.object_rel(expected_sha);
        let path = self.sync_root.join(&rel);
        let bytes = self.read_required_bytes(&rel, "object")?;
        let actual_sha = sha256_hex(&bytes);
        if actual_sha != expected_sha {
            return Err(crate::Error::Other(format!(
                "manifest object {} sha256 mismatch: index expects {expected_sha}, actual {actual_sha}",
                path.display()
            )));
        }
        let origin = path.display().to_string();
        let object: ManifestObject = serde_json::from_slice(&bytes).map_err(|error| {
            crate::Error::Other(format!("manifest object {origin} is corrupt: {error}"))
        })?;
        object.validate(&origin, key)?;
        Ok(object)
    }

    /// 内容寻址文件已经存在且字节相同 → 复用；存在但字节不同 → 存储损坏。
    pub(crate) fn object_file_identical(&self, rel: &str, bytes: &[u8]) -> crate::Result<bool> {
        self.content_addressed_file_identical(rel, bytes, "object")
    }

    /// 内容寻址文件（对象/索引）已存在且字节相同 → 无需重写；存在但字节不同
    /// → 存储损坏（文件名就是内容 sha256，同名文件必须是同一内容）。
    pub(crate) fn content_addressed_file_identical(
        &self,
        rel: &str,
        bytes: &[u8],
        kind: &str,
    ) -> crate::Result<bool> {
        let path = self.sync_root.join(rel);
        match std::fs::read(&path) {
            Ok(existing) if existing == bytes => Ok(true),
            Ok(_) => Err(crate::Error::Other(format!(
                "manifest {kind} {} exists with content that does not match its sha256 name",
                path.display()
            ))),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(crate::Error::Io(std::io::Error::new(
                error.kind(),
                format!("read manifest {kind} {}: {error}", path.display()),
            ))),
        }
    }

    /// 本计划的 GC 回收集合。
    ///
    /// 保留边界是「新根可达 ∪ 上一代根可达」；旧固定路径索引另按迁移状态判断
    /// （见 [`Self::stale_storage_files`]）。
    pub(crate) fn plan_deletes(
        &self,
        new_reachable: &BTreeSet<String>,
        current_root: Option<&ManifestRoot>,
    ) -> crate::Result<Vec<String>> {
        let previous_reachable = match current_root {
            Some(root) => self.reachable_with_overrides(
                &root.namespaces,
                &BTreeMap::new(),
                &BTreeSet::new(),
                false,
            )?,
            None => BTreeSet::new(),
        };
        self.stale_storage_files(
            new_reachable,
            &previous_reachable,
            current_root.map(|root| &root.namespaces),
        )
    }

    /// 可安全回收的本地清单文件：storage 下实际存在的对象/索引，且既不在新根
    /// 可达集合、也不在上一代已发布根可达集合。
    ///
    /// 旧固定路径索引（`index/<ns>.json`）是 87b15f2 布局的迁移来源，它只有在
    /// 新根已经用同一 sha 在 `index/<ns>/<sha>.json` 提供同一份内容时才可回收；
    /// 否则（索引换 sha 或 namespace 被移除）它是上一代根读者的唯一副本，保留
    /// 一代，等更下一代发布时再回收。
    pub(crate) fn stale_storage_files(
        &self,
        new_reachable: &BTreeSet<String>,
        previous_reachable: &BTreeSet<String>,
        previous_namespaces: Option<&BTreeMap<String, String>>,
    ) -> crate::Result<Vec<String>> {
        let mut existing: BTreeSet<String> = BTreeSet::new();
        self.collect_storage_files(
            &format!("{}/{OBJECTS_DIR_NAME}", self.storage_dir_rel),
            &mut existing,
        )?;
        self.collect_storage_files(
            &format!("{}/{INDEX_DIR_NAME}", self.storage_dir_rel),
            &mut existing,
        )?;
        let mut deletes = Vec::new();
        for rel in existing {
            if let Some(namespace) = self.legacy_index_namespace(&rel) {
                // 旧固定路径：只有上一代根仍按该 sha 引用、且新根没有提供同一
                // sha 的内容寻址副本时才保留。
                let Some(bytes) = self.read_optional_bytes(&rel)? else {
                    continue;
                };
                let sha = sha256_hex(&bytes);
                let retained = previous_namespaces
                    .and_then(|namespaces| namespaces.get(namespace))
                    .is_some_and(|previous_sha| {
                        *previous_sha == sha
                            && !new_reachable.contains(&self.index_rel(namespace, &sha))
                    });
                if !retained {
                    deletes.push(rel);
                }
                continue;
            }
            if !new_reachable.contains(&rel) && !previous_reachable.contains(&rel) {
                deletes.push(rel);
            }
        }
        Ok(deletes)
    }

    /// 旧固定路径索引的相对路径 → namespace；内容寻址路径返回 `None`。
    pub(crate) fn legacy_index_namespace<'a>(&self, rel: &'a str) -> Option<&'a str> {
        let prefix = format!("{}/{}/", self.storage_dir_rel, INDEX_DIR_NAME);
        let rest = rel.strip_prefix(&prefix)?;
        if rest.contains('/') {
            return None;
        }
        rest.strip_suffix(JSON_SUFFIX)
    }

    /// 递归收集 `rel_dir` 下的 `.json` 文件（含 87b15f2 的旧固定路径索引）。
    pub(crate) fn collect_storage_files(
        &self,
        rel_dir: &str,
        out: &mut BTreeSet<String>,
    ) -> crate::Result<()> {
        let dir = self.sync_root.join(rel_dir);
        let entries = match std::fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(error) => {
                return Err(crate::Error::Io(std::io::Error::new(
                    error.kind(),
                    format!("read manifest storage dir {}: {error}", dir.display()),
                )))
            }
        };
        for entry in entries {
            let entry = entry.map_err(|error| {
                crate::Error::Io(std::io::Error::new(
                    error.kind(),
                    format!("read manifest storage dir {}: {error}", dir.display()),
                ))
            })?;
            let Some(name) = entry.file_name().to_str().map(str::to_string) else {
                continue;
            };
            let rel = format!("{rel_dir}/{name}");
            let file_type = entry.file_type().map_err(|error| {
                crate::Error::Io(std::io::Error::new(
                    error.kind(),
                    format!("read manifest storage entry {}: {error}", rel),
                ))
            })?;
            if file_type.is_dir() {
                self.collect_storage_files(&rel, out)?;
            } else if file_type.is_file() && name.ends_with(JSON_SUFFIX) {
                out.insert(rel);
            }
        }
        Ok(())
    }

    /// 计算根 + 全部索引 + 全部对象的可达集合。
    ///
    /// `overrides` 是本计划刚生成、尚未落盘的索引内容；其余 namespace 严格
    /// 从磁盘读取并校验 sha256。索引引用的对象文件必须存在（`pending_writes`
    /// 中的对象是本计划即将写入的，允许尚未落盘），否则视为损坏。
    /// `verify_object_bytes` 为真时还会重新读取对象内容校验 sha256。
    pub(crate) fn reachable_with_overrides(
        &self,
        namespaces: &BTreeMap<String, String>,
        overrides: &BTreeMap<String, ManifestIndex>,
        pending_writes: &BTreeSet<String>,
        verify_object_bytes: bool,
    ) -> crate::Result<BTreeSet<String>> {
        let mut reachable: BTreeSet<String> = BTreeSet::new();
        reachable.insert(self.root_rel());
        for (namespace, index_sha) in namespaces {
            let index = match overrides.get(namespace) {
                Some(index) => index.clone(),
                None => self.read_verified_index(namespace, index_sha)?,
            };
            // 可达集合用内容寻址路径表示：旧固定路径只是迁移来源，同一 sha 的
            // 身份是 `<ns>/<sha>.json`，发布端据此判断迁移是否完成。
            reachable.insert(self.index_rel(namespace, index_sha));
            for (key, object_sha) in &index.objects {
                let rel = self.object_rel(object_sha);
                if !pending_writes.contains(&rel) {
                    if verify_object_bytes {
                        self.read_verified_object(key, object_sha)?;
                    } else if !self.sync_root.join(&rel).is_file() {
                        return Err(crate::Error::Other(format!(
                            "manifest object {} referenced by namespace {} is missing",
                            self.sync_root.join(&rel).display(),
                            namespace
                        )));
                    }
                }
                reachable.insert(rel);
            }
        }
        Ok(reachable)
    }

    pub(crate) fn commit_plan(&self, plan: &ManifestWritePlan) -> crate::Result<()> {
        if plan.writes.is_empty() && plan.deletes.is_empty() {
            return Ok(());
        }
        let mut tx = crate::storage::transaction::SaveTransaction::new(&self.sync_root);
        // 顺序固定：对象 → 索引 → 根（writes 最后一项）。根写失败时旧根仍
        // 指向旧对象；deletes 必须排在根之后，只回收已不被新根引用的文件。
        for (rel, bytes) in &plan.writes {
            tx.add_bytes(rel, bytes)?;
        }
        for rel in &plan.deletes {
            tx.add_delete(rel)?;
        }
        tx.commit()
    }

    pub(crate) fn read_legacy_manifest(&self) -> crate::Result<Option<SyncManifest>> {
        // 迁移优先级：旧分片目录（v1.5 权威，提交时已删除旧单文件）优先于
        // 旧单文件（v1，可能停留在更早的一代）。分片目录存在且实际含分片
        // 文件时，它就是上一代的完整权威；空目录不算。
        if self.legacy_shards_have_files()? {
            if let Some(manifest) = self.read_legacy_shards()? {
                return Ok(Some(manifest));
            }
        }
        let single_rel = self.manifest_rel_path.clone();
        if let Some(bytes) = self.read_optional_bytes(&single_rel)? {
            let path = self.sync_root.join(&single_rel);
            let manifest: SyncManifest = serde_json::from_slice(&bytes).map_err(|error| {
                crate::Error::Other(format!(
                    "legacy manifest {} is corrupt: {error}",
                    path.display()
                ))
            })?;
            return Ok(Some(manifest));
        }
        self.read_legacy_shards()
    }

    /// 旧分片目录是否存在且含至少一个 `.json` 文件。
    pub(crate) fn legacy_shards_have_files(&self) -> crate::Result<bool> {
        let dir = self.sync_root.join(self.legacy_shards_rel());
        let entries = match std::fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
            Err(error) => return Err(crate::Error::Io(error)),
        };
        for entry in entries {
            let entry = entry?;
            let path = entry.path();
            if path.is_file() && path.extension().and_then(|e| e.to_str()) == Some("json") {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// 合并旧 `manifest-shards/*.json`（每个是 `{"files":[...]}`）。
    ///
    /// 任一 shard 损坏 → `Err`；目录不存在 → `Ok(None)`；目录为空 → 空清单。
    pub(crate) fn read_legacy_shards(&self) -> crate::Result<Option<SyncManifest>> {
        let rel = self.legacy_shards_rel();
        let dir = self.sync_root.join(&rel);
        let entries = match std::fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => {
                return Err(crate::Error::Io(std::io::Error::new(
                    error.kind(),
                    format!("read legacy manifest shard dir {}: {error}", dir.display()),
                )))
            }
        };
        let mut files: Vec<PathBuf> = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|error| {
                crate::Error::Io(std::io::Error::new(
                    error.kind(),
                    format!("read legacy manifest shard dir {}: {error}", dir.display()),
                ))
            })?;
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            if name.ends_with(JSON_SUFFIX) {
                files.push(path);
            }
        }
        files.sort();
        let mut by_path: BTreeMap<String, ManifestFileRecord> = BTreeMap::new();
        for path in files {
            let bytes = std::fs::read(&path).map_err(|error| {
                crate::Error::Io(std::io::Error::new(
                    error.kind(),
                    format!("read legacy manifest shard {}: {error}", path.display()),
                ))
            })?;
            let shard: SyncManifest = serde_json::from_slice(&bytes).map_err(|error| {
                crate::Error::Other(format!(
                    "legacy manifest shard {} is corrupt: {error}",
                    path.display()
                ))
            })?;
            for record in shard.files {
                if ValidatedSyncPath::new(&record.path).is_err() {
                    return Err(crate::Error::Other(format!(
                        "legacy manifest shard {} contains invalid path {}",
                        path.display(),
                        record.path
                    )));
                }
                by_path.insert(record.path.clone(), record);
            }
        }
        Ok(Some(SyncManifest {
            files: by_path.into_values().collect(),
        }))
    }
}
