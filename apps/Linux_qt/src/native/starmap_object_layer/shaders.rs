//! 星图对象图层的 QSG 材质、shader 与场景图更新辅助函数。
//!
//! 从 `starmap_object_layer.rs` 按职责拆分：本文件只承载 C++ 侧材质/着色器
//! 与 `sujian_starmap_objects_update*` 更新入口。

use cpp::cpp;

cpp! {{
    #include <qmetaobject_rust.hpp>
    #include <QtCore/QFile>
    #include <QtGui/QColor>
    #include <QtGui/QMatrix4x4>
    #include <QtGui/QVector4D>
    #include <QtQuick/QQuickItem>
    #include <QtQuick/QSGGeometry>
    #include <QtQuick/QSGGeometryNode>
    #include <QtQuick/QSGMaterial>
    #include <QtQuick/QSGMaterialShader>
    #include <QtQuick/QSGNode>
    #include <QtQuick/QSGRendererInterface>
    #include <QtQuick/QSGTransformNode>
    #include <cstring>

    static const QString kSujianObjectVertexShader =
            QStringLiteral(":/shaders/starmap_object.vert.qsb");
    static const QString kSujianObjectFragmentShader =
            QStringLiteral(":/shaders/starmap_object.frag.qsb");

    class SujianObjectMaterial : public QSGMaterial
    {
    public:
        SujianObjectMaterial()
        {
            // 顶点着色器用同一世界坐标系下的 aPosition 和 aHalf 反推对象中心。
            // Qt 合批时若只预变换 aPosition，预览圆点会被拉伸；保留完整变换，
            // 让着色器在求完形状后统一投影。应用自己的对象批次仍然保留。
            setFlag(QSGMaterial::Blending | QSGMaterial::RequiresFullMatrix);
        }

        QColor fill;
        QColor border;
        float border_px = 1.0f;
        float viewport_x = 1.0f;
        float viewport_y = 1.0f;
        float zoom = 1.0f;
        float reveal = 1.0f;
        float dot_world_radius = 1.0f;

        QSGMaterialType *type() const override
        {
            static QSGMaterialType material_type;
            return &material_type;
        }

        int compare(const QSGMaterial *other) const override
        {
            const auto *rhs = static_cast<const SujianObjectMaterial *>(other);
            if (fill.rgba() != rhs->fill.rgba())
                return fill.rgba() < rhs->fill.rgba() ? -1 : 1;
            if (border.rgba() != rhs->border.rgba())
                return border.rgba() < rhs->border.rgba() ? -1 : 1;
            if (border_px != rhs->border_px)
                return border_px < rhs->border_px ? -1 : 1;
            if (viewport_x != rhs->viewport_x)
                return viewport_x < rhs->viewport_x ? -1 : 1;
            if (viewport_y != rhs->viewport_y)
                return viewport_y < rhs->viewport_y ? -1 : 1;
            if (zoom != rhs->zoom)
                return zoom < rhs->zoom ? -1 : 1;
            if (reveal != rhs->reveal)
                return reveal < rhs->reveal ? -1 : 1;
            if (dot_world_radius != rhs->dot_world_radius)
                return dot_world_radius < rhs->dot_world_radius ? -1 : 1;
            return 0;
        }

        QSGMaterialShader *createShader(QSGRendererInterface::RenderMode) const override;
    };

    class SujianObjectShader : public QSGMaterialShader
    {
    public:
        SujianObjectShader()
        {
            setShaderFileName(QSGMaterialShader::VertexStage, kSujianObjectVertexShader);
            setShaderFileName(QSGMaterialShader::FragmentStage, kSujianObjectFragmentShader);
        }

        bool updateUniformData(RenderState &state, QSGMaterial *new_material,
                               QSGMaterial *old_material) override
        {
            Q_UNUSED(old_material);
            QByteArray *buffer = state.uniformData();
            if (buffer->size() < 136)
                buffer->resize(136);
            char *data = buffer->data();
            if (state.isMatrixDirty())
                std::memcpy(data, state.combinedMatrix().constData(), 64);
            if (state.isOpacityDirty()) {
                const float opacity = state.opacity();
                std::memcpy(data + 64, &opacity, sizeof(float));
            }

            auto *material = static_cast<SujianObjectMaterial *>(new_material);
            const float fill[4] = { material->fill.redF(), material->fill.greenF(),
                                    material->fill.blueF(), material->fill.alphaF() };
            const float border[4] = { material->border.redF(),
                                      material->border.greenF(),
                                      material->border.blueF(),
                                      material->border.alphaF() };
            const float viewport[2] = { material->viewport_x, material->viewport_y };
            std::memcpy(data + 80, fill, sizeof(fill));
            std::memcpy(data + 96, border, sizeof(border));
            std::memcpy(data + 112, viewport, sizeof(viewport));
            std::memcpy(data + 120, &material->border_px, sizeof(float));
            std::memcpy(data + 124, &material->zoom, sizeof(float));
            std::memcpy(data + 128, &material->reveal, sizeof(float));
            std::memcpy(data + 132, &material->dot_world_radius, sizeof(float));
            return true;
        }
    };

    QSGMaterialShader *SujianObjectMaterial::createShader(QSGRendererInterface::RenderMode) const
    {
        return new SujianObjectShader;
    }

    static const QSGGeometry::Attribute sujian_object_attributes[] = {
        QSGGeometry::Attribute::create(0, 2, QSGGeometry::FloatType, true),
        QSGGeometry::Attribute::create(1, 2, QSGGeometry::FloatType),
        QSGGeometry::Attribute::create(2, 2, QSGGeometry::FloatType),
        QSGGeometry::Attribute::create(3, 1, QSGGeometry::FloatType),
        QSGGeometry::Attribute::create(4, 1, QSGGeometry::FloatType),
    };
    static const QSGGeometry::AttributeSet sujian_object_attribute_set = {
        5, 8 * int(sizeof(float)), sujian_object_attributes
    };

    static QSGTransformNode *sujian_object_transform_node(QSGNode *root)
    {
        if (!root)
            return nullptr;
        QSGNode *child = root->firstChild();
        if (child && child->type() == QSGNode::TransformNodeType)
            return static_cast<QSGTransformNode *>(child);
        QSGTransformNode *transform = new QSGTransformNode;
        transform->setFlag(QSGNode::OwnedByParent, true);
        root->appendChildNode(transform);
        return transform;
    }

    static QSGGeometryNode *sujian_object_geometry_node(QSGTransformNode *transform, int index)
    {
        if (!transform)
            return nullptr;
        QSGNode *child = transform->firstChild();
        while (child && index > 0) {
            child = child->nextSibling();
            --index;
        }
        if (child && child->type() == QSGNode::GeometryNodeType)
            return static_cast<QSGGeometryNode *>(child);
        return nullptr;
    }

    static QSGGeometryNode *sujian_object_ensure_geometry_node(QSGTransformNode *transform,
                                                              int index)
    {
        QSGGeometryNode *existing = sujian_object_geometry_node(transform, index);
        if (existing)
            return existing;
        auto *node = new QSGGeometryNode;
        node->setFlag(QSGNode::OwnedByParent, true);
        // 按索引补齐前面的空节点；0-3 是静态批次，4 是当前活动对象批次。
        while (transform->childCount() < index) {
            auto *placeholder = new QSGGeometryNode;
            placeholder->setFlag(QSGNode::OwnedByParent, true);
            transform->appendChildNode(placeholder);
        }
        transform->appendChildNode(node);
        return node;
    }

    static SujianObjectMaterial *sujian_object_material(QSGGeometryNode *node)
    {
        QSGMaterial *existing = node->material();
        if (existing && existing->type() == SujianObjectMaterial().type())
            return static_cast<SujianObjectMaterial *>(existing);
        auto *material = new SujianObjectMaterial;
        node->setMaterial(material);
        node->setFlag(QSGNode::OwnsMaterial, true);
        return material;
    }

    static void sujian_apply_object_material(QSGGeometryNode *node,
                                             int fr, int fg, int fb, double fa,
                                             int br, int bg, int bb, double ba,
                                             double border_px,
                                             double viewport_x, double viewport_y,
                                             double zoom, double reveal,
                                             double dot_world_radius)
    {
        SujianObjectMaterial *material = sujian_object_material(node);
        QColor fill(fr, fg, fb);
        fill.setAlphaF(fa);
        QColor border(br, bg, bb);
        border.setAlphaF(ba);
        const bool changed = material->fill.rgba() != fill.rgba()
            || material->border.rgba() != border.rgba()
            || material->border_px != float(border_px)
            || material->viewport_x != float(viewport_x)
            || material->viewport_y != float(viewport_y)
            || material->zoom != float(zoom)
            || material->reveal != float(reveal)
            || material->dot_world_radius != float(dot_world_radius);
        if (changed) {
            material->fill = fill;
            material->border = border;
            material->border_px = float(border_px);
            material->viewport_x = float(viewport_x);
            material->viewport_y = float(viewport_y);
            material->zoom = float(zoom);
            material->reveal = float(reveal);
            material->dot_world_radius = float(dot_world_radius);
            node->markDirty(QSGNode::DirtyMaterial);
        }
    }

    static void sujian_apply_object_geometry(QSGGeometryNode *node,
                                             const float *vertices, int vertex_count,
                                             int fr, int fg, int fb, double fa,
                                             int br, int bg, int bb, double ba,
                                             double border_px,
                                             double viewport_x, double viewport_y,
                                             double zoom, double reveal,
                                             double dot_world_radius)
    {
        QSGGeometry *geometry = node->geometry();
        if (!geometry) {
            geometry = new QSGGeometry(sujian_object_attribute_set, vertex_count);
            geometry->setDrawingMode(QSGGeometry::DrawTriangles);
            node->setGeometry(geometry);
            node->setFlag(QSGNode::OwnsGeometry, true);
        } else if (geometry->vertexCount() != vertex_count) {
            geometry->allocate(vertex_count);
        }
        if (vertex_count > 0 && vertices) {
            std::memcpy(geometry->vertexData(), vertices,
                        size_t(vertex_count) * size_t(sujian_object_attribute_set.stride));
        }
        geometry->markVertexDataDirty();
        node->markDirty(QSGNode::DirtyGeometry);
        sujian_apply_object_material(node, fr, fg, fb, fa, br, bg, bb, ba,
                                     border_px, viewport_x, viewport_y, zoom,
                                     reveal, dot_world_radius);
    }

    static qint64 sujian_object_shader_state_bits()
    {
        qint64 bits = 0;
        if (QFile::exists(kSujianObjectVertexShader))
            bits |= 1LL << 0;
        if (QFile::exists(kSujianObjectFragmentShader))
            bits |= 1LL << 1;
        return bits;
    }

    // 诊断位布局：4 个批次顶点数各 15 bit，随后 4 个 geometry 存在位。
    static qint64 sujian_object_debug_state(QSGNode *root)
    {
        QSGTransformNode *transform = nullptr;
        if (root && root->firstChild()
                && root->firstChild()->type() == QSGNode::TransformNodeType)
            transform = static_cast<QSGTransformNode *>(root->firstChild());
        qint64 state = 0;
        for (int i = 0; i < 4; ++i) {
            QSGGeometryNode *node = sujian_object_geometry_node(transform, i);
            const qint64 count = node && node->geometry()
                    ? qint64(node->geometry()->vertexCount()) : 0;
            state |= (count & 0x7fff) << (i * 15);
            if (node && node->geometry())
                state |= qint64(1) << (60 + i);
        }
        return state;
    }

    static void sujian_starmap_objects_update(
            QSGNode *root,
            double translate_x, double translate_y, double zoom,
            bool geometry_dirty,
            const float *node_normal, int node_normal_count,
            const float *node_selected, int node_selected_count,
            const float *embed_normal, int embed_normal_count,
            const float *embed_selected, int embed_selected_count,
            int node_fr, int node_fg, int node_fb, double node_fa,
            int embed_fr, int embed_fg, int embed_fb, double embed_fa,
            int selected_r, int selected_g, int selected_b, double selected_a,
            int node_border_r, int node_border_g, int node_border_b, double node_border_a,
            int embed_border_r, int embed_border_g, int embed_border_b,
            double embed_border_a,
            double node_border_px, double node_selected_border_px,
            double embed_border_px, double embed_selected_border_px,
            double viewport_x, double viewport_y,
            double reveal, double dot_world_radius)
    {
        QSGTransformNode *transform = sujian_object_transform_node(root);
        if (!transform)
            return;

        QMatrix4x4 matrix;
        matrix.translate(float(translate_x), float(translate_y));
        matrix.scale(float(zoom));
        transform->setMatrix(matrix);
        transform->markDirty(QSGNode::DirtyMatrix);

        QSGGeometryNode *batches[4] = {
            sujian_object_ensure_geometry_node(transform, 0),
            sujian_object_ensure_geometry_node(transform, 1),
            sujian_object_ensure_geometry_node(transform, 2),
            sujian_object_ensure_geometry_node(transform, 3),
        };
        const float *vertices[4] = {
            node_normal, node_selected, embed_normal, embed_selected
        };
        const int counts[4] = {
            node_normal_count, node_selected_count, embed_normal_count, embed_selected_count
        };
        const int fill_r[4] = { node_fr, node_fr, embed_fr, embed_fr };
        const int fill_g[4] = { node_fg, node_fg, embed_fg, embed_fg };
        const int fill_b[4] = { node_fb, node_fb, embed_fb, embed_fb };
        const double fill_a[4] = { node_fa, node_fa, embed_fa, embed_fa };
        const int border_r[4] = {
            node_border_r, selected_r, embed_border_r, selected_r
        };
        const int border_g[4] = {
            node_border_g, selected_g, embed_border_g, selected_g
        };
        const int border_b[4] = {
            node_border_b, selected_b, embed_border_b, selected_b
        };
        const double border_a[4] = {
            node_border_a, selected_a, embed_border_a, selected_a
        };
        const double border_px[4] = {
            node_border_px, node_selected_border_px,
            embed_border_px, embed_selected_border_px
        };

        for (int i = 0; i < 4; ++i) {
            QSGGeometryNode *node = batches[i];
            if (!node)
                continue;
            if (geometry_dirty || !node->geometry()) {
                sujian_apply_object_geometry(
                    node, vertices[i], counts[i],
                    fill_r[i], fill_g[i], fill_b[i], fill_a[i],
                    border_r[i], border_g[i], border_b[i], border_a[i],
                    border_px[i], viewport_x, viewport_y, zoom, reveal,
                    dot_world_radius);
            } else {
                sujian_apply_object_material(
                    node, fill_r[i], fill_g[i], fill_b[i], fill_a[i],
                    border_r[i], border_g[i], border_b[i], border_a[i],
                    border_px[i], viewport_x, viewport_y, zoom, reveal,
                    dot_world_radius);
            }
        }
    }

    // 当前选中 / 编辑 / 拖拽对象单独占第 5 个批次。位置或透明度变化只改这个
    // 对象自己的 6 个顶点或材质，静态批次缓存保持不动。
    static void sujian_starmap_objects_update_active(
            QSGNode *root, bool geometry_dirty,
            const float *vertices, int vertex_count,
            int fr, int fg, int fb, double fa,
            int br, int bg, int bb, double ba,
            double border_px, double viewport_x, double viewport_y,
            double zoom, double reveal, double dot_world_radius)
    {
        QSGTransformNode *transform = sujian_object_transform_node(root);
        if (!transform)
            return;
        QSGGeometryNode *node = sujian_object_ensure_geometry_node(transform, 4);
        if (!node)
            return;
        if (geometry_dirty || !node->geometry()) {
            sujian_apply_object_geometry(
                node, vertices, vertex_count,
                fr, fg, fb, fa, br, bg, bb, ba,
                border_px, viewport_x, viewport_y, zoom, reveal,
                dot_world_radius);
        } else {
            sujian_apply_object_material(
                node, fr, fg, fb, fa, br, bg, bb, ba,
                border_px, viewport_x, viewport_y, zoom, reveal,
                dot_world_radius);
        }
    }
}}
