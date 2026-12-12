//! 分块 `ParagraphId` → slot 映射（`ChunkedSlotMap`）。
//!
//! 从 `chunked_vec.rs` 按职责拆分：本文件只负责稳定块标识与 slot 定位，
//! 前缀和与持久向量分别位于 `prefix_sum.rs` / `persistent_vec.rs`。

use std::collections::HashMap;
use std::fmt::Debug;

use super::super::types::ParagraphId;
use super::DEFAULT_CHUNK_CAPACITY;

// ══════════════════════════════════════════════════════════════════════════
// ── ChunkedSlotMap：分块 ParagraphId → slot 映射 ──
// ══════════════════════════════════════════════════════════════════════════

/// 稳定叶块标识。
///
/// Issue #901 第三十七轮问题1: 引入稳定 `BlockId` 替代以位置编号为值的 `id_to_block`。
/// 一次拆段/合段只改变受影响叶块的 ID 定位；后缀块身份不变，**不**遍历后缀更新其
/// 全局块编号。`BlockId` 由 `ChunkedSlotMap.next_block_id` 递增分配，永不复用。
type BlockId = u64;

/// 分块 slot 映射的一个块。
#[derive(Clone, Debug)]
struct SlotBlock {
    /// 本块的稳定标识，splice 后后缀块的 `block_id` 不变。
    block_id: BlockId,
    /// 块内按 slot 顺序的 ParagraphId。
    ids: Vec<ParagraphId>,
    /// ID → 块内索引的反向查找表。
    id_to_local: HashMap<ParagraphId, usize>,
}

/// 分块 ParagraphId → slot（逻辑序号）映射 — 结构共享持久分块树。
///
/// Issue #901 第三十七轮问题1: 消除 `id_to_block` COW 全图复制和后缀 ID 重新定位。
///
/// # 核心设计
///
/// `id_to_block: Arc<HashMap<ParagraphId, BlockId>>` 的值是**稳定叶块标识** `BlockId`
/// 而非位置索引。splice 时后缀块的 `BlockId` 不变，因此**不遍历后缀块**更新其 ID 映射，
/// 消除了旧实现 O(后缀段数) 的后缀 ID 重新定位。
///
/// `block_id_to_index: Arc<HashMap<BlockId, usize>>` 维护 `BlockId → blocks Vec 索引`。
/// 其键数量是块数 O(n/B) 而非段落数 O(n)，splice 时后缀块索引平移是 O(后缀块数) =
/// O(后缀段数/B)，比旧实现 O(后缀段数) 好一个 B 因子。
///
/// `slot(id)` 通过 `id_to_block` O(1) 得 `BlockId`，`block_id_to_index` O(1) 得块索引，
/// `block_starts[block_idx]` O(1) 取块起始 slot，`block.id_to_local[id]` O(1) 取块内偏移，
/// 总 O(1)。
///
/// `blocks` / `block_starts` / `id_to_block` / `block_id_to_index` 均用 `Arc` 包装，
/// `Clone` 仅 `Arc::clone` O(1)，不深拷任何块内容。
///
/// # 不变量
///
/// - `blocks[i]` 的 `ids` 和 `id_to_local` 一致：`id_to_local[ids[j]] == j`。
/// - `block_starts[i] == blocks[0..i] 的 ids.len() 之和`，`block_starts[0] == 0`。
/// - `id_to_block[id] == block_id` 当且仅当存在 `i` 使 `blocks[i].block_id == block_id`
///   且 `blocks[i].id_to_local` 含 `id`。
/// - `block_id_to_index[block_id] == i` 当且仅当 `blocks[i].block_id == block_id`。
/// - 每块 `ids.len()` 在 `[1, 2*chunk_capacity]` 范围内。
/// - `total_len == 所有块 ids.len() 之和`。
pub struct ChunkedSlotMap {
    /// 结构共享的块列表。`Arc<Vec<Arc<SlotBlock>>>`：外层 Arc 共享块列表，
    /// 内层 Arc 共享单个块。Clone O(1)，splice 时未改块 Arc::clone 共享。
    blocks: std::sync::Arc<Vec<std::sync::Arc<SlotBlock>>>,
    /// 块起始 slot 前缀和：`block_starts[i]` = 前 i 块的 ids 总 len。
    /// 长度 = `blocks.len() + 1`，`block_starts[0] == 0`。
    block_starts: std::sync::Arc<Vec<usize>>,
    /// ID → 稳定叶块标识定位。值是 `BlockId` 而非位置索引，splice 后后缀块映射不变。
    id_to_block: std::sync::Arc<HashMap<ParagraphId, BlockId>>,
    /// 稳定叶块标识 → blocks Vec 索引。键数量 O(块数)，splice 时后缀索引平移 O(后缀块数)。
    block_id_to_index: std::sync::Arc<HashMap<BlockId, usize>>,
    /// 下一个待分配的 `BlockId`，递增不复用。
    next_block_id: BlockId,
    chunk_capacity: usize,
    total_len: usize,
}

