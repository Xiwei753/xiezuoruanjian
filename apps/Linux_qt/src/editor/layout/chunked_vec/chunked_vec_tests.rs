use super::*;
use crate::editor::layout::types::ParagraphId;

// ── ChunkedPrefixSum<f64> 测试 ──

#[test]
fn prefix_sum_f64_empty() {
    let cps = ChunkedPrefixSum::<f64>::new();
    assert_eq!(cps.len(), 0);
    assert!(cps.is_empty());
    assert_eq!(cps.total_sum(), 0.0);
    assert_eq!(cps.prefix_sum(0), 0.0);
    assert_eq!(cps.prefix_sum(10), 0.0);
}

#[test]
fn prefix_sum_f64_from_values() {
    let cps = ChunkedPrefixSum::from_values(vec![10.0, 20.0, 30.0]);
    assert_eq!(cps.len(), 3);
    assert_eq!(cps.total_sum(), 60.0);
    assert_eq!(cps.get(0), Some(10.0));
    assert_eq!(cps.get(1), Some(20.0));
    assert_eq!(cps.get(2), Some(30.0));
    assert_eq!(cps.get(3), None);
}

#[test]
fn prefix_sum_f64_prefix_queries() {
    let cps = ChunkedPrefixSum::from_values(vec![10.0, 20.0, 30.0]);
    assert_eq!(cps.prefix_sum(0), 0.0);
    assert_eq!(cps.prefix_sum(1), 10.0);
    assert_eq!(cps.prefix_sum(2), 30.0);
    assert_eq!(cps.prefix_sum(3), 60.0);
    assert_eq!(cps.prefix_sum(10), 60.0); // 越界返回 total
}

#[test]
fn prefix_sum_f64_update() {
    let mut cps = ChunkedPrefixSum::from_values(vec![10.0, 20.0, 30.0]);
    let old = cps.update(1, 25.0).unwrap();
    assert_eq!(old, 20.0);
    assert_eq!(cps.get(1), Some(25.0));
    assert_eq!(cps.total_sum(), 65.0);
    assert_eq!(cps.prefix_sum(2), 35.0); // 10 + 25
    assert_eq!(cps.prefix_sum(3), 65.0); // 10 + 25 + 30
}

#[test]
fn prefix_sum_f64_update_out_of_bounds() {
    let mut cps = ChunkedPrefixSum::from_values(vec![10.0]);
    assert!(cps.update(5, 20.0).is_none());
}

#[test]
fn prefix_sum_f64_insert() {
    let mut cps = ChunkedPrefixSum::from_values(vec![10.0, 30.0]);
    cps.insert(1, 20.0);
    assert_eq!(cps.len(), 3);
    assert_eq!(cps.get(0), Some(10.0));
    assert_eq!(cps.get(1), Some(20.0));
    assert_eq!(cps.get(2), Some(30.0));
    assert_eq!(cps.total_sum(), 60.0);
    assert_eq!(cps.prefix_sum(2), 30.0); // 10 + 20
}

#[test]
fn prefix_sum_f64_remove() {
    let mut cps = ChunkedPrefixSum::from_values(vec![10.0, 20.0, 30.0]);
    let removed = cps.remove(1).unwrap();
    assert_eq!(removed, 20.0);
    assert_eq!(cps.len(), 2);
    assert_eq!(cps.get(0), Some(10.0));
    assert_eq!(cps.get(1), Some(30.0));
    assert_eq!(cps.total_sum(), 40.0);
}

#[test]
fn prefix_sum_f64_splice_same_count() {
    let mut cps = ChunkedPrefixSum::from_values(vec![10.0, 20.0, 30.0, 40.0]);
    // 替换 [1, 3) 为 [25.0, 35.0]
    cps.splice(1, 3, vec![25.0, 35.0]);
    assert_eq!(cps.len(), 4);
    assert_eq!(cps.get(0), Some(10.0));
    assert_eq!(cps.get(1), Some(25.0));
    assert_eq!(cps.get(2), Some(35.0));
    assert_eq!(cps.get(3), Some(40.0));
    assert_eq!(cps.total_sum(), 110.0);
}

#[test]
fn prefix_sum_f64_splice_grow() {
    let mut cps = ChunkedPrefixSum::from_values(vec![10.0, 40.0]);
    // 替换 [1, 1)（插入）为 [20.0, 30.0]
    cps.splice(1, 1, vec![20.0, 30.0]);
    assert_eq!(cps.len(), 4);
    assert_eq!(cps.get(0), Some(10.0));
    assert_eq!(cps.get(1), Some(20.0));
    assert_eq!(cps.get(2), Some(30.0));
    assert_eq!(cps.get(3), Some(40.0));
    assert_eq!(cps.total_sum(), 100.0);
}

#[test]
fn prefix_sum_f64_splice_shrink() {
    let mut cps = ChunkedPrefixSum::from_values(vec![10.0, 20.0, 30.0, 40.0]);
    // 删除 [1, 3)
    cps.splice(1, 3, vec![]);
    assert_eq!(cps.len(), 2);
    assert_eq!(cps.get(0), Some(10.0));
    assert_eq!(cps.get(1), Some(40.0));
    assert_eq!(cps.total_sum(), 50.0);
}

