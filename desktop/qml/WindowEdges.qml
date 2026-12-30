pragma ComponentBehavior: Bound
import QtQuick

// Les coordonnées et tailles sont logiques. Le compositeur gère lui-même
// les contraintes, les changements d’écran et la fin du redimensionnement.
Item {
    id: frame
    objectName: "windowEdges"
    required property var app
    readonly property int edge: 5
    readonly property int corner: 10

    Repeater {
        model: [Qt.LeftEdge, Qt.TopEdge, Qt.RightEdge, Qt.BottomEdge,
                Qt.LeftEdge | Qt.TopEdge, Qt.RightEdge | Qt.TopEdge,
                Qt.LeftEdge | Qt.BottomEdge, Qt.RightEdge | Qt.BottomEdge]
        MouseArea {
            required property int modelData
            objectName: "resizeEdge" + modelData
            readonly property bool verticalSide: !!(modelData & (Qt.LeftEdge | Qt.RightEdge))
            readonly property bool horizontalSide: !!(modelData & (Qt.TopEdge | Qt.BottomEdge))
            readonly property bool diagonal: verticalSide && horizontalSide
            width: diagonal ? frame.corner : verticalSide ? frame.edge : frame.width - 2*frame.corner
            height: diagonal ? frame.corner : horizontalSide ? frame.edge : frame.height - 2*frame.corner
            x: !verticalSide ? frame.corner : modelData & Qt.RightEdge ? frame.width-width : 0
            y: !horizontalSide ? frame.corner : modelData & Qt.BottomEdge ? frame.height-height : 0
            hoverEnabled: true
            cursorShape: !diagonal ? (verticalSide ? Qt.SizeHorCursor : Qt.SizeVerCursor)
                : !!(modelData & Qt.TopEdge) === !!(modelData & Qt.LeftEdge)
                    ? Qt.SizeFDiagCursor : Qt.SizeBDiagCursor
            onPressed: frame.app.startSystemResize(modelData)
        }
    }
}
