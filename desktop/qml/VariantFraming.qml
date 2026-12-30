pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts

ColumnLayout {
    id: panel
    required property var view
    readonly property var s: view.s
    readonly property var t: view.t
    readonly property bool ready: s.originalSerial>0 && preview.status===Image.Ready
    readonly property bool showFrame: view.creating || !!view.active
    spacing: 5
    RowLayout {
        Layout.fillWidth: true
        Text {
            Layout.fillWidth: true
            color: panel.t.muted
            font.pixelSize: 12
            text: qsTr("Montage original · %1").arg(panel.view.sizeText(panel.s.format))
            elide: Text.ElideRight
        }
        Tool {
            symbol: "grid"; compact: true; flat: true
            hint: qsTr("Repères du cadre de sortie")
            active: panel.view.app.guide
            onClicked: panel.view.app.guide=!panel.view.app.guide
        }
    }
    Rectangle {
        id: stage
        Layout.fillWidth: true; Layout.fillHeight: true
        color: "#090e13"
        radius: 4
        clip: true
        Text {
            visible: !panel.ready
            anchors.centerIn: parent
            color: panel.t.muted
            text: qsTr("Chargement de l’image…")
        }
        Item {
            id: imageArea
            anchors.centerIn: parent
            readonly property real scaleFactor: Math.max(0,Math.min((stage.width-20)/panel.s.format.width,
                                                                     (stage.height-20)/panel.s.format.height))
            width: panel.s.format.width*scaleFactor
            height: panel.s.format.height*scaleFactor
            visible: panel.ready
            Image {
                id: preview
                objectName: "variantOriginalImage"
                anchors.fill: parent
                cache: false
                retainWhileLoading: false
                smooth: true
                source: panel.view.visible && panel.s.originalSerial>0 ?
                    "image://frames/original-"+panel.s.originalSerial : ""
                Accessible.name: qsTr("Montage original, image %1").arg(panel.s.frame)
            }
            Item {
                id: matte
                visible: panel.showFrame
                anchors.fill: parent
                readonly property real baseWidth: Math.min(width,height*panel.view.ratio)
                readonly property real cropW: baseWidth/panel.view.pose.zoom
                readonly property real cropH: cropW/panel.view.ratio
                readonly property real travelX: Math.max(0,width-cropW)
                readonly property real travelY: Math.max(0,height-cropH)
                readonly property real leftEdge: travelX*panel.view.pose.x
                readonly property real topEdge: travelY*panel.view.pose.y
                readonly property color shade: "#ae070e18"
                Rectangle { width: matte.leftEdge; height: parent.height; color: matte.shade }
                Rectangle { x: matte.leftEdge+matte.cropW; width: Math.max(0,parent.width-x); height: parent.height; color: matte.shade }
                Rectangle { x: matte.leftEdge; width: matte.cropW; height: matte.topEdge; color: matte.shade }
                Rectangle {
                    x: matte.leftEdge; y: matte.topEdge+matte.cropH
                    width: matte.cropW; height: Math.max(0,parent.height-y); color: matte.shade
                }
                MouseArea {
                    anchors.fill: parent
                    enabled: panel.view.canKey && !panel.view.draft
                    cursorShape: Qt.CrossCursor
                    onClicked: mouse => {
                        const next={}
                        if (matte.travelX>0.1) next.x=(mouse.x-matte.cropW/2)/matte.travelX
                        if (matte.travelY>0.1) next.y=(mouse.y-matte.cropH/2)/matte.travelY
                        panel.view.change(next)
                    }
                }
                Rectangle {
                    id: frame
                    objectName: "variantFraming"
                    x: matte.leftEdge; y: matte.topEdge
                    width: matte.cropW; height: matte.cropH
                    border.color: panel.view.creating ? panel.t.amber : panel.t.accent
                    border.width: 1
                    color: "transparent"
                    Rectangle {
                        visible: panel.view.app.guide
                        anchors.centerIn: parent
                        width: parent.width*0.9; height: parent.height*0.9
                        border.color: "#99ffffff"; color: "transparent"
                    }
                    Repeater {
                        model: 2
                        Item {
                            required property int index
                            anchors.fill: parent
                            visible: panel.view.app.guide || drag.pressed
                            Rectangle { x: parent.width*(parent.index+1)/3; width: 1; height: parent.height; color: "#94ffffff" }
                            Rectangle { y: parent.height*(parent.index+1)/3; height: 1; width: parent.width; color: "#94ffffff" }
                        }
                    }
                    MouseArea {
                        id: drag
                        objectName: "variantDrag"
                        anchors.fill: parent
                        enabled: panel.view.canKey
                        cursorShape: pressed ? Qt.ClosedHandCursor : Qt.OpenHandCursor
                        preventStealing: true
                        Accessible.name: qsTr("Déplacer la fenêtre de recadrage")
                        property point origin
                        property point start
                        property bool tracking: false
                        onPressed: mouse => {
                            forceActiveFocus()
                            tracking=panel.view.begin()
                            origin=mapToItem(matte,mouse.x,mouse.y)
                            start=Qt.point(panel.view.pose.x,panel.view.pose.y)
                        }
                        onPositionChanged: mouse => {
                            if (!pressed || !tracking || !panel.view.draft) return
                            const p=mapToItem(matte,mouse.x,mouse.y)
                            let dx=p.x-origin.x, dy=p.y-origin.y
                            if ((mouse.modifiers & Qt.ShiftModifier) && matte.travelX>0.1 && matte.travelY>0.1) {
                                if (Math.abs(dx)>Math.abs(dy)) dy=0
                                else dx=0
                            }
                            panel.view.update({
                                x: matte.travelX>0.1 ? start.x+dx/matte.travelX : start.x,
                                y: matte.travelY>0.1 ? start.y+dy/matte.travelY : start.y
                            })
                        }
                        onReleased: { if (tracking) panel.view.finish(true); tracking=false }
                        onCanceled: { if (tracking) panel.view.finish(false); tracking=false }
                    }
                    MouseArea {
                        id: resize
                        objectName: "variantResize"
                        width: 20; height: 20
                        x: frame.width-width/2; y: frame.height-height/2
                        visible: panel.view.canKey && frame.height>=36 && frame.width>=36 || pressed
                        cursorShape: Qt.SizeFDiagCursor
                        preventStealing: true
                        Accessible.name: qsTr("Redimensionner le cadre en conservant ses proportions")
                        property bool tracking: false
                        property point anchor
                        property point origin
                        property real initialWidth
                        onPressed: mouse => {
                            forceActiveFocus()
                            tracking=panel.view.begin()
                            anchor=Qt.point(frame.x,frame.y)
                            origin=mapToItem(matte,mouse.x,mouse.y)
                            initialWidth=frame.width
                        }
                        onPositionChanged: mouse => {
                            if (!pressed || !tracking || !panel.view.draft) return
                            const p=mapToItem(matte,mouse.x,mouse.y)
                            const slope=1/panel.view.ratio
                            const delta=((p.x-origin.x)+(p.y-origin.y)*slope)/(1+slope*slope)
                            const maximum=Math.min(matte.width-anchor.x,(matte.height-anchor.y)/slope)
                            const w=panel.view.app.clamp(initialWidth+delta,matte.baseWidth/4,maximum)
                            const h=w*slope, value=panel.view.pose
                            panel.view.update({zoom:matte.baseWidth/w,
                                x: matte.width-w>0.1 ? anchor.x/(matte.width-w) : value.x,
                                y: matte.height-h>0.1 ? anchor.y/(matte.height-h) : value.y})
                        }
                        onReleased: { if (tracking) panel.view.finish(true); tracking=false }
                        onCanceled: { if (tracking) panel.view.finish(false); tracking=false }
                        Rectangle {
                            anchors.centerIn: parent
                            width: 10; height: 10; radius: 2
                            color: frame.border.color; border.color: panel.t.ink
                        }
                    }
                }
            }
        }
    }
}
