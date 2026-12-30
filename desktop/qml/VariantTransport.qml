pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls.Basic as Basic
import QtQuick.Layouts

ColumnLayout {
    id: transport
    required property var view
    readonly property var t: view.t
    readonly property var s: view.s
    readonly property bool framing: !!view.active && !view.creating
    readonly property var visibleKeys: framing ? view.keys.filter(k => k.frame<view.app.duration) : []
    readonly property bool prevAvailable: framing && view.previousKeys.length>0
    readonly property bool nextAvailable: framing && !!view.nextKey
    spacing: view.compact ? 4 : 7
    enabled: !view.draft && !view.deletion

    ScrubController { id: scrub; app: transport.view.app }
    function cancelScrub() { scrub.cancel() }
    function previous() {
        const keys=view.previousKeys
        if (keys.length) view.seek(keys[keys.length-1].frame)
    }
    function next() { if (view.nextKey) view.seek(view.nextKey.frame) }
    Shortcut {
        sequence: "PgUp"
        enabled: transport.view.idle && transport.prevAvailable
        onActivated: transport.previous()
    }
    Shortcut {
        sequence: "PgDown"
        enabled: transport.view.idle && transport.nextAvailable
        onActivated: transport.next()
    }
    Rectangle { Layout.fillWidth: true; height: 1; color: transport.t.grid }
    RowLayout {
        Layout.fillWidth: true
        spacing: 5
        Text {
            text: transport.view.app.tc(transport.s.frame)
            color: transport.t.accent
            font.pixelSize: transport.view.compact ? 14 : 16
            font.family: "monospace"
        }
        Tool {
            symbol: "previous"; compact: true; flat: true
            hint: qsTr("Image précédente")
            enabled: transport.s.frame>0
            onClicked: transport.view.seek(transport.s.frame-1)
        }
        Tool {
            symbol: "forward"; compact: true; flat: true
            hint: qsTr("Image suivante")
            enabled: transport.s.frame<transport.view.app.duration-1
            onClicked: transport.view.seek(transport.s.frame+1)
        }
        Basic.Slider {
            id: slider
            objectName: "variantTimeline"
            Accessible.name: qsTr("Parcourir les images du montage")
            Layout.fillWidth: true
            Layout.preferredHeight: 28
            from: 0; to: Math.max(1,transport.view.app.duration-1)
            stepSize: 1
            enabled: transport.view.app.duration>1
            value: transport.s.frame
            onPressedChanged: {
                if (pressed) scrub.begin(value)
                else scrub.finish(value)
            }
            onMoved: {
                if (pressed) scrub.move(value)
                else transport.view.seek(Math.round(value))
            }
            background: Rectangle {
                x: slider.leftPadding+slider.handle.width/2
                y: (slider.height-height)/2
                width: slider.availableWidth-slider.handle.width
                height: 5
                radius: 3
                color: transport.t.border
                Canvas {
                    anchors.verticalCenter: parent.verticalCenter
                    width: parent.width+10; height: 14; x: -5
                    readonly property var keys: transport.visibleKeys
                    readonly property real end: slider.to
                    onKeysChanged: requestPaint()
                    onEndChanged: requestPaint()
                    onWidthChanged: requestPaint()
                    onVisibleChanged: { if (visible) requestPaint() }
                    onPaint: {
                        const c=getContext("2d")
                        c.reset()
                        c.fillStyle=transport.t.amber
                        for (const k of keys) {
                            const x=5+k.frame/end*(width-10)
                            c.beginPath()
                            c.moveTo(x,1); c.lineTo(x+4,7); c.lineTo(x,13); c.lineTo(x-4,7)
                            c.closePath(); c.fill()
                        }
                    }
                }
            }
            handle: Rectangle {
                x: slider.leftPadding+slider.visualPosition*(slider.availableWidth-width)
                y: (slider.height-height)/2
                implicitWidth: 10; implicitHeight: 21; radius: 3
                color: transport.t.accent
                border.width: 2
                border.color: slider.activeFocus ? transport.t.text : transport.t.ink
            }
        }
        ValueEditor {
            objectName: "variantFrame"
            Layout.preferredWidth: 98
            label: qsTr("Image du montage")
            unit: qsTr("im"); decimals: 0
            value: transport.s.frame
            minimum: 0; maximum: transport.view.app.duration-1; resetValue: 0
            onEdited: v => transport.view.seek(Math.round(v))
        }
    }
    RowLayout {
        Layout.fillWidth: true
        visible: transport.framing
        Text {
            Layout.fillWidth: true
            elide: Text.ElideRight
            font.pixelSize: 12
            color: transport.view.currentKey ? transport.t.amber : transport.t.muted
            text: !transport.view.keys.length ? qsTr("Cadrage centré, aucune clé")
                : transport.visibleKeys.length===transport.view.keys.length
                ? qsTr("Clés de cadrage · %1").arg(transport.visibleKeys.length)
                : qsTr("Clés visibles · %1 sur %2").arg(transport.visibleKeys.length).arg(transport.view.keys.length)
        }
        Tool {
            objectName: "variantPrevious"
            compact: transport.view.compact; symbol: "back"
            hint: qsTr("Clé précédente · Page précédente")
            enabled: transport.prevAvailable
            onClicked: transport.previous()
        }
        Tool {
            objectName: "variantKey"
            Layout.preferredWidth: 154
            compact: transport.view.compact
            enabled: transport.view.canKey
            symbol: transport.view.currentKey ? "marked" : "key"
            text: transport.view.currentKey ? qsTr("Retirer la clé") : qsTr("Poser une clé")
            active: !!transport.view.currentKey
            onClicked: transport.view.toggleKey()
        }
        Tool {
            objectName: "variantNext"
            compact: transport.view.compact; symbol: "next"
            hint: qsTr("Clé suivante · Page suivante")
            enabled: transport.nextAvailable
            onClicked: transport.next()
        }
    }
}
