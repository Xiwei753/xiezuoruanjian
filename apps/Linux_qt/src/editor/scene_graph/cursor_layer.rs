// =============================================================================
// scene_graph/cursor_layer.rs — 光标图层（child[5]）
// =============================================================================
//
// 光标层由 QSGOpacityNode > QSGImageNode 组成，只更新矩形、颜色与透明度。
// 文档坐标保持不变，图层统一应用 translate(0, -scroll_y)。
// =============================================================================

use cpp::cpp;

/// 更新光标节点（child[LAYER_CURSOR] 层内）。
/// Creates/updates a solid-color rectangle at (x, y) with given width/height and opacity.
/// Issue #727 评论 5755858583 问题1: cursor_y 是文档坐标，cursor layer 的 QSGTransformNode
/// 统一做 translate(0, -scroll_y)，和正文/动画层一致，不再在 Rust 侧提前减 scroll_y。
pub fn update_cursor_node(
    root_raw: *mut std::ffi::c_void,
    item_ptr: *mut std::ffi::c_void,
    cursor_x: f64,
    cursor_y: f64,
    cursor_w: f64,
    cursor_h: f64,
    opacity: f64,
    color_str: *const u8,
    color_len: usize,
    scroll_y: f64,
) {
    // SAFETY: pointer from Qt scene graph/QML engine; valid while owning QQuickItem/node alive; called from render thread in updatePaintNode() (threaded render loop) or GUI thread; null-checked or guaranteed non-null by caller.
    cpp!(unsafe [
        root_raw as "QSGNode*",
        item_ptr as "QQuickItem*",
        cursor_x as "double",
        cursor_y as "double",
        cursor_w as "double",
        cursor_h as "double",
        opacity as "double",
        color_str as "const char*",
        color_len as "size_t",
        scroll_y as "double"
    ] {
        auto *root = static_cast<QSGTransformNode*>(root_raw);
        if (!root || !item_ptr) return;

        // Ensure five-layer structure
        ensure_editor_layers(root, item_ptr);

        // Get cursor layer (child[LAYER_CURSOR])
        QSGTransformNode *cursorLayer = dynamic_cast<QSGTransformNode*>(child_at(root, LAYER_CURSOR));
        if (!cursorLayer) return;

        // Issue #727 评论 5755858583 问题1: cursor layer 和正文/动画层使用相同的
        // translate(0, -scroll_y) 矩阵，cursor 保持文档坐标，由 QSGTransformNode
        // 统一做视口变换。
        QMatrix4x4 cursorMatrix;
        cursorMatrix.translate(0, -static_cast<qreal>(scroll_y));
        cursorLayer->setMatrix(cursorMatrix);
        cursorLayer->markDirty(QSGNode::DirtyMatrix);

        // Get or create opacity node
        QSGOpacityNode *opacityNode = nullptr;
        if (cursorLayer->childCount() > 0) {
            opacityNode = dynamic_cast<QSGOpacityNode*>(cursorLayer->firstChild());
        }
        if (!opacityNode) {
            opacityNode = new QSGOpacityNode;
            cursorLayer->appendChildNode(opacityNode);
        }
        opacityNode->setOpacity(static_cast<float>(opacity));

        QString qColorStr = QString::fromUtf8(color_str, static_cast<int>(color_len));
        QImage cursorImg(static_cast<int>(cursor_w + 0.5), static_cast<int>(cursor_h + 0.5), QImage::Format_RGBA8888);
        cursorImg.fill(QColor(qColorStr));
        auto *window = item_ptr->window();
        auto *texture = window->createTextureFromImage(cursorImg);
        if (!texture)
            return;
        texture->setFiltering(QSGTexture::Nearest);

        const QRectF rect(cursor_x, cursor_y, cursor_w, cursor_h);
        if (auto *rectNode = static_cast<QSGImageNode*>(opacityNode->firstChild())) {
            rectNode->setTexture(texture);
            rectNode->setRect(rect);
            rectNode->markDirty(QSGNode::DirtyGeometry | QSGNode::DirtyMaterial);
        } else if (auto *rectNode = sujian_create_initialized_image_node(
                       window, texture, rect, QRectF(), QSGTexture::Nearest, true)) {
            opacityNode->appendChildNode(rectNode);
        } else {
            delete texture;
        }
    })
}
