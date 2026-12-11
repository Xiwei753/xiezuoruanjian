use super::*;

// ── Issue #901 第二十一轮问题2: ParagraphLineCountIndex 测试 ──

#[test]
fn line_count_index_empty() {
    let idx = ParagraphLineCountIndex::new();
    assert_eq!(idx.len(), 0);
    assert!(idx.is_empty());
    assert_eq!(idx.total_lines(), 0);
    assert_eq!(idx.paragraph_line_start(0), 0);
}

#[test]
fn line_count_index_from_counts_basic() {
    let idx = ParagraphLineCountIndex::from_counts(vec![1, 2, 3]);
    assert_eq!(idx.len(), 3);
    assert_eq!(idx.total_lines(), 6);
    assert_eq!(idx.count_at(0), 1);
    assert_eq!(idx.count_at(1), 2);
    assert_eq!(idx.count_at(2), 3);
}

#[test]
fn line_count_index_paragraph_line_range() {
    // 三段各 1,2,3 行 → 行范围 [0,1),[1,3),[3,6)
    let idx = ParagraphLineCountIndex::from_counts(vec![1, 2, 3]);
    assert_eq!(idx.paragraph_line_range(0), (0, 1));
    assert_eq!(idx.paragraph_line_range(1), (1, 3));
    assert_eq!(idx.paragraph_line_range(2), (3, 6));
}

#[test]
fn line_count_index_update_count_prefix_shifts() {
    // Issue #901 第二十一轮问题2 核心场景：
    // 三段各 1 行 → [0,1),[1,2),[2,3)。第一段变成 2 行后，
    // 后缀段范围应自动平移为 [2,3),[3,4)，不需要逐段更新。
    let mut idx = ParagraphLineCountIndex::from_counts(vec![1, 1, 1]);
    assert_eq!(idx.paragraph_line_range(0), (0, 1));
    assert_eq!(idx.paragraph_line_range(1), (1, 2));
    assert_eq!(idx.paragraph_line_range(2), (2, 3));

    idx.update_count(0, 2);
    // 后缀段范围由前缀和自动平移
    assert_eq!(idx.paragraph_line_range(0), (0, 2));
    assert_eq!(idx.paragraph_line_range(1), (2, 3));
    assert_eq!(idx.paragraph_line_range(2), (3, 4));
    assert_eq!(idx.total_lines(), 4);
}

#[test]
fn line_count_index_update_count_decrease() {
    let mut idx = ParagraphLineCountIndex::from_counts(vec![3, 2]);
    assert_eq!(idx.paragraph_line_range(0), (0, 3));
    assert_eq!(idx.paragraph_line_range(1), (3, 5));
    idx.update_count(0, 1);
    assert_eq!(idx.paragraph_line_range(0), (0, 1));
    assert_eq!(idx.paragraph_line_range(1), (1, 3));
}

#[test]
fn line_count_index_insert_remove() {
    let mut idx = ParagraphLineCountIndex::from_counts(vec![1, 3]);
    idx.insert(1, 2);
    assert_eq!(idx.len(), 3);
    assert_eq!(idx.paragraph_line_range(1), (1, 3));
    assert_eq!(idx.paragraph_line_range(2), (3, 6));
    idx.remove(1);
    assert_eq!(idx.paragraph_line_range(1), (1, 4));
}

#[test]
fn line_count_index_out_of_bounds() {
    let idx = ParagraphLineCountIndex::from_counts(vec![1, 2]);
    assert_eq!(idx.paragraph_line_start(5), 3); // 越界返回 total
    assert_eq!(idx.count_at(5), 0);
}

#[test]
fn empty_index() {
    let idx = ParagraphHeightIndex::new();
    assert_eq!(idx.len(), 0);
    assert!(idx.is_empty());
    assert_eq!(idx.total_height(), 0.0);
    assert_eq!(idx.y_to_paragraph(100.0), 0);
}

#[test]
fn from_heights_basic() {
    let idx = ParagraphHeightIndex::from_heights(vec![10.0, 20.0, 30.0]);
    assert_eq!(idx.len(), 3);
    assert_eq!(idx.total_height(), 60.0);
    assert_eq!(idx.height_at(0), 10.0);
    assert_eq!(idx.height_at(1), 20.0);
    assert_eq!(idx.height_at(2), 30.0);
}

