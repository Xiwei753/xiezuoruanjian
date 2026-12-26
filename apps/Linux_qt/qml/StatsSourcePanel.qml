// =============================================================================
// StatsSourcePanel.qml — 统计详情的贡献来源与星图统计
// =============================================================================
//
// 沿用常见统计页的「概览数字 + 分组列表」结构，不把 Core 的每个字段都
// 直接铺成一句话；只展示能解释写作构成的汇总和排行，完整数据仍可从
// Explorer 快照读取。纯展示组件，所有数字来自 Core，不在端侧聚合。
// =============================================================================

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

ColumnLayout {
    id: root

    property var contributions: null
    property var starMap: null

    readonly property var totalCounts: contributions && contributions.total ? contributions.total : null
    readonly property var actors: contributions && contributions.actors ? contributions.actors : []
    readonly property var objectTypes: contributions && contributions.objectTypes ? contributions.objectTypes : []
    readonly property var devices: contributions && contributions.devices ? contributions.devices : []
    readonly property var starMaps: starMap && starMap.starmaps ? starMap.starmaps : []
    readonly property bool hasContributions: contributions !== null && contributions !== undefined
    readonly property bool hasStarMap: starMap !== null && starMap !== undefined

    readonly property var actorRows: {
        var rows = []
        for (var i = 0; i < actors.length; i++) {
            var item = actors[i] || ({})
            var counts = item.counts || ({})
            rows.push({
                "title": actorLabel(item.actor),
                "detail": qsTr("%1 次 · %2 字")
                    .arg(formatNum(counts.operations))
                    .arg(formatNum(item.retainedChars))
            })
        }
        return rows
    }

    readonly property var objectTypeRows: {
        var sorted = objectTypes.slice()
        sorted.sort(function(a, b) {
            var aRetained = Number((a && a.retainedChars) || 0)
            var bRetained = Number((b && b.retainedChars) || 0)
            if (bRetained !== aRetained) return bRetained - aRetained
            return Number(((b && b.counts) || {}).operations || 0)
                - Number(((a && a.counts) || {}).operations || 0)
        })
        var rows = []
        for (var i = 0; i < Math.min(sorted.length, 5); i++) {
            var item = sorted[i] || ({})
            var counts = item.counts || ({})
            rows.push({
                "title": objectTypeLabel(item.objectType),
                "detail": qsTr("%1 次 · %2 字")
                    .arg(formatNum(counts.operations))
                    .arg(formatNum(item.retainedChars))
            })
        }
        return rows
    }

    readonly property int hiddenObjectTypes: Math.max(0, objectTypes.length - 5)

    readonly property var starMapRows: {
        var sorted = starMaps.slice()
        sorted.sort(function(a, b) {
            return Number((b && b.currentChars) || 0) - Number((a && a.currentChars) || 0)
        })
        var rows = []
        for (var i = 0; i < Math.min(sorted.length, 5); i++) {
            var item = sorted[i] || ({})
            rows.push({
                "title": String(item.title || qsTr("未命名星图")),
                "detail": formatNum(item.currentChars) + " " + qsTr("字")
            })
        }
        return rows
    }

    readonly property int hiddenStarMaps: Math.max(0, starMaps.length - 5)

    spacing: Kirigami.Units.largeSpacing
    visible: hasContributions || hasStarMap

    function formatNum(n) {
        if (n === null || n === undefined) return "—"
        var v = Number(n)
        return isNaN(v) ? "—" : v.toLocaleString()
    }

    function formatDuration(seconds) {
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

    function scopeLabel(scope) {
        switch (String(scope || "")) {
        case "localEvents": return qsTr("本机记录")
        case "syncedDevices": return qsTr("已同步设备记录")
        case "partialSync": return qsTr("同步不完整")
        }
        return ""
    }

    function actorLabel(actor) {
        switch (String(actor || "")) {
        case "human": return qsTr("人工")
        case "ai": return qsTr("AI")
        case "system": return qsTr("系统")
        case "unknown": return qsTr("未知")
        }
        return String(actor || qsTr("未知"))
    }

    function objectTypeLabel(type) {
        switch (String(type || "")) {
        case "starmap": return qsTr("星图")
        case "starmap_node": return qsTr("星图节点")
        case "starmap_edge": return qsTr("星图连线")
        case "starmap_embed": return qsTr("子星图")
        case "starmap_link": return qsTr("内部链接")
        case "tag": return qsTr("标签")
        case "tag_binding": return qsTr("标签绑定")
        case "text_anchor": return qsTr("文字锚点")
        case "object_link": return qsTr("对象链接")
        case "named_entry": return qsTr("命名条目")
        }
        return String(type || qsTr("未知"))
    }

    function contributionMetaLine() {
        if (!hasContributions) return ""
        const t = totalCounts || ({})
        const parts = []
        parts.push(qsTr("新增 %1 · 删除 %2 · 修改 %3 字")
            .arg(formatNum(t.insertedChars))
            .arg(formatNum(t.deletedChars))
            .arg(formatNum(t.modifiedChars)))
        if (t.createdObjects || t.updatedObjects || t.deletedObjects) {
            parts.push(qsTr("对象 %1 创建 · %2 更新 · %3 删除")
                .arg(formatNum(t.createdObjects))
                .arg(formatNum(t.updatedObjects))
                .arg(formatNum(t.deletedObjects)))
        }
        if (t.linkedObjects || t.unlinkedObjects) {
            parts.push(qsTr("连接 %1 · 断开 %2")
                .arg(formatNum(t.linkedObjects))
                .arg(formatNum(t.unlinkedObjects)))
        }
        if (t.aiInputChars || t.aiOutputChars || t.aiDirectionOperations) {
            parts.push(qsTr("AI 输入 %1 · 输出 %2 字")
                .arg(formatNum(t.aiInputChars))
                .arg(formatNum(t.aiOutputChars)))
        }
        if (devices.length > 0)
            parts.push(qsTr("%1 台设备").arg(formatNum(devices.length)))
        return parts.join("  ·  ")
    }

    function starMapMetaLine() {
        if (!hasStarMap) return ""
        const s = starMap || ({})
        return qsTr("人工 %1 次 · AI %2 次 · 活跃 %3 · 共 %4 个星图")
            .arg(formatNum(s.humanOperations))
            .arg(formatNum(s.aiOperations))
            .arg(formatDuration(s.activeSeconds))
            .arg(formatNum(s.totalRecords))
    }

    // ── 贡献来源 ──
    RowLayout {
        Layout.fillWidth: true
        visible: root.hasContributions
        spacing: Kirigami.Units.smallSpacing

        Kirigami.Heading {
            level: 4
            text: qsTr("贡献来源")
            font.weight: Font.DemiBold
            color: Kirigami.Theme.textColor
        }

        Item { Layout.fillWidth: true }

        Label {
            text: root.scopeLabel(root.contributions ? root.contributions.historyScope : "")
            color: Kirigami.Theme.disabledTextColor
            font: Kirigami.Theme.smallFont
        }
    }

    RowLayout {
        Layout.fillWidth: true
        visible: root.hasContributions
        spacing: Kirigami.Units.largeSpacing

        ColumnLayout {
            Layout.fillWidth: true
            spacing: 0

            Label {
                Layout.fillWidth: true
                text: qsTr("当前保留")
                color: Kirigami.Theme.disabledTextColor
                font: Kirigami.Theme.smallFont
            }

            Kirigami.Heading {
                level: 4
                Layout.fillWidth: true
                text: root.formatNum(root.contributions ? root.contributions.retainedTotalChars : null) + " " + qsTr("字")
                color: Kirigami.Theme.textColor
                font.weight: Font.Bold
                elide: Text.ElideRight
            }
        }

        ColumnLayout {
            Layout.fillWidth: true
            spacing: 0

            Label {
                Layout.fillWidth: true
                text: qsTr("历史操作")
                color: Kirigami.Theme.disabledTextColor
                font: Kirigami.Theme.smallFont
            }

            Kirigami.Heading {
                level: 4
                Layout.fillWidth: true
                text: root.formatNum(root.totalCounts ? root.totalCounts.operations : null) + " " + qsTr("次")
                color: Kirigami.Theme.textColor
                font.weight: Font.DemiBold
                elide: Text.ElideRight
            }
        }
    }

    Label {
        Layout.fillWidth: true
        visible: root.hasContributions
        text: root.contributionMetaLine()
        color: Kirigami.Theme.disabledTextColor
        font: Kirigami.Theme.smallFont
        wrapMode: Text.WordWrap
    }

    ColumnLayout {
        Layout.fillWidth: true
        visible: root.actorRows.length > 0
        spacing: Kirigami.Units.smallSpacing

        Label {
            Layout.fillWidth: true
            text: qsTr("按作者")
            color: Kirigami.Theme.disabledTextColor
            font: Kirigami.Theme.smallFont
        }

        Repeater {
            model: root.actorRows

            delegate: RowLayout {
                required property var modelData
                Layout.fillWidth: true
                spacing: Kirigami.Units.smallSpacing

                Label {
                    Layout.fillWidth: true
                    text: modelData.title
                    color: Kirigami.Theme.textColor
                    font: Kirigami.Theme.smallFont
                    elide: Text.ElideRight
                }

                Label {
                    text: modelData.detail
                    color: Kirigami.Theme.textColor
                    font: Kirigami.Theme.smallFont
                }
            }
        }
    }

    ColumnLayout {
        Layout.fillWidth: true
        visible: root.objectTypeRows.length > 0
        spacing: Kirigami.Units.smallSpacing

        Label {
            Layout.fillWidth: true
            text: qsTr("按对象")
            color: Kirigami.Theme.disabledTextColor
            font: Kirigami.Theme.smallFont
        }

        Repeater {
            model: root.objectTypeRows

            delegate: RowLayout {
                required property var modelData
                Layout.fillWidth: true
                spacing: Kirigami.Units.smallSpacing

                Label {
                    Layout.fillWidth: true
                    text: modelData.title
                    color: Kirigami.Theme.textColor
                    font: Kirigami.Theme.smallFont
                    elide: Text.ElideRight
                }

                Label {
                    text: modelData.detail
                    color: Kirigami.Theme.textColor
                    font: Kirigami.Theme.smallFont
                }
            }
        }

        Label {
            Layout.fillWidth: true
            visible: root.hiddenObjectTypes > 0
            text: qsTr("另有 %1 类对象").arg(root.hiddenObjectTypes)
            color: Kirigami.Theme.disabledTextColor
            font: Kirigami.Theme.smallFont
        }
    }

    Rectangle {
        Layout.fillWidth: true
        implicitHeight: 1
        color: Kirigami.ColorUtils.linearInterpolation(Kirigami.Theme.backgroundColor,
                                                       Kirigami.Theme.textColor,
                                                       Kirigami.Theme.frameContrast)
        visible: root.hasContributions && root.hasStarMap
    }

    // ── 星图统计 ──
    RowLayout {
        Layout.fillWidth: true
        visible: root.hasStarMap
        spacing: Kirigami.Units.smallSpacing

        Kirigami.Heading {
            level: 4
            text: qsTr("星图统计")
            font.weight: Font.DemiBold
            color: Kirigami.Theme.textColor
        }

        Item { Layout.fillWidth: true }

        Label {
            text: root.scopeLabel(root.starMap ? root.starMap.historyScope : "")
            color: Kirigami.Theme.disabledTextColor
            font: Kirigami.Theme.smallFont
        }
    }

    RowLayout {
        Layout.fillWidth: true
        visible: root.hasStarMap
        spacing: Kirigami.Units.largeSpacing

        ColumnLayout {
            Layout.fillWidth: true
            spacing: 0

            Label {
                Layout.fillWidth: true
                text: qsTr("当前保留")
                color: Kirigami.Theme.disabledTextColor
                font: Kirigami.Theme.smallFont
            }

            Kirigami.Heading {
                level: 4
                Layout.fillWidth: true
                text: root.formatNum(root.starMap ? root.starMap.currentChars : null) + " " + qsTr("字")
                color: Kirigami.Theme.textColor
                font.weight: Font.Bold
                elide: Text.ElideRight
            }
        }

        ColumnLayout {
            Layout.fillWidth: true
            spacing: 0

            Label {
                Layout.fillWidth: true
                text: qsTr("累计操作")
                color: Kirigami.Theme.disabledTextColor
                font: Kirigami.Theme.smallFont
            }

            Kirigami.Heading {
                level: 4
                Layout.fillWidth: true
                text: root.formatNum(root.starMap ? root.starMap.totalOperations : null) + " " + qsTr("次")
                color: Kirigami.Theme.textColor
                font.weight: Font.DemiBold
                elide: Text.ElideRight
            }
        }
    }

    Label {
        Layout.fillWidth: true
        visible: root.hasStarMap
        text: root.starMapMetaLine()
        color: Kirigami.Theme.disabledTextColor
        font: Kirigami.Theme.smallFont
        wrapMode: Text.WordWrap
    }

    ColumnLayout {
        Layout.fillWidth: true
        visible: root.starMapRows.length > 0
        spacing: Kirigami.Units.smallSpacing

        Label {
            Layout.fillWidth: true
            text: qsTr("字数最多的星图")
            color: Kirigami.Theme.disabledTextColor
            font: Kirigami.Theme.smallFont
        }

        Repeater {
            model: root.starMapRows

            delegate: RowLayout {
                required property var modelData
                Layout.fillWidth: true
                spacing: Kirigami.Units.smallSpacing

                Label {
                    Layout.fillWidth: true
                    text: modelData.title
                    color: Kirigami.Theme.textColor
                    font: Kirigami.Theme.smallFont
                    elide: Text.ElideRight
                }

                Label {
                    text: modelData.detail
                    color: Kirigami.Theme.textColor
                    font: Kirigami.Theme.smallFont
                }
            }
        }

        Label {
            Layout.fillWidth: true
            visible: root.hiddenStarMaps > 0
            text: qsTr("另有 %1 个星图").arg(root.hiddenStarMaps)
            color: Kirigami.Theme.disabledTextColor
            font: Kirigami.Theme.smallFont
        }
    }
}