#[test]
fn prefix_sum_f64_find_by_accumulated() {
    let cps = ChunkedPrefixSum::from_values(vec![10.0, 20.0, 30.0]);
    // prefix_sum: [0, 10, 30, 60]
    assert_eq!(cps.find_by_accumulated(0.0), 0);
    assert_eq!(cps.find_by_accumulated(5.0), 0);
    assert_eq!(cps.find_by_accumulated(10.0), 1);
    assert_eq!(cps.find_by_accumulated(25.0), 1);
    assert_eq!(cps.find_by_accumulated(30.0), 2);
    assert_eq!(cps.find_by_accumulated(55.0), 2);
    assert_eq!(cps.find_by_accumulated(60.0), 3);
    assert_eq!(cps.find_by_accumulated(100.0), 3);
}

#[test]
fn prefix_sum_f64_ensure_len_grow() {
    let mut cps = ChunkedPrefixSum::from_values(vec![10.0, 20.0]);
    assert!(cps.ensure_len(4, 15.0));
    assert_eq!(cps.len(), 4);
    assert_eq!(cps.get(2), Some(15.0));
    assert_eq!(cps.get(3), Some(15.0));
    assert_eq!(cps.total_sum(), 60.0);
}

#[test]
fn prefix_sum_f64_ensure_len_shrink() {
    let mut cps = ChunkedPrefixSum::from_values(vec![10.0, 20.0, 30.0]);
    assert!(cps.ensure_len(1, 0.0));
    assert_eq!(cps.len(), 1);
    assert_eq!(cps.get(0), Some(10.0));
}

#[test]
fn prefix_sum_f64_ensure_len_no_change() {
    let mut cps = ChunkedPrefixSum::from_values(vec![10.0, 20.0]);
    assert!(!cps.ensure_len(2, 0.0));
}

#[test]
fn prefix_sum_f64_rebuild() {
    let mut cps = ChunkedPrefixSum::from_values(vec![10.0, 20.0]);
    cps.rebuild(vec![5.0, 15.0, 25.0]);
    assert_eq!(cps.len(), 3);
    assert_eq!(cps.total_sum(), 45.0);
    assert_eq!(cps.prefix_sum(2), 20.0);
}

#[test]
fn prefix_sum_f64_many_values() {
    // 测试跨多块的正确性（B=256，300 个值跨 2 块）。
    let values: Vec<f64> = (0..300).map(|i| (i + 1) as f64).collect();
    let cps = ChunkedPrefixSum::from_values(values);
    assert_eq!(cps.len(), 300);
    // 总和 = 1+2+...+300 = 45150
    assert_eq!(cps.total_sum(), 45150.0);
    // prefix_sum(100) = 1+2+...+100 = 5050
    assert_eq!(cps.prefix_sum(100), 5050.0);
    // prefix_sum(200) = 1+2+...+200 = 20100
    assert_eq!(cps.prefix_sum(200), 20100.0);
    // find_by_accumulated(5050.0) = 100
    assert_eq!(cps.find_by_accumulated(5050.0), 100);
}

#[test]
fn prefix_sum_f64_splice_cross_chunk() {
    // 跨块 splice：B=4，8 个值跨 2 块，splice [2, 6) 替换为 3 个值。
    let values: Vec<f64> = (1..=8).map(|i| i as f64).collect();
    let mut cps = ChunkedPrefixSum::from_values_with_capacity(values, 4);
    assert_eq!(cps.len(), 8);
    // splice [2, 6) 删除 4 个（值 3,4,5,6），插入 3 个。
    // 结果：[1, 2, 100, 200, 300, 7, 8]，len=7。
    cps.splice(2, 6, vec![100.0, 200.0, 300.0]);
    assert_eq!(cps.len(), 7);
    assert_eq!(cps.get(0), Some(1.0));
    assert_eq!(cps.get(1), Some(2.0));
    assert_eq!(cps.get(2), Some(100.0));
    assert_eq!(cps.get(3), Some(200.0));
    assert_eq!(cps.get(4), Some(300.0));
    assert_eq!(cps.get(5), Some(7.0));
    assert_eq!(cps.get(6), Some(8.0));
    // 前缀和验证
    assert_eq!(cps.prefix_sum(2), 3.0); // 1 + 2
    assert_eq!(
        cps.prefix_sum(7),
        1.0 + 2.0 + 100.0 + 200.0 + 300.0 + 7.0 + 8.0
    );
}

// ── ChunkedPrefixSum<usize> 测试 ──

#[test]
fn prefix_sum_usize_basic() {
    let cps = ChunkedPrefixSum::from_values(vec![1usize, 2, 3]);
    assert_eq!(cps.len(), 3);
    assert_eq!(cps.total_sum(), 6);
    assert_eq!(cps.prefix_sum(0), 0);
    assert_eq!(cps.prefix_sum(1), 1);
    assert_eq!(cps.prefix_sum(2), 3);
    assert_eq!(cps.prefix_sum(3), 6);
}

#[test]
fn prefix_sum_usize_splice() {
    let mut cps = ChunkedPrefixSum::from_values(vec![1usize, 2, 3, 4, 5]);
    // splice [1, 3) 删除 2 个（值 2,3），插入 2 个（10,20）。
    // 结果：[1, 10, 20, 4, 5]，len=5。
    cps.splice(1, 3, vec![10, 20]);
    assert_eq!(cps.len(), 5);
    assert_eq!(cps.get(0), Some(1));
    assert_eq!(cps.get(1), Some(10));
    assert_eq!(cps.get(2), Some(20));
    assert_eq!(cps.get(3), Some(4));
    assert_eq!(cps.get(4), Some(5));
    assert_eq!(cps.total_sum(), 40);
}