#[test]
fn paragraph_top_y_basic() {
    let idx = ParagraphHeightIndex::from_heights(vec![10.0, 20.0, 30.0]);
    assert_eq!(idx.paragraph_top_y(0), 0.0);
    assert_eq!(idx.paragraph_top_y(1), 10.0);
    assert_eq!(idx.paragraph_top_y(2), 30.0);
    // 越界返回总高度
    assert_eq!(idx.paragraph_top_y(3), 60.0);
}

#[test]
fn paragraph_bottom_y_basic() {
    let idx = ParagraphHeightIndex::from_heights(vec![10.0, 20.0, 30.0]);
    assert_eq!(idx.paragraph_bottom_y(0), 10.0);
    assert_eq!(idx.paragraph_bottom_y(1), 30.0);
    assert_eq!(idx.paragraph_bottom_y(2), 60.0);
}

#[test]
fn y_to_paragraph_basic() {
    let idx = ParagraphHeightIndex::from_heights(vec![10.0, 20.0, 30.0]);
    // 段落 0: [0, 10)
    assert_eq!(idx.y_to_paragraph(0.0), 0);
    assert_eq!(idx.y_to_paragraph(5.0), 0);
    assert_eq!(idx.y_to_paragraph(9.9), 0);
    // 段落 1: [10, 30)
    assert_eq!(idx.y_to_paragraph(10.0), 1);
    assert_eq!(idx.y_to_paragraph(20.0), 1);
    assert_eq!(idx.y_to_paragraph(29.9), 1);
    // 段落 2: [30, 60)
    assert_eq!(idx.y_to_paragraph(30.0), 2);
    assert_eq!(idx.y_to_paragraph(50.0), 2);
    assert_eq!(idx.y_to_paragraph(59.9), 2);
}

#[test]
fn y_to_paragraph_edge_cases() {
    let idx = ParagraphHeightIndex::from_heights(vec![10.0, 20.0]);
    // 负 y → 第一个段落
    assert_eq!(idx.y_to_paragraph(-5.0), 0);
    // y >= total → 最后一个段落
    assert_eq!(idx.y_to_paragraph(30.0), 1);
    assert_eq!(idx.y_to_paragraph(100.0), 1);
}

#[test]
fn y_to_paragraph_single_paragraph() {
    let idx = ParagraphHeightIndex::from_heights(vec![42.0]);
    assert_eq!(idx.y_to_paragraph(0.0), 0);
    assert_eq!(idx.y_to_paragraph(41.0), 0);
    assert_eq!(idx.y_to_paragraph(42.0), 0);
}

#[test]
fn update_height_basic() {
    let mut idx = ParagraphHeightIndex::from_heights(vec![10.0, 20.0, 30.0]);
    let old = idx.update_height(1, 25.0).unwrap();
    assert_eq!(old, 20.0);
    assert_eq!(idx.height_at(1), 25.0);
    assert_eq!(idx.total_height(), 65.0);
    // 段落 1 的 y 范围变了
    assert_eq!(idx.paragraph_top_y(1), 10.0);
    assert_eq!(idx.paragraph_bottom_y(1), 35.0);
    // 段落 2 的 top 也变了
    assert_eq!(idx.paragraph_top_y(2), 35.0);
}

#[test]
fn update_height_out_of_bounds() {
    let mut idx = ParagraphHeightIndex::from_heights(vec![10.0]);
    assert!(idx.update_height(5, 20.0).is_none());
}

#[test]
fn insert_basic() {
    let mut idx = ParagraphHeightIndex::from_heights(vec![10.0, 30.0]);
    // 在 index 1 处插入高度 20.0
    idx.insert(1, 20.0);
    assert_eq!(idx.len(), 3);
    assert_eq!(idx.height_at(0), 10.0);
    assert_eq!(idx.height_at(1), 20.0);
    assert_eq!(idx.height_at(2), 30.0);
    assert_eq!(idx.total_height(), 60.0);
    // 后续段落 y 自动右移
    assert_eq!(idx.paragraph_top_y(2), 30.0);
}

#[test]
fn insert_at_end() {
    let mut idx = ParagraphHeightIndex::from_heights(vec![10.0, 20.0]);
    idx.insert(2, 30.0);
    assert_eq!(idx.len(), 3);
    assert_eq!(idx.height_at(2), 30.0);
}

