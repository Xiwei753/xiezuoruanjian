// =============================================================================
// StatsPeriodCard.qml — 统计页单张时段卡（近七天 / 近三十天 / 近半年 / 自选区间）
// =============================================================================
//
// 层级：Linux_qt UI 层（QML UI 组件）
// 职责：展示 Core Explorer 快照里的一张时段卡（字数 / 字每时 / 字每天 / 区间），
//   展开态下同一组件作为左侧当前时段摘要条。
// 约束：
//   - 纯展示组件：只消费 periodSummary（WritingStatsPeriodCardDto 或选中时段
//     DTO，同为 camelCase）与 expanded，不查询磁盘、不重算统计；
//     字段缺失显示 "—"，不用 0 冒充。
//   - 点击只发 clicked()，由 StatsPreviewPage 决定切换 expandedPanel /
//     打开自选日期 Dialog；本组件不自己改页面状态。
//   - Issue #946：自选区间尚未选择（hasSelection=false / range=null）显示未选择态。
//   - 字数/平均字每时/平均字每天变化时用补间动画递增或递减；缺失字段仍显示 "—"。
// =============================================================================

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

Kirigami.ShadowedRectangle {
    id: root

    MotionTokens { id: motion }

    /// Core Explorer 快照中的时段卡对象；加载完成前为 null。
    property var periodSummary: null
    /// 是否处于展开态（左侧摘要条形态）。
    property bool expanded: false
    /// 页面根节点；用于把点击位置换算成页面坐标，供展开后的防误触判断。
    property var pageRoot: null

    signal clicked(real clickX, real clickY, real cardX, real cardY, real cardWidth, real cardHeight)

    // ── 数值补间：只在真实数值之间过渡；字段缺失/为 null 时保持 "—"，不伪造 0 ──
    property real _totalValue: 0
    property bool _totalValid: false
    property var _totalTarget: null
    property real _avgHourValue: 0
    property bool _avgHourValid: false
    property var _avgHourTarget: null
    property real _avgDayValue: 0
    property bool _avgDayValid: false
    property var _avgDayTarget: null

    NumberAnimation {
        id: totalAnim
        target: root
        property: "_totalValue"
        duration: motion.paneMs
        easing.type: Easing.OutCubic
    }

    NumberAnimation {
        id: avgHourAnim
        target: root
        property: "_avgHourValue"
        duration: motion.paneMs
        easing.type: Easing.OutCubic
    }

    NumberAnimation {
        id: avgDayAnim
        target: root
        property: "_avgDayValue"
        duration: motion.paneMs
        easing.type: Easing.OutCubic
    }

    readonly property string preset: periodSummary && periodSummary.preset !== undefined ? String(periodSummary.preset) : ""
    /// 自选区间尚未选择时为 false；常规预设卡与选中时段 DTO 恒为 true。
    readonly property bool hasSelection: !!(periodSummary && periodSummary.hasSelection !== false && periodSummary.range)

    radius: Kirigami.Units.cornerRadius
    // 展开态的选中框由整张展开大框承担；本组件退化成大框内的摘要列，
    // 不再单独画一个小框，避免看起来像“点开后卡片大小没变”。
    color: expanded ? "transparent"
        : (hoverArea.containsMouse
            ? Kirigami.ColorUtils.tintWithAlpha(Kirigami.Theme.alternateBackgroundColor, Kirigami.Theme.highlightColor, 0.1)
            : Kirigami.Theme.alternateBackgroundColor)
    border.color: expanded ? "transparent"
        : (hoverArea.containsMouse ? Kirigami.Theme.highlightColor : Kirigami.ColorUtils.linearInterpolation(Kirigami.Theme.backgroundColor, Kirigami.Theme.textColor, Kirigami.Theme.frameContrast))
    border.width: expanded ? 0 : 1

    Behavior on color { ColorAnimation { duration: motion.hoverMs } }
    Behavior on border.color { ColorAnimation { duration: motion.hoverMs } }

    // 从对象读数值；字段缺失或非数字返回 null（交给 format* 显示 "—"，不伪造 0）。
    function val(obj, key) {
        if (!obj || obj[key] === undefined || obj[key] === null) return null
        var n = Number(obj[key])
        return isNaN(n) ? null : n
    }

    // 单个统计数字的补间：首次拿到数据直接显示；只有后续值发生变化时才从当前值递增/递减。
    // null/缺失只停止动画并标记无效，文本继续显示 "—"。
    function animateMetric(anim, valueKey, validKey, targetKey, nextValue, changeMs) {
        if (nextValue === null || nextValue === undefined || isNaN(nextValue)) {
            anim.stop()
            root[validKey] = false
            root[targetKey] = null
            return
        }
        var hadTarget = root[validKey] && root[targetKey] !== null
                && root[targetKey] !== undefined
        if (hadTarget && root[targetKey] === nextValue)
            return
        root[targetKey] = nextValue
        root[validKey] = true
        anim.stop()
        if (!hadTarget || changeMs <= 0) {
            root[valueKey] = nextValue
            return
        }
        anim.from = root[valueKey]
        anim.to = nextValue
        anim.duration = changeMs
        anim.start()
    }

    function syncAnimatedValues() {
        root.animateMetric(totalAnim, "_totalValue", "_totalValid", "_totalTarget",
                           root.val(root.periodSummary, "totalHumanTypedChars"),
                           motion.paneMs)
        root.animateMetric(avgHourAnim, "_avgHourValue", "_avgHourValid", "_avgHourTarget",
                           root.val(root.periodSummary, "averageCharsPerHour"),
                           motion.paneMs)
        root.animateMetric(avgDayAnim, "_avgDayValue", "_avgDayValid", "_avgDayTarget",
                           root.val(root.periodSummary, "averageCharsPerDay"),
                           motion.paneMs)
    }

    onPeriodSummaryChanged: syncAnimatedValues()
    Component.onCompleted: syncAnimatedValues()

    function formatNum(n) {
        if (n === null || n === undefined) return "—"
        var v = Number(n)
        return isNaN(v) ? "—" : v.toLocaleString()
    }

    // 平均值最多保留一位小数，整数不带小数点；null 显示 "—"。
    function formatAverage(n) {
        if (n === null || n === undefined) return "—"
        var v = Number(n)
        if (isNaN(v)) return "—"
        return String(Math.round(v * 10) / 10)
    }

    // Core 已按真实计时样本返回字/时；null 保持 "—"，不能把空值当成 0。
    function formatAveragePerHour(n) {
        if (n === null || n === undefined) return "—"
        var v = Number(n)
        if (isNaN(v)) return "—"
        return formatAverage(v)
    }

    // 实际计时秒数 → 「X 时 Y 分」；null 表示尚无真实计时样本。
    function formatMeasuredDuration(seconds) {
        if (seconds === null || seconds === undefined) return "—"
        var s = Number(seconds)
        if (isNaN(s)) return "—"
        s = Math.max(0, s)
        var h = Math.floor(s / 3600)
        var m = Math.round((s % 3600) / 60)
        if (m === 60) {
            h += 1
            m = 0
        }
        return h > 0 ? (h + qsTr("时") + m + qsTr("分")) : (m + qsTr("分"))
    }

    function formatDate(iso) {
        if (!iso) return ""
        var parts = String(iso).split("-")
        if (parts.length !== 3) return String(iso)
        return Number(parts[0]) + "/" + Number(parts[1]) + "/" + Number(parts[2])
    }

    // Issue #1032：实测速度的分子只包含真实计时覆盖的输入，必须同时展示
    // 「计时覆盖 A / B 字」和实际计时，避免把全期总字数误认为速度分子。
    function coverageText() {
        return qsTr("计时覆盖 %1 / %2 字 · 会话用时 %3")
            .arg(root.formatNum(root.val(root.periodSummary, "timedHumanTypedChars")))
            .arg(root.formatNum(root.val(root.periodSummary, "totalHumanTypedChars")))
            .arg(root.formatMeasuredDuration(root.val(root.periodSummary, "measuredWritingSeconds")))
    }

    readonly property string title: {
        switch (preset) {
        case "last7Days": return qsTr("近七天")
        case "last30Days": return qsTr("近三十天")
        case "last6Months": return qsTr("近半年")
        case "custom": return qsTr("自选区间")
        case "lifetime": return qsTr("生涯")
        }
        return ""
    }

    readonly property string rangeText: {
        if (!root.hasSelection || !root.periodSummary.range) return qsTr("点击选择区间")
        var range = root.periodSummary.range
        return root.formatDate(range.startDate) + " – " + root.formatDate(range.endDate)
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: Math.round(Kirigami.Units.largeSpacing * 1.5)
        spacing: Kirigami.Units.smallSpacing

        RowLayout {
            Layout.fillWidth: true
            spacing: Kirigami.Units.smallSpacing

            // 字号只走 Heading level 与系统默认字体，不再用 gridUnit 乘法覆盖
            // pixelSize（高 DPI / 系统字号缩放时层级会漂移）。
            Kirigami.Heading {
                level: 4
                Layout.fillWidth: true
                text: root.title
                color: Kirigami.Theme.textColor
                elide: Text.ElideRight
            }

            // 展开态箭头翻转（› → ‹）：展开卡点击即时返回四卡总览。
            Kirigami.Heading {
                level: 3
                text: "›"
                color: Kirigami.Theme.textColor
                rotation: root.expanded ? 180 : 0
            }
        }

        // 信息按主次分层：总量最大最粗，平均速度次之，覆盖与日期用弱化小字。
        Item { Layout.fillHeight: true }

        ColumnLayout {
            Layout.fillWidth: true
            spacing: 0

            Label {
                Layout.fillWidth: true
                text: qsTr("人工输入")
                color: Kirigami.Theme.disabledTextColor
                font: Kirigami.Theme.smallFont
                elide: Text.ElideRight
            }

            Kirigami.Heading {
                level: 1
                Layout.fillWidth: true
                text: root.formatNum(root._totalValid ? Math.round(root._totalValue) : null) + " " + qsTr("字")
                color: Kirigami.Theme.textColor
                font.weight: Font.Bold
                elide: Text.ElideRight
            }
        }

        Item { Layout.fillHeight: true }

        RowLayout {
            Layout.fillWidth: true
            spacing: Kirigami.Units.smallSpacing

            ColumnLayout {
                Layout.fillWidth: true
                spacing: 0

                Label {
                    Layout.fillWidth: true
                    text: qsTr("平均时速")
                    color: Kirigami.Theme.disabledTextColor
                    font: Kirigami.Theme.smallFont
                    elide: Text.ElideRight
                }

                Kirigami.Heading {
                    level: 3
                    Layout.fillWidth: true
                    text: root.formatAveragePerHour(root._avgHourValid ? root._avgHourValue : null) + " " + qsTr("字/时")
                    color: Kirigami.Theme.textColor
                    font.weight: Font.DemiBold
                    elide: Text.ElideRight
                }
            }

            ColumnLayout {
                Layout.fillWidth: true
                spacing: 0

                Label {
                    Layout.fillWidth: true
                    text: qsTr("日均字数")
                    color: Kirigami.Theme.disabledTextColor
                    font: Kirigami.Theme.smallFont
                    elide: Text.ElideRight
                }

                Kirigami.Heading {
                    level: 3
                    Layout.fillWidth: true
                    text: root.formatAverage(root._avgDayValid ? root._avgDayValue : null) + " " + qsTr("字/天")
                    color: Kirigami.Theme.textColor
                    font.weight: Font.DemiBold
                    elide: Text.ElideRight
                }
            }
        }

        Item { Layout.fillHeight: true }

        ColumnLayout {
            Layout.fillWidth: true
            spacing: 2

            Label {
                Layout.fillWidth: true
                text: qsTr("写作 %1 天 · 逐字验证 %2 字")
                    .arg(root.formatNum(root.val(root.periodSummary, "writingDays")))
                    .arg(root.formatNum(root.val(root.periodSummary, "verifiedTypedChars")))
                color: Kirigami.Theme.disabledTextColor
                font: Kirigami.Theme.smallFont
                elide: Text.ElideRight
            }

            Label {
                Layout.fillWidth: true
                text: root.coverageText()
                color: Kirigami.Theme.disabledTextColor
                font: Kirigami.Theme.smallFont
                elide: Text.ElideRight
            }
        }

        Item { Layout.fillHeight: true }

        Label {
            Layout.fillWidth: true
            text: root.rangeText
            color: Kirigami.Theme.disabledTextColor
            font: Kirigami.Theme.smallFont
            elide: Text.ElideRight
        }
    }

    MouseArea {
        id: hoverArea
        anchors.fill: parent
        hoverEnabled: true
        cursorShape: Qt.PointingHandCursor
        onClicked: {
            if (root.pageRoot) {
                var p = hoverArea.mapToItem(root.pageRoot, hoverArea.mouseX, hoverArea.mouseY)
                var tl = hoverArea.mapToItem(root.pageRoot, 0, 0)
                root.clicked(p.x, p.y, tl.x, tl.y, hoverArea.width, hoverArea.height)
            } else {
                root.clicked(hoverArea.mouseX, hoverArea.mouseY, 0, 0,
                             hoverArea.width, hoverArea.height)
            }
        }
    }
}