#[test]
fn prefix_sum_usize_find_by_accumulated() {
    let cps = ChunkedPrefixSum::from_values(vec![3usize, 5, 7]);
    // prefix_sum: [0, 3, 8, 15]
    assert_eq!(cps.find_by_accumulated(0), 0);
    assert_eq!(cps.find_by_accumulated(2), 0);
    assert_eq!(cps.find_by_accumulated(3), 1);
    assert_eq!(cps.find_by_accumulated(7), 1);
    assert_eq!(cps.find_by_accumulated(8), 2);
    assert_eq!(cps.find_by_accumulated(14), 2);
    assert_eq!(cps.find_by_accumulated(15), 3);
}

#[test]
fn prefix_sum_usize_update_shrink() {
    let mut cps = ChunkedPrefixSum::from_values(vec![10usize, 20, 30]);
    let old = cps.update(1, 5).unwrap();
    assert_eq!(old, 20);
    assert_eq!(cps.get(1), Some(5));
    assert_eq!(cps.total_sum(), 45);
    assert_eq!(cps.prefix_sum(2), 15); // 10 + 5
}

// ── ChunkedSlotMap 测试 ──

#[test]
fn slot_map_empty() {
    let sm = ChunkedSlotMap::new();
    assert_eq!(sm.len(), 0);
    assert!(sm.is_empty());
    let id = ParagraphId::from_u64(1);
    assert_eq!(sm.slot(id), None);
}

#[test]
fn slot_map_from_ids() {
    let id0 = ParagraphId::from_u64(1);
    let id1 = ParagraphId::from_u64(2);
    let id2 = ParagraphId::from_u64(3);
    let sm = ChunkedSlotMap::from_ids(vec![id0, id1, id2]);
    assert_eq!(sm.len(), 3);
    assert_eq!(sm.slot(id0), Some(0));
    assert_eq!(sm.slot(id1), Some(1));
    assert_eq!(sm.slot(id2), Some(2));
}

#[test]
fn slot_map_insert() {
    let id0 = ParagraphId::from_u64(1);
    let id1 = ParagraphId::from_u64(2);
    let id2 = ParagraphId::from_u64(3);
    let mut sm = ChunkedSlotMap::from_ids(vec![id0, id2]);
    // 在 index 1 插入 id1
    sm.insert(1, id1);
    assert_eq!(sm.len(), 3);
    assert_eq!(sm.slot(id0), Some(0));
    assert_eq!(sm.slot(id1), Some(1));
    assert_eq!(sm.slot(id2), Some(2));
}

#[test]
fn slot_map_remove() {
    let id0 = ParagraphId::from_u64(1);
    let id1 = ParagraphId::from_u64(2);
    let id2 = ParagraphId::from_u64(3);
    let mut sm = ChunkedSlotMap::from_ids(vec![id0, id1, id2]);
    let removed = sm.remove(1).unwrap();
    assert_eq!(removed, id1);
    assert_eq!(sm.len(), 2);
    assert_eq!(sm.slot(id0), Some(0));
    assert_eq!(sm.slot(id1), None);
    assert_eq!(sm.slot(id2), Some(1)); // 后缀 slot 自动平移
}

#[test]
fn slot_map_splice() {
    let id0 = ParagraphId::from_u64(1);
    let id1 = ParagraphId::from_u64(2);
    let id2 = ParagraphId::from_u64(3);
    let id3 = ParagraphId::from_u64(4);
    let id4 = ParagraphId::from_u64(5);
    let mut sm = ChunkedSlotMap::from_ids(vec![id0, id1, id2, id3, id4]);
    // 删除 [1, 3)（id1, id2），插入 [id_new]。
    // 结果：[id0, id_new, id3, id4]，len=4。
    let id_new = ParagraphId::from_u64(99);
    sm.splice(1, 3, vec![id_new]);
    assert_eq!(sm.len(), 4);
    assert_eq!(sm.slot(id0), Some(0));
    assert_eq!(sm.slot(id_new), Some(1));
    assert_eq!(sm.slot(id3), Some(2)); // 后缀 slot 自动平移
    assert_eq!(sm.slot(id4), Some(3));
    assert_eq!(sm.slot(id1), None); // 已删除
    assert_eq!(sm.slot(id2), None); // 已删除
}

#[test]
fn slot_map_to_hash_map() {
    let id0 = ParagraphId::from_u64(1);
    let id1 = ParagraphId::from_u64(2);
    let id2 = ParagraphId::from_u64(3);
    let sm = ChunkedSlotMap::from_ids(vec![id0, id1, id2]);
    let map = sm.to_hash_map();
    assert_eq!(map.len(), 3);
    assert_eq!(map.get(&id0), Some(&0));
    assert_eq!(map.get(&id1), Some(&1));
    assert_eq!(map.get(&id2), Some(&2));
}