#[test]
fn remove_basic() {
    let mut idx = ParagraphHeightIndex::from_heights(vec![10.0, 20.0, 30.0]);
    let removed = idx.remove(1).unwrap();
    assert_eq!(removed, 20.0);
    assert_eq!(idx.len(), 2);
    assert_eq!(idx.height_at(0), 10.0);
    assert_eq!(idx.height_at(1), 30.0);
    assert_eq!(idx.total_height(), 40.0);
}

#[test]
fn remove_out_of_bounds() {
    let mut idx = ParagraphHeightIndex::from_heights(vec![10.0]);
    assert!(idx.remove(5).is_none());
}

#[test]
fn rebuild_from_new_heights() {
    let mut idx = ParagraphHeightIndex::from_heights(vec![10.0, 20.0]);
    idx.rebuild(vec![5.0, 15.0, 25.0, 35.0]);
    assert_eq!(idx.len(), 4);
    assert_eq!(idx.total_height(), 80.0);
    assert_eq!(idx.paragraph_top_y(2), 20.0);
}

#[test]
fn update_heights_batch() {
    let mut idx = ParagraphHeightIndex::from_heights(vec![10.0, 20.0, 30.0]);
    idx.update_heights(&[(0, 15.0), (2, 35.0)]);
    assert_eq!(idx.height_at(0), 15.0);
    assert_eq!(idx.height_at(1), 20.0);
    assert_eq!(idx.height_at(2), 35.0);
    assert_eq!(idx.total_height(), 70.0);
}

#[test]
fn paragraph_y_range_basic() {
    let idx = ParagraphHeightIndex::from_heights(vec![10.0, 20.0, 30.0]);
    assert_eq!(idx.paragraph_y_range(0), Some((0.0, 10.0)));
    assert_eq!(idx.paragraph_y_range(1), Some((10.0, 30.0)));
    assert_eq!(idx.paragraph_y_range(2), Some((30.0, 60.0)));
    assert_eq!(idx.paragraph_y_range(3), None);
}

#[test]
fn clear_resets_all() {
    let mut idx = ParagraphHeightIndex::from_heights(vec![10.0, 20.0]);
    idx.clear();
    assert!(idx.is_empty());
    assert_eq!(idx.total_height(), 0.0);
}

#[test]
fn y_to_paragraph_after_update() {
    let mut idx = ParagraphHeightIndex::from_heights(vec![10.0, 10.0, 10.0]);
    // 改段落 1 的高度为 30.0
    idx.update_height(1, 30.0);
    // 段落 0: [0, 10), 段落 1: [10, 40), 段落 2: [40, 50)
    assert_eq!(idx.y_to_paragraph(5.0), 0);
    assert_eq!(idx.y_to_paragraph(10.0), 1);
    assert_eq!(idx.y_to_paragraph(35.0), 1);
    assert_eq!(idx.y_to_paragraph(40.0), 2);
    assert_eq!(idx.y_to_paragraph(45.0), 2);
}

#[test]
fn many_paragraphs() {
    // 测试大量段落的正确性
    let heights: Vec<f64> = (0..100).map(|i| (i + 1) as f64).collect();
    let idx = ParagraphHeightIndex::from_heights(heights);
    // 总高度 = 1+2+...+100 = 5050
    assert_eq!(idx.total_height(), 5050.0);
    // 段落 49 的 top = 1+2+...+49 = 1225
    assert_eq!(idx.paragraph_top_y(49), 1225.0);
    // y=1225 应该在段落 49
    assert_eq!(idx.y_to_paragraph(1225.0), 49);
    // y=1224.9 应该在段落 48
    assert_eq!(idx.y_to_paragraph(1224.9), 48);
}

// Issue #901 第三十三轮问题3: lowbit 函数已随 Fenwick BIT 移除，
// lowbit_function 测试相应删除。

// ── Issue #901: 增量更新测试 ──

#[test]
fn ensure_len_no_change() {
    let mut idx = ParagraphHeightIndex::from_heights(vec![10.0, 20.0, 30.0]);
    // 长度已匹配，不需要重建
    assert!(!idx.ensure_len(3, 0.0));
    assert_eq!(idx.total_height(), 60.0);
}

