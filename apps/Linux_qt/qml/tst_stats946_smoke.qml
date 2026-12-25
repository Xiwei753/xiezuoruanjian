import QtQuick
import QtQuick.Controls
import QtTest

TestCase {
    id: testCase
    name: "Stats946Smoke"

    property var window: null
    property var dt: null

    function init() {
        dt = Qt.createComponent("DesignTokens.qml").createObject(testCase)
        window = Qt.createQmlObject("import QtQuick; Window { visible: true; width: 1280; height: 800 }", testCase)
    }

    function cleanup() {
        if (window) { window.destroy(); window = null; }
        if (dt) { dt.destroy(); dt = null; }
    }

    function createPage(options) {
        let component = Qt.createComponent("StatsPreviewPage.qml")
        verify(component.status === Component.Ready, component.errorString())
        let properties = Object.assign({ "dt": dt, "width": 1280, "height": 800 }, options || {})
        let page = component.createObject(window.contentItem, properties)
        verify(page !== null, component.errorString())
        return page
    }

    function test_hidden_page_requests_only_when_shown() {
        let backend = createFakeBackend()
        let page = createPage({ "visible": false, "editorBackendRef": backend })
        compare(backend.lastRequestId, 0)
        page.visible = true
        compare(backend.lastRequestId, 1)
        page.visible = false
        compare(backend.lastRequestId, 1)
        page.visible = true
        compare(backend.lastRequestId, 2)
        page.openPeriod("last30Days")
        compare(backend.lastRequestId, 3)
        compare(backend.lastPreset, "last30Days")
        page.destroy()
    }

    function test_initially_visible_page_requests_once() {
        let backend = createFakeBackend()
        let page = createPage({ "editorBackendRef": backend })
        compare(backend.lastRequestId, 1)
        page.destroy()
    }

    function visibleRangeChart(item) {
        if (!item.visible)
            return null
        if (item.weeklyBars !== undefined && item.barDays !== undefined)
            return item
        let children = item.children || []
        for (let i = 0; i < children.length; i++) {
            let chart = visibleRangeChart(children[i])
            if (chart !== null)
                return chart
        }
        return null
    }

    function test_overview_period_and_lifetime_states() {
        let page = createPage()
        compare(page.expandedPanel, "", "starts on the four-card overview")

        page.expandedPanel = "last7Days"
        compare(page.detailPreset(), "last7Days")
        tryVerify(() => {
            let chart = visibleRangeChart(page)
            return chart !== null && chart.height > 0
        })

        page.expandedPanel = "lifetime"
        compare(page.detailPreset(), "lifetime")

        page.collapsePanel()
        compare(page.expandedPanel, "")

        page.destroy()
    }

    function test_lifetime_expand_changes_frame_height() {
        let page = createPage()
        let collapsedHeight = page.lifetimeBoxHeight
        page.expandedPanel = "lifetime"
        tryVerify(() => page.lifetimeReveal === 1)
        verify(page.lifetimeBoxHeight > collapsedHeight + 10)
        page.collapsePanel()
        tryVerify(() => page.lifetimeReveal === 0)
        compare(Math.round(page.lifetimeBoxHeight), Math.round(collapsedHeight))
        page.destroy()
    }

    function test_repeat_click_near_open_point_collapses_period() {
        let page = createPage()
        page.openPeriod("last30Days", 200, 120)
        compare(page.expandedPanel, "last30Days")
        compare(page.collapseGuardArmed, true)
        compare(page.collapseGuardPoint.x, 200)
        compare(page.collapseGuardPoint.y, 120)
        // 没移动鼠标、短时间内原地复点：应缩回四卡总览。
        mouseClick(page, 200, 120)
        compare(page.expandedPanel, "")
        compare(page.collapseGuardArmed, false)
        page.destroy()
    }

    function test_custom_range_dialog_opens() {
        let page = createPage()
        page.openPeriod("custom")
        // 自选卡点开必须先弹起止日期 Dialog，而不是直接按旧区间请求。
        compare(page.startDate, "")
        compare(page.endDate, "")
        page.destroy()
    }

    // 自选区间 Dialog 藏在页面 resources 里（非可视对象），按特征找到它。
    function customRangeDialogOf(page) {
        for (let i = 0; i < page.resources.length; i++) {
            let r = page.resources[i]
            if (r && typeof r.prepare === "function" && r.footer !== undefined)
                return r
        }
        return null
    }

    function footerButtonByRole(dialog, role) {
        for (let i = 0; i < dialog.footer.contentChildren.length; i++) {
            let b = dialog.footer.contentChildren[i]
            if (b.DialogButtonBox.buttonRole === role)
                return b
        }
        return null
    }

    function firstHiddenTextItem(item) {
        let kids = item ? (item.children || []) : []
        for (let i = 0; i < kids.length; i++) {
            let k = kids[i]
            if (k.text !== undefined && k.visible === false)
                return k
            let found = firstHiddenTextItem(k)
            if (found) return found
        }
        return null
    }

    // 回归守卫（Issue #946）：AcceptRole 会自动发出 accepted() 让 Dialog 关闭，
    // 非法区间的错误提示因此看不到；「确定」必须是 ActionRole，校验只由 onClicked 决定。
    function test_custom_range_confirm_role_and_validation() {
        let backend = createFakeBackend()
        let page = createPage()
        page.editorBackendRef = backend
        page.openPeriod("custom")
        let dialog = customRangeDialogOf(page)
        verify(dialog !== null, "custom range dialog must be a page resource")
        tryCompare(dialog, "visible", true)

        compare(footerButtonByRole(dialog, DialogButtonBox.AcceptRole), null,
                "confirm must not use AcceptRole (it would auto-close the dialog)")
        let confirm = footerButtonByRole(dialog, DialogButtonBox.ActionRole)
        verify(confirm !== null, "confirm button must be ActionRole")
        verify(footerButtonByRole(dialog, DialogButtonBox.RejectRole) !== null,
               "cancel button keeps RejectRole")

        let errorLabel = firstHiddenTextItem(dialog.contentItem)
        verify(errorLabel !== null, "error label starts hidden")

        // 非法区间：校验拒绝后弹窗保持打开、只显示错误、不发请求。
        dialog.startValue = new Date(2026, 0, 1)
        dialog.endValue = new Date(2025, 0, 1)
        mouseClick(confirm)
        compare(dialog.visible, true, "invalid range must keep the dialog open")
        compare(backend.lastRequestId, 0, "invalid range must not request stats")
        compare(errorLabel.visible, true)
        verify(errorLabel.text.length > 0, "invalid range must show an error message")

        // 合法区间：onClicked 内显式关闭并发起自选区间请求。
        dialog.startValue = new Date(2025, 0, 1)
        dialog.endValue = new Date(2025, 1, 1)
        mouseClick(confirm)
        tryCompare(dialog, "visible", false)
        compare(backend.lastPreset, "custom")
        compare(backend.lastStart, "2025-01-01")
        compare(backend.lastEnd, "2025-02-01")

        page.destroy()
        backend.destroy()
    }

    function test_heatmap_component_uses_explicit_range() {
        let component = Qt.createComponent("StatsCalendarHeatmap.qml")
        verify(component.status === Component.Ready, component.errorString())
        let heatmap = component.createObject(window.contentItem, {
            "width": 480,
            "height": 260,
            "startDate": "2026-10-12",
            "endDate": "2026-10-18",
            "days": [
                { "date": "2026-10-12", "humanTypedChars": 512, "intensity": 2, "status": "known" },
                { "date": "2026-10-14", "humanTypedChars": 906, "intensity": 4, "status": "known" }
            ]
        })
        verify(heatmap !== null, component.errorString())
        compare(heatmap.hasData, true)
        compare(heatmap.writingDays, 2)
        compare(heatmap.dayByDate["2026-10-14"].humanTypedChars, 906)
        heatmap.destroy()
    }

    function test_week_bars_keep_seven_dates_across_year_boundary() {
        let component = Qt.createComponent("StatsCalendarHeatmap.qml")
        verify(component.status === Component.Ready, component.errorString())
        let chart = component.createObject(window.contentItem, {
            "width": 480,
            "height": 260,
            "weeklyBars": true,
            "startDate": "2025-12-28",
            "endDate": "2026-01-03",
            "days": [
                { "date": "2025-12-28", "humanTypedChars": 120, "intensity": 2, "status": "known" },
                { "date": "2025-12-29", "humanTypedChars": 0, "intensity": 0, "status": "known" }
            ]
        })
        verify(chart !== null, component.errorString())
        compare(chart.barDays.length, 7)
        compare(chart.barDays[0].date, "2025-12-28")
        compare(chart.barDays[6].date, "2026-01-03")
        compare(chart.barDays[1].humanTypedChars, 0)
        compare(chart.barDays[1].status, "known")
        compare(chart.barDays[2].status, "unknown")
        verify(chart.barStep * 4 >= 120)
        chart.destroy()
    }

    function test_record_panel_component() {
        let component = Qt.createComponent("StatsRecordPanel.qml")
        verify(component.status === Component.Ready, component.errorString())
        let panel = component.createObject(window.contentItem, { "width": 400, "columns": 2 })
        verify(panel !== null, component.errorString())
        compare(panel.entries.length, 4)
        compare(panel.entries[0].value, "—", "missing record must show a dash, not a fake zero")
        panel.destroy()
    }

    function sampleSnapshot() {
        return {
            "historyScope": "localEvents",
            "lifetime": {
                "totalHumanTypedChars": 29456,
                "firstWritingDate": "2021-09-10",
                "lastWritingDate": "2026-09-13",
                "elapsedCalendarDays": 1093,
                "writingDays": 112,
                "averageCharsPerDay": 263.0,
                "timedHumanTypedChars": 29000,
                "measuredWritingSeconds": 116000,
                "averageCharsPerHour": 900.0,
                "hasMeasuredTiming": true
            },
            "periodCards": [
                {
                    "preset": "last7Days", "hasSelection": true,
                    "range": { "startDate": "2026-10-12", "endDate": "2026-10-18" },
                    "totalHumanTypedChars": 3635, "totalActiveSeconds": 7270, "writingDays": 5,
                    "averageCharsPerDay": 727.0, "timedHumanTypedChars": 3635, "measuredWritingSeconds": 7270, "averageCharsPerHour": 1800.0, "hasMeasuredTiming": true
                },
                {
                    "preset": "last30Days", "hasSelection": true,
                    "range": { "startDate": "2026-09-19", "endDate": "2026-10-18" },
                    "totalHumanTypedChars": 39060, "totalActiveSeconds": 60000, "writingDays": 20,
                    "averageCharsPerDay": 1953.0, "timedHumanTypedChars": 39060, "measuredWritingSeconds": 60000, "averageCharsPerHour": 2343.6, "hasMeasuredTiming": true
                },
                {
                    "preset": "last6Months", "hasSelection": true,
                    "range": { "startDate": "2026-04-18", "endDate": "2026-10-18" },
                    "totalHumanTypedChars": 65434, "totalActiveSeconds": 90000, "writingDays": 70,
                    "averageCharsPerDay": 934.0, "timedHumanTypedChars": 65434, "measuredWritingSeconds": 90000, "averageCharsPerHour": 2617.4, "hasMeasuredTiming": true
                },
                {
                    "preset": "custom", "hasSelection": false, "range": null,
                    "totalHumanTypedChars": 0, "totalActiveSeconds": 0, "writingDays": 0,
                    "averageCharsPerDay": null, "timedHumanTypedChars": 0, "measuredWritingSeconds": 0, "averageCharsPerHour": null, "hasMeasuredTiming": false
                }
            ],
            "selected": {
                "preset": "last7Days",
                "range": { "startDate": "2026-10-12", "endDate": "2026-10-18" },
                "totalHumanTypedChars": 3635, "totalActiveSeconds": 7270, "writingDays": 5,
                "averageCharsPerDay": 727.0, "timedHumanTypedChars": 3635, "measuredWritingSeconds": 7270, "averageCharsPerHour": 1800.0, "hasMeasuredTiming": true,
                "records": {
                    "bestDay": { "date": "2026-10-15", "endDate": null, "value": 906 },
                    "fastestHour": { "date": "2026-10-14", "endDate": null, "value": 36 },
                    "longestSession": { "date": "2026-10-13", "endDate": null, "value": 11040 },
                    "longestStreak": { "date": "2026-10-09", "endDate": "2026-10-11", "value": 3 }
                },
                "heatmapDays": [
                    { "date": "2026-10-12", "humanTypedChars": 512, "intensity": 2, "status": "known" },
                    { "date": "2026-10-13", "humanTypedChars": 0, "intensity": 0, "status": "known" },
                    { "date": "2026-10-14", "humanTypedChars": 906, "intensity": 4, "status": "known" }
                ],
                "trend": {
                    "granularity": "day",
                    "points": [
                        { "date": "2026-10-12", "humanTypedChars": 512 },
                        { "date": "2026-10-13", "humanTypedChars": 0 },
                        { "date": "2026-10-14", "humanTypedChars": 906 }
                    ]
                }
            }
        }
    }

    function createFakeBackend() {
        return Qt.createQmlObject('
            import QtQuick
            QtObject {
                signal writing_stats_explorer_ready(int requestId, string snapshotJson)
                signal writing_stats_explorer_failed(int requestId, string message)
                property int lastRequestId: 0
                property string lastPreset: ""
                property string lastStart: ""
                property string lastEnd: ""
                property string cachedJson: ""
                property int cacheLookupCount: 0
                property string lastCachedPreset: ""
                property string lastCachedStart: ""
                property string lastCachedEnd: ""
                function cached_writing_stats_explorer(preset, start, end) {
                    cacheLookupCount += 1
                    lastCachedPreset = preset
                    lastCachedStart = start
                    lastCachedEnd = end
                    return cachedJson
                }
                function request_writing_stats_explorer(requestId, preset, start, end) {
                    lastRequestId = requestId
                    lastPreset = preset
                    lastStart = start
                    lastEnd = end
                }
            }', testCase)
    }

    function test_date_popup_uses_visible_captions_and_commits_only_on_accept() {
        let page = createPage()
        page.openPeriod("custom")
        let range = customRangeDialogOf(page)
        verify(range !== null)
        range.prepare("2025-01-01", "2026-12-31")
        let picker = null
        for (let i = 0; i < page.resources.length; i++) {
            if (typeof page.resources[i].openFor === "function")
                picker = page.resources[i]
        }
        verify(picker !== null)

        picker.openFor(true)
        tryCompare(picker, "visible", true)
        compare(picker.displayMonth, 0)
        compare(picker.displayYear, 2025)
        picker.moveMonth(-1)
        compare(picker.displayMonth, 11)
        compare(picker.displayYear, 2024)
        let select = footerButtonByRole(picker, DialogButtonBox.AcceptRole)
        let cancel = footerButtonByRole(picker, DialogButtonBox.RejectRole)
        verify(select !== null && select.text.length > 0)
        verify(cancel !== null && cancel.text.length > 0)
        picker.candidate = new Date(2024, 11, 31)
        mouseClick(select)
        tryCompare(picker, "visible", false)
        compare(range.isoFromDate(range.startValue), "2024-12-31")
        compare(range.isoFromDate(range.endValue), "2026-12-31")

        picker.openFor(false)
        tryCompare(picker, "visible", true)
        picker.moveMonth(1)
        compare(picker.displayMonth, 0)
        compare(picker.displayYear, 2027)
        picker.candidate = new Date(2027, 0, 1)
        mouseClick(cancel)
        tryCompare(picker, "visible", false)
        compare(range.isoFromDate(range.endValue), "2026-12-31")
        page.destroy()
    }

    function test_detail_never_displays_another_range_pending_or_failed() {
        let page = createPage()
        let backend = createFakeBackend()
        page.editorBackendRef = backend
        page.openPeriod("last7Days")
        let week = sampleSnapshot()
        backend.writing_stats_explorer_ready(backend.lastRequestId, JSON.stringify(week))
        compare(page.selected.preset, "last7Days")

        page.openPeriod("last30Days")
        compare(page.selected, null)
        compare(visibleRangeChart(page).days, [])
        backend.writing_stats_explorer_failed(backend.lastRequestId, "read failed")
        compare(page.selected, null)
        compare(page.periodCards.length, 4)
        compare(page.lifetime.totalHumanTypedChars, 29456)

        page.applyCustomRange("2026-10-12", "2026-10-18")
        week.selected.preset = "custom"
        backend.writing_stats_explorer_ready(backend.lastRequestId, JSON.stringify(week))
        compare(page.selected.range.startDate, "2026-10-12")
        page.applyCustomRange("2026-10-13", "2026-10-19")
        compare(page.selected, null)
        backend.writing_stats_explorer_failed(backend.lastRequestId, "read failed")
        compare(visibleRangeChart(page).days, [])

        week.selected.range.startDate = "2026-10-13"
        week.selected.range.endDate = "2026-10-19"
        backend.writing_stats_explorer_ready(backend.lastRequestId, JSON.stringify(week))
        compare(page.selected.range.startDate, "2026-10-13")
        page.destroy()
        backend.destroy()
    }

    function test_explorer_request_and_stale_result_filtering() {
        let backend = createFakeBackend()
        let page = createPage()
        page.editorBackendRef = backend
        page.requestStats()

        compare(backend.lastPreset, "last7Days", "default detail preset is last7Days")
        compare(backend.lastStart, "", "non-custom presets carry no custom dates")
        compare(backend.lastEnd, "")

        // 迟到结果：旧 requestId 必须被丢弃。
        backend.writing_stats_explorer_ready(backend.lastRequestId - 1, JSON.stringify({ "bogus": true }))
        compare(page.explorer, null, "stale requestId result must be dropped")

        // 当前 requestId 的结果被接受。
        backend.writing_stats_explorer_ready(backend.lastRequestId, JSON.stringify(sampleSnapshot()))
        verify(page.explorer !== null)
        compare(page.lifetime.totalHumanTypedChars, 29456)
        compare(page.periodCards.length, 4)
        compare(page.periodCards[3].hasSelection, false, "unselected custom card must not look like a 0-char range")
        compare(page.selectedRecords.bestDay.value, 906)
        compare(page.selected.heatmapDays.length, 3)
        page.expandedPanel = "last7Days"
        tryVerify(() => {
            let chart = visibleRangeChart(page)
            return chart !== null && chart.weeklyBars && chart.barDays.length === 7
        })

        // 失败提示不清空上次快照。
        page.expandedPanel = "last30Days"
        page.requestStats()
        compare(backend.lastPreset, "last30Days")
        backend.writing_stats_explorer_failed(backend.lastRequestId, "read failed")
        compare(page.statsError, "read failed")
        compare(page.lifetime.totalHumanTypedChars, 29456, "failure must keep the last snapshot")
        let month = sampleSnapshot()
        month.selected.preset = "last30Days"
        month.selected.range.startDate = "2026-09-19"
        backend.writing_stats_explorer_ready(backend.lastRequestId, JSON.stringify(month))
        tryVerify(() => {
            let chart = visibleRangeChart(page)
            return chart !== null && !chart.weeklyBars
        })

        // 生涯展开走 lifetime 预设。
        page.toggleLifetime()
        compare(backend.lastPreset, "lifetime")

        // 自选区间带两端日期。
        page.applyCustomRange("2025-03-09", "2026-07-26")
        compare(backend.lastPreset, "custom")
        compare(backend.lastStart, "2025-03-09")
        compare(backend.lastEnd, "2026-07-26")
        compare(page.expandedPanel, "custom")

        page.destroy()
        backend.destroy()
    }

    function test_cached_explorer_snapshot_shows_before_refresh() {
        let backend = createFakeBackend()
        backend.cachedJson = JSON.stringify(sampleSnapshot())
        let page = createPage()
        page.editorBackendRef = backend
        page.requestStats()

        compare(backend.cacheLookupCount, 1)
        compare(backend.lastCachedPreset, "last7Days")
        compare(backend.lastCachedStart, "")
        compare(backend.lastCachedEnd, "")
        // 缓存同步上屏，同时仍在后台发起刷新请求。
        verify(page.explorer !== null, "cached snapshot must display immediately")
        compare(page.lifetime.totalHumanTypedChars, 29456)
        // 首次拿到缓存值直接显示，不能从 0 开始做动画。
        compare(Math.round(page._lifetimeTotalValue), 29456)
        compare(page.periodCards.length, 4)
        verify(backend.lastRequestId > 0, "cache hit must still refresh in background")

        // 迟到/旧请求结果不得顶掉已显示的缓存快照。
        backend.writing_stats_explorer_ready(backend.lastRequestId - 1,
                                             JSON.stringify({ "bogus": true }))
        compare(page.lifetime.totalHumanTypedChars, 29456)

        // 新数据到达后更新界面：数字递增/递减都有目标值且最终落到新值。
        let fresh = sampleSnapshot()
        fresh.lifetime.totalHumanTypedChars = 30000
        backend.writing_stats_explorer_ready(backend.lastRequestId, JSON.stringify(fresh))
        compare(page.lifetime.totalHumanTypedChars, 30000)
        tryVerify(() => Math.round(page._lifetimeTotalValue) === 30000)

        let lower = sampleSnapshot()
        lower.lifetime.totalHumanTypedChars = 28000
        backend.writing_stats_explorer_ready(backend.lastRequestId, JSON.stringify(lower))
        compare(page.lifetime.totalHumanTypedChars, 28000)
        tryVerify(() => Math.round(page._lifetimeTotalValue) === 28000)

        // 自选区间按 preset + 起止日期查缓存。
        page.applyCustomRange("2025-03-09", "2026-07-26")
        compare(backend.lastCachedPreset, "custom")
        compare(backend.lastCachedStart, "2025-03-09")
        compare(backend.lastCachedEnd, "2026-07-26")

        page.destroy()
        backend.destroy()
    }

    function test_missing_stats_stay_dash_and_numbers_animate() {
        let backend = createFakeBackend()
        let page = createPage()
        page.editorBackendRef = backend
        page.requestStats()
        compare(page._lifetimeTotalValid, false)
        compare(page.formatNum(null), "—")

        let missing = sampleSnapshot()
        missing.lifetime.totalHumanTypedChars = null
        missing.lifetime.averageCharsPerHour = null
        missing.lifetime.averageCharsPerDay = null
        missing.lifetime.elapsedCalendarDays = null
        backend.writing_stats_explorer_ready(backend.lastRequestId, JSON.stringify(missing))
        compare(page._lifetimeTotalValid, false, "null total must stay invalid, not animate 0")
        compare(page._lifetimeAvgHourValid, false)
        compare(page._lifetimeAvgDayValid, false)
        compare(page._lifetimeDaysValid, false)

        // 时期卡：真实数值补间到目标，缺失的平均值保持 "—"。
        let cardComponent = Qt.createComponent("StatsPeriodCard.qml")
        verify(cardComponent.status === Component.Ready, cardComponent.errorString())
        let card = cardComponent.createObject(window.contentItem, {
            "width": 320,
            "height": 220
        })
        verify(card !== null, cardComponent.errorString())
        compare(card._totalValid, false)
        card.periodSummary = {
            "preset": "last7Days", "hasSelection": true,
            "range": { "startDate": "2026-10-12", "endDate": "2026-10-18" },
            "totalHumanTypedChars": 1000, "averageCharsPerHour": null,
            "averageCharsPerDay": 120.5
        }
        compare(card._totalValid, true)
        compare(card._avgHourValid, false)
        compare(card._avgDayValid, true)
        // 首次值立即落位；后续值变化才补间。
        compare(Math.round(card._totalValue), 1000)
        tryVerify(() => Math.round(card._totalValue) === 1000)
        tryVerify(() => Math.abs(card._avgDayValue - 120.5) < 0.05)

        card.periodSummary = {
            "preset": "last7Days", "hasSelection": true,
            "range": { "startDate": "2026-10-12", "endDate": "2026-10-18" },
            "totalHumanTypedChars": 500, "averageCharsPerHour": 800,
            "averageCharsPerDay": 80.5
        }
        compare(card._avgHourValid, true)
        tryVerify(() => Math.round(card._totalValue) === 500)
        tryVerify(() => Math.abs(card._avgDayValue - 80.5) < 0.05)

        card.destroy()
        page.destroy()
        backend.destroy()
    }
}
