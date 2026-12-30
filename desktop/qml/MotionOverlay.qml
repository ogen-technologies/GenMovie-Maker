pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls

Item {
    id: overlay
    required property var app
    required property real factor
    readonly property var m: app.motion
    readonly property var s: app.state
    readonly property var t: app.theme
    readonly property bool clipMode: app.clipMode
    readonly property var box: s.bounds || []
    readonly property real titleX: s.values?.world_x ?? m.at("x")
    readonly property real titleY: s.values?.world_y ?? m.at("y")
    readonly property bool nullLayer: app.titleItem?.graphic?.kind==="null"
    readonly property bool measured: box.length === 4 && box[2]>0 && box[3]>0
    readonly property var look: app.clipItem?.look || ({})
    readonly property point videoPivot: Qt.point((look.anchor_x ?? 0.5)*width+m.at("pan_x")*factor,
                                                 (look.anchor_y ?? 0.5)*height+m.at("pan_y")*factor)
    property real guideX: -1
    property real guideY: -1
    property string caption: ""
    visible: m.inside && !s.playing && enabled
    onVisibleChanged: { if (!visible && m.editing) app.abortGesture() }

    Canvas {
        id: trail
        anchors.fill: parent
        readonly property var points: overlay.s.trajectory
        readonly property real scaleFactor: overlay.factor
        visible: !overlay.clipMode && overlay.m.showPath && points.length>1
        onVisibleChanged: { if (visible) requestPaint() }
        onPointsChanged: requestPaint()
        onScaleFactorChanged: requestPaint()
        onPaint: {
            const c=getContext("2d")
            c.reset()
            c.lineWidth=1.5
            c.strokeStyle="#f5bf72"
            c.fillStyle="#f5bf72"
            c.globalAlpha=0.86
            c.beginPath()
            for (let i=0;i<points.length;++i) {
                const p=points[i]
                if (i===0) c.moveTo(p.x*scaleFactor,p.y*scaleFactor)
                else c.lineTo(p.x*scaleFactor,p.y*scaleFactor)
            }
            c.stroke()
            for (const point of points) {
                if (!point.key) continue
                const x=point.x*scaleFactor,y=point.y*scaleFactor
                c.beginPath(); c.moveTo(x-5,y); c.lineTo(x,y-5); c.lineTo(x+5,y); c.lineTo(x,y+5); c.closePath()
                c.fill(); c.strokeStyle="#563915"; c.stroke()
            }
        }
        MouseArea {
            anchors.fill: parent
            hoverEnabled: true
            property real frame: -1
            cursorShape: frame>=0 ? Qt.PointingHandCursor : Qt.ArrowCursor
            function nearest(x,y) {
                let found=-1, radius=9
                for (const point of trail.points) {
                    if (!point.key) continue
                    const d=Math.hypot(point.x*overlay.factor-x,point.y*overlay.factor-y)
                    if (d<radius) { found=point.frame; radius=d }
                }
                return found
            }
            onPositionChanged: mouse => frame=nearest(mouse.x,mouse.y)
            onPressed: mouse => {
                frame=nearest(mouse.x,mouse.y)
                if (frame<0) mouse.accepted=false
            }
            onClicked: { if (frame>=0) overlay.app.seek(frame) }
            ToolTip.visible: containsMouse && frame>=0
            ToolTip.text: qsTr("Aller à l’image ") + frame
            ToolTip.delay: 350
        }
    }
    Rectangle {
        id: bounds
        objectName: "titleBounds"
        visible: !overlay.clipMode
        readonly property real w: overlay.measured ? overlay.box[2]*overlay.factor : 0
        readonly property real h: overlay.measured ? overlay.box[3]*overlay.factor : 0
        width: overlay.nullLayer ? 34 : Math.max(36,w)
        height: overlay.nullLayer ? 34 : Math.max(20,h)
        x: (overlay.measured && !overlay.nullLayer ? overlay.box[0]*overlay.factor + w/2 : overlay.titleX*overlay.factor) - width/2
        y: (overlay.measured && !overlay.nullLayer ? overlay.box[1]*overlay.factor + h/2 : overlay.titleY*overlay.factor) - height/2
        color: "transparent"
        radius: overlay.nullLayer ? width/2 : 0
        border.color: overlay.nullLayer ? overlay.t.amber : overlay.t.accent
        Rectangle { visible: overlay.nullLayer; anchors.centerIn: parent; width: 46; height: 1; color: overlay.t.amber }
        Rectangle { visible: overlay.nullLayer; anchors.centerIn: parent; width: 1; height: 46; color: overlay.t.amber }
        StageDrag { objectName: "titleDrag"; anchors.fill: parent; overlay: overlay; video: false }
        Repeater {
            model: overlay.nullLayer ? 0 : 3
            Rectangle {
                required property int index
                width: 6; height: 6
                x: (index%2 ? bounds.width : 0)-3
                y: (index>1 ? bounds.height : 0)-3
                color: overlay.t.accent
                border.color: overlay.t.selection
            }
        }
        StageDrag {
            objectName: "titleScale"; overlay: overlay; video: false; scaling: true
            visible: !overlay.nullLayer
            width: 18; height: 18
            x: bounds.width-9; y: bounds.height-9
            Rectangle { width: 9; height: 9; color: overlay.t.accent; border.color: overlay.t.ink; anchors.centerIn: parent }
        }
    }
    Rectangle {
        objectName: "graphicPivot"
        readonly property var graphic: overlay.app.titleItem?.graphic
        readonly property real px: overlay.s.values?.pivot_x ?? NaN
        readonly property real py: overlay.s.values?.pivot_y ?? NaN
        visible: !overlay.clipMode && Number.isFinite(px) && Number.isFinite(py)
            && Math.hypot(graphic?.anchor_x ?? 0,graphic?.anchor_y ?? 0) > 0.001
        x: visible ? px*overlay.factor-width/2 : 0
        y: visible ? py*overlay.factor-height/2 : 0
        width: 11; height: width; radius: width/2
        color: "#b2171e29"
        border.color: overlay.t.amber
        Rectangle {
            anchors.centerIn: parent
            width: 3; height: width; radius: width/2
            color: overlay.t.amber
        }
    }
    Rectangle {
        visible: overlay.clipMode
        anchors.fill: parent
        color: "transparent"
        border.color: overlay.t.blue
        StageDrag { objectName: "clipDrag"; anchors.fill: parent; overlay: overlay; video: true }
        Canvas {
            id: matte
            anchors.fill: parent
            visible: overlay.m.masked && overlay.m.kind.startsWith("mask_")
            readonly property real centerX: overlay.m.at("mask_x")*width
            readonly property real centerY: overlay.m.at("mask_y")*height
            readonly property real extentX: (overlay.look.mask_width ?? 0.75)*width
            readonly property real extentY: (overlay.look.mask_height ?? 0.75)*height
            readonly property bool ellipse: overlay.look.mask==="ellipse"
            onCenterXChanged: requestPaint()
            onCenterYChanged: requestPaint()
            onExtentXChanged: requestPaint()
            onExtentYChanged: requestPaint()
            onEllipseChanged: requestPaint()
            onVisibleChanged: { if (visible) requestPaint() }
            onPaint: {
                const c=getContext("2d")
                c.reset()
                c.beginPath()
                if (ellipse) c.ellipse(centerX-extentX/2,centerY-extentY/2,extentX,extentY)
                else c.rect(centerX-extentX/2,centerY-extentY/2,extentX,extentY)
                c.lineWidth=3
                c.strokeStyle="#6826303a"
                c.stroke()
                c.lineWidth=1
                c.strokeStyle=overlay.t.accent
                c.stroke()
            }
            StageDrag {
                objectName: "maskDrag"; overlay: overlay; video: true; maskCenter: true
                width: 30; height: 30; x: matte.centerX-15; y: matte.centerY-15
                Rectangle {
                    anchors.centerIn: parent
                    width: 17; height: 17; radius: 9
                    color: overlay.t.well; border.color: overlay.t.accent
                    Text { anchors.centerIn: parent; text: "+"; color: overlay.t.accent }
                }
            }
        }
        Rectangle {
            visible: overlay.m.kind==="rotation"
            x: overlay.videoPivot.x-width/2; y: overlay.videoPivot.y-height/2
            width: 9; height: 9; radius: 5; color: overlay.t.amber; border.color: overlay.t.well
        }
        StageDrag {
            objectName: "clipRotate"; overlay: overlay; video: true; turning: true
            visible: overlay.m.kind==="rotation"
            width: 26; height: 26
            x: Math.abs(overlay.videoPivot.x-parent.width/2)<20 && overlay.videoPivot.y<40 ? parent.width-32 : parent.width/2-width/2
            y: 3
            Rectangle {
                anchors.fill: parent; radius: width/2; color: overlay.t.well
                border.color: overlay.t.amber
                Text { anchors.centerIn: parent; text: "↻"; color: overlay.t.amber; font.pixelSize: 17 }
            }
        }
        StageDrag {
            objectName: "clipZoom"; overlay: overlay; video: true; scaling: true
            width: 24; height: 24
            anchors.right: parent.right; anchors.bottom: parent.bottom
            Rectangle { width: 11; height: 11; color: overlay.t.blue; border.color: overlay.t.ink; anchors.centerIn: parent }
        }
    }
    Rectangle { visible: overlay.guideX>=0; x: overlay.guideX; width: 1; height: parent.height; color: overlay.t.accent }
    Rectangle { visible: overlay.guideY>=0; y: overlay.guideY; height: 1; width: parent.width; color: overlay.t.accent }
    Rectangle {
        visible: !!overlay.caption
        anchors.horizontalCenter: parent.horizontalCenter
        y: 6
        width: label.implicitWidth+14
        height: 23
        radius: 4
        color: overlay.t.well
        Text { id: label; anchors.centerIn: parent; text: overlay.caption; color: overlay.t.accent; font.pixelSize: 12 }
    }
}