#[test]
fn ensure_len_grow() {
    let mut idx = ParagraphHeightIndex::from_heights(vec![10.0, 20.0]);
    // 长度从 2 增到 4，需要重建
    assert!(idx.ensure_len(4, 15.0));
    assert_eq!(idx.len(), 4);
    assert_eq!(idx.height_at(0), 10.0);
    assert_eq!(idx.height_at(1), 20.0);
    assert_eq!(idx.height_at(2), 15.0);
    assert_eq!(idx.height_at(3), 15.0);
    assert_eq!(idx.total_height(), 60.0);
}

#[test]
fn ensure_len_shrink() {
    let mut idx = ParagraphHeightIndex::from_heights(vec![10.0, 20.0, 30.0]);
    // 长度从 3 减到 2，需要重建
    assert!(idx.ensure_len(2, 0.0));
    assert_eq!(idx.len(), 2);
    assert_eq!(idx.height_at(0), 10.0);
    assert_eq!(idx.height_at(1), 20.0);
    assert_eq!(idx.total_height(), 30.0);
}

#[test]
fn update_heights_incremental_no_len_change() {
    let mut idx = ParagraphHeightIndex::from_heights(vec![10.0, 20.0, 30.0]);
    // 段落数不变，只更新段落 1 的高度
    idx.update_heights_incremental(&[(1, 25.0)], 3, 0.0);
    assert_eq!(idx.height_at(0), 10.0);
    assert_eq!(idx.height_at(1), 25.0);
    assert_eq!(idx.height_at(2), 30.0);
    assert_eq!(idx.total_height(), 65.0);
}

#[test]
fn update_heights_incremental_with_len_change() {
    let mut idx = ParagraphHeightIndex::from_heights(vec![10.0, 20.0]);
    // 段落数从 2 增到 3，同时更新段落 0 的高度
    idx.update_heights_incremental(&[(0, 15.0)], 3, 12.0);
    assert_eq!(idx.len(), 3);
    assert_eq!(idx.height_at(0), 15.0);
    assert_eq!(idx.height_at(1), 20.0);
    assert_eq!(idx.height_at(2), 12.0);
    assert_eq!(idx.total_height(), 47.0);
}

#[test]
fn update_for_structural_change_insert_preserves_unchanged() {
    // Issue #901 第二轮复核: Enter 拆段时在中间位置插入高度，
    // 保留未变化段的高度数据。
    let mut idx = ParagraphHeightIndex::from_heights(vec![10.0, 30.0]);
    // 在 index 1 处插入高度 20.0（拆段），并更新原段高度
    idx.update_for_structural_change(Some((1, 20.0)), None, &[(0, 15.0)]);
    assert_eq!(idx.len(), 3);
    // 段落 0 高度被更新为 15.0
    assert_eq!(idx.height_at(0), 15.0);
    // 新插入的段落 1 高度为 20.0
    assert_eq!(idx.height_at(1), 20.0);
    // 原段落 1（现在是段落 2）高度保留为 30.0
    assert_eq!(idx.height_at(2), 30.0);
    assert_eq!(idx.total_height(), 65.0);
}

#[test]
fn update_for_structural_change_remove_preserves_unchanged() {
    // Issue #901 第二轮复核: Backspace 合段时删除中间位置的高度，
    // 保留未变化段的高度数据。
    let mut idx = ParagraphHeightIndex::from_heights(vec![10.0, 20.0, 30.0]);
    // 删除 index 1（合段），并更新合并后段落 0 的高度
    idx.update_for_structural_change(None, Some(1), &[(0, 25.0)]);
    assert_eq!(idx.len(), 2);
    // 合并后段落 0 高度为 25.0
    assert_eq!(idx.height_at(0), 25.0);
    // 段落 1（原段落 2）高度保留为 30.0
    assert_eq!(idx.height_at(1), 30.0);
    assert_eq!(idx.total_height(), 55.0);
}

// ── Issue #901 第五轮阻塞5: paragraphs_in_y_range 测试 ──

#[test]
fn paragraphs_in_y_range_basic() {
    let idx = ParagraphHeightIndex::from_heights(vec![10.0, 20.0, 30.0]);
    // 段落 0: [0, 10), 段落 1: [10, 30), 段落 2: [30, 60)
    // 视口 [5, 25] 覆盖段落 0 和 1
    let (start, end) = idx.paragraphs_in_y_range(5.0, 25.0);
    assert_eq!(start, 0);
    assert_eq!(end, 2);
}

#[test]
fn paragraphs_in_y_range_full() {
    let idx = ParagraphHeightIndex::from_heights(vec![10.0, 20.0, 30.0]);
    // 视口覆盖全部
    let (start, end) = idx.paragraphs_in_y_range(0.0, 60.0);
    assert_eq!(start, 0);
    assert_eq!(end, 3);
}

