//! Typography-only animation of committed scalars from an imported SJHW face.

use super::*;

mod software;
pub(crate) use software::{uses_software_backend, PreparedSoftwareInk};
use std::{ops::Range, sync::Arc, time::Instant};
use writer_core::handwriting_font::{Glyph, HandwritingFont, Point};

cpp! {{
    #include <QFile>
    #include <QFontDatabase>
}}

const MAX_ACTIVE: usize = 32;

#[derive(Default)]
pub(crate) struct HandwritingLayer {
    font: Option<HandwritingFont>,
    face_table_hash: [u8; 32],
    enabled: bool,
    duration_ms: u32,
    tasks: Vec<Task>,
    replay_progress: Option<f64>,
}

struct Task {
    bytes: Range<usize>,
    started: Option<Instant>,
    glyph: Arc<Glyph>,
}

pub(crate) struct FrameGlyph {
    pub bytes: Range<usize>,
    pub line: VisualLine,
    pub vertices: Vec<f32>,
}

pub(crate) struct HandwritingFrame {
    pub hash: [u8; 32],
    pub upm: u16,
    pub glyphs: Vec<FrameGlyph>,
}

impl HandwritingLayer {
    pub fn enabled(&self) -> bool {
        self.enabled && self.font.is_some()
    }

    pub fn clear(&mut self) {
        self.tasks.clear();
        self.replay_progress = None;
    }

    fn start_replay(&mut self, start: usize, text: &str, erase: bool) -> bool {
        self.clear();
        if !self.enabled() {
            return false;
        }
        let Some(font) = self.font.as_ref() else {
            return false;
        };
        for (offset, ch) in text.char_indices().take(MAX_ACTIVE) {
            if let Ok(Some(glyph)) = font.glyph(ch) {
                let from = start + offset;
                self.tasks.push(Task {
                    bytes: from..from + ch.len_utf8(),
                    started: None,
                    glyph,
                });
            }
        }
        if self.tasks.is_empty() {
            return false;
        }
        self.replay_progress = Some(if erase { 1.0 } else { 0.0 });
        true
    }

    pub fn edit(
        &mut self,
        cause: EditorTransactionCause,
        result: &writer_core::editor::EditorEditResult,
    ) {
        for patch in &result.display_patches {
            let start = patch.replace_byte_range.start().value();
            let end = patch.replace_byte_range.end().value();
            let added = patch.inserted_text.len();
            self.tasks.retain_mut(|job| {
                if job.bytes.end <= start {
                    return true;
                }
                if job.bytes.start >= end {
                    job.bytes.start = job.bytes.start - (end - start) + added;
                    job.bytes.end = job.bytes.end - (end - start) + added;
                    return true;
                }
                false
            });
        }
        if !matches!(
            cause,
            EditorTransactionCause::Typing | EditorTransactionCause::TypingCommit
        ) || !self.enabled()
        {
            return;
        }
        let Some(font) = self.font.as_ref() else {
            return;
        };
        for patch in &result.display_patches {
            // Use final revision coordinates, including multi-patch IME replacements.
            let start = patch.inserted_byte_range.start().value();
            for (offset, ch) in patch.inserted_text.char_indices().take(MAX_ACTIVE) {
                if let Ok(Some(glyph)) = font.glyph(ch) {
                    let a = start + offset;
                    self.tasks.push(Task {
                        bytes: a..a + ch.len_utf8(),
                        started: None,
                        glyph,
                    });
                }
            }
        }
        if self.tasks.len() > MAX_ACTIVE {
            self.tasks.drain(..self.tasks.len() - MAX_ACTIVE);
        }
    }

