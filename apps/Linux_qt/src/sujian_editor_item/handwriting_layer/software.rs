//! Software scene-graph ownership for the current handwritten glyphs.

use super::{QString, ResolvedGlyph};
use cpp::cpp;

cpp! {{
    #include <QtQuick/QQuickItem>
    #include "handwriting_software.hpp"
    #include <new>

    extern QSGNode* sujian_handwriting_scene_layer(QSGNode* root);
}}

pub(crate) fn uses_software_backend(item: *mut std::ffi::c_void) -> bool {
    // SAFETY: the caller is updating this live item's scene graph.
    cpp!(unsafe [item as "QQuickItem*"] -> bool as "bool" {
        const auto* window = item->window();
        return window && window->rendererInterface()->graphicsApi() == QSGRendererInterface::Software;
    })
}

/// Detached render-thread layer. A static glyph may only be masked once its
/// replacement image node exists; a rejected static update drops this layer.
pub(crate) struct PreparedSoftwareInk {
    node: Option<std::ptr::NonNull<std::ffi::c_void>>,
    clips: Vec<[f64; 4]>,
}

impl PreparedSoftwareInk {
    pub(crate) fn prepare(
        item: *mut std::ffi::c_void,
        glyphs: &[ResolvedGlyph],
        color: &str,
        scroll_y: f64,
        dpr: f64,
    ) -> Self {
        let mut frame = Self {
            node: None,
            clips: Vec::new(),
        };
        if glyphs.is_empty() {
            return frame;
        }
        // SAFETY: this new detached node is exclusively owned by frame.
        frame.node =
            std::ptr::NonNull::new(cpp!(unsafe [] -> *mut std::ffi::c_void as "QSGNode*" {
                return new (std::nothrow) QSGNode;
            }));
        let Some(layer) = frame.node else {
            return frame;
        };
        let layer = layer.as_ptr();
        let color = QString::from(color);
        for glyph in glyphs {
            let [x, y, w, h] = glyph.rect;
            let [ox, oy] = glyph.origin;
            let scale = glyph.scale;
            let vertices = glyph.vertices.as_ptr();
            let count = (glyph.vertices.len() / 2) as i32;
            // SAFETY: the item and detached layer are live on the render
            // thread; vertices are borrowed synchronously for this glyph.
            let ready = cpp!(unsafe [
                layer as "QSGNode*", item as "QQuickItem*", x as "double", y as "double",
                w as "double", h as "double", ox as "double", oy as "double",
                scale as "double", scroll_y as "double", dpr as "double",
                vertices as "const float*", count as "int", color as "QString"
            ] -> bool as "bool" {
                auto* node = sujian_prepare_software_ink(item->window(),
                    QRectF(x, y - scroll_y, w, h), QPointF(ox, oy - scroll_y),
                    scale, dpr, vertices, count, QColor(color));
                if (!node) return false;
                layer->appendChildNode(node);
                return true;
            });
            if ready {
                frame.clips.push(glyph.rect);
            }
        }
        frame
    }

    pub(crate) fn clips(&self) -> &[[f64; 4]] {
        &self.clips
    }

    pub(crate) fn commit(mut self, root: *mut std::ffi::c_void) {
        let node = self
            .node
            .take()
            .map_or(std::ptr::null_mut(), |ptr| ptr.as_ptr());
        // SAFETY: root is live on the render thread and takes ownership of
        // the detached subtree; child image nodes own their textures.
        cpp!(unsafe [root as "QSGNode*", node as "QSGNode*"] {
            auto* layer = sujian_handwriting_scene_layer(root);
            while (auto* previous = layer->firstChild()) {
                layer->removeChildNode(previous);
                delete previous;
            }
            if (node) layer->appendChildNode(node);
        });
    }
}

impl Drop for PreparedSoftwareInk {
    fn drop(&mut self) {
        if let Some(ptr) = self.node.take() {
            let node = ptr.as_ptr();
            // SAFETY: a detached, uncommitted tree has not been given to Qt.
            cpp!(unsafe [node as "QSGNode*"] { delete node; });
        }
    }
}
