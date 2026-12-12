// =============================================================================
// scene_graph/decoration_layer.rs — 文本装饰图层（child[4]）
// =============================================================================
//
// 错误/警告波浪线、高亮、手动链接与自动名分段落更新；顶点使用文档坐标，
// 段落偏移由可复用的段落变换承担，图层统一应用 translate(0, -scroll_y)。
// =============================================================================

use crate::sujian_editor_item::qt_text_node::AnimationClipRect;
use crate::sujian_editor_item::text_decorations::DecorationParagraphGeometry;
use cpp::cpp;

/// Update the text decoration layer (child[4]) with paragraph-grouped wave geometry.
/// Vertices and static holes use document coordinates. Paragraph offsets are applied
/// by reusable per-paragraph transforms; the decoration layer applies scroll_y.
pub(crate) fn update_text_decoration_scroll(
    root_raw: *mut std::ffi::c_void,
    item_ptr: *mut std::ffi::c_void,
    scroll_y: f64,
) {
    // SAFETY: root/item are Qt-owned scene graph pointers used on the render thread by
    // the caller; the helper only updates the decoration layer translation.
    cpp!(unsafe [
        root_raw as "QSGNode*",
        item_ptr as "QQuickItem*",
        scroll_y as "double"
    ] {
        auto *root = static_cast<QSGTransformNode*>(root_raw);
        if (!root || !item_ptr) return;
        ensure_editor_layers(root, item_ptr);
        set_text_decoration_scroll(root, scroll_y);
    })
}

