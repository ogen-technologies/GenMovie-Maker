pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: graph
    required property var app
    required property real first
    required property real px
    readonly property var s: app.state
    readonly property var m: app.motion
    readonly property var keys: m.keys
    readonly property var owner: m.owner
    readonly property var handles: m.canSetMode && !m.speed ? m.handles : null
    readonly property color ink: m.spec.ink
    readonly property real margin: Math.min(11,height/5)
    readonly property real span: Math.max(1,height-2*margin)
    readonly property var fitted: scaleFor(m.stableKeys,m.kind,m.speed)
    readonly property var limits: manual || fitted
    property var manual: null
    readonly property bool menuOpen: input.menuOpen
    clip: true
    Accessible.role: Accessible.Graphic
    Accessible.name: m.spec.name + (m.speed ? qsTr(", vitesse en ")+m.spec.unit+"/s" : qsTr(", valeur en ")+m.spec.unit)

    function frameToX(frame) { return (frame-first)*px }
    // Garder fixe la valeur sous le pointeur. Le zoom temporel et le projet
    // ne dépendent jamais de l'échelle de cet axe.
    function scaleAxis(ratio, atY = height/2) {
        if (m.editing) return
        if (!ratio) { manual=null; return }
        const current=limits.bottom-limits.top
        const range=fitted.bottom-fitted.top
        const zoom=app.clamp(ratio*range/current,0.25,32)
        const f=app.clamp((atY-margin)/span,0,1)
        const top=limits.top+f*(current-range/zoom)
        manual={top,bottom:top+range/zoom}
    }
    function curveY(v) { return margin+(v-limits.top)/(limits.bottom-limits.top)*span }
    function valueDelta(dy) { return dy/span*(limits.bottom-limits.top) }
    function control(mode) {
        return mode?.bezier || (mode === "smooth" ? {x1:1/3,y1:0,x2:2/3,y2:1} : null)
    }
    function position(u,p,q) {
        const v=1-u
        return 3*v*v*u*p + 3*v*u*u*q + u*u*u
    }
    function derivative(u,p,q) {
        const v=1-u
        return 3*v*v*p + 6*v*u*(q-p) + 3*u*u*(1-q)
    }
    // Paramétrer directement la Bézier évite une inversion numérique par pixel.
    // Les valeurs d’inspection et de rendu sont toujours celles du domaine.
    function slope(a,b,h,u) {
        if (!b || a.mode === "hold") return 0
        const base=(b.value-a.value)/(b.at-a.at)*app.fps
        if (!h) return base
        const dx = derivative(u,h.x1,h.x2)
        return Math.abs(dx)<1e-12 ? null : base*derivative(u,h.y1,h.y2)/dx
    }
    function scaleFor(items,kind,speed) {
        const vertical = kind === "y" || kind === "pan_y" || kind === "mask_y"
        let lo=0, hi=kind==="x" ? s.format.width : kind==="y" ? s.format.height : (kind==="opacity" || kind==="clip_opacity" || kind.startsWith("mask_")) ? 1 : kind==="gain" ? 1.2 :
            kind==="rotation" ? 90 : kind==="zoom" ? 1.15 : kind==="size" ? 160 : 96
        if (kind.startsWith("pan_") || kind==="rotation") lo = -hi
        if (kind==="zoom") lo=1
        if (speed) { lo=0; hi=0 }
        if (!items.length && !speed) {
            const v = m.at(kind)
            lo=Math.min(lo,v); hi=Math.max(hi,v)
        }
        for (let i=0;i<items.length;++i) {
            const a=items[i], b=items[i+1], h=control(a.mode)
            if (speed) {
                if (!b) continue
                const count=h ? 16 : 1
                for (let n=0;n<=count;++n) {
                    const d=slope(a,b,h,n/count)
                    if (d !== null) { lo=Math.min(lo,d); hi=Math.max(hi,d) }
                }
            } else {
                lo=Math.min(lo,a.value); hi=Math.max(hi,a.value)
                if (b && h) {
                    const y1=a.value+(b.value-a.value)*h.y1, y2=a.value+(b.value-a.value)*h.y2
                    lo=Math.min(lo,y1,y2); hi=Math.max(hi,y1,y2)
                }
            }
        }
        if (hi === lo) { hi++; lo-- }
        return vertical && !speed ? {top:lo,bottom:hi} : {top:hi,bottom:lo}
    }
    function keyPoint(i) {
        const k=keys[i]
        const v=m.speed ? slope(k,keys[i+1],control(k.mode),0) : k.value
        return Qt.point(frameToX(k.at), curveY(v ?? 0))
    }
    function handlePoint(index) {
        const a=m.segment, b=m.next
        return Qt.point(frameToX(a.at+(b.at-a.at)*handles["x"+index]), curveY(a.value+(b.value-a.value)*handles["y"+index]))
    }
    function keyAt(x,y) {
        let nearest=-1, radius=10
        for (let i=0; i<keys.length; ++i) {
            if (!m.exposed(keys[i]) || Math.abs(frameToX(keys[i].at)-x)>radius) continue
            const pt=keyPoint(i)
            const d=Math.hypot(pt.x-x,pt.y-y)
            if (d<radius) { nearest=i; radius=d }
        }
        return nearest
    }
    function handleAt(x,y) {
        if (!handles || !m.segment || !m.next) return 0
        for (let i=1;i<=2;++i) {
            const pt=handlePoint(i)
            if (Math.hypot(pt.x-x,pt.y-y)<9) return i
        }
        return 0
    }
    function redraw() { if (visible) curve.requestPaint() }
    onKeysChanged: redraw()
    onFirstChanged: redraw()
    onPxChanged: redraw()
    onInkChanged: redraw()
    onOwnerChanged: redraw()
    onLimitsChanged: redraw()
    onVisibleChanged: redraw()
    Connections {
        target: graph.m
        function onSegmentChanged() { graph.redraw() }
        function onSelectedChanged() { graph.redraw() }
        function onSpeedChanged() { graph.manual=null; graph.redraw() }
        function onKindChanged() { graph.manual=null }
        function onOwnerIdChanged() { graph.manual=null }
    }
    Connections {
        target: graph.s
        function onSessionChanged() { graph.manual=null }
        function onFormatChanged() {
            const fmt=graph.s.format
            const size=fmt.width+"x"+fmt.height
            if (graph.lastFormat!==size) graph.manual=null
            graph.lastFormat=size
        }
        function onValuesChanged() { if (graph.m.editing && !graph.keys.length) graph.redraw() }
    }
    property string lastFormat: ""
    Canvas {
        id: curve
        anchors.fill: parent
        antialiasing: true
        function path(c,a,b) {
            const x=graph.frameToX(a.at), w=(b.at-a.at)*graph.px
            const h=graph.control(a.mode)
            if (graph.m.speed) {
                // Les segments discontinus ne sont jamais reliés en vitesse.
                let start=true
                const steps=h ? Math.min(160,Math.max(8,Math.ceil(w/4))) : 1
                for (let i=0;i<=steps;++i) {
                    const u=i/steps
                    const slope=graph.slope(a,b,h,u)
                    if (slope===null) { start=true; continue }
                    const xx=x+w*(h ? graph.position(u,h.x1,h.x2) : u)
                    const yy=graph.curveY(slope)
                    if (start) c.moveTo(xx,yy)
                    else c.lineTo(xx,yy)
                    start=false
                }
            } else {
                const ay=graph.curveY(a.value), by=graph.curveY(b.value)
                c.moveTo(x,ay)
                if (h) c.bezierCurveTo(x+w*h.x1, ay+(by-ay)*h.y1, x+w*h.x2, ay+(by-ay)*h.y2, x+w,by)
                else {
                    if (a.mode==="hold") c.lineTo(x+w,ay)
                    c.lineTo(x+w,by)
                }
            }
        }
        onPaint: {
            const c=getContext("2d")
            c.reset()
            c.lineWidth=1
            c.strokeStyle=graph.app.theme.grid
            for (let i=1;i<4;++i) {
                const p=Math.round(graph.margin+graph.span*i/4)+0.5
                c.beginPath(); c.moveTo(0,p); c.lineTo(width,p); c.stroke()
            }
            if (!graph.owner) return
            const m=graph.m, keys=graph.keys, fx=f => graph.frameToX(f), fy=v => graph.curveY(v)
            const x0=fx(graph.owner.start), x1=fx(graph.owner.end)
            c.save()
            c.beginPath(); c.rect(x0,0,x1-x0,height); c.clip()
            c.lineWidth=2; c.strokeStyle=graph.ink
            c.beginPath()
            if (!keys.length) {
                const p=fy(m.speed ? 0 : m.at(m.kind))
                c.moveTo(x0,p); c.lineTo(x1,p)
            } else {
                const firstKey=keys[0], lastKey=keys[keys.length-1]
                const before=fy(m.speed ? 0 : firstKey.value), after=fy(m.speed ? 0 : lastKey.value)
                c.moveTo(x0,before); c.lineTo(fx(firstKey.at),before)
                for (let i=0;i<keys.length-1;++i) {
                    if (fx(keys[i].at)>width) break
                    if (fx(keys[i+1].at)>=0) path(c,keys[i],keys[i+1])
                }
                c.moveTo(fx(lastKey.at),after); c.lineTo(x1,after)
            }
            c.stroke(); c.restore()
            if (graph.handles && m.segment && m.next) {
                for (let i=1;i<=2;++i) {
                    const key=i===1 ? m.segment : m.next
                    const p=graph.handlePoint(i)
                    c.strokeStyle=graph.ink; c.lineWidth=1
                    c.beginPath(); c.moveTo(fx(key.at),fy(key.value)); c.lineTo(p.x,p.y); c.stroke()
                    c.fillStyle=graph.app.theme.well; c.lineWidth=1.5
                    c.beginPath(); c.arc(p.x,p.y,4,0,Math.PI*2); c.fill(); c.stroke()
                }
            }
            for (let i=0;i<keys.length;++i) {
                if (!m.exposed(keys[i]) || fx(keys[i].at)<-8 || fx(keys[i].at)>width+8) continue
                const pt=graph.keyPoint(i), x=pt.x, y=pt.y, picked=m.selectedIds.has(keys[i].id)
                const r=picked ? 7 : 6
                c.lineWidth=picked ? 2 : 1
                c.fillStyle=picked ? graph.app.theme.ink : graph.ink
                c.strokeStyle=picked ? graph.app.theme.accent : graph.app.theme.background
                c.beginPath(); c.moveTo(x-r,y); c.lineTo(x,y-r); c.lineTo(x+r,y); c.lineTo(x,y+r); c.closePath()
                c.fill(); c.stroke()
            }
        }
    }
    CurveInput { id: input; graph: graph; anchors.fill: parent }
    Repeater {
        model: graph.owner && graph.height>=54 && (input.containsMouse || graph.manual) ? 2 : 0
        Rectangle {
            required property int index
            readonly property real value: index===0 ? graph.limits.top : graph.limits.bottom
            anchors.right: parent.right
            y: index===0 ? 1 : parent.height-height-1
            width: axisLabel.implicitWidth+10
            height: axisLabel.implicitHeight+2
            color: graph.app.theme.well
            opacity: 0.88
            Text {
                id: axisLabel
                anchors.centerIn: parent
                color: graph.app.theme.muted
                font.pixelSize: 11
                text: Number((parent.value*graph.m.spec.factor).toFixed(2)).toString().replace(".", graph.app.currentLanguage === "fr" ? "," : ".") +
                      " " + graph.m.spec.unit + (graph.m.speed ? "/s" : "")
            }
        }
    }
    Text {
        anchors.centerIn: parent
        visible: !graph.owner
        text: qsTr("Sélectionnez un titre ou un plan pour éditer sa courbe")
        color: graph.app.theme.muted
        font.pixelSize: 12
    }
}
