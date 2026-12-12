//! git 对象/前缀的写前置条件与 blob 读取。

use super::*;

pub(crate) fn check_write_precondition(
    repo: &Repository,
    snapshot: &Snapshot,
    path: &str,
    precondition: &WritePrecondition,
) -> Result<(), ProviderError> {
    match precondition {
        WritePrecondition::IfMatch(expected) => match snapshot.blob_oid(repo, path)? {
            Some(current) if current.to_string() == expected.as_str() => Ok(()),
            Some(current) => Err(ProviderError::PreconditionFailed {
                path: path.to_string(),
                reason: format!("version mismatch: expected={expected}, current={current}"),
            }),
            None => Err(ProviderError::NotFound {
                path: path.to_string(),
            }),
        },
        WritePrecondition::CreateNew => {
            if snapshot.blob_oid(repo, path)?.is_some() {
                Err(ProviderError::PreconditionFailed {
                    path: path.to_string(),
                    reason: "object already exists".to_string(),
                })
            } else {
                Ok(())
            }
        }
        WritePrecondition::Unconditional => Ok(()),
    }
}

pub(crate) fn check_delete_precondition(
    repo: &Repository,
    snapshot: &Snapshot,
    path: &str,
    precondition: &DeletePrecondition,
) -> Result<(), ProviderError> {
    match precondition {
        DeletePrecondition::IfMatch(expected) => match snapshot.blob_oid(repo, path)? {
            Some(current) if current.to_string() == expected.as_str() => Ok(()),
            Some(current) => Err(ProviderError::PreconditionFailed {
                path: path.to_string(),
                reason: format!("version mismatch: expected={expected}, current={current}"),
            }),
            None => Err(ProviderError::NotFound {
                path: path.to_string(),
            }),
        },
        DeletePrecondition::Unconditional => Ok(()),
    }
}

pub(crate) fn check_object_precondition(
    repo: &Repository,
    snapshot: &Snapshot,
    path: &str,
    expected_version: Option<&RemoteVersion>,
) -> Result<(), ProviderError> {
    let current = blob_version(repo, snapshot, path)?;
    if current.as_ref() == expected_version {
        Ok(())
    } else {
        Err(ProviderError::PreconditionFailed {
            path: path.to_string(),
            reason: format!(
                "object version mismatch: expected={expected_version:?}, current={current:?}"
            ),
        })
    }
}

pub(crate) fn check_prefix_precondition(
    repo: &Repository,
    snapshot: &Snapshot,
    prefix: &str,
    expected_entries: &[RemoteEntry],
) -> Result<(), ProviderError> {
    // 与既有 provider 的 `"{prefix}/"` 过滤语义保持一致：空前缀不匹配任何
    // 路径，不能把根目录当成"空前缀下的全部对象"。
    let mut current_entries: Vec<RemoteEntry> = if prefix.is_empty() {
        Vec::new()
    } else {
        list_blobs_under(repo, snapshot.tree, prefix)?
            .into_iter()
            .map(|(path, oid)| RemoteEntry {
                path,
                version: RemoteVersion::new(oid.to_string()),
            })
            .collect()
    };
    current_entries.sort_by(|a, b| a.path.cmp(&b.path));

    let mut expected_entries = expected_entries.to_vec();
    expected_entries.sort_by(|a, b| a.path.cmp(&b.path));
    if current_entries == expected_entries {
        Ok(())
    } else {
        Err(ProviderError::PreconditionFailed {
            path: prefix.to_string(),
            reason: "directory object set or version changed".to_string(),
        })
    }
}

/// 枚举目录前缀下的全部 blob（相对前缀的路径），不展开前缀之外的子树。
fn list_blobs_under(
    repo: &Repository,
    tree_oid: Option<Oid>,
    prefix: &str,
) -> Result<Vec<(String, Oid)>, ProviderError> {
    let Some(tree) = tree_at_path(repo, tree_oid, prefix)? else {
        return Ok(Vec::new());
    };
    let mut blobs = HashMap::new();
    flatten_tree(repo, &tree, "", &mut blobs)?;
    Ok(sorted_blobs(blobs))
}

pub(crate) fn blob_version(
    repo: &Repository,
    snapshot: &Snapshot,
    path: &str,
) -> Result<Option<RemoteVersion>, ProviderError> {
    Ok(snapshot
        .blob_oid(repo, path)?
        .map(|oid| RemoteVersion(oid.to_string())))
}

pub(crate) fn read_blob(
    repo: &Repository,
    snapshot: &Snapshot,
    path: &str,
) -> Result<Option<Vec<u8>>, ProviderError> {
    let Some(oid) = snapshot.blob_oid(repo, path)? else {
        return Ok(None);
    };
    let blob = repo
        .find_blob(oid)
        .map_err(|err| map_git_error(err, "read_blob"))?;
    Ok(Some(blob.content().to_vec()))
}
