pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

Popup {
    id: popup
    required property var app
    readonly property var t: app.theme
    readonly property var review: app.state.review
    readonly property bool waiting: !review
    readonly property bool editable: !!review && !review.readOnly
    parent: Overlay.overlay
    anchors.centerIn: parent
    width: Math.min(waiting ? 410 : 652, app.width - 24)
    height: waiting ? 126 : Math.min(432, 212 + list.count * 58, app.height - 24)
    padding: 18
    modal: true
    focus: true
    closePolicy: Popup.NoAutoClose
    background: Rectangle { radius: 6; color: popup.t.panel; border.color: popup.t.border }
    visible: app.state.opening && (!!review || delayed)
    property bool delayed: false
    Timer {
        interval: 180
        running: popup.app.state.opening
        onTriggered: popup.delayed = true
    }
    Connections {
        target: popup.app.state
        function onOpeningChanged() { popup.delayed = false }
    }
    onOpened: (waiting ? cancel : list).forceActiveFocus(Qt.TabFocusReason)
    onReviewChanged: if (visible && review) list.forceActiveFocus(Qt.TabFocusReason)
    Shortcut { sequence: "Escape"; enabled: popup.visible; onActivated: cancel.click() }
    function choose(readOnly, locate = false) {
        if (!review) return
        const candidate = review.candidate
        const item = locate ? review.items[list.currentIndex] : null
        app.dialogs.locateAfterOpen = item ? { session:candidate, id:item.id } : null
        app.send("acceptOpen", {candidate,readOnly})
        if (app.state.error) {
            app.dialogs.locateAfterOpen = null
            app.dialogs.details(app.state.error)
        } else if (app.state.session === candidate) app.fitTimeline()
    }

    contentItem: ColumnLayout {
        spacing: 12
        RowLayout {
            Glyph { symbol: popup.waiting ? "open" : "alert"; ink: popup.waiting ? popup.t.accent : popup.t.amber }
            Text {
                Layout.fillWidth: true
                color: popup.t.text
                font { pixelSize: 17; weight: Font.DemiBold }
                textFormat: Text.PlainText
                elide: Text.ElideRight
                text: popup.waiting ? qsTr("Vérification du projet…")
                    : qsTr("%1 · Originaux à retrouver (%2)").arg(popup.review.name).arg(list.count)
            }
        }
        Text {
            visible: !popup.waiting
            Layout.fillWidth: true
            color: popup.t.muted
            wrapMode: Text.Wrap
            text: qsTr("Ces fichiers sont absents, modifiés ou inaccessibles. Seuls les passages qui les utilisent seront indisponibles à l’export.")
        }
        ListView {
            id: list
            visible: !popup.waiting
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            spacing: 3
            model: popup.review?.items ?? []
            activeFocusOnTab: true
            keyNavigationEnabled: true
            Accessible.role: Accessible.List
            Accessible.name: qsTr("Originaux à retrouver")
            ScrollBar.vertical: ScrollBar {}
            Keys.onReturnPressed: if (locate.enabled) locate.click()
            delegate: Rectangle {
                id: row
                required property int index
                required property var modelData
                readonly property bool chosen: ListView.isCurrentItem
                width: list.width - 12
                height: 55
                radius: 4
                color: chosen ? popup.t.selection : popup.t.well
                border.color: chosen && list.activeFocus ? popup.t.accent : "transparent"
                Accessible.role: Accessible.ListItem
                Accessible.selected: chosen
                Accessible.name: description.text + " · " + location.text
                TapHandler { onTapped: { list.currentIndex = row.index; list.forceActiveFocus() } }
                Column {
                    anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter; margins: 10 }
                    spacing: 3
                    Text {
                        id: description
                        text: row.modelData.name + "   ·   " + (row.modelData.count === 0 ? qsTr("Chutier uniquement")
                            : row.modelData.count === 1 ? qsTr("1 plan") : qsTr("%1 plans").arg(row.modelData.count))
                        width: parent.width; elide: Text.ElideMiddle
                        textFormat: Text.PlainText; color: popup.t.text; font.weight: Font.DemiBold
                    }
                    Text {
                        id: location
                        text: row.modelData.path
                        width: parent.width; elide: Text.ElideMiddle
                        textFormat: Text.PlainText; color: popup.t.muted; font.pixelSize: 12
                    }
                }
            }
        }
        RowLayout {
            Layout.fillWidth: true
            spacing: 6
            Tool {
                id: cancel
                text: qsTr("Annuler")
                flat: true
                onClicked: popup.app.send("cancelOpen")
            }
            Item { Layout.fillWidth: true }
            Tool {
                visible: popup.editable
                text: qsTr("Ignorer pour cette session")
                onClicked: popup.choose(false)
            }
            Tool {
                visible: !popup.waiting
                text: qsTr("Ouvrir en lecture seule")
                prominent: !popup.editable
                onClicked: popup.choose(true)
            }
            Tool {
                id: locate
                text: qsTr("Retrouver…")
                hint: qsTr("Ouvrir le montage et rechercher l’original sélectionné")
                visible: popup.editable
                enabled: visible && list.currentIndex >= 0
                prominent: true
                onClicked: popup.choose(false, true)
            }
        }
    }
}