impl Clone for ChunkedSlotMap {
    /// O(1) 结构共享 clone — 四个 `Arc::clone` + 标量，不深拷任何块内容。
    fn clone(&self) -> Self {
        Self {
            blocks: std::sync::Arc::clone(&self.blocks),
            block_starts: std::sync::Arc::clone(&self.block_starts),
            id_to_block: std::sync::Arc::clone(&self.id_to_block),
            block_id_to_index: std::sync::Arc::clone(&self.block_id_to_index),
            next_block_id: self.next_block_id,
            chunk_capacity: self.chunk_capacity,
            total_len: self.total_len,
        }
    }
}

impl Debug for ChunkedSlotMap {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ChunkedSlotMap")
            .field("block_count", &self.blocks.len())
            .field("chunk_capacity", &self.chunk_capacity)
            .field("total_len", &self.total_len)
            .finish()
    }
}

impl Default for ChunkedSlotMap {
    fn default() -> Self {
        Self::new()
    }
}

impl ChunkedSlotMap {
    /// 创建空的分块 slot 映射。
    pub fn new() -> Self {
        Self {
            blocks: std::sync::Arc::new(Vec::new()),
            block_starts: std::sync::Arc::new(vec![0]),
            id_to_block: std::sync::Arc::new(HashMap::new()),
            block_id_to_index: std::sync::Arc::new(HashMap::new()),
            next_block_id: 1,
            chunk_capacity: DEFAULT_CHUNK_CAPACITY,
            total_len: 0,
        }
    }

    /// 从 ID 数组创建（slot = 数组索引）。
    pub fn from_ids(ids: Vec<ParagraphId>) -> Self {
        Self::from_ids_with_capacity(ids, DEFAULT_CHUNK_CAPACITY)
    }

    /// 从 ID 数组创建，指定块容量。
    pub fn from_ids_with_capacity(ids: Vec<ParagraphId>, chunk_capacity: usize) -> Self {
        let cap = chunk_capacity.max(1);
        let total_len = ids.len();
        let slot_blocks = Self::split_into_blocks(ids, cap);
        let mut next_block_id: BlockId = 1;
        let blocks: Vec<std::sync::Arc<SlotBlock>> = slot_blocks
            .into_iter()
            .map(|sb| {
                let block_id = next_block_id;
                next_block_id += 1;
                std::sync::Arc::new(SlotBlock {
                    block_id,
                    ids: sb.ids,
                    id_to_local: sb.id_to_local,
                })
            })
            .collect();
        let block_starts = Self::compute_block_starts(&blocks);
        let id_to_block = Self::compute_id_to_block(&blocks);
        let block_id_to_index = Self::compute_block_id_to_index(&blocks);
        Self {
            blocks: std::sync::Arc::new(blocks),
            block_starts: std::sync::Arc::new(block_starts),
            id_to_block: std::sync::Arc::new(id_to_block),
            block_id_to_index: std::sync::Arc::new(block_id_to_index),
            next_block_id,
            chunk_capacity: cap,
            total_len,
        }
    }

    /// 从 HashMap 创建（按 slot 排序后分块）。
    pub fn from_hash_map(map: &HashMap<ParagraphId, usize>) -> Self {
        if map.is_empty() {
            return Self::new();
        }
        let max_slot = map.values().copied().max().unwrap_or(0);
        let mut ids = vec![ParagraphId::INVALID; max_slot + 1];
        for (&id, &slot) in map {
            if slot < ids.len() {
                ids[slot] = id;
            }
        }
        Self::from_ids(ids)
    }

    /// 元素数量。
    pub fn len(&self) -> usize {
        self.total_len
    }

    /// 是否为空。
    pub fn is_empty(&self) -> bool {
        self.total_len == 0
    }

    /// 清空所有数据。
    pub fn clear(&mut self) {
        self.blocks = std::sync::Arc::new(Vec::new());
        self.block_starts = std::sync::Arc::new(vec![0]);
        self.id_to_block = std::sync::Arc::new(HashMap::new());
        self.block_id_to_index = std::sync::Arc::new(HashMap::new());
        // next_block_id 继续递增，不复用旧 BlockId，保证跨 clear 的标识唯一性。
        self.total_len = 0;
    }

