//! 本地 Git 对象库整理（gc）。
//!
//! libgit2 不提供 `git gc`：fetch 与 commit 只往对象库追加 pack 和 loose object，
//! 所以长期运行的工作区历史仓库与同步缓存仓库会一直膨胀。本模块做与
//! `git gc` 等价、但只删除可替代数据的三件事：
//!
//! 1. 把对象库里的对象重新打成一个 pack（写入对象库并建立索引）；
//! 2. 删除对象全部被新 pack 覆盖的旧 pack（连同 `.idx`/`.rev`）；
//! 3. 删除已确认存在于新 pack 里的 loose object 文件。
//!
//! ```text
//! objects/pack/pack-<新>.{pack,idx}   ← 对象库对象全集（可达 + 不可达）
//! objects/pack/pack-<旧>.{pack,idx}   ← 所有 oid 都在新 pack 内时删除
//! objects/<ab>/<38|62 hex>            ← oid 在新 pack 内时删除
//! ```
//!
//! 判断依据只有对象身份，不按"看似不可达"猜删除：不可达对象只被合并、不被
//! 删除（等价于 `git repack -a -d`，不做 `git prune`），任何一步失败都停在
//! 删除之前，旧 pack 与 loose 对象保持原样。
//!
//! 进入条件见 [`GitGcPolicy`]：只有 loose object 数量或体积达到阈值才整理，
//! 最近写入的对象另有保留窗口，避免与并发写入抢文件。

use std::cmp::Ordering;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use git2::{ObjectFormat, ObjectType, Oid, Repository, Sort};

use crate::error::Error;

/// `pack-<hash>.idx` 头 4 字节的 v2 魔数。
const PACK_INDEX_V2_MAGIC: [u8; 4] = [0xff, 0x74, 0x4f, 0x63];
/// pack 索引 fanout 表项数。
const FANOUT_ENTRIES: usize = 256;

/// 一次整理使用的阈值与上限。
#[derive(Debug, Clone)]
pub struct GitGcPolicy {
    /// loose object 数量达到该值才整理。
    pub min_loose_objects: usize,
    /// loose object 总字节数达到该值才整理（与数量条件取或）。
    pub min_loose_bytes: u64,
    /// 单次 pack 的对象上限；超过时只记录跳过，避免一次性占用过多内存。
    pub max_pack_objects: usize,
    /// 最近写入的 loose object 保留窗口，避免与并发写入抢文件。
    pub loose_grace: Duration,
}

impl GitGcPolicy {
    /// 用数量与体积阈值构造策略，其余取默认值。
    pub fn new(min_loose_objects: usize, min_loose_bytes: u64) -> Self {
        Self {
            min_loose_objects,
            min_loose_bytes,
            ..Self::default()
        }
    }
}

impl Default for GitGcPolicy {
    fn default() -> Self {
        Self {
            min_loose_objects: 4096,
            min_loose_bytes: 16 * 1024 * 1024,
            max_pack_objects: 400_000,
            loose_grace: Duration::from_secs(10 * 60),
        }
    }
}

/// 单个仓库的整理结果。
#[derive(Debug, Clone, Default)]
pub struct GitGcReport {
    /// 被整理的仓库路径（工作区根或 bare 缓存目录）。
    pub repo: PathBuf,
    /// 整理前的 loose object 数量。
    pub loose_objects_before: usize,
    /// 整理前的 loose object 总字节数。
    pub loose_bytes_before: u64,
    /// 新 pack 写入的对象数。
    pub packed_objects: usize,
    /// 被新 pack 完全覆盖并删除的旧 pack 数。
    pub packs_removed: usize,
    /// 被删除的 loose object 文件数。
    pub loose_removed: usize,
    /// 实际释放的字节数。
    pub freed_bytes: u64,
    /// 跳过原因；`Some` 表示没有执行整理。
    pub skipped: Option<&'static str>,
}

impl GitGcReport {
    fn skipped(repo: &Path, reason: &'static str) -> Self {
        Self {
            repo: repo.to_path_buf(),
            skipped: Some(reason),
            ..Self::default()
        }
    }

    /// 供日志使用的一行摘要（不含仓库内业务内容）。
    pub fn summary(&self) -> String {
        match self.skipped {
            Some(reason) => format!("repo={} skipped={reason}", self.repo.display()),
            None => format!(
                "repo={} loose_objects={} loose_bytes={} packed_objects={} packs_removed={} loose_removed={} freed_bytes={}",
                self.repo.display(),
                self.loose_objects_before,
                self.loose_bytes_before,
                self.packed_objects,
                self.packs_removed,
                self.loose_removed,
                self.freed_bytes,
            ),
        }
    }
}

