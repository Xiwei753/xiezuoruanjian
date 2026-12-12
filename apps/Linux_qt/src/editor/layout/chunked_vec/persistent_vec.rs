//! 结构共享分块向量（`PersistentChunkedVec`）及其迭代器。
//!
//! 从 `chunked_vec.rs` 按职责拆分：本文件只负责 O(1) clone / 局部 splice
//! 的分块向量，前缀和与 slot 映射分别位于 `prefix_sum.rs` / `slot_map.rs`。

use std::fmt::Debug;
use std::sync::Arc;

use super::DEFAULT_CHUNK_CAPACITY;

// ══════════════════════════════════════════════════════════════════════════
// ── PersistentChunkedVec：结构共享分块向量 ──
// ══════════════════════════════════════════════════════════════════════════

/// 持久化分块向量 — O(1) clone、O(B + n/B) splice、O(log(n/B)) 随机访问。
///
/// Issue #901 第三十六轮问题3: 消除 entries/visual_lines/prev_paragraphs
/// 的 Vec::splice 后缀 memmove。
///
/// # 核心设计
///
/// 将元素按固定块大小 B 分块存储，每块 `Arc<Vec<T>>`。
/// clone 仅 Arc::clone 块列表和前缀和数组，O(1)。
/// splice 只重建受影响块（1-2 块），前缀/后缀块 Arc::clone 共享，O(B + n/B)。
///
/// # 复杂度
///
/// | 操作 | Vec | PersistentChunkedVec |
/// |------|-----|---------------------|
/// | clone | O(n) | O(1) |
/// | splice | O(n) memmove | O(n/B + k*B) |
/// | get/get_mut | O(1) | O(log(n/B)) |
/// | iter | O(1) | O(1) per element |
/// | push | O(1) amortized | O(1) amortized |
pub struct PersistentChunkedVec<T: Clone> {
    /// 分块列表，每块 `Arc<Vec<T>>`，clone 时 Arc 共享。
    chunks: Arc<Vec<Arc<Vec<T>>>>,
    /// 块起始索引前缀和：`chunk_starts[i]` = 前 i 块的元素总数。
    /// `chunk_starts[0] == 0`，`chunk_starts[len] == total_len`。
    chunk_starts: Arc<Vec<usize>>,
    /// 每块最大容量 B。
    chunk_capacity: usize,
    /// 元素总数。
    total_len: usize,
}

impl<T: Clone> PersistentChunkedVec<T> {
    /// 创建空向量，使用默认块容量。
    pub fn new() -> Self {
        Self::with_capacity(DEFAULT_CHUNK_CAPACITY)
    }

    /// 创建空向量，指定块容量。
    pub fn with_capacity(chunk_capacity: usize) -> Self {
        let cap = chunk_capacity.max(1);
        Self {
            chunks: Arc::new(Vec::new()),
            chunk_starts: Arc::new(vec![0]),
            chunk_capacity: cap,
            total_len: 0,
        }
    }

    /// 元素总数。
    #[inline]
    pub fn len(&self) -> usize {
        self.total_len
    }