    /// 查询 `id` 对应的 slot（逻辑序号）。
    ///
    /// Issue #901 第三十七轮问题1: 通过 `id_to_block` O(1) 得稳定 `BlockId`，
    /// `block_id_to_index` O(1) 得块索引，`block_starts[block_idx]` O(1) 取块起始 slot，
    /// `block.id_to_local[id]` O(1) 取块内偏移，总 O(1)。
    pub fn slot(&self, id: ParagraphId) -> Option<usize> {
        let &block_id = self.id_to_block.get(&id)?;
        let &block_idx = self.block_id_to_index.get(&block_id)?;
        let block = &self.blocks[block_idx];
        let &local = block.id_to_local.get(&id)?;
        Some(self.block_starts[block_idx] + local)
    }

    /// 是否包含 `id`。O(1)。
    pub fn contains(&self, id: ParagraphId) -> bool {
        self.id_to_block.contains_key(&id)
    }

    /// 查询 `slot`（逻辑序号）处的稳定 ID。O(1)。
    ///
    /// Issue #904 复核 11: 构建整章段落锚点时按 slot 取稳定 `ParagraphId`，
    /// 不必为拿段落 ID 去物化整章视觉行（那会 clone 每段的文本与图片）。
    pub fn id_at_slot(&self, slot: usize) -> Option<ParagraphId> {
        if slot >= self.total_len {
            return None;
        }
        let (chunk_idx, local_idx) = self.find_chunk(slot);
        self.blocks
            .get(chunk_idx)
            .and_then(|block| block.ids.get(local_idx))
            .copied()
    }

    /// 在 `index` 处插入 `id`。
    ///
    /// O(块数 + B)。
    pub fn insert(&mut self, index: usize, id: ParagraphId) {
        let insert_pos = index.min(self.total_len);
        self.splice(insert_pos, insert_pos, vec![id]);
    }

    /// 删除 `index` 处的 ID，返回旧 ID。越界返回 `None`。
    ///
    /// O(块数 + B)。
    pub fn remove(&mut self, index: usize) -> Option<ParagraphId> {
        if index >= self.total_len {
            return None;
        }
        let (chunk_idx, local_idx) = self.find_chunk(index);
        let old = self.blocks[chunk_idx].ids[local_idx];
        self.splice(index, index + 1, Vec::new());
        Some(old)
    }