#[test]
fn paragraphs_in_y_range_single() {
    let idx = ParagraphHeightIndex::from_heights(vec![10.0, 20.0, 30.0]);
    // 视口只在段落 2 内
    let (start, end) = idx.paragraphs_in_y_range(35.0, 45.0);
    assert_eq!(start, 2);
    assert_eq!(end, 3);
}

#[test]
fn paragraphs_in_y_range_empty() {
    let idx = ParagraphHeightIndex::new();
    let (start, end) = idx.paragraphs_in_y_range(0.0, 100.0);
    assert_eq!(start, 0);
    assert_eq!(end, 0);
}

#[test]
fn paragraphs_in_y_range_negative_y() {
    let idx = ParagraphHeightIndex::from_heights(vec![10.0, 20.0]);
    // 负 y 从段落 0 开始
    let (start, end) = idx.paragraphs_in_y_range(-10.0, 15.0);
    assert_eq!(start, 0);
    assert_eq!(end, 2);
}

// ── Issue #901 第十四轮问题1: ParagraphOffsetIndex Fenwick 树测试 ──

#[test]
fn offset_index_empty() {
    let idx = ParagraphOffsetIndex::new();
    assert_eq!(idx.len(), 0);
    assert!(idx.is_empty());
    assert_eq!(idx.total_byte_length(), 0);
    assert_eq!(idx.total_qchar_length(), 0);
}

#[test]
fn offset_index_rebuild_basic() {
    let mut idx = ParagraphOffsetIndex::new();
    idx.rebuild(vec![3, 5, 7], vec![3, 5, 7]);
    assert_eq!(idx.len(), 3);
    assert_eq!(idx.total_byte_length(), 15);
    assert_eq!(idx.total_qchar_length(), 15);
}

#[test]
fn offset_index_paragraph_starts() {
    let mut idx = ParagraphOffsetIndex::new();
    idx.rebuild(vec![3, 5, 7], vec![2, 4, 6]);
    assert_eq!(idx.paragraph_byte_start(0), 0);
    assert_eq!(idx.paragraph_byte_start(1), 3);
    assert_eq!(idx.paragraph_byte_start(2), 8);
    assert_eq!(idx.paragraph_byte_start(3), 15); // 越界返回总长度

    assert_eq!(idx.paragraph_qchar_start(0), 0);
    assert_eq!(idx.paragraph_qchar_start(1), 2);
    assert_eq!(idx.paragraph_qchar_start(2), 6);
    assert_eq!(idx.paragraph_qchar_start(3), 12); // 越界返回总长度
}

#[test]
fn offset_index_update_paragraph_length() {
    let mut idx = ParagraphOffsetIndex::new();
    idx.rebuild(vec![3, 5, 7], vec![3, 5, 7]);
    // 更新段落 1 的长度
    assert!(idx.update_paragraph_length(1, 10, 10));
    assert_eq!(idx.byte_length_at(1), 10);
    assert_eq!(idx.qchar_length_at(1), 10);
    // 段落 2 的起始偏移应自动反映
    assert_eq!(idx.paragraph_byte_start(2), 13); // 3 + 10
    assert_eq!(idx.paragraph_qchar_start(2), 13);
    assert_eq!(idx.total_byte_length(), 20); // 3 + 10 + 7
    assert_eq!(idx.total_qchar_length(), 20);
}

#[test]
fn offset_index_update_paragraph_length_shrink() {
    // 删除文字：new < old，验证 Fenwick 树不会因 wrapping_sub 产生
    // usize::MAX 而在无符号加法中溢出 panic。
    let mut idx = ParagraphOffsetIndex::new();
    idx.rebuild(vec![3, 5, 7], vec![3, 5, 7]);
    // 段落 1 从 5 缩短到 2（删除 3 byte / 3 qchar）
    assert!(idx.update_paragraph_length(1, 2, 2));
    assert_eq!(idx.byte_length_at(1), 2);
    assert_eq!(idx.qchar_length_at(1), 2);
    // 段落 2 的起始偏移应自动反映：3 + 2 = 5
    assert_eq!(idx.paragraph_byte_start(2), 5);
    assert_eq!(idx.paragraph_qchar_start(2), 5);
    // 总长度：3 + 2 + 7 = 12
    assert_eq!(idx.total_byte_length(), 12);
    assert_eq!(idx.total_qchar_length(), 12);
    // 再次缩短到 0（清空该段内容）
    assert!(idx.update_paragraph_length(1, 0, 0));
    assert_eq!(idx.paragraph_byte_start(2), 3);
    assert_eq!(idx.total_byte_length(), 10);
    // 再变长回来，验证增减分支交替正确
    assert!(idx.update_paragraph_length(1, 8, 8));
    assert_eq!(idx.paragraph_byte_start(2), 11);
    assert_eq!(idx.total_byte_length(), 18);
}

