// =============================================================================
// scene_graph/animation_layer.rs — 动画文字图层（child[1]）
// =============================================================================
//
// 动画层持有自己的 GPU 纹理缓存；prepare / commit / discard 三阶段保证
// 动画层与静态层在同一个 updatePaintNode 内原子交接。图层索引与
// `AnimationLayerNode` 的 C++ 定义在父模块的 `cpp!` 块中。
// =============================================================================

use cpp::cpp;

/// Update the animation layer (child[1]) with a list of animated glyph quads.
/// Each glyph uses a shared line texture with sourceRect for UV clipping.
/// Incremental update: reuses existing nodes, only updates rect/opacity/texture/sourceRect.
/// If glyph_count > existing child count, new nodes are appended.
/// If glyph_count < existing child count, excess nodes are removed.
///
/// Prepare the animation layer (child[1]) textures for this frame.
///
/// Issue #904 复核 5: 两阶段提交的第一阶段。只检查/预备本帧 QSGTexture，
/// **不改动当前子节点与 texture cache**。返回 -1 表示本帧动画层不成立
/// （root / 动画层节点缺失、纹理创建失败）；>=0 表示预备成功的 glyph 数
/// （0 表示“本帧应当没有可见动画像素”，仍是成立的一帧）。
/// 只有调用方确认静态层也已提交成功时，才调用 [`commit_animation_layer`]；
/// 否则调用 [`discard_animation_layer`] 丢弃预备结果，旧视觉不受影响。
///
/// Issue #658 评论 5630650436: GPU texture cache 由 AnimationLayerNode 自身持有，
/// 不再使用全局 static cache。同一 LineSnapshotId 拆成多个 slice 时，
/// 后一个 node 不会删前一个 node 正在引用的 texture。
/// 每帧传 active snapshot ids；所有 node rebind 后统一 sweep 未使用的 texture。
pub fn prepare_animation_layer(
    root_raw: *mut std::ffi::c_void,
    item_ptr: *mut std::ffi::c_void,
    glyph_count: i32,
    glyph_data: *const f64,
    images: *const *const qmetaobject::QImage,
    source_rects: *const f64,
    snapshot_ids: *const u64,
) -> i32 {
    // SAFETY: pointer from Qt scene graph/QML engine; valid while owning QQuickItem/node alive; called from render thread in updatePaintNode() (threaded render loop) or GUI thread; null-checked or guaranteed non-null by caller.
    cpp!(unsafe [
        root_raw as "QSGNode*",
        item_ptr as "QQuickItem*",
        glyph_count as "int",
        glyph_data as "const double*",
        images as "QImage**",
        source_rects as "const double*",
        snapshot_ids as "const quint64*"
    ] -> i32 as "int" {
        auto *root = static_cast<QSGTransformNode*>(root_raw);
        if (!root) return -1;

        ensure_editor_layers(root, item_ptr);

        QSGNode *animNode = child_at(root, LAYER_ANIMATION);
        if (!animNode) return -1;

        auto *animLayer = dynamic_cast<AnimationLayerNode*>(animNode);
        if (!animLayer) return -1;

        return animLayer->prepareTextures(
            item_ptr, glyph_count, glyph_data, images, source_rects, snapshot_ids
        );
    })
}

/// Commit the prepared animation layer: replace child nodes / texture cache.
///
/// Issue #904 复核 5: 只有本帧静态层也提交成功时才调用。`scroll_y` 在这里设置
/// 动画层矩阵（与静态层相同的 `translate(0, -scroll_y)`，Issue #715）。
/// 返回 `false` 表示没有可提交的预备结果。
pub fn commit_animation_layer(
    root_raw: *mut std::ffi::c_void,
    item_ptr: *mut std::ffi::c_void,
    scroll_y: f64,
) -> bool {
    // SAFETY: pointer from Qt scene graph/QML engine; valid while owning QQuickItem/node alive; called from render thread in updatePaintNode() (threaded render loop) or GUI thread; null-checked or guaranteed non-null by caller.
    cpp!(unsafe [
        root_raw as "QSGNode*",
        item_ptr as "QQuickItem*",
        scroll_y as "double"
    ] -> bool as "bool" {
        auto *root = static_cast<QSGTransformNode*>(root_raw);
        if (!root) return false;

        QSGNode *animNode = child_at(root, LAYER_ANIMATION);
        if (!animNode) return false;

        auto *animLayer = dynamic_cast<AnimationLayerNode*>(animNode);
        if (!animLayer) return false;

        // Issue #715: 动画层和静态正文层使用相同的 translate(0, -scroll_y) 矩阵，
        // 动画 glyph 保持文档坐标，由 QSGTransformNode 统一做视口变换。
        // 之前静态层有滚动矩阵、动画层没有，导致切章继承非零 contentY 后
        // 事务仍正常完成、动画却画到错误 Y 坐标。
        QMatrix4x4 animMatrix;
        animMatrix.translate(0, -static_cast<qreal>(scroll_y));
        animLayer->setMatrix(animMatrix);
        animLayer->markDirty(QSGNode::DirtyMatrix);

        // Issue #904 复核 6：只有真的有预备结果（m_prepared / m_prepared_empty）
        // 才算提交成功；否则返回 false，避免"调用了但没提交仍报成功"。
        return animLayer->commitPrepared();
    })
}

/// Discard a prepared-but-not-committed animation layer (frees newly created textures).
pub fn discard_animation_layer(root_raw: *mut std::ffi::c_void, item_ptr: *mut std::ffi::c_void) {
    // SAFETY: pointer from Qt scene graph/QML engine; valid while owning QQuickItem/node alive; called from render thread in updatePaintNode() (threaded render loop) or GUI thread; null-checked or guaranteed non-null by caller.
    cpp!(unsafe [
        root_raw as "QSGNode*",
        item_ptr as "QQuickItem*"
    ] {
        auto *root = static_cast<QSGTransformNode*>(root_raw);
        if (!root) return;

        QSGNode *animNode = child_at(root, LAYER_ANIMATION);
        if (!animNode) return;

        auto *animLayer = dynamic_cast<AnimationLayerNode*>(animNode);
        if (!animLayer) return;

        animLayer->discardPrepared();
    })
}

/// Clear the animation layer (child[1]) — remove all animated glyph nodes and clear GPU texture cache.
pub fn clear_animation_layer(root_raw: *mut std::ffi::c_void, item_ptr: *mut std::ffi::c_void) {
    cpp!(unsafe [
        root_raw as "QSGNode*",
        item_ptr as "QQuickItem*"
    ] {
        auto *root = static_cast<QSGTransformNode*>(root_raw);
        if (!root) return;

        QSGNode *animNode = child_at(root, LAYER_ANIMATION);
        if (!animNode) return;

        auto *animLayer = dynamic_cast<AnimationLayerNode*>(animNode);
        if (!animLayer) return;

        animLayer->clearAll();
    })
}