    /// 局部 splice — 删除 `[start, end)` 范围的 ID，插入 `new_ids`。
    ///
    /// Issue #901 第三十七轮问题1: 消除后缀 ID 重新定位。
    ///
    /// `id_to_block` 的值是稳定 `BlockId` 而非位置索引。splice 时只删除/添加受影响块中
    /// ID 的映射，**后缀块的 `BlockId` 不变，不遍历后缀更新 `id_to_block`**，消除了旧实现
    /// O(后缀段数) 的后缀 ID 重新定位。
    ///
    /// `block_id_to_index` 的后缀块索引平移是 O(后缀块数) = O(后缀段数/B)，比旧实现
    /// O(后缀段数) 好一个 B 因子。重建 `block_starts` O(块数)。
    pub fn splice(&mut self, start: usize, end: usize, new_ids: Vec<ParagraphId>) {
        let splice_start = start.min(self.total_len);
        let splice_end = end.min(self.total_len);
        if splice_start > splice_end {
            return;
        }
        let new_count = new_ids.len();

        if splice_start == splice_end && new_count == 0 {
            return;
        }

        // 空根插入/删除。
        if self.blocks.is_empty() {
            if new_count == 0 {
                return;
            }
            let slot_blocks = Self::split_into_blocks(new_ids, self.chunk_capacity);
            let blocks: Vec<std::sync::Arc<SlotBlock>> = slot_blocks
                .into_iter()
                .map(|sb| {
                    let block_id = self.next_block_id;
                    self.next_block_id += 1;
                    std::sync::Arc::new(SlotBlock {
                        block_id,
                        ids: sb.ids,
                        id_to_local: sb.id_to_local,
                    })
                })
                .collect();
            let block_starts = Self::compute_block_starts(&blocks);
            let id_to_block = Self::compute_id_to_block(&blocks);
            let block_id_to_index = Self::compute_block_id_to_index(&blocks);
            self.blocks = std::sync::Arc::new(blocks);
            self.block_starts = std::sync::Arc::new(block_starts);
            self.id_to_block = std::sync::Arc::new(id_to_block);
            self.block_id_to_index = std::sync::Arc::new(block_id_to_index);
            self.total_len = new_count;
            return;
        }

        let (sc, sl) = self.find_chunk(splice_start);
        let (ec, el) = self.find_chunk(splice_end);

        // 提取前缀和后缀。
        let prefix: Vec<ParagraphId> = self.blocks[sc].ids[..sl].to_vec();
        let suffix: Vec<ParagraphId> = self.blocks[ec].ids[el..].to_vec();

        // 组装新 IDs：prefix + new_ids + suffix。
        let mut all_new = prefix;
        all_new.extend(new_ids);
        all_new.extend(suffix);

        // 重新分块受影响区域，并为每个新块分配稳定 BlockId。
        let new_slot_blocks = Self::split_into_blocks(all_new, self.chunk_capacity);
        let new_blocks: Vec<std::sync::Arc<SlotBlock>> = new_slot_blocks
            .into_iter()
            .map(|sb| {
                let block_id = self.next_block_id;
                self.next_block_id += 1;
                std::sync::Arc::new(SlotBlock {
                    block_id,
                    ids: sb.ids,
                    id_to_local: sb.id_to_local,
                })
            })
            .collect();
        let new_block_count = new_blocks.len();
        let old_block_count = ec - sc + 1;

        // 保存旧受影响块 [sc, ec] 的 ID 列表，供增量删除 id_to_block 映射。
        // 在 make_mut 之前用不可变借用收集，避免借用冲突。
        let old_affected_ids: Vec<ParagraphId> = (sc..=ec)
            .flat_map(|i| self.blocks[i].ids.iter().copied())
            .collect();

        // 保存旧受影响块 [sc, ec] 的 BlockId，供增量删除 block_id_to_index 映射。
        // Issue #901 第三十八轮缺口2: next_block_id 单调增长且从不复用，旧 BlockId 必须
        // 显式 remove，否则 block_id_to_index 会累积已删除块的 key 导致 Map 随编辑次数增长。
        let old_affected_block_ids: Vec<BlockId> =
            (sc..=ec).map(|i| self.blocks[i].block_id).collect();

        // 结构共享 splice：make_mut blocks（refcount==1 原地改，refcount>1 O(块数) 浅拷），
        // 替换受影响块。未改块（前缀块 [0,sc) 和后缀块 [ec+1, len)）Arc::clone 共享。
        let blocks_mut = std::sync::Arc::make_mut(&mut self.blocks);
        blocks_mut.splice(sc..=ec, new_blocks);

        // 增量更新 id_to_block：只改受影响块的 ID 映射，**不遍历后缀块**。
        // 后缀块的 BlockId 不变，id_to_block 中后缀 ID 的映射保持正确。
        let id_map = std::sync::Arc::make_mut(&mut self.id_to_block);
        // 1. 删除旧受影响块 [sc, ec] 中所有 ID 的映射。
        for &id in &old_affected_ids {
            id_map.remove(&id);
        }
        // 2. 添加新受影响块中所有 ID 的映射（值是稳定 BlockId）。
        for b in blocks_mut[sc..sc + new_block_count].iter() {
            for &id in &b.ids {
                id_map.insert(id, b.block_id);
            }
        }
        // 不遍历后缀块更新 id_to_block — BlockId 不变，映射保持正确。

        // 更新 block_id_to_index：受影响块 + 后缀块索引平移。
        // 键数量是块数 O(n/B)，后缀平移 O(后缀块数) = O(后缀段数/B)。
        let idx_map = std::sync::Arc::make_mut(&mut self.block_id_to_index);
        // 1. 删除旧受影响块的 BlockId 映射（Issue #901 第三十八轮缺口2: 避免长期内存增长）。
        for &old_bid in &old_affected_block_ids {
            idx_map.remove(&old_bid);
        }
        // 2. 受影响块：新 BlockId → 新块索引。
        for (i, b) in blocks_mut[sc..sc + new_block_count].iter().enumerate() {
            idx_map.insert(b.block_id, sc + i);
        }
        // 3. 后缀块索引平移：BlockId 不变，但 blocks Vec 中位置变了。
        let delta = (new_block_count as isize) - (old_block_count as isize);
        if delta != 0 {
            let suffix_start = sc + new_block_count;
            for i in suffix_start..blocks_mut.len() {
                idx_map.insert(blocks_mut[i].block_id, i);
            }
        }

        // 增量更新 block_starts：前缀 [0, sc] 不变，从 sc 开始重新累加后续块。
        let starts = std::sync::Arc::make_mut(&mut self.block_starts);
        let total_blocks = blocks_mut.len();
        starts.truncate(sc + 1);
        for i in sc..total_blocks {
            let prev = *starts.last().unwrap();
            starts.push(prev + blocks_mut[i].ids.len());
        }

        self.total_len = self.total_len - (splice_end - splice_start) + new_count;
    }

