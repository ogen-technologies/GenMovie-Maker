import QtQuick

Canvas {
    id: bands
    required property var line
    readonly property var clips: line.strips.small
    readonly property var titles: line.denseTitles ? line.visibleTitles : []
    readonly property var instances: line.denseTitles ? line.visibleInstances : []
    readonly property var rows: line.shownTracks
    readonly property real first: line.first
    readonly property real pixels: line.px
    readonly property real selection: line.app.clipMode ? line.s.selectedClip : 0
    onVisibleChanged: { if (visible) requestPaint() }
    onClipsChanged: requestPaint()
    onTitlesChanged: requestPaint()
    onInstancesChanged: requestPaint()
    onRowsChanged: requestPaint()
    onFirstChanged: requestPaint()
    onPixelsChanged: requestPaint()
    onSelectionChanged: requestPaint()
    onPaint: {
        const c = getContext("2d")
        c.reset()
        const video = line.videoHeight
        const audio = line.audioHeight
        function block(start, end, y, h, color, dimmed = false) {
            if (start>=end) return
            const x = Math.round((start-first)*pixels)
            const right = Math.round((end-first)*pixels)
            if (x >= width || right < 0) return
            const w = Math.max(1,right-x)
            c.globalAlpha = dimmed ? 0.45 : 1
            c.fillStyle = color
            c.fillRect(x,y+2,w < 4 ? w : w-1,h-4)
        }
        // Une seule consultation du mixage par paire, même à fort dézoom.
        const lanes={}
        for (const track of rows) lanes[track.id]={
            top:line.rowY(track.id)-line.ruler, hidden:track.hidden, muted:!line.routing.audible(track)
        }
        function draw(item, selected) {
            const lane=lanes[item.track ?? 1]
            if (!lane) return
            const ink=selected ? line.t.accent : item.asset%2 ? "#377492" : "#625e92"
            block(item.start,item.end,lane.top,video,ink,!selected && lane.hidden)
            if (item.linked_audio) {
                block(line.soundStart(item),line.soundEnd(item),lane.top+video,audio,
                      selected ? line.t.audio : "#337665",!selected && lane.muted)
            }
        }
        let selected = null
        for (const item of clips) {
            if (item.id === selection) selected = item
            else draw(item,false)
        }
        if (selected) draw(selected,true)
        for (const item of titles) block(item.start,item.end,0,line.titleHeight,"#815e32")
        for (const item of instances) block(item.start,item.end,0,line.titleHeight,"#695489")
    }
}
