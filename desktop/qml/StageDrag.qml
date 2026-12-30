pragma ComponentBehavior: Bound
import QtQuick

MouseArea {
    id: drag
    required property var overlay
    required property bool video
    property bool scaling: false
    property bool turning: false
    property bool maskCenter: false
    property real previousAngle: 0
    property real degrees: 0
    readonly property var m: overlay.m
    readonly property var app: overlay.app
    readonly property string horizontal: maskCenter ? "mask_x" : video ? "pan_x" : "x"
    readonly property string vertical: maskCenter ? "mask_y" : video ? "pan_y" : "y"
    readonly property string extent: turning ? "rotation" : video ? "zoom" : "size"
    property point origin
    property point start
    property point pivot
    property point worldStart
    property var parentInverse: [1,0,0,1]
    property real initial: 1
    property bool pending: false
    property bool changed: false
    property real factor: 1
    readonly property bool writable: m.inside && m.editableFor(scaling || turning ? extent : horizontal)
    hoverEnabled: true
    preventStealing: true
    cursorShape: !writable ? Qt.ArrowCursor : scaling ? Qt.SizeFDiagCursor : Qt.SizeAllCursor
    Accessible.name: turning ? qsTr("Tourner le plan, Maj pour les pas de 15°") :
                     maskCenter ? qsTr("Déplacer le centre du masque") : scaling ? (video ? qsTr("Zoom du plan") : qsTr("Taille du titre"))
                            : (video ? qsTr("Déplacer le plan") : qsTr("Déplacer le titre"))

    function stop(commit = false) {
        if (pending) m.finish(commit && changed)
        pending = false
        changed = false
        overlay.guideX = -1
        overlay.guideY = -1
        overlay.caption = ""
    }
    function aim(value, dimension, direction, enabled) {
        if (!enabled) return value
        const marks = video && !maskCenter ? [0] : [dimension/2,dimension/3,dimension*2/3,dimension*0.05,dimension*0.95]
        let radius = 4/factor, result = value
        for (const mark of marks) {
            const d = Math.abs(mark-value)
            if (d <= radius) {
                result=mark
                radius=d
                overlay[direction] = (video && !maskCenter ? dimension/2 : mark)*factor
            }
        }
        return result
    }
    function edit(channel, value) {
        const d=m.descriptors[channel]
        return m.payload("set",{frame:m.s.frame,value:app.clamp(value,d.min,d.max)},channel)
    }
    // Éviter de créer une clé parasite sur l'axe perpendiculaire lors
    // d'un quart de tour, même avec une échelle non uniforme.
    function project(a,b,x,y) {
        const v=a*x+b*y
        const tolerance=1e-12*Math.hypot(a,b)*Math.hypot(x,y)
        return Math.abs(v)<=tolerance ? 0 : v
    }
    function titleDelta(dx,dy,snap) {
        const x=dx ? aim(Math.round(worldStart.x+dx/factor),m.s.format.width,"guideX",snap)-worldStart.x : 0
        const y=dy ? aim(Math.round(worldStart.y+dy/factor),m.s.format.height,"guideY",snap)-worldStart.y : 0
        const a=parentInverse
        return Qt.point(project(a[0],a[1],x,y),project(a[2],a[3],x,y))
    }
    onPressed: mouse => {
        forceActiveFocus()
        if (!writable || !overlay.factor) return
        origin=mapToItem(overlay,mouse.x,mouse.y)
        factor=overlay.factor
        start=Qt.point(m.at(horizontal),m.at(vertical))
        initial=m.at(extent)
        if (!video) {
            // Le centre projeté intègre déjà l'ancre du calque. Seule la
            // partie linéaire de la matrice parent agit sur un déplacement.
            worldStart=Qt.point(overlay.titleX,overlay.titleY)
            const inverse=m.s.values?.parent_inverse
            parentInverse=inverse?.length===4 && inverse.every(Number.isFinite) ? inverse.slice() : [1,0,0,1]
        }
        pivot=video ? overlay.videoPivot : Qt.point(overlay.titleX*factor,overlay.titleY*factor)
        if (turning) {
            previousAngle=Math.atan2(origin.y-pivot.y,origin.x-pivot.x)
            degrees=initial
        }
        m.clearSelection()
        app.selectionArmed=true
        changed=false
        pending=true
    }
    onPositionChanged: mouse => {
        if (!pressed || !pending) return
        const p=mapToItem(overlay,mouse.x,mouse.y)
        let dx=p.x-origin.x, dy=p.y-origin.y
        if (!m.editing && Math.hypot(dx,dy)<2) return
        overlay.guideX=-1
        overlay.guideY=-1
        // La contrainte et l'aimantation restent dans le cadre programme.
        // Un seul axe à l'écran peut donc modifier les deux axes locaux.
        if (!turning && !scaling && (mouse.modifiers & Qt.ShiftModifier)) {
            if (Math.abs(dx)>Math.abs(dy)) dy=0
            else dx=0
        }
        const snap=app.snap && !(mouse.modifiers & Qt.AltModifier)
        const delta=!video && !scaling ? titleDelta(dx,dy,snap) : Qt.point(dx,dy)
        if (!m.editing) {
            const channel=scaling || turning ? extent : Math.abs(delta.x)>Math.abs(delta.y) ? horizontal : vertical
            if (!m.begin(channel)) { stop(); return }
        }
        if (turning) {
            const angle=Math.atan2(p.y-pivot.y,p.x-pivot.x)
            const d=angle-previousAngle
            degrees+=Math.atan2(Math.sin(d),Math.cos(d))*180/Math.PI
            previousAngle=angle
            const step=mouse.modifiers & Qt.ShiftModifier ? 15 : 0.1
            const data=edit(extent,Math.round(degrees/step)*step)
            changed=data.value!==initial
            m.preview(data)
            overlay.caption=m.descriptors[extent].name+"   "+m.formatted(extent)
            return
        }
        if (scaling) {
            const ratio=Math.hypot(p.x-pivot.x,p.y-pivot.y)/Math.max(1,Math.hypot(origin.x-pivot.x,origin.y-pivot.y))
            const scale=video ? 1000 : 10
            const data=edit(extent,Math.round(initial*ratio*scale)/scale)
            changed=data.value!==initial
            m.preview(data)
            overlay.caption=m.descriptors[extent].name+"   "+m.formatted(extent)
            return
        }
        let x=start.x, y=start.y
        if (video) {
            const w=m.s.format.width, h=m.s.format.height
            const ux=maskCenter ? w : 1, uy=maskCenter ? h : 1
            if (dx) x=aim(Math.round(start.x*ux+dx/factor),w,"guideX",snap)/ux
            if (dy) y=aim(Math.round(start.y*uy+dy/factor),h,"guideY",snap)/uy
        } else {
            x+=delta.x
            y+=delta.y
        }
        const edits=[]
        if (x!==start.x) edits.push(edit(horizontal,x))
        if (y!==start.y) edits.push(edit(vertical,y))
        changed=edits.length>0
        if (changed) m.preview(edits.length===1 ? edits[0] : {edits})
        else m.preview(edit(horizontal,start.x))
        overlay.caption=!video && app.titleItem?.graphic?.parent
            ? qsTr("Cadre · X %1 px   Y %2 px").arg(Math.round(overlay.titleX)).arg(Math.round(overlay.titleY))
            : "X  "+m.formatted(horizontal)+"    Y  "+m.formatted(vertical)
    }
    onReleased: stop(true)
    onCanceled: stop()
    onDoubleClicked: {
        stop()
        if (!scaling && !turning && !maskCenter) app.fullMonitor = !app.fullMonitor
    }
    Connections { target: drag.app; function onAbortGesture() { drag.stop() } }
}