    /// 构建完整 `HashMap<ParagraphId, usize>`。
    ///
    /// O(段落数)。
    pub fn to_hash_map(&self) -> HashMap<ParagraphId, usize> {
        let mut map = HashMap::with_capacity(self.total_len);
        for (i, b) in self.blocks.iter().enumerate() {
            let offset = self.block_starts[i];
            for (local, &id) in b.ids.iter().enumerate() {
                map.insert(id, offset + local);
            }
        }
        map
    }

    /// 从 entries 重建（entries 按 slot 顺序提供 ID）。
    ///
    /// `id_at_slot: Fn(usize) -> ParagraphId`，对每个 slot 返回 ID。
    pub fn rebuild_from<F>(&mut self, len: usize, id_at_slot: F)
    where
        F: Fn(usize) -> ParagraphId,
    {
        let mut ids = Vec::with_capacity(len);
        for i in 0..len {
            ids.push(id_at_slot(i));
        }
        *self = Self::from_ids_with_capacity(ids, self.chunk_capacity);
    }

    // ── 内部辅助方法 ──

    /// 找到 `index` 所在块号和块内偏移。用 `block_starts` 二分 O(log 块数)。
    fn find_chunk(&self, index: usize) -> (usize, usize) {
        if self.blocks.is_empty() {
            return (0, 0);
        }
        if index >= self.total_len {
            let last_idx = self.blocks.len() - 1;
            let last_len = self.blocks[last_idx].ids.len();
            return (last_idx, last_len);
        }
        // block_starts[i] = 前 i 块总 len，递增。
        // 找最大 i 使得 block_starts[i] <= index。
        let starts = &*self.block_starts;
        let n = self.blocks.len();
        let mut lo = 0usize;
        let mut hi = n;
        while lo < hi {
            let mid = (lo + hi).div_ceil(2);
            if starts[mid] <= index {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        let chunk_idx = lo;
        let local_idx = index - starts[chunk_idx];
        (chunk_idx, local_idx)
    }

    /// 计算块起始 slot 前缀和。`block_starts[i]` = 前 i 块 ids 总 len。
    fn compute_block_starts(blocks: &[std::sync::Arc<SlotBlock>]) -> Vec<usize> {
        let mut starts = Vec::with_capacity(blocks.len() + 1);
        let mut acc = 0usize;
        starts.push(acc);
        for b in blocks {
            acc += b.ids.len();
            starts.push(acc);
        }
        starts
    }

    /// 计算 ID → 稳定叶块标识定位映射。
    fn compute_id_to_block(blocks: &[std::sync::Arc<SlotBlock>]) -> HashMap<ParagraphId, BlockId> {
        let total: usize = blocks.iter().map(|b| b.ids.len()).sum();
        let mut map = HashMap::with_capacity(total);
        for b in blocks.iter() {
            for &id in &b.ids {
                map.insert(id, b.block_id);
            }
        }
        map
    }

    /// 计算 稳定叶块标识 → blocks Vec 索引映射。
    fn compute_block_id_to_index(blocks: &[std::sync::Arc<SlotBlock>]) -> HashMap<BlockId, usize> {
        let mut map = HashMap::with_capacity(blocks.len());
        for (i, b) in blocks.iter().enumerate() {
            map.insert(b.block_id, i);
        }
        map
    }

    /// 构建一个 slot 块（不带 block_id，由调用方补充）。
    fn build_block(ids: Vec<ParagraphId>) -> SlotBlock {
        let mut id_to_local = HashMap::with_capacity(ids.len());
        for (i, &id) in ids.iter().enumerate() {
            id_to_local.insert(id, i);
        }
        // block_id 由 from_ids_with_capacity / splice 调用方分配，此处填 0 占位。
        SlotBlock {
            block_id: 0,
            ids,
            id_to_local,
        }
    }

    /// 将 Vec 分成多个块（返回裸 SlotBlock，供 from_ids 等包装 Arc）。
    fn split_into_blocks(ids: Vec<ParagraphId>, capacity: usize) -> Vec<SlotBlock> {
        if ids.is_empty() {
            return Vec::new();
        }
        let cap = capacity.max(1);
        let mut blocks = Vec::new();
        let mut start = 0usize;
        while start < ids.len() {
            let end = (start + cap).min(ids.len());
            let chunk_ids = ids[start..end].to_vec();
            blocks.push(Self::build_block(chunk_ids));
            start = end;
        }
        blocks
    }
}
