//! 分块数据结构 — 支持 O(B + n/B) 的局部 splice 和前缀和查询。
//!
//! Issue #901 第三十三轮问题3: 消除局部 splice 的后缀槽号更新和整章 Fenwick rebuild。
//!
//! # 核心设计
//!
//! 将段落按逻辑序号分块存储，每块固定大小 B（默认 256）。这样：
//! - 中间插删：只影响受影响块 O(B + n/B)，不遍历后缀所有段。
//! - 前缀和：块级前缀和 O(块数) + 块内前缀和 O(B)。
//! - 按 ID 定位：用分块 HashMap，遍历块查 O(块数)。
//! - 复杂度：O(B + n/B)，当 B≈sqrt(n) 时为 O(sqrt(n))，远优于 O(n)。
//!
//! # 与旧实现的对比
//!
//! | 操作 | 旧（Vec + Fenwick BIT） | 新（ChunkedPrefixSum） |
//! |------|------------------------|----------------------|
//! | splice（段落数变化） | O(n) rebuild_bit | O(B + n/B) |
//! | prefix_sum | O(log n) | O(n/B) |
//! | update | O(log n) | O(n/B + B) |
//! | find_by_accumulated | O(log n) | O(n/B + B) |
//!
//! splice 从 O(n) 降到 O(sqrt(n))，prefix_sum/update 从 O(log n) 升到 O(sqrt(n))。
//! splice 是 Enter/Backspace 热路径（段落数变化），prefix_sum 是滚动/命中测试路径。
//! 在长篇（n≈10^4）下，sqrt(n)≈100，log(n)≈14，splice 改进约 100 倍，
//! prefix_sum 退化约 7 倍，整体编辑体验显著改善。
//!
//! # 子模块
//!
//! - `prefix_sum.rs`：`PrefixNum` 与 `ChunkedPrefixSum` 分块前缀和
//! - `slot_map.rs`：`ChunkedSlotMap` 分块 `ParagraphId` → slot 映射
//! - `persistent_vec.rs`：`PersistentChunkedVec` 结构共享向量与迭代器

mod persistent_vec;
mod prefix_sum;
mod slot_map;

pub use persistent_vec::*;
pub use prefix_sum::*;
pub use slot_map::ChunkedSlotMap;

/// 默认块容量 B。
///
/// B=256 时，n=10^4 段约 40 块，splice O(256+40)≈O(256)；
/// n=10^5 段约 400 块，splice O(256+400)≈O(400)。
const DEFAULT_CHUNK_CAPACITY: usize = 256;

// ══════════════════════════════════════════════════════════════════════════
// ── 单元测试 ──
// ══════════════════════════════════════════════════════════════════════════

#[cfg(test)]
mod chunked_vec_tests;
