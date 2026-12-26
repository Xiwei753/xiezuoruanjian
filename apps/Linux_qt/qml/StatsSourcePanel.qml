// =============================================================================
// StatsSourcePanel.qml — 统计详情的贡献来源与星图统计
// =============================================================================
//
// 从 Explorer 快照里搬运 Core 已聚合好的来源/对象/AI/星图事实，只做格式化，
// 不在端侧重算。区段与数值按粗细/字号分层：标题加粗、主指标突出、明细弱化。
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

    readonly property var contributionLines: {
        if (!hasContributions) return []
        const t = totalCounts || ({})
        return [
            {
                "label": qsTr("当前保留"),
                "value": formatNum(contributions.retainedTotalChars) + " " + qsTr("字"),
                "primary": true
            },
            {
                "label": qsTr("历史操作"),
                "value": formatNum(t.operations) + " " + qsTr("次")
            },
            {
                "label": qsTr("增删改"),
                "value": qsTr("新增 %1 · 删除 %2 · 修改 %3 字")
                    .arg(formatNum(t.insertedChars))
                    .arg(formatNum(t.deletedChars))
                    .arg(formatNum(t.modifiedChars))
            },
            {
                "label": qsTr("对象"),
                "value": qsTr("创建 %1 · 更新 %2 · 删除 %3")
                    .arg(formatNum(t.createdObjects))
                    .arg(formatNum(t.updatedObjects))
                    .arg(formatNum(t.deletedObjects))
            },
            {
                "label": qsTr("连接"),
                "value": qsTr("连接 %1 · 断开 %2")
                    .arg(formatNum(t.linkedObjects))
                    .arg(formatNum(t.unlinkedObjects))
            },
            {
                "label": qsTr("AI 方向"),
                "value": qsTr("输入 %1 · 输出 %2 字 · 事件 %3")
                    .arg(formatNum(t.aiInputChars))
                    .arg(formatNum(t.aiOutputChars))
                    .arg(formatNum(t.aiDirectionOperations))
            }
        ]
    }

    readonly property var actorRows: {
        var rows = []
        for (var i = 0; i < actors.length; i++) {
            var item = actors[i] || ({})
            var counts = item.counts || ({})
            rows.push({
                "title": actorLabel(item.actor),
                "detail": qsTr("操作 %1 · 新增 %2 · 删除 %3 · 保留 %4 字")
                    .arg(formatNum(counts.operations))
                    .arg(formatNum(counts.insertedChars))
                    .arg(formatNum(counts.deletedChars))
                    .arg(formatNum(item.retainedChars))
            })
        }
        return rows
    }

    readonly property var objectTypeRows: {
        var rows = []
        for (var i = 0; i < objectTypes.length; i++) {
            var item = objectTypes[i] || ({})
            var counts = item.counts || ({})
            rows.push({
                "title": objectTypeLabel(item.objectType),
                "detail": qsTr("操作 %1 · 新增 %2 · 删除 %3 · 保留 %4 字")
                    .arg(formatNum(counts.operations))
                    .arg(formatNum(counts.insertedChars))
                    .arg(formatNum(counts.deletedChars))
                    .arg(formatNum(item.retainedChars))
            })
        }
        return rows
    }

    readonly property var deviceRows: {
        var rows = []
        for (var i = 0; i < devices.length; i++) {
            var item = devices[i] || ({})
            var counts = item.counts || ({})
            rows.push({
                "title": String(item.deviceId || qsTr("未知设备")),
                "detail": qsTr("操作 %1 · 新增 %2 · 删除 %3 · 修改 %4 字")
                    .arg(formatNum(counts.operations))
                    .arg(formatNum(counts.insertedChars))
                    .arg(formatNum(counts.deletedChars))
                    .arg(formatNum(counts.modifiedChars))
            })
        }
        return rows
    }

    readonly property var starMapLines: {
        if (!hasStarMap) return []
        const s = starMap || ({})
        return [
            {
                "label": qsTr("当前保留"),
                "value": formatNum(s.currentChars) + " " + qsTr("字"),
                "primary": true
            },
            {
                "label": qsTr("增删改"),
                "value": qsTr("新增 %1 · 删除 %2 · 修改 %3 字")
                    .arg(formatNum(s.insertedChars))
                    .arg(formatNum(s.deletedChars))
                    .arg(formatNum(s.modifiedChars))
            },
            {
                "label": qsTr("操作"),
                "value": qsTr("共 %1 次 · 人工 %2 · AI %3")
                    .arg(formatNum(s.totalOperations))
                    .arg(formatNum(s.humanOperations))
                    .arg(formatNum(s.aiOperations))
            },
            {
                "label": qsTr("活跃时长"),
                "value": formatDuration(s.activeSeconds)
            },
            {
                "label": qsTr("星图数"),
                "value": formatNum(s.totalRecords) + " " + qsTr("个")
            }
        ]
    }

    readonly property var starMapRows: {
        var rows = []
        for (var i = 0; i < starMaps.length; i++) {
            var item = starMaps[i] || ({})
            rows.push({
                "title": String(item.title || qsTr("未命名星图")),
                "detail": qsTr("当前 %1 字 · 操作 %2 · 活跃 %3")
                    .arg(formatNum(item.currentChars))
                    .arg(formatNum(item.totalOperations))
                    .arg(formatDuration(item.activeSeconds))
            })
        }
        return rows
    }

    spacing: Kirigami.Units.smallSpacing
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

    Repeater {
        model: root.contributionLines

        delegate: RowLayout {
            required property var modelData
            Layout.fillWidth: true
            spacing: Kirigami.Units.largeSpacing

            Label {
                Layout.preferredWidth: Math.round(Kirigami.Units.gridUnit * 7)
                text: modelData.label
                color: Kirigami.Theme.disabledTextColor
                font: Kirigami.Theme.smallFont
                elide: Text.ElideRight
            }

            Label {
                Layout.fillWidth: true
                text: modelData.value
                color: Kirigami.Theme.textColor
                font.weight: modelData.primary ? Font.DemiBold : Font.Normal
                wrapMode: Text.Wrap
            }
        }
    }

    ColumnLayout {
        Layout.fillWidth: true
        visible: root.actorRows.length > 0
        spacing: 2

        Label {
            text: qsTr("按作者")
            color: Kirigami.Theme.disabledTextColor
            font: Kirigami.Theme.smallFont
        }

        Repeater {
            model: root.actorRows
            delegate: Label {
                required property var modelData
                Layout.fillWidth: true
                text: modelData.title + " · " + modelData.detail
                color: Kirigami.Theme.textColor
                font: Kirigami.Theme.smallFont
                wrapMode: Text.Wrap
            }
        }
    }

    ColumnLayout {
        Layout.fillWidth: true
        visible: root.objectTypeRows.length > 0
        spacing: 2

        Label {
            text: qsTr("按对象类型")
            color: Kirigami.Theme.disabledTextColor
            font: Kirigami.Theme.smallFont
        }

        Repeater {
            model: root.objectTypeRows
            delegate: Label {
                required property var modelData
                Layout.fillWidth: true
                text: modelData.title + " · " + modelData.detail
                color: Kirigami.Theme.textColor
                font: Kirigami.Theme.smallFont
                wrapMode: Text.Wrap
            }
        }
    }

    ColumnLayout {
        Layout.fillWidth: true
        visible: root.deviceRows.length > 0
        spacing: 2

        Label {
            text: qsTr("设备")
            color: Kirigami.Theme.disabledTextColor
            font: Kirigami.Theme.smallFont
        }

        Repeater {
            model: root.deviceRows
            delegate: Label {
                required property var modelData
                Layout.fillWidth: true
                text: modelData.title + " · " + modelData.detail
                color: Kirigami.Theme.textColor
                font: Kirigami.Theme.smallFont
                elide: Text.ElideMiddle
            }
        }
    }

    Rectangle {
        Layout.fillWidth: true
        Layout.topMargin: Kirigami.Units.smallSpacing
        Layout.bottomMargin: Kirigami.Units.smallSpacing
        implicitHeight: 1
        visible: root.hasContributions && root.hasStarMap
        color: Kirigami.ColorUtils.linearInterpolation(Kirigami.Theme.backgroundColor,
                                                       Kirigami.Theme.textColor,
                                                       Kirigami.Theme.frameContrast)
    }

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

    Repeater {
        model: root.starMapLines

        delegate: RowLayout {
            required property var modelData
            Layout.fillWidth: true
            spacing: Kirigami.Units.largeSpacing

            Label {
                Layout.preferredWidth: Math.round(Kirigami.Units.gridUnit * 7)
                text: modelData.label
                color: Kirigami.Theme.disabledTextColor
                font: Kirigami.Theme.smallFont
                elide: Text.ElideRight
            }

            Label {
                Layout.fillWidth: true
                text: modelData.value
                color: Kirigami.Theme.textColor
                font.weight: modelData.primary ? Font.DemiBold : Font.Normal
                wrapMode: Text.Wrap
            }
        }
    }

    ColumnLayout {
        Layout.fillWidth: true
        visible: root.starMapRows.length > 0
        spacing: 2

        Label {
            text: qsTr("各星图")
            color: Kirigami.Theme.disabledTextColor
            font: Kirigami.Theme.smallFont
        }

        Repeater {
            model: root.starMapRows
            delegate: Label {
                required property var modelData
                Layout.fillWidth: true
                text: modelData.title + " · " + modelData.detail
                color: Kirigami.Theme.textColor
                font: Kirigami.Theme.smallFont
                wrapMode: Text.Wrap
            }
        }
    }
}
