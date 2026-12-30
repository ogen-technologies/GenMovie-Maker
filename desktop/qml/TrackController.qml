import QtQuick

// Index de consultation de la projection du domaine, sans état de projet local.
QtObject {
    id: routing
    required property var app
    readonly property var s: app.state
    readonly property var tracks: s.tracks
    readonly property var active: track(s.activeTrack)
    readonly property int index: tracks.findIndex(t => t.id === s.activeTrack)
    readonly property string video: label(s.activeTrack)
    readonly property string audio: label(s.activeTrack,true)
    readonly property string pair: video + " + " + audio
    readonly property bool solo: tracks.some(t => t.solo)
    readonly property bool canAdd: !s.readOnly && tracks.length < s.maxTracks
    readonly property bool canRemove: !!active && index>0 && !s.readOnly && !clips.length && !active.locked_video && !active.locked_audio
    readonly property var clips: lanes[s.activeTrack] || []
    readonly property var lanes: {
        const rows={}
        for (const clip of s.clips) {
            const id=clip.track ?? 1
            if (!rows[id]) rows[id]=[]
            rows[id].push(clip)
        }
        return rows
    }
    readonly property bool canLoop: clips.some((c,i) => i>0 && clips[i-1].end===c.start)
    readonly property string description: {
        const clip = app.clipItem
        const title = app.titleItem
        if (!app.clipMode && title)
            return qsTr("Titres, %1, images %2 à %3").arg(title.text).arg(title.start).arg(title.end-1)
        if (!clip) return qsTr("Cible %1, aucun plan sélectionné").arg(pair)
        return qsTr("%1, %2, images %3 à %4").arg(clip.linked_audio ? pair : video)
            .arg(app.asset(clip.asset)?.name || "").arg(clip.start).arg(clip.end-1)
    }
    function track(id) { return tracks.find(t => t.id===id) || null }
    function label(id,audio = false) {
        const n=tracks.findIndex(t => t.id===id)
        return (audio ? "A" : "V")+(n>=0 ? n+1 : "–")
    }
    function row(id) { return lanes[id] || [] }
    function visible(id) { return !track(id)?.hidden }
    function audible(t) { return !!t && !t.muted && (!solo || t.solo) && t.gain>0 }
    function writable(c,id = s.activeTrack) {
        const t=track(id)
        return !!t && !s.readOnly && !t.locked_video && !(c?.linked_audio && t.locked_audio)
    }
    function target(id) {
        if (!track(id)) return
        app.abortGesture()
        app.send("selectTrack",{id})
        if (s.error) return
        app.clipMode=true
        app.selectionArmed=false
        app.motion.clearSelection()
    }
    function nextTrack(delta) {
        const to=app.clamp(index+delta,0,tracks.length-1)
        if (to!==index && tracks[to]) target(tracks[to].id)
    }
    function nextClip(delta) {
        if (!clips.length) return
        const i=app.clipMode ? clips.findIndex(c => c.id===s.selectedClip) : -1
        const n=i<0 ? app.firstClipAfter(s.frame,clips) : i+delta
        const item=clips[app.clamp(n,0,clips.length-1)]
        app.selectClip(item.id)
        app.seek(item.start)
    }
    // Utiliser les bornes projetées de la piste active, y compris les deux
    // rives d'un vide. Un raccord contigu ne compte qu'une fois.
    function editPoint(forward) {
        const n = s.frame
        const i = app.firstClipAfter(n, clips)
        const current = clips[i]
        if (forward) {
            if (!current) return -1
            const edge = current.start > n ? current.start : Math.min(current.end, app.duration - 1)
            return edge > n ? edge : -1
        }
        if (current && current.start < n) return current.start
        const previous = clips[i - 1]
        if (!previous) return -1
        return previous.end < n ? previous.end : previous.start
    }
    function goToEdit(forward) {
        const dest = editPoint(forward)
        if (dest >= 0) app.seek(dest)
    }
    function selectTitleAtHead() {
        const item = s.titles.find(t => t.start<=s.frame && t.end>s.frame) || app.titleItem || s.titles[0]
        if (item) app.selectTitle(item.id)
    }
    function add() {
        if (!canAdd) return
        app.send("addTrack")
        if (!s.error) {
            app.clipMode=true
            app.selectionArmed=false
            app.motion.clearSelection()
        }
    }
    function remove() {
        if (canRemove) app.send("removeTrack",{id:s.activeTrack})
    }
    function patch(id,key,value) {
        const patch = {}
        patch[key]=value
        app.send("setTrack",{id,patch})
    }
    function toggle(t,key) { if (t && !s.readOnly) patch(t.id,key,!t[key]) }
    function split(frame,id=s.activeTrack) {
        const item=app.clipAt(frame,id)
        if (!item || frame<=item.start || !writable(item,id)) return
        app.send("split",{frame,track:id})
        if (!s.error) {
            app.clipMode=true
            app.motion.clearSelection()
            app.selectionArmed=false
        }
    }
    function occupied(id,begin,end,ignore=0,audio=false) {
        if (audio && s.audioOnly.some(c => c.track===id && c.start<end && begin<c.end)) return true
        return row(id).some(c => c.id!==ignore && (audio ?
            c.linked_audio && (c.audio_start ?? c.start+delay(c))<end && begin<(c.audio_end ?? c.end+delay(c))
                           && (c.audio_start === undefined || c.audio_start < c.audio_end) :
            c.start<end && begin<c.end))
    }
    // La grille d’affichage est en images. La commande et le moteur audio
    // conservent les trames 48 kHz entières, y compris les décalages négatifs.
    function delay(clip) { return (clip.audio_offset || 0)*app.fps/s.format.audio_hz }
    function conflict(c,id,start,end) {
        if (!writable(c,id)) return qsTr("Piste verrouillée")
        if (occupied(id,start,end,c.id)) return qsTr("Collision sur %1").arg(label(id))
        const d=delay(c)
        if (c.linked_audio && occupied(id,start+d,end+d,c.id,true)) return qsTr("Collision sur %1").arg(label(id,true))
        return ""
    }
    function transfer(id) {
        const clip=app.clipItem
        if (!clip || !app.avEditable || !writable(clip,id)) return
        app.send("moveToTrack",{id:clip.id,track:id,start:clip.start})
    }
}
