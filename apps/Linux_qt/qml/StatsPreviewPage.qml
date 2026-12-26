// =============================================================================
// StatsPreviewPage.qml — 统计预览页面
// =============================================================================
//
// 层级：Linux_qt UI 层（QML 页面）
// 职责（Issue #946 / #960 / #976）：按宽屏手稿重做统计主体 ——
//   - 顶部生涯条：累积人工码字、首末记录日期、平均字/时、平均字/天、
//     已持续自然日历天数；点击原位展开「左纪录 / 右热力图」；
//   - 四个时段卡横排（近七天 / 近三十天 / 近半年 / 自选区间）；点一张后
//     四卡区域原位替换为「左摘要 / 中纪录 / 右热力图」，可返回四卡总览；
//   - 自选区间先弹起止日期 Dialog，确认后以实际区间请求；
//   - 统计主体横向填满导航与顶栏之外的主画布，不再套 Hub 的限宽阅读栏；
//   - 热力图只出现在展开区右侧，随当前区间切换日期，不再另占页底一行；
//   - 不展示折线趋势图与「详细统计」。
// 约束：
//   - 纯展示层：只消费 editorBackendRef 的 Explorer 快照，不读文件系统、
//     不做统计聚合（每日字数、纪录、热力强度、连续天数、逐日贡献明细全在 Core）；
//     字段缺失显示 "—"，不用 0 冒充。
//   - Explorer 异步请求用递增 requestId 过滤迟到结果；失败保留上次数据，
//     只提示本次读取失败；不在 UI 线程同步读盘（沿用 #935 的 worker 队列）。
//   - 打开/切换时段先同步展示当前 workspace 的 Explorer 内存缓存，再异步拉取
//     最新快照并更新缓存；主要数字用补间动画递增/递减，缺失字段仍显示 "—"。
//   - 一级导航由 CreativeHub 桌面外壳负责，本页不造手机式底栏。
// 历史：
//   - Issue #935：统计页改为「单次异步 dashboard 快照」。
//   - Issue #946：主体改用 Explorer 快照（生涯条 + 四卡 + 原位展开）。
//   - Issue #960：填满主画布，并按手稿恢复比例。
//   - Issue #976：右侧恢复为区间热力图，移除折线图、页底全年热力图与
//     折叠「详细统计」；逐日热力格随 Explorer 一次返回。
//   - Issue #980：移除页内追踪副标题，主体含底部陪伴条整体上移，横条下留白。
//   - Issue #1014：移除独立「贡献来源」卡；逐日 actor 操作明细随
//     contributions.dayActors 交给热力图，在选中日期后就地展示。
// =============================================================================

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

