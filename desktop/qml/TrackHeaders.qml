pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts

Item {
    id: strip
    required property var line
    readonly property var app: line.app
    readonly property var routing: app.routing
    readonly property var t: app.theme
    readonly property var s: app.state
    readonly property bool compact: width<150
    readonly property int inset: compact ? 4 : 6
    readonly property int targetWidth: compact ? 30 : 34
    clip: true

    component StripTool: Tool {
        compact: true
        flat: true
        Layout.fillHeight: true
        Layout.maximumHeight: 28
        Layout.minimumHeight: 12
        Layout.preferredHeight: Math.min(28,parent.height-2)
        Layout.preferredWidth: strip.compact ? 22 : 26
        iconSize: Math.min(16,Math.max(10,height-2))
    }
    component HeaderRow: RowLayout {
        anchors.fill: parent
        anchors.leftMargin: strip.inset
        anchors.rightMargin: strip.inset
        anchors.bottomMargin: 1
        spacing: strip.compact ? 1 : 2
    }
    Rectangle {
        width: parent.width
        height: strip.line.titleHeight
        color: !strip.app.clipMode && strip.app.titleItem ? "#322e2b" : strip.t.panel
        Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 1; color: strip.t.grid }
        HeaderRow {
            StripTool {
                objectName: "targetTitles"
                Layout.preferredWidth: strip.targetWidth
                text: strip.s.titles.length + strip.s.instances.length > 1 ? "T ▾" : "T"
                hint: qsTr("Choisir un calque à cette image   Alt+T")
                tint: strip.t.amber
                enabled: strip.s.titles.length>0 || strip.s.instances.length>0
                onClicked: strip.line.chooseLayers(strip.s.frame)
            }
            Text {
                text: strip.s.instances.length ? qsTr("Calques") : qsTr("Titres")
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                Layout.leftMargin: strip.compact ? 3 : 6
                color: strip.t.text
                elide: Text.ElideRight
                font.pixelSize: 12
            }
            StripTool {
                objectName: "lockTitles"
                symbol: strip.s.locked[2] ? "lock" : "free"
                active: strip.s.locked[2]
                enabled: !strip.s.readOnly
                hint: active ? qsTr("Déverrouiller les calques") : qsTr("Verrouiller les calques")
                onClicked: strip.app.send("lock",{index:2,locked:!strip.s.locked[2]})
            }
        }
    }
    Repeater {
        model: strip.line.shownTracks
        Item {
            id: pair
            required property int index
            required property var modelData
            readonly property var track: modelData
            readonly property bool active: strip.s.activeTrack===track.id
            width: strip.width
            y: strip.line.titleHeight + index*strip.line.pairHeight
            height: strip.line.pairHeight
            Repeater {
                model: [false,true]
                Rectangle {
                    id: header
                    required property bool modelData
                    readonly property bool audio: modelData
                    readonly property string name: strip.routing.label(pair.track.id,audio)
                    readonly property string lock: audio ? "locked_audio" : "locked_video"
                    readonly property bool off: audio ? !strip.routing.audible(pair.track) : !!pair.track.hidden
                    x: 0
                    y: audio ? strip.line.videoHeight : 0
                    width: pair.width
                    height: audio ? strip.line.audioHeight : strip.line.videoHeight
                    color: pair.active ? "#1a303d" : strip.t.panel
                    Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 1; color: header.audio ? strip.t.border : strip.t.grid }
                    Rectangle { width: 2; height: parent.height; visible: pair.active; color: strip.t.accent }
                    HeaderRow {
                        StripTool {
                            Layout.preferredWidth: strip.targetWidth
                            objectName: "target_"+header.name
                            active: pair.active
                            text: header.name
                            hint: pair.active ? qsTr("Cible active · %1").arg(header.name) : qsTr("Cibler %1").arg(header.name)
                            tint: header.audio ? strip.t.audio : strip.t.blue
                            onClicked: strip.routing.target(pair.track.id)
                        }
                        Text {
                            Layout.fillWidth: true
                            Layout.minimumWidth: 0
                            Layout.leftMargin: strip.compact ? 3 : 6
                            color: header.off ? strip.t.amber : pair.active ? strip.t.text : strip.t.muted
                            font.pixelSize: strip.compact ? 11 : 12
                            elide: Text.ElideRight
                            text: strip.width<140 ? "" : header.audio ?
                                (header.off ? qsTr("Muet") : Math.round(pair.track.gain*100)+" %") :
                                (header.off ? qsTr("Masquée") : qsTr("Vidéo"))
                        }
                        StripTool {
                            visible: header.audio
                            objectName: "solo_"+header.name
                            text: "S"
                            active: pair.track.solo
                            hint: active ? qsTr("Désactiver le solo de %1").arg(header.name) : qsTr("Écouter %1 en solo").arg(header.name)
                            enabled: !strip.s.readOnly
                            onClicked: strip.routing.toggle(pair.track,"solo")
                        }
                        StripTool {
                            objectName: "mute_"+header.name
                            text: header.audio ? "M" : ""
                            symbol: header.audio ? "" : "eye"
                            active: header.audio ? pair.track.muted : pair.track.hidden
                            danger: active
                            hint: header.audio ? (active ? qsTr("Rétablir %1") : qsTr("Couper le son de %1")).arg(header.name)
                                : (active ? qsTr("Afficher %1") : qsTr("Masquer %1")).arg(header.name)
                            enabled: !strip.s.readOnly
                            onClicked: strip.routing.toggle(pair.track,header.audio ? "muted" : "hidden")
                            Rectangle {
                                visible: parent.active && !header.audio
                                width: parent.iconSize+2; height: 2; rotation: -45
                                anchors.centerIn: parent; color: strip.t.danger
                            }
                        }
                        StripTool {
                            objectName: "lock_"+header.name
                            symbol: active ? "lock" : "free"
                            active: pair.track[header.lock]
                            hint: (active ? qsTr("Déverrouiller %1") : qsTr("Verrouiller %1")).arg(header.name)
                            enabled: !strip.s.readOnly
                            onClicked: strip.routing.toggle(pair.track,header.lock)
                        }
                    }
                }
            }
        }
    }
    WheelHandler {
        target: null
        onWheel: event => {
            if (strip.line.scrollable) strip.line.scrollBy(event.angleDelta.y>0 ? -1 : 1)
            event.accepted=true
        }
    }
}
