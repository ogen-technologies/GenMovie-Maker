pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtQuick.Templates as T

Popup {
    id: sheet
    required property var app
    readonly property var s: app.state
    readonly property var t: app.theme
    readonly property bool editable: !s.readOnly && !s.locked[2]
    readonly property var groupItems: s.instances.concat(s.titles)
    property bool listing: false
    property var selection: []
    property double instanceId: 0
    readonly property var instance: s.instances.find(item => item.id === instanceId) || null
    parent: Overlay.overlay
    anchors.centerIn: parent
    width: Math.min(646, app.width-24)
    height: Math.min(486, app.height-24)
    modal: true
    focus: true
    padding: 18
    background: Rectangle { radius: 5; border.color: sheet.t.border; color: sheet.t.panel }
    function present(id = 0) {
        listing = !!s.instances.length
        instanceId = id || s.instances[0]?.id || 0
        selection = app.titleItem ? [app.titleItem.id] : []
        open()
    }
    function select(id) {
        if (listing) instanceId = id
        else selection = selection.includes(id) ? selection.filter(i => i !== id) : selection.concat(id)
    }
    function nest(all = false) {
        const ids = groupItems.filter(t => selection.includes(t.id)).map(t => t.id)
        const before = s.instances.map(i => i.id)
        app.send(all ? "nestSequence" : "nest", {ids})
        if (s.error) return
        listing = true
        selection = []
        instanceId = s.instances.find(i => !before.includes(i.id))?.id || 0
    }
    function modify(action) {
        const before = s.instances.map(i => i.id)
        app.send(action, {id:instanceId, start:s.frame, frame:s.frame, ripple:false})
        if (s.error) return
        if (action === "duplicateInstance" || action === "splitInstance")
            instanceId = s.instances.find(i => !before.includes(i.id))?.id || instanceId
        if (!instance) instanceId = s.instances[0]?.id || 0
    }
    contentItem: ColumnLayout {
        spacing: 10
        RowLayout {
            Layout.fillWidth: true
            Text { text: "Compositions"; font.pixelSize: 17; font.weight: Font.DemiBold; color: sheet.t.text; Layout.fillWidth: true }
            Tool { symbol: "close"; flat: true; hint: qsTr("Fermer"); onClicked: sheet.close() }
        }
        Row {
            spacing: 4
            Tool { text: qsTr("Nouvelle composition"); active: !sheet.listing; onClicked: sheet.listing = false }
            Tool { text: "Instances  ·  " + sheet.s.instances.length; active: sheet.listing; onClicked: sheet.listing = true }
        }
        Text {
            Layout.fillWidth: true
            text: sheet.listing ? qsTr("Les modifications de la composition s’appliquent à toutes ses instances. Le gain et la coupe restent propres à chaque instance.")
                         : qsTr("Choisissez les titres et instances à regrouper. Leurs positions et leurs clés seront conservées.")
            wrapMode: Text.WordWrap
            font.pixelSize: 12; color: sheet.t.muted
        }
        RowLayout {
            Layout.fillWidth: true
            visible: !sheet.listing && !sheet.s.breadcrumb && sheet.s.clips.length > 0
            Tool {
                objectName: "nestSequence"
                symbol: "link"
                text: qsTr("Imbriquer le montage")
                enabled: sheet.editable && !sheet.s.tracks.some(t => t.locked_video || t.locked_audio)
                onClicked: sheet.nest(true)
            }
            Text {
                Layout.fillWidth: true
                text: qsTr("Toutes les pistes vidéo, le son et les calques, avec leurs raccords.")
                color: sheet.t.muted
                wrapMode: Text.Wrap
                font.pixelSize: 12
            }
        }
        Rectangle {
            Layout.fillWidth: true
            Layout.fillHeight: true
            color: sheet.t.well
            radius: 4
            ListView {
                id: list
                clip: true
                anchors.fill: parent
                anchors.margins: 5
                model: sheet.listing ? sheet.s.instances : sheet.groupItems
                ScrollBar.vertical: ScrollBar {}
                Text {
                    anchors.centerIn: parent
                    visible: list.count === 0
                    text: sheet.listing ? qsTr("Aucune instance dans cette séquence") : qsTr("Ajoutez d’abord un titre sur T.")
                    color: sheet.t.muted
                }
                delegate: T.AbstractButton {
                    id: row
                    required property var modelData
                    property bool active: sheet.listing ? sheet.instanceId === modelData.id : sheet.selection.includes(modelData.id)
                    width: list.width
                    height: 38
                    hoverEnabled: true
                    text: (modelData.name || modelData.text || qsTr("Titre")).replace(/\n/g," ")
                    Accessible.name: text
                    Accessible.checked: active
                    onClicked: sheet.select(modelData.id)
                    onDoubleClicked: if (sheet.listing) {
                        sheet.app.openInstance(modelData.id)
                        if (!sheet.s.error) sheet.close()
                    }
                    background: Rectangle {
                        color: row.active ? sheet.t.selection : row.hovered ? sheet.t.raised : "transparent"
                        border.width: row.visualFocus ? 2 : 0
                        border.color: sheet.t.accent
                        radius: 3
                    }
                    contentItem: RowLayout {
                        spacing: 10
                        Glyph { Layout.leftMargin: 8; symbol: sheet.listing ? "link" : row.active ? "check" : "type"; ink: row.active ? sheet.t.accent : sheet.t.muted }
                        Text {
                            visible: !!row.modelData.audiovisual
                            text: qsTr("Vidéo + son")
                            color: sheet.t.accent
                            font.pixelSize: 12
                        }
                        Text {
                            Layout.fillWidth: true
                            color: sheet.t.text
                            elide: Text.ElideRight
                            text: row.text
                            textFormat: Text.PlainText
                        }
                        Text {
                            visible: !!row.modelData.composition
                            text: (row.modelData.count || 1) + (row.modelData.count > 1 ? " instances" : " instance")
                            font.pixelSize: 12
                            color: sheet.t.muted
                        }
                        Text {
                            Layout.rightMargin: 10
                            text: sheet.app.tc(row.modelData.start) + "  →  " + sheet.app.tc(row.modelData.end-1)
                            color: sheet.t.muted
                            font.pixelSize: 12
                            font.family: "monospace"
                        }
                    }
                }
            }
        }
        RowLayout {
            visible: sheet.listing && !!sheet.instance
            Layout.fillWidth: true
            spacing: 8
            Tool {
                objectName: "cutInstance"
                text: qsTr("Scinder au curseur")
                enabled: sheet.editable && !!sheet.instance && sheet.s.frame > sheet.instance.start && sheet.s.frame < sheet.instance.end
                onClicked: sheet.modify("splitInstance")
            }
            Item { Layout.fillWidth: true }
            Text {
                visible: !!sheet.instance?.audiovisual
                text: qsTr("Gain de l’instance")
                color: sheet.t.muted
            }
            Field {
                id: level
                objectName: "instanceGain"
                visible: !!sheet.instance?.audiovisual
                enabled: sheet.editable
                Layout.preferredWidth: 68
                Accessible.name: qsTr("Gain de l’instance en pourcentage")
                validator: IntValidator { bottom: 0; top: 100 }
                horizontalAlignment: TextInput.AlignRight
                property double targetId: 0
                onActiveFocusChanged: if (activeFocus) targetId = sheet.instanceId
                onCommitted: value => {
                    if (targetId === sheet.instanceId && acceptableInput)
                        sheet.app.send("gain", {id:targetId, gain:Number(value)/100})
                }
                Binding on text {
                    when: !level.activeFocus
                    value: String(Math.round((sheet.instance?.gain ?? 1)*100))
                    restoreMode: Binding.RestoreNone
                }
            }
            Text { visible: !!sheet.instance?.audiovisual; text: "%"; color: sheet.t.muted }
        }
        Text {
            Layout.fillWidth: true
            visible: !!sheet.s.error
            text: String(sheet.s.error || "")
            textFormat: Text.PlainText
            elide: Text.ElideRight
            color: sheet.t.danger
        }
        RowLayout {
            visible: !sheet.listing
            Layout.fillWidth: true
            Text { Layout.fillWidth: true; color: sheet.t.muted; text: sheet.selection.length + qsTr(" sélectionné(s)") }
            Tool {
                text: qsTr("Créer une composition liée")
                prominent: true
                enabled: sheet.selection.length > 0 && sheet.editable
                onClicked: sheet.nest()
            }
        }
        RowLayout {
            visible: sheet.listing
            Layout.fillWidth: true
            Tool {
                symbol: "trash"; hint: qsTr("Retirer cette instance"); flat: true
                enabled: !!sheet.instance && sheet.editable
                onClicked: sheet.modify("remove")
            }
            Tool {
                text: qsTr("Rendre indépendante")
                enabled: !!sheet.instance && sheet.instance.count>1 && sheet.editable
                onClicked: sheet.modify("independent")
            }
            Tool {
                text: qsTr("Dupliquer au curseur")
                enabled: !!sheet.instance && sheet.editable
                onClicked: sheet.modify("duplicateInstance")
            }
            Item { Layout.fillWidth: true }
            Tool {
                text: qsTr("Ouvrir"); prominent: true
                enabled: !!sheet.instance
                onClicked: { sheet.app.openInstance(sheet.instanceId); if (!sheet.s.error) sheet.close() }
            }
        }
    }
}
