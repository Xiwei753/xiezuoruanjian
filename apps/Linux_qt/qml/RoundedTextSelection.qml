// =============================================================================
// RoundedTextSelection.qml — 给 Qt Quick 文本控件补上圆角选区
// =============================================================================
//
// 用法：作为 TextInput / TextEdit 的子项，target 指向该文本控件，并把这些
// 控件的 selectionColor 设为透明、selectedTextColor 保持正文色。
// 选区画在文本下方（负 z），不参与命中测试；样式与编辑器共用 SelectionStyle。
// =============================================================================

import QtQuick
import Sujian 1.0

Canvas {
    id: control

    property Item target: parent
    property color tint: SelectionStyle.tint
    property real fillAlpha: SelectionStyle.fillAlpha

    x: 0
    y: 0
    width: target ? target.width : 0
    height: target ? target.height : 0
    // 负 z 画在父文本之下；-0.5 同时保证在控件背景（z: -1）之上。
    z: -0.5
    antialiasing: true
    enabled: false

    visible: target !== null
             && target.selectionStart >= 0
             && target.selectionEnd >= 0
             && target.selectionStart !== target.selectionEnd

    onPaint: {
        var ctx = getContext("2d")
        ctx.clearRect(0, 0, width, height)
        if (!target || !visible)
            return
        var bands = SelectionStyle.selectionBands(target)
        if (bands.length === 0)
            return
        ctx.beginPath()
        SelectionStyle.addSelectionPath(ctx, bands, SelectionStyle.cornerRadius)
        ctx.fillStyle = SelectionStyle.fillColor(tint, fillAlpha)
        ctx.fill()
    }

    onVisibleChanged: if (visible) requestPaint()
    onWidthChanged: requestPaint()
    onHeightChanged: requestPaint()

    Connections {
        target: control.target
        function onSelectionStartChanged() { control.requestPaint() }
        function onSelectionEndChanged() { control.requestPaint() }
        function onTextChanged() { control.requestPaint() }
        function onFontChanged() { control.requestPaint() }
        function onWidthChanged() { control.requestPaint() }
        function onHeightChanged() { control.requestPaint() }
    }
}
