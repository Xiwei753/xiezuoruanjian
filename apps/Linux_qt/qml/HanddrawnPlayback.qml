import QtQuick

// One shared playhead per logical icon; cards can share the current frame.
QtObject {
    id: root
    property var backend: null
    property string resourceId: ""
    property bool active: true
    readonly property var frame: root.liveFrame
    property var liveFrame: null
    property var finalFrame: null
    property real startedAt: 0
    property bool ready: false

    function sample(time) {
        const data = backend ? backend.handdrawn_frame_json(resourceId, time, false) : ""
        return data ? JSON.parse(data) : null
    }

    function refresh() {
        if (!ready)
            return
        clock.stop()
        finalFrame = sample(-1)
        const stateJson = active && finalFrame && finalFrame.durationMs > 0 && backend
            ? backend.handdrawn_state_json() : ""
        if (!stateJson || !JSON.parse(stateJson).animationsEnabled) {
            liveFrame = finalFrame
            return
        }
        liveFrame = sample(0) || finalFrame
        startedAt = Date.now()
        clock.start()
    }

    Component.onCompleted: {
        ready = true
        refresh()
    }
    onBackendChanged: refresh()
    onResourceIdChanged: refresh()
    onActiveChanged: refresh()

    property Connections updates: Connections {
        target: root.backend
        function onHanddrawn_updated(error) {
            if (!error)
                root.refresh()
        }
    }

    property Timer ticker: Timer {
        id: clock
        interval: 33
        repeat: true
        onTriggered: {
            const elapsed = Date.now() - root.startedAt
            if (!root.active || elapsed >= root.finalFrame.durationMs) {
                stop()
                root.liveFrame = root.finalFrame
            } else {
                const next = root.sample(elapsed)
                if (next)
                    root.liveFrame = next
            }
        }
    }
}
