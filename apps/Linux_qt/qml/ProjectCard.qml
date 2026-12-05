import QtQuick

HubCoverCard {
    id: root
    required property string projectId
    property int wordCount
    property int volumeCount
    property int chapterCount
    property string lastEdited

    signal clicked()
    signal rightClicked()

    subtitle: qsTr("%1卷 %2章").arg(volumeCount).arg(chapterCount)
    metric: wordCount >= 10000 ? qsTr("%1万字").arg((wordCount / 10000).toFixed(1))
                               : qsTr("%1字").arg(wordCount.toLocaleString())
    updatedAt: formatDate(lastEdited)
    onActivated: clicked()
    onMenuRequested: rightClicked()
}
