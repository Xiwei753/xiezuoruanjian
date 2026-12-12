//! 分块前缀和：`PrefixNum` 数值抽象与 `ChunkedPrefixSum`。
//!
//! 从 `chunked_vec.rs` 按职责拆分：本文件只负责分块前缀和结构，
//! slot 映射与持久向量分别位于 `slot_map.rs` / `persistent_vec.rs`。

use std::fmt::Debug;

use super::DEFAULT_CHUNK_CAPACITY;

// ══════════════════════════════════════════════════════════════════════════
// ── PrefixNum trait：分块前缀和的数值类型抽象 ──
// ══════════════════════════════════════════════════════════════════════════

/// 分块前缀和的数值类型 trait。
///
/// 抽象 f64（高度）和 usize（行数/byte 长度）的公共操作。
/// `le` 用于累积查找，假设前缀和单调非减（值非负）。
pub trait PrefixNum: Clone + Copy + Default + Debug {
    /// 加法。
    fn add(self, rhs: Self) -> Self;
    /// 减法。调用方保证 `self >= rhs`（前缀和场景下不会下溢）。
    fn sub(self, rhs: Self) -> Self;
    /// `self <= other`，用于累积查找。
    fn le(&self, other: &Self) -> bool;
}

impl PrefixNum for f64 {
    #[inline]
    fn add(self, rhs: Self) -> Self {
        self + rhs
    }
    #[inline]
    fn sub(self, rhs: Self) -> Self {
        self - rhs
    }
    #[inline]
    fn le(&self, other: &Self) -> bool {
        // 假设无 NaN（高度/偏移都是有限非负值）。
        *self <= *other
    }
}

impl PrefixNum for usize {
    #[inline]
    fn add(self, rhs: Self) -> Self {
        self + rhs
    }
    #[inline]
    fn sub(self, rhs: Self) -> Self {
        self - rhs
    }
    #[inline]
    fn le(&self, other: &Self) -> bool {
        *self <= *other
    }
}

// ══════════════════════════════════════════════════════════════════════════
// ── ChunkedPrefixSum：分块前缀和 ──
// ══════════════════════════════════════════════════════════════════════════

/// 分块前缀和的一个块。
#[derive(Clone, Debug)]
struct PrefixChunk<T> {
    /// 块内原始值。
    values: Vec<T>,
    /// 块内前缀和：`local_prefix[i] = values[0] + ... + values[i-1]`。
    /// 长度 = `values.len() + 1`，`local_prefix[0] = zero`，`local_prefix[len] = sum`。
    local_prefix: Vec<T>,
    /// 本块总和（= `local_prefix.last()`）。
    sum: T,
}

/// 分块前缀和 — 支持 O(B + n/B) 的 prefix_sum、update、splice、find_by_accumulated。
///
/// 替代旧的 `Vec + Fenwick BIT` 结构。BIT 的中间插删需 O(n) 重建（索引编码子树区间），
/// 分块前缀和的中间插删只影响受影响块 O(B + n/B)。
///
/// # 不变量
///
/// - 每块 `values.len()` 在 `[1, 2*chunk_capacity]` 范围内（splice 后可能短暂超 B，
///   分裂时保证 ≤ 2B）。
/// - `local_prefix` 长度 = `values.len() + 1`，`local_prefix[0] = T::default()`。
/// - `sum = local_prefix.last()`。
/// - `total = 所有块 sum 之和`。
/// - `total_len = 所有块 values.len() 之和`。
#[derive(Clone, Debug)]
pub struct ChunkedPrefixSum<T: PrefixNum> {
    chunks: Vec<PrefixChunk<T>>,
    chunk_capacity: usize,
    total_len: usize,
    total: T,
}

impl<T: PrefixNum> Default for ChunkedPrefixSum<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: PrefixNum> ChunkedPrefixSum<T> {
    /// 创建空的分块前缀和。
    pub fn new() -> Self {
        Self {
            chunks: Vec::new(),
            chunk_capacity: DEFAULT_CHUNK_CAPACITY,
            total_len: 0,
            total: T::default(),
        }
    }

    /// 从值数组创建分块前缀和。
    pub fn from_values(values: Vec<T>) -> Self {
        Self::from_values_with_capacity(values, DEFAULT_CHUNK_CAPACITY)
    }

    /// 从值数组创建，指定块容量。
    pub fn from_values_with_capacity(values: Vec<T>, chunk_capacity: usize) -> Self {
        let cap = chunk_capacity.max(1);
        let total_len = values.len();
        let total: T = values
            .iter()
            .copied()
            .fold(T::default(), |acc, v| acc.add(v));
        let chunks = Self::split_into_chunks(values, cap);
        Self {
            chunks,
            chunk_capacity: cap,
            total_len,
            total,
        }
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
        self.chunks.clear();
        self.total_len = 0;
        self.total = T::default();
    }

    /// 所有元素总和。O(1)。
    pub fn total_sum(&self) -> T {
        self.total
    }

