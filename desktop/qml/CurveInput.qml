pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls

MouseArea {
    id: input
    required property var graph
    readonly property var m: graph.m
    readonly property var app: graph.app
    readonly property bool menuOpen: menu.visible
    objectName: "curveInput"
    enabled: !!graph.owner
    acceptedButtons: Qt.LeftButton | Qt.RightButton
    hoverEnabled: true
    property string action: ""
    property var pressKey: null
    property var a: null
    property var b: null
    property var initial: null
    property int handle: 0
    property point origin
    property bool hot: false
    property bool moved: false
    property int shift: 0
    property real change: 0
    cursorShape: action && action !== "seek" ? Qt.ClosedHandCursor : hot ? Qt.OpenHandCursor : Qt.CrossCursor

    ScrubController { id: scrub; app: input.app }
    function atX(x) { return graph.first+x/graph.px }
    function stop(commit = false, frame = graph.s.frame) {
        if (action === "seek") {
            if (commit) scrub.finish(frame)
            else scrub.cancel()
        }
        if (action === "move" || action === "tangent") m.finish(commit && moved)
        action = ""
        pressKey = null
        moved = false
        handle = 0
    }
    function updateTangent(mouse) {
        const h=Object.assign({},initial)
        const progress=(mouse.x-graph.frameToX(a.at))/(graph.px*(b.at-a.at))
        if (handle===1) h.x1=app.clamp(progress,0,h.x2)
        else h.x2=app.clamp(progress,h.x1,1)
        const dy=graph.curveY(b.value)-graph.curveY(a.value)
        if (Math.abs(dy)>0.0001) h["y"+handle]=app.clamp((mouse.y-graph.curveY(a.value))/dy,-10,10)
        m.preview(m.payload("mode",{ids:[a.id],mode:{bezier:h}}))
    }
    function updateKeys(mouse) {
        const dx=mouse.x-origin.x, dy=mouse.y-origin.y
        const lock=!!(mouse.modifiers & Qt.ShiftModifier)
        shift=lock && Math.abs(dx)<Math.abs(dy) ? 0 : Math.round(dx/graph.px)
        if (app.snap && shift !== 0 && !(mouse.modifiers & Qt.AltModifier)) {
            const at=pressKey.at+shift
            const marks=[m.owner.start,m.owner.end-1,app.rangeIn,app.rangeEnd-1]
            let radius=Math.min(5/graph.px,3)
            for (const mark of marks) {
                const distance=Math.abs(mark-at)
                if (distance<radius) { shift=mark-pressKey.at; radius=distance }
            }
        }
        const dv=m.speed || (lock && Math.abs(dx)>=Math.abs(dy)) ? 0 : graph.valueDelta(dy)
        const scale=m.spec.factor*100
        change=Math.round(dv*scale)/scale
        m.preview(m.payload("move",{ids:m.selected,delta:shift,deltaValue:change}))
    }
    onPressed: mouse => {
        forceActiveFocus()
        app.selectionArmed=false
        const index=graph.keyAt(mouse.x,mouse.y)
        const k=graph.keys[index]
        if (graph.s.playing && (k || mouse.button===Qt.RightButton || graph.handleAt(mouse.x,mouse.y)))
            app.send("pause")
        if (mouse.button===Qt.RightButton) {
            if (k && !m.selected.includes(k.id)) m.select([k.id])
            if (k) app.seek(k.at)
            menu.popup(input,mouse.x,mouse.y)
            return
        }
        origin=Qt.point(mouse.x,mouse.y)
        moved=false
        if (k) {
            m.pick(k, mouse.modifiers)
            app.seek(k.at)
            if (!m.selected.includes(k.id)) return
            pressKey=k
            action="move"
        } else if ((handle=graph.handleAt(mouse.x,mouse.y))) {
            a=m.segment; b=m.next
            initial=Object.assign({},graph.handles)
            action="tangent"
        } else {
            action="seek"
            m.clearSelection()
            scrub.begin(atX(mouse.x))
        }
    }
    onPositionChanged: mouse => {
        if (!pressed) {
            hot=graph.keyAt(mouse.x,mouse.y)>=0 || graph.handleAt(mouse.x,mouse.y)>0
            return
        }
        if (action==="seek") {
            scrub.move(atX(mouse.x))
            return
        }
        if (!action) return
        if (!moved) {
            if (Math.hypot(mouse.x-origin.x,mouse.y-origin.y)<3) return
            if (!m.begin(m.kind,action==="move" ? m.selected : [a.id])) { stop(); return }
            moved=true
        }
        if (action==="move") updateKeys(mouse)
        else updateTangent(mouse)
    }
    onDoubleClicked: mouse => {
        if (action==="seek") stop(true,atX(mouse.x))
        if (m.canWrite && !m.key && !handle && mouse.button===Qt.LeftButton) m.toggleKey()
    }
    onReleased: mouse => stop(true,atX(mouse.x))
    onCanceled: stop()
    Connections { target: input.app; function onAbortGesture() { input.stop() } }
    Menu {
        id: menu
        width: 270
        margins: 6
        MenuItem { text: qsTr("Sélectionner toutes les clés"); enabled: input.m.visibleKeys.length>0; onTriggered: input.m.selectAll() }
        MenuItem { text: qsTr("Copier l’interpolation du segment"); enabled: !!input.m.segment; onTriggered: input.m.copiedMode=input.m.segment.mode }
        MenuItem { text: qsTr("Appliquer l’interpolation"); enabled: input.m.canEditKeys && !!input.m.copiedMode; onTriggered: input.m.operate("mode") }
        MenuItem { text: qsTr("Inverser les clés"); enabled: input.m.canReverse; onTriggered: input.m.operate("reverse") }
        MenuItem { text: qsTr("Dupliquer à ") + (input.m.offset>0 ? "+" : "") + input.m.offset + qsTr(" im"); enabled: input.m.canEditKeys && !!input.m.offset; onTriggered: input.m.operate("duplicate") }
        MenuItem { text: qsTr("Supprimer les clés   Suppr"); enabled: input.m.canEditKeys; onTriggered: input.m.operate("remove") }
        MenuSeparator {}
        MenuItem { text: qsTr("Agrandir l’axe vertical"); onTriggered: input.graph.scaleAxis(1.5) }
        MenuItem { text: qsTr("Réduire l’axe vertical"); onTriggered: input.graph.scaleAxis(1/1.5) }
        MenuItem { text: qsTr("Échelle automatique"); enabled: !!input.graph.manual; onTriggered: input.graph.scaleAxis(0) }
    }
}
