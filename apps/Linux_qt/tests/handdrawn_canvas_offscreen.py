"""Render the real QML canvas via Qt (PySide6 Essentials) with frames from Core.

Pass the JSON printed by `cargo run -p writer_core --example handdrawn_frames --
<sample.sjart>`. QT_QPA_PLATFORM defaults to offscreen for CI/cloud hosts.
"""
import json
import os
from pathlib import Path
import shutil
import sys
import tempfile

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
os.environ.setdefault("QT_QUICK_BACKEND", "software")

from PySide6.QtCore import QUrl
from PySide6.QtGui import QColor, QGuiApplication
from PySide6.QtQuick import QQuickView
from PySide6.QtTest import QTest

HARNESS = """import QtQuick
Rectangle {
    width: 160; height: 100; color: "#a0a0a0"
    property string frameJson: "null"
    property color ink: "#113355"
    property color highlight: "#e04055"
    HanddrawnCanvas {
        objectName: "handdrawnCanvas"
        anchors.fill: parent
        frame: JSON.parse(parent.frameJson)
        foreground: parent.ink
        accent: parent.highlight
    }
}
"""


def run(frames):
    _app = QGuiApplication([])
    canvas = Path(__file__).resolve().parents[1] / "qml" / "HanddrawnCanvas.qml"
    with tempfile.TemporaryDirectory() as work:
        fixture = Path(work) / "Fixture.qml"
        fixture.write_text(HARNESS, encoding="utf-8")
        shutil.copyfile(canvas, fixture.with_name(canvas.name))
        view = QQuickView()
        view.setResizeMode(QQuickView.ResizeMode.SizeRootObjectToView)
        view.setSource(QUrl.fromLocalFile(str(fixture)))
        assert view.status() == QQuickView.Status.Ready, view.errors()
        view.show()
        root = view.rootObject()

        def grab(name):
            root.setProperty("frameJson", json.dumps(frames[name]))
            QTest.qWait(120)
            image = view.grabWindow()
            assert not image.isNull()
            return image

        def ink_area(image):
            bg = image.pixel(0, 0)
            pixels = [
                (x, y) for y in range(image.height()) for x in range(image.width())
                if image.pixel(x, y) != bg
            ]
            return pixels

        initial = grab("initial")
        mid = grab("mid")
        full = grab("final")
        static = grab("static")
        assert not ink_area(initial)
        assert 0 < len(ink_area(mid)) < len(ink_area(full))
        assert full == static, "animated final frame differs from static rendering"
        assert not ink_area(grab("missing")), "missing ID painted unexpected geometry"

        assert root.setProperty("ink", QColor("#f0e8d0"))
        recolored = grab("static")
        mask = set(ink_area(static))
        tinted = set(ink_area(recolored))
        assert static != recolored and len(mask ^ tinted) < len(mask) * 0.08
        assert any(recolored.pixelColor(x, y).name() == "#f0e8d0" for x, y in tinted)
        accent = grab("accent")
        assert any(accent.pixelColor(x, y).name() == "#e04055" for x, y in ink_area(accent))
        view.resize(320, 200)
        large = grab("static")
        assert (large.width(), large.height()) == (320, 200)
        large_mask = ink_area(large)
        for axis in (0, 1):
            small_extent = max(p[axis] for p in mask) - min(p[axis] for p in mask)
            large_extent = max(p[axis] for p in large_mask) - min(p[axis] for p in large_mask)
            assert abs(large_extent - 2 * small_extent) <= 3, (small_extent, large_extent)
        view.close()
    print("PASS: Core→Qt Canvas, pen reveal, final/static pixel equality, fallback, palette and scale")


if __name__ == "__main__":
    run(json.loads(Path(sys.argv[1]).read_text(encoding="utf-8")))
