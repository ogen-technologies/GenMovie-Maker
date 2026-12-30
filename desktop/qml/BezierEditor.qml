pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts

ColumnLayout {
    id: bezier
    required property var app
    required property var style
    property int point: 1
    property var preview: null
    readonly property var points: preview || style.path || [[0,1],[0,0],[1,0],[1,1]]
    readonly property bool dragging: preview!==null
    signal edited(var path)
    function update(point,x,y) {
        const path=points.map(p => p.slice())
        path[point]=[app.clamp(x,0,1),app.clamp(y,0,1)]
        return path
    }
    onStyleChanged: preview=null
    onVisibleChanged: preview=null
    onPointsChanged: chart.requestPaint()
    Connections { target: bezier.app; function onAbortGesture() { bezier.preview=null } }
    RowLayout {
        Layout.fillWidth: true
        Text { text: qsTr("Point"); color: bezier.app.theme.muted; font.pixelSize: 12; Layout.fillWidth: true }
        Repeater {
            model: 4
            Tool {
                required property int index
                text: String(index+1)
                compact: true
                objectName: "shapePoint"+index
                hint: qsTr("Sélectionner le point %1").arg(index+1)
                active: bezier.point===index
                onClicked: bezier.point=index
            }
        }
    }
    Rectangle {
        Layout.fillWidth: true
        Layout.preferredHeight: 114
        color: bezier.app.theme.well
        radius: 4
        Canvas {
            id: chart
            anchors.fill: parent
            anchors.margins: 8
            onVisibleChanged: { if (visible) requestPaint() }
            onPaint: {
                const c=getContext("2d")
                c.reset()
                const p=bezier.points.map(pt => Qt.point(pt[0]*width,pt[1]*height))
                c.strokeStyle=bezier.app.theme.muted
                c.beginPath()
                c.moveTo(p[0].x,p[0].y)
                c.lineTo(p[1].x,p[1].y)
                c.moveTo(p[2].x,p[2].y)
                c.lineTo(p[3].x,p[3].y)
                c.stroke()
                c.beginPath()
                c.moveTo(p[0].x,p[0].y)
                c.bezierCurveTo(p[1].x,p[1].y,p[2].x,p[2].y,p[3].x,p[3].y)
                c.closePath()
                c.fillStyle="#332fd5cf"
                c.fill()
                c.strokeStyle=bezier.app.theme.accent
                c.stroke()
            }
            Repeater {
                model: 4
                Rectangle {
                    required property int index
                    readonly property bool active: bezier.point===index
                    x: bezier.points[index][0]*chart.width-width/2
                    y: bezier.points[index][1]*chart.height-height/2
                    z: active ? 2 : 1
                    width: 14; height: 14; radius: 7
                    color: active ? bezier.app.theme.amber : bezier.app.theme.text
                    Text { anchors.centerIn: parent; color: bezier.app.theme.ink; text: parent.index+1; font.pixelSize: 10 }
                    MouseArea {
                        objectName: "shapeHandle"+parent.index
                        anchors.fill: parent; anchors.margins: -3
                        preventStealing: true
                        cursorShape: Qt.SizeAllCursor
                        focus: false
                        onPressed: {
                            forceActiveFocus()
                            bezier.point=parent.index
                            bezier.preview=bezier.points
                        }
                        onPositionChanged: mouse => {
                            if (!pressed || !bezier.dragging) return
                            const p=mapToItem(chart,mouse.x,mouse.y)
                            bezier.preview=bezier.update(bezier.point,p.x/chart.width,p.y/chart.height)
                        }
                        Keys.onEscapePressed: bezier.preview=null
                        onCanceled: bezier.preview=null
                        onReleased: {
                            const proposed=bezier.preview
                            bezier.preview=null
                            if (proposed && proposed!==bezier.points) bezier.edited(proposed)
                        }
                    }
                }
            }
        }
    }
    RowLayout {
        Layout.fillWidth: true
        Repeater {
            model: ["X","Y"]
            ValueEditor {
                required property int index
                required property string modelData
                objectName: "shape"+modelData
                label: qsTr("Point %1, axe %2").arg(bezier.point+1).arg(modelData)
                Layout.fillWidth: true
                unit: modelData+" %"
                minimum: 0; maximum: 100; decimals: 1
                value: bezier.points[bezier.point][index]*100
                onEdited: v => {
                    const pair=bezier.points[bezier.point].slice()
                    pair[index]=v/100
                    bezier.edited(bezier.update(bezier.point,pair[0],pair[1]))
                }
            }
        }
    }
}
