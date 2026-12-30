pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts

ColumnLayout {
    id: queue
    required property var app
    readonly property var t: app.theme
    readonly property var jobs: app.state.renders
    readonly property var locale: Qt.locale(app.currentLanguage === "en" ? "en_US" : "fr_FR")
    function number(value, places) { return Number(value).toLocaleString(locale,"f",places) }
    function measures(job) {
        const values = []
        if (Number.isFinite(job.elapsed_ms))
            values.push(qsTr("%1 s écoulées").arg(number(job.elapsed_ms / 1000,1)))
        if (Number.isFinite(job.fps))
            values.push(qsTr("%1 i/s").arg(number(job.fps,1)))
        if (Number.isFinite(job.peak_kib))
            values.push(qsTr("Pic mémoire %1 Mio").arg(number(job.peak_kib / 1024,1)))
        if (job.audio_hz > 0 && job.channels > 0)
            values.push(qsTr("%1 Hz · %2 canaux").arg(number(job.audio_hz,0)).arg(job.channels))
        return values.join("   ·   ")
    }
    spacing: 10
    Text {
        Layout.fillWidth: true
        text: !queue.jobs.length ? qsTr("Aucun rendu en attente")
              : qsTr("Une seule vidéo est calculée à la fois. Après une interruption, relancez le travail avec la même révision.")
        wrapMode: Text.Wrap
        color: queue.t.muted
        font.pixelSize: 13
    }
    Repeater {
        model: queue.jobs.length
        ColumnLayout {
            id: row
            required property int index
            readonly property var job: queue.jobs[index] ?? ({})
            readonly property bool waiting: job.state === "ready"
            readonly property bool paused: job.state === "paused"
            readonly property bool active: job.state === "running"
            readonly property bool completed: job.state === "completed"
            Layout.fillWidth: true
            spacing: 5
            Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: queue.t.border }
            RowLayout {
                Layout.fillWidth: true
                Text {
                    Layout.fillWidth: true
                    color: queue.t.text
                    text: row.job.name ?? ""
                    textFormat: Text.PlainText
                    font.weight: Font.DemiBold
                    elide: Text.ElideMiddle
                    Accessible.name: row.job.path ?? ""
                }
                Text {
                    text: row.completed ? qsTr("Terminé") : row.paused ? qsTr("Suspendu") : row.waiting ? qsTr("En attente") : row.active
                          ? Math.round(row.job.progress*100) + " %" : row.job.state === "removing" ? qsTr("Retrait…") : qsTr("Enregistrement…")
                    color: row.completed ? queue.t.success : row.paused ? queue.t.amber : queue.t.accent
                    font.pixelSize: 12
                }
            }
            Text {
                Layout.fillWidth: true
                text: row.job.path ?? ""
                textFormat: Text.PlainText
                elide: Text.ElideMiddle
                color: queue.t.muted
                font.pixelSize: 12
            }
            Rectangle {
                visible: row.active
                Layout.fillWidth: true
                implicitHeight: 3
                color: queue.t.border
                Rectangle { height: parent.height; width: parent.width*(row.job.progress ?? 0); color:queue.t.accent }
            }
            Text {
                objectName: "renderMeasures_" + row.index
                Layout.fillWidth: true
                text: queue.measures(row.job)
                visible: text.length > 0
                wrapMode: Text.WordWrap
                color: queue.t.text
                font.pixelSize: 12
            }
            Text {
                Layout.fillWidth: true
                text: row.job.reason === "Interrompu" ? qsTr("Interrompu")
                      : row.job.reason === "En attente" ? qsTr("En attente") : row.job.reason ?? ""
                textFormat: Text.PlainText
                visible: row.paused && text.length > 0
                wrapMode: Text.Wrap
                color: queue.t.muted
                font.pixelSize: 12
            }
            RowLayout {
                Layout.fillWidth: true
                Text {
                    Layout.fillWidth:true
                    wrapMode: Text.WordWrap
                    font.pixelSize: 12
                    text: qsTr("Rév. %1 · %2 images · %3 à %4").arg(row.job.revision)
                        .arg(row.job.end-row.job.start).arg(row.job.start).arg(row.job.end-1)
                    color: queue.t.muted
                }
                Tool {
                    compact: true
                    visible: row.waiting || row.active
                    text: qsTr("Arrêter")
                    onClicked: queue.app.send("pauseRender",{id:row.job.id})
                }
                Tool {
                    compact: true
                    visible: row.paused || row.waiting
                    text: row.paused ? qsTr("Relancer") : qsTr("Prioritaire")
                    onClicked: queue.app.send(row.paused ? "resumeRender" : "firstRender",{id:row.job.id})
                }
                Tool {
                    compact: true
                    visible: row.paused || row.waiting
                    text: qsTr("Retirer")
                    hint: qsTr("Retirer le travail de la file sans supprimer la vidéo")
                    onClicked: queue.app.send("removeRender",{id:row.job.id})
                }
            }
        }
    }
}