/// 一个 loose object 文件。
struct LooseObject {
    oid: Vec<u8>,
    path: PathBuf,
    size: u64,
    modified: SystemTime,
}

/// 轻量统计 loose object 数量：只读目录项、不读对象内容，供"是否值得整理"的便宜判断。
///
/// 与 [`collect_garbage`] 的完整扫描不同，本函数不做每个文件的 metadata stat，
/// 成本是 `objects/` 下 256 个散列目录的 readdir；每轮同步调用一次可以接受。
pub fn loose_object_count(repo_path: &Path) -> crate::Result<usize> {
    crate::storage::git_runtime::ensure_initialized()?;
    let repo = Repository::open(repo_path).map_err(|err| map_git_error("open", err))?;
    let objects_dir = repo.path().join("objects");
    count_loose_entries(&objects_dir)
}

fn count_loose_entries(objects_dir: &Path) -> crate::Result<usize> {
    let entries = match fs::read_dir(objects_dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(error) => return Err(Error::Io(error)),
    };
    let mut count = 0usize;
    for entry in entries {
        let entry = entry?;
        let directory_name = entry.file_name().to_string_lossy().into_owned();
        if directory_name.len() != 2 || !directory_name.bytes().all(|byte| byte.is_ascii_hexdigit())
        {
            continue;
        }
        if !entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false) {
            continue;
        }
        let Ok(files) = fs::read_dir(entry.path()) else {
            continue;
        };
        count += files
            .flatten()
            .filter(|file| {
                let name = file.file_name().to_string_lossy().into_owned();
                (name.len() == 38 || name.len() == 62)
                    && name.bytes().all(|byte| byte.is_ascii_hexdigit())
            })
            .count();
    }
    Ok(count)
}

/// 整理 `repo_path` 的对象库。工作区仓库与 bare 仓库都适用。
///
/// 失败时不会删除任何已存在对象：pack 写入前的错误直接返回；pack 写入后
/// 无法读取新索引时也直接返回，旧 pack 与 loose 文件保持原样。
pub fn collect_garbage(repo_path: &Path, policy: &GitGcPolicy) -> crate::Result<GitGcReport> {
    crate::storage::git_runtime::ensure_initialized()?;
    let repo = Repository::open(repo_path).map_err(|err| map_git_error("open", err))?;
    let git_dir = repo.path().to_path_buf();
    let objects_dir = git_dir.join("objects");

    let loose = scan_loose_objects(&objects_dir)?;
    let loose_bytes: u64 = loose.iter().map(|object| object.size).sum();
    if loose.is_empty()
        || (loose.len() < policy.min_loose_objects && loose_bytes < policy.min_loose_bytes)
    {
        let mut report = GitGcReport::skipped(repo_path, "below_threshold");
        report.loose_objects_before = loose.len();
        report.loose_bytes_before = loose_bytes;
        return Ok(report);
    }

    let commits = collect_reachable_commits(&repo)?;
    if commits.is_empty() {
        let mut report = GitGcReport::skipped(repo_path, "no_refs");
        report.loose_objects_before = loose.len();
        report.loose_bytes_before = loose_bytes;
        return Ok(report);
    }

    let packs_before = pack_index_paths(&objects_dir)?;
    let packed_objects = match write_reachable_pack(&repo, &commits, policy)? {
        Some(count) => count,
        None => {
            let mut report = GitGcReport::skipped(repo_path, "pack_unavailable");
            report.loose_objects_before = loose.len();
            report.loose_bytes_before = loose_bytes;
            return Ok(report);
        }
    };

    // 只认这次新写出的索引；找不到新索引时不做任何删除。
    let new_index = match pack_index_paths(&objects_dir)?
        .into_iter()
        .find(|path| !packs_before.contains(path))
    {
        Some(path) => path,
        None => return Err(Error::Other("git_gc: new pack index not found".into())),
    };
    let oid_len = object_id_len(repo.object_format());
    let new_oids = read_pack_index(&new_index, oid_len)?;

    let mut report = GitGcReport {
        repo: repo_path.to_path_buf(),
        loose_objects_before: loose.len(),
        loose_bytes_before: loose_bytes,
        packed_objects,
        ..GitGcReport::default()
    };

    // 1) 删除对象全集已被新 pack 覆盖的旧 pack。
    for index_path in &packs_before {
        if has_keep_marker(index_path) {
            continue;
        }
        let Ok(old_oids) = read_pack_index(index_path, oid_len) else {
            // 索引读不出来就当它是唯一的，绝不删除。
            continue;
        };
        if !all_oids_contained(&new_oids, oid_len, &old_oids) {
            continue;
        }
        if let Some(freed) = remove_pack(index_path) {
            report.freed_bytes += freed;
            report.packs_removed += 1;
        }
    }

    // 2) 删除已在新 pack 里的 loose 副本；最近写入的留一个窗口。
    let cutoff = SystemTime::now()
        .checked_sub(policy.loose_grace)
        .unwrap_or(SystemTime::UNIX_EPOCH);
    for object in &loose {
        if object.modified > cutoff {
            continue;
        }
        if !oid_set_contains(&new_oids, oid_len, &object.oid) {
            continue;
        }
        match fs::remove_file(&object.path) {
            Ok(()) => {
                report.loose_removed += 1;
                report.freed_bytes += object.size;
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                log::warn!(
                    "[maintenance] git_gc: remove loose object {} failed: {error}",
                    object.path.display(),
                );
            }
        }
    }
    prune_empty_fanout_dirs(&objects_dir);
    Ok(report)
}