    pub fn frame(
        &mut self,
        now: Instant,
        snapshot: Option<&LayoutSnapshot>,
        viewport: Range<f64>,
    ) -> Option<HandwritingFrame> {
        if self.tasks.is_empty() || !self.enabled() {
            return None;
        }
        let snapshot = snapshot?;
        let mut glyphs = Vec::with_capacity(self.tasks.len());
        let lines = snapshot.resolve_viewport_lines(viewport.start, viewport.end - viewport.start);
        // Review playback supplies its own clock; the live editor keeps its existing timer.
        let replay_progress = self.replay_progress;
        let duration_ms = self.duration_ms;
        self.tasks.retain_mut(|task| {
            let first = lines.partition_point(|line| line.byte_end <= task.bytes.start);
            let Some(line) = lines.get(first).filter(|line| {
                line.byte_start <= task.bytes.start
                    && task.bytes.end <= line.byte_end
                    && line.y < viewport.end
                    && line.y + line.height > viewport.start
            }) else {
                return replay_progress.is_some();
            };
            // Start on the first frame with valid canonical shaping, not in the edit
            // callback: a slow layout must not eat the complete animation.
            let fraction = replay_progress.unwrap_or_else(|| {
                let start = *task.started.get_or_insert(now);
                now.saturating_duration_since(start).as_secs_f64() * 1000.0 / f64::from(duration_ms)
            });
            if fraction >= 1.0 {
                // An erasure starts with the exact native glyph, then runs the same timeline backwards.
                return replay_progress.is_some();
            }
            let contours = task.glyph.outline_at(fraction * task.glyph.duration_ms);
            // Too complex for a single preview frame: leave the canonical glyph alone.
            let Some(vertices) = triangulate(&contours) else {
                // The tail of a detailed glyph may be dense; a reverse replay
                // must be allowed to re-enter its simpler, drawable prefix.
                return replay_progress.is_some();
            };
            glyphs.push(FrameGlyph {
                bytes: task.bytes.clone(),
                line: line.clone(),
                vertices,
            });
            true
        });
        (!glyphs.is_empty()).then(|| HandwritingFrame {
            hash: self.face_table_hash,
            upm: self.font.as_ref().unwrap().units_per_em(),
            glyphs,
        })
    }

    pub fn has_tasks(&self) -> bool {
        !self.tasks.is_empty()
    }

    pub fn needs_timed_frame(&self) -> bool {
        self.replay_progress.is_none() && self.has_tasks()
    }
}

