#pragma once

#include <QtGui/QColor>
#include <QtGui/QImage>
#include <QtGui/QPainter>
#include <QtGui/QPainterPath>
#include <QtQuick/QQuickWindow>
#include <QtQuick/QSGImageNode>
#include <QtQuick/QSGTexture>
#include <cmath>
#include <memory>

// Qt's software adaptation supports image nodes rather than custom triangle
// nodes. Rasterize only the glyph's native exclusion rect, not the paragraph.
inline QSGImageNode* sujian_prepare_software_ink(
    QQuickWindow* window, const QRectF& rect, const QPointF& baseline,
    double glyphScale, double dpr, const float* vertices, int vertexCount,
    const QColor& color
) {
    const auto w = std::ceil(rect.width() * dpr);
    const auto h = std::ceil(rect.height() * dpr);
    // Bound a single temporary image even for unusual font metrics or scaling.
    if (!window || !(w >= 1 && h >= 1 && w <= 1024 && h <= 1024 && w * h <= 262144))
        return nullptr;

    QImage image(static_cast<int>(w), static_cast<int>(h), QImage::Format_ARGB32_Premultiplied);
    if (image.isNull())
        return nullptr;
    image.fill(Qt::transparent);

    // One fill of the adjacent, equally wound triangles leaves no antialiasing
    // seams and does not compound opacity inside a stroke.
    QPainterPath path;
    path.setFillRule(Qt::WindingFill);
    const auto point = [&](int i) {
        return QPointF(baseline.x() + vertices[2 * i] * glyphScale - rect.x(),
                       baseline.y() - vertices[2 * i + 1] * glyphScale - rect.y());
    };
    for (int i = 0; i + 2 < vertexCount; i += 3) {
        path.moveTo(point(i));
        path.lineTo(point(i + 1));
        path.lineTo(point(i + 2));
        path.closeSubpath();
    }
    {
        QPainter painter(&image);
        painter.setRenderHint(QPainter::Antialiasing);
        painter.scale(w / rect.width(), h / rect.height());
        painter.fillPath(path, color);
    }

    std::unique_ptr<QSGTexture> texture(window->createTextureFromImage(image));
    if (!texture)
        return nullptr;
    std::unique_ptr<QSGImageNode> node(window->createImageNode());
    if (!node)
        return nullptr;
    node->setOwnsTexture(true);
    node->setTexture(texture.release());
    node->setRect(rect);
    node->setFiltering(QSGTexture::Nearest);
    return node.release();
}
