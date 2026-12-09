// Standalone QQuickWindow pixel regression for the production software ink node.
// Run with QT_QPA_PLATFORM=offscreen. Optional frame file: UPM, midpoint vertex
// array length and pairs, then late vertex array length and pairs.
#include "../src/sujian_editor_item/handwriting_software.hpp"
#include <QtCore/QEventLoop>
#include <QtCore/QTimer>
#include <QtGui/QGuiApplication>
#include <QtQuick/QQuickItem>
#include <QtQuick/QSGRectangleNode>
#include <cassert>
#include <fstream>
#include <iostream>
#include <vector>

class InkItem final : public QQuickItem {
public:
    InkItem() { setFlag(ItemHasContents, true); }
    std::vector<float> vertices;
    double scale = 1.0;

protected:
    QSGNode* updatePaintNode(QSGNode* old, UpdatePaintNodeData*) override {
        delete old;
        auto* root = new QSGNode;
        auto* neighbor = window()->createRectangleNode();
        neighbor->setColor(Qt::red);
        neighbor->setRect(QRectF(64, 9, 12, 14));
        root->appendChildNode(neighbor);
        auto* ink = sujian_prepare_software_ink(window(), QRectF(4, 4, 55, 50),
            QPointF(9, 47), scale, window()->effectiveDevicePixelRatio(), vertices.data(),
            static_cast<int>(vertices.size() / 2), Qt::black);
        assert(ink);
        root->appendChildNode(ink);
        assert(!sujian_prepare_software_ink(window(), QRectF(1, 1, 4096, 4096),
            QPointF(), scale, 1, nullptr, 0, Qt::black));
        return root;
    }
};

static int countInk(InkItem& item, QQuickWindow& window, const std::vector<float>& mesh,
                    const QString& output = {}) {
    item.vertices = mesh;
    item.update();
    QEventLoop loop;
    QTimer::singleShot(50, &loop, &QEventLoop::quit);
    loop.exec();
    const QImage image = window.grabWindow();
    assert(!image.isNull());
    if (!output.isEmpty()) assert(image.save(output));
    const auto sx = static_cast<double>(image.width()) / window.width();
    const auto sy = static_cast<double>(image.height()) / window.height();
    assert(image.pixelColor(qRound(70 * sx), qRound(16 * sy)) == QColor(Qt::red));
    int count = 0;
    for (int y = 0; y < qRound(54 * sy); ++y)
        for (int x = 0; x < qRound(59 * sx); ++x)
            if (image.pixelColor(x, y).red() < 245) ++count;
    return count;
}

int main(int argc, char** argv) {
    QGuiApplication app(argc, argv);
    QQuickWindow::setGraphicsApi(QSGRendererInterface::Software);
    QQuickWindow window;
    window.setColor(Qt::white);
    window.resize(96, 68);
    InkItem item;
    item.setParentItem(window.contentItem());
    item.setSize(window.size());
    std::vector<float> middle = {0,0, 9,0, 0,19, 0,19, 9,0, 9,19};
    std::vector<float> late = {0,0, 9,0, 0,33, 0,33, 9,0, 9,33};
    if (argc > 1) {
        std::ifstream spec(argv[1]);
        double upm;
        assert(spec >> upm && upm > 0);
        item.scale = 38.0 / upm;
        for (auto* mesh : {&middle, &late}) {
            size_t len;
            assert(spec >> len && len > 0 && len % 6 == 0 && len < 80000);
            mesh->resize(len);
            for (auto& coord : *mesh) assert(spec >> coord);
        }
    }
    window.show();
    assert(window.rendererInterface()->graphicsApi() == QSGRendererInterface::Software);
    auto name = [&](const QString& suffix) {
        return argc > 2 ? QString::fromLocal8Bit(argv[2]) + suffix + ".png" : QString();
    };
    const int start = countInk(item, window, {}, name("-0"));
    const int a = countInk(item, window, middle, name("-1"));
    const int b = countInk(item, window, late, name("-2"));
    const int reverse = countInk(item, window, middle, name("-3"));
    const int end = countInk(item, window, {}, name("-4"));
    std::cout << "software-ink pixels " << start << " -> " << a << " -> " << b
              << " -> " << reverse << " -> " << end << '\n';
    assert(start == 0 && a > 0 && b > a && reverse == a && end == 0);
}
