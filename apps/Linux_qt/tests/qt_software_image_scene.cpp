// A retained Qt software scene already rendered an empty item. On the next
// frame, publish initialized image nodes like the editor animation and caret.
#include "../src/editor/scene_graph/initialized_image_node.hpp"
#include <QtCore/QEventLoop>
#include <QtCore/QTimer>
#include <QtGui/QGuiApplication>
#include <QtGui/QImage>
#include <QtQuick/QQuickItem>
#include <QtQuick/QSGOpacityNode>
#include <cassert>

class ImageLayer final : public QSGNode {
public:
    ~ImageLayer() override
    {
        clear();
    }

    void clear()
    {
        while (auto *child = firstChild()) {
            removeChildNode(child);
            delete child;
        }
        delete sharedTexture;
        sharedTexture = nullptr;
    }

    QSGTexture *sharedTexture = nullptr;
};

class EditorImageItem final : public QQuickItem {
public:
    EditorImageItem()
    {
        setFlag(ItemHasContents, true);
    }

    bool showImages = false;

protected:
    QSGNode *updatePaintNode(QSGNode *old, UpdatePaintNodeData *) override
    {
        auto *layer = old ? static_cast<ImageLayer *>(old) : new ImageLayer;
        if (!showImages) {
            layer->clear();
            return layer;
        }
        if (layer->firstChild())
            return layer;

        QImage line(10, 8, QImage::Format_RGBA8888);
        line.fill(Qt::red);
        for (int y = 0; y < line.height(); ++y)
            for (int x = 5; x < line.width(); ++x)
                line.setPixelColor(x, y, Qt::blue);
        layer->sharedTexture = window()->createTextureFromImage(line);
        assert(layer->sharedTexture);
        auto *glyph = sujian_create_initialized_image_node(
            window(), layer->sharedTexture, QRectF(4, 4, 32, 18),
            QRectF(5, 0, 5, 8), QSGTexture::Nearest, false);
        assert(glyph && !glyph->parent() && glyph->texture() == layer->sharedTexture);
        auto *opacity = new QSGOpacityNode;
        opacity->appendChildNode(glyph);
        layer->appendChildNode(opacity);

        QImage caret(2, 14, QImage::Format_RGBA8888);
        caret.fill(Qt::black);
        auto *caretTexture = window()->createTextureFromImage(caret);
        assert(caretTexture);
        auto *caretNode = sujian_create_initialized_image_node(
            window(), caretTexture, QRectF(44, 4, 2, 14), {}, QSGTexture::Nearest, true);
        assert(caretNode && !caretNode->parent() && caretNode->texture() == caretTexture);
        layer->appendChildNode(caretNode);
        return layer;
    }
};

static QImage draw(QQuickWindow &window, EditorImageItem &item, bool show)
{
    item.showImages = show;
    item.update();
    QEventLoop loop;
    QTimer::singleShot(35, &loop, &QEventLoop::quit);
    loop.exec();
    return window.grabWindow();
}

int main(int argc, char **argv)
{
    QGuiApplication app(argc, argv);
    QQuickWindow::setGraphicsApi(QSGRendererInterface::Software);
    QQuickWindow window;
    window.setColor(Qt::white);
    window.resize(64, 36);
    EditorImageItem item;
    item.setParentItem(window.contentItem());
    item.setSize(window.size());
    window.show();
    assert(window.rendererInterface()->graphicsApi() == QSGRendererInterface::Software);

    auto pixel = [&](const QImage &frame, int x, int y) {
        assert(!frame.isNull());
        return frame.pixelColor(qRound(x * frame.devicePixelRatio()),
                                qRound(y * frame.devicePixelRatio()));
    };
    for (int cycle = 0; cycle < 8; ++cycle) {
        const auto empty = draw(window, item, false);
        assert(pixel(empty, 20, 10) == QColor(Qt::white));
        assert(pixel(empty, 45, 10) == QColor(Qt::white));
        const auto active = draw(window, item, true);
        assert(pixel(active, 20, 10) == QColor(Qt::blue));
        assert(pixel(active, 45, 10) == QColor(Qt::black));
    }
}
