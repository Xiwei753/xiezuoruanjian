#pragma once

#include <QtCore/QRectF>
#include <QtQuick/QQuickWindow>
#include <QtQuick/QSGImageNode>
#include <QtQuick/QSGTexture>

// A live software scene graph observes NodeAdded synchronously and reads the
// image node's texture. Return a configured, detached node for the caller to
// publish. If creation fails, ownership of the texture stays with the caller.
inline QSGImageNode *sujian_create_initialized_image_node(
    QQuickWindow *window, QSGTexture *texture, const QRectF &rect,
    const QRectF &source, QSGTexture::Filtering filtering, bool ownsTexture)
{
    auto *node = window->createImageNode();
    if (!node)
        return nullptr;
    node->setOwnsTexture(ownsTexture);
    node->setTexture(texture);
    node->setRect(rect);
    node->setSourceRect(source);
    node->setFiltering(filtering);
    return node;
}