/// 收集所有 ref 可达的 commit。标签先 peel 到 commit，其它对象忽略。
fn collect_reachable_commits(repo: &Repository) -> crate::Result<Vec<Oid>> {
    let references = repo
        .references()
        .map_err(|err| map_git_error("references", err))?;
    let mut commits = std::collections::BTreeSet::new();
    for reference in references {
        let Ok(reference) = reference else {
            continue;
        };
        let Some(target) = reference.target() else {
            continue;
        };
        let Ok(object) = repo.find_object(target, None) else {
            continue;
        };
        let Ok(commit) = object.peel(ObjectType::Commit) else {
            continue;
        };
        commits.insert(commit.id());
    }
    Ok(commits.into_iter().collect())
}

/// 把对象库里的对象写进一个新 pack。返回写入对象数；`None` 表示没有可写对象或超限。
///
/// 先用 revwalk 插入 refs 可达对象（顺序利于差分压缩），再补上对象库里其余
/// 不可达对象：只有把旧 pack 的全部对象都覆盖进新 pack，旧 pack 才能整体删除，
/// 否则每次整理都会留下上一份历史、仓库反而翻倍。不可达对象因此只被合并、
/// 不被删除，等价于 `git repack -a -d` 而不做 `git prune`。
fn write_reachable_pack(
    repo: &Repository,
    commits: &[Oid],
    policy: &GitGcPolicy,
) -> crate::Result<Option<usize>> {
    let mut walk = repo
        .revwalk()
        .map_err(|err| map_git_error("revwalk", err))?;
    walk.set_sorting(Sort::NONE)
        .map_err(|err| map_git_error("revwalk_sorting", err))?;
    let mut pushed = 0usize;
    for oid in commits {
        if walk.push(*oid).is_ok() {
            pushed += 1;
        }
    }
    if pushed == 0 {
        return Ok(None);
    }

    let mut builder = repo
        .packbuilder()
        .map_err(|err| map_git_error("packbuilder", err))?;
    builder.set_threads(0);
    builder
        .insert_walk(&mut walk)
        .map_err(|err| map_git_error("insert_walk", err))?;

    let odb = repo.odb().map_err(|err| map_git_error("odb", err))?;
    odb.foreach(|oid| {
        // 已由上面 walk 插入的对象会去重；单个对象插入失败只跳过它，
        // 对应旧 pack 随后因为未被完全覆盖而保留。
        let _ = builder.insert_object(*oid, None);
        true
    })
    .map_err(|err| map_git_error("odb_foreach", err))?;

    let count = builder.object_count();
    if count == 0 || count > policy.max_pack_objects {
        return Ok(None);
    }

    let mut buffer = git2::Buf::new();
    builder
        .write_buf(&mut buffer)
        .map_err(|err| map_git_error("write_buf", err))?;
    let mut writer = odb
        .packwriter()
        .map_err(|err| map_git_error("packwriter", err))?;
    writer
        .write_all(&buffer)
        .map_err(|err| Error::Io(std::io::Error::other(format!("git_gc write pack: {err}"))))?;
    writer
        .commit()
        .map_err(|err| map_git_error("packwriter_commit", err))?;
    Ok(Some(count))
}

