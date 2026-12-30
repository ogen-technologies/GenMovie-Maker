pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: band
    required property var line
    readonly property var app: line.app
    readonly property var t: line.t
    objectName: "rangeRuler"
    visible: app.rangeSet

    // Brouillon d’un seul bord. La sortie est la frontière après l’image O.
    property int edge: 0
    property real originX: 0
    property real draft: 0
    readonly property bool dragging: edge !== 0
    readonly property real start: edge < 0 ? draft : app.rangeIn
    readonly property real end: edge > 0 ? draft : app.rangeEnd
    readonly property real startX: line.at(start)
    readonly property real endX: line.at(end)

    function begin(outgoing, x) {
        if (line.s.playing) app.send("pause")
        line.forceActiveFocus(Qt.MouseFocusReason)
        originX = x
        draft = outgoing ? app.rangeEnd : app.rangeIn
        edge = outgoing ? 1 : -1
    }
    function updateDraft(x) {
        if (!dragging) return
        // Le déplacement est relatif au point saisi, même quand les
        // poignées sont décalées pour rester accessibles sur une image.
        const dx = x - originX
        const delta = Math.abs(dx) < 2 && line.px < 2 ? 0 : Math.round(dx / line.px)
        draft = edge > 0 ? app.clamp(app.rangeEnd + delta, app.rangeIn + 1, app.duration)
                         : app.clamp(app.rangeIn + delta, 0, app.rangeEnd - 1)
    }
    function release(x) {
        if (!dragging) return
        updateDraft(x)
        const first = start, until = end
        cancel()
        if (first !== app.rangeIn || until !== app.rangeEnd)
            app.workRange.setBounds(first, until)
    }
    function cancel() { edge = 0 }

    onVisibleChanged: if (!visible) cancel()
    Connections {
        target: band.app
        function onAbortGesture() { band.cancel() }
    }
    Connections {
        target: band.app.workRange
        function onMarksChanged() { band.cancel() }
    }
    Connections {
        target: band.line.s
        function onSessionChanged() { band.cancel() }
        function onRevisionChanged() { band.cancel() }
        function onBreadcrumbChanged() { band.cancel() }
    }
    Connections {
        target: band.line
        function onFirstChanged() { band.cancel() }
        function onPxChanged() { band.cancel() }
    }

    Rectangle {
        x: band.app.clamp(band.startX, 0, band.width)
        width: Math.max(0, Math.min(band.width, band.endX) - x)
        height: band.height
        color: "#3328b9b1"
        Rectangle { width: parent.width; height: 2; color: band.t.accent }
    }

    // Le haut de la règle reste libre pour la tête de lecture. En dessous,
    // les cibles se séparent sans déplacer les traits des bornes réelles.
    readonly property int gripWidth: 22
    function centered(x) {
        return app.clamp(Math.round(x) - gripWidth/2, 0, width - gripWidth)
    }
    function onScreen(x) { return x >= -0.001 && x <= width + 0.001 }
    readonly property bool narrow: onScreen(startX) && onScreen(endX)
        && centered(endX) - centered(startX) < gripWidth + 2
    readonly property real middle: app.clamp(Math.round((startX + endX)/2),
                                            gripWidth + 1, width - gripWidth - 1)
    function coversLabel(x, w) {
        return visible && (entry.covers(x, w) || exitGrip.covers(x, w))
    }

    component Grip: MouseArea {
        id: grip
        required property bool outgoing
        readonly property real boundary: outgoing ? band.endX : band.startX
        readonly property bool held: band.edge === (outgoing ? 1 : -1)
        readonly property string clock: band.app.tc(outgoing ? band.end - 1 : band.start)
        visible: held || band.onScreen(boundary)
        x: band.narrow ? band.middle + (outgoing ? 1 : -1-width) : band.centered(boundary)
        width: band.gripWidth
        height: Math.min(18, band.height - 7)
        anchors.bottom: parent.bottom
        hoverEnabled: true
        preventStealing: true
        cursorShape: Qt.SizeHorCursor
        Accessible.role: Accessible.Button
        Accessible.name: outgoing ? qsTr("Dernière image incluse à %1").arg(clock)
                                  : qsTr("Entrée à %1").arg(clock)
        Accessible.onPressAction: band.app.editRange()
        function covers(left, size) { return visible && left < x + width + 2 && left + size > x - 2 }
        onPressed: mouse => {
            if (band.line.dragging || band.app.motion.editing) {
                mouse.accepted = false
                return
            }
            band.begin(outgoing, mapToItem(band, mouse.x, mouse.y).x)
        }
        onPositionChanged: mouse => {
            if (held) band.updateDraft(mapToItem(band, mouse.x, mouse.y).x)
        }
        onReleased: mouse => {
            if (held) band.release(mapToItem(band, mouse.x, mouse.y).x)
        }
        onCanceled: band.cancel()
        onDoubleClicked: {
            band.cancel()
            band.app.editRange()
        }
        Rectangle {
            visible: band.onScreen(grip.boundary)
            x: band.app.clamp(Math.round(grip.boundary) - (grip.outgoing ? 2 : 0), 0, band.width-2) - grip.x
            anchors.bottom: parent.bottom
            width: 2
            height: band.height
            color: grip.held ? band.t.amber : band.t.accent
        }
        Rectangle {
            anchors.fill: parent
            radius: 3
            color: grip.held ? band.t.amber : grip.containsMouse ? band.t.accent : band.t.selection
            border.color: grip.held ? band.t.amber : band.t.accent
            Text {
                anchors.centerIn: parent
                text: grip.outgoing ? "O" : "I"
                color: grip.held || grip.containsMouse ? band.t.ink : band.t.accent
                font.pixelSize: Math.min(12, parent.height - 1)
                font.weight: Font.Bold
            }
        }
    }
    Grip { id: entry; objectName: "rangeInHandle"; outgoing: false }
    Grip { id: exitGrip; objectName: "rangeOutHandle"; outgoing: true }
    Rectangle {
        readonly property var handle: band.edge > 0 ? exitGrip : entry
        visible: band.dragging
        x: band.app.clamp(handle.x + (handle.width-width)/2, 2, band.width - width - 2)
        y: band.height + 4
        width: readout.implicitWidth + 16
        height: 24
        radius: 4
        color: band.t.background
        border.color: band.t.amber
        Text {
            id: readout
            anchors.centerIn: parent
            font.family: "monospace"
            font.pixelSize: 12
            color: band.t.amber
            text: (parent.handle.outgoing ? "O  " : "I  ") + parent.handle.clock
        }
    }
}
