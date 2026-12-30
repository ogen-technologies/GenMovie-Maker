pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

Popup {
    id: browser
    required property var app
    readonly property var routing: app.routing
    readonly property var items: routing.clips
    parent: Overlay.overlay
    anchors.centerIn: parent
    width: Math.min(590,app.width-32)
    height: Math.min(494,app.height-40)
    modal: true
    focus: true
    padding: 14
    objectName: "clipBrowser"
    background: Rectangle { color: browser.app.theme.panel; border.color: browser.app.theme.border; radius: 5 }
    onOpened: {
        const pos=items.findIndex(c => c.id===app.state.selectedClip)
        list.currentIndex=pos>=0 ? pos : Math.min(items.length-1,app.firstClipAfter(app.state.frame))
        list.forceActiveFocus()
    }
    function choose(clip) {
        if (!clip) return
        close()
        app.selectClip(clip.id)
        app.seek(clip.start)
    }
    contentItem: ColumnLayout {
        spacing: 10
        RowLayout {
            Layout.fillWidth: true
            Text { text: qsTr("Plans · %1").arg(browser.routing.pair); color: browser.app.theme.text; font.weight: Font.DemiBold; Layout.fillWidth: true }
            Tool { text: qsTr("Précédente"); compact: true; enabled: browser.routing.index>0; onClicked: browser.routing.nextTrack(-1) }
            Tool { text: qsTr("Suivante"); compact: true; enabled: browser.routing.index<browser.routing.tracks.length-1; onClicked: browser.routing.nextTrack(1) }
            Tool { flat: true; compact: true; symbol: "close"; hint: qsTr("Fermer la liste"); onClicked: browser.close() }
        }
        ListView {
            id: list
            model: browser.items
            Layout.fillWidth: true
            Layout.fillHeight: true
            activeFocusOnTab: true
            clip: true
            reuseItems: true
            boundsBehavior: Flickable.StopAtBounds
            Accessible.role: Accessible.List
            Accessible.name: qsTr("Plans de la piste %1").arg(browser.routing.video)
            Keys.onReturnPressed: browser.choose(browser.items[currentIndex])
            Keys.onEnterPressed: browser.choose(browser.items[currentIndex])
            ScrollBar.vertical: ScrollBar {}
            delegate: Rectangle {
                id: row
                required property var modelData
                required property int index
                readonly property string name: browser.app.asset(modelData.asset)?.name || ""
                readonly property bool chosen: ListView.isCurrentItem
                width: list.width-12
                height: 40
                radius: 3
                color: chosen ? browser.app.theme.selection : browser.app.theme.well
                border.color: chosen && list.activeFocus ? browser.app.theme.accent : browser.app.theme.grid
                Accessible.role: Accessible.ListItem
                Accessible.name: qsTr("%1, début %2, fin %3").arg(name).arg(modelData.start).arg(modelData.end-1)
                Accessible.selected: chosen
                Accessible.onPressAction: browser.choose(modelData)
                RowLayout {
                    anchors.fill: parent
                    anchors.margins: 7
                    Text { text: row.index+1; color: browser.app.theme.muted; Layout.preferredWidth: 42 }
                    Text {
                        Layout.fillWidth: true; color: browser.app.theme.text
                        text: row.name; textFormat: Text.PlainText; elide: Text.ElideMiddle
                    }
                    Text {
                        text: browser.app.tc(row.modelData.start)+"  →  "+browser.app.tc(row.modelData.end-1)
                        color: browser.app.theme.accent; font.family: "monospace"
                    }
                }
                MouseArea { anchors.fill: parent; onClicked: browser.choose(row.modelData) }
            }
            Text { anchors.centerIn: parent; color: browser.app.theme.muted; text: qsTr("Piste vide"); visible: !list.count }
        }
        Text { text: qsTr("↑ ↓  Parcourir     Entrée  Sélectionner     Échap  Fermer"); color: browser.app.theme.muted }
    }
}
