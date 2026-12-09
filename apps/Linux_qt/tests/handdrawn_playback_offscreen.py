"""Exercise the real Qt playback controller using Core-generated fixture frames."""
import json
import os
from pathlib import Path
import sys

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from PySide6.QtCore import QObject, QUrl, Signal, Slot
from PySide6.QtGui import QGuiApplication
from PySide6.QtQml import QQmlComponent, QQmlEngine
from PySide6.QtTest import QTest


class Backend(QObject):
    handdrawn_updated = Signal(str)

    def __init__(self, frames):
        super().__init__()
        self.frames = frames
        self.animate = False
        self.available = True
        self.calls = []

    @Slot(result=str)
    def handdrawn_state_json(self):
        return json.dumps({"animationsEnabled": self.animate})

    @Slot(str, float, bool, result=str)
    def handdrawn_frame_json(self, semantic_id, time, preview):
        assert semantic_id == "icon.search" and not preview
        self.calls.append(time)
        if not self.available:
            return ""
        name = "static" if time < 0 or not self.animate else "mid" if time else "initial"
        frame = self.frames[name].copy()
        frame["durationMs"] = 180
        return json.dumps(frame)


def test(frames):
    app = QGuiApplication([])
    engine = QQmlEngine()
    path = Path(__file__).resolve().parents[1] / "qml" / "HanddrawnPlayback.qml"
    component = QQmlComponent(engine, QUrl.fromLocalFile(str(path)))
    assert component.isReady(), component.errors()
    backend = Backend(frames)
    controller = component.createWithInitialProperties({
        "backend": backend, "resourceId": "icon.search"
    })
    assert controller is not None, component.errors()

    def stroke_count():
        value = controller.property("frame")
        frame = value.toVariant() if hasattr(value, "toVariant") else value
        return len(frame["strokes"]) if frame else None

    full_count = len(frames["static"]["strokes"])
    QTest.qWait(45)
    assert backend.calls == [-1.0]
    assert stroke_count() == full_count

    backend.animate = True
    backend.handdrawn_updated.emit("")
    assert stroke_count() == 0
    QTest.qWait(95)
    assert any(time > 0 for time in backend.calls)
    assert 0 < stroke_count() < full_count
    QTest.qWait(190)
    assert stroke_count() == full_count
    stop_count = len(backend.calls)
    QTest.qWait(90)
    assert len(backend.calls) == stop_count, "animation unexpectedly looped"

    # Rapid toggle on then off must stop the old playhead immediately.
    backend.handdrawn_updated.emit("")
    backend.animate = False
    backend.handdrawn_updated.emit("")
    assert stroke_count() == full_count
    stop_count = len(backend.calls)
    QTest.qWait(90)
    assert len(backend.calls) == stop_count

    backend.animate = True
    controller.setProperty("active", False)
    backend.handdrawn_updated.emit("")
    stop_count = len(backend.calls)
    QTest.qWait(90)
    assert len(backend.calls) == stop_count
    backend.available = False
    controller.setProperty("active", True)
    assert stroke_count() is None
    controller.deleteLater()
    app.processEvents()
    print("PASS: actual Qt timer, initial/mid/final frames, opt-out, visibility, cancellation, fallback")


if __name__ == "__main__":
    test(json.loads(Path(sys.argv[1]).read_text(encoding="utf-8")))