/// 列出 `objects/pack` 下所有 `pack-*.idx`，按路径排序。
fn pack_index_paths(objects_dir: &Path) -> crate::Result<Vec<PathBuf>> {
    let pack_dir = objects_dir.join("pack");
    let entries = match fs::read_dir(&pack_dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(Error::Io(error)),
    };
    let mut paths = Vec::new();
    for entry in entries {
        let entry = entry?;
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("idx") {
            continue;
        }
        paths.push(path);
    }
    paths.sort();
    Ok(paths)
}

/// `.keep` 标记的 pack 视为不可删除。
fn has_keep_marker(index_path: &Path) -> bool {
    index_path.with_extension("keep").exists()
}

/// 读取 pack 索引里的 oid 列表（v1/v2 都支持），按索引顺序返回拼接字节。
fn read_pack_index(index_path: &Path, oid_len: usize) -> crate::Result<Vec<u8>> {
    let bytes = fs::read(index_path)?;
    oids_from_index_bytes(&bytes, oid_len)
}

fn oids_from_index_bytes(bytes: &[u8], oid_len: usize) -> crate::Result<Vec<u8>> {
    let layout = pack_index_layout(bytes, oid_len)?;
    let mut oids = Vec::with_capacity(layout.count.saturating_mul(oid_len));
    for index in 0..layout.count {
        let start = layout.start + index * layout.entry_stride;
        oids.extend_from_slice(&bytes[start..start + oid_len]);
    }
    Ok(oids)
}

struct PackIndexLayout {
    start: usize,
    count: usize,
    /// 每条记录占用的字节数：v2 只有 oid，v1 是 oid + 4 字节偏移。
    entry_stride: usize,
}

/// 解析索引头，返回 oid 表的位置、数量与步长；长度不符直接报错。
fn pack_index_layout(bytes: &[u8], oid_len: usize) -> crate::Result<PackIndexLayout> {
    if bytes.len() >= 8 && bytes[..4] == PACK_INDEX_V2_MAGIC {
        let version = read_u32_be(bytes, 4)?;
        if version != 2 {
            return Err(Error::Other(format!(
                "git_gc: unsupported pack index version {version}"
            )));
        }
        let count = usize::try_from(read_u32_be(bytes, 8 + (FANOUT_ENTRIES - 1) * 4)?)
            .map_err(|_| Error::Other("git_gc: pack index count overflow".into()))?;
        let start = 8 + FANOUT_ENTRIES * 4;
        ensure_table(bytes, start, count, oid_len)?;
        return Ok(PackIndexLayout {
            start,
            count,
            entry_stride: oid_len,
        });
    }
    // v1：fanout 从 0 开始，之后是 oid 与 4 字节偏移交错的定长表。
    let count = usize::try_from(read_u32_be(bytes, (FANOUT_ENTRIES - 1) * 4)?)
        .map_err(|_| Error::Other("git_gc: pack index count overflow".into()))?;
    let start = FANOUT_ENTRIES * 4;
    ensure_table(bytes, start, count, oid_len + 4)?;
    Ok(PackIndexLayout {
        start,
        count,
        entry_stride: oid_len + 4,
    })
}

fn ensure_table(bytes: &[u8], start: usize, count: usize, entry_len: usize) -> crate::Result<()> {
    let end = start
        .checked_add(count.saturating_mul(entry_len))
        .ok_or_else(|| Error::Other("git_gc: pack index size overflow".into()))?;
    if end > bytes.len() {
        return Err(Error::Other(
            "git_gc: pack index is truncated or malformed".into(),
        ));
    }
    Ok(())
}

fn read_u32_be(bytes: &[u8], offset: usize) -> crate::Result<u32> {
    let end = offset
        .checked_add(4)
        .ok_or_else(|| Error::Other("git_gc: pack index offset overflow".into()))?;
    let slice = bytes
        .get(offset..end)
        .ok_or_else(|| Error::Other("git_gc: pack index is truncated".into()))?;
    let mut array = [0u8; 4];
    array.copy_from_slice(slice);
    Ok(u32::from_be_bytes(array))
}

