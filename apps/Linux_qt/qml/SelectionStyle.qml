// =============================================================================
// SelectionStyle.qml — 选中文字的全局样式与路径工具（QML 侧）
// =============================================================================
//
// Qt Quick 原生 TextInput / TextEdit 只暴露选区底色与文字色，没有圆角。
// 所有 QML 文本控件共用这里的圆角、透明度与“整块选区轮廓”路径：
//   - 相邻视觉行拼成一个连续阶梯形选区，只有整块的外轮廓圆角；
//   - 阶梯转折处的内凹转角同样圆角，与正文编辑器（Rust 场景图网格）一致。
// 编辑器本体的圆角同样绑定这里的 cornerRadius，透明度与编辑器选区保持一致。
// =============================================================================

pragma Singleton
import QtQuick
import org.kde.kirigami as Kirigami

QtObject {
    id: style

    /// 选区圆角：与 KDE/Kirigami 控件、正文编辑器共用同一平台圆角。
    readonly property real cornerRadius: Kirigami.Units.cornerRadius
    /// 选区底色透明度：与正文编辑器选区 alpha（0x33 / 255）一致。
    readonly property real fillAlpha: 0x33 / 255.0
    /// 选区底色：由 main.qml 绑定到根 DesignTokens.primary；默认回退到 KDE 高亮色。
    property color tint: Kirigami.Theme.highlightColor
    /// 与 tint 同源的 #RRGGBB 字符串，供正文编辑器的 selection_color 使用。
    readonly property string tintHex: hexString(tint)

    function hypot(x, y) {
        return Math.sqrt(x * x + y * y)
    }

    function hexString(base) {
        return "#" + channelHex(base.r) + channelHex(base.g) + channelHex(base.b)
    }

    function channelHex(value) {
        var text = Math.round(value * 255).toString(16)
        return text.length < 2 ? "0" + text : text
    }

    /// 生成 Canvas 可用的 rgba 字符串，避免颜色对象在各处重复拼装。
    function fillColor(base, alpha) {
        var a = (alpha === undefined) ? fillAlpha : alpha
        return "rgba(" + Math.round(base.r * 255) + ", "
                + Math.round(base.g * 255) + ", "
                + Math.round(base.b * 255) + ", " + a.toFixed(4) + ")"
    }

    /// 从 TextInput / TextEdit 的选区与布局算出每视觉行的水平条带。
    function selectionBands(target) {
        var bands = []
        if (!target)
            return bands

        var start = target.selectionStart
        var end = target.selectionEnd
        if (start < 0 || end < 0)
            return bands
        if (start > end) {
            var swap = start
            start = end
            end = swap
        }
        if (end <= start)
            return bands

        // QQuickTextInput（TextInput/TextField）的 positionToRectangle 返回文本内容
        // 坐标，不含内边距；QQuickTextEdit（TextEdit/TextArea）的坐标已包含。
        // echoMode 是 TextInput 独有属性，用来区分两类控件。
        var padX = 0
        var padY = 0
        if (target.echoMode !== undefined) {
            padX = target.leftPadding || 0
            padY = target.topPadding || 0
        }

        var current = null
        for (var i = start; i < end; ++i) {
            var a = target.positionToRectangle(i)
            var b = target.positionToRectangle(i + 1)
            if (!a || !b)
                continue
            var aLeft = a.x + padX
            var aTop = a.y + padY
            var bLeft = b.x + padX
            var bTop = b.y + padY
            var left
            var right
            var top
            var bottom
            if (Math.abs(a.y - b.y) > 1.0) {
                // 自动换行处：被选中字符仍是本行最后一个字，需补到内容区右边界；
                // 真正的换行符本身不画高亮，避免把空行或整行尾拖满。
                var ch = target.text.charAt(i)
                if (ch === "\n" || ch === "\r")
                    continue
                left = aLeft
                right = target.width - (target.rightPadding || 0)
                top = aTop
                bottom = aTop + a.height
            } else {
                left = Math.min(aLeft, bLeft)
                right = Math.max(aLeft, bLeft)
                top = Math.min(aTop, bTop)
                bottom = Math.max(aTop + a.height, bTop + b.height)
            }
            if (right - left <= 0.01)
                continue
            if (current !== null && Math.abs(current.top - top) <= 0.5) {
                current.left = Math.min(current.left, left)
                current.right = Math.max(current.right, right)
                current.bottom = Math.max(current.bottom, bottom)
            } else {
                current = { left: left, right: right, top: top, bottom: bottom }
                bands.push(current)
            }
        }
        return bands
    }

    /// 用同一套圆角规则绘制选区路径；调用方负责设置 fillStyle 后 fill。
    function addSelectionPath(ctx, bands, radius) {
        if (!bands || bands.length === 0)
            return

        var groups = []
        for (var i = 0; i < bands.length; ++i) {
            var band = bands[i]
            if (groups.length > 0) {
                var group = groups[groups.length - 1]
                var prev = group[group.length - 1]
                var contiguous = Math.abs(band.top - prev.bottom) <= 0.5
                var overlap = Math.min(prev.right, band.right)
                        - Math.max(prev.left, band.left)
                if (contiguous && overlap > 0.000001) {
                    group.push(band)
                    continue
                }
            }
            groups.push([band])
        }

        for (var g = 0; g < groups.length; ++g)
            addGroupPath(ctx, groups[g], radius)
    }

    function addGroupPath(ctx, bands, radius) {
        var points = []
        var n = bands.length
        // 左侧轮廓：自上而下。
        for (var i = 0; i < n; ++i) {
            var band = bands[i]
            points.push({ x: band.left, y: band.top })
            points.push({ x: band.left, y: band.bottom })
        }
        // 右侧轮廓：自下而上。
        for (var j = n - 1; j >= 0; --j) {
            var rightBand = bands[j]
            points.push({ x: rightBand.right, y: rightBand.bottom })
            points.push({ x: rightBand.right, y: rightBand.top })
        }
        points = cleanPoints(points)
        if (points.length < 3)
            return

        var count = points.length
        var radii = []
        var angles = []
        for (var k = 0; k < count; ++k) {
            var prev = points[(k - 1 + count) % count]
            var p = points[k]
            var next = points[(k + 1) % count]
            var inDx = p.x - prev.x
            var inDy = p.y - prev.y
            var outDx = next.x - p.x
            var outDy = next.y - p.y
            var inLen = hypot(inDx, inDy)
            var outLen = hypot(outDx, outDy)
            if (inLen <= 0.0001 || outLen <= 0.0001) {
                radii.push(0)
                angles.push(Math.PI)
                continue
            }
            var cosTheta = (-inDx * outDx - inDy * outDy) / (inLen * outLen)
            cosTheta = Math.max(-1, Math.min(1, cosTheta))
            var theta = Math.acos(cosTheta)
            var tanHalf = Math.tan(theta / 2)
            var r = radius
            if (tanHalf > 0.0001) {
                r = Math.min(r, 0.5 * inLen * tanHalf, 0.5 * outLen * tanHalf)
            } else {
                r = 0
            }
            radii.push(Math.max(0, r))
            angles.push(theta)
        }

        var p0 = points[0]
        var prev0 = points[count - 1]
        var inDx0 = p0.x - prev0.x
        var inDy0 = p0.y - prev0.y
        var inLen0 = hypot(inDx0, inDy0)
        var t0 = radii[0] > 0
                ? radii[0] / Math.tan(angles[0] / 2) : 0
        if (!isFinite(t0))
            t0 = 0
        t0 = Math.min(t0, inLen0)
        var startX = p0.x - (inLen0 > 0 ? inDx0 / inLen0 * t0 : 0)
        var startY = p0.y - (inLen0 > 0 ? inDy0 / inLen0 * t0 : 0)
        ctx.moveTo(startX, startY)

        for (var m = 0; m < count; ++m) {
            var vertex = points[m]
            var following = points[(m + 1) % count]
            if (radii[m] > 0.01)
                ctx.arcTo(vertex.x, vertex.y, following.x, following.y, radii[m])
            else
                ctx.lineTo(vertex.x, vertex.y)
        }
        ctx.closePath()
    }

    function cleanPoints(points) {
        var deduped = []
        for (var i = 0; i < points.length; ++i) {
            var p = points[i]
            if (deduped.length > 0) {
                var last = deduped[deduped.length - 1]
                if (Math.abs(p.x - last.x) <= 0.001
                        && Math.abs(p.y - last.y) <= 0.001)
                    continue
            }
            deduped.push(p)
        }
        var result = []
        var n = deduped.length
        for (var j = 0; j < n; ++j) {
            var prev = deduped[(j - 1 + n) % n]
            var current = deduped[j]
            var next = deduped[(j + 1) % n]
            var ax = current.x - prev.x
            var ay = current.y - prev.y
            var bx = next.x - current.x
            var by = next.y - current.y
            var cross = ax * by - ay * bx
            var len = hypot(ax, ay) * hypot(bx, by)
            if (Math.abs(cross) <= 0.001 * len + 0.0001)
                continue
            result.push(current)
        }
        return result
    }
}
