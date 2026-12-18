// =============================================================================
// scene_graph/selection_layer.rs — 选区与预编辑图层（child[3]）
// =============================================================================
//
// 选区由 Rust 侧 selection_mesh 生成带圆角（含内凹圆角）的三角形网格，
// 预编辑由简单矩形三角形组成。这里用两个持久 QSGGeometryNode 复用
// QSGGeometry，只原地更新顶点数据和材质颜色，避免逐帧分配节点。
// =============================================================================

use cpp::cpp;

cpp! {{
    #include <QtQuick/QSGGeometryNode>
    #include <QtQuick/QSGGeometry>
    #include <QtQuick/QSGTransformNode>
    #include <QtQuick/QSGFlatColorMaterial>
    #include <QtGui/QColor>
    #include <cstring>

    static void sujian_selection_update_node(QSGTransformNode *selLayer,
                                             int index,
                                             const float *vertex_data,
                                             int vertex_count,
                                             const QColor &color)
    {
        bool node_created = false;
        QSGGeometryNode *node = nullptr;
        if (index < selLayer->childCount())
            node = dynamic_cast<QSGGeometryNode *>(child_at(selLayer, index));
        if (!node) {
            node = new QSGGeometryNode;
            node_created = true;
        }

        QSGFlatColorMaterial *material = nullptr;
        bool material_changed = false;
        QSGMaterial *existing = node->material();
        if (existing && existing->type() == QSGFlatColorMaterial().type()) {
            material = static_cast<QSGFlatColorMaterial *>(existing);
        } else {
            material = new QSGFlatColorMaterial;
            material->setFlag(QSGMaterial::Blending);
            node->setMaterial(material);
            node->setFlag(QSGNode::OwnsMaterial);
            material_changed = true;
        }
        if (material->color().rgba() != color.rgba()) {
            material->setColor(color);
            material_changed = true;
        }

        // 空网格用一个零面积三角形占位，避免 0 顶点几何的边界行为。
        const int upload_count = vertex_count > 0 ? vertex_count : 3;
        QSGGeometry *geo = node->geometry();
        if (!geo) {
            geo = new QSGGeometry(QSGGeometry::defaultAttributes_Point2D(), upload_count);
            geo->setDrawingMode(QSGGeometry::DrawTriangles);
            node->setGeometry(geo);
            node->setFlag(QSGNode::OwnsGeometry);
        } else if (geo->vertexCount() != upload_count) {
            geo->allocate(upload_count);
        }
        QSGGeometry::Point2D *vertices = geo->vertexDataAsPoint2D();
        if (vertex_count > 0 && vertex_data) {
            std::memcpy(vertices, vertex_data,
                        static_cast<size_t>(vertex_count) * 2 * sizeof(float));
        } else {
            for (int i = 0; i < 3; ++i)
                vertices[i].set(0.0f, 0.0f);
        }
        geo->markVertexDataDirty();

        // 新节点必须在 material / geometry 都配置好后再挂入场景图；
        // appendChildNode 会立刻通知 Qt 渲染器登记节点。
        if (node_created)
            selLayer->appendChildNode(node);

        node->markDirty(QSGNode::DirtyGeometry);
        if (material_changed)
            node->markDirty(QSGNode::DirtyMaterial);
    }

    static void sujian_selection_mesh_update(QSGNode *root_raw,
                                             QQuickItem *item_ptr,
                                             const float *selection_vertices,
                                             int selection_vertex_count,
                                             const float *preedit_vertices,
                                             int preedit_vertex_count,
                                             const double *color_data)
    {
        auto *root = static_cast<QSGTransformNode *>(root_raw);
        if (!root) return;

        ensure_editor_layers(root, item_ptr);

        QSGTransformNode *selLayer = dynamic_cast<QSGTransformNode *>(
                child_at(root, LAYER_SELECTION));
        if (!selLayer) return;

        while (selLayer->childCount() > 2) {
            QSGNode *child = selLayer->lastChild();
            selLayer->removeChildNode(child);
            delete child;
        }

        QColor selection_color;
        selection_color.setRgbF(color_data[0], color_data[1], color_data[2], color_data[3]);
        QColor preedit_color;
        preedit_color.setRgbF(color_data[0], color_data[1], color_data[2], color_data[4]);

        sujian_selection_update_node(selLayer, 0, selection_vertices,
                                     selection_vertex_count, selection_color);
        sujian_selection_update_node(selLayer, 1, preedit_vertices,
                                     preedit_vertex_count, preedit_color);
    }
}}

/// Update the selection/preedit layer (child[3]).
///
/// * `selection_vertices`: triangle list as interleaved x, y floats (3 vertices per
///   triangle) produced by `selection_mesh`, including rounded inner/outer corners.
/// * `preedit_vertices`: triangle list as interleaved x, y floats for the IME preedit.
/// * `color_data`: `[r, g, b, selection_alpha, preedit_alpha]`, each in `0.0..=1.0`.
pub fn update_selection_mesh_layer(
    root_raw: *mut std::ffi::c_void,
    item_ptr: *mut std::ffi::c_void,
    selection_vertices: *const f32,
    selection_vertex_count: i32,
    preedit_vertices: *const f32,
    preedit_vertex_count: i32,
    color_data: *const f64,
) {
    // SAFETY: pointers come from Qt scene graph/QML engine and Rust Vec buffers;
    // valid for the duration of updatePaintNode() and null-checked by the C++ side.
    cpp!(unsafe [
        root_raw as "QSGNode*",
        item_ptr as "QQuickItem*",
        selection_vertices as "const float*",
        selection_vertex_count as "int",
        preedit_vertices as "const float*",
        preedit_vertex_count as "int",
        color_data as "const double*"
    ] {
        sujian_selection_mesh_update(root_raw, item_ptr,
                                     selection_vertices, selection_vertex_count,
                                     preedit_vertices, preedit_vertex_count,
                                     color_data);
    })
}
