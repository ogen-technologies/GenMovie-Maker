pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls

Item {
    id: bar
    required property var app
    required property var commands
    readonly property bool menuOpen: projectActions.visible || titleBar.menuOpen
    height: titleBar.height + (app.fullMonitor ? 0 : transport.height)

    StudioTitleBar {
        id: titleBar
        width: parent.width
        app: bar.app
        projectMenu: projectActions
        commands: bar.commands
    }
    ProjectMenu {
        id: projectActions
        app: bar.app
        commands: bar.commands
        x: 8
        y: titleBar.height
    }
    StudioTransport {
        id: transport
        app: bar.app
        x: bar.app.fullMonitor ? titleBar.transportLeft : 0
        y: bar.app.fullMonitor ? 0 : titleBar.height
        width: bar.app.fullMonitor ? titleBar.transportRight - x : parent.width
        height: bar.app.fullMonitor ? titleBar.height : bar.app.shortView ? 42 : bar.app.compact ? 50 : 56
    }
}