#[test]
fn slot_map_splice_cross_chunk_correct() {
    // 跨块 splice：B=4，8 个 ID 跨 2 块。
    let ids: Vec<ParagraphId> = (1..=8).map(ParagraphId::from_u64).collect();
    let mut sm = ChunkedSlotMap::from_ids_with_capacity(ids, 4);
    // splice [2, 6) 删除 ids[2..6] = [3,4,5,6]，插入 [id_new]。
    // 保留 ids[0,1]（前缀）+ ids[6,7]（后缀）= [1,2,7,8]。
    // 重组后：[1, 2, 99, 7, 8]，len=5。
    let id_new = ParagraphId::from_u64(99);
    sm.splice(2, 6, vec![id_new]);
    assert_eq!(sm.len(), 5);
    assert_eq!(sm.slot(ParagraphId::from_u64(1)), Some(0));
    assert_eq!(sm.slot(ParagraphId::from_u64(2)), Some(1));
    assert_eq!(sm.slot(id_new), Some(2));
    assert_eq!(sm.slot(ParagraphId::from_u64(7)), Some(3));
    assert_eq!(sm.slot(ParagraphId::from_u64(8)), Some(4));
    // 已删除
    assert_eq!(sm.slot(ParagraphId::from_u64(3)), None);
    assert_eq!(sm.slot(ParagraphId::from_u64(6)), None);
}

#[test]
fn slot_map_rebuild_from() {
    let id0 = ParagraphId::from_u64(10);
    let id1 = ParagraphId::from_u64(20);
    let mut sm = ChunkedSlotMap::new();
    sm.rebuild_from(2, |i| if i == 0 { id0 } else { id1 });
    assert_eq!(sm.len(), 2);
    assert_eq!(sm.slot(id0), Some(0));
    assert_eq!(sm.slot(id1), Some(1));
}

#[test]
fn slot_map_many_ids_splice() {
    // 大量 ID 测试跨块 splice 正确性。
    let ids: Vec<ParagraphId> = (1..=600).map(ParagraphId::from_u64).collect();
    let mut sm = ChunkedSlotMap::from_ids(ids);
    assert_eq!(sm.len(), 600);
    // splice [100, 500) 删除 400 个，插入 1 个。
    // 结果 len = 600 - 400 + 1 = 201。
    let id_new = ParagraphId::from_u64(999);
    sm.splice(100, 500, vec![id_new]);
    assert_eq!(sm.len(), 201); // 600 - 400 + 1
    assert_eq!(sm.slot(ParagraphId::from_u64(1)), Some(0));
    assert_eq!(sm.slot(ParagraphId::from_u64(100)), Some(99));
    assert_eq!(sm.slot(id_new), Some(100));
    assert_eq!(sm.slot(ParagraphId::from_u64(500)), None); // 500 在删除范围 [100,500) 内
    assert_eq!(sm.slot(ParagraphId::from_u64(501)), Some(101)); // 后缀从 501 开始
    assert_eq!(sm.slot(ParagraphId::from_u64(600)), Some(200)); // 600 在 slot 200
                                                                // 验证 to_hash_map
    let map = sm.to_hash_map();
    assert_eq!(map.len(), 201);
    assert_eq!(map.get(&id_new), Some(&100));
}

// ── 空集合 splice/insert 回归测试（Issue #901 缺口4）──
//
// 空根 splice 时 find_chunk 返回 (0,0)，旧实现直接索引 self.chunks[0]/self.blocks[0]
// 越界 panic。修复后空根插入作为合法基础操作，直接从 new_values/new_ids 创建首块。

#[test]
fn prefix_sum_f64_splice_empty_insert() {
    // 空集合 splice(0, 0, vec![10.0]) 不 panic，结果 len=1, get(0)=Some(10.0)。
    let mut cps = ChunkedPrefixSum::<f64>::new();
    cps.splice(0, 0, vec![10.0]);
    assert_eq!(cps.len(), 1);
    assert_eq!(cps.get(0), Some(10.0));
    assert_eq!(cps.total_sum(), 10.0);
    assert_eq!(cps.prefix_sum(1), 10.0);
}

#[test]
fn prefix_sum_f64_insert_into_empty() {
    // 空集合 insert(0, 10.0) 不 panic。
    let mut cps = ChunkedPrefixSum::<f64>::new();
    cps.insert(0, 10.0);
    assert_eq!(cps.len(), 1);
    assert_eq!(cps.get(0), Some(10.0));
    assert_eq!(cps.total_sum(), 10.0);
}

#[test]
fn prefix_sum_f64_splice_empty_noop() {
    // 空集合 splice(0, 0, vec![]) 不 panic，仍为空。
    let mut cps = ChunkedPrefixSum::<f64>::new();
    cps.splice(0, 0, vec![]);
    assert_eq!(cps.len(), 0);
    assert!(cps.is_empty());
    assert_eq!(cps.total_sum(), 0.0);
}

#[test]
fn slot_map_splice_empty_insert() {
    // 空集合 splice(0, 0, vec![some_id]) 不 panic。
    let id = ParagraphId::from_u64(1);
    let mut sm = ChunkedSlotMap::new();
    sm.splice(0, 0, vec![id]);
    assert_eq!(sm.len(), 1);
    assert_eq!(sm.slot(id), Some(0));
}

#[test]
fn slot_map_insert_into_empty() {
    // 空集合 insert(0, some_id) 不 panic。
    let id = ParagraphId::from_u64(1);
    let mut sm = ChunkedSlotMap::new();
    sm.insert(0, id);
    assert_eq!(sm.len(), 1);
    assert_eq!(sm.slot(id), Some(0));
}

