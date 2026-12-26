// =============================================================================
// StarMapActiveSceneNodeText.qml — 活动星图节点卡片的文字层
// =============================================================================
//
// 从 StarMapActiveScene.qml 的节点 delegate 拆出的文字布局与可见性判定：
//   - 只负责卡片内标题 / 正文的文字排版、视口裁剪与文字实例计数
//   - 卡片位置 / 尺寸 / 移动覆盖 / 编辑关闭快照仍由宿主节点 delegate 计算
//   - 坐标继续使用完整 authored world 尺寸，父级节点 delegate 负责相机变换
// =============================================================================

import QtQuick
import "StarMapNodeMetrics.js" as StarMapNodeMetrics

Item {
    id: nodeText

    property var host: null
    property var objectLayer: null
    property real screenX: 0
    property real screenY: 0
    property real cardWidth: 0
    property real cardHeight: 0
    property string titleText: ""
    property string bodyText: ""

    // 只做完整视口可见性判断，不把交集写回对象尺寸。
    readonly property bool inViewport: host ? host.screenRectVisible(
            screenX, screenY,
            cardWidth * host._safeZoom,
            cardHeight * host._safeZoom, 64) : false
    readonly property real titleScreenPx:
        host ? StarMapNodeMetrics.TITLE_FONT_SIZE * host._safeZoom : 0
    readonly property real bodyScreenPx:
        host ? StarMapNodeMetrics.BODY_FONT_SIZE * host._safeZoom : 0
    readonly property bool textEligible:
        inViewport && host && !host.overviewDotsOnly
        && cardHeight * host._safeZoom >= 18
        && titleScreenPx >= host._nodeTextMinScreenPx
    readonly property bool bodyEligible:
        textEligible && cardHeight * host._safeZoom >= 56
        && bodyScreenPx >= host._nodeTextMinScreenPx

    // 卡片在极大倍率下可覆盖整个视口，标题和正文却可能在屏幕外很远。
    // 它们共享稳定的 world 排版，但独立决定是否提交矢量绘制。
    // 常规倍率仍走卡片可见性，避免给每个可见节点增加逐文字投影。
    readonly property bool needsTextCull:
        cardWidth * (host ? host._safeZoom : 1) > (host ? host.width : 0)
        || cardHeight * (host ? host._safeZoom : 1) > (host ? host.height : 0)

    function textIntersectsViewport(label) {
        if (!host)
            return false
        var textWidth = label.contentWidth
        var textHeight = label.contentHeight
        if (!(textWidth > 0 && textHeight > 0))
            return true // 第一次排版前还没有可用的文字边界。
        var offsetX = 0
        if (label.effectiveHorizontalAlignment === Text.AlignRight)
            offsetX = label.width - textWidth
        else if (label.effectiveHorizontalAlignment === Text.AlignHCenter)
            offsetX = (label.width - textWidth) / 2
        // contentWidth/Height 是排版尺寸，给外伸字形留出余量。
        var z = host._safeZoom
        var overhang = label.font.pixelSize * z
        return host.screenRectVisible(
            screenX + (displayLayer.x + offsetX) * z,
            screenY + (displayLayer.y + label.y) * z,
            textWidth * z, textHeight * z, overhang + 64)
    }

    readonly property bool titleVisible:
        textEligible && (!needsTextCull || textIntersectsViewport(titleLabel))
    readonly property bool bodyTextVisible:
        bodyEligible && bodyText.length > 0
        && (!needsTextCull || textIntersectsViewport(bodyPreview))
    readonly property bool textVisible: titleVisible || bodyTextVisible
    readonly property int textInstanceTotal:
        (titleVisible ? 1 : 0) + (bodyTextVisible ? 1 : 0)

    property int _reportedTextInstances: 0
    function _syncTextInstanceCount() {
        if (!host || _reportedTextInstances === textInstanceTotal)
            return
        host.adjustVisibleText(textInstanceTotal - _reportedTextInstances)
        _reportedTextInstances = textInstanceTotal
    }

    width: cardWidth
    height: cardHeight
    visible: textVisible

    Component.onCompleted: {
        if (objectLayer)
            objectLayer.note_text_created()
        _syncTextInstanceCount()
    }
    Component.onDestruction: {
        if (objectLayer)
            objectLayer.note_text_destroyed()
        if (host)
            host.adjustVisibleText(-_reportedTextInstances)
    }
    onTextInstanceTotalChanged: _syncTextInstanceCount()

    // 文字继续用完整 world 宽度排版。标题离开视口时正文也留在原位；
    // 不用会跳过不可见子项的 Column，也不拿裁剪区域来重新折行。
    Item {
        id: displayLayer
        x: StarMapNodeMetrics.PADDING
        y: StarMapNodeMetrics.PADDING
        width: Math.max(0, nodeText.cardWidth
                        - StarMapNodeMetrics.PADDING * 2)
        height: Math.max(0, nodeText.cardHeight
                         - StarMapNodeMetrics.PADDING * 2)

        // Native graph text: preserve the metrics and rendering of the canvas typography.
        Text {
            id: titleLabel
            width: parent.width
            visible: nodeText.titleVisible
            text: nodeText.titleText
            textFormat: Text.PlainText
            color: host ? host._textPrimary : "transparent"
            font.pixelSize: StarMapNodeMetrics.TITLE_FONT_SIZE
            font.weight: Font.DemiBold
            renderType: Text.CurveRendering
            wrapMode: Text.Wrap
            maximumLineCount: StarMapNodeMetrics.TITLE_MAX_LINES
            elide: Text.ElideRight
            lineHeightMode: Text.FixedHeight
            lineHeight: StarMapNodeMetrics.TITLE_LINE_HEIGHT
        }

        // Native graph text: preserve the metrics and rendering of the canvas typography.
        Text {
            id: bodyPreview
            y: titleLabel.height + StarMapNodeMetrics.TITLE_BODY_GAP
            width: parent.width
            text: nodeText.bodyText
            textFormat: Text.PlainText
            visible: nodeText.bodyTextVisible
            color: host ? host._textMuted : "transparent"
            font.pixelSize: StarMapNodeMetrics.BODY_FONT_SIZE
            renderType: Text.CurveRendering
            wrapMode: Text.Wrap
            maximumLineCount: StarMapNodeMetrics.PREVIEW_MAX_LINES
            elide: Text.ElideRight
            lineHeightMode: Text.FixedHeight
            lineHeight: StarMapNodeMetrics.BODY_LINE_HEIGHT
        }
    }
}
