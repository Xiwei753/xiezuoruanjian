// =============================================================================
// StarMapNodeMeasurer.qml — 星图普通节点的平台文本排版测量（Issue #984）
// =============================================================================
//
// 用隐藏的 Qt Quick Text（同一字体、同一宽度、同一换行/行高规则）真实排版，
// forceLayout() 后读取 contentHeight。活动画布与子图概览共用同一份结果，
// 不依赖节点已经显示在屏幕上，也不按字符宽度猜行数。
// =============================================================================

import QtQuick
import "StarMapNodeMetrics.js" as StarMapNodeMetrics

Item {
    id: root

    visible: false
    width: 0
    height: 0

    readonly property real textWidth:
        StarMapNodeMetrics.CARD_WIDTH - StarMapNodeMetrics.PADDING * 2

    // 返回 { width, height }（world px）。空正文只量标题；引用类型不显示正文。
    function measureNode(node, pass) {
        var title = node && node.title !== undefined && node.title !== null
                && String(node.title).length > 0
                ? String(node.title) : qsTr("未命名")
        var titleHeight = measureText(titleProbe, title, pass ? pass.titles : null)
        var body = StarMapNodeMetrics.bodyOf(node)
        var bodyHeight = body.length > 0
                ? measureText(bodyProbe, body, pass ? pass.bodies : null)
                : 0
        var height = StarMapNodeMetrics.PADDING * 2 + titleHeight
                + (bodyHeight > 0
                   ? StarMapNodeMetrics.TITLE_BODY_GAP + bodyHeight : 0)
        return {
            width: StarMapNodeMetrics.CARD_WIDTH,
            height: Math.max(StarMapNodeMetrics.MIN_HEIGHT, Math.ceil(height))
        }
    }

    function measureText(probe, value, cache) {
        if (cache && cache.has(value))
            return cache.get(value)
        probe.text = value
        probe.forceLayout()
        var measured = isFinite(probe.contentHeight) ? probe.contentHeight : 0
        var height = Math.max(probe.lineHeight,
                              Math.min(measured, probe.lineHeight * probe.maximumLineCount))
        if (cache)
            cache.set(value, height)
        return height
    }

    // 两个探针固定字体、行高与行数。逐个节点只改字符串，不再在
    // 标题与正文之间来回设置 Qt 字体和换行参数。
    component LayoutProbe: Text {
        width: root.textWidth
        visible: false
        textFormat: Text.PlainText
        wrapMode: Text.Wrap
        lineHeightMode: Text.FixedHeight
        elide: Text.ElideRight
    }

    LayoutProbe {
        id: titleProbe
        font.pixelSize: StarMapNodeMetrics.TITLE_FONT_SIZE
        font.weight: Font.DemiBold
        lineHeight: StarMapNodeMetrics.TITLE_LINE_HEIGHT
        maximumLineCount: StarMapNodeMetrics.TITLE_MAX_LINES
    }

    LayoutProbe {
        id: bodyProbe
        font.pixelSize: StarMapNodeMetrics.BODY_FONT_SIZE
        font.weight: Font.Normal
        lineHeight: StarMapNodeMetrics.BODY_LINE_HEIGHT
        maximumLineCount: StarMapNodeMetrics.PREVIEW_MAX_LINES
    }
}
