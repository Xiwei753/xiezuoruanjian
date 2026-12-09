"""Exercise the real font preferences and native QFont fallback on Qt 6.

Requires PySide6 Essentials and fonttools. Pass a partial TTF as the optional
argument to test another font; without it, use a one-glyph synthetic font.
"""
import os
from pathlib import Path
import sys
import tempfile

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from fontTools.fontBuilder import FontBuilder
from fontTools.pens.ttGlyphPen import TTGlyphPen
from PySide6.QtCore import QMetaObject, Qt, QUrl, Q_ARG
from PySide6.QtGui import QFont, QGuiApplication, QTextLayout
from PySide6.QtQml import QQmlComponent, QQmlEngine, qmlRegisterSingletonType
from PySide6.QtTest import QTest

ROOT = Path(__file__).resolve().parents[1]

def write_fixture(path):
    builder = FontBuilder(1000, isTTF=True)
    builder.setupGlyphOrder([".notdef", "one"])
    builder.setupCharacterMap({ord("一"): "one"})
    line = TTGlyphPen(None)
    line.moveTo((50, 350))
    line.lineTo((650, 350))
    line.lineTo((650, 420))
    line.lineTo((50, 420))
    line.closePath()
    builder.setupGlyf({".notdef": TTGlyphPen(None).glyph(), "one": line.glyph()})
    builder.setupHorizontalMetrics({".notdef": (700, 0), "one": (700, 50)})
    builder.setupHorizontalHeader(ascent=850, descent=-150)
    builder.setupNameTable({"familyName": "Sujian Fallback Fixture", "styleName": "Regular"})
    builder.setupOS2()
    builder.setupPost()
    builder.save(path)

def glyph_family(text, font):
    layout = QTextLayout(text, font)
    layout.beginLayout()
    layout.createLine()
    layout.endLayout()
    run, = layout.glyphRuns()
    assert list(run.glyphIndexes())[0] != 0, text
    return run.rawFont().familyName()

def main():
    with tempfile.TemporaryDirectory() as temp:
        os.environ["XDG_CONFIG_HOME"] = temp
        os.environ["XDG_CACHE_HOME"] = temp
        fixture = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else Path(temp) / "fixture.ttf"
        if len(sys.argv) == 1:
            write_fixture(fixture)
        app = QGuiApplication([])
        app.setOrganizationName("Sujian-Test")
        app.setApplicationName("HandwritingFallback")
        qmlRegisterSingletonType(QUrl.fromLocalFile(str(ROOT / "qml/HandwritingPreferences.qml")),
                                 "SujianTest", 1, 0, "HandwritingPreferences")
        engine = QQmlEngine()
        c = QQmlComponent(engine)
        c.setData(b"""
import QtQuick
import SujianTest 1.0
Item {
    property string families: HandwritingPreferences.editorFontFamily
    function selectFont(url) { HandwritingPreferences.fontUrl = url }
}
""", QUrl())
        item = c.create()
        assert item, [e.toString() for e in c.errors()]
        assert item.property("families") == "serif"
        assert QMetaObject.invokeMethod(item, "selectFont", Qt.ConnectionType.DirectConnection,
                                        Q_ARG("QVariant", QUrl.fromLocalFile(str(fixture))))
        for _ in range(80):
            QTest.qWait(25)
            if "LXGW WenKai Lite" in item.property("families"):
                break
        font = QFont(item.property("families"))
        primary, fallback = font.families()
        assert fallback == "LXGW WenKai Lite"
        assert glyph_family("一", font) == primary
        assert glyph_family("写", font) == fallback
        assert QMetaObject.invokeMethod(item, "selectFont", Qt.ConnectionType.DirectConnection,
                                        Q_ARG("QVariant", QUrl()))
        QTest.qWait(30)
        assert item.property("families") == "serif"
        print(f"OK: 一 → {primary}; 写 → {fallback}; restore → serif")

if __name__ == "__main__":
    main()