use cpp::cpp;
cpp! {{
    #include <QtCore/QCryptographicHash>
    #include <QtCore/QUrl>
    #include <QtQml/qqml.h>
    #include <QtGui/QRawFont>
    #include <QtGui/QGlyphRun>
    #include <QtGui/QTextLayout>
    #include <QtCore/QTextBoundaryFinder>
    #include <QtQuick/QQuickItem>
    #include <QtQuick/QQuickWindow>
    #include <QtQuick/QSGRendererInterface>
    #include <QtQuick/QSGTransformNode>
    #include <QtQuick/QSGGeometryNode>
    #include <QtQuick/QSGFlatColorMaterial>
    #include <algorithm>
    #include <cmath>
    #include <vector>

    extern QSGNode* sujian_handwriting_scene_layer(QSGNode* root);
    extern QTextLayout* get_paragraph_layout_checked(uint64_t gen, int slot, uint64_t epoch);

    static bool locate_handwriting_glyph(
        uint64_t gen, int slot, uint64_t epoch, int lineIndex, int qstart, int length,
        const unsigned char* headHash, int upm, double offsetX, double offsetY,
        double rowX, double rowY, double rowWidth, double rowHeight, double dpr,
        double* placement
    ) {
        QTextLayout* layout = get_paragraph_layout_checked(gen, slot, epoch);
        if (!layout || lineIndex < 0 || lineIndex >= layout->lineCount()) return false;
        const QTextLine line = layout->lineAt(lineIndex);
        const QString text = layout->text();
        QTextBoundaryFinder graphemes(QTextBoundaryFinder::Grapheme, text);
        graphemes.setPosition(qstart);
        if (!graphemes.isAtBoundary() || graphemes.toNextBoundary() != qstart + length)
            return false;

        const auto flags = QTextLayout::RetrieveGlyphIndexes |
                           QTextLayout::RetrieveGlyphPositions;
        // Query the actual UTF-16 range before examining neighbours. A full
        // line's string indexes can repeat the start of a mixed-font item.
        const auto selected = line.glyphRuns(qstart, length, flags);
        if (selected.size() != 1) return false;
        const auto& run = selected.front();
        const auto indexes = run.glyphIndexes();
        const auto positions = run.positions();
        if (indexes.size() != 1 || positions.size() != 1 ||
            run.flags().testFlag(QGlyphRun::SplitLigature) ||
            run.flags().testFlag(QGlyphRun::Underline) ||
            run.flags().testFlag(QGlyphRun::StrikeOut) ||
            run.flags().testFlag(QGlyphRun::Overline))
            return false;
        const QRawFont raw = run.rawFont();
        const auto expected = raw.glyphIndexesForString(text.mid(qstart, length));
        if (expected.size() != 1 || !expected[0] || expected[0] != indexes[0] ||
            raw.unitsPerEm() != upm)
            return false;
        const QByteArray head = raw.fontTable("head");
        const QByteArray digest = QCryptographicHash::hash(head, QCryptographicHash::Sha256);
        if (head.isEmpty() || std::memcmp(digest.constData(), headHash, 32) != 0)
            return false;

        const QPointF offset(offsetX, offsetY);
        const QPointF origin = positions[0] + offset;
        const double scale = raw.pixelSize() / upm;
        const QRectF ink = raw.boundingRect(indexes[0]).translated(origin);
        if (ink.isEmpty() || scale <= 0) return false;

        bool matchedNativeGlyph = false;
        std::vector<QRectF> otherInk;
        for (const auto& native : line.glyphRuns(-1, -1, flags)) {
            const auto nativeIndexes = native.glyphIndexes();
            const auto nativePositions = native.positions();
            if (nativeIndexes.size() != nativePositions.size()) return false;
            const auto nativeFont = native.rawFont();
            for (qsizetype i = 0; i < nativeIndexes.size(); ++i) {
                const QPointF at = nativePositions[i] + offset;
                if (!matchedNativeGlyph && nativeFont == raw && nativeIndexes[i] == indexes[0] &&
                    std::abs(at.x() - origin.x()) < 0.01 && std::abs(at.y() - origin.y()) < 0.01) {
                    matchedNativeGlyph = true;
                } else {
                    otherInk.push_back(nativeFont.boundingRect(nativeIndexes[i]).translated(at));
                }
            }
        }
        if (!matchedNativeGlyph) return false;

        // QSG glyph antialiasing may extend past the raw bounds. Snap a padded
        // hole to device pixels, and never cover an adjacent glyph's ink.
        const double pad = 1.0 / std::max(dpr, 1.0);
        const QRectF hole(QPointF(std::floor(ink.left() / pad) * pad - pad,
                                  std::floor(ink.top() / pad) * pad - pad),
                          QPointF(std::ceil(ink.right() / pad) * pad + pad,
                                  std::ceil(ink.bottom() / pad) * pad + pad));
        if (!QRectF(rowX, rowY, rowWidth, rowHeight).contains(hole)) return false;
        for (const auto& other : otherInk) {
            if (!other.isEmpty() && hole.intersects(other.adjusted(-pad, -pad, pad, pad)))
                return false;
        }
        placement[0] = origin.x(); placement[1] = origin.y(); placement[2] = scale;
        placement[3] = hole.x(); placement[4] = hole.y();
        placement[5] = hole.width(); placement[6] = hole.height();
        return true;
    }

    #include <cstring>
}}

impl SujianEditorItem {
    pub(crate) fn proof_ink_available(&self) -> bool {
        self.handwriting.enabled()
    }

    pub(crate) fn begin_proof_ink(
        &mut self,
        byte_offset: u32,
        edited: QString,
        erase: bool,
    ) -> bool {
        let edited = edited.to_string();
        let offset = byte_offset as usize;
        // 长编辑（输入法整句上屏、整段替换/删除）也要有回放动画：`start_replay`
        // 只给前 MAX_ACTIVE 个字形建立任务，其余字符留在已重新排版的正文里静态
        // 显示，整步仍按一次编辑播放。这里只拒绝空文本和落点对不上的提示，
        // 不再按长度整步丢弃。
        if edited.is_empty()
            || !self
                .pipeline
                .committed_text()
                .get(offset..)
                .is_some_and(|rest| rest.starts_with(&edited))
        {
            return false;
        }
        let started = self.handwriting.start_replay(offset, &edited, erase);
        if started {
            self.request_frame_update();
        }
        started
    }

