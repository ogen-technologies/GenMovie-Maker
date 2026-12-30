pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls

Tool {
    id: selector
    required property var app
    readonly property var routing: app.routing
    readonly property bool menuOpen: menu.visible
    property bool abbreviated: false
    objectName: "targetTrack"
    compact: true
    active: true
    text: (abbreviated ? routing.video : routing.pair) + "  ▾"
    hint: qsTr("Piste cible pour importer, insérer et couper · %1").arg(routing.pair)
    onClicked: menu.popup()
    Menu {
        id: menu
        margins: 5
        width: 254
        Instantiator {
            model: selector.routing.tracks.slice().reverse()
            delegate: MenuItem {
                required property var modelData
                text: qsTr("Cibler %1 et %2").arg(selector.routing.label(modelData.id)).arg(selector.routing.label(modelData.id,true))
                checkable: true
                checked: selector.routing.s.activeTrack===modelData.id
                onTriggered: selector.routing.target(modelData.id)
            }
            onObjectAdded: (i,item) => menu.insertItem(i,item)
            onObjectRemoved: (i,item) => menu.removeItem(item)
        }
        MenuSeparator {}
        MenuItem { text: qsTr("Ajouter une paire"); enabled: selector.routing.canAdd; onTriggered: selector.routing.add() }
        MenuItem { text: qsTr("Retirer la paire vide"); enabled: selector.routing.canRemove; onTriggered: selector.routing.remove() }
        MenuItem {
            text: qsTr("Réglages de la piste")
            onTriggered: {
                selector.routing.target(selector.routing.s.activeTrack)
                if (!selector.app.showInspector) selector.app.toggleInspector()
            }
        }
        MenuItem {
            text: qsTr("Liste des plans…")
            onTriggered: selector.app.showClips()
        }
    }
}
