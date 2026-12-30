pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtQuick.Controls.Basic as Basic

ColumnLayout {
    id: view
    required property var panel
    readonly property var t: panel.t
    readonly property var item: panel.current
    readonly property bool move: panel.family === 0
    readonly property bool dynamic: move || ["grain","dust","lightleak","flare"].includes(item?.key)
    readonly property bool small: panel.compact
    readonly property string target: move ? (panel.isClip ? "clip" : "title") : "effect"
    readonly property int lastFrame: panel.dataModel.frames-1
    property int frame: 15
    property bool playing: false
    property bool original: false
    spacing: small ? 5 : 8
    function reset() {
        frame=15
        playing=false
        original=false
    }
    onItemChanged: reset()
    Connections {
        target: view.panel
        function onClosed() { view.reset() }
    }
    Timer {
        interval: 60
        running: view.playing && view.panel.visible && !view.original && view.dynamic
        repeat: true
        onTriggered: {
            if (sample.status===Image.Ready) view.frame = (view.frame+1)%view.panel.dataModel.frames
        }
    }
    component Caption: Text {
        color: view.t.muted
        font.pixelSize: 12
        textFormat: Text.PlainText
        elide: Text.ElideRight
    }
    component Rail: Basic.Slider {
        id: ctrl
        implicitHeight: 26
        padding: 6
        live: true
        background: Rectangle {
            x: ctrl.leftPadding
            y: Math.round((ctrl.height - height)/2)
            width: ctrl.availableWidth
            height: 4
            radius: 2
            color: view.t.border
            Rectangle {
                height: parent.height
                width: ctrl.visualPosition * parent.width
                radius: 2
                color: ctrl.enabled ? view.t.accent : view.t.muted
            }
        }
        handle: Rectangle {
            x: ctrl.leftPadding + ctrl.visualPosition * (ctrl.availableWidth - width)
            y: (ctrl.height - height) / 2
            implicitWidth: 13
            implicitHeight: 13
            radius: 7
            color: ctrl.pressed ? view.t.text : ctrl.enabled ? view.t.accent : view.t.muted
            border.width: ctrl.visualFocus ? 2 : 1
            border.color: ctrl.visualFocus ? view.t.text : view.t.panel
        }
    }
    Rectangle {
        Layout.fillWidth: true
        Layout.fillHeight: true
        Layout.minimumHeight: 75
        radius: 5
        color: "#080c13"
        Image {
            id: sample
            objectName: "librarySample"
            anchors.fill: parent
            cache: false
            asynchronous: true
            retainWhileLoading: true
            fillMode: Image.PreserveAspectFit
            source: {
                if (!view.panel.visible || !view.item) return ""
                const name = view.original ? "original" : view.item.key
                const value = view.move || view.original ? 0 : view.panel.amount / view.item.factor
                return "image://frames/sample/"+view.target+"/"+name+"/"+value+"/"+view.frame
            }
        }
        Caption {
            anchors.centerIn: parent
            visible: sample.status===Image.Error || !view.item
            text: view.item ? qsTr("Aperçu indisponible") : qsTr("Essayez un autre mot.")
        }
    }
    RowLayout {
        Layout.fillWidth: true
        spacing: 6
        Tool {
            objectName: "libraryPlay"
            visible: view.dynamic
            symbol: view.playing ? "pause" : "play"
            hint: view.playing ? qsTr("Suspendre l’exemple") : qsTr("Lire l’exemple en boucle")
            active: view.playing
            enabled: !view.original
            compact: true
            onClicked: {
                view.playing = !view.playing
                if (view.playing) view.frame=0
            }
        }
        Rail {
            visible: view.dynamic
            enabled: !view.original
            Layout.fillWidth: true
            Layout.minimumWidth: 40
            from: 0
            to: view.lastFrame
            stepSize: 1
            value: view.frame
            Accessible.name: qsTr("Image de l’exemple")
            onMoved: { view.playing=false; view.frame=Math.round(value) }
        }
        Caption {
            Layout.fillWidth: !view.dynamic
            text: qsTr("Exemple")
        }
        Tool {
            objectName: "libraryOriginal"
            compact:true
            text: qsTr("Original")
            symbol:"eye"
            hint: qsTr("Comparer avec l’exemple sans effet ni animation")
            active: view.original
            enabled: !!view.item
            Accessible.checked: active
            onClicked: view.original=!view.original
        }
    }
    Caption {
        Layout.fillWidth: true
        font.pixelSize: view.small ? 14 : 16
        font.weight: Font.DemiBold
        color: view.t.text
        text: view.item?.label ?? ""
    }
    Caption {
        Layout.fillWidth: true
        Layout.minimumHeight: 32
        text: view.item?.about ?? ""
        wrapMode: Text.WordWrap
        maximumLineCount: 2
    }
    RowLayout {
        Layout.fillWidth: true
        visible: view.move && !!view.item
        Caption {
            Layout.fillWidth: true
            text: view.item?.key==="slideout" ? qsTr("Durée en fin de pose") : qsTr("Durée depuis le début")
        }
        ValueEditor {
            objectName: "libraryDuration"
            Layout.preferredWidth: 98
            label: qsTr("Durée du mouvement")
            unit: qsTr("im")
            decimals: 0
            minimum: 1
            maximum: Math.max(1,view.panel.lengthFrames)
            value: view.panel.frames || view.panel.lengthFrames
            resetValue: view.panel.lengthFrames
            onEdited: v => view.panel.frames=Math.round(v)
        }
        Tool {
            text: qsTr("Tout")
            compact: true
            active: !view.panel.frames || view.panel.frames === view.panel.lengthFrames
            hint: qsTr("Utiliser toute la durée visible")
            onClicked: view.panel.frames=0
        }
    }
    RowLayout {
        Layout.fillWidth: true
        visible: !view.move && !!view.item
        Caption { text: qsTr("Intensité") }
        Rail {
            objectName: "libraryIntensity"
            Accessible.name: qsTr("Intensité")
            Layout.fillWidth: true
            Layout.minimumWidth: 55
            // Une plage fixe empêche Qt de borner la nouvelle intensité
            // sur les limites de l'effet précédent pendant un changement.
            readonly property real lower: view.item?.lo ?? 0
            readonly property real span: (view.item?.hi ?? 1)-lower
            from: 0
            to: 1
            stepSize: (view.item?.step ?? 1)/span
            value: (view.panel.amount-lower)/span
            onMoved: view.panel.amount=Number((lower + value*span).toFixed(3))
        }
        ValueEditor {
            objectName: "libraryAmount"
            Layout.preferredWidth: 96
            label: view.item?.label ?? ""
            unit: view.item?.unit ?? ""
            minimum: view.item?.lo ?? 0
            maximum: view.item?.hi ?? 1
            step: view.item?.step ?? 1
            value: view.panel.amount
            resetValue: view.item?.initial ?? 0
            onEdited: v => view.panel.amount=v
        }
    }
}