#[test]
fn offset_index_update_paragraph_length_shrink_multi() {
    // 多段交替增减，验证 Fenwick 树在多次 shrink 后仍正确。
    let mut idx = ParagraphOffsetIndex::new();
    idx.rebuild(vec![10, 20, 30, 40], vec![10, 20, 30, 40]);
    // 缩短段落 2：30 -> 5
    assert!(idx.update_paragraph_length(2, 5, 5));
    assert_eq!(idx.paragraph_byte_start(3), 35); // 10 + 20 + 5
    assert_eq!(idx.total_byte_length(), 75); // 10 + 20 + 5 + 40
                                             // 缩短段落 0：10 -> 1
    assert!(idx.update_paragraph_length(0, 1, 1));
    assert_eq!(idx.paragraph_byte_start(1), 1);
    assert_eq!(idx.paragraph_byte_start(3), 26); // 1 + 20 + 5
    assert_eq!(idx.total_byte_length(), 66); // 1 + 20 + 5 + 40
                                             // 缩短段落 3：40 -> 3
    assert!(idx.update_paragraph_length(3, 3, 3));
    assert_eq!(idx.paragraph_byte_start(3), 26);
    assert_eq!(idx.total_byte_length(), 29); // 1 + 20 + 5 + 3
                                             // 前缀和全量校验
    assert_eq!(idx.paragraph_byte_start(0), 0);
    assert_eq!(idx.paragraph_byte_start(1), 1);
    assert_eq!(idx.paragraph_byte_start(2), 21); // 1 + 20
    assert_eq!(idx.paragraph_byte_start(4), 29); // 越界返回 total
}

#[test]
fn offset_index_update_out_of_bounds() {
    let mut idx = ParagraphOffsetIndex::new();
    idx.rebuild(vec![3, 5], vec![3, 5]);
    assert!(!idx.update_paragraph_length(5, 10, 10));
}

#[test]
fn offset_index_insert() {
    let mut idx = ParagraphOffsetIndex::new();
    idx.rebuild(vec![3, 7], vec![3, 7]);
    idx.insert(1, 5, 5);
    assert_eq!(idx.len(), 3);
    assert_eq!(idx.byte_length_at(1), 5);
    assert_eq!(idx.paragraph_byte_start(2), 8); // 3 + 5
    assert_eq!(idx.total_byte_length(), 15);
}

#[test]
fn offset_index_remove() {
    let mut idx = ParagraphOffsetIndex::new();
    idx.rebuild(vec![3, 5, 7], vec![3, 5, 7]);
    assert!(idx.remove(1));
    assert_eq!(idx.len(), 2);
    assert_eq!(idx.byte_length_at(1), 7);
    assert_eq!(idx.paragraph_byte_start(1), 3);
    assert_eq!(idx.total_byte_length(), 10);
}

#[test]
fn offset_index_many_updates() {
    // 测试多次更新后 Fenwick 树正确性
    let mut idx = ParagraphOffsetIndex::new();
    let n = 100;
    idx.rebuild((1..=n).collect(), (1..=n).collect());
    // 多次更新
    for i in 0..n {
        assert!(idx.update_paragraph_length(i, i + 1, i + 1));
    }
    // 验证前缀和
    let mut expected = 0usize;
    for i in 0..n {
        assert_eq!(idx.paragraph_byte_start(i), expected);
        expected += i + 1;
    }
    assert_eq!(idx.total_byte_length(), expected);
}

#[test]
fn offset_index_clear() {
    let mut idx = ParagraphOffsetIndex::new();
    idx.rebuild(vec![3, 5, 7], vec![3, 5, 7]);
    idx.clear();
    assert!(idx.is_empty());
    assert_eq!(idx.total_byte_length(), 0);
}