#[test]
fn slot_map_splice_empty_noop() {
    // 空集合 splice(0, 0, vec![]) 不 panic。
    let mut sm = ChunkedSlotMap::new();
    sm.splice(0, 0, vec![]);
    assert_eq!(sm.len(), 0);
    assert!(sm.is_empty());
}

// ── PersistentChunkedVec 测试 ──

#[test]
fn pcv_empty() {
    let v: PersistentChunkedVec<i32> = PersistentChunkedVec::new();
    assert!(v.is_empty());
    assert_eq!(v.len(), 0);
}

#[test]
fn pcv_from_vec_and_access() {
    let v = PersistentChunkedVec::from_vec_with_capacity(vec![10, 20, 30, 40, 50], 2);
    assert_eq!(v.len(), 5);
    assert!(!v.is_empty());
    assert_eq!(v[0], 10);
    assert_eq!(v[4], 50);
    assert_eq!(v.get(5), None);
    assert_eq!(v.get(2), Some(&30));
}

#[test]
fn pcv_clone_is_o1() {
    let v = PersistentChunkedVec::from_vec_with_capacity((0..1000).collect(), 10);
    let c = v.clone();
    assert_eq!(v.len(), c.len());
    assert_eq!(v[500], c[500]);
}

#[test]
fn pcv_splice_replace_middle() {
    let mut v = PersistentChunkedVec::from_vec_with_capacity(vec![1, 2, 3, 4, 5, 6, 7, 8], 3);
    v.splice(2..5, vec![100, 200]);
    assert_eq!(v.to_vec(), vec![1, 2, 100, 200, 6, 7, 8]);
}

#[test]
fn pcv_splice_insert_at_start() {
    let mut v = PersistentChunkedVec::from_vec_with_capacity(vec![1, 2, 3], 2);
    v.splice(0..0, vec![10, 20]);
    assert_eq!(v.to_vec(), vec![10, 20, 1, 2, 3]);
}

#[test]
fn pcv_splice_insert_at_end() {
    let mut v = PersistentChunkedVec::from_vec_with_capacity(vec![1, 2, 3], 2);
    v.splice(3..3, vec![10, 20]);
    assert_eq!(v.to_vec(), vec![1, 2, 3, 10, 20]);
}

#[test]
fn pcv_splice_delete_all() {
    let mut v = PersistentChunkedVec::from_vec_with_capacity(vec![1, 2, 3, 4, 5], 2);
    v.splice(0..5, vec![]);
    assert!(v.is_empty());
}

#[test]
fn pcv_splice_cross_chunk() {
    // 块容量 3，8 个元素分成 [0,1,2],[3,4,5],[6,7]
    // splice 1..7 替换为 [100,200]
    let mut v = PersistentChunkedVec::from_vec_with_capacity(vec![0, 1, 2, 3, 4, 5, 6, 7], 3);
    v.splice(1..7, vec![100, 200]);
    assert_eq!(v.to_vec(), vec![0, 100, 200, 7]);
}

#[test]
fn pcv_get_mut() {
    let mut v = PersistentChunkedVec::from_vec_with_capacity(vec![1, 2, 3, 4, 5], 2);
    *v.get_mut(2).unwrap() = 30;
    assert_eq!(v[2], 30);
}

#[test]
fn pcv_iter() {
    let v = PersistentChunkedVec::from_vec_with_capacity(vec![1, 2, 3, 4, 5], 2);
    let collected: Vec<i32> = v.iter().copied().collect();
    assert_eq!(collected, vec![1, 2, 3, 4, 5]);
}

#[test]
fn pcv_iter_mut() {
    let mut v = PersistentChunkedVec::from_vec_with_capacity(vec![1, 2, 3, 4], 2);
    for x in v.iter_mut() {
        *x *= 10;
    }
    assert_eq!(v.to_vec(), vec![10, 20, 30, 40]);
}

#[test]
fn pcv_push() {
    let mut v = PersistentChunkedVec::with_capacity(3);
    for i in 0..10 {
        v.push(i);
    }
    assert_eq!(v.len(), 10);
    assert_eq!(v.to_vec(), (0..10).collect::<Vec<_>>());
}

#[test]
fn pcv_truncate() {
    let mut v = PersistentChunkedVec::from_vec_with_capacity(vec![1, 2, 3, 4, 5, 6, 7], 3);
    v.truncate(4);
    assert_eq!(v.to_vec(), vec![1, 2, 3, 4]);
}

#[test]
fn pcv_into_vec() {
    let v = PersistentChunkedVec::from_vec_with_capacity(vec![1, 2, 3, 4, 5], 2);
    assert_eq!(v.into_vec(), vec![1, 2, 3, 4, 5]);
}

#[test]
fn pcv_partition_point() {
    let v = PersistentChunkedVec::from_vec_with_capacity(vec![1, 3, 5, 7, 9, 11], 2);
    // 找第一个 >= 6 的位置
    let pp = v.partition_point(|x| *x < 6);
    assert_eq!(pp, 3); // [1,3,5] < 6, [7,...] >= 6
    assert_eq!(v[pp], 7);
}

#[test]
fn pcv_last() {
    let v = PersistentChunkedVec::from_vec_with_capacity(vec![1, 2, 3], 2);
    assert_eq!(v.last(), Some(&3));
}

#[test]
fn pcv_clear() {
    let mut v = PersistentChunkedVec::from_vec(vec![1, 2, 3]);
    v.clear();
    assert!(v.is_empty());
    assert_eq!(v.len(), 0);
}

