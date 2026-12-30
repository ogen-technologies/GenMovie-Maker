import QtQuick

// État d’interaction uniquement. Rust reste propriétaire des valeurs, des clés
// et de la conversion de l’image globale vers le temps local de la pose.
QtObject {
    id: motion
    required property var app
    readonly property var s: app.state
    readonly property var t: app.theme
    readonly property var owner: app.clipMode ? app.clipItem : app.titleItem
    readonly property double ownerId: owner?.id ?? 0
    readonly property bool inside: !!owner && s.frame >= owner.start && s.frame < owner.end
    readonly property bool editable: editableFor(kind)
    function editableFor(channel) {
        if (!owner || s.readOnly) return false
        if (!app.clipMode) return !s.locked[2]
        const track=app.routing.active
        return !!track && (channel==="gain" ? !!owner.linked_audio && !track.locked_audio : !track.locked_video)
    }
    readonly property bool canWrite: editable && inside
    property string titleProperty: "y"
    property string clipProperty: "zoom"
    readonly property string kind: app.clipMode ? clipProperty : titleProperty
    readonly property bool masked: !!owner?.look?.mask && owner.look.mask!=="none"
    readonly property var channels: !app.clipMode ? (owner?.graphic?.kind==="null" ? ["x","y"] : ["x","y","size","opacity"]) :
        ["pan_x","pan_y","zoom","rotation","clip_opacity"].concat(owner?.linked_audio ? ["gain"] : [])
        .concat(masked || owner?.curves?.mask_x || owner?.curves?.mask_y ? ["mask_x","mask_y"] : [])
    onChannelsChanged: {
        if (app.clipMode && !channels.includes(clipProperty)) clipProperty="zoom"
        if (!app.clipMode && !channels.includes(titleProperty)) titleProperty="y"
    }
    readonly property var descriptors: ({
        x:{name:"Position X",unit:"px",factor:1,min:-10000000,max:10000000,base:s.format.width/2,ink:t.blue},
        y:{name:"Position Y",unit:"px",factor:1,min:-10000000,max:10000000,base:s.format.height/2,ink:t.amber},
        size:{name:qsTr("Taille"),unit:"px",factor:1,min:1,max:2048,base:134,ink:t.audio},
        opacity:{name:qsTr("Opacité"),unit:"%",factor:100,min:0,max:1,base:1,ink:t.violet},
        pan_x:{name:qsTr("Cadrage X"),unit:"px",factor:1,min:-8192,max:8192,base:0,ink:t.blue},
        pan_y:{name:qsTr("Cadrage Y"),unit:"px",factor:1,min:-8192,max:8192,base:0,ink:t.amber},
        clip_opacity:{name:qsTr("Opacité"),unit:"%",factor:100,min:0,max:1,base:1,ink:t.violet},
        rotation:{name:qsTr("Rotation"),unit:"°",factor:1,min:-3600,max:3600,base:0,ink:t.amber},
        mask_x:{name:qsTr("Masque X"),unit:"%",factor:100,min:0,max:1,base:0.5,ink:t.blue},
        mask_y:{name:qsTr("Masque Y"),unit:"%",factor:100,min:0,max:1,base:0.5,ink:t.amber},
        gain:{name:qsTr("Gain audio"),unit:"%",factor:100,min:0,max:16,base:1,ink:t.audio},
        zoom:{name:"Zoom",unit:"%",factor:100,min:1,max:4,base:1,ink:t.audio}
    })
    readonly property var spec: descriptors[kind]
    readonly property var stableKeys: curve(kind,false)
    readonly property var keys: curve(kind,true)
    readonly property var visibleKeys: keys.filter(k => exposed(k))
    readonly property var key: keys.find(k => k.at === s.frame) || null
    // Le graphe, l’inspecteur et les raccourcis parcourent les mêmes clés
    // ordonnées, limitées à la partie visible de l’occurrence.
    readonly property var navigation: {
        let lo=0, hi=visibleKeys.length
        while (lo<hi) {
            const mid=Math.floor((lo+hi)/2)
            if (visibleKeys[mid].at<s.frame) lo=mid+1
            else hi=mid
        }
        const hit = visibleKeys[lo]?.at===s.frame
        return {previous:visibleKeys[lo-1],next:visibleKeys[hit ? lo+1 : lo],ordinal:hit ? lo+1 : 0}
    }
    readonly property string positionSpeed: !inside || (kind!=="x" && kind!=="y") ? "" :
        s.speedXY == null ? qsTr("Rupture") : decimal(s.speedXY) + " px/s"
    readonly property int segmentIndex: {
        if (keys.length < 2) return -1
        const after = keys.findIndex(k => k.at > s.frame)
        return after < 0 ? keys.length-2 : Math.max(0,after-1)
    }
    readonly property var segment: keys[segmentIndex] ?? null
    readonly property var next: keys[segmentIndex+1] ?? null
    readonly property bool canSetMode: editable && exposed(segment)
    readonly property var handles: segment?.mode?.bezier ||
                   (segment?.mode === "smooth" ? {x1:1/3, y1:0, x2:2/3, y2:1} : null)
    readonly property var animated: channels.filter(channel => curve(channel,false).length)
    property bool onlyAnimated: false
    property bool speed: false
    property bool showPath: true
    property var selected: []
    readonly property var selectedIds: new Set(selected)
    readonly property var picked: selected.length ? stableKeys.filter(k => selectedIds.has(k.id) && exposed(k)) : []
    readonly property bool canEditKeys: editable && picked.length > 0
    readonly property bool canReverse: canEditKeys && picked.length > 1
    readonly property bool canDelete: selected.length ? canEditKeys : app.selectionArmed &&
                                     (app.clipMode ? !!app.clipItem && app.avEditable : app.titleEditable)
    property var copiedMode: null
    property int offset: 1
    property real valueOffset: 0
    property real stretchPercent: 100
    property bool editing: false
    property bool changed: false
    onOwnerIdChanged: {
        clearSelection()
        app.selectionArmed = false
        onlyAnimated = false
        if (app.clipMode && clipProperty==="gain" && !owner?.linked_audio) clipProperty="zoom"
    }
    onKindChanged: clearSelection()
    onStableKeysChanged: {
        if (selected.length && !editing) {
            const visible = new Set(stableKeys.filter(k => exposed(k)).map(k => k.id))
            const remaining = selected.filter(id => visible.has(id))
            if (remaining.length !== selected.length) selected = remaining
        }
    }
    function reset() {
        clearSelection()
        titleProperty = "y"
        clipProperty = "zoom"
        onlyAnimated = false
        app.selectionArmed = false
        speed = false
        copiedMode = null
        editing = false
    }
    function exposed(k) { return !!owner && !!k && k.at >= owner.start && k.at < owner.end }
    function curve(channel, preview = true) {
        if (!owner) return []
        if (preview && editing && s.previewCurves) return s.previewCurves[channel] || []
        return owner.curves?.[channel] || (channel === "y" ? owner.keys : null) || []
    }
    function at(channel) {
        return s.values?.[channel] ?? (channel === "y" ? s.y :
            channel === "gain" ? owner?.gain : channel === "clip_opacity" ? owner?.opacity :
            (app.clipMode ? owner?.look : owner)?.[channel]) ?? descriptors[channel].base
    }
    function decimal(v) {
        return Number(v.toFixed(2)).toString().replace(".", app.currentLanguage === "fr" ? "," : ".")
    }
    function formatted(channel, velocity = false) {
        const d = descriptors[channel]
        const raw = velocity ? s.velocities?.[channel] : at(channel)
        if (raw === null || raw === undefined) return qsTr("Rupture")
        return decimal(raw*d.factor) + " " + d.unit + (velocity ? "/s" : "")
    }
    function choose(channel, reveal = false) {
        if (!channels.includes(channel)) return
        if (kind !== channel) {
            if (editing) app.abortGesture()
            if (app.clipMode) clipProperty = channel
            else titleProperty = channel
        }
        if (!animated.includes(channel)) onlyAnimated = false
        if (reveal) app.showGraph = true
    }
    function filter() {
        onlyAnimated = !onlyAnimated
        app.showGraph = true
        app.revealInspector()
    }
    function clearSelection() {
        selected = []
        offset = 1
        valueOffset = 0
    }
    function select(ids) {
        app.selectionArmed = false
        selected = ids
    }
    function selectAll() { select(visibleKeys.map(k => k.id)) }
    function pick(k, modifiers) {
        if (!exposed(k)) return
        const ids = selected
        if (modifiers & Qt.ControlModifier) {
            select(ids.includes(k.id) ? ids.filter(n => n !== k.id) : ids.concat(k.id))
        } else if ((modifiers & Qt.ShiftModifier) && ids.length) {
            const anchor = picked[0]?.at ?? k.at
            select(visibleKeys.filter(p => p.at >= Math.min(anchor,k.at) && p.at <= Math.max(anchor,k.at)).map(p => p.id))
        } else if (!ids.includes(k.id)) select([k.id])
    }
    function jump(direction) {
        const k = direction > 0 ? navigation.next : navigation.previous
        if (k) { app.seek(k.at); select([k.id]) }
    }
    function payload(op, fields = {}, channel = kind) {
        return Object.assign({id:ownerId,property:channel,op},fields)
    }
    function setValue(channel, value) {
        choose(channel)
        if (canWrite) app.send("editProperty",payload("set",{frame:s.frame,value},channel))
    }
    function toggleKey(channel = kind) {
        choose(channel)
        if (!canWrite) return
        const current = curve(channel,false).find(k => k.at === s.frame)
        if (current) app.send("editProperty",payload("remove",{ids:[current.id]},channel))
        else app.send("editProperty",payload("insert",{frame:s.frame},channel))
        clearSelection()
    }
    function setMode(mode) {
        if (canSetMode) app.send("editProperty",payload("mode",{ids:[segment.id],mode}))
    }
    function operate(op) {
        if (!canEditKeys) return
        const ids = picked.map(k => k.id)
        const options = {ids}
        if (op === "mode") options.mode = copiedMode
        if (op === "stretch") {
            if (!inside) return
            options.frame=s.frame
            options.num=Math.round(stretchPercent*100)
            options.den=10000
        }
        if (op === "duplicate" || op === "move") {
            options.delta = offset
            if (op === "move") options.deltaValue = valueOffset
        }
        const original = op === "duplicate" ? new Set(stableKeys.map(k => k.id)) : null
        app.send("editProperty",payload(op,options))
        if (s.error) return
        if (op === "remove") clearSelection()
        if (original) select(visibleKeys.filter(k => !original.has(k.id)).map(k => k.id))
    }
    function remove() {
        if (!canDelete) return
        if (selected.length) operate("remove")
        else app.removeSelection()
    }
    function begin(channel, ids = []) {
        if (!editableFor(channel) || editing) return false
        choose(channel)
        if (s.playing) app.send("pause")
        const data = {id:ownerId,property:channel}
        if (ids.length) data.ids = ids
        app.send("beginGesture",data)
        editing = s.gesturing && !s.error
        changed = false
        return editing
    }
    function preview(data) {
        if (!editing) return
        app.send("previewGesture",data)
        changed = !s.error
    }
    function finish(apply = true) {
        if (!editing) return
        const commit = apply && changed
        editing = false
        changed = false
        if (s.gesturing) app.send(commit ? "commitGesture" : "cancelGesture")
    }
}