    pub(crate) fn set_proof_ink_progress(&mut self, progress: f64) {
        if self.handwriting.replay_progress.is_some() && progress.is_finite() {
            self.handwriting.replay_progress = Some(progress.clamp(0.0, 1.0));
            self.request_frame_update();
        }
    }

    pub(crate) fn clear_proof_ink(&mut self) {
        if self.handwriting.replay_progress.is_some() {
            self.handwriting.clear();
            self.request_frame_update();
        }
    }

    pub(crate) fn configure_handwriting_font(
        &mut self,
        source: QString,
        enabled: bool,
        duration: u32,
    ) {
        let font_changed = self.handwriting_source != source;
        if font_changed {
            self.handwriting_source = source.clone();
            self.handwriting.font = None;
            let local = cpp!(unsafe [source as "QString"] -> QString as "QString" {
                return QUrl(source).toLocalFile();
            });
            let local_name = local.to_string();
            if !local_name.is_empty() {
                if let Ok(bytes) = std::fs::read(&local_name) {
                    if let Ok(Some(font)) = HandwritingFont::parse(bytes) {
                        let hash = self.handwriting.face_table_hash.as_mut_ptr();
                        let ok = cpp!(unsafe [local as "QString", hash as "unsigned char*"] -> bool as "bool" {
                            const QRawFont font(local, 16.0);
                            // head.checkSumAdjustment identifies the exported sfnt (all tables)
                            // without reopening a potentially large SJHW table each frame.
                            const QByteArray table = font.fontTable("head");
                            if (table.isEmpty()) return false;
                            const QByteArray digest = QCryptographicHash::hash(table, QCryptographicHash::Sha256);
                            std::memcpy(hash, digest.constData(), 32);
                            return true;
                        });
                        if ok {
                            self.handwriting.font = Some(font);
                        }
                    }
                }
            }
        }
        self.handwriting.enabled = enabled;
        self.handwriting.duration_ms = duration.clamp(70, 1200);
        self.handwriting.clear();
        self.clear_active_text_animations();
        if font_changed {
            // The family string can be identical after reimport, while its outlines changed.
            self.layout_property_changed();
        }
    }
}

#[derive(Clone, Copy)]
struct Edge {
    low: Point,
    high: Point,
    winding: i32,
}
impl Edge {
    fn x(self, y: f64) -> f64 {
        self.low.x + (self.high.x - self.low.x) * ((y - self.low.y) / (self.high.y - self.low.y))
    }
}

// Split into horizontal slabs at vertices and proper crossings. Edge order is
// constant within each slab, so nonzero winding gives exact trapezoids even
// for ink overlap and holes. No texture or alternate text layout is involved.
fn triangulate(contours: &[Vec<Point>]) -> Option<Vec<f32>> {
    const LIMIT: usize = 768;
    if contours.iter().map(Vec::len).sum::<usize>() > LIMIT {
        return None;
    }
    let mut edges = Vec::new();
    let mut levels = Vec::new();
    for contour in contours {
        for (&a, &b) in contour.iter().zip(contour.iter().cycle().skip(1)) {
            if a.y == b.y {
                continue;
            }
            let (low, high, winding) = if a.y < b.y { (a, b, 1) } else { (b, a, -1) };
            edges.push(Edge { low, high, winding });
            levels.extend([low.y, high.y]);
        }
    }
    for (i, a) in edges.iter().enumerate() {
        for b in &edges[..i] {
            let low = a.low.y.max(b.low.y);
            let high = a.high.y.min(b.high.y);
            if low >= high {
                continue;
            }
            let l = a.x(low) - b.x(low);
            let h = a.x(high) - b.x(high);
            if l * h < 0.0 {
                levels.push(low + (high - low) * l / (l - h));
                if levels.len() > LIMIT * 6 {
                    return None;
                }
            }
        }
    }
    levels.sort_unstable_by(f64::total_cmp);
    levels.dedup_by(|a, b| (*a - *b).abs() < 0.00001);
    let mut out = Vec::new();
    let mut slice = Vec::new();
    for slab in levels.windows(2) {
        let (lo, hi) = (slab[0], slab[1]);
        let mid = (lo + hi) * 0.5;
        slice.clear();
        slice.extend(
            edges
                .iter()
                .copied()
                .filter(|edge| edge.low.y < mid && mid < edge.high.y),
        );
        slice.sort_unstable_by(|a, b| a.x(mid).total_cmp(&b.x(mid)));
        let mut winding = 0;
        let mut left = None;
        for right in slice.iter().copied() {
            let was = winding;
            winding += right.winding;
            if was == 0 {
                left = Some(right);
            } else if winding == 0 {
                let l = left.take().unwrap();
                let (x0, x1, x2, x3) = (l.x(lo), right.x(lo), l.x(hi), right.x(hi));
                out.extend([x0, lo, x1, lo, x2, hi, x2, hi, x1, lo, x3, hi].map(|x| x as f32));
                if out.len() > LIMIT * 96 {
                    return None;
                }
            }
        }
    }
    Some(out)
}