#[test]
fn pcv_splice_preserves_suffix_sharing() {
    // splice 后前缀/后缀块应通过 Arc 共享，不深拷。
    let v = PersistentChunkedVec::from_vec_with_capacity((0..100).collect::<Vec<_>>(), 10);
    let mut v2 = v.clone();
    // splice 中间一小段：删除 [40,42)（2 个元素），插入 1 个。
    // 净变化 -1，后缀左移 1。
    v2.splice(40..42, vec![999]);
    // 前缀不变
    assert_eq!(v[0], v2[0]);
    assert_eq!(v[39], v2[39]);
    // splice 点
    assert_eq!(v2[40], 999);
    // 后缀值保留（原 index 42 现在在 index 41）
    assert_eq!(v[42], v2[41]);
    assert_eq!(v[50], v2[49]);
    assert_eq!(v2.len(), 99);
}

// ── Issue #901 push/truncate 跨块不变量测试 ──

#[test]
fn pcv_push_cross_chunk() {
    // 块容量 2：push 3 个元素应跨 2 块，验证 chunk_starts 不变量。
    let mut v = PersistentChunkedVec::with_capacity(2);
    v.push(10);
    assert_eq!(v.get(0), Some(&10));
    assert_eq!(v.to_vec(), vec![10]);
    v.push(20);
    v.push(30); // 跨块：第 2 块
    assert_eq!(v[0], 10);
    assert_eq!(v[1], 20);
    assert_eq!(v[2], 30);
    assert_eq!(v.to_vec(), vec![10, 20, 30]);
    assert_eq!(v.last(), Some(&30));
    // 继续跨块
    v.push(40);
    v.push(50); // 第 3 块
    assert_eq!(v.to_vec(), vec![10, 20, 30, 40, 50]);
    assert_eq!(v.len(), 5);
}

#[test]
fn pcv_push_preserves_starts_invariant() {
    // 大量 push 验证 chunk_starts[0]==0 且 len==chunks+1。
    let mut v = PersistentChunkedVec::with_capacity(3);
    for i in 0..20 {
        v.push(i);
    }
    assert_eq!(v.len(), 20);
    assert_eq!(v.to_vec(), (0..20).collect::<Vec<_>>());
    // 随机访问跨块
    assert_eq!(v[0], 0);
    assert_eq!(v[3], 3);
    assert_eq!(v[6], 6);
    assert_eq!(v[19], 19);
}

#[test]
fn pcv_truncate_block_boundary() {
    // 容量 3：[1,2,3],[4,5,6],[7] → truncate(3) 应只保留 [1,2,3]。
    let mut v = PersistentChunkedVec::from_vec_with_capacity(vec![1, 2, 3, 4, 5, 6, 7], 3);
    v.truncate(3);
    assert_eq!(v.len(), 3);
    assert_eq!(v.to_vec(), vec![1, 2, 3]);
    assert_eq!(v.last(), Some(&3));
    // get 越界返回 None
    assert_eq!(v.get(3), None);
}

#[test]
fn pcv_truncate_within_block() {
    // 容量 3：[1,2,3],[4,5,6],[7] → truncate(4) 应保留 [1,2,3,4]。
    let mut v = PersistentChunkedVec::from_vec_with_capacity(vec![1, 2, 3, 4, 5, 6, 7], 3);
    v.truncate(4);
    assert_eq!(v.len(), 4);
    assert_eq!(v.to_vec(), vec![1, 2, 3, 4]);
    assert_eq!(v.last(), Some(&4));
}

#[test]
fn pcv_truncate_then_access() {
    // truncate 后继续 get/get_mut/index 应正确。
    let mut v = PersistentChunkedVec::from_vec_with_capacity(vec![1, 2, 3, 4, 5, 6, 7, 8, 9], 3);
    v.truncate(6); // 块边界：保留 [1,2,3],[4,5,6]
    assert_eq!(v.to_vec(), vec![1, 2, 3, 4, 5, 6]);
    assert_eq!(v[5], 6);
    *v.get_mut(5).unwrap() = 60;
    assert_eq!(v[5], 60);
    // 再 truncate 到块内
    v.truncate(4);
    assert_eq!(v.to_vec(), vec![1, 2, 3, 4]);
}

#[test]
fn pcv_truncate_block_boundary_multi() {
    // 多块边界截断：容量 2，10 个元素 5 块。
    let mut v = PersistentChunkedVec::from_vec_with_capacity((1..=10).collect::<Vec<_>>(), 2);
    v.truncate(6); // 块边界：保留前 3 块 [1,2],[3,4],[5,6]
    assert_eq!(v.to_vec(), vec![1, 2, 3, 4, 5, 6]);
    assert_eq!(v.len(), 6);
    v.truncate(4); // 块边界：保留前 2 块
    assert_eq!(v.to_vec(), vec![1, 2, 3, 4]);
    v.truncate(2); // 块边界：保留前 1 块
    assert_eq!(v.to_vec(), vec![1, 2]);
}

// ── Issue #901 第三十七轮问题1: BlockId 稳定标识，消除后缀 ID 重新定位 ──

