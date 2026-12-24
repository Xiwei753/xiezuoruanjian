// =============================================================================
// AiConversationView.qml — 写作与星图共用的 AI 会话视图
// =============================================================================
//
// Issue #1016：界面只消费 AgentRuntimeBackend 的标准化会话/事件，不解析任何
// ACP / app-server / stream-json 原始字段。历史来自 Core，流式回答、工具过程、
// 权限请求和中断都由同一个运行时对象处理。

pragma ComponentBehavior: Bound

import QtQuick
import Sujian 1.0
import QtQuick.Controls
import QtQuick.Layouts
import QtQuick.Window
import QtQml.Models
import org.kde.kirigami as Kirigami

Item {
    id: root

    required property var dt
    property var runtimeBackendRef: null
    property var agentCliBackendRef: null
    property string workspaceProjectId: ""
    property string workspaceProjectTitle: ""
    // Issue #1028：星图面板同时传真实画布身份；写作面板保持空，仍以作品为范围。
    property string starmapRootId: ""
    property string starmapActiveId: ""
    property string starmapPathJson: "[]"
    property string starmapRouteKey: ""
    // 只有当前真正可见的 AI 工作区才能更新共享 Runtime 的 MCP scope。
    // 隐藏面板的属性变化只保留在本地，重新激活时再一次性下发。
    property bool scopeActive: false
    property string scopeOwner: ""
    // 星图工作区可传“当前星图对象”，写作区传当前作品。
    property string contextLabel: ""

    readonly property var conversation: parseJson(
        runtimeBackendRef ? runtimeBackendRef.conversation_json : "null", null)
    readonly property var conversationList: parseJson(
        runtimeBackendRef ? runtimeBackendRef.conversations_json : "[]", [])
    readonly property var messages: buildMessages(conversation)
    property string displayedConversationId: ""
    property bool followingEnd: true
    readonly property var permission: parseJson(
        runtimeBackendRef ? runtimeBackendRef.permission_json : "null", null)
    readonly property var mcpStatus: parseJson(
        runtimeBackendRef ? runtimeBackendRef.mcp_status_json : "{}", ({}))
    readonly property bool running: runtimeBackendRef ? runtimeBackendRef.running : false
    readonly property bool hasAgent: agentId() !== ""
    // 新会话的 conversation.model 为空，但运行时仍保存用户刚选的模型；
    // 先读显式 current_model，再回退到会话持久化值。
    readonly property string currentModel: runtimeBackendRef
        ? String(runtimeBackendRef.current_model || "")
        : ""
    readonly property string modelsState: runtimeBackendRef
        ? String(runtimeBackendRef.models_state || "none")
        : "none"
    readonly property string modelsError: runtimeBackendRef
        ? String(runtimeBackendRef.models_error || "")
        : ""
    property bool advancedModelInput: false
    property string modelSearch: ""
    // 两级模型弹层：空字符串表示供应商层，否则显示该供应商的模型层。
    property string selectedProviderId: ""

    function parseJson(text, fallback) {
        if (!text)
            return fallback
        try {
            var value = JSON.parse(text)
            return value === null || value === undefined ? fallback : value
        } catch (error) {
            return fallback
        }
    }

    function selectedAgentDescriptor() {
        if (!agentCliBackendRef)
            return null
        var inventory = parseJson(agentCliBackendRef.inventory_json, ({}))
        var selected = String(agentCliBackendRef.selected_agent_id || "")
        if (!selected || !inventory.installed)
            return null
        for (var i = 0; i < inventory.installed.length; ++i) {
            var installation = inventory.installed[i]
            if (installation.descriptor && installation.descriptor.id === selected)
                return installation.descriptor
        }
        return null
    }

    function agentId() {
        return agentCliBackendRef ? String(agentCliBackendRef.selected_agent_id || "") : ""
    }

    function agentLaunchPath() {
        return agentCliBackendRef ? String(agentCliBackendRef.selected_launch_path || "") : ""
    }

    function syncAgentSelection() {
        if (!runtimeBackendRef || !agentCliBackendRef)
            return
        var descriptor = selectedAgentDescriptor()
        var id = agentId()
        if (!descriptor || !id) {
            runtimeBackendRef.set_agent("", "", "", "", "[]")
            return
        }
        var launchArgs = descriptor.launch && descriptor.launch.args
            ? descriptor.launch.args : []
        runtimeBackendRef.set_agent(
            id,
            String(descriptor.name || id),
            agentLaunchPath(),
            String(descriptor.protocol || "acp"),
            JSON.stringify(launchArgs))
    }

    function syncProjectContext() {
        if (!runtimeBackendRef || !scopeActive || !visible)
            return
        // 项目/画布身份都显式下发；scope 在发送请求前固定，不从展示标题猜。
        runtimeBackendRef.set_scope(
            scopeOwner,
            workspaceProjectId,
            workspaceProjectTitle,
            starmapRootId,
            starmapActiveId,
            starmapPathJson,
            starmapRouteKey)
    }

    function syncAgentCatalog() {
        if (runtimeBackendRef && agentCliBackendRef)
            runtimeBackendRef.set_agent_catalog(agentCliBackendRef.inventory_json)
    }

    // 打开历史会话后，把共用选择同步到该会话真实使用的安装。只有运行时
    // 确实已经绑定该会话和该 Agent 时才同步，避免迟到的 conversation_changed
    // 覆盖用户刚做出的显式 CLI 选择。
    function syncCliSelectionFromConversation() {
        if (!runtimeBackendRef || !agentCliBackendRef || !conversation)
            return
        var conversationId = String(runtimeBackendRef.current_conversation_id || "")
        var runtimeAgentId = String(runtimeBackendRef.current_agent_id || "")
        var id = String(conversation.agentId || "")
        var path = String(conversation.launchPath || "")
        if (conversationId === "" || runtimeAgentId !== id || id === "" || path === "")
            return
        if (agentId() !== id || agentLaunchPath() !== path)
            agentCliBackendRef.select_agent(id, path)
    }

    function buildMessages(value) {
        if (!value || !value.turns)
            return []
        var rows = []
        for (var i = 0; i < value.turns.length; ++i) {
            var turn = value.turns[i]
            var key = String(turn.id || i) + ":"
            if (turn.userMessage)
                rows.push(messageRow(key + "user", "user", String(turn.userMessage)))
            var parts = turn.assistantParts || []
            for (var p = 0; p < parts.length; ++p) {
                var part = parts[p]
                rows.push(messageRow(key + "part:" + p,
                    part.kind === "reasoning" ? "reasoning" : "assistant", String(part.text || "")))
            }
            // 每轮显示实际执行者与模型，而不是当前下拉框的最新选择。
            var turnAgent = String(turn.agentName || turn.agentId || value.agentName || "")
            var turnModel = String(turn.model || "")
            if (turnAgent !== "" || turnModel !== "") {
                rows.push(messageRow(key + "meta", "meta", "", turnAgent, root.modelLabel(turnModel)))
            }
            var tools = turn.toolEvents || []
            for (var t = 0; t < tools.length; ++t) {
                rows.push(messageRow(key + "tool:" + t, "tool",
                    String(tools[t].outputJson || tools[t].inputJson || ""),
                    String(tools[t].name || qsTr("工具")), "", String(tools[t].status || "")))
            }
            if (turn.error)
                rows.push(messageRow(key + "error", "error", String(turn.error)))
        }
        return rows
    }

    function messageRow(key, kind, text, name, detail, status) {
        return {
            rowKey: key,
            rowKind: kind,
            rowText: text,
            rowName: name || "",
            rowDetail: detail || "",
            rowStatus: status || ""
        }
    }

    function conversationIndex() {
        var current = runtimeBackendRef
            ? String(runtimeBackendRef.current_conversation_id || "") : ""
        for (var i = 0; i < conversationList.length; ++i) {
            if (String(conversationList[i].id) === current)
                return i
        }
        return -1
    }

    function splitModelId(id) {
        var value = String(id || "")
        var slash = value.indexOf("/")
        if (slash <= 0 || slash >= value.length - 1)
            return { providerId: "", modelId: value }
        return {
            providerId: value.slice(0, slash),
            modelId: value.slice(slash + 1)
        }
    }

    // 模型身份固定为完整 provider/model；显示名只用于辅助阅读。
    function modelChoices() {
        var models = parseJson(runtimeBackendRef ? runtimeBackendRef.models_json : "[]", [])
        var choices = []
        var seen = ({})
        for (var i = 0; i < models.length; ++i) {
            var model = models[i]
            var id = String(model.id || "")
            var key = "id:" + id
            if (id === "" || seen[key])
                continue
            seen[key] = true
            var split = splitModelId(id)
            var providerId = String(model.providerId || split.providerId || "")
            var modelId = String(model.modelId || split.modelId || id)
            var providerName = String(model.providerName || providerId || "")
            var displayName = String(model.displayName || modelId || id)
            var displayText = providerName !== ""
                ? providerName + " · " + displayName
                : displayName
            choices.push({
                id: id,
                providerId: providerId,
                modelId: modelId,
                providerName: providerName,
                displayName: displayName,
                displayText: displayText,
                searchText: (id + " " + modelId + " " + displayName + " "
                    + providerId + " " + providerName).toLowerCase()
            })
        }
        choices.sort(function(left, right) {
            var provider = left.providerId.localeCompare(right.providerId)
            if (provider !== 0)
                return provider
            var name = left.displayName.localeCompare(right.displayName)
            if (name !== 0)
                return name
            return left.id.localeCompare(right.id)
        })
        return choices
    }

    // 供应商层只按 providerId 聚合，同名模型不会跨供应商合并。
    function providerChoices() {
        var choices = modelChoices()
        var groups = ({})
        var providers = []
        for (var i = 0; i < choices.length; ++i) {
            var choice = choices[i]
            var providerId = String(choice.providerId || "")
            var key = "provider:" + providerId
            if (!groups[key]) {
                groups[key] = {
                    providerId: providerId,
                    providerName: String(choice.providerName || providerId
                        || qsTr("未标注供应商")),
                    count: 0,
                    searchText: ""
                }
                providers.push(groups[key])
            }
            groups[key].count += 1
            groups[key].searchText += " " + choice.searchText
        }
        providers.sort(function(left, right) {
            var provider = left.providerId.localeCompare(right.providerId)
            if (provider !== 0)
                return provider
            return left.providerName.localeCompare(right.providerName)
        })
        return providers
    }

    function modelsForProvider(providerId, query) {
        var id = String(providerId || "")
        var needle = String(query || "").trim().toLowerCase()
        return modelChoices().filter(function(choice) {
            if (String(choice.providerId || "") !== id)
                return false
            return needle === "" || choice.searchText.indexOf(needle) >= 0
        })
    }

    function providerNameById(providerId) {
        var providers = providerChoices()
        var id = String(providerId || "")
        for (var i = 0; i < providers.length; ++i) {
            if (providers[i].providerId === id)
                return providers[i].providerName
        }
        return id !== "" ? id : qsTr("未标注供应商")
    }

    function modelChoiceById(id) {
        var choices = modelChoices()
        for (var i = 0; i < choices.length; ++i) {
            if (choices[i].id === id)
                return choices[i]
        }
        return null
    }

    function modelLabel(id) {
        var value = String(id || "")
        if (value === "")
            return ""
        var choice = modelChoiceById(value)
        if (choice)
            return choice.displayText
        // 目录尚未加载或该模型来自其它执行器时，仍保留完整来源，便于用户
        // 识别旧选择或手动输入的目标。
        var split = splitModelId(value)
        return split.providerId !== ""
            ? split.providerId + " · " + split.modelId
            : value
    }

    function filterModelChoices(query) {
        var needle = String(query || "").trim().toLowerCase()
        var choices = modelChoices()
        if (needle === "")
            return choices
        return choices.filter(function(choice) {
            return choice.searchText.indexOf(needle) >= 0
        })
    }

    function customModelId() {
        var value = String(modelSearch || "").trim()
        if (value === "" || value.indexOf("/") <= 0 || value.slice(-1) === "/")
            return ""
        return modelChoiceById(value) ? "" : value
    }

    function modelCandidates() {
        var choices = filterModelChoices(modelSearch)
        var custom = customModelId()
        if (custom !== "") {
            choices.push({
                id: custom,
                providerId: splitModelId(custom).providerId,
                modelId: splitModelId(custom).modelId,
                providerName: "",
                displayName: splitModelId(custom).modelId,
                displayText: modelLabel(custom) + qsTr("（未收录，仍将向该来源发送）"),
                searchText: custom.toLowerCase(),
                custom: true
            })
        }
        return choices
    }

    function chooseModelCandidate(id) {
        var value = String(id || "").trim()
        if (value === "")
            return
        runtimeBackendRef.choose_model(value)
        modelSearch = ""
    }

    function modelIndex() {
        var models = modelChoices()
        for (var i = 0; i < models.length; ++i) {
            if (models[i].id === currentModel)
                return i
        }
        return -1
    }

    function modelDisplayText() {
        if (currentModel !== "")
            return modelLabel(currentModel)
        if (modelsState === "loading")
            return qsTr("正在获取模型…")
        if (modelsState === "default")
            return qsTr("使用 CLI 默认模型")
        if (modelsState === "unsupported")
            return qsTr("该 CLI 不提供模型列表")
        if (modelsState === "error")
            return qsTr("模型列表获取失败")
        return qsTr("默认模型")
    }

    function modelsDetailText() {
        if (modelsError === "")
            return ""
        if (modelsState === "ready")
            return qsTr("已显示缓存模型；刷新失败：%1").arg(modelsError)
        return modelsError
    }

    onRuntimeBackendRefChanged: {
        syncProjectContext()
    }
    onVisibleChanged: {
        // 写作面板与星图面板共用同一个运行时；只有真正可见的面板才重新
        // 声明自己的作用域，隐藏面板不能覆盖或取消另一面板的轮次。
        if (visible && scopeActive)
            syncProjectContext()
    }
    onScopeActiveChanged: {
        if (scopeActive && visible)
            syncProjectContext()
    }
    onAgentCliBackendRefChanged: {
        syncAgentCatalog()
        syncAgentSelection()
    }
    onWorkspaceProjectIdChanged: {
        syncProjectContext()
    }
    onStarmapRootIdChanged: syncProjectContext()
    onStarmapActiveIdChanged: syncProjectContext()
    onStarmapPathJsonChanged: syncProjectContext()
    onStarmapRouteKeyChanged: syncProjectContext()
    Component.onCompleted: {
        syncAgentCatalog()
        syncAgentSelection()
        syncProjectContext()
        refresh()
    }

    Connections {
        target: root.agentCliBackendRef
        function onSelected_agent_changed() { root.syncAgentSelection() }
        function onInventory_changed() {
            root.syncAgentCatalog()
            root.syncAgentSelection()
        }
    }

    Connections {
        target: root.runtimeBackendRef
        function onConversation_opened() {
            root.syncCliSelectionFromConversation()
        }
    }

    onMessagesChanged: refresh()

    function refresh() {
        if (!messageList || !messageRows)
            return
        const conversationId = conversation ? String(conversation.id || "") : ""
        const switched = conversationId !== displayedConversationId
        if (switched) {
            messageList.cancelFlick()
            followingEnd = true
        } else if (!messageList.moving && messageList.atYEnd) {
            followingEnd = true
        }
        displayedConversationId = conversationId

        // 保留未变的历史行：流式更新通常只修改当前轮次，不替换整个列表。
        let i = 0
        let changed = switched
        if (!switched) {
            for (; i < messageRows.count && i < messages.length; ++i) {
                const oldRow = messageRows.get(i)
                const nextRow = messages[i]
                if (oldRow.rowKey !== nextRow.rowKey)
                    break
                if (oldRow.rowKind !== nextRow.rowKind || oldRow.rowText !== nextRow.rowText
                        || oldRow.rowName !== nextRow.rowName || oldRow.rowDetail !== nextRow.rowDetail
                        || oldRow.rowStatus !== nextRow.rowStatus) {
                    messageRows.set(i, nextRow)
                    changed = true
                }
            }
        }
        if (i < messageRows.count) {
            messageRows.remove(i, messageRows.count - i)
            changed = true
        }
        for (; i < messages.length; ++i) {
            messageRows.append(messages[i])
            changed = true
        }
        if (changed && followingEnd)
            Qt.callLater(finishFollowingEnd)
    }

    function finishFollowingEnd() {
        if (followingEnd && !messageList.moving && messageRows.count > 0 && !messageList.atYEnd)
            messageList.positionViewAtEnd()
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: Kirigami.Units.smallSpacing

        // 会话正文占满上方空间；工具与模型都收进底部输入工作台。
        ListView {
            id: messageList
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            spacing: Kirigami.Units.smallSpacing
            model: ListModel { id: messageRows }
            // Streamed rows can grow during a later ListView layout pass.
            // Keep following across those passes until the reader scrolls away.
            onContentHeightChanged: if (root.followingEnd) Qt.callLater(root.finishFollowingEnd)
            onHeightChanged: if (root.followingEnd) Qt.callLater(root.finishFollowingEnd)
            onMovementStarted: root.followingEnd = false
            onMovementEnded: root.followingEnd = atYEnd
            WheelHandler {
                target: null
                blocking: false
                acceptedDevices: PointerDevice.Mouse | PointerDevice.TouchPad
                onWheel: function(event) {
                    if (event.angleDelta.y > 0 || event.pixelDelta.y > 0)
                        root.followingEnd = false
                    event.accepted = false
                }
            }
            // 桌面鼠标左键不拖页面，保留滚轮滚动（Issue #782）。
            Component.onCompleted: {
                if (contentItem)
                    contentItem.acceptedButtons = Qt.NoButton
            }

            delegate: Rectangle {
                id: historyRow
                required property string rowKind
                required property string rowText
                required property string rowName
                required property string rowDetail
                required property string rowStatus
                width: ListView.view ? ListView.view.width : 0
                height: bubble.implicitHeight + Kirigami.Units.smallSpacing * 1.2
                radius: Kirigami.Units.smallSpacing
                color: rowKind === "user"
                    ? Qt.rgba(Kirigami.Theme.highlightColor.r,
                              Kirigami.Theme.highlightColor.g,
                              Kirigami.Theme.highlightColor.b, 0.16)
                    : rowKind === "tool"
                        ? Kirigami.Theme.alternateBackgroundColor
                        : rowKind === "error"
                            ? Qt.rgba(1, 0.3, 0.3, 0.12)
                            : "transparent"

                ColumnLayout {
                    id: bubble
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.margins: Kirigami.Units.smallSpacing
                    spacing: 2

                    Label {
                        Layout.fillWidth: true
                        visible: historyRow.rowKind === "tool"
                            || historyRow.rowKind === "reasoning"
                            || historyRow.rowKind === "meta"
                        text: historyRow.rowKind === "tool"
                            ? qsTr("工具：%1（%2）").arg(historyRow.rowName).arg(historyRow.rowStatus)
                            : historyRow.rowKind === "meta"
                                ? (historyRow.rowDetail !== ""
                                    ? qsTr("%1 · %2").arg(historyRow.rowName).arg(historyRow.rowDetail)
                                    : historyRow.rowName)
                                : qsTr("思考过程")
                        font.bold: historyRow.rowKind !== "meta"
                        font.pixelSize: Kirigami.Theme.smallFont.pixelSize
                        color: Kirigami.Theme.disabledTextColor
                    }

                    Label {
                        Layout.fillWidth: true
                        text: historyRow.rowText
                        wrapMode: Text.Wrap
                        textFormat: Text.PlainText
                        color: historyRow.rowKind === "error"
                            ? Kirigami.Theme.negativeTextColor
                            : Kirigami.Theme.textColor
                        font.pixelSize: historyRow.rowKind === "tool"
                            || historyRow.rowKind === "reasoning"
                            ? Kirigami.Theme.smallFont.pixelSize
                            : Kirigami.Theme.defaultFont.pixelSize
                        visible: text !== ""
                        opacity: historyRow.rowKind === "reasoning" ? 0.75 : 1.0
                    }
                }
            }

            Label {
                anchors.centerIn: parent
                visible: messageList.count === 0
                width: parent.width - Kirigami.Units.largeSpacing * 2
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.Wrap
                text: root.hasAgent
                    ? qsTr("向 %1 发送第一条消息").arg(root.agentId())
                    : qsTr("请先在下方选择一个本机已安装的 AI 命令行工具")
                color: Kirigami.Theme.disabledTextColor
            }
        }

        // 权限请求紧贴输入区上方。
        Rectangle {
            Layout.fillWidth: true
            visible: root.permission !== null
            implicitHeight: permissionLayout.implicitHeight + Kirigami.Units.smallSpacing * 2
            radius: Kirigami.Units.smallSpacing
            color: Qt.rgba(1, 0.75, 0.2, 0.16)
            border.width: 1
            border.color: Kirigami.ColorUtils.linearInterpolation(Kirigami.Theme.backgroundColor, Kirigami.Theme.textColor, Kirigami.Theme.frameContrast)

            ColumnLayout {
                id: permissionLayout
                anchors.fill: parent
                anchors.margins: Kirigami.Units.smallSpacing
                spacing: Kirigami.Units.smallSpacing / 2
                Label {
                    Layout.fillWidth: true
                    visible: root.permission !== null
                    text: root.permission ? String(root.permission.description || "") : ""
                    wrapMode: Text.Wrap
                }
                RowLayout {
                    Layout.fillWidth: true
                    spacing: Kirigami.Units.smallSpacing
                    Repeater {
                        model: root.permission && root.permission.options
                            ? root.permission.options : []
                        Button {
                            required property var modelData
                            text: String(modelData.name || modelData.optionId || "")
                            onClicked: root.runtimeBackendRef.respond_to_permission(
                                String(root.permission.requestId),
                                String(modelData.optionId || ""))
                        }
                    }
                }
            }
        }

        // 低高度状态行：标题截断时，悬停显示完整的可读文本。
        ColumnLayout {
            Layout.fillWidth: true
            spacing: 0

            Label {
                Layout.fillWidth: true
                visible: root.runtimeBackendRef
                    && String(root.runtimeBackendRef.last_error || "") !== ""
                text: root.runtimeBackendRef
                    ? String(root.runtimeBackendRef.last_error || "") : ""
                wrapMode: Text.Wrap
                color: Kirigami.Theme.negativeTextColor
                font.pixelSize: Kirigami.Theme.smallFont.pixelSize
            }

            Label {
                Layout.fillWidth: true
                visible: text !== ""
                text: root.modelsDetailText()
                elide: Text.ElideRight
                color: root.modelsState === "error" || root.modelsState === "unsupported"
                    ? Kirigami.Theme.negativeTextColor : Kirigami.Theme.disabledTextColor
                font.pixelSize: Kirigami.Theme.smallFont.pixelSize
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: Kirigami.Units.smallSpacing

                Label {
                    id: contextStatusLabel
                    readonly property string contextTitle: root.contextLabel
                        || root.workspaceProjectTitle
                        || (root.workspaceProjectId !== "" ? qsTr("当前作品") : "")
                    Layout.fillWidth: true
                    visible: contextTitle !== ""
                    text: visible ? qsTr("上下文：%1").arg(contextTitle) : ""
                    elide: Text.ElideRight
                    color: Kirigami.Theme.disabledTextColor
                    font.pixelSize: Kirigami.Theme.smallFont.pixelSize
                    HoverHandler { id: contextStatusHover }
                    ToolTip.visible: contextStatusHover.hovered && contextStatusLabel.truncated
                    ToolTip.text: contextStatusLabel.text
                }

                Label {
                    visible: root.runtimeBackendRef
                        && String(root.runtimeBackendRef.status_text || "") !== ""
                    text: root.runtimeBackendRef
                        ? String(root.runtimeBackendRef.status_text || "") : ""
                    elide: Text.ElideRight
                    color: Kirigami.Theme.disabledTextColor
                    font.pixelSize: Kirigami.Theme.smallFont.pixelSize
                }

                Label {
                    visible: Boolean(root.mcpStatus && root.mcpStatus.status)
                    text: Boolean(root.mcpStatus && root.mcpStatus.status)
                        ? qsTr("MCP：%1").arg(String(root.mcpStatus.status)) : ""
                    elide: Text.ElideRight
                    color: Boolean(root.mcpStatus && root.mcpStatus.available)
                        ? Kirigami.Theme.disabledTextColor
                        : Kirigami.Theme.negativeTextColor
                    font.pixelSize: Kirigami.Theme.smallFont.pixelSize
                }
            }
        }

        // 底部输入工作台：输入框在上，工具行在下。
        Rectangle {
            id: composer
            Layout.fillWidth: true
            Layout.preferredHeight: composerLayout.implicitHeight
                + Kirigami.Units.smallSpacing * 2
            radius: Kirigami.Units.smallSpacing * 1.5
            color: root.dt ? root.dt.surfaceContainerLow
                           : Kirigami.Theme.alternateBackgroundColor
            border.width: 1
            border.color: root.dt ? root.dt.border
                                  : Kirigami.Theme.disabledTextColor

            ColumnLayout {
                id: composerLayout
                anchors.fill: parent
                anchors.margins: Kirigami.Units.smallSpacing
                spacing: Kirigami.Units.smallSpacing

                // 高级模型输入默认折叠，展开后仍限制高度，不挤占聊天区。
                ColumnLayout {
                    Layout.fillWidth: true
                    visible: root.advancedModelInput
                    spacing: Kirigami.Units.smallSpacing / 2

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: Kirigami.Units.smallSpacing

                        TextField {
                            selectionColor: "transparent"
                            selectedTextColor: color
                            id: modelSearchField
                            Layout.fillWidth: true
                            text: root.modelSearch
                            placeholderText: qsTr("搜索模型，或输入完整 provider/model")
                            onTextChanged: {
                                if (text !== root.modelSearch)
                                    root.modelSearch = text
                            }
                            onAccepted: {
                                var value = String(text || "").trim()
                                var exact = root.modelChoiceById(value)
                                if (exact)
                                    root.chooseModelCandidate(exact.id)
                                else if (root.customModelId() !== "")
                                    root.chooseModelCandidate(root.customModelId())
                            }
                            RoundedTextSelection {
                                target: parent
                            }
                        }

                        ToolButton {
                            icon.name: "dialog-close"
                            display: AbstractButton.IconOnly
                            ToolTip.visible: hovered
                            ToolTip.text: qsTr("收起模型搜索")
                            onClicked: root.advancedModelInput = false
                        }
                    }

                    Label {
                        Layout.fillWidth: true
                        visible: root.modelSearch.trim() !== ""
                            && root.modelCandidates().length === 0
                        text: qsTr("没有匹配模型；请从候选中选择，或输入完整的 provider/model。")
                        wrapMode: Text.Wrap
                        color: Kirigami.Theme.disabledTextColor
                        font.pixelSize: Kirigami.Theme.smallFont.pixelSize
                    }

                    ListView {
                        id: modelCandidateList
                        Layout.fillWidth: true
                        Layout.preferredHeight: count > 0
                            ? Math.min(count * Kirigami.Units.gridUnit * 2.5,
                                       Kirigami.Units.gridUnit * 8) : 0
                        visible: count > 0
                        clip: true
                        model: root.modelCandidates()
                        spacing: 1

                        delegate: ItemDelegate {
                            required property var modelData
                            implicitHeight: Kirigami.Units.gridUnit * 2.5
                            width: ListView.view ? ListView.view.width : 0
                            text: String(modelData.displayText || modelData.id)
                            ToolTip.visible: hovered
                            ToolTip.text: String(modelData.id)
                            onClicked: root.chooseModelCandidate(String(modelData.id))
                        }
                    }
                }

                ScrollView {
                    id: inputScroll
                    Layout.fillWidth: true
                    Layout.preferredHeight: Math.min(
                        Math.max(input.contentHeight + input.topPadding
                                 + input.bottomPadding,
                                 Kirigami.Units.gridUnit * 2.2),
                        Kirigami.Units.gridUnit * 8)

                    TextArea {
                        selectionColor: "transparent"
                        selectedTextColor: color
                        id: input
                        width: inputScroll.availableWidth
                        placeholderText: root.running
                            ? qsTr("Agent 正在回答…")
                            : qsTr("输入消息，Ctrl+Enter 发送")
                        wrapMode: TextArea.Wrap
                        enabled: !root.running
                        Keys.onPressed: function(event) {
                            if ((event.key === Qt.Key_Return || event.key === Qt.Key_Enter)
                                    && (event.modifiers & Qt.ControlModifier)) {
                                sendButton.send()
                                event.accepted = true
                            }
                        }
                        RoundedTextSelection {
                            target: parent
                        }
                    }
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: Kirigami.Units.smallSpacing

                    ToolButton {
                        id: moreActionsButton
                        icon.name: "overflow-menu"
                        display: AbstractButton.IconOnly
                        ToolTip.visible: hovered
                        ToolTip.text: qsTr("更多操作")
                        onClicked: moreActionsMenu.popup()

                        MotionMenu {
                            id: moreActionsMenu
                            width: Math.min(Kirigami.Units.gridUnit * 20,
                                            Math.max(root.width - Kirigami.Units.smallSpacing,
                                                     Kirigami.Units.gridUnit * 12))

                            MenuItem {
                                text: qsTr("打开终端")
                                enabled: root.agentCliBackendRef !== null
                                onTriggered: if (root.agentCliBackendRef)
                                    root.agentCliBackendRef.open_terminal()
                            }
                            MenuItem {
                                text: qsTr("复制 MCP 接入信息")
                                enabled: root.runtimeBackendRef !== null
                                onTriggered: if (root.runtimeBackendRef)
                                    root.runtimeBackendRef.copy_mcp_config()
                            }
                            MenuSeparator {}
                            MenuItem {
                                text: qsTr("重新扫描本机 CLI")
                                enabled: root.agentCliBackendRef !== null
                                onTriggered: if (root.agentCliBackendRef)
                                    root.agentCliBackendRef.refresh_inventory()
                            }
                            MenuItem {
                                text: qsTr("选择 CLI 安装路径")
                                onTriggered: cliPicker.choosePath()
                            }
                            MenuItem {
                                text: qsTr("刷新模型目录")
                                enabled: root.hasAgent
                                onTriggered: root.runtimeBackendRef.refresh_models()
                            }
                            MenuItem {
                                text: qsTr("搜索或指定模型")
                                checkable: true
                                checked: root.advancedModelInput
                                enabled: root.hasAgent
                                onTriggered: root.advancedModelInput = checked
                            }
                            MenuSeparator {
                                visible: cliPicker.rejectedAgents.length > 0
                                    || cliPicker.lastError !== ""
                            }
                            MenuItem {
                                visible: cliPicker.rejectedAgents.length > 0
                                enabled: false
                                text: cliPicker.rejectedAgents.join("；")
                            }
                            MenuItem {
                                visible: cliPicker.lastError !== ""
                                enabled: false
                                text: cliPicker.lastError
                            }
                        }
                    }

                    Button {
                        id: conversationButton
                        Layout.maximumWidth: Kirigami.Units.gridUnit * 12
                        Layout.minimumWidth: Kirigami.Units.gridUnit * 4
                        flat: true
                        display: AbstractButton.TextOnly
                        text: {
                            var index = root.conversationIndex()
                            if (index >= 0 && root.conversationList[index]
                                    && String(root.conversationList[index].title || "") !== "")
                                return String(root.conversationList[index].title)
                            return qsTr("新会话")
                        }
                        contentItem: RowLayout {
                            spacing: 2
                            Label {
                                Layout.fillWidth: true
                                text: conversationButton.text
                                elide: Text.ElideRight
                                font.pixelSize: Kirigami.Theme.smallFont.pixelSize
                            }
                            Label {
                                text: "▾"
                                font.pixelSize: Kirigami.Theme.smallFont.pixelSize
                                color: Kirigami.Theme.disabledTextColor
                            }
                        }
                        ToolTip.visible: hovered && Boolean(root.conversation)
                        ToolTip.text: root.conversation
                            ? String(root.conversation.id || "") : ""
                        onClicked: conversationMenu.popup()

                        MotionMenu {
                            id: conversationMenu
                            width: Math.min(Kirigami.Units.gridUnit * 20,
                                            Math.max(root.width - Kirigami.Units.smallSpacing,
                                                     Kirigami.Units.gridUnit * 12))

                            Instantiator {
                                model: root.conversationList
                                delegate: MenuItem {
                                    required property var modelData
                                    text: String(modelData.title || qsTr("会话"))
                                    checkable: true
                                    checked: root.conversation
                                        && String(root.conversation.id || "")
                                            === String(modelData.id || "")
                                    onTriggered: root.runtimeBackendRef.open_conversation(
                                        String(modelData.id))
                                }
                                onObjectAdded: function(index, object) {
                                    conversationMenu.insertItem(index, object)
                                }
                                onObjectRemoved: function(index, object) {
                                    conversationMenu.removeItem(object)
                                }
                            }
                            MenuSeparator {}
                            MenuItem {
                                text: qsTr("新建会话")
                                icon.name: "list-add"
                                onTriggered: root.runtimeBackendRef.new_conversation()
                            }
                        }
                    }

                    AgentCliPicker {
                        id: cliPicker
                        compactMode: true
                        Layout.maximumWidth: Kirigami.Units.gridUnit * 12
                        backendRef: root.agentCliBackendRef
                        dt: root.dt
                    }

                    Button {
                        id: modelPickerButton
                        Layout.fillWidth: true
                        Layout.minimumWidth: Kirigami.Units.gridUnit * 7
                        Layout.maximumWidth: Kirigami.Units.gridUnit * 18
                        enabled: root.hasAgent
                        text: root.modelDisplayText()
                        display: AbstractButton.TextOnly
                        ToolTip.visible: hovered && root.currentModel !== ""
                        ToolTip.text: root.currentModel
                        contentItem: Label {
                            text: root.modelDisplayText()
                            elide: Text.ElideMiddle
                            horizontalAlignment: Text.AlignLeft
                            verticalAlignment: Text.AlignVCenter
                            font.pixelSize: Kirigami.Theme.smallFont.pixelSize
                        }
                        onClicked: {
                            root.selectedProviderId = ""
                            modelPopup.open()
                        }

                        MotionPopup {
                            id: modelPopup
                            parent: modelPickerButton

                            // 弹层从底部输入区向上展开，并限制在窗口可见范围内。
                            readonly property real viewportMargin:
                                Kirigami.Units.smallSpacing
                            readonly property real viewportWidth: {
                                const targetWindow = modelPickerButton.Window.window
                                const windowWidth = targetWindow
                                    ? targetWindow.width : root.width
                                return Math.max(0, windowWidth - 2 * viewportMargin)
                            }
                            readonly property real viewportHeight: {
                                const targetWindow = modelPickerButton.Window.window
                                const windowHeight = targetWindow
                                    ? targetWindow.height : root.height
                                return Math.max(0, windowHeight - 2 * viewportMargin)
                            }
                            readonly property real buttonGlobalLeft:
                                modelPickerButton.mapToItem(null, 0, 0).x
                            readonly property real buttonGlobalTop:
                                modelPickerButton.mapToItem(null, 0, 0).y
                            readonly property real spaceAbove:
                                Math.max(0, buttonGlobalTop - viewportMargin)
                            // 列表高度只由按钮上方空间决定，避免和 Popup.height 互相绑定。
                            readonly property real maxListHeight:
                                Math.max(0, spaceAbove
                                    - Kirigami.Units.gridUnit * 4)
                            readonly property real buttonGlobalRight:
                                buttonGlobalLeft + modelPickerButton.width
                            readonly property real preferredWidth:
                                Math.max(modelPickerButton.width,
                                         Kirigami.Units.gridUnit * 22)
                            width: Math.min(preferredWidth, viewportWidth)
                            readonly property real desiredGlobalLeft:
                                buttonGlobalLeft + width
                                        > viewportMargin + viewportWidth
                                    ? buttonGlobalRight - width
                                    : buttonGlobalLeft
                            readonly property real clampedGlobalLeft:
                                Math.max(viewportMargin,
                                         Math.min(desiredGlobalLeft,
                                                  viewportMargin + viewportWidth - width))
                            x: clampedGlobalLeft - buttonGlobalLeft
                            y: -height - Kirigami.Units.smallSpacing
                            height: Math.min(
                                modelPopupContent.implicitHeight
                                    + topPadding + bottomPadding,
                                Math.max(1, Math.min(Kirigami.Units.gridUnit * 30,
                                                     spaceAbove)))
                            padding: Kirigami.Units.smallSpacing
                            focus: true
                            closePolicy: Popup.CloseOnEscape
                                | Popup.CloseOnPressOutside

                            contentItem: ColumnLayout {
                                id: modelPopupContent
                                width: modelPopup.availableWidth
                                spacing: Kirigami.Units.smallSpacing

                                Label {
                                    Layout.fillWidth: true
                                    visible: root.selectedProviderId === ""
                                    text: qsTr("选择供应商")
                                    font.bold: true
                                }

                                ListView {
                                    id: providerLevelList
                                    Layout.fillWidth: true
                                    Layout.preferredHeight: Math.min(contentHeight,
                                        modelPopup.maxListHeight)
                                    visible: root.selectedProviderId === ""
                                    clip: true
                                    spacing: 1
                                    model: root.providerChoices()

                                    delegate: ItemDelegate {
                                        required property var modelData
                                        width: providerLevelList.width
                                        implicitHeight: Kirigami.Units.gridUnit * 2.5
                                        contentItem: RowLayout {
                                            spacing: Kirigami.Units.smallSpacing
                                            Label {
                                                Layout.fillWidth: true
                                                text: String(modelData.providerName
                                                    || modelData.providerId
                                                    || qsTr("未标注供应商"))
                                                elide: Text.ElideRight
                                            }
                                            Label {
                                                text: qsTr("%1 个模型").arg(modelData.count)
                                                color: Kirigami.Theme.disabledTextColor
                                                font.pixelSize:
                                                    Kirigami.Theme.smallFont.pixelSize
                                            }
                                        }
                                        onClicked: root.selectedProviderId =
                                            String(modelData.providerId)
                                    }
                                }

                                RowLayout {
                                    Layout.fillWidth: true
                                    visible: root.selectedProviderId !== ""
                                    spacing: Kirigami.Units.smallSpacing

                                    Button {
                                        text: qsTr("返回供应商")
                                        flat: true
                                        onClicked: root.selectedProviderId = ""
                                    }
                                    Label {
                                        Layout.fillWidth: true
                                        text: root.providerNameById(
                                            root.selectedProviderId)
                                        elide: Text.ElideRight
                                        font.bold: true
                                    }
                                }

                                ListView {
                                    id: providerModelLevelList
                                    Layout.fillWidth: true
                                    Layout.preferredHeight: Math.min(contentHeight,
                                        modelPopup.maxListHeight)
                                    visible: root.selectedProviderId !== ""
                                    clip: true
                                    spacing: 1
                                    model: root.modelsForProvider(
                                        root.selectedProviderId, "")

                                    delegate: ItemDelegate {
                                        required property var modelData
                                        width: providerModelLevelList.width
                                        implicitHeight: Kirigami.Units.gridUnit * 3
                                        contentItem: ColumnLayout {
                                            spacing: 0
                                            Label {
                                                Layout.fillWidth: true
                                                text: String(modelData.displayName
                                                    || modelData.modelId
                                                    || modelData.id)
                                                elide: Text.ElideRight
                                            }
                                            Label {
                                                Layout.fillWidth: true
                                                visible: String(modelData.modelId || "") !== ""
                                                    && String(modelData.modelId || "")
                                                        !== String(modelData.displayName || "")
                                                text: String(modelData.modelId || "")
                                                elide: Text.ElideRight
                                                color: Kirigami.Theme.disabledTextColor
                                                font.pixelSize:
                                                    Kirigami.Theme.smallFont.pixelSize
                                            }
                                        }
                                        ToolTip.visible: hovered
                                        ToolTip.text: String(modelData.id)
                                        onClicked: {
                                            root.chooseModelCandidate(
                                                String(modelData.id))
                                            modelPopup.close()
                                        }
                                    }
                                }
                            }
                        }
                    }

                    ToolButton {
                        id: sendButton
                        icon.name: root.running ? "media-playback-stop" : "document-send"
                        display: AbstractButton.IconOnly
                        readonly property bool canSend: Boolean(root.runtimeBackendRef)
                            && !root.running && root.scopeActive && root.visible
                            && input.text.trim() !== ""
                            && root.hasAgent
                            && (root.workspaceProjectId !== ""
                                || root.starmapActiveId !== "")
                        enabled: Boolean(root.runtimeBackendRef) && (root.running || canSend)
                        ToolTip.visible: hovered
                        ToolTip.text: root.running ? qsTr("停止") : qsTr("发送")
                        function send() {
                            if (!canSend)
                                return
                            var message = input.text
                            // 发送前重新声明本面板的作用域，避免共用运行时沿用
                            // 另一面板（写作/星图）最后一次设置的作品或画布。
                            root.syncProjectContext()
                            if (root.runtimeBackendRef.send_message(message) && input.text === message)
                                input.text = ""
                        }
                        onClicked: {
                            if (root.running)
                                root.runtimeBackendRef.cancel_turn()
                            else
                                send()
                        }
                    }
                }
            }
        }
    }
}
