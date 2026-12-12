//! Manifest 对象级增量（评审 #1065 #7215361837 / #7218195841 第 4 项）。
//!
//! 同步与发布不再把整份清单当作“唯一可写容器”：一次合并/确认只产出
//! 受影响对象的 upsert / delete 增量，known_files 基线按增量结算，
//! 未涉及对象保留原基线。持久化走 `ManifestStore::apply_delta`：只写
//! 受影响的 object/index/root，未涉及对象保持原字节。

use crate::sync::types::ManifestFileRecord;
use std::collections::{BTreeMap, BTreeSet};

/// 一次合并/发布相对上一份基线产生的对象级变化。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ManifestDelta {
    /// path → 最新记录（op != delete）。
    pub upserts: BTreeMap<String, ManifestFileRecord>,
    /// 已确认删除的 path。
    pub deletes: BTreeSet<String>,
}

impl ManifestDelta {}