#[test]
fn slot_map_splice_suffix_block_id_stable() {
    // 间接验证：splice 后后缀 ID 的 slot 正确，说明 BlockId 不变、不遍历后缀。
    // B=4，8 个 ID 跨 2 块：[1,2,3,4],[5,6,7,8]。
    let ids: Vec<ParagraphId> = (1..=8).map(ParagraphId::from_u64).collect();
    let mut sm = ChunkedSlotMap::from_ids_with_capacity(ids, 4);
    // splice [0, 0) 插入 1 个新 ID（块数增加，后缀块索引平移）。
    let id_new = ParagraphId::from_u64(99);
    sm.splice(0, 0, vec![id_new]);
    // 后缀 ID 的 slot 应正确平移。
    assert_eq!(sm.slot(id_new), Some(0));
    assert_eq!(sm.slot(ParagraphId::from_u64(1)), Some(1));
    assert_eq!(sm.slot(ParagraphId::from_u64(8)), Some(8));
    assert_eq!(sm.len(), 9);
}

#[test]
fn slot_map_splice_clone_then_splice_suffix_correct() {
    // clone 后 splice，两个副本的 slot 都正确。
    // ids = 1..=100，ParagraphId(k) 在 slot k-1。
    let ids: Vec<ParagraphId> = (1..=100).map(ParagraphId::from_u64).collect();
    let sm = ChunkedSlotMap::from_ids(ids);
    let mut sm2 = sm.clone();
    // 在 sm2 中 splice 删除 slot [40, 60)（即 ParagraphId(41)..ParagraphId(60)），插入 999。
    sm2.splice(40, 60, vec![ParagraphId::from_u64(999)]);
    // 原始 sm 不受影响：ParagraphId(50) 在 slot 49。
    assert_eq!(sm.slot(ParagraphId::from_u64(50)), Some(49));
    // sm2 后缀 slot 正确：999 在 slot 40，ParagraphId(61) 在 slot 41，ParagraphId(100) 在 slot 80。
    assert_eq!(sm2.slot(ParagraphId::from_u64(999)), Some(40));
    assert_eq!(sm2.slot(ParagraphId::from_u64(61)), Some(41));
    assert_eq!(sm2.slot(ParagraphId::from_u64(100)), Some(80));
}

#[test]
fn slot_map_splice_repeated_no_suffix_relocation() {
    // 连续 splice 验证后缀 slot 始终正确（间接验证不遍历后缀更新 id_to_block）。
    let ids: Vec<ParagraphId> = (1..=500).map(ParagraphId::from_u64).collect();
    let mut sm = ChunkedSlotMap::from_ids(ids);
    // 连续在头部插入 100 个新 ID（1000..1099）。
    // 插入顺序：1000 先插入（最终在 slot 99），1099 最后插入（在 slot 0）。
    for i in 0..100 {
        let id_new = ParagraphId::from_u64(1000 + i);
        sm.splice(0, 0, vec![id_new]);
    }
    assert_eq!(sm.len(), 600);
    // 验证后缀 ID slot 正确：ParagraphId(1) 原在 slot 0，现平移到 slot 100。
    assert_eq!(sm.slot(ParagraphId::from_u64(1)), Some(100));
    assert_eq!(sm.slot(ParagraphId::from_u64(500)), Some(599));
    // 验证新插入的 ID：1099 最后插入在 slot 0，1000 最先插入在 slot 99。
    assert_eq!(sm.slot(ParagraphId::from_u64(1099)), Some(0));
    assert_eq!(sm.slot(ParagraphId::from_u64(1000)), Some(99));
}

#[test]
fn slot_map_splice_block_id_consistency_after_multiple_splices() {
    // 多次 splice 后，所有 ID 的 slot 与 to_hash_map 一致。
    let ids: Vec<ParagraphId> = (1..=200).map(ParagraphId::from_u64).collect();
    let mut sm = ChunkedSlotMap::from_ids_with_capacity(ids, 32);
    // 第一次 splice：删除 [50, 150)，插入 3 个新 ID。
    sm.splice(
        50,
        150,
        vec![
            ParagraphId::from_u64(1001),
            ParagraphId::from_u64(1002),
            ParagraphId::from_u64(1003),
        ],
    );
    // 第二次 splice：在头部插入 5 个。
    let new_head: Vec<ParagraphId> = (2000..2005).map(ParagraphId::from_u64).collect();
    sm.splice(0, 0, new_head.clone());
    // 第三次 splice：删除尾部 10 个。
    sm.splice(sm.len().saturating_sub(10), sm.len(), Vec::new());
    // 验证 slot 与 to_hash_map 一致。
    let map = sm.to_hash_map();
    for (&id, &slot) in &map {
        assert_eq!(sm.slot(id), Some(slot), "slot({:?}) 不一致", id);
    }
    assert_eq!(map.len(), sm.len());
}

// ── Issue #901 第三十七轮问题2: 邻接块合并/重平衡，消除单元素块退化 ──

#[test]
fn pcv_repeated_head_insert_block_count_linear() {
    // 连续 n 次头部插入后，块数应约为 n/B 而非 n。
    let b = 64;
    let n = 1000;
    let mut v = PersistentChunkedVec::with_capacity(b);
    // 先放 1 个元素。
    v.push(0);
    // 连续头部插入 n 个元素。
    for i in 1..=n {
        v.splice(0..0, vec![i]);
    }
    assert_eq!(v.len(), n + 1);
    // 验证正确性。
    let vec = v.to_vec();
    assert_eq!(vec[0], n);
    assert_eq!(vec[n], 0);
    // 块数应约为 (n+1)/B，远小于 n。
    let block_count = v.chunks.len();
    // 允许 4 倍裕度：块数 ≤ 4*(n/B) + 4（首尾边界块 + 合并裕度）。
    let expected = (n + 1).div_ceil(b);
    assert!(
        block_count <= expected * 4 + 4,
        "块数 {} 远超预期 {}，连续头部插入退化为大量单元素块",
        block_count,
        expected
    );
}