    /// 是否为空。
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.total_len == 0
    }

    /// 块容量 B。
    #[inline]
    pub fn chunk_capacity(&self) -> usize {
        self.chunk_capacity
    }

    /// 清空向量。
    pub fn clear(&mut self) {
        let chunks = Arc::make_mut(&mut self.chunks);
        chunks.clear();
        let starts = Arc::make_mut(&mut self.chunk_starts);
        starts.clear();
        starts.push(0);
        self.total_len = 0;
    }

    /// 从 `Vec<T>` 构造，将元素按块容量分块。元素 move，不 clone。
    pub fn from_vec(vec: Vec<T>) -> Self {
        Self::from_vec_with_capacity(vec, DEFAULT_CHUNK_CAPACITY)
    }

    /// 从 `Vec<T>` 构造，指定块容量。元素 move，不 clone。
    pub fn from_vec_with_capacity(vec: Vec<T>, chunk_capacity: usize) -> Self {
        let cap = chunk_capacity.max(1);
        let total_len = vec.len();
        if total_len == 0 {
            return Self::with_capacity(cap);
        }
        let num_chunks = (total_len + cap - 1) / cap;
        let mut chunks: Vec<Arc<Vec<T>>> = Vec::with_capacity(num_chunks);
        let mut chunk_starts: Vec<usize> = Vec::with_capacity(num_chunks + 1);
        chunk_starts.push(0);
        // 用 into_iter 线性消费，避免 drain(..take) 从前部移除导致的 O(n²/B) 搬移。
        let mut iter = vec.into_iter();
        loop {
            let chunk: Vec<T> = iter.by_ref().take(cap).collect();
            if chunk.is_empty() {
                break;
            }
            chunk_starts.push(chunk_starts.last().unwrap() + chunk.len());
            chunks.push(Arc::new(chunk));
        }
        Self {
            chunks: Arc::new(chunks),
            chunk_starts: Arc::new(chunk_starts),
            chunk_capacity: cap,
            total_len,
        }
    }

    /// 消费 self，将所有元素收集到 `Vec<T>`。元素 move，不 clone。
    pub fn into_vec(self) -> Vec<T> {
        let total_len = self.total_len;
        let mut result: Vec<T> = Vec::with_capacity(total_len);
        // Arc::try_unwrap 优先 move，若共享则 clone。
        let chunks = match Arc::try_unwrap(self.chunks) {
            Ok(v) => v,
            Err(arc) => (*arc).clone(),
        };
        for chunk in chunks {
            match Arc::try_unwrap(chunk) {
                Ok(mut owned) => result.append(&mut owned),
                Err(arc) => {
                    for item in arc.iter().cloned() {
                        result.push(item);
                    }
                }
            }
        }
        result
    }

    /// 克隆所有元素到 `Vec<T>`。需要 T: Clone。
    pub fn to_vec(&self) -> Vec<T> {
        let mut result: Vec<T> = Vec::with_capacity(self.total_len);
        for chunk in self.chunks.iter() {
            for item in chunk.iter() {
                result.push(item.clone());
            }
        }
        result
    }

    /// 二分查找块索引：返回 `chunk_idx` 使得 `chunk_starts[chunk_idx] <= index < chunk_starts[chunk_idx+1]`。
    /// 若 `index >= total_len`，返回最后一个块索引。
    #[inline]
    fn find_chunk(&self, index: usize) -> usize {
        // chunk_starts 是单调递增的，用 partition_point 找第一个 > index 的位置。
        let starts = &*self.chunk_starts;
        if index >= self.total_len {
            return starts.len().saturating_sub(2); // 最后一个块
        }
        // partition_point 返回第一个 > index 的位置，减 1 得到块索引。
        starts.partition_point(|&s| s <= index).saturating_sub(1)
    }

    /// 按索引获取只读引用。
    pub fn get(&self, index: usize) -> Option<&T> {
        if index >= self.total_len {
            return None;
        }
        let chunk_idx = self.find_chunk(index);
        let local = index - self.chunk_starts[chunk_idx];
        self.chunks[chunk_idx].get(local)
    }

    /// 按索引获取可变引用。若块被共享（Arc refcount > 1），COW clone 该块。
    pub fn get_mut(&mut self, index: usize) -> Option<&mut T> {
        if index >= self.total_len {
            return None;
        }
        let chunk_idx = self.find_chunk(index);
        let local = index - self.chunk_starts[chunk_idx];
        let chunks = Arc::make_mut(&mut self.chunks);
        let chunk = Arc::make_mut(&mut chunks[chunk_idx]);
        chunk.get_mut(local)
    }

    /// 末尾追加元素。
    pub fn push(&mut self, value: T) {
        let chunks = Arc::make_mut(&mut self.chunks);
        let starts = Arc::make_mut(&mut self.chunk_starts);
        // 若最后一块未满，追加到最后一块；否则新建一块。
        let need_new_chunk = chunks
            .last()
            .map_or(true, |c| c.len() >= self.chunk_capacity);
        self.total_len += 1;
        if need_new_chunk {
            chunks.push(Arc::new(vec![value]));
            // 新建块：push 新的末端，保持 starts.len() == chunks.len() + 1
            // 且 starts[0] == 0 不变。
            starts.push(self.total_len);
        } else {
            let last_chunk = chunks.last_mut().unwrap();
            Arc::make_mut(last_chunk).push(value);
            // 追加到已有块：仅更新最后一位前缀和。
            *starts.last_mut().unwrap() = self.total_len;
        }
    }

    /// 迭代所有元素的只读引用。
    pub fn iter(&self) -> Iter<'_, T> {
        Iter {
            chunks: self.chunks.iter(),
            current: [].iter(),
        }
    }

    /// 迭代所有元素的可变引用。被共享的块会被 COW clone。
    pub fn iter_mut(&mut self) -> IterMut<'_, T> {
        let chunks = Arc::make_mut(&mut self.chunks);
        IterMut {
            chunks: chunks.iter_mut(),
            current: [].iter_mut(),
        }
    }

    /// 最后一个元素的只读引用。
    pub fn last(&self) -> Option<&T> {
        if self.total_len == 0 {
            return None;
        }
        let last_chunk = self.chunks.last()?;
        last_chunk.last()
    }

    /// 截断到指定长度。多余元素被丢弃。
    pub fn truncate(&mut self, len: usize) {
        if len >= self.total_len {
            return;
        }
        if len == 0 {
            self.clear();
            return;
        }
        // 先计算截断点所在块（不可变借用），再取可变借用。
        let keep_chunk_idx = self.find_chunk(len);
        let local = len - self.chunk_starts[keep_chunk_idx];
        let chunks = Arc::make_mut(&mut self.chunks);
        let starts = Arc::make_mut(&mut self.chunk_starts);
        if local == 0 {
            // 块边界截断：len 恰好是 keep_chunk_idx 块的起点，
            // 该块及其后块全部丢弃，只保留前 keep_chunk_idx 个块。
            // starts[keep_chunk_idx] == len，保留 starts[0..=keep_chunk_idx]。
            chunks.truncate(keep_chunk_idx);
            starts.truncate(keep_chunk_idx + 1);
        } else {
            // 块内截断：截短目标块到 local 个元素，保留 keep_chunk_idx+1 个块。
            let chunk = Arc::make_mut(&mut chunks[keep_chunk_idx]);
            chunk.truncate(local);
            chunks.truncate(keep_chunk_idx + 1);
            starts.truncate(keep_chunk_idx + 1);
            starts.push(len);
        }
        self.total_len = len;
    }

    /// 局部 splice — 删除 `[start, end)` 范围的元素，插入 `replacement`。
    ///
    /// Issue #901 第三十七轮问题2: 邻接块合并/重平衡容量不变量。
    ///
    /// 收集受影响区域元素（部分前缀 + replacement + 部分后缀）重新分块后，对边界执行
    /// 合并/重平衡：若新分块末块 < B/2 且有完整后缀块，纳入重新分块（循环直到末块 ≥ B/2
    /// 或无后缀块）；首块同理。确保除首尾外叶块保持 B/2..B 填充率，连续编辑不退化为
    /// 大量单元素块。完整前缀/后缀块通过 Arc::clone 共享，不 clone 元素。
    pub fn splice<R>(&mut self, range: R, replacement: Vec<T>)
    where
        R: std::ops::RangeBounds<usize>,
    {
        let start = match range.start_bound() {
            std::ops::Bound::Included(&s) => s,
            std::ops::Bound::Excluded(&s) => s + 1,
            std::ops::Bound::Unbounded => 0,
        };
        let end = match range.end_bound() {
            std::ops::Bound::Included(&e) => e + 1,
            std::ops::Bound::Excluded(&e) => e,
            std::ops::Bound::Unbounded => self.total_len,
        };
        let start = start.min(self.total_len);
        let end = end.min(self.total_len);
        if start > end {
            return;
        }
        if start == 0 && end == self.total_len && replacement.is_empty() {
            self.clear();
            return;
        }

        let old_chunks = &*self.chunks;
        let old_starts = &*self.chunk_starts;
        let cap = self.chunk_capacity;

        // 空根插入：old_chunks 为空时直接从 replacement 创建。
        if old_chunks.is_empty() {
            if replacement.is_empty() {
                return;
            }
            let new_chunks = Self::split_vec_into_arcs(replacement, cap);
            let new_len: usize = new_chunks.iter().map(|c| c.len()).sum();
            let new_starts = Self::compute_starts(&new_chunks);
            self.chunks = Arc::new(new_chunks);
            self.chunk_starts = Arc::new(new_starts);
            self.total_len = new_len;
            return;
        }

        // 受影响块范围：first_affected..=last_affected。
        // find_chunk(start) 当 start==0 返回 0；find_chunk(end) 当 end==total_len 返回最后一块。
        let first_affected = self.find_chunk(start);
        let last_affected = self.find_chunk(end);
        let local_start = start - old_starts[first_affected];
        let local_end = end - old_starts[last_affected];

        // 收集受影响元素：部分前缀 + replacement + 部分后缀。
        let mut affected: Vec<T> = Vec::new();
        affected.extend(old_chunks[first_affected][..local_start].iter().cloned());
        affected.extend(replacement);
        affected.extend(old_chunks[last_affected][local_end..].iter().cloned());

        // 重新分块受影响元素。
        let mut affected_chunks = Self::split_vec_into_arcs(affected, cap);

        // 完整前缀块范围 [0, prefix_end)，完整后缀块范围 [suffix_start, len)。
        let mut prefix_end = first_affected;
        let mut suffix_start = last_affected + 1;

        // 边界合并：受影响块末尾与完整后缀块合并。
        // 循环直到末块 ≥ B/2 或无更多完整后缀块。
        Self::merge_suffix_boundaries(&mut affected_chunks, old_chunks, &mut suffix_start, cap);

        // 边界合并：受影响块首部与完整前缀块合并。
        // 循环直到首块 ≥ B/2 或无更多完整前缀块。
        Self::merge_prefix_boundaries(&mut affected_chunks, old_chunks, &mut prefix_end, cap);

        // 拼接：完整前缀块 + 受影响块 + 完整后缀块。
        let mut new_chunks: Vec<Arc<Vec<T>>> = Vec::with_capacity(
            prefix_end + affected_chunks.len() + (old_chunks.len() - suffix_start),
        );
        for i in 0..prefix_end {
            new_chunks.push(Arc::clone(&old_chunks[i]));
        }
        new_chunks.extend(affected_chunks);
        for i in suffix_start..old_chunks.len() {
            new_chunks.push(Arc::clone(&old_chunks[i]));
        }

        let new_len: usize = new_chunks.iter().map(|c| c.len()).sum();
        let new_starts = Self::compute_starts(&new_chunks);

        self.chunks = Arc::new(new_chunks);
        self.chunk_starts = Arc::new(new_starts);
        self.total_len = new_len;
    }

    /// 扩展向量。
    pub fn extend<I: IntoIterator<Item = T>>(&mut self, iter: I) {
        for item in iter {
            self.push(item);
        }
    }

    /// 在 `index` 处插入一个元素。后续元素右移。
    /// 用 splice 实现，O(B + n/B)。
    pub fn insert(&mut self, index: usize, value: T) {
        let idx = index.min(self.total_len);
        self.splice(idx..idx, vec![value]);
    }

    /// 移除并返回 `index` 处的元素。后续元素左移。
    /// 用 splice 实现，O(B + n/B)。需要 clone 取出元素。
    pub fn remove(&mut self, index: usize) -> T {
        let value = self[index].clone();
        self.splice(index..index + 1, Vec::new());
        value
    }

    /// 二分分区点 — 返回第一个使 `pred` 返回 false 的位置。
    /// 等价于 `[T]::partition_point`，逐块查找，O(n/B + B)。
    pub fn partition_point<P: Fn(&T) -> bool>(&self, pred: P) -> usize {
        let mut count = 0usize;
        for chunk in self.chunks.iter() {
            let p = chunk.partition_point(&pred);
            count += p;
            if p < chunk.len() {
                break;
            }
        }
        count
    }

    // ── Issue #901 第三十七轮问题2: 邻接块合并/重平衡辅助方法 ──

    /// 将 `Vec<T>` 按块容量分成多个 `Arc<Vec<T>>`。
    fn split_vec_into_arcs(vec: Vec<T>, capacity: usize) -> Vec<Arc<Vec<T>>> {
        if vec.is_empty() {
            return Vec::new();
        }
        let cap = capacity.max(1);
        let mut chunks = Vec::new();
        let mut iter = vec.into_iter();
        loop {
            let chunk: Vec<T> = iter.by_ref().take(cap).collect();
            if chunk.is_empty() {
                break;
            }
            chunks.push(Arc::new(chunk));
        }
        chunks
    }

    /// 计算块起始索引前缀和。`starts[i]` = 前 i 块元素总数，`starts[0] == 0`。
    fn compute_starts(chunks: &[Arc<Vec<T>>]) -> Vec<usize> {
        let mut starts = Vec::with_capacity(chunks.len() + 1);
        let mut acc = 0usize;
        starts.push(acc);
        for c in chunks {
            acc += c.len();
            starts.push(acc);
        }
        starts
    }

    /// 合并受影响块末尾与完整后缀块。
    ///
    /// 若受影响块末块元素数 < B/2 且有完整后缀块，将末块与第一个完整后缀块合并后
    /// 重新分块。循环直到末块 ≥ B/2 或无更多完整后缀块。每次合并 clone 一个完整
    /// 后缀块的元素 O(B)，但合并后末块 ≥ B/2，循环最多 1-2 次。
    fn merge_suffix_boundaries(
        affected: &mut Vec<Arc<Vec<T>>>,
        old_chunks: &[Arc<Vec<T>>],
        suffix_start: &mut usize,
        capacity: usize,
    ) {
        let half_cap = (capacity / 2).max(1);
        loop {
            let need_merge = affected.last().map_or(false, |c| c.len() < half_cap);
            if !need_merge || *suffix_start >= old_chunks.len() {
                break;
            }
            // 取出受影响块末块（优先 move，共享则 clone）。
            let last_arc = affected.pop().expect("need_merge 为 true 时 affected 非空");
            let last_owned: Vec<T> = match Arc::try_unwrap(last_arc) {
                Ok(v) => v,
                Err(arc) => (*arc).clone(),
            };
            // 合并末块与第一个完整后缀块。
            let suffix_chunk = &old_chunks[*suffix_start];
            let mut merged: Vec<T> = Vec::with_capacity(last_owned.len() + suffix_chunk.len());
            merged.extend(last_owned);
            merged.extend(suffix_chunk.iter().cloned());
            *suffix_start += 1;
            // 重新分块合并后的元素。
            let new_chunks = Self::split_vec_into_arcs(merged, capacity);
            affected.extend(new_chunks);
        }
    }

    /// 合并受影响块首部与完整前缀块。
    ///
    /// 若受影响块首块元素数 < B/2 且有完整前缀块，将首块与最后一个完整前缀块合并后
    /// 重新分块。循环直到首块 ≥ B/2 或无更多完整前缀块。
    fn merge_prefix_boundaries(
        affected: &mut Vec<Arc<Vec<T>>>,
        old_chunks: &[Arc<Vec<T>>],
        prefix_end: &mut usize,
        capacity: usize,
    ) {
        let half_cap = (capacity / 2).max(1);
        loop {
            let need_merge = affected.first().map_or(false, |c| c.len() < half_cap);
            if !need_merge || *prefix_end == 0 {
                break;
            }
            // 取出受影响块首块（优先 move，共享则 clone）。
            let first_arc = affected.remove(0);
            let first_owned: Vec<T> = match Arc::try_unwrap(first_arc) {
                Ok(v) => v,
                Err(arc) => (*arc).clone(),
            };
            // 合并最后一个完整前缀块与首块。
            let prefix_chunk = &old_chunks[*prefix_end - 1];
            let mut merged: Vec<T> = Vec::with_capacity(prefix_chunk.len() + first_owned.len());
            merged.extend(prefix_chunk.iter().cloned());
            merged.extend(first_owned);
            *prefix_end -= 1;
            // 重新分块合并后的元素。
            let new_chunks = Self::split_vec_into_arcs(merged, capacity);
            // 在 affected 前面插入新分块。
            affected.splice(0..0, new_chunks);
        }
    }
}