pub(crate) struct ResolvedGlyph {
    pub rect: [f64; 4],
    pub origin: [f64; 2],
    pub scale: f64,
    pub vertices: Vec<f32>,
}

pub(crate) fn locate(
    glyph: &FrameGlyph,
    snapshot: &LayoutSnapshot,
    line: &VisualLine,
    paragraph_y: f64,
    hash: &[u8; 32],
    upm: u16,
    dpr: f64,
) -> Option<ResolvedGlyph> {
    let a = glyph.bytes.start.checked_sub(line.para_start)?;
    let b = glyph.bytes.end.checked_sub(line.para_start)?;
    let start = i32::try_from(line.para_text.get(..a)?.encode_utf16().count()).ok()?;
    let length = i32::try_from(line.para_text.get(a..b)?.encode_utf16().count()).ok()?;
    let gen = snapshot.layout_generation;
    let slot = line.cache_slot;
    let epoch = line.layout_epoch;
    let qline = line.qtextline_idx;
    let hash = hash.as_ptr();
    let upm = i32::from(upm);
    let padding = f64::from(snapshot.padding);
    let width = snapshot.width - padding * 2.0;
    let y = line.y;
    let h = line.height;
    let mut placement = [0.0; 7];
    let dest = placement.as_mut_ptr();
    // SAFETY: checked cache identifiers and borrowed, correctly sized arrays.
    let ok = cpp!(unsafe [
        gen as "uint64_t", slot as "int", epoch as "uint64_t", qline as "int",
        start as "int", length as "int", hash as "const unsigned char*", upm as "int",
        padding as "double", paragraph_y as "double", width as "double",
        y as "double", h as "double", dpr as "double", dest as "double*"
    ] -> bool as "bool" {
        return locate_handwriting_glyph(gen, slot, epoch, qline, start, length,
            hash, upm, padding, paragraph_y, padding, y, width, h, dpr, dest);
    });
    ok.then(|| ResolvedGlyph {
        origin: [placement[0], placement[1]],
        scale: placement[2],
        rect: [placement[3], placement[4], placement[5], placement[6]],
        vertices: glyph.vertices.clone(),
    })
}

pub(crate) fn render(
    root: *mut std::ffi::c_void,
    glyphs: &[ResolvedGlyph],
    color: &str,
    scroll_y: f64,
) {
    let mut vertices = Vec::new();
    for glyph in glyphs {
        vertices.extend(glyph.vertices.as_chunks::<2>().0.iter().flat_map(|p| {
            [
                (glyph.origin[0] + f64::from(p[0]) * glyph.scale) as f32,
                (glyph.origin[1] - f64::from(p[1]) * glyph.scale - scroll_y) as f32,
            ]
        }));
    }
    let ptr = vertices.as_ptr();
    let count = vertices.len() as i32 / 2;
    let color = QString::from(color);
    cpp!(unsafe [root as "QSGNode*", ptr as "const float*", count as "int", color as "QString"] {
        // Match the native scene graph layer order (between legacy animation and selection).
        auto* layer = sujian_handwriting_scene_layer(root);
        auto* node = static_cast<QSGGeometryNode*>(layer->firstChild());
        if (count == 0) {
            if (node) {
                layer->removeChildNode(node);
                delete node;
            }
            return;
        }
        if (!node) {
            node = new QSGGeometryNode;
            auto* geom = new QSGGeometry(QSGGeometry::defaultAttributes_Point2D(), 0);
            geom->setDrawingMode(QSGGeometry::DrawTriangles);
            geom->setVertexDataPattern(QSGGeometry::DynamicPattern);
            node->setGeometry(geom);
            node->setFlag(QSGNode::OwnsGeometry);
            node->setMaterial(new QSGFlatColorMaterial);
            node->setFlag(QSGNode::OwnsMaterial);
            layer->appendChildNode(node);
        }
        auto* geom = node->geometry();
        geom->allocate(count);
        auto* dst = geom->vertexDataAsPoint2D();
        for (int i = 0; i < count; ++i)
            dst[i].set(ptr[i * 2], ptr[i * 2 + 1]);
        geom->markVertexDataDirty();
        static_cast<QSGFlatColorMaterial*>(node->material())->setColor(QColor(color));
        node->markDirty(QSGNode::DirtyGeometry | QSGNode::DirtyMaterial);
    });
}

