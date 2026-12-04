import QtQuick
import QtTest
import "../../qml" as Sujian

Item {
    id: fixture
    width: 560
    height: 540

    QtObject {
        id: runtime
        property string conversation_json: "null"
        property string conversations_json: "[]"
        property string permission_json: "null"
        property string mcp_status_json: "{}"
        property bool running: true
        signal conversation_opened()
    }

    Component {
        id: conversationView
        Sujian.AiConversationView {
            width: fixture.width
            height: fixture.height
            dt: null
            runtimeBackendRef: runtime
        }
    }

    TestCase {
        name: "AiConversationScroll"
        when: windowShown

        property var view: null
        property var list: null

        function messageList(item) {
            if (typeof item.positionViewAtEnd === "function" && item.contentHeight !== undefined)
                return item
            for (let child of item.children) {
                const found = messageList(child)
                if (found)
                    return found
            }
            return null
        }

        function stream(length, conversationId) {
            let turns = []
            for (let i = 0; i < 12; ++i) {
                turns.push({ id: "turn-" + i, userMessage: "Question " + i,
                    assistantParts: [{ kind: "answer", text: "Prior answer. ".repeat(12) }] })
            }
            turns.push({ id: "streaming", userMessage: "Continue.",
                assistantParts: [{ kind: "answer", text: "The streamed paragraph grows. ".repeat(length) }] })
            runtime.conversation_json = JSON.stringify({ id: conversationId || "fixture", turns: turns })
        }

        function init() {
            runtime.conversation_json = "null"
            view = createTemporaryObject(conversationView, fixture)
            verify(view !== null)
            list = messageList(view)
            verify(list !== null)
            stream(12)
            tryVerify(() => list.count === 26 && list.atYEnd)
        }

        function wheel(delta) {
            mouseWheel(list, list.width / 2, list.height / 2, 0, delta)
            wait(60)
        }

        function test_growing_last_message_stays_at_bottom() {
            const initialHeight = list.contentHeight
            stream(105)
            tryVerify(() => list.contentHeight > initialHeight + 150 && list.atYEnd, 2000)
            // Another layout pass can happen after the last streamed chunk.
            const wideHeight = list.contentHeight
            view.width = 330
            tryVerify(() => list.contentHeight > wideHeight + 100 && list.atYEnd, 2000)
        }

        function test_user_scroll_is_respected_until_returning_to_bottom() {
            wheel(480)
            tryVerify(() => !list.atYEnd && !list.moving)
            const readPosition = list.contentY
            stream(100)
            wait(120)
            verify(!list.atYEnd)
            verify(Math.abs(list.contentY - readPosition) < 5)

            wheel(-4800)
            tryVerify(() => list.atYEnd && !list.moving)
            const resumedHeight = list.contentHeight
            stream(200)
            tryVerify(() => list.contentHeight > resumedHeight + 100 && list.atYEnd)
        }

        function test_switching_conversations_opens_new_conversation_at_bottom() {
            wheel(480)
            tryVerify(() => !list.atYEnd && !list.moving)
            stream(120, "other")
            tryVerify(() => view.displayedConversationId === "other" && list.atYEnd, 2000)
        }
    }
}