#[test]
fn pcv_repeated_head_insert_no_single_element_blocks() {
    // 连续头部插入后，除首尾外不应有大量单元素块。
    let b = 32;
    let n = 500;
    let mut v = PersistentChunkedVec::with_capacity(b);
    v.push(0);
    for i in 1..=n {
        v.insert(0, i);
    }
    assert_eq!(v.len(), n + 1);
    // 验证正确性。
    for i in 0..=n {
        assert_eq!(v[i], n - i);
    }
    // 统计 < B/2 的块数（首尾除外）。
    let half_b = b / 2;
    let small_blocks = v
        .chunks
        .iter()
        .skip(1) // 跳过首块
        .take(v.chunks.len().saturating_sub(2)) // 跳过尾块
        .filter(|c| c.len() < half_b)
        .count();
    // 中间块不应有大量小块。
    assert!(
        small_blocks <= 2,
        "中间有 {} 个块 < B/2={}，邻接块合并未生效",
        small_blocks,
        half_b
    );
}

#[test]
fn pcv_splice_merge_suffix_boundary() {
    // 验证 splice 后末块与后缀块合并。
    // B=4，初始 [1,2,3,4],[5,6,7,8]（2 块）。
    let mut v = PersistentChunkedVec::from_vec_with_capacity(vec![1, 2, 3, 4, 5, 6, 7, 8], 4);
    // splice [0, 0) 插入 [10]：受影响 = [10] + [1,2,3,4] = [10,1,2,3,4]，
    // 分块 = [10,1,2,3],[4]。末块 [4] (1 < B/2=2)，合并后缀 [5,6,7,8]
    // → [4,5,6,7,8]，分块 = [4,5,6,7],[8]。末块 [8] (1 < 2)，无更多后缀块，停。
    v.splice(0..0, vec![10]);
    assert_eq!(v.to_vec(), vec![10, 1, 2, 3, 4, 5, 6, 7, 8]);
    // 块数应 ≤ 4（不会退化为 4+ 个单元素块）。
    assert!(v.chunks.len() <= 4, "块数 {} 过多", v.chunks.len());
}

#[test]
fn pcv_splice_merge_prefix_boundary() {
    // 验证 splice 后首块与前缀块合并。
    // B=4，初始 [1,2,3,4],[5,6,7,8]（2 块）。
    let mut v = PersistentChunkedVec::from_vec_with_capacity(vec![1, 2, 3, 4, 5, 6, 7, 8], 4);
    // splice [7, 8) 删除 8，插入 [10,20,30]。
    v.splice(7..8, vec![10, 20, 30]);
    assert_eq!(v.to_vec(), vec![1, 2, 3, 4, 5, 6, 7, 10, 20, 30]);
}

#[test]
fn pcv_splice_repeated_tail_insert_block_count() {
    // 连续尾部插入也不应退化为单元素块。
    let b = 64;
    let n = 1000;
    let mut v = PersistentChunkedVec::with_capacity(b);
    for i in 0..n {
        v.splice(i..i, vec![i]);
    }
    assert_eq!(v.len(), n);
    let vec = v.to_vec();
    for i in 0..n {
        assert_eq!(vec[i], i);
    }
    let block_count = v.chunks.len();
    let expected = n.div_ceil(b);
    assert!(
        block_count <= expected * 4 + 4,
        "尾部插入块数 {} 远超预期 {}",
        block_count,
        expected
    );
}

#[test]
fn pcv_splice_repeated_middle_insert_block_count() {
    // 连续中间插入也不应退化为单元素块。
    let b = 64;
    let n = 500;
    let mut v = PersistentChunkedVec::with_capacity(b);
    v.push(0);
    for i in 1..=n {
        // 在中间位置插入。
        let mid = i / 2;
        v.splice(mid..mid, vec![i]);
    }
    assert_eq!(v.len(), n + 1);
    let block_count = v.chunks.len();
    let expected = (n + 1).div_ceil(b);
    assert!(
        block_count <= expected * 4 + 4,
        "中间插入块数 {} 远超预期 {}",
        block_count,
        expected
    );
}

#[test]
fn pcv_splice_alternating_insert_delete_no_degradation() {
    // 交替插入删除不应退化为单元素块。
    let b = 32;
    let mut v = PersistentChunkedVec::with_capacity(b);
    // 先填充 200 个元素。
    for i in 0..200 {
        v.push(i);
    }
    // 交替头部插入和尾部删除。
    for i in 0..200 {
        v.splice(0..0, vec![1000 + i]);
        if v.len() > 200 {
            v.splice(v.len() - 1..v.len(), Vec::new());
        }
    }
    assert_eq!(v.len(), 200);
    let block_count = v.chunks.len();
    let expected = 200_usize.div_ceil(b);
    assert!(
        block_count <= expected * 4 + 4,
        "交替插入删除块数 {} 远超预期 {}",
        block_count,
        expected
    );
}