// FontLoader keeps URL-keyed registrations for the life of the QML engine.
#[derive(QObject, Default)]
struct ImportedWritingFont {
    base: qt_base_class!(trait QObject),
    // Qt IDs start at zero.
    id: Option<i32>,
    select: qt_method!(fn(&mut self, source: QString) -> QString),
}

impl ImportedWritingFont {
    fn select(&mut self, source: QString) -> QString {
        let mut current = self.id.unwrap_or(-1);
        let id = &mut current as *mut i32;
        let name = cpp!(unsafe [source as "QString", id as "int*"] -> QString as "QString" {
            if (source.isEmpty()) {
                if (*id >= 0)
                    QFontDatabase::removeApplicationFont(*id);
                *id = -1;
                return {};
            }
            QFile file(QUrl(source).toLocalFile());
            if (!file.open(QIODevice::ReadOnly))
                return {};
            const int replacement = QFontDatabase::addApplicationFontFromData(file.readAll());
            if (replacement < 0)
                return {};
            const auto families = QFontDatabase::applicationFontFamilies(replacement);
            if (families.isEmpty()) {
                QFontDatabase::removeApplicationFont(replacement);
                return {};
            }
            // Keep the old font if registration fails. A successful swap leaves
            // only the newest imported face in Qt's font database.
            if (*id >= 0)
                QFontDatabase::removeApplicationFont(*id);
            *id = replacement;
            return families.constFirst();
        });
        self.id = (current >= 0).then_some(current);
        name
    }
}

impl Drop for ImportedWritingFont {
    fn drop(&mut self) {
        if let Some(id) = self.id {
            cpp!(unsafe [id as "int"] { QFontDatabase::removeApplicationFont(id); });
        }
    }
}

pub fn register_preferences() {
    qmetaobject::qml_register_type::<ImportedWritingFont>(c"Sujian", 1, 0, c"ImportedWritingFont");

    cpp!(unsafe [] {
        qmlRegisterSingletonType(QUrl(QStringLiteral("qrc:/HandwritingPreferences.qml")),
                                 "Sujian", 1, 0, "HandwritingPreferences");
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(left: f64, bottom: f64, size: f64) -> Vec<Point> {
        [
            (left, bottom),
            (left + size, bottom),
            (left + size, bottom + size),
            (left, bottom + size),
        ]
        .map(|(x, y)| Point { x, y })
        .to_vec()
    }

    fn area(mesh: &[f32]) -> f32 {
        mesh.chunks_exact(6)
            .map(|p| ((p[2] - p[0]) * (p[5] - p[1]) - (p[3] - p[1]) * (p[4] - p[0])).abs() / 2.0)
            .sum()
    }

    #[test]
    fn tessellation_keeps_holes_and_does_not_overdraw_overlapping_strokes() {
        let outer = square(0.0, 0.0, 8.0);
        let mut hole = square(2.0, 2.0, 4.0);
        hole.reverse();
        assert_eq!(area(&triangulate(&[outer.clone(), hole]).unwrap()), 48.0);
        assert_eq!(
            area(&triangulate(&[outer, square(4.0, 0.0, 8.0)]).unwrap()),
            96.0
        );
    }
}
