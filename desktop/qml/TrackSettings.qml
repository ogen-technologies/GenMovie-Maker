pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ColumnLayout {
    id: mixer
    required property var app
    required property var following
    readonly property var routing: app.routing
    readonly property var t: app.theme
    readonly property var track: routing.active
    readonly property var pose: app.clipItem
    readonly property var media: pose && app.asset(pose.asset)
    readonly property bool menuOpen: destinations.visible
    readonly property bool editable: !!track && !app.state.readOnly
    readonly property bool audioEditable: editable && !track.locked_audio
    readonly property bool videoEditable: editable && !track.locked_video
    readonly property bool suppressed: !!track && routing.solo && !track.solo
    readonly property int valueWidth: width < 242 ? 91 : 103
    readonly property bool remapped: !!pose?.speed?.length || !!following?.speed?.length
    readonly property real maxTransition: {
        if (!pose || !media || !following || remapped) return 0
        const after = Math.min(media.frames - pose.source_in - (pose.end-pose.start),
                               following.end-following.start)
        const before = Math.min(following.source_in, pose.end-pose.start)
        return Math.max(0, Math.min(2*after, 2*before+1))
    }
    property bool expanded: !pose
    spacing: app.compact ? 4 : 5
    component Caption: Text {
        Layout.fillWidth: true
        textFormat: Text.PlainText
        color: mixer.t.muted
        font.pixelSize: 12
        elide: Text.ElideRight
    }
    component TrackButton: Tool {
        compact: true
        enabled: mixer.editable
        Accessible.checked: active
        Layout.minimumWidth: 27
    }
    RowLayout {
        Layout.fillWidth: true
        spacing: 4
        Tool {
            id: disclosure
            objectName: "showTrackSettings"
            Layout.fillWidth: true
            compact: true
            text: mixer.routing.pair
            hint: qsTr("Gain de piste, décalage audio et fondu enchaîné")
            active: mixer.expanded
            Accessible.name: text + " · " + hint
            Accessible.checkable: true
            Accessible.checked: mixer.expanded
            implicitWidth: 92
            contentItem: RowLayout {
                spacing: 4
                Glyph {
                    symbol: "down"
                    implicitWidth: 16
                    ink: disclosure.ink
                    rotation: mixer.expanded ? 0 : -90
                    Layout.leftMargin: 5
                }
                Text {
                    Layout.fillWidth: true
                    text: disclosure.text
                    color: disclosure.ink
                    font.pixelSize: 12
                    font.weight: Font.DemiBold
                    elide: Text.ElideRight
                }
                Glyph {
                    visible: !!mixer.track?.locked_audio || !!mixer.track?.locked_video
                    Layout.rightMargin: 5
                    implicitWidth: 13
                    symbol: "lock"
                    ink: mixer.t.amber
                }
            }
            onClicked: mixer.expanded=!mixer.expanded
        }
        TrackButton {
            objectName: "trackHidden"
            text: qsTr("Image")
            symbol: "eye"
            iconSize: 15
            tint: mixer.t.amber
            hint: qsTr("Afficher ou masquer %1").arg(mixer.routing.video)
            active: !!mixer.track && !mixer.track.hidden
            onClicked: mixer.routing.toggle(mixer.track,"hidden")
        }
        TrackButton {
            objectName: "trackMuted"
            text: "M"
            hint: (active ? qsTr("Rétablir le son de %1") : qsTr("Couper le son de %1")).arg(mixer.routing.audio)
            active: !!mixer.track?.muted
            onClicked: mixer.routing.toggle(mixer.track,"muted")
        }
        TrackButton {
            objectName: "trackSolo"
            text: "S"
            hint: (active ? qsTr("Désactiver le solo de %1") : qsTr("Écouter %1 en solo")).arg(mixer.routing.audio)
            active: !!mixer.track?.solo
            onClicked: mixer.routing.toggle(mixer.track,"solo")
        }
    }
    Caption {
        visible: mixer.expanded && !!mixer.track && !mixer.routing.audible(mixer.track)
        color: mixer.t.amber
        wrapMode: Text.WordWrap
        text: mixer.suppressed ? qsTr("Une autre piste est en solo.") : qsTr("Son coupé sur %1").arg(mixer.routing.audio)
    }
    RowLayout {
        visible: mixer.expanded
        Layout.fillWidth: true
        Caption { text: qsTr("Gain de %1").arg(mixer.routing.audio); color: mixer.t.audio }
        Glyph { visible: !!mixer.track?.locked_audio; symbol: "lock"; ink: mixer.t.amber; implicitWidth: 14 }
        ValueEditor {
            objectName: "trackGain"
            label: qsTr("Gain audio de la piste")
            Layout.preferredWidth: mixer.valueWidth
            minimum: 0; maximum: 400; resetValue: 100; unit: "%"
            value: (mixer.track?.gain ?? 1)*100
            enabled: mixer.audioEditable
            onEdited: v => mixer.routing.patch(mixer.track.id,"gain",v/100)
        }
    }
    RowLayout {
        visible: mixer.expanded && !!mixer.pose?.linked_audio
        Layout.fillWidth: true
        Caption { text: qsTr("Décalage son"); color: mixer.t.audio }
        ValueEditor {
            objectName: "audioOffset"
            label: qsTr("Décalage du son lié en trames à 48 kHz")
            Layout.preferredWidth: mixer.valueWidth
            unit: qsTr("tr"); decimals: 0
            minimum: -480000; maximum: 480000; resetValue: 0
            value: mixer.pose?.audio_offset ?? 0
            enabled: mixer.audioEditable
            onEdited: v => mixer.app.send("audioOffset",{id:mixer.pose.id,samples:Math.round(v)})
        }
    }
    Caption {
        visible: mixer.expanded && !!mixer.pose?.linked_audio
        text: qsTr("%1 ms  ·  48 trames par ms").arg(((mixer.pose?.audio_offset || 0)/48).toFixed(2)
                  .replace(".",mixer.app.currentLanguage === "fr" ? "," : "."))
        horizontalAlignment: Text.AlignRight
    }
    RowLayout {
        visible: mixer.expanded && !!mixer.following
        Layout.fillWidth: true
        Caption { text: qsTr("Fondu vidéo"); color: mixer.t.blue }
        Glyph { visible: !!mixer.track?.locked_video; symbol: "lock"; ink: mixer.t.amber; implicitWidth: 14 }
        ValueEditor {
            objectName: "transition"
            label: qsTr("Fondu enchaîné vers le plan suivant, zéro pour retirer")
            Layout.preferredWidth: mixer.valueWidth
            unit: qsTr("im"); decimals: 0
            minimum: 0; maximum: mixer.maxTransition; resetValue: 0
            enabled: mixer.videoEditable && mixer.maxTransition>0
            value: mixer.pose?.transition || 0
            onEdited: v => mixer.app.send("transition",{id:mixer.pose.id,frames:Math.round(v)})
        }
    }
    Caption {
        visible: mixer.expanded && !!mixer.following
        wrapMode: Text.WordWrap
        color: mixer.maxTransition ? mixer.t.muted : mixer.t.amber
        text: mixer.remapped ? qsTr("Fondu indisponible sur un plan remappé.")
            : mixer.maxTransition ? qsTr("Réserves pour %1 images").arg(mixer.maxTransition)
                                  : qsTr("Réserves source insuffisantes")
    }
    Tool {
        Layout.fillWidth: true
        objectName: "moveToTrack"
        visible: mixer.expanded && !!mixer.pose && mixer.routing.tracks.length>1
        enabled: mixer.app.avEditable
        text: qsTr("Changer de piste…")
        compact: true
        onClicked: destinations.popup()
        Menu {
            id: destinations
            margins: 5
            width: 252
            Instantiator {
                model: mixer.routing.tracks.slice().reverse()
                delegate: MenuItem {
                    required property var modelData
                    readonly property string problem: !mixer.pose || mixer.track?.id===modelData.id
                        ? qsTr("Piste actuelle") : mixer.routing.conflict(mixer.pose,modelData.id,mixer.pose.start,mixer.pose.end)
                    text: mixer.routing.label(modelData.id) + "   " + (problem || qsTr("Déplacer ici"))
                    enabled: !problem
                    onTriggered: mixer.routing.transfer(modelData.id)
                }
                onObjectAdded: (i,item) => destinations.insertItem(i,item)
                onObjectRemoved: (i,item) => destinations.removeItem(item)
            }
        }
    }
    Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: mixer.t.grid }
}
