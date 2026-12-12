//! 星图连线的 QSG 材质、shader 与场景图更新辅助函数。
//!
//! 从 `starmap_edge_layer.rs` 按职责拆分：本文件只承载 C++ 侧材质/着色器
//! 与 `sujian_starmap_edges_update` 更新入口，诊断统计与 Rust 图层对象
//! 分别位于 `diagnostics.rs` 和父模块。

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

    // qsb 直接编译进 qrc（main.rs 注册），不依赖进程临时目录或安装目录。
    static const QString kSujianEdgeVertexShader =
            QStringLiteral(":/shaders/starmap_edge.vert.qsb");
    static const QString kSujianEdgeFragmentShader =
            QStringLiteral(":/shaders/starmap_edge.frag.qsb");

    class SujianEdgeMaterial : public QSGMaterial
    {
    public:
        SujianEdgeMaterial() { setFlag(QSGMaterial::Blending); }

        QColor color;
        float stroke_half = 1.0f;
        float viewport_x = 1.0f;
        float viewport_y = 1.0f;

        QSGMaterialType *type() const override
        {
            static QSGMaterialType material_type;
            return &material_type;
        }

        int compare(const QSGMaterial *other) const override
        {
            const auto *rhs = static_cast<const SujianEdgeMaterial *>(other);
            if (color.rgba() != rhs->color.rgba())
                return color.rgba() < rhs->color.rgba() ? -1 : 1;
            if (stroke_half != rhs->stroke_half)
                return stroke_half < rhs->stroke_half ? -1 : 1;
            if (viewport_x != rhs->viewport_x)
                return viewport_x < rhs->viewport_x ? -1 : 1;
            if (viewport_y != rhs->viewport_y)
                return viewport_y < rhs->viewport_y ? -1 : 1;
            return 0;
        }

        QSGMaterialShader *createShader(QSGRendererInterface::RenderMode) const override;
    };

    class SujianEdgeShader : public QSGMaterialShader
    {
    public:
        SujianEdgeShader()
        {
            setShaderFileName(QSGMaterialShader::VertexStage, kSujianEdgeVertexShader);
            setShaderFileName(QSGMaterialShader::FragmentStage, kSujianEdgeFragmentShader);
        }

        bool updateUniformData(RenderState &state, QSGMaterial *new_material,
                               QSGMaterial *old_material) override
        {
            Q_UNUSED(old_material);
            QByteArray *buffer = state.uniformData();
            if (buffer->size() < 112)
                buffer->resize(112);
            char *data = buffer->data();
            bool changed = false;

            if (state.isMatrixDirty()) {
                std::memcpy(data, state.combinedMatrix().constData(), 64);
                changed = true;
            }
            if (state.isOpacityDirty()) {
                const float opacity = state.opacity();
                std::memcpy(data + 64, &opacity, sizeof(float));
                changed = true;
            }

            // 自定义 uniform 每次都写：Qt 可能在多个批次/绘制通道里复用同一个
            // material 指针，但 uniform 缓冲区并不保证跨批次保留旧值。这里
            // 只有 4+2+1 个 float，成本远低于漏初始化导致的整层不可见。
            auto *material = static_cast<SujianEdgeMaterial *>(new_material);
            const float color[4] = { material->color.redF(),
                                     material->color.greenF(),
                                     material->color.blueF(),
                                     material->color.alphaF() };
            std::memcpy(data + 80, color, sizeof(color));
            const float viewport[2] = { material->viewport_x, material->viewport_y };
            std::memcpy(data + 96, viewport, sizeof(viewport));
            std::memcpy(data + 104, &material->stroke_half, sizeof(float));
            return true;
        }
    };

    QSGMaterialShader *SujianEdgeMaterial::createShader(QSGRendererInterface::RenderMode) const
    {
        return new SujianEdgeShader;
    }

    static const QSGGeometry::Attribute sujian_edge_attributes[] = {
        QSGGeometry::Attribute::create(0, 2, QSGGeometry::FloatType, true),
        QSGGeometry::Attribute::create(1, 2, QSGGeometry::FloatType),
        QSGGeometry::Attribute::create(2, 2, QSGGeometry::FloatType),
        QSGGeometry::Attribute::create(3, 1, QSGGeometry::FloatType),
    };
    static const QSGGeometry::AttributeSet sujian_edge_attribute_set = {
        4, 7 * int(sizeof(float)), sujian_edge_attributes
    };

    static QSGTransformNode *sujian_edge_transform_node(QSGNode *root)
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

    static QSGGeometryNode *sujian_edge_geometry_node(QSGTransformNode *transform, int index)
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

    static SujianEdgeMaterial *sujian_edge_material(QSGGeometryNode *node)
    {
        QSGMaterial *existing = node->material();
        if (existing && existing->type() == SujianEdgeMaterial().type())
            return static_cast<SujianEdgeMaterial *>(existing);
        auto *material = new SujianEdgeMaterial;
        node->setMaterial(material);
        node->setFlag(QSGNode::OwnsMaterial, true);
        return material;
    }

    static void sujian_apply_edge_material(QSGGeometryNode *node,
                                            int r, int g, int b, double alpha,
                                            double stroke_half,
                                            double viewport_x, double viewport_y)
    {
        SujianEdgeMaterial *material = sujian_edge_material(node);
        QColor color(r, g, b);
        color.setAlphaF(alpha);
        const bool uniforms_changed =
            material->color.rgba() != color.rgba()
            || material->stroke_half != float(stroke_half)
            || material->viewport_x != float(viewport_x)
            || material->viewport_y != float(viewport_y);
        if (uniforms_changed) {
            material->color = color;
            material->stroke_half = float(stroke_half);
            material->viewport_x = float(viewport_x);
            material->viewport_y = float(viewport_y);
            node->markDirty(QSGNode::DirtyMaterial);
        }
    }

    static void sujian_apply_edge_geometry(QSGGeometryNode *node,
                                           const float *vertices, int vertex_count,
                                           int r, int g, int b, double alpha,
                                           double stroke_half,
                                           double viewport_x, double viewport_y)
    {
        QSGGeometry *geometry = node->geometry();
        if (!geometry) {
            geometry = new QSGGeometry(sujian_edge_attribute_set, vertex_count);
            geometry->setDrawingMode(QSGGeometry::DrawTriangles);
            node->setGeometry(geometry);
            node->setFlag(QSGNode::OwnsGeometry, true);
        } else if (geometry->vertexCount() != vertex_count) {
            geometry->allocate(vertex_count);
        }
        if (vertex_count > 0 && vertices) {
            std::memcpy(geometry->vertexData(), vertices,
                        size_t(vertex_count) * size_t(sujian_edge_attribute_set.stride));
        }
        geometry->markVertexDataDirty();
        node->markDirty(QSGNode::DirtyGeometry);
        sujian_apply_edge_material(node, r, g, b, alpha, stroke_half,
                                   viewport_x, viewport_y);
    }

    // 只报告 qrc 资源存在；QShader 解析与 stage/变体校验由 build.rs 的
    // 官方 qsb -d 完成。QSGMaterialShader 没有公开的 GPU pipeline 查询接口。
    static qint64 sujian_edge_shader_state_bits()
    {
        qint64 bits = 0;
        if (QFile::exists(kSujianEdgeVertexShader))
            bits |= 1LL << 0;
        if (QFile::exists(kSujianEdgeFragmentShader))
            bits |= 1LL << 1;
        return bits;
    }

    // 诊断位布局：normal_vc[0..19] | selected_vc[20..39] | flags[40..]。
    static qint64 sujian_edge_debug_state(QSGNode *root)
    {
        QSGTransformNode *transform = nullptr;
        if (root && root->firstChild()
                && root->firstChild()->type() == QSGNode::TransformNodeType)
            transform = static_cast<QSGTransformNode *>(root->firstChild());
        QSGGeometryNode *normal = sujian_edge_geometry_node(transform, 0);
        QSGGeometryNode *selected = sujian_edge_geometry_node(transform, 1);
        const qint64 normal_vc = normal && normal->geometry()
                ? normal->geometry()->vertexCount() : 0;
        const qint64 selected_vc = selected && selected->geometry()
                ? selected->geometry()->vertexCount() : 0;
        qint64 flags = 0;
        if (normal && normal->geometry())
            flags |= 1;
        if (selected && selected->geometry())
            flags |= 2;
        if (normal && normal->material())
            flags |= 4;
        if (selected && selected->material())
            flags |= 8;
        return (normal_vc & 0xfffff) | ((selected_vc & 0xfffff) << 20)
                | (flags << 40);
    }

    static void sujian_starmap_edges_update(QSGNode *root,
                                            double translate_x, double translate_y,
                                            double zoom,
                                            bool geometry_dirty,
                                            const float *normal_vertices,
                                            int normal_vertex_count,
                                            const float *selected_vertices,
                                            int selected_vertex_count,
                                            int nr, int ng, int nb, double na,
                                            int sr, int sg, int sb, double sa,
                                            double normal_stroke_half,
                                            double selected_stroke_half,
                                            double viewport_x, double viewport_y)
    {
        QSGTransformNode *transform = sujian_edge_transform_node(root);
        if (!transform)
            return;

        QMatrix4x4 matrix;
        matrix.translate(float(translate_x), float(translate_y));
        matrix.scale(float(zoom));
        transform->setMatrix(matrix);
        transform->markDirty(QSGNode::DirtyMatrix);

        QSGGeometryNode *normal = sujian_edge_geometry_node(transform, 0);
        if (!normal) {
            normal = new QSGGeometryNode;
            normal->setFlag(QSGNode::OwnedByParent, true);
            transform->appendChildNode(normal);
        }
        QSGGeometryNode *selected = sujian_edge_geometry_node(transform, 1);
        if (!selected) {
            selected = new QSGGeometryNode;
            selected->setFlag(QSGNode::OwnedByParent, true);
            transform->appendChildNode(selected);
        }
        if (geometry_dirty || !normal->geometry() || !selected->geometry()) {
            sujian_apply_edge_geometry(normal, normal_vertices, normal_vertex_count,
                                       nr, ng, nb, na, normal_stroke_half,
                                       viewport_x, viewport_y);
            sujian_apply_edge_geometry(selected, selected_vertices,
                                       selected_vertex_count, sr, sg, sb, sa,
                                       selected_stroke_half, viewport_x, viewport_y);
        } else {
            // 相机帧只更新颜色/线宽 uniform，不触碰顶点或几何脏标记。
            sujian_apply_edge_material(normal, nr, ng, nb, na, normal_stroke_half,
                                       viewport_x, viewport_y);
            sujian_apply_edge_material(selected, sr, sg, sb, sa, selected_stroke_half,
                                       viewport_x, viewport_y);
        }
    }
}}
