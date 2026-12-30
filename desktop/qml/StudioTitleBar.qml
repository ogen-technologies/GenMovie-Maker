pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls

Rectangle {
    id: bar
    objectName: "titleBar"
    required property var app
    required property var projectMenu
    required property var commands
    readonly property var t: app.theme
    readonly property var s: app.state
    readonly property bool zoomed: app.visibility === Window.Maximized || app.visibility === Window.FullScreen
    readonly property bool preview: app.fullMonitor
    readonly property bool condensed: width < 1070
    readonly property bool menuOpen: layoutMenu.visible
    readonly property int transportLeft: brand.x + brand.width + 12
    readonly property int transportRight: buttons.x - 12
    readonly property var workspaces: [qsTr("Essentiel"), qsTr("Montage"), qsTr("Animation")]
    readonly property var icons: ["workspace", "edit", "curve"]
    readonly property string status: s.saving ? qsTr("Écriture…") : s.readOnly ? qsTr("Lecture seule") : s.dirty ? qsTr("Modifié")
        : s.path ? qsTr("Enregistré") : qsTr("Local")
    height: app.shortView ? 42 : app.compact ? 44 : 48
    color: t.background
    Accessible.role: Accessible.TitleBar
    Accessible.name: app.title
    function toggleMaximized() {
        if (zoomed) app.showNormal()
        else app.showMaximized()
    }

    // Sous les boutons. Un clic simple ne prend pas le focus d'un champ,
    // et un double clic sur un espace libre n'amorce pas un déplacement.
    MouseArea {
        id: moveZone
        objectName: "titleDragZone"
        anchors.fill: parent
        property point origin
        property bool moving: false
        onPressed: mouse => { origin = Qt.point(mouse.x, mouse.y); moving = false }
        onPositionChanged: mouse => {
            if (pressed && !moving && Math.abs(mouse.x-origin.x)+Math.abs(mouse.y-origin.y) >= Qt.styleHints.startDragDistance) {
                moving = true
                bar.app.startSystemMove()
            }
        }
        onDoubleClicked: bar.toggleMaximized()
    }

    Row {
        id: brand
        x: 10
        anchors.verticalCenter: parent.verticalCenter
        spacing: 8
        Image {
            objectName: "brandMark"
            anchors.verticalCenter: parent.verticalCenter
            width: bar.app.shortView ? 30 : 34
            height: width
            source: Qt.resolvedUrl("GenMovie.svg")
            sourceSize: Qt.size(96,96)
            Accessible.ignored: true
        }
        Row {
            visible: !bar.preview && !bar.condensed
            anchors.verticalCenter: parent.verticalCenter
            spacing: 4
            Text { text: "GenMovie"; color: bar.t.text; font.pixelSize: 18; font.weight: Font.Bold; font.letterSpacing: -0.5 }
            Text { text: "Maker"; color: bar.t.accent; font.pixelSize: 18; font.weight: Font.Medium; font.letterSpacing: -0.5 }
        }
        Rectangle {
            visible: !bar.preview && !bar.condensed
            anchors.verticalCenter: parent.verticalCenter
            width: 1; height: 20; color: bar.t.border
        }
        Tool {
            id: file
            objectName: "fileMenu"
            anchors.verticalCenter: parent.verticalCenter
            symbol: "menu"
            flat: true
            text: bar.width >= 1340 && !bar.preview ? qsTr("Projet") : ""
            hint: qsTr("Menu du projet")
            active: bar.projectMenu.visible
            onClicked: bar.projectMenu.open()
        }
    }

    // Le nom reste une zone déplaçable. Le survol précise le chemin complet.
    Item {
        id: project
        objectName: "projectCaption"
        visible: !bar.preview
        anchors.left: brand.right
        anchors.leftMargin: 12
        anchors.right: tabs.left
        anchors.rightMargin: 12
        height: parent.height
        clip: true
        readonly property bool showStatus: width >= 150
        Text {
            id: projectName
            objectName: "projectName"
            width: Math.min(implicitWidth, Math.max(0, parent.width - stateGroup.width - 10))
            anchors.verticalCenter: parent.verticalCenter
            text: bar.s.name || qsTr("Projet")
            textFormat: Text.PlainText
            elide: Text.ElideMiddle
            font.weight: Font.DemiBold
            font.pixelSize: 13
            color: bar.t.text
        }
        Row {
            id: stateGroup
            anchors.left: projectName.right
            anchors.leftMargin: 9
            anchors.verticalCenter: parent.verticalCenter
            spacing: 5
            Rectangle {
                width: 6; height: 6; radius: 3
                anchors.verticalCenter: parent.verticalCenter
                color: bar.s.saving ? bar.t.accent : bar.s.dirty || bar.s.readOnly ? bar.t.amber : bar.s.path ? bar.t.success : bar.t.muted
                visible: project.showStatus || bar.s.saving || bar.s.dirty || bar.s.readOnly
            }
            Text {
                visible: project.showStatus || bar.s.readOnly
                color: bar.s.saving ? bar.t.accent : bar.s.dirty || bar.s.readOnly ? bar.t.amber : bar.t.muted
                text: bar.status
                font.pixelSize: 12
            }
        }
        HoverHandler { id: captionHover }
        ToolTip.visible: captionHover.hovered && !moveZone.pressed && !bar.projectMenu.visible
        ToolTip.delay: 650
        ToolTip.text: bar.app.plainHint(bar.s.name + " · " + bar.status + "\n" + (bar.s.path || qsTr("Sans dossier"))
                      + (bar.s.readOnly ? "" : "\n" + qsTr("Renommer avec F2")))
    }

    Item {
        id: tabs
        objectName: "workspaceTabs"
        visible: !bar.preview
        width: bar.condensed ? compactSelector.width : layouts.width
        height: parent.height
        x: Math.round(Math.min(actions.x - width - 18,
                     Math.max(brand.x + brand.width + 148, (bar.width - width)/2)))
        Row {
            id: layouts
            visible: !bar.condensed
            anchors.verticalCenter: parent.verticalCenter
            spacing: 4
            Repeater {
                model: bar.workspaces
                Tool {
                    id: tab
                    required property int index
                    required property string modelData
                    objectName: "layout" + index
                    text: modelData
                    symbol: bar.icons[index]
                    iconSize: 16
                    tint: bar.t.muted
                    active: bar.app.layoutIndex === index
                    Accessible.role: Accessible.PageTab
                    Accessible.selected: active
                    implicitHeight: bar.height - 10
                    implicitWidth: 105
                    onClicked: bar.app.changeLayout(index)
                    background: Rectangle {
                        radius: 4
                        color: tab.down ? bar.t.surface : tab.hovered ? bar.t.raised : "transparent"
                        border.width: tab.visualFocus ? 2 : 0
                        border.color: bar.t.accent
                        Rectangle {
                            anchors.horizontalCenter: parent.horizontalCenter
                            y: parent.height + 2
                            height: 3; width: parent.width - 12; color: bar.t.accent
                            visible: tab.active
                        }
                    }
                }
            }
        }
        Tool {
            id: compactSelector
            objectName: "workspaceSelector"
            anchors.verticalCenter: parent.verticalCenter
            visible: bar.condensed
            symbol: "down"
            iconSize: 14
            active: true
            text: bar.workspaces[bar.app.layoutIndex] || ""
            implicitWidth: 118
            hint: qsTr("Changer de disposition")
            Accessible.name: hint + " · " + text
            onClicked: layoutMenu.open()
            Menu {
                id: layoutMenu
                y: parent.height + 3
                width: 200
                onOpened: currentIndex = bar.app.layoutIndex
                Instantiator {
                    model: bar.workspaces
                    delegate: MenuItem {
                        required property int index
                        required property string modelData
                        text: modelData
                        checkable: true
                        checked: bar.app.layoutIndex === index
                        onTriggered: bar.app.changeLayout(index)
                    }
                    onObjectAdded: (i,item) => layoutMenu.insertItem(i,item)
                    onObjectRemoved: (i,item) => layoutMenu.removeItem(item)
                }
            }
        }
    }

    Row {
        id: actions
        objectName: "projectActions"
        visible: !bar.preview
        anchors.right: buttons.left
        anchors.rightMargin: 11
        anchors.verticalCenter: parent.verticalCenter
        spacing: 5
        Tool { symbol: "search"; objectName: "openCommands"; visible: bar.width >= 1180; flat: true; hint: qsTr("Rechercher une commande   Ctrl+P"); onClicked: bar.commands.open() }
        Tool { symbol: "open"; visible: bar.width >= 850; flat: true; hint: qsTr("Ouvrir le dossier d’un projet   Ctrl+O"); onClicked: bar.app.dialogs.confirmChange("open") }
        Tool {
            objectName: "saveProject"
            symbol: "save"
            flat: true
            enabled: !bar.s.saving
            hint: bar.s.saving ? bar.status : bar.s.readOnly ? qsTr("Enregistrer une copie…") : qsTr("Enregistrer   Ctrl+S")
            onClicked: bar.app.dialogs.save()
        }
        Tool {
            objectName: "export"
            prominent: true
            symbol: bar.s.progress >= 0 ? "queue" : "export"
            text: bar.s.progress >= 0 ? Math.round(bar.s.progress*100) + " %" : qsTr("Exporter")
            implicitWidth: 105
            hint: bar.s.progress >= 0 ? qsTr("File de rendus…") : qsTr("Préparer l’export   Ctrl+E")
            onClicked: bar.s.progress >= 0 ? bar.app.dialogs.showRenders() : bar.app.dialogs.prepareExport()
        }
    }

    component WindowButton: Tool {
        id: control
        property bool closes: false
        implicitWidth: bar.app.verySmall ? 36 : 40
        implicitHeight: bar.height - 10
        iconSize: closes ? 19 : 16
        flat: true
        tint: closes && hovered ? "#ffffff" : bar.t.text
        background: Rectangle {
            radius: 4
            color: control.down ? (control.closes ? "#9d344a" : bar.t.border)
                : control.hovered ? (control.closes ? "#c4485c" : bar.t.surface) : "transparent"
            border.width: control.visualFocus ? 2 : 0
            border.color: bar.t.accent
        }
    }
    Row {
        id: buttons
        objectName: "windowButtons"
        anchors.right: parent.right
        anchors.rightMargin: 10
        anchors.verticalCenter: parent.verticalCenter
        spacing: 2
        Rectangle { anchors.verticalCenter: parent.verticalCenter; width: 1; height: 19; color: bar.t.border }
        WindowButton {
            objectName: "minimizeWindow"
            symbol: "minimize"
            hint: qsTr("Réduire")
            onClicked: bar.app.showMinimized()
        }
        WindowButton {
            objectName: "maximizeWindow"
            symbol: bar.zoomed ? "restore" : "maximize"
            hint: bar.zoomed ? qsTr("Restaurer la fenêtre") : qsTr("Agrandir la fenêtre")
            onClicked: bar.toggleMaximized()
        }
        WindowButton {
            objectName: "closeWindow"
            closes: true
            symbol: "close"
            hint: qsTr("Fermer la fenêtre   Alt+F4")
            onClicked: bar.app.close()
        }
    }
}
