pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

// Les lignes transitoires n'ont pas d'identifiant de média. L'action vise
// toujours la demande d'origine, même si une autre sonde vient de finir.
ListView {
    id: queue
    objectName: "binImportQueue"
    required property var app
    readonly property var t: app.theme
    readonly property int rowHeight: 82
    model: app.dialogs.jobs
    clip: true
    boundsBehavior: Flickable.StopAtBounds
    Accessible.role: Accessible.List
    Accessible.name: qsTr("Imports en cours et à vérifier")
    ScrollBar.vertical: ScrollBar {}
    delegate: Rectangle {
        id: entry
        required property var modelData
        readonly property bool hdr: modelData.state === "hdr"
        readonly property bool failed: modelData.state === "failed"
        readonly property bool running: modelData.state === "running"
        readonly property bool needsInput: hdr || failed
        readonly property string summary: hdr ? qsTr("Vidéo HDR à convertir")
            : failed ? modelData.reason || qsTr("Import interrompu")
            : running ? qsTr("Analyse en cours…") : qsTr("En attente")
        readonly property string destination: modelData.insert ? qsTr("Insertion sur la piste") : qsTr("Ajout au chutier")
        readonly property color ink: failed ? queue.t.danger : hdr ? queue.t.amber : queue.t.muted
        objectName: "binJob_" + modelData.id
        width: queue.width
        height: queue.rowHeight - 4
        radius: 4
        color: queue.t.well
        Rectangle { width: 3; height: parent.height; radius: 2; color: entry.running ? queue.t.accent : entry.ink }
        ColumnLayout {
            anchors.fill: parent
            anchors.margins: 5
            anchors.leftMargin: 9
            anchors.rightMargin: 9
            spacing: 2
            Text {
                Layout.fillWidth: true
                text: entry.modelData.name
                textFormat: Text.PlainText
                maximumLineCount: 1
                font.weight: Font.DemiBold
                color: queue.t.text
                elide: Text.ElideMiddle
            }
            Text {
                Layout.fillWidth: true
                color: entry.ink
                text: entry.summary
                textFormat: Text.PlainText
                maximumLineCount: 1
                font.pixelSize: 12
                elide: Text.ElideRight
            }
            RowLayout {
                Layout.fillWidth: true
                spacing: 4
                Tool {
                    objectName: "binRetry_" + entry.modelData.id
                    visible: entry.needsInput
                    compact: true
                    text: entry.hdr ? (queue.width < 220 ? "HDR → SDR" : qsTr("Convertir en SDR")) : qsTr("Réessayer")
                    hint: entry.hdr ? qsTr("Convertir ce plan HDR en SDR Rec.709 en conservant l’original") : text
                    onClicked: queue.app.dialogs.retryJob(entry.modelData.id)
                }
                Tool {
                    objectName: "binLocate_" + entry.modelData.id
                    visible: entry.failed
                    compact: true
                    symbol: "link"
                    hint: qsTr("Choisir un autre fichier pour cet import")
                    onClicked: queue.app.dialogs.locateJob(entry.modelData.id)
                }
                Item { Layout.fillWidth: true }
                Tool {
                    compact: true
                    flat: true
                    symbol: "help"
                    hint: qsTr("Détails de l’import")
                    onClicked: queue.app.dialogs.details(entry.modelData.name + "\n" + entry.destination
                        + "\n" + (entry.modelData.reason || entry.summary))
                }
                Tool {
                    objectName: "binIgnore_" + entry.modelData.id
                    compact: true
                    flat: true
                    symbol: "close"
                    hint: entry.running ? qsTr("Annuler l’import") : qsTr("Ignorer ce média")
                    onClicked: entry.running ? queue.app.dialogs.cancelJob() : queue.app.dialogs.ignoreJob(entry.modelData.id)
                }
            }
        }
    }
    spacing: 4
}