// ── 具名迭代器类型 ──

/// `PersistentChunkedVec` 的只读迭代器。
pub struct Iter<'a, T: Clone> {
    chunks: std::slice::Iter<'a, Arc<Vec<T>>>,
    current: std::slice::Iter<'a, T>,
}

impl<'a, T: Clone> Iterator for Iter<'a, T> {
    type Item = &'a T;

    fn next(&mut self) -> Option<&'a T> {
        loop {
            if let Some(item) = self.current.next() {
                return Some(item);
            }
            match self.chunks.next() {
                Some(chunk) => self.current = chunk.iter(),
                None => return None,
            }
        }
    }
}

/// `PersistentChunkedVec` 的可变迭代器。共享块会被 COW clone。
pub struct IterMut<'a, T: Clone> {
    chunks: std::slice::IterMut<'a, Arc<Vec<T>>>,
    current: std::slice::IterMut<'a, T>,
}

impl<'a, T: Clone> Iterator for IterMut<'a, T> {
    type Item = &'a mut T;

    fn next(&mut self) -> Option<&'a mut T> {
        loop {
            if let Some(item) = self.current.next() {
                return Some(item);
            }
            match self.chunks.next() {
                Some(chunk) => self.current = Arc::make_mut(chunk).iter_mut(),
                None => return None,
            }
        }
    }
}

