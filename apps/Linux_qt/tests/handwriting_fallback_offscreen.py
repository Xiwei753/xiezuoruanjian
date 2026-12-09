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
from PySide6.QtCore import QByteArray, QObject, QUrl, Slot
from PySide6.QtGui import QFont, QFontDatabase, QGuiApplication, QTextLayout
from PySide6.QtQml import QQmlComponent, QQmlEngine, qmlRegisterSingletonType, qmlRegisterType
from PySide6.QtTest import QTest

ROOT = Path(__file__).resolve().parents[1]

class ImportedWritingFont(QObject):
    """Adapter for the app's native application-font registration boundary."""

    def __init__(self, parent=None):
        super().__init__(parent)
        self.registration = -1

    @Slot(str, result=str)
    def select(self, source):
        if not source:
            if self.registration >= 0:
                QFontDatabase.removeApplicationFont(self.registration)
            self.registration = -1
            return ""
        try:
            data = Path(QUrl(source).toLocalFile()).read_bytes()
        except OSError:
            return ""
        replacement = QFontDatabase.addApplicationFontFromData(QByteArray(data))
        families = QFontDatabase.applicationFontFamilies(replacement) if replacement >= 0 else []
        if not families:
            if replacement >= 0:
                QFontDatabase.removeApplicationFont(replacement)
            return ""
        if self.registration >= 0:
            QFontDatabase.removeApplicationFont(self.registration)
        self.registration = replacement
        return families[0]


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
        qmlRegisterType(ImportedWritingFont, "Sujian", 1, 0, "ImportedWritingFont")
        qmlRegisterSingletonType(QUrl.fromLocalFile(str(ROOT / "qml/HandwritingPreferences.qml")),
                                 "Sujian", 1, 0, "HandwritingPreferences")
        engine = QQmlEngine()
        c = QQmlComponent(engine)
        c.setData(b"""
import QtQuick
import Sujian 1.0
Item {
    property string families: HandwritingPreferences.editorFontFamily
    property string source: HandwritingPreferences.handwritingSource
    property string savedUrl: HandwritingPreferences.fontUrl.toString()
    function preset(mode, family) { HandwritingPreferences.selectPreset(mode, family) }
    function selectFont(url) { return HandwritingPreferences.selectFont(url) }
    function clearFont() { HandwritingPreferences.clearImportedFont() }
}
""", QUrl())
        item = c.create()
        assert item, [e.toString() for e in c.errors()]

        def families(expected):
            for _ in range(80):
                if expected in item.property("families"):
                    return QFont(item.property("families"))
                QTest.qWait(25)
            raise AssertionError((expected, item.property("families")))

        assert item.property("families") == "serif"
        for mode, family in (("kai", "LXGW WenKai Lite"), ("song", "Source Han Serif CN"),
                             ("sans", "Source Han Sans CN")):
            item.preset(mode, "")
            font = families(family)
            assert glyph_family("写", font) == family
            assert not item.property("source")

        chosen_system = QFontDatabase.systemFont(QFontDatabase.SystemFont.GeneralFont).family()
        item.preset("system", chosen_system)
        assert item.property("families") == chosen_system
        url = QUrl.fromLocalFile(str(fixture)).toString()
        assert item.selectFont(url)
        font = families("LXGW WenKai Lite")
        primary, fallback = font.families()
        assert fallback == "LXGW WenKai Lite"
        assert glyph_family("一", font) == primary
        assert glyph_family("写", font) == fallback

        item.preset("song", "")
        assert item.property("savedUrl") == url and not item.property("source")
        assert glyph_family("写", families("Source Han Serif CN")) == "Source Han Serif CN"
        assert item.selectFont(url)
        assert glyph_family("一", families(primary)) == primary
        assert not item.selectFont(QUrl.fromLocalFile(str(Path(temp) / "missing.ttf")).toString())
        assert item.property("savedUrl") == url
        item.clearFont()
        assert not item.property("savedUrl") and not item.property("source")
        assert item.property("families") == "serif"
        print("OK: bundled Kai, Song, Sans, system, imported, fallback, switch back, failed import and reset")


if __name__ == "__main__":
    main()