pub(crate) fn update_text_decoration_layer(
    root_raw: *mut std::ffi::c_void,
    item_ptr: *mut std::ffi::c_void,
    paragraphs: &[DecorationParagraphGeometry],
    paragraph_y_offsets: &[(u64, f64)],
    static_holes: &[AnimationClipRect],
    scroll_y: f64,
) {
    let paragraph_ids: Vec<u64> = paragraphs.iter().map(|group| group.paragraph_id).collect();
    let mut error_lengths = Vec::with_capacity(paragraphs.len());
    let error_vertex_ptrs: Vec<*const f64> = paragraphs
        .iter()
        .map(|group| {
            if group.error_vertices.is_empty() {
                std::ptr::null()
            } else {
                group.error_vertices.as_ptr()
            }
        })
        .collect();
    let mut warning_lengths = Vec::with_capacity(paragraphs.len());
    let warning_vertex_ptrs: Vec<*const f64> = paragraphs
        .iter()
        .map(|group| {
            if group.warning_vertices.is_empty() {
                std::ptr::null()
            } else {
                group.warning_vertices.as_ptr()
            }
        })
        .collect();
    let highlight_vertex_ptrs: Vec<*const f64> = paragraphs
        .iter()
        .map(|group| {
            if group.highlight_vertices.is_empty() {
                std::ptr::null()
            } else {
                group.highlight_vertices.as_ptr()
            }
        })
        .collect();
    let manual_link_vertex_ptrs: Vec<*const f64> = paragraphs
        .iter()
        .map(|group| {
            if group.manual_link_vertices.is_empty() {
                std::ptr::null()
            } else {
                group.manual_link_vertices.as_ptr()
            }
        })
        .collect();
    let auto_name_vertex_ptrs: Vec<*const f64> = paragraphs
        .iter()
        .map(|group| {
            if group.auto_name_vertices.is_empty() {
                std::ptr::null()
            } else {
                group.auto_name_vertices.as_ptr()
            }
        })
        .collect();
    let mut highlight_lengths = Vec::with_capacity(paragraphs.len());
    let mut manual_link_lengths = Vec::with_capacity(paragraphs.len());
    let mut auto_name_lengths = Vec::with_capacity(paragraphs.len());
    for group in paragraphs {
        error_lengths.push(group.error_vertices.len());
        warning_lengths.push(group.warning_vertices.len());
        highlight_lengths.push(group.highlight_vertices.len());
        manual_link_lengths.push(group.manual_link_vertices.len());
        auto_name_lengths.push(group.auto_name_vertices.len());
    }

    let offset_ids: Vec<u64> = paragraph_y_offsets.iter().map(|(id, _)| *id).collect();
    let offset_values: Vec<f64> = paragraph_y_offsets
        .iter()
        .map(|(_, offset)| *offset)
        .collect();
    let mut hole_values = Vec::with_capacity(static_holes.len() * 4);
    for hole in static_holes {
        hole_values.extend_from_slice(&[hole.x, hole.y, hole.w, hole.h]);
    }

    let paragraph_ids_ptr = paragraph_ids.as_ptr();
    let error_lengths_ptr = error_lengths.as_ptr();
    let error_vertices_ptrs_ptr = error_vertex_ptrs.as_ptr();
    let warning_lengths_ptr = warning_lengths.as_ptr();
    let warning_vertices_ptrs_ptr = warning_vertex_ptrs.as_ptr();
    let highlight_lengths_ptr = highlight_lengths.as_ptr();
    let highlight_vertices_ptrs_ptr = highlight_vertex_ptrs.as_ptr();
    let manual_link_lengths_ptr = manual_link_lengths.as_ptr();
    let manual_link_vertices_ptrs_ptr = manual_link_vertex_ptrs.as_ptr();
    let auto_name_lengths_ptr = auto_name_lengths.as_ptr();
    let auto_name_vertices_ptrs_ptr = auto_name_vertex_ptrs.as_ptr();
    let offset_ids_ptr = offset_ids.as_ptr();
    let offset_values_ptr = offset_values.as_ptr();
    let hole_values_ptr = hole_values.as_ptr();
    let paragraph_count = paragraphs.len();
    let offset_count = paragraph_y_offsets.len();
    let hole_count = static_holes.len() as i32;

    // SAFETY: metadata pointers refer to Rust vectors kept alive for this call; each
    // vertex pointer refers to its corresponding paragraph slice, also alive for the
    // duration of the call. Qt consumes the pointers synchronously on the render thread.
    // root/item are Qt-owned scene graph pointers used on the render thread by the caller.
    cpp!(unsafe [
        root_raw as "QSGNode*",
        item_ptr as "QQuickItem*",
        paragraph_ids_ptr as "const quint64*",
        error_lengths_ptr as "const size_t*",
        error_vertices_ptrs_ptr as "const double *const*",
        warning_lengths_ptr as "const size_t*",
        warning_vertices_ptrs_ptr as "const double *const*",
        highlight_lengths_ptr as "const size_t*",
        highlight_vertices_ptrs_ptr as "const double *const*",
        manual_link_lengths_ptr as "const size_t*",
        manual_link_vertices_ptrs_ptr as "const double *const*",
        auto_name_lengths_ptr as "const size_t*",
        auto_name_vertices_ptrs_ptr as "const double *const*",
        offset_ids_ptr as "const quint64*",
        offset_values_ptr as "const double*",
        hole_values_ptr as "const double*",
        paragraph_count as "size_t",
        offset_count as "size_t",
        hole_count as "int",
        scroll_y as "double"
    ] {
        auto *root = static_cast<QSGTransformNode*>(root_raw);
        if (!root || !item_ptr) return;

        ensure_editor_layers(root, item_ptr);
        QSGTransformNode *decorationLayer = dynamic_cast<QSGTransformNode*>(
            child_at(root, LAYER_DECORATION)
        );
        if (!decorationLayer) return;
        set_text_decoration_scroll(root, scroll_y);

        const QColor errorColor(220, 38, 38);
        const QColor warningColor(245, 124, 0);
        const QColor highlightColor(245, 204, 92, 72);
        const QColor manualLinkColor(34, 125, 175);
        const QColor autoNameColor(126, 87, 194);
        const QColor *decorationColors[5] = {
            &errorColor, &warningColor, &highlightColor, &manualLinkColor, &autoNameColor
        };
        QSet<quint64> activeParagraphs;
        for (size_t i = 0; i < paragraph_count; i++) {
            const quint64 paragraphId = paragraph_ids_ptr[i];
            if (activeParagraphs.contains(paragraphId)) continue;

            const double *errorData = error_vertices_ptrs_ptr[i];
            const double *warningData = warning_vertices_ptrs_ptr[i];
            const double *highlightData = highlight_vertices_ptrs_ptr[i];
            const double *manualLinkData = manual_link_vertices_ptrs_ptr[i];
            const double *autoNameData = auto_name_vertices_ptrs_ptr[i];
            const size_t errorLength = error_lengths_ptr[i];
            const size_t warningLength = warning_lengths_ptr[i];
            const size_t highlightLength = highlight_lengths_ptr[i];
            const size_t manualLinkLength = manual_link_lengths_ptr[i];
            const size_t autoNameLength = auto_name_lengths_ptr[i];
            const double *decorationData[5] = {
                errorData, warningData, highlightData, manualLinkData, autoNameData
            };
            const size_t decorationLengths[5] = {
                errorLength, warningLength, highlightLength, manualLinkLength, autoNameLength
            };
            bool hasDecoration = false;
            for (int kind = 0; kind < 5; ++kind)
                hasDecoration = hasDecoration || decorationLengths[kind] != 0;
            if (!hasDecoration) continue;

            TextDecorationParagraphNode *paragraphNode = nullptr;
            for (int child = 0; child < decorationLayer->childCount(); child++) {
                auto *candidate = dynamic_cast<TextDecorationParagraphNode*>(
                    child_at(decorationLayer, child)
                );
                if (candidate && candidate->m_paragraph_id == paragraphId) {
                    paragraphNode = candidate;
                    break;
                }
            }

            const quint64 errorSignature = decoration_values_signature(errorData, errorLength);
            const quint64 warningSignature = decoration_values_signature(warningData, warningLength);
            const quint64 errorHoleSignature = decoration_holes_signature(
                errorData, errorLength, hole_values_ptr, hole_count
            );
            const quint64 warningHoleSignature = decoration_holes_signature(
                warningData, warningLength, hole_values_ptr, hole_count
            );
            const quint64 highlightSignature = decoration_values_signature(highlightData, highlightLength);
            const quint64 manualLinkSignature = decoration_values_signature(manualLinkData, manualLinkLength);
            const quint64 autoNameSignature = decoration_values_signature(autoNameData, autoNameLength);
            const quint64 highlightHoleSignature = decoration_holes_signature(
                highlightData, highlightLength, hole_values_ptr, hole_count
            );
            const quint64 manualLinkHoleSignature = decoration_holes_signature(
                manualLinkData, manualLinkLength, hole_values_ptr, hole_count
            );
            const quint64 autoNameHoleSignature = decoration_holes_signature(
                autoNameData, autoNameLength, hole_values_ptr, hole_count
            );
            const quint64 decorationSignatures[5] = {
                errorSignature, warningSignature, highlightSignature,
                manualLinkSignature, autoNameSignature
            };
            const quint64 decorationHoleSignatures[5] = {
                errorHoleSignature, warningHoleSignature, highlightHoleSignature,
                manualLinkHoleSignature, autoNameHoleSignature
            };
            const bool hasGeometryNodes = paragraphNode
                && dynamic_cast<QSGGeometryNode*>(child_at(paragraphNode, 0))
                && dynamic_cast<QSGGeometryNode*>(child_at(paragraphNode, 1))
                && dynamic_cast<QSGGeometryNode*>(child_at(paragraphNode, 2))
                && dynamic_cast<QSGGeometryNode*>(child_at(paragraphNode, 3))
                && dynamic_cast<QSGGeometryNode*>(child_at(paragraphNode, 4));
            bool geometryUnchanged = hasGeometryNodes && paragraphNode->m_has_geometry_signatures;
            if (geometryUnchanged) {
                for (int kind = 0; kind < 5; ++kind) {
                    if (paragraphNode->m_signatures[kind] != decorationSignatures[kind]
                            || paragraphNode->m_hole_signatures[kind] != decorationHoleSignatures[kind]) {
                        geometryUnchanged = false;
                        break;
                    }
                }
            }

            if (!paragraphNode) {
                paragraphNode = new TextDecorationParagraphNode(paragraphId);
                decorationLayer->appendChildNode(paragraphNode);
            }

            double paragraphOffset = 0.0;
            for (size_t offset = 0; offset < offset_count; offset++) {
                if (offset_ids_ptr[offset] == paragraphId) {
                    paragraphOffset = offset_values_ptr[offset];
                    break;
                }
            }
            QMatrix4x4 paragraphMatrix;
            paragraphMatrix.translate(0, static_cast<qreal>(paragraphOffset));
            if (paragraphNode->matrix() != paragraphMatrix) {
                paragraphNode->setMatrix(paragraphMatrix);
                paragraphNode->markDirty(QSGNode::DirtyMatrix);
            }

            if (geometryUnchanged) {
                activeParagraphs.insert(paragraphId);
                continue;
            }

            // Static geometry is passed directly to QSG when no hole overlaps it.
            // Only the paragraphs and individual triangles touched by animation
            // holes pay for polygon clipping and temporary geometry storage.
            std::vector<double> clippedGeometry[5];
            const double *geometryData[5] = {
                errorData, warningData, highlightData, manualLinkData, autoNameData
            };
            size_t geometryLengths[5] = {
                errorLength, warningLength, highlightLength, manualLinkLength, autoNameLength
            };
            for (int kind = 0; kind < 5; ++kind) {
                if (decorationHoleSignatures[kind] == 0) continue;
                clippedGeometry[kind] = clip_decoration_triangles(
                    geometryData[kind], geometryLengths[kind], hole_values_ptr, hole_count
                );
                geometryData[kind] = clippedGeometry[kind].empty()
                    ? nullptr : clippedGeometry[kind].data();
                geometryLengths[kind] = clippedGeometry[kind].size();
            }

            QSGGeometryNode *decorationNodes[5];
            for (int kind = 0; kind < 5; ++kind) {
                decorationNodes[kind] = text_decoration_node_at_or_create(
                    paragraphNode, kind, *decorationColors[kind]
                );
            }
            while (paragraphNode->childCount() > 5) {
                QSGNode *extra = paragraphNode->lastChild();
                paragraphNode->removeChildNode(extra);
                delete extra;
            }
            for (int kind = 0; kind < 5; ++kind) {
                update_text_decoration_geometry(
                    decorationNodes[kind], geometryData[kind], geometryLengths[kind]
                );
                paragraphNode->m_signatures[kind] = decorationSignatures[kind];
                paragraphNode->m_hole_signatures[kind] = decorationHoleSignatures[kind];
            }
            paragraphNode->m_has_geometry_signatures = true;
            activeParagraphs.insert(paragraphId);
        }

        for (int child = decorationLayer->childCount() - 1; child >= 0; child--) {
            QSGNode *node = child_at(decorationLayer, child);
            auto *paragraphNode = dynamic_cast<TextDecorationParagraphNode*>(node);
            if (!paragraphNode || !activeParagraphs.contains(paragraphNode->m_paragraph_id)) {
                decorationLayer->removeChildNode(node);
                delete node;
            }
        }
    })
}
