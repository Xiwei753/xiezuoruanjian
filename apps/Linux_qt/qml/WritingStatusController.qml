// =============================================================================
// WritingStatusController.qml - 写作页底部状态栏的定时与请求逻辑
// =============================================================================
//
// 从 WritingWorkspace.qml 拆出：状态栏时钟、Core 写作统计请求、迟到结果过滤。
// 显示快照仍由宿主 WritingWorkspace 持有，本组件不复制业务状态。
// =============================================================================

import QtQuick

QtObject {
    id: root

    property var host: null

    property Timer clockTimer: Timer {
        interval: 30000
        repeat: true
        running: true
        onTriggered: {
            root.updateClockText()
            root.refreshWritingStatusData()
        }
    }

    // 连续切章只在最后一章停稳后刷新状态栏，避免每次点击都往 stats 队列
    // 塞一次整日汇总查询。
    property Timer statusRefreshTimer: Timer {
        interval: 320
        repeat: false
        onTriggered: root.refreshWritingStatusData()
    }

    function updateClockText() {
        var now = new Date()
        var hh = ("0" + now.getHours()).slice(-2)
        var mm = ("0" + now.getMinutes()).slice(-2)
        root.host.clockText = hh + ":" + mm
    }

    function scheduleWritingStatusRefresh() {
        root.statusRefreshTimer.restart()
    }

    // 一次性刷新状态栏的左段（速度）和中段（今日进度）。
    // Issue #935：同样改为异步请求——计算在 stats worker 串行队列里完成，
    // 结果经 editorBackendRef 的 writing_status_ready / writing_status_failed
    // 信号发回，requestId 过滤迟到结果；UI 线程不再同步扫描事件文件。
    // 中段用 Core 的「今日」汇总，不自己拼「今天是哪一天」：日历日语义
    // 只留在 Core 一处，端侧再拼一份本地日期会在凌晨提前清零。
    // 查询失败保持上一次的值，不清零——Core 拿不到不是"今天写了 0 字"。
    function refreshWritingStatusData() {
        var be = root.host.editorBackendRef
        if (!be || !root.host.workspaceProjectId) return
        root.host.statusRequestSerial += 1
        root.host.pendingStatusRequestId = root.host.statusRequestSerial
        // 只入队，不在 UI 线程等 result；worker 直接读 Core 已落盘统计生成
        // 「会话平均 + 今日汇总」，不等待前台时间切片积压，也不把旧 pending
        // proof map 当即时数据源（Issue #1075）。
        be.request_writing_status(root.host.statusRequestSerial, root.host.workspaceProjectId)
    }

    property Connections statusConnections: Connections {
        target: root.host ? root.host.editorBackendRef : null
        // Issue #1072：状态快照改为 JSON 文本，QML 侧解析一次。
        function onWriting_status_ready(requestId, statusJson) {
            if (requestId !== root.host.pendingStatusRequestId) return
            var status = null
            try {
                status = JSON.parse(statusJson)
            } catch (e) {
                status = null
            }
            if (status && status.sessionPace !== undefined) {
                root.host.sessionCharsPerHour = status.sessionPace ? (status.sessionPace.charsPerHour ?? null) : null
            }
            if (status && status.today && status.today.totalHumanTypedChars !== undefined) {
                root.host.todayTypedChars = status.today.totalHumanTypedChars
            }
        }
        function onWriting_status_failed(requestId, message) {
            if (requestId !== root.host.pendingStatusRequestId) return
            // 保留上一次的值，不清零；只记一笔便于诊断。
            console.warn("writing status refresh failed:", message)
        }
    }
}
