import QtQuick

// Native Canvas renderer for validated Core frame geometry. A single fill
// preserves translucent colors across overlapping strokes.
Canvas {
    id: root
    property var frame: null
    property color foreground: palette.windowText
    property color accent: palette.highlight
    SystemPalette { id: palette }

    onFrameChanged: requestPaint()
    onForegroundChanged: requestPaint()
    onAccentChanged: requestPaint()
    onWidthChanged: requestPaint()
    onHeightChanged: requestPaint()

    onPaint: {
        const ctx = getContext("2d")
        ctx.clearRect(0, 0, width, height)
        const data = root.frame
        if (!data)
            return
        const scale = Math.min(width / data.width, height / data.height)
        ctx.save()
        ctx.translate((width - data.width * scale) / 2, (height - data.height * scale) / 2)
        ctx.scale(scale, scale)
        const rgba = data.color.rgba
        ctx.fillStyle = data.color.role === "fixed" && rgba
            ? Qt.rgba(rgba[0] / 255, rgba[1] / 255, rgba[2] / 255, rgba[3] / 255)
            : data.color.role === "accent" ? root.accent : root.foreground
        ctx.beginPath()
        for (const stroke of data.strokes) {
            let previous = null
            for (const point of stroke.points) {
                const x = point[0], y = point[1], radius = point[2]
                ctx.moveTo(x + radius, y)
                ctx.arc(x, y, radius, 0, 2 * Math.PI, false)
                ctx.closePath()
                if (previous) {
                    const dx = x - previous[0], dy = y - previous[1]
                    const length = Math.sqrt(dx * dx + dy * dy)
                    if (length > 0) {
                        const nx = dy / length, ny = -dx / length, r0 = previous[2]
                        ctx.moveTo(previous[0] + nx * r0, previous[1] + ny * r0)
                        ctx.lineTo(x + nx * radius, y + ny * radius)
                        ctx.lineTo(x - nx * radius, y - ny * radius)
                        ctx.lineTo(previous[0] - nx * r0, previous[1] - ny * r0)
                        ctx.closePath()
                    }
                }
                previous = point
            }
        }
        ctx.fill()
        ctx.restore()
    }
}