// ── trait 实现 ──

impl<T: Clone> Default for PersistentChunkedVec<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Clone> Clone for PersistentChunkedVec<T> {
    fn clone(&self) -> Self {
        Self {
            chunks: Arc::clone(&self.chunks),
            chunk_starts: Arc::clone(&self.chunk_starts),
            chunk_capacity: self.chunk_capacity,
            total_len: self.total_len,
        }
    }
}

impl<T: Clone + Debug> Debug for PersistentChunkedVec<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}

impl<T: Clone> std::ops::Index<usize> for PersistentChunkedVec<T> {
    type Output = T;
    #[inline]
    fn index(&self, index: usize) -> &T {
        self.get(index)
            .expect("PersistentChunkedVec index out of bounds")
    }
}

impl<T: Clone> std::ops::IndexMut<usize> for PersistentChunkedVec<T> {
    #[inline]
    fn index_mut(&mut self, index: usize) -> &mut T {
        self.get_mut(index)
            .expect("PersistentChunkedVec index out of bounds")
    }
}

impl<T: Clone> From<Vec<T>> for PersistentChunkedVec<T> {
    fn from(vec: Vec<T>) -> Self {
        Self::from_vec(vec)
    }
}

impl<T: Clone + PartialEq> PartialEq for PersistentChunkedVec<T> {
    fn eq(&self, other: &Self) -> bool {
        if self.total_len != other.total_len {
            return false;
        }
        self.iter().eq(other.iter())
    }
}

impl<T: Clone + Eq> Eq for PersistentChunkedVec<T> {}

impl<'a, T: Clone> IntoIterator for &'a PersistentChunkedVec<T> {
    type Item = &'a T;
    type IntoIter = Iter<'a, T>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl<'a, T: Clone> IntoIterator for &'a mut PersistentChunkedVec<T> {
    type Item = &'a mut T;
    type IntoIter = IterMut<'a, T>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter_mut()
    }
}