    /// 获取元素 `index` 的值。越界返回 `None`。
    pub fn get(&self, index: usize) -> Option<T> {
        if index >= self.total_len {
            return None;
        }
        let (chunk_idx, local_idx) = self.find_chunk(index);
        self.chunks
            .get(chunk_idx)
            .and_then(|c| c.values.get(local_idx).copied())
    }

    /// 前缀和：`values[0] + values[1] + ... + values[k-1]`。
    ///
    /// `k == 0` 返回 zero，`k >= len` 返回 total。
    /// O(块数)。
    pub fn prefix_sum(&self, k: usize) -> T {
        let k = k.min(self.total_len);
        let mut acc = T::default();
        let mut offset = 0usize;
        for c in &self.chunks {
            let clen = c.values.len();
            if k <= offset {
                break;
            }
            if k >= offset + clen {
                acc = acc.add(c.sum);
                offset += clen;
            } else {
                // k 在本块内
                let local_k = k - offset;
                acc = acc.add(c.local_prefix[local_k]);
                return acc;
            }
        }
        acc
    }

    /// 单点更新：`values[index] = new_value`。
    ///
    /// 返回旧值，越界返回 `None`。
    /// O(块数 + B)（找块 O(块数) + 重建块内前缀和 O(B)）。
    pub fn update(&mut self, index: usize, new_value: T) -> Option<T> {
        if index >= self.total_len {
            return None;
        }
        let (chunk_idx, local_idx) = self.find_chunk(index);
        let chunk = &mut self.chunks[chunk_idx];
        let old = chunk.values[local_idx];
        chunk.values[local_idx] = new_value;
        Self::rebuild_chunk_prefix(chunk);
        // 更新 total：total += new_value - old
        if new_value.le(&old) {
            self.total = self.total.sub(old.sub(new_value));
        } else {
            self.total = self.total.add(new_value.sub(old));
        }
        Some(old)
    }

    /// 局部 splice — 删除 `[start, end)` 范围，插入 `new_values`。
    ///
    /// 前缀段 `[0, start)` 和后缀段 `[end, len)` 保留不动。
    /// O(块数 + B + new_values.len())。
    pub fn splice(&mut self, start: usize, end: usize, new_values: Vec<T>) {
        let splice_start = start.min(self.total_len);
        let splice_end = end.min(self.total_len);
        if splice_start > splice_end {
            return;
        }
        let new_count = new_values.len();

        if splice_start == splice_end && new_count == 0 {
            return;
        }

        // 空根插入/删除：chunks 为空时 find_chunk 返回 (0,0)，self.chunks[0] 越界。
        // 把空根插入作为合法基础操作，不调用 find_chunk。
        if self.chunks.is_empty() {
            if new_count == 0 {
                // 空根删除保持空根。
                return;
            }
            // 从 new_values 直接创建首块。
            self.chunks = Self::split_into_chunks(new_values, self.chunk_capacity);
            self.total_len = new_count;
            self.recompute_total();
            return;
        }

        let (sc, sl) = self.find_chunk(splice_start);
        let (ec, el) = self.find_chunk(splice_end);

        // 提取前缀（sc 块中 sl 之前）和后缀（ec 块中 el 之后）。
        let prefix: Vec<T> = self.chunks[sc].values[..sl].to_vec();
        let suffix: Vec<T> = self.chunks[ec].values[el..].to_vec();

        // 组装新值：prefix + new_values + suffix。
        let mut all_new = prefix;
        all_new.extend(new_values);
        all_new.extend(suffix);

        // 重新分块，替换 chunks[sc..=ec]。
        let new_chunks = Self::split_into_chunks(all_new, self.chunk_capacity);
        self.chunks.splice(sc..=ec, new_chunks);

        // 更新 total_len 和 total。
        self.total_len = self.total_len - (splice_end - splice_start) + new_count;
        self.recompute_total();
    }

    /// 在 `index` 处插入 `value`。
    ///
    /// O(块数 + B)。
    pub fn insert(&mut self, index: usize, value: T) {
        let insert_pos = index.min(self.total_len);
        self.splice(insert_pos, insert_pos, vec![value]);
    }

    /// 删除 `index` 处的元素，返回旧值。越界返回 `None`。
    ///
    /// O(块数 + B)。
    pub fn remove(&mut self, index: usize) -> Option<T> {
        if index >= self.total_len {
            return None;
        }
        let old = self.get(index)?;
        self.splice(index, index + 1, Vec::new());
        Some(old)
    }

    /// 末尾追加 `value`。O(1) 摊还（末尾块未满时 O(1)，满时分裂 O(B)）。
    pub fn push(&mut self, value: T) {
        let cap = self.chunk_capacity;
        let need_new_block = self
            .chunks
            .last()
            .is_none_or(|last| last.values.len() >= cap);
        if need_new_block {
            self.chunks.push(Self::build_chunk(vec![value]));
        } else {
            let last_idx = self.chunks.len() - 1;
            self.chunks[last_idx].values.push(value);
            Self::rebuild_chunk_prefix(&mut self.chunks[last_idx]);
        }
        self.total_len += 1;
        self.total = self.total.add(value);
    }

