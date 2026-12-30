pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import QtQuick.Controls.Basic as Basic

ColumnLayout {
    id: panel
    required property var app
    readonly property var m: app.motion
    readonly property var s: app.state
    readonly property var t: app.theme
    readonly property bool menuOpen: interpolation.popup.visible
    readonly property var bezier: m.segment?.mode?.bezier || null
    readonly property int valueWidth: width < 242 ? 91 : 103
    spacing: app.compact ? 4 : 5

    component Caption: Text {
        Layout.fillWidth: true
        font.pixelSize: 12
        textFormat: Text.PlainText
        color: panel.t.muted
        elide: Text.ElideRight
    }
    component RowLine: RowLayout {
        Layout.fillWidth: true
        spacing: 4
    }
    function editHandle(axis,v) {
        const updated = Object.assign({},m.handles)
        updated[axis] = v/100
        m.setMode({bezier:updated})
    }
    // Un changement de filtre ou de plage peut faire disparaître le bouton
    // qui avait le focus. Revenir au canal actif, sinon au premier visible.
    function focusProperty() {
        if (!visible) return
        let first = null
        for (let i=0; i<channels.count; ++i) {
            const row = channels.itemAt(i)
            if (!row?.visible) continue
            if (row.active) { row.focusName(); return }
            if (!first) first = row
        }
        if (first) first.focusName()
        else filter.forceActiveFocus(Qt.TabFocusReason)
    }
    RowLine {
        visible: panel.m.onlyAnimated || !panel.m.inside
        Caption {
            text: !panel.m.inside ? qsTr("Hors de la plage")
                : panel.m.animated.length ? qsTr("Propriétés animées") : qsTr("Aucune animation")
            color: panel.m.inside && panel.m.animated.length ? panel.t.accent : panel.t.amber
            wrapMode: Text.WordWrap
        }
        Tool {
            compact: true
            text: qsTr("Rejoindre")
            visible: !panel.m.inside
            enabled: !!panel.m.owner
            onClicked: {
                const keyboard = visualFocus
                panel.app.seek(panel.m.owner.start)
                if (keyboard) Qt.callLater(panel.focusProperty)
            }
        }
        Tool {
            compact: true
            text: qsTr("Toutes")
            visible: panel.m.onlyAnimated
            onClicked: {
                const keyboard = visualFocus
                panel.m.onlyAnimated = false
                if (keyboard) Qt.callLater(panel.focusProperty)
            }
        }
    }
    Repeater {
        id: channels
        model: panel.m.channels
        RowLine {
            id: row
            required property string modelData
            required property int index
            readonly property var d: panel.m.descriptors[modelData]
            readonly property var keys: panel.m.curve(modelData)
            readonly property bool atKey: keys.some(k => k.at === panel.s.frame)
            readonly property bool active: panel.m.kind === modelData
            visible: !panel.m.onlyAnimated || panel.m.animated.includes(modelData)
            function focusName() { choose.forceActiveFocus(Qt.TabFocusReason) }
            function step(delta) {
                for (let i=index+delta; i>=0 && i<channels.count; i+=delta) {
                    const target = channels.itemAt(i)
                    if (target?.visible) { target.focusName(); return }
                }
            }
            Tool {
                id: choose
                objectName: "property_"+row.modelData
                text: row.d.name
                compact: true
                implicitWidth: 90
                Layout.fillWidth: true
                active: row.active
                Accessible.checked: active
                flat: true
                tint: row.d.ink
                hint: qsTr("Afficher la courbe de ") + row.d.name.toLowerCase()
                onClicked: panel.m.choose(row.modelData,true)
                Keys.onUpPressed: row.step(-1)
                Keys.onDownPressed: row.step(1)
                contentItem: RowLayout {
                    spacing: 7
                    Rectangle {
                        Layout.leftMargin: 6
                        implicitWidth: 3
                        implicitHeight: 14
                        radius: 1
                        color: row.d.ink
                    }
                    Text {
                        Layout.fillWidth: true
                        Layout.rightMargin: 4
                        text: choose.text
                        color: panel.t.text
                        font.pixelSize: 12
                        font.weight: row.active ? Font.DemiBold : Font.Normal
                        elide: Text.ElideRight
                    }
                    Text {
                        Layout.rightMargin: 6
                        visible: row.keys.length > 0 && choose.width >= 115
                        text: row.keys.length
                        font.pixelSize: 11
                        color: row.d.ink
                    }
                }
            }
            Tool {
                objectName: "key_"+row.modelData
                symbol: row.atKey ? "marked" : "key"
                compact: true
                flat: !row.atKey
                Accessible.checked: row.atKey
                tint: row.keys.length ? row.d.ink : panel.t.muted
                enabled: panel.m.inside && panel.m.editableFor(row.modelData)
                hint: (row.atKey ? qsTr("Retirer la clé de ") : qsTr("Ajouter une clé sans saut pour ")) + row.d.name.toLowerCase()
                onClicked: panel.m.toggleKey(row.modelData)
            }
            ValueEditor {
                id: editor
                objectName: row.modelData === "y" ? "positionY" : "value_"+row.modelData
                label: row.d.name
                unit: row.d.unit
                Layout.preferredWidth: panel.valueWidth
                enabled: panel.m.inside && panel.m.editableFor(row.modelData)
                value: panel.m.at(row.modelData)*row.d.factor
                minimum: row.d.min*row.d.factor
                maximum: row.d.max*row.d.factor
                resetValue: row.d.base*row.d.factor
                decimals: 2
                onEdited: v => panel.m.setValue(row.modelData,v/row.d.factor)
                onPreviewed: v => {
                    if (panel.m.editing || panel.m.begin(row.modelData))
                        panel.m.preview(panel.m.payload("set",{frame:panel.s.frame,value:v/row.d.factor}))
                }
                onFinished: apply => panel.m.finish(apply)
                live: true
                Connections {
                    target: panel.app
                    function onAbortGesture() { editor.abort() }
                }
            }
        }
    }
    Rectangle { Layout.fillWidth: true; Layout.topMargin: 3; Layout.bottomMargin: 3; implicitHeight: 1; color: panel.t.border }
    RowLine {
        Caption { text: panel.m.spec.name; color: panel.m.spec.ink; font.weight: Font.DemiBold }
        Tool {
            objectName: "previousKey"
            symbol: "back"; flat: true; compact: true; hint: qsTr("Clé précédente") + "   Alt+←"
            enabled: !!panel.m.navigation.previous
            onClicked: panel.m.jump(-1)
        }
        Tool {
            objectName: "toggleKey"
            symbol: panel.m.key ? "marked" : "key"
            compact: true; flat: true
            Accessible.checked: !!panel.m.key
            tint: panel.m.spec.ink
            enabled: panel.m.canWrite
            hint: panel.m.key ? qsTr("Retirer la clé") : qsTr("Ajouter une clé sans changer la courbe")
            onClicked: panel.m.toggleKey()
        }
        Tool {
            objectName: "nextKey"
            symbol: "next"; flat: true; compact: true; hint: qsTr("Clé suivante") + "   Alt+→"
            enabled: !!panel.m.navigation.next
            onClicked: panel.m.jump(1)
        }
        Rectangle { implicitWidth: 1; implicitHeight: 16; color: panel.t.border }
        Tool {
            id: filter
            text: "U"; flat: true; compact: true; hint: qsTr("Filtrer les propriétés animées   U")
            active: panel.m.onlyAnimated
            Accessible.checked: active
            onClicked: panel.m.filter()
        }
        Tool {
            symbol: "curve"; hint: qsTr("Afficher ou masquer la courbe   G"); compact: true
            active: panel.app.showGraph; flat: true
            Accessible.checked: active
            onClicked: panel.app.toggleGraph()
        }
    }
    RowLine {
        visible: !!panel.m.positionSpeed
        Caption { text: qsTr("Vitesse XY") }
        Caption {
            objectName: "positionSpeed"
            text: panel.m.positionSpeed
            horizontalAlignment: Text.AlignRight
            color: panel.t.text
        }
    }
    RowLine {
        visible: !!panel.m.segment
        Caption { text: "Interpolation" }
        Basic.ComboBox {
            id: interpolation
            objectName: "interpolation"
            implicitHeight: 30
            Layout.preferredWidth: 119
            enabled: panel.m.canSetMode
            Accessible.name: qsTr("Interpolation du segment")
            model: [qsTr("Douce"),qsTr("Linéaire"),qsTr("Maintien"),qsTr("Bézier")]
            currentIndex: panel.bezier ? 3 : panel.m.segment?.mode === "hold" ? 2 : panel.m.segment?.mode === "linear" ? 1 : 0
            onActivated: index => panel.m.setMode(["smooth","linear","hold",{bezier:{x1:1/3,y1:0,x2:2/3,y2:1}}][index])
            leftPadding: 9
            rightPadding: 26
            background: Rectangle {
                radius: 4
                color: interpolation.hovered ? panel.t.surface : panel.t.well
                border.color: interpolation.visualFocus || interpolation.popup.visible ? panel.t.accent : panel.t.border
                border.width: interpolation.visualFocus ? 2 : 1
            }
            contentItem: Text {
                text: interpolation.displayText
                font.pixelSize: 12
                verticalAlignment: Text.AlignVCenter
                color: interpolation.enabled ? panel.t.text : panel.t.muted
                elide: Text.ElideRight
            }
            indicator: Glyph {
                anchors.right: parent.right
                anchors.rightMargin: 6
                anchors.verticalCenter: parent.verticalCenter
                symbol: "down"
                ink: interpolation.popup.visible ? panel.t.accent : panel.t.muted
                implicitWidth: 15
            }
        }
    }
    RowLine {
        Caption {
            text: panel.m.navigation.ordinal ? qsTr("Clé %1 sur %2").arg(panel.m.navigation.ordinal).arg(panel.m.visibleKeys.length)
                : panel.m.segment && panel.m.next ? qsTr("Images ") + panel.m.segment.at + "  →  " + panel.m.next.at
                : panel.m.keys.length ? qsTr("Une seule clé") : qsTr("Le losange active l’animation.")
            wrapMode: Text.WordWrap
        }
        Tool {
            visible: panel.m.keys.length > 0
            enabled: panel.m.canWrite && panel.m.keys.length === panel.m.visibleKeys.length
            compact: true; flat: true
            text: panel.m.keys.length + (panel.m.keys.length > 1 ? qsTr(" clés") : qsTr(" clé"))
            symbol: "close"
            iconSize: 13
            hint: qsTr("Désactiver cette animation et garder la valeur courante")
            onClicked: panel.app.dialogs.clearKeys()
        }
    }
    Caption {
        visible: !!panel.m.segment && !panel.m.exposed(panel.m.segment)
        text: qsTr("Départ du segment hors de la plage, en lecture seule.")
        wrapMode: Text.WordWrap
    }
    KeyOperations {
        Layout.fillWidth: true
        visible: panel.m.picked.length > 0
        app: panel.app
    }
    Repeater {
        model: ["x1","y1","x2","y2"]
        RowLine {
            id: control
            required property string modelData
            readonly property string label: (modelData.endsWith("1") ? qsTr("Départ") : qsTr("Arrivée")) + (modelData[0] === "x" ? qsTr(" · Temps") : qsTr(" · Valeur"))
            visible: !!panel.bezier
            Caption { text: control.label }
            ValueEditor {
                id: handle
                readonly property string axis: control.modelData
                Layout.preferredWidth: panel.valueWidth
                label: control.label; unit: "%"
                enabled: panel.m.canSetMode
                minimum: axis === "x1" ? 0 : axis === "x2" ? (panel.bezier?.x1 || 0)*100 : -1000
                maximum: axis === "x2" ? 100 : axis === "x1" ? (panel.bezier?.x2 ?? 1)*100 : 1000
                value: (panel.bezier?.[axis] ?? 0)*100
                decimals: 2
                onEdited: v => panel.editHandle(axis,v)
                live: true
                onPreviewed: v => {
                    const m=panel.m
                    if (!m.canSetMode || !m.handles || (!m.editing && !m.begin(m.kind,[m.segment.id]))) return
                    const next=Object.assign({},m.handles)
                    next[axis]=v/100
                    m.preview(m.payload("mode",{ids:[m.segment.id],mode:{bezier:next}}))
                }
                onFinished: apply => panel.m.finish(apply)
                Connections {
                    target: panel.app
                    function onAbortGesture() { handle.abort() }
                }
            }
        }
    }
}