Rectangle {
    id: root
    required property var dt
    property var editorBackendRef: null
    property var starmapBackendRef: null
    property var appState: ({})

    // 同机 MCP / 其它进程写入后，Core 会在工作区事件流发布统计事件。
    // 首次轮询只建立偏移基线（页面打开时已主动请求快照），之后有事件才刷新。
    property double _workspaceEventOffset: 0
    property bool _workspaceEventBaselineReady: false
    property bool _componentReady: false
    readonly property bool visibleWhenReady: _componentReady && visible
    color: Kirigami.Theme.backgroundColor

    // ── Explorer 请求簿记：同一时刻只允许一个在途请求，用递增 requestId 丢弃迟到结果 ──
    property int requestSerial: 0
    property int activeRequestId: 0
    property var explorer: null
    property string statsError: ""

    // ── 页面选择状态 ──
    // selectedPeriod：当前选中时段；expandedPanel："" 四卡总览、"lifetime" 生涯，
    // 其余为原位展开的 preset。
    property string selectedPeriod: "last7Days"
    property string expandedPanel: ""
    property string startDate: ""
    property string endDate: ""

    // 点开时段卡后，短时间内原地再点一次应能缩回四卡总览；即使卡片展开后
    // 鼠标落点已经不在左侧摘要卡上（例如点的是中间/右侧卡），也按原点击位置判断。
    property point collapseGuardPoint: Qt.point(-1, -1)
    property bool collapseGuardArmed: false
    readonly property int collapseGuardRadius: Math.max(24, Math.round(Kirigami.Units.gridUnit * 1.5))

    MotionTokens { id: motion }

    // ── 数值补间：只在真实数值之间过渡；字段缺失/为 null 时保持 "—"，不伪造 0 ──
    property real _lifetimeTotalValue: 0
    property bool _lifetimeTotalValid: false
    property var _lifetimeTotalTarget: null
    property real _lifetimeAvgHourValue: 0
    property bool _lifetimeAvgHourValid: false
    property var _lifetimeAvgHourTarget: null
    property real _lifetimeAvgDayValue: 0
    property bool _lifetimeAvgDayValid: false
    property var _lifetimeAvgDayTarget: null
    property real _lifetimeDaysValue: 0
    property bool _lifetimeDaysValid: false
    property var _lifetimeDaysTarget: null

    NumberAnimation {
        id: lifetimeTotalAnim
        target: root
        property: "_lifetimeTotalValue"
        duration: motion.paneMs
        easing.type: Easing.OutCubic
    }

    NumberAnimation {
        id: lifetimeAvgHourAnim
        target: root
        property: "_lifetimeAvgHourValue"
        duration: motion.paneMs
        easing.type: Easing.OutCubic
    }

    NumberAnimation {
        id: lifetimeAvgDayAnim
        target: root
        property: "_lifetimeAvgDayValue"
        duration: motion.paneMs
        easing.type: Easing.OutCubic
    }

    NumberAnimation {
        id: lifetimeDaysAnim
        target: root
        property: "_lifetimeDaysValue"
        duration: motion.paneMs
        easing.type: Easing.OutCubic
    }

    // ── 桌面统计布局尺寸 ──
    // 宽屏展开区的最小可读高度；有余量时由 Layout.fillHeight 继续伸展。
    readonly property int detailMinHeight: Kirigami.Units.gridUnit * 20
    readonly property int lifetimeCollapsedHeight: Kirigami.Units.gridUnit * 7.5

    // 生涯条的展开/收起高度补间；与时段卡的淡入缩放共同时长。
    property real lifetimeReveal: root.expandedPanel === "lifetime" ? 1 : 0
    Behavior on lifetimeReveal {
        NumberAnimation { duration: motion.paneMs; easing.type: Easing.OutCubic }
    }
    readonly property real lifetimeCollapsedHeightPx: Math.max(root.lifetimeCollapsedHeight,
        Math.round(lifetimeHeaderRow.implicitHeight + Kirigami.Units.largeSpacing * 2))
    readonly property real lifetimeExpandedHeightPx: {
        const columnHeight = pageFlick.height - Kirigami.Units.gridUnit * 4
        const errorExtra = root.statsError.length > 0 ? 40 + Kirigami.Units.largeSpacing : 0
        return Math.max(Kirigami.Units.gridUnit * 26,
            Math.round(columnHeight - errorExtra - Kirigami.Units.largeSpacing * 2))
    }
    readonly property real lifetimeBoxHeight: lifetimeCollapsedHeightPx
        + (lifetimeExpandedHeightPx - lifetimeCollapsedHeightPx) * lifetimeReveal

    // 时段卡展开/收起用点击卡片矩形作为抽屉起点：展开时左缘往左、右缘往右，
    // 收起时反向缩回原卡片；起点在页面坐标、按 periodStage 局部坐标存。
    property rect drawerStartRect: Qt.rect(0, 0, 0, 0)
    property int drawerOriginIndex: -1
    property real drawerReveal: root.expandedPanel !== "" && root.expandedPanel !== "lifetime" ? 1 : 0
    Behavior on drawerReveal {
        NumberAnimation { duration: motion.paneMs; easing.type: Easing.OutCubic }
    }

    // ── 派生数据：字段缺失时退化为空，渲染层再决定显示 "—" ──
    readonly property var lifetime: explorer && explorer.lifetime ? explorer.lifetime : null
    // 总览可以保留最近快照，展开详情只消费自身时段的数据。
    readonly property var selected: {
        const snapshot = explorer ? explorer.selected : null
        const preset = detailPreset()
        if (!snapshot || snapshot.preset !== preset)
            return null
        if (preset === "custom" && (!snapshot.range
                || snapshot.range.startDate !== startDate || snapshot.range.endDate !== endDate))
            return null
        return snapshot
    }
    readonly property var selectedRecords: selected ? selected.records : null
    readonly property var contributions: selected && explorer.contributions ? explorer.contributions : null
    // 逐日 actor 明细（#1014）：只从 Core 的 contributions.dayActors 搬运，
    // 端侧不按区间总量拆日；旧快照没有该字段时为空数组。
    readonly property var contributionDays: contributions && contributions.dayActors ? contributions.dayActors : []
    // 与选中时段同区间的星图统计；旧快照没有该字段时为 null。
    readonly property var starMap: selected && explorer && explorer.starMap ? explorer.starMap : null
    readonly property string historyScope: explorer && explorer.historyScope ? String(explorer.historyScope) : ""
    // 首个快照到达前先摆四张空卡（只有预设名，数值显示 "—"）。
    readonly property var periodCards: explorer && explorer.periodCards && explorer.periodCards.length > 0
        ? explorer.periodCards
        : [
            { "preset": "last7Days" },
            { "preset": "last30Days" },
            { "preset": "last6Months" },
            { "preset": "custom" }
        ]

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

    function syncLifetimeAnimations() {
        var lifetime = root.lifetime
        root.animateMetric(lifetimeTotalAnim, "_lifetimeTotalValue",
                           "_lifetimeTotalValid", "_lifetimeTotalTarget",
                           root.val(lifetime, "totalHumanTypedChars"),
                           motion.paneMs)
        root.animateMetric(lifetimeAvgHourAnim, "_lifetimeAvgHourValue",
                           "_lifetimeAvgHourValid", "_lifetimeAvgHourTarget",
                           root.val(lifetime, "averageCharsPerHour"),
                           motion.paneMs)
        root.animateMetric(lifetimeAvgDayAnim, "_lifetimeAvgDayValue",
                           "_lifetimeAvgDayValid", "_lifetimeAvgDayTarget",
                           root.val(lifetime, "averageCharsPerDay"),
                           motion.paneMs)
        root.animateMetric(lifetimeDaysAnim, "_lifetimeDaysValue",
                           "_lifetimeDaysValid", "_lifetimeDaysTarget",
                           root.val(lifetime, "elapsedCalendarDays"),
                           motion.paneMs)
    }

    onLifetimeChanged: syncLifetimeAnimations()

    function formatNum(n) {
        if (n === null || n === undefined) return "—"
        var v = Number(n)
        return isNaN(v) ? "—" : v.toLocaleString()
    }

    // Core 已按真实计时样本返回字/时；这里只做展示，不再乘 60。
    function formatAveragePerHour(n) {
        if (n === null || n === undefined) return "—"
        var v = Number(n)
        if (isNaN(v)) return "—"
        return formatAverage(v)
    }

    // 已测量写作时长：秒 → 「X 时 Y 分」；无计时样本返回 "—"。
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

    // 平均值最多保留一位小数；null 显示 "—"，不伪造 0。
    function formatAverage(n) {
        if (n === null || n === undefined) return "—"
        var v = Number(n)
        if (isNaN(v)) return "—"
        return String(Math.round(v * 10) / 10)
    }

    function formatDate(iso) {
        if (!iso) return ""
        var parts = String(iso).split("-")
        if (parts.length !== 3) return String(iso)
        return Number(parts[0]) + "/" + Number(parts[1]) + "/" + Number(parts[2])
    }

    // Issue #1032：实测速度只以真实计时覆盖的输入为分子，展示覆盖字数 A/B。
    function coverageTextFor(obj) {
        return qsTr("计时覆盖 %1 / %2 字 · 会话用时 %3")
            .arg(root.formatNum(root.val(obj, "timedHumanTypedChars")))
            .arg(root.formatNum(root.val(obj, "totalHumanTypedChars")))
            .arg(root.formatMeasuredDuration(root.val(obj, "measuredWritingSeconds")))
    }

    function lifetimeRangeText() {
        if (!root.lifetime) return "—"
        var first = root.formatDate(root.lifetime.firstWritingDate)
        var last = root.formatDate(root.lifetime.lastWritingDate)
        if (first === "" && last === "") {
            return root.historyScope === "localEvents" ? qsTr("暂无本机记录") : qsTr("暂无记录")
        }
        return first + " – " + last
    }

    // 历史口径标注：Core 返回 localEvents / syncedDevices / partialSync，未知值不显示。
    function historyScopeText() {
        switch (root.historyScope) {
        case "localEvents": return qsTr("本机记录")
        case "syncedDevices": return qsTr("已同步设备记录")
        case "partialSync": return qsTr("同步不完整")
        }
        return ""
    }

    // 当前详情需要请求的 preset：生涯展开优先，其次展开的时段卡，最后是选中时段。
    function detailPreset() {
        if (root.expandedPanel === "lifetime") return "lifetime"
        if (root.expandedPanel !== "") return root.expandedPanel
        return root.selectedPeriod
    }

    function requestStats() {
        if (!root.editorBackendRef) return
        var preset = root.detailPreset()
        var customStart = ""
        var customEnd = ""
        if (preset === "custom") {
            // 还没有确认过自选区间就不发请求，交给日期 Dialog 先问区间。
            if (root.startDate === "" || root.endDate === "") return
            customStart = root.startDate
            customEnd = root.endDate
        }
        // 打开统计页/切换时段时先同步展示当前工作区的缓存快照，避免每次空屏
        // 等待；随后仍发请求拉取最新数据，结果回来后更新缓存并触发数字补间。
        if (typeof root.editorBackendRef.cached_writing_stats_explorer === "function") {
            var cachedRaw = root.editorBackendRef.cached_writing_stats_explorer(
                preset, customStart, customEnd)
            if (cachedRaw && cachedRaw.length > 0) {
                try {
                    var cached = JSON.parse(cachedRaw)
                    if (cached && typeof cached === "object")
                        root.explorer = cached
                } catch (e) {
                }
            }
        }
        root.requestSerial += 1
        root.activeRequestId = root.requestSerial
        root.statsError = ""
        root.editorBackendRef.request_writing_stats_explorer(root.activeRequestId, preset, customStart, customEnd)
    }

    // 后端返回 QString JSON；同时兼容直接返回对象的测试/旧桥接。
    function normalizeWorkspaceChangeResult(raw) {
        if (raw && raw.success !== undefined) return raw
        if (typeof raw === "string") {
            try {
                var parsed = JSON.parse(raw)
                if (parsed && parsed.success !== undefined) return parsed
            } catch (error) {
            }
        }
        return null
    }

    // 只消费 Core 事件流，不在 QML 读盘或自行聚合统计。
    function pollStatsWorkspaceChanges() {
        if (!root.starmapBackendRef) return
        var raw = root.starmapBackendRef.workspace_changes_since_json(root._workspaceEventOffset)
        var result = normalizeWorkspaceChangeResult(raw)
        if (!result || !result.success) return
        var page = result.data || {}
        root._workspaceEventOffset = Number(page.nextOffset || 0)
        root._workspaceEventBaselineReady = true
        var events = page.events || []
        for (var i = 0; i < events.length; i++) {
            var event = events[i]
            if (event.kind === "stats" || event.kind === "starmap"
                    || event.kind === "starmapStructure") {
                root.requestStats()
                return
            }
        }
    }

    function disarmCollapseGuard() {
        collapseGuardTimer.stop()
        root.collapseGuardArmed = false
    }

    function armCollapseGuardAt(x, y) {
        root.collapseGuardPoint = Qt.point(x, y)
        root.collapseGuardArmed = true
        collapseGuardTimer.restart()
    }

    function openPeriod(preset, clickX, clickY, cardX, cardY, cardWidth, cardHeight, originIndex) {
        root.disarmCollapseGuard()
        root.drawerOriginIndex = typeof originIndex === "number" ? originIndex : -1
        if (typeof cardX === "number" && typeof cardY === "number"
                && typeof cardWidth === "number" && typeof cardHeight === "number"
                && cardWidth > 0 && cardHeight > 0) {
            var stagePoint = periodStage.mapFromItem(root, cardX, cardY)
            root.drawerStartRect = Qt.rect(stagePoint.x, stagePoint.y, cardWidth, cardHeight)
        } else {
            root.drawerStartRect = Qt.rect(0, 0, periodStage.width, periodStage.height)
        }
        if (preset === "custom") {
            // 手稿约定：自选卡点开先弹起止日期 Dialog，确认后才以实际区间展开。
            customRangeDialog.prepare(root.startDate, root.endDate)
            customRangeDialog.open()
            return
        }
        root.selectedPeriod = preset
        root.expandedPanel = preset
        if (typeof clickX === "number" && typeof clickY === "number")
            root.armCollapseGuardAt(clickX, clickY)
        root.requestStats()
    }

    function collapsePanel() {
        root.disarmCollapseGuard()
        root.expandedPanel = ""
    }

    function toggleLifetime() {
        root.disarmCollapseGuard()
        if (root.expandedPanel === "lifetime") {
            root.expandedPanel = ""
            return
        }
        root.expandedPanel = "lifetime"
        root.requestStats()
    }

    function applyCustomRange(startIso, endIso) {
        root.disarmCollapseGuard()
        root.startDate = startIso
        root.endDate = endIso
        root.selectedPeriod = "custom"
        root.expandedPanel = "custom"
        root.requestStats()
    }

    // Wait for construction and visibility once; the hidden writing drawer
    // must not queue a full-workspace query before the user actually shows it.
    Component.onCompleted: {
        _componentReady = true
        syncLifetimeAnimations()
    }
    onVisibleWhenReadyChanged: if (visibleWhenReady) {
        _workspaceEventBaselineReady = false
        requestStats()
    }

    Timer {
        interval: 1500
        repeat: true
        running: root.visible && root.starmapBackendRef !== null
        onTriggered: root.pollStatsWorkspaceChanges()
    }

    // ── Explorer 快照按 requestId 过滤迟到结果 ──
    Connections {
        target: root.editorBackendRef

        // Issue #1072：信号参数统一成 JSON 文本（QJsonObject 无法跨
        // CXX-Qt 的 C++ 边界），QML 在这里解析一次。
        function onWriting_stats_explorer_ready(requestId, snapshotJson) {
            if (requestId !== root.activeRequestId) return
            try {
                root.explorer = JSON.parse(snapshotJson)
            } catch (e) {
                root.explorer = null
            }
            root.statsError = ""
        }

        function onWriting_stats_explorer_failed(requestId, message) {
            if (requestId !== root.activeRequestId) return
            // 保留旧总览和同范围的详情，别把上个范围的数字当成本次结果。
            root.statsError = String(message || qsTr("统计数据读取失败"))
        }
    }

    HubPageFrame {
        anchors.fill: parent
        dt: root.dt
        // Issue #960：统计页填满导航与顶栏之外的主画布，不再套限宽阅读栏。
        useFullContentWidth: true
        // Issue #980：统计页不再显示页内“统计 / 追踪你的写作节奏与习惯”头部，
        // 让生涯条、四张卡片和底部陪伴条整体上移。
        showHeader: false

        Flickable {
            id: pageFlick
            Layout.fillWidth: true
            Layout.fillHeight: true
            contentWidth: width
            contentHeight: pageColumn.height
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            // Issue #842：桌面鼠标左键不能按住空白处拖页面，保留滚轮/触摸板/滚动条。
            acceptedButtons: Qt.NoButton

            ColumnLayout {
                id: pageColumn
                width: pageFlick.width
                // Flickable 不是 Layout，可直接给高度；内容不足时略短于视口，
                // 使底部陪伴条下方留出自然空白（Issue #980）。
                height: Math.max(implicitHeight,
                                 pageFlick.height - Kirigami.Units.gridUnit * 4)
                spacing: Kirigami.Units.largeSpacing

                // ── 错误条：与正常数据无关，独立显示，不遮住上次快照 ──
                Rectangle {
                    Layout.fillWidth: true
                    visible: root.statsError.length > 0
                    implicitHeight: visible ? 40 : 0
                    color: Kirigami.Theme.negativeTextColor
                    radius: Kirigami.Units.cornerRadius

                    Label {
                        anchors.centerIn: parent
                        text: root.statsError
                        color: Kirigami.Theme.backgroundColor
                    }
                }

                // ── 生涯顶部条：收起时只显示摘要；展开后原位显示「左纪录 / 右热力图」──
                Kirigami.ShadowedRectangle {
                    id: lifetimeBox
                    Layout.fillWidth: true
                    Layout.preferredWidth: pageFlick.width
                    // 高度由 lifetimeReveal 驱动，收起与展开都要有完整的伸缩过渡。
                    Layout.preferredHeight: root.lifetimeBoxHeight
                    implicitHeight: root.lifetimeBoxHeight
                    radius: Kirigami.Units.cornerRadius
                    color: lifetimeHeaderMouse.containsMouse
                        ? Kirigami.ColorUtils.tintWithAlpha(Kirigami.Theme.alternateBackgroundColor, Kirigami.Theme.highlightColor, 0.1)
                        : Kirigami.Theme.alternateBackgroundColor
                    border.color: root.lifetimeReveal > 0 || lifetimeHeaderMouse.containsMouse
                        ? Kirigami.Theme.highlightColor
                        : Kirigami.ColorUtils.linearInterpolation(Kirigami.Theme.backgroundColor, Kirigami.Theme.textColor, Kirigami.Theme.frameContrast)
                    border.width: 1
                    Behavior on color { ColorAnimation { duration: motion.hoverMs } }
                    Behavior on border.color { ColorAnimation { duration: motion.hoverMs } }

                    ColumnLayout {
                        id: lifetimeColumn
                        anchors.fill: parent
                        anchors.margins: Kirigami.Units.largeSpacing
                        spacing: Kirigami.Units.largeSpacing
                        clip: true

                        Item {
                            Layout.fillWidth: true
                            implicitHeight: lifetimeHeaderRow.implicitHeight

                            RowLayout {
                                id: lifetimeHeaderRow
                                anchors.fill: parent
                                spacing: Kirigami.Units.largeSpacing

                                ColumnLayout {
                                    Layout.preferredWidth: implicitWidth
                                    spacing: 0

                                    Label {
                                        text: qsTr("生涯")
                                        color: Kirigami.Theme.disabledTextColor
                                        font: Kirigami.Theme.smallFont
                                    }

                                    Kirigami.Heading {
                                        level: 1
                                        Layout.fillWidth: true
                                        text: root.formatNum(root._lifetimeTotalValid
                                                             ? Math.round(root._lifetimeTotalValue)
                                                             : null) + " " + qsTr("字")
                                        color: Kirigami.Theme.textColor
                                        font.weight: Font.Bold
                                        elide: Text.ElideRight
                                    }
                                }

                                Item {
                                    Layout.fillWidth: true
                                }

                                ColumnLayout {
                                    Layout.preferredWidth: Math.min(parent.width * 0.58,
                                                                   Math.max(Kirigami.Units.gridUnit * 24, implicitWidth))
                                    spacing: 1

                                    Label {
                                        Layout.fillWidth: true
                                        text: root.lifetimeRangeText()
                                        color: Kirigami.Theme.textColor
                                        elide: Text.ElideRight
                                    }

                                    Label {
                                        Layout.fillWidth: true
                                        text: qsTr("平均 %1 字/时 · %2 字/天")
                                            .arg(root.formatAveragePerHour(root._lifetimeAvgHourValid
                                                                           ? root._lifetimeAvgHourValue
                                                                           : null))
                                            .arg(root.formatAverage(root._lifetimeAvgDayValid
                                                                    ? root._lifetimeAvgDayValue
                                                                    : null))
                                        color: Kirigami.Theme.textColor
                                        font.weight: Font.DemiBold
                                        elide: Text.ElideRight
                                    }

                                    Label {
                                        Layout.fillWidth: true
                                        text: root.coverageTextFor(root.lifetime)
                                        color: Kirigami.Theme.disabledTextColor
                                        font: Kirigami.Theme.smallFont
                                        elide: Text.ElideRight
                                    }

                                    Label {
                                        Layout.fillWidth: true
                                        text: qsTr("写作 %1 天 · 共计 %2 天")
                                            .arg(root.formatNum(root.val(root.lifetime, "writingDays")))
                                            .arg(root.formatNum(root._lifetimeDaysValid
                                                                ? Math.round(root._lifetimeDaysValue)
                                                                : null))
                                        color: Kirigami.Theme.disabledTextColor
                                        font: Kirigami.Theme.smallFont
                                        elide: Text.ElideRight
                                    }

                                    Label {
                                        Layout.fillWidth: true
                                        text: qsTr("逐字验证 %1 字")
                                            .arg(root.formatNum(root.val(root.lifetime, "verifiedTypedChars")))
                                        color: Kirigami.Theme.disabledTextColor
                                        font: Kirigami.Theme.smallFont
                                        elide: Text.ElideRight
                                    }

                                    // 历史口径来自 Core：本机 / 已同步设备 / 同步不完整，不因打开同步开关就宣称全量。
                                    Label {
                                        Layout.fillWidth: true
                                        visible: root.historyScopeText() !== ""
                                        text: root.historyScopeText()
                                        color: Kirigami.Theme.disabledTextColor
                                        font: Kirigami.Theme.smallFont
                                        elide: Text.ElideRight
                                    }
                                }

                                Label {
                                    Layout.alignment: Qt.AlignVCenter
                                    text: root.expandedPanel === "lifetime" ? "▲" : "▼"
                                    color: Kirigami.Theme.disabledTextColor
                                }
                            }

                            MouseArea {
                                id: lifetimeHeaderMouse
                                anchors.fill: parent
                                hoverEnabled: true
                                cursorShape: Qt.PointingHandCursor
                                onClicked: root.toggleLifetime()
                            }
                        }

                        // 桌面生涯展开固定为双列；窗口较窄时只滚动此局部内容。
                        Flickable {
                            id: lifetimeDetailFlick
                            Layout.fillWidth: true
                            Layout.fillHeight: true
                            Layout.minimumHeight: 0
                            visible: root.lifetimeReveal > 0
                            opacity: root.lifetimeReveal
                            clip: true
                            acceptedButtons: Qt.NoButton
                            contentWidth: Math.max(width, lifetimeDetailGrid.implicitWidth)
                            contentHeight: height
                            boundsBehavior: Flickable.StopAtBounds
                            ScrollBar.horizontal: ScrollBar {
                                policy: lifetimeDetailFlick.contentWidth > lifetimeDetailFlick.width
                                        ? ScrollBar.AsNeeded : ScrollBar.AlwaysOff
                            }

                            GridLayout {
                                id: lifetimeDetailGrid
                                width: lifetimeDetailFlick.contentWidth
                                height: lifetimeDetailFlick.height
                                columns: 2
                                columnSpacing: Kirigami.Units.largeSpacing
                                rowSpacing: Kirigami.Units.largeSpacing

                                ScrollView {
                                    id: lifetimeFactsScroll
                                    Layout.fillWidth: true
                                    Layout.fillHeight: true
                                    Layout.minimumWidth: Kirigami.Units.gridUnit * 18
                                    Layout.preferredWidth: 42
                                    clip: true
                                    ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
                                    ScrollBar.vertical.policy: ScrollBar.AsNeeded

                                    ColumnLayout {
                                        width: lifetimeFactsScroll.availableWidth
                                        spacing: Kirigami.Units.largeSpacing

                                        StatsRecordPanel {
                                            Layout.fillWidth: true
                                            records: root.selectedRecords
                                            flat: true
                                        }

                                        StatsSourcePanel {
                                            Layout.fillWidth: true
                                            contributions: root.contributions
                                            starMap: root.starMap
                                        }
                                    }
                                }

                                StatsCalendarHeatmap {
                                    Layout.fillWidth: true
                                    Layout.fillHeight: true
                                    Layout.minimumWidth: Kirigami.Units.gridUnit * 23
                                    Layout.preferredWidth: 58
                                    startDate: root.selected && root.selected.range ? root.selected.range.startDate : ""
                                    endDate: root.selected && root.selected.range ? root.selected.range.endDate : ""
                                    days: root.selected && root.selected.heatmapDays ? root.selected.heatmapDays : []
                                    dayDetails: root.contributionDays
                                    hasContributionData: root.contributions !== null
                                    historyScope: root.historyScope
                                }
                            }
                        }
                    }
                }

                // ── 宽屏：四卡横排总览，点一张原位展开三栏（生涯展开在顶部条内）──
                Item {
                    id: periodStage
                    Layout.fillWidth: true
                    // 总览/时段展开吃掉视口余量；生涯伸缩期间淡出并让出高度。
                    Layout.fillHeight: true
                    Layout.minimumHeight: root.lifetimeReveal > 0 ? 0
                        : (root.expandedPanel === "" ? Kirigami.Units.gridUnit * 16 : root.detailMinHeight)
                    implicitHeight: root.lifetimeReveal > 0 ? 0
                        : (root.expandedPanel === "" ? Kirigami.Units.gridUnit * 16 : root.detailMinHeight)
                    visible: root.lifetimeReveal < 1
                    opacity: 1 - root.lifetimeReveal
                    clip: true
                    // 生涯展开时把下方时段卡整体向下推走；收起时拉回原位。
                    transform: Translate {
                        y: root.lifetimeReveal * Kirigami.Units.gridUnit * 5
                    }

                    readonly property bool detailTarget: root.expandedPanel !== ""
                        && root.expandedPanel !== "lifetime"
                    readonly property rect fromRect: root.drawerStartRect.width > 0
                        ? root.drawerStartRect : Qt.rect(0, 0, width, height)
                    readonly property real drawerX: fromRect.x * (1 - root.drawerReveal)
                    readonly property real drawerY: fromRect.y * (1 - root.drawerReveal)
                    readonly property real drawerWidth: fromRect.width
                        + (width - fromRect.width) * root.drawerReveal
                    readonly property real drawerHeight: fromRect.height
                        + (height - fromRect.height) * root.drawerReveal

                    Flickable {
                        id: periodCardsFlick
                        anchors.fill: parent
                        visible: !periodStage.detailTarget || root.drawerReveal < 1
                        clip: true
                        acceptedButtons: Qt.NoButton
                        contentWidth: Math.max(width, periodCardGrid.implicitWidth)
                        contentHeight: height
                        boundsBehavior: Flickable.StopAtBounds
                        ScrollBar.horizontal: ScrollBar {
                            policy: periodCardsFlick.contentWidth > periodCardsFlick.width
                                    ? ScrollBar.AsNeeded : ScrollBar.AlwaysOff
                        }

                        GridLayout {
                            id: periodCardGrid
                            width: periodCardsFlick.contentWidth
                            height: periodCardsFlick.height
                            columns: 4
                            columnSpacing: Kirigami.Units.largeSpacing
                            rowSpacing: Kirigami.Units.largeSpacing

                            Repeater {
                                // 固定 4 个槽位，刷新快照时复用 delegate，数字从旧值补间到新值。
                                model: 4

                                delegate: StatsPeriodCard {
                                    id: periodCard
                                    required property int index
                                    readonly property int drawerDirection: root.drawerOriginIndex < 0 ? 0
                                        : (index < root.drawerOriginIndex ? -1
                                            : (index > root.drawerOriginIndex ? 1 : 0))
                                    Layout.fillWidth: true
                                    Layout.fillHeight: true
                                    Layout.minimumWidth: Kirigami.Units.gridUnit * 12
                                    Layout.preferredHeight: Kirigami.Units.gridUnit * 18
                                    periodSummary: root.periodCards[index] || null
                                    expanded: false
                                    pageRoot: root
                                    // 展开时其余卡片被抽屉往左右两边挤开，收起时滑回原位。
                                    transform: Translate {
                                        x: periodCard.drawerDirection
                                            * (periodCard.width * 0.35 + Kirigami.Units.gridUnit)
                                            * root.drawerReveal
                                    }
                                    opacity: drawerDirection === 0
                                        ? 1 : Math.max(0, 1 - root.drawerReveal * 1.15)
                                    onClicked: function(clickX, clickY, cardX, cardY,
                                                        cardWidth, cardHeight) {
                                        root.openPeriod(periodSummary ? periodSummary.preset : "",
                                                        clickX, clickY, cardX, cardY,
                                                        cardWidth, cardHeight, index)
                                    }
                                }
                            }
                        }
                    }

                    Kirigami.ShadowedRectangle {
                        x: periodStage.drawerX
                        y: periodStage.drawerY
                        width: periodStage.drawerWidth
                        height: periodStage.drawerHeight
                        visible: periodStage.detailTarget || root.drawerReveal > 0
                        clip: true
                        color: Kirigami.Theme.alternateBackgroundColor
                        radius: Kirigami.Units.cornerRadius
                        // 选中时段的亮边框放在整张展开大框上，展开前后框体尺寸
                        // 有明显变化；左侧摘要列只保留内容，不再套一层小框。
                        border.color: Kirigami.Theme.highlightColor
                        border.width: 1

                        Flickable {
                            id: periodDetailFlick
                            anchors.fill: parent
                            clip: true
                            acceptedButtons: Qt.NoButton
                            contentWidth: Math.max(width, periodDetailRow.implicitWidth
                                                   + Kirigami.Units.largeSpacing * 2)
                            contentHeight: height
                            boundsBehavior: Flickable.StopAtBounds
                            ScrollBar.horizontal: ScrollBar {
                                policy: periodDetailFlick.contentWidth > periodDetailFlick.width
                                        ? ScrollBar.AsNeeded : ScrollBar.AlwaysOff
                            }

                            RowLayout {
                                id: periodDetailRow
                                x: Kirigami.Units.largeSpacing
                                y: Kirigami.Units.largeSpacing
                                width: Math.max(periodDetailFlick.width - Kirigami.Units.largeSpacing * 2,
                                                implicitWidth)
                                height: Math.max(0, periodDetailFlick.height - Kirigami.Units.largeSpacing * 2)
                                spacing: Kirigami.Units.largeSpacing

                                // 左：当前时段摘要；点它返回四卡总览。
                                StatsPeriodCard {
                                    Layout.fillWidth: true
                                    Layout.fillHeight: true
                                    Layout.minimumWidth: Kirigami.Units.gridUnit * 18
                                    Layout.preferredWidth: 24
                                    periodSummary: root.selected
                                    expanded: true
                                    pageRoot: root
                                    onClicked: root.collapsePanel()
                                }

                                // 中：纪录 + 贡献来源 / 星图统计；背景与边界由整张展开卡统一提供。
                                ScrollView {
                                    id: periodFactsScroll
                                    Layout.fillWidth: true
                                    Layout.fillHeight: true
                                    Layout.minimumWidth: Kirigami.Units.gridUnit * 21
                                    Layout.preferredWidth: 32
                                    clip: true
                                    ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
                                    ScrollBar.vertical.policy: ScrollBar.AsNeeded

                                    ColumnLayout {
                                        width: periodFactsScroll.availableWidth
                                        spacing: Kirigami.Units.largeSpacing

                                        StatsRecordPanel {
                                            Layout.fillWidth: true
                                            records: root.selectedRecords
                                            flat: true
                                        }

                                        StatsSourcePanel {
                                            Layout.fillWidth: true
                                            contributions: root.contributions
                                            starMap: root.starMap
                                        }
                                    }
                                }

                                // 右：七天时用逐日柱状图，其他区间保持热力图。
                                StatsCalendarHeatmap {
                                    Layout.fillWidth: true
                                    Layout.fillHeight: true
                                    Layout.minimumWidth: Kirigami.Units.gridUnit * 23
                                    Layout.preferredWidth: 44
                                    startDate: root.selected && root.selected.range ? root.selected.range.startDate : ""
                                    endDate: root.selected && root.selected.range ? root.selected.range.endDate : ""
                                    days: root.selected && root.selected.heatmapDays ? root.selected.heatmapDays : []
                                    weeklyBars: !!root.selected && root.selected.preset === "last7Days"
                                    periodSummary: root.selected
                                    dayDetails: root.contributionDays
                                    hasContributionData: root.contributions !== null
                                    historyScope: root.historyScope
                                }
                            }
                        }
                    }
                }

                // ── 底部陪伴条：口径是自然日历跨度，不是实际写作天数 ──
                Kirigami.ShadowedRectangle {
                    Layout.fillWidth: true
                    // 生涯展开时不保留陪伴条；随高度过渡一起淡出并收掉自身高度。
                    visible: root.lifetimeReveal < 1
                    opacity: 1 - root.lifetimeReveal
                    Layout.minimumHeight: 0
                    Layout.preferredHeight: Kirigami.Units.gridUnit * 4 * (1 - root.lifetimeReveal)
                    clip: true
                    radius: Kirigami.Units.cornerRadius
                    color: Kirigami.Theme.alternateBackgroundColor
                    border.color: Kirigami.ColorUtils.linearInterpolation(Kirigami.Theme.backgroundColor, Kirigami.Theme.textColor, Kirigami.Theme.frameContrast)
                    border.width: 1

                    Kirigami.Heading {
                        anchors.centerIn: parent
                        level: 3
                        text: qsTr("素笺写作已陪伴您 %1 天").arg(root.formatNum(root._lifetimeDaysValid
                                                                             ? Math.round(root._lifetimeDaysValue)
                                                                             : null))
                        color: Kirigami.Theme.textColor
                    }
                }

            }
        }
    }

    // 展开时段卡后的短时原地复点：鼠标没离开原落点附近时，第二次点击缩回总览。
    // 覆盖区只占原点击点周围一小块，不拦截页面其他位置的点击。
    MouseArea {
        id: collapseGuardArea
        visible: root.collapseGuardArmed
        enabled: root.collapseGuardArmed
        z: 1000
        width: root.collapseGuardRadius * 2
        height: root.collapseGuardRadius * 2
        x: Math.round(root.collapseGuardPoint.x - width / 2)
        y: Math.round(root.collapseGuardPoint.y - height / 2)
        hoverEnabled: false
        acceptedButtons: Qt.LeftButton
        cursorShape: Qt.PointingHandCursor
        onClicked: root.collapsePanel()
    }

    Timer {
        id: collapseGuardTimer
        // 「几秒内」的窗口；到期后不再把原落点附近的再次点击当作缩回操作。
        interval: 3000
        repeat: false
        onTriggered: root.disarmCollapseGuard()
    }

    // ── 自选区间 Dialog：确认起止日期后按实际区间请求 ──
    MotionDialog {
        id: customRangeDialog
        title: qsTr("选择自选区间")
        modal: true
        anchors.centerIn: Overlay.overlay
        width: parent ? Math.min(parent.width - Kirigami.Units.largeSpacing * 2, Kirigami.Units.gridUnit * 22) : Kirigami.Units.gridUnit * 22
        standardButtons: Dialog.NoButton

        property date startValue: new Date()
        property date endValue: new Date()

        function localDate(year, month, day) {
            var date = new Date(2000, 0, 1)
            date.setFullYear(year, month, day)
            return date
        }

        function dateFromIso(iso) {
            if (!iso) return null
            var parts = String(iso).split("-")
            if (parts.length !== 3) return null
            var d = localDate(Number(parts[0]), Number(parts[1]) - 1, Number(parts[2]))
            return isNaN(d.getTime()) ? null : d
        }

        function isoFromDate(d) {
            var y = String(d.getFullYear()).padStart(4, "0")
            var m = String(d.getMonth() + 1)
            if (m.length < 2) m = "0" + m
            var day = String(d.getDate())
            if (day.length < 2) day = "0" + day
            return y + "-" + m + "-" + day
        }

        function prepare(startIso, endIso) {
            var now = new Date()
            var end = dateFromIso(endIso) || localDate(now.getFullYear(), now.getMonth(), now.getDate())
            var start = dateFromIso(startIso) || localDate(end.getFullYear(), end.getMonth(), end.getDate() - 6)
            startValue = start
            endValue = end
            customRangeError.text = ""
        }

        ColumnLayout {
            width: parent.width
            spacing: Kirigami.Units.smallSpacing

            RowLayout {
                Layout.fillWidth: true
                spacing: Kirigami.Units.smallSpacing

                Label {
                    Layout.fillWidth: true
                    text: qsTr("开始日期")
                    color: Kirigami.Theme.disabledTextColor
                }

                Button {
                    text: customRangeDialog.isoFromDate(customRangeDialog.startValue)
                    Accessible.name: qsTr("开始日期：%1").arg(text)
                    onClicked: datePicker.openFor(true)
                }
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: Kirigami.Units.smallSpacing

                Label {
                    Layout.fillWidth: true
                    text: qsTr("结束日期")
                    color: Kirigami.Theme.disabledTextColor
                }

                Button {
                    text: customRangeDialog.isoFromDate(customRangeDialog.endValue)
                    Accessible.name: qsTr("结束日期：%1").arg(text)
                    onClicked: datePicker.openFor(false)
                }
            }

            Label {
                id: customRangeError
                Layout.fillWidth: true
                visible: text.length > 0
                text: ""
                color: Kirigami.Theme.negativeTextColor
                wrapMode: Text.Wrap
            }
        }

        footer: DialogButtonBox {
            Button {
                text: qsTr("取消")
                DialogButtonBox.buttonRole: DialogButtonBox.RejectRole
            }
            // 用 ActionRole：AcceptRole 会自动发出 accepted() 并让 Dialog 关闭，
            // 校验失败时再 return 也拦不住；改为 ActionRole 后由 onClicked 全权处理。
            Button {
                text: qsTr("确定")
                highlighted: true
                DialogButtonBox.buttonRole: DialogButtonBox.ActionRole
                onClicked: {
                    if (customRangeDialog.startValue > customRangeDialog.endValue) {
                        customRangeError.text = qsTr("开始日期需早于或等于结束日期")
                        return
                    }
                    root.applyCustomRange(
                        customRangeDialog.isoFromDate(customRangeDialog.startValue),
                        customRangeDialog.isoFromDate(customRangeDialog.endValue))
                    customRangeDialog.close()
                }
            }
        }
    }

    // 使用 Qt 日历控件及应用自身翻译，避免依赖宿主额外注入 KDE 翻译函数。
    MotionDialog {
        id: datePicker
        modal: true
        focus: true
        anchors.centerIn: Overlay.overlay
        width: customRangeDialog.width
        title: choosingStart ? qsTr("选择开始日期") : qsTr("选择结束日期")

        property bool choosingStart: true
        property date candidate: new Date()
        property int displayMonth: 0
        property int displayYear: 2000

        function openFor(start) {
            choosingStart = start
            candidate = start ? customRangeDialog.startValue : customRangeDialog.endValue
            displayMonth = candidate.getMonth()
            displayYear = candidate.getFullYear()
            open()
        }

        function moveMonth(step) {
            var date = customRangeDialog.localDate(displayYear, displayMonth + step, 1)
            displayMonth = date.getMonth()
            displayYear = date.getFullYear()
        }

        ColumnLayout {
            width: parent.width
            RowLayout {
                Layout.fillWidth: true
                ToolButton {
                    text: "‹"
                    Accessible.name: qsTr("上个月")
                    enabled: datePicker.displayYear > yearSelector.from || datePicker.displayMonth > 0
                    onClicked: datePicker.moveMonth(-1)
                }
                ComboBox {
                    Layout.fillWidth: true
                    Accessible.name: qsTr("月份")
                    model: Array.from({ length: 12 }, (_, month) => dateGrid.locale.standaloneMonthName(month))
                    currentIndex: datePicker.displayMonth
                    onActivated: function(index) { datePicker.displayMonth = index }
                }
                SpinBox {
                    id: yearSelector
                    Accessible.name: qsTr("年份")
                    from: 1
                    to: 9999
                    value: datePicker.displayYear
                    editable: true
                    textFromValue: function(value) { return String(value) }
                    onValueModified: datePicker.displayYear = value
                }
                ToolButton {
                    text: "›"
                    Accessible.name: qsTr("下个月")
                    enabled: datePicker.displayYear < yearSelector.to || datePicker.displayMonth < 11
                    onClicked: datePicker.moveMonth(1)
                }
            }
            DayOfWeekRow {
                Layout.fillWidth: true
                locale: dateGrid.locale
                spacing: dateGrid.spacing
            }
            MonthGrid {
                id: dateGrid
                Layout.fillWidth: true
                Layout.preferredHeight: Kirigami.Units.gridUnit * 12
                month: datePicker.displayMonth
                year: datePicker.displayYear
                delegate: ToolButton {
                    required property var model
                    readonly property date day: customRangeDialog.localDate(model.year, model.month, model.day)
                    enabled: model.month === dateGrid.month
                    opacity: enabled ? 1 : 0
                    text: dateGrid.locale.toString(model.day)
                    Accessible.name: dateGrid.locale.toString(day, Locale.LongFormat)
                    highlighted: day.getTime() === datePicker.candidate.getTime()
                    onClicked: datePicker.candidate = day
                }
            }
        }
        footer: DialogButtonBox {
            Button {
                text: qsTr("取消")
                DialogButtonBox.buttonRole: DialogButtonBox.RejectRole
            }
            Button {
                text: qsTr("选择")
                highlighted: true
                DialogButtonBox.buttonRole: DialogButtonBox.AcceptRole
            }
        }
        onAccepted: {
            if (choosingStart)
                customRangeDialog.startValue = candidate
            else
                customRangeDialog.endValue = candidate
        }
    }
}