    /// 确保长度匹配 `expected_len`，新增元素用 `default` 填充。
    ///
    /// 返回 `true` 表示发生了变化。
    pub fn ensure_len(&mut self, expected_len: usize, default: T) -> bool {
        if self.total_len == expected_len {
            return false;
        }
        if expected_len > self.total_len {
            let extra = expected_len - self.total_len;
            for _ in 0..extra {
                self.push(default);
            }
        } else {
            // 缩容：删除末尾多余元素。
            self.splice(expected_len, self.total_len, Vec::new());
        }
        true
    }

    /// 从值数组重建整个索引。
    pub fn rebuild(&mut self, values: Vec<T>) {
        let cap = self.chunk_capacity;
        let total_len = values.len();
        let total: T = values
            .iter()
            .copied()
            .fold(T::default(), |acc, v| acc.add(v));
        let chunks = Self::split_into_chunks(values, cap);
        self.chunks = chunks;
        self.total_len = total_len;
        self.total = total;
    }

    /// 累积查找 — 返回最大 `index` 使得 `prefix_sum(index) <= target`。
    ///
    /// - `target < values[0]` → 返回 0
    /// - `target >= total` → 返回 `total_len`
    /// - 空索引 → 返回 0
    ///
    /// O(块数 + B)（块级遍历 + 命中块内线性）。
    pub fn find_by_accumulated(&self, target: T) -> usize {
        if self.total_len == 0 {
            return 0;
        }
        let mut acc = T::default();
        let mut offset = 0usize;
        for c in &self.chunks {
            let block_end = acc.add(c.sum);
            if block_end.le(&target) {
                // 整块都在 <= target 范围。
                acc = block_end;
                offset += c.values.len();
            } else {
                // target 落在本块内，块内线性找。
                for i in 0..c.values.len() {
                    let next = acc.add(c.values[i]);
                    if next.le(&target) {
                        acc = next;
                        offset += 1;
                    } else {
                        return offset;
                    }
                }
                return offset;
            }
        }
        offset
    }

    /// 转为扁平 Vec（用于兼容需要 Vec 的消费方）。O(n)。
    #[allow(dead_code)]
    pub fn to_vec(&self) -> Vec<T> {
        let mut result = Vec::with_capacity(self.total_len);
        for c in &self.chunks {
            result.extend_from_slice(&c.values);
        }
        result
    }

    // ── 内部辅助方法 ──

    /// 找到 `index` 所在块号和块内偏移。
    ///
    /// `index < total_len` → 返回所在块。
    /// `index >= total_len` → 返回最后一个块的末尾（或 (0, 0) 如果空）。
    fn find_chunk(&self, index: usize) -> (usize, usize) {
        let mut offset = 0usize;
        for (i, c) in self.chunks.iter().enumerate() {
            let clen = c.values.len();
            if index < offset + clen {
                return (i, index - offset);
            }
            offset += clen;
        }
        // index >= total_len：返回最后一个块的末尾。
        let last_idx = self.chunks.len().saturating_sub(1);
        let last_len = self.chunks.last().map_or(0, |c| c.values.len());
        (last_idx, last_len)
    }

    /// 重新计算 total（遍历所有块 sum）。O(块数)。
    fn recompute_total(&mut self) {
        let mut total = T::default();
        for c in &self.chunks {
            total = total.add(c.sum);
        }
        self.total = total;
    }

    /// 构建一个块（计算 local_prefix 和 sum）。
    fn build_chunk(values: Vec<T>) -> PrefixChunk<T> {
        let mut local_prefix = Vec::with_capacity(values.len() + 1);
        let mut acc = T::default();
        local_prefix.push(acc);
        for &v in &values {
            acc = acc.add(v);
            local_prefix.push(acc);
        }
        let sum = acc;
        PrefixChunk {
            values,
            local_prefix,
            sum,
        }
    }

    /// 重建块的 local_prefix 和 sum（values 已修改）。
    fn rebuild_chunk_prefix(chunk: &mut PrefixChunk<T>) {
        let mut acc = T::default();
        chunk.local_prefix.clear();
        chunk.local_prefix.reserve(chunk.values.len() + 1);
        chunk.local_prefix.push(acc);
        for &v in &chunk.values {
            acc = acc.add(v);
            chunk.local_prefix.push(acc);
        }
        chunk.sum = acc;
    }

    /// 将 Vec 分成多个块。
    fn split_into_chunks(values: Vec<T>, capacity: usize) -> Vec<PrefixChunk<T>> {
        if values.is_empty() {
            return Vec::new();
        }
        let cap = capacity.max(1);
        let mut chunks = Vec::new();
        let mut start = 0usize;
        while start < values.len() {
            let end = (start + cap).min(values.len());
            // SAFETY: start..end 是 Vec 的有效范围。
            let chunk_values = values[start..end].to_vec();
            chunks.push(Self::build_chunk(chunk_values));
            start = end;
        }
        chunks
    }
}
