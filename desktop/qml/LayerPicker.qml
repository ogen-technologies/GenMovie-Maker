pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

Popup {
    id: picker
    required property var app
    readonly property var s: app.state
    readonly property var t: app.theme
    property var entries: []
    property double atFrame: 0
    objectName: "layerPicker"
    parent: Overlay.overlay
    anchors.centerIn: parent
    width: Math.min(570, app.width - 30)
    height: Math.min(app.height - 30, 106 + Math.min(entries.length, 7) * 44)
    padding: 14
    modal: true
    focus: true
    background: Rectangle { radius: 5; color: picker.t.panel; border.color: picker.t.border }

    function present(pos, items) {
        atFrame = pos
        entries = items
        open()
    }
    function choose(index) {
        const item = entries[index]
        if (!visible || !item) return
        close()
        if (s.frame !== atFrame) app.seek(atFrame)
        if (item.composition) app.openInstance(item.id)
        else app.selectTitle(item.id)
    }
    function label(item) {
        if (item.composition) return qsTr("Composition")
        switch (item.graphic?.kind) {
        case "caption": return qsTr("Sous-titre")
        case "rectangle": return qsTr("Rectangle")
        case "ellipse": return qsTr("Ellipse")
        case "bezier": return qsTr("Tracé de Bézier")
        case "null": return qsTr("Objet nul")
        default: return qsTr("Titre")
        }
    }
    onOpened: {
        const current = app.clipMode ? -1 : entries.findIndex(item => item.id === s.selectedTitle)
        list.currentIndex = Math.max(0, current)
        list.positionViewAtIndex(list.currentIndex, ListView.Contain)
        list.forceActiveFocus()
    }
    onClosed: entries = []
    Connections {
        target: picker.s
        enabled: picker.visible
        function onRevisionChanged() { picker.close() }
        function onSessionChanged() { picker.close() }
        function onBreadcrumbChanged() { picker.close() }
    }
    contentItem: ColumnLayout {
        spacing: 9
        RowLayout {
            Text {
                id: heading
                Layout.fillWidth: true
                text: qsTr("Calques à %1").arg(picker.app.tc(picker.atFrame))
                color: picker.t.text
                font.weight: Font.DemiBold
            }
            Tool { symbol: "close"; flat: true; hint: qsTr("Fermer"); onClicked: picker.close() }
        }
        ListView {
            id: list
            objectName: "layerChoices"
            model: picker.entries
            Layout.fillWidth: true
            Layout.fillHeight: true
            activeFocusOnTab: true
            boundsBehavior: Flickable.StopAtBounds
            clip: true
            reuseItems: true
            Accessible.role: Accessible.List
            Accessible.name: heading.text
            Keys.onReturnPressed: picker.choose(currentIndex)
            Keys.onEnterPressed: picker.choose(currentIndex)
            Keys.onSpacePressed: picker.choose(currentIndex)
            ScrollBar.vertical: ScrollBar {}
            delegate: Rectangle {
                id: row
                required property var modelData
                required property int index
                readonly property bool chosen: ListView.isCurrentItem
                readonly property string name: (modelData.name || modelData.text || "").replace(/\s+/g, " ")
                readonly property string kind: picker.label(modelData)
                width: list.width - 12
                height: 44
                radius: 4
                color: chosen ? picker.t.selection : hover.hovered ? picker.t.raised : picker.t.well
                border.color: chosen && list.activeFocus ? picker.t.accent : picker.t.grid
                Accessible.role: Accessible.ListItem
                Accessible.name: (index + 1) + " · " + kind + " · " + name + " · " + span.text
                Accessible.selected: chosen
                Accessible.onPressAction: picker.choose(index)
                RowLayout {
                    anchors.fill: parent
                    anchors.margins: 8
                    spacing: 10
                    Text { text: row.index + 1; color: picker.t.muted; Layout.minimumWidth: 22 }
                    Text {
                        text: row.kind
                        color: row.modelData.composition ? picker.t.violet : picker.t.amber
                        font.pixelSize: 12
                    }
                    Text {
                        text: row.name
                        textFormat: Text.PlainText
                        color: picker.t.text
                        Layout.fillWidth: true
                        Layout.minimumWidth: 0
                        elide: Text.ElideRight
                    }
                    Text {
                        id: span
                        text: picker.app.tc(row.modelData.start) + " → " + picker.app.tc(row.modelData.end - 1)
                        color: picker.t.muted
                        font.family: "monospace"
                        font.pixelSize: 12
                    }
                }
                HoverHandler { id: hover }
                MouseArea { anchors.fill: parent; onClicked: picker.choose(row.index) }
            }
        }
        Text {
            text: qsTr("↑ ↓  Parcourir     Entrée  Sélectionner ou ouvrir     Échap  Fermer")
            color: picker.t.muted
            font.pixelSize: 12
        }
    }
}
