import QtQuick
import QtTest
import "../../qml" as Sujian

Item {
    width: 650
    height: 450

    QtObject {
        id: backend
        property var goals: ({})
        property int saves: 0
        property bool saveAllowed: true

        function get_project_daily_writing_goal(projectId) {
            return goals[projectId] ?? 2000
        }

        function save_project_daily_writing_goal(projectId, goal) {
            saves += 1
            if (!saveAllowed)
                return false
            goals[projectId] = goal
            return true
        }
    }

    Sujian.WritingStatusBar {
        id: statusBar
        anchors.bottom: parent.bottom
        width: parent.width
        dt: null
        workspaceBackendRef: backend
    }

    TestCase {
        name: "WritingDailyGoal"
        when: windowShown
        property var dialog
        property var input
        property var saveButton

        function init() {
            backend.goals = ({})
            backend.saves = 0
            backend.saveAllowed = true
            statusBar.sessionCharsPerHour = null
            statusBar.projectId = ""
            statusBar.projectId = "book-a"
            dialog = findChild(statusBar, "dailyWritingGoalDialog")
            input = findChild(dialog, "dailyWritingGoalInput")
            saveButton = findChild(dialog, "dailyWritingGoalSave")
            verify(saveButton)
        }

        function editGoal() {
            mouseClick(findChild(statusBar, "editDailyWritingGoal"))
            tryCompare(dialog, "opened", true)
        }

        function test_shows_session_average_without_changing_it_on_project_switch() {
            let label = findChild(statusBar, "writingSessionAveragePace")
            compare(label.text, "本次平均 —")
            statusBar.sessionCharsPerHour = 1534.6
            compare(label.text, "本次平均 " + Number(1535).toLocaleString(Qt.locale(), "f", 0) + " 字/时")
            statusBar.projectId = "book-b"
            compare(label.text, "本次平均 " + Number(1535).toLocaleString(Qt.locale(), "f", 0) + " 字/时")
            statusBar.sessionCharsPerHour = 0
            compare(label.text, "本次平均 0 字/时")
        }

        function test_saves_goals_by_project_only_on_confirmation() {
            compare(statusBar.progressTarget, 2000)
            editGoal()
            compare(input.text, "2000")
            input.text = "2750"
            compare(backend.saves, 0)
            mouseClick(saveButton)
            tryCompare(dialog, "opened", false)
            compare(statusBar.progressTarget, 2750)
            compare(backend.saves, 1)
            statusBar.projectId = "book-b"
            compare(statusBar.progressTarget, 2000)
            editGoal()
            input.text = "42"
            mouseClick(saveButton)
            tryCompare(dialog, "opened", false)
            compare(statusBar.progressTarget, 42)
            statusBar.projectId = "book-a"
            compare(statusBar.progressTarget, 2750)
        }

        function test_discard_on_project_change_or_escape() {
            editGoal()
            input.text = "4444"
            statusBar.projectId = "book-b"
            tryCompare(dialog, "opened", false)
            compare(backend.saves, 0)
            compare(statusBar.progressTarget, 2000)
            editGoal()
            input.text = "4445"
            keyClick(Qt.Key_Escape)
            tryCompare(dialog, "opened", false)
            compare(backend.saves, 0)
        }

        function test_validates_and_keeps_edit_open_on_save_error() {
            editGoal()
            input.text = "1000000"
            verify(!saveButton.enabled)
            input.text = "0"
            verify(!saveButton.enabled)
            input.text = "1"
            verify(saveButton.enabled)
            input.text = "999999"
            verify(saveButton.enabled)

            backend.saveAllowed = false
            mouseClick(saveButton)
            verify(dialog.opened)
            verify(findChild(dialog, "dailyWritingGoalSaveError").visible)
            compare(input.text, "999999")
            compare(statusBar.progressTarget, 2000)

            backend.saveAllowed = true
            input.forceActiveFocus()
            keyClick(Qt.Key_Return)
            tryCompare(dialog, "opened", false)
            compare(statusBar.progressTarget, 999999)
        }
    }
}