/// 判断 `oid` 是否在扁平化、已排序的 oid 表里。
fn oid_set_contains(flat: &[u8], oid_len: usize, oid: &[u8]) -> bool {
    if oid.len() != oid_len || oid_len == 0 {
        return false;
    }
    let count = flat.len() / oid_len;
    let mut low = 0usize;
    let mut high = count;
    while low < high {
        let mid = low + (high - low) / 2;
        let start = mid * oid_len;
        let candidate = &flat[start..start + oid_len];
        match candidate.cmp(oid) {
            Ordering::Less => low = mid + 1,
            Ordering::Greater => high = mid,
            Ordering::Equal => return true,
        }
    }
    false
}

/// `candidate` 里的每个 oid 都能在 `covered` 里找到才算被覆盖。
fn all_oids_contained(covered: &[u8], oid_len: usize, candidate: &[u8]) -> bool {
    if oid_len == 0 {
        return false;
    }
    for oid in candidate.chunks_exact(oid_len) {
        if !oid_set_contains(covered, oid_len, oid) {
            return false;
        }
    }
    true
}

/// 删除一个 pack 的三个组成部分，返回实际释放字节数；一个文件都没删掉时返回 `None`。
///
/// 先删 `.rev` 与 `.idx`、最后删 `.pack`：中途中断只会留下无索引的 pack 文件，
/// libgit2 会忽略它，不会把仓库读坏。
fn remove_pack(index_path: &Path) -> Option<u64> {
    let mut freed = 0u64;
    let mut removed_any = false;
    for extension in ["rev", "idx", "pack"] {
        let path = index_path.with_extension(extension);
        let size = fs::metadata(&path)
            .map(|metadata| metadata.len())
            .unwrap_or(0);
        match fs::remove_file(&path) {
            Ok(()) => {
                removed_any = true;
                freed += size;
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                log::warn!(
                    "[maintenance] git_gc: remove pack file {} failed: {error}",
                    path.display(),
                );
            }
        }
    }
    removed_any.then_some(freed)
}

/// 删除已经空掉的 `<ab>/` fanout 目录。
fn prune_empty_fanout_dirs(objects_dir: &Path) {
    let Ok(entries) = fs::read_dir(objects_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.len() != 2 || !name.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            continue;
        }
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let empty = fs::read_dir(&path)
            .map(|mut entries| entries.next().is_none())
            .unwrap_or(false);
        if empty {
            let _ = fs::remove_dir(&path);
        }
    }
}

/// 扫描 `objects/<ab>/<38|62 hex>`，跳过 `info`、`pack` 等目录。
fn scan_loose_objects(objects_dir: &Path) -> crate::Result<Vec<LooseObject>> {
    let entries = match fs::read_dir(objects_dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(Error::Io(error)),
    };
    let mut objects = Vec::new();
    for entry in entries {
        let entry = entry?;
        let directory_name = entry.file_name().to_string_lossy().into_owned();
        if directory_name.len() != 2 || !directory_name.bytes().all(|byte| byte.is_ascii_hexdigit())
        {
            continue;
        }
        if !entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false) {
            continue;
        }
        let Ok(files) = fs::read_dir(entry.path()) else {
            continue;
        };
        for file in files.flatten() {
            let file_name = file.file_name().to_string_lossy().into_owned();
            // SHA-1 38 个十六进制字符；SHA-256 为 62 个，两种都按实际长度处理。
            if file_name.len() != 38 && file_name.len() != 62 {
                continue;
            }
            if !file_name.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                continue;
            }
            let hex = format!("{directory_name}{file_name}");
            let Some(oid) = hex_to_bytes(&hex) else {
                continue;
            };
            let Ok(metadata) = file.metadata() else {
                continue;
            };
            objects.push(LooseObject {
                oid,
                path: file.path(),
                size: metadata.len(),
                modified: metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH),
            });
        }
    }
    Ok(objects)
}

fn hex_to_bytes(hex: &str) -> Option<Vec<u8>> {
    let bytes = hex.as_bytes();
    if !bytes.len().is_multiple_of(2) {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.as_chunks::<2>().0 {
        let high = hex_value(pair[0])?;
        let low = hex_value(pair[1])?;
        out.push((high << 4) | low);
    }
    Some(out)
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn object_id_len(format: ObjectFormat) -> usize {
    // git2 始终启用 `unstable-sha256`（见 Cargo.toml 的依赖特性），两种格式都要覆盖。
    match format {
        ObjectFormat::Sha1 => 20,
        ObjectFormat::Sha256 => 32,
    }
}

fn map_git_error(operation: &'static str, error: git2::Error) -> Error {
    Error::Other(format!("git_gc {operation}: {}", error.message()))
}

#[cfg(test)]
#[path = "git_gc_tests.rs"]
mod tests;
