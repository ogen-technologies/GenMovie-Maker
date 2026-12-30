pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts

Rectangle {
    id: line
    required property var app
    signal speedRequested()
    readonly property var s: app.state
    readonly property var t: app.theme
    readonly property var routing: app.routing
    readonly property bool dragging: gestures.editing || rangeRuler.dragging
    readonly property bool contextOpen: gestures.contextOpen || graph.menuOpen || controls.menuOpen || targetTrack.menuOpen || layers.visible
    readonly property int gutter: width < 900 ? 116 : width < 1220 ? 145 : 180
    readonly property int ruler: height < 215 ? 21 : height < 290 ? 25 : 30
    readonly property bool condensed: height < 270
    readonly property bool compactTools: condensed || width<1050
    readonly property real room: Math.max(96, grid.height-ruler)
    readonly property bool hasCurves: !!s.clips.length || !!s.titles.length
    readonly property bool graphVisible: hasCurves && app.showGraph
    readonly property int trackRoom: graphVisible ? Math.round(room*(height < 215 ? 0.52 :
        s.tracks.length>1 ? 0.66 : app.layoutIndex === 2 ? 0.49 : 0.60)) : room
    readonly property int titleHeight: Math.round(Math.min(trackRoom*0.30,s.tracks.length>1 ? 28 : 64))
    readonly property int titleInset: titleHeight<20 ? 0 : 2
    readonly property int titleBody: titleHeight-Math.max(1,2*titleInset)
    readonly property int capacity: Math.min(s.tracks.length, Math.max(1,Math.floor((trackRoom-titleHeight)/38)))
    readonly property int pairHeight: Math.floor((trackRoom-titleHeight)/Math.max(capacity,1))
    readonly property int videoHeight: Math.round(pairHeight*0.55)
    readonly property int audioHeight: pairHeight-videoHeight
    readonly property bool scrollable: capacity < s.tracks.length
    property int scrollRow: 0
    readonly property var shownTracks: s.tracks.slice().reverse().slice(scrollRow,scrollRow+capacity)
    function scrollBy(delta) { scrollRow=app.clamp(scrollRow+delta,0,s.tracks.length-capacity) }
    function reveal() {
        const row=s.tracks.length-1-routing.index
        scrollRow=app.clamp(scrollRow,Math.max(0,row-capacity+1),Math.min(row,s.tracks.length-capacity))
        scrollBy(0)
    }
    function rowAt(y) {
        const n=Math.floor((y-ruler-titleHeight)/pairHeight)
        return shownTracks[n] || null
    }
    function rowY(id) {
        const index=shownTracks.findIndex(t => t.id===(id ?? 1))
        return index<0 ? -2*pairHeight : ruler+titleHeight+index*pairHeight
    }
    function audioAt(y) { return !!rowAt(y) && (y-ruler-titleHeight)%pairHeight>=videoHeight }
    onCapacityChanged: Qt.callLater(reveal)
    Connections {
        target: line.s
        function onActiveTrackChanged() { line.reveal() }
        function onTracksChanged() { Qt.callLater(line.reveal) }
    }
    activeFocusOnTab: true
    Accessible.role: Accessible.List
    Accessible.name: qsTr("Séquence · %1").arg(routing.description)
    readonly property bool onlyInstances: !s.clips.length && !s.titles.length && s.instances.length>0
    readonly property string emptyHint: {
        if (s.clips.length || s.audioOnly.length || !s.tracks.length) return ""
        if (onlyInstances) return qsTr("Double-cliquez sur une composition pour ouvrir ses pistes.")
        if (s.titles.length || s.breadcrumb || s.busy || s.readOnly) return ""
        return s.assets.length ? qsTr("Insérez un plan depuis le chutier.") : qsTr("Déposez une vidéo sur la piste")
    }
    Accessible.description: onlyInstances ? qsTr("Entrée pour ouvrir la composition sous la tête de lecture.") :
        emptyHint || qsTr("Flèches haut et bas pour changer de piste. Pages précédente et suivante pour choisir un plan.")
    Keys.onUpPressed: routing.nextTrack(1)
    Keys.onDownPressed: routing.nextTrack(-1)
    function openAtHead(event) {
        event.accepted=!event.isAutoRepeat && !dragging && (activeFocus || app.activeFocusItem?.objectName==="tracks")
        if (!event.accepted) return
        if (!onlyInstances) { app.showClips(); return }
        const instance=s.instances.find(i => s.frame>=i.start && s.frame<i.end)
        if (instance) app.openInstance(instance.id)
        else app.compositions.present()
    }
    Keys.onReturnPressed: event => openAtHead(event)
    Keys.onEnterPressed: event => openAtHead(event)
    readonly property real first: Math.max(0, Math.min(offset, app.duration*(1-1/zoom)))
    readonly property real px: Math.max(1,grid.width)*zoom/app.duration
    readonly property real last: first + grid.width/px
    readonly property real scopeStart: s.scopeStart ?? 0
    readonly property real scopeEnd: s.scopeEnd > scopeStart ? s.scopeEnd : app.duration
    // Dans une instance, les limites vidéo sont déjà rognées. Les bornes
    // du son se calculent avant ce rognage, sur le plan entier.
    function soundStart(c) {
        return c.audio_start ?? app.clamp(c.start-(c.hidden_head ?? 0)+routing.delay(c),scopeStart,scopeEnd)
    }
    function soundEnd(c) {
        return c.audio_end ?? app.clamp(c.end+(c.hidden_tail ?? 0)+routing.delay(c),scopeStart,scopeEnd)
    }
    readonly property real soundMargin: s.clips.some(c => !!c.audio_offset) ? Math.ceil(app.fps*10) : 0
    readonly property var visibleClips: {
        const result=[]
        for (const track of shownTracks) {
            const row=routing.row(track.id)
            const right=app.firstClipAfter(last+soundMargin,row)+1
            let left=app.firstClipAfter(first-soundMargin,row)
            // La seconde moitié d'un fondu peut rester seule dans le zoom.
            if (left>0 && row[left-1].transition>0) --left
            for (let i=left;i<Math.min(right,row.length);++i)
                result.push(row[i])
        }
        return result
    }
    readonly property var visibleTitles: s.titles.filter(c => c.start <= last && c.end > first)
    readonly property var visibleInstances: s.instances.filter(c => c.start <= last && c.end > first)
    // Un seul dessin pour les plans trop étroits pour afficher des détails.
    // Le test du pointeur continue à cibler les intervalles réels du document.
    property int detailLimit: 120
    readonly property var strips: {
        const clips = visibleClips
        if (clips.length <= detailLimit) return {large:clips, small:[]}
        const small = [], large = []
        for (const clip of clips) {
            const w = (clip.end - clip.start) * px
            if (w >= 18) large.push(clip)
            else small.push(clip)
        }
        return {large,small}
    }
    readonly property var transitions: {
        const parts=[]
        function append(c,cut,length,incoming) {
            const origin=cut-Math.floor(length/2)
            const start=Math.max(origin,scopeStart,first)
            const end=Math.min(origin+length,scopeEnd,last)
            if (start<end) parts.push({id:c.id,track:c.track,origin,cut,length,start,end,incoming})
        }
        for (const c of visibleClips) {
            if (c.transition>0) append(c,c.end+(c.hidden_tail ?? 0),c.transition,false)
            // Le plan précédent peut être entièrement hors de l'instance.
            if (c.transition_in>0) append(c,c.start-(c.hidden_head ?? 0),c.transition_in,true)
        }
        return parts
    }
    // Laisser les vignettes et les libellés de part et d'autre du fondu.
    // Indexé par piste et image de coupe, y compris au bord d'une instance.
    readonly property var fadesAt: {
        const cuts={}
        for (const fade of transitions) cuts[fade.track+"/"+fade.cut]=fade
        return cuts
    }
    readonly property bool denseTitles: visibleTitles.length+visibleInstances.length > 150
    readonly property real headX: at(s.frame)
    readonly property real step: {
        const needed = 75/px
        if (needed <= 1) return 1
        if (needed <= app.fps/4) return [2,5,10,20,50,100].find(n => n >= needed) || Math.round(app.fps)
        let n = 1
        while (Math.round(app.fps*n) < needed) n *= 2
        return Math.round(app.fps*n)
    }
    property real zoom: 1
    property real offset: 0
    property bool rippleTrim: false
    color: t.panel
    clip: true
    function at(frame) { return (frame-first)*px }
    function frame(x) { return app.clamp(Math.floor(first+x/px),0,app.duration-1) }
    function fit() { offset = 0; zoom = 1 }
    function fitRange() {
        if (!app.rangeSet || dragging || grid.width <= 0) return
        // Garder les deux poignées visibles, même sur une sélection d’une
        // image. Seule la vue change, jamais la tête ni la sélection.
        const margin = Math.min(32, grid.width / 12)
        const span = app.rangeEnd - app.rangeIn
        zoom = app.clamp(app.duration * (1 - 2*margin/grid.width) / span,
                         1, Math.max(1,app.duration / 2))
        pan(app.rangeIn + (span - app.duration/zoom) / 2)
    }
    function pan(v) { offset = app.clamp(v,0,app.duration*(1-1/zoom)) }
    function scaleAt(ratio, x) {
        const anchor = first + x/px
        zoom = app.clamp(zoom*ratio, 1, Math.max(1,app.duration / 2))
        pan(anchor - x/px)
    }
    function zoomBy(ratio) { scaleAt(ratio, app.clamp(headX,0,grid.width)) }
    function zoomCurve(ratio) { app.showGraph=true; graph.scaleAxis(ratio) }
    function snapTo(frame, target) {
        let near = frame, threshold = 7/px
        if (!app.snap) return Math.round(frame)
        const points = [0,s.frame,app.duration]
        for (const c of visibleClips.concat(visibleTitles)) if (c.id !== target) points.push(c.start,c.end)
        for (const pt of points) {
            if (Math.abs(pt-frame) < threshold) {
                near = pt
                threshold = Math.abs(pt-frame)
            }
        }
        return Math.round(near)
    }
    function hitAt(x, y) {
        // Le son décalé peut commencer ou finir entre deux images.
        return itemAt(audioAt(y) ? first+x/px : frame(x),y)
    }
    function itemAt(pos, y) {
        if (y < ruler || y > ruler + trackRoom) return null
        if (y >= ruler+titleHeight) {
            const t=rowAt(y)
            if (!t) return null
            if (!audioAt(y)) return app.clipAt(pos,t.id)
            return routing.row(t.id).find(c => c.linked_audio && pos>=soundStart(c) && pos<soundEnd(c)) || null
        }
        // Le titre choisi est peint au-dessus de ses voisins. Les poignées
        // et le déplacement doivent donc cibler ce même objet.
        const selected = !app.clipMode ? app.titleItem : null
        if (selected && pos >= selected.start && pos < selected.end) return selected
        const arr = visibleTitles
        for (let i=arr.length-1;i>=0;--i) {
            const c=arr[i]
            if (pos>=c.start && pos<c.end) return c
        }
        return null
    }
    function instanceAt(pos, y) {
        if (y < ruler || y >= ruler + titleHeight) return null
        return visibleInstances.find(i => pos >= i.start && pos < i.end)
    }
    function chooseLayers(pos) {
        if (dragging || app.motion.editing || layers.visible) return
        if (s.playing) app.send("pause")
        // Construire la liste à la demande, sans parcourir le projet à
        // chaque déplacement de la tête. Les intervalles sont semi-ouverts.
        const active = c => c.start <= pos && pos < c.end
        const titles = s.titles.filter(active).reverse()
        const instances = s.instances.filter(active)
        if (titles.length + instances.length > 1) {
            layers.present(pos, titles.concat(instances))
        } else if (titles.length) {
            if (s.frame !== pos) app.seek(pos)
            app.selectTitle(titles[0].id)
        } else if (instances.length || !s.titles.length) {
            app.compositions.present(instances[0]?.id)
        } else {
            routing.selectTitleAtHead()
        }
    }
    readonly property alias layerPicker: layers
    LayerPicker { id: layers; app: line.app }
    Connections {
        target: line.s
        function onFrameChanged() {
            if (line.s.frame < line.first || line.s.frame >= line.last)
                line.pan(line.s.frame-(line.last-line.first)*0.25)
        }
    }
    component EditTool: Tool {
        compact: line.compactTools
        flat: true
    }
    component Rule: Rectangle {
        color: line.t.border
        implicitWidth: 1
        implicitHeight: line.compactTools ? 16 : 20
    }
    RowLayout {
        id: bar
        anchors { top: parent.top; left: parent.left; right: parent.right; leftMargin: 8; rightMargin: 8 }
        height: line.condensed ? 34 : 40
        spacing: line.width < 900 ? 2 : line.width < 1220 ? 4 : 6
        // Le groupe de ciblage suit exactement la gouttière des pistes.
        RowLayout {
            readonly property int groupWidth: line.gutter-8-bar.spacing
            Layout.fillWidth: false
            Layout.minimumWidth: groupWidth
            Layout.preferredWidth: groupWidth
            Layout.maximumWidth: groupWidth
            spacing: line.gutter<150 ? 2 : 6
            TrackTarget {
                id: targetTrack
                app: line.app
                abbreviated: line.gutter<140
                compact: line.gutter<150 || line.compactTools
                Layout.fillWidth: true
            }
            EditTool {
                objectName: "addTrack"; symbol: "add"
                hint: qsTr("Ajouter une paire vidéo et audio")
                compact: targetTrack.compact
                enabled: line.routing.canAdd
                onClicked: line.routing.add()
            }
            EditTool {
                objectName: "clipList"; symbol: "menu"
                hint: qsTr("Liste des plans   Ctrl+L")
                compact: targetTrack.compact
                onClicked: line.app.showClips()
            }
        }
        Rule {}
        EditTool { symbol: "cursor"; hint: qsTr("Sélection   V"); active: !line.app.blade; onClicked: line.app.blade = false }
        EditTool { symbol: "cut"; hint: qsTr("Lame   B"); active: line.app.blade; onClicked: line.app.blade = true }
        EditTool {
            objectName: "split"
            flat: false
            text: line.width<800 ? qsTr("Couper") : qsTr("Couper  ·  S")
            enabled: line.app.canCut
            hint: qsTr("Couper %1 et son audio lié au curseur").arg(line.routing.video)
            onClicked: line.routing.split(line.s.frame)
        }
        EditTool { symbol: "magnet"; hint: qsTr("Aimant   A"); active: line.app.snap; onClicked: line.app.snap = !line.app.snap }
        EditTool {
            objectName: "rippleTrim"
            text: qsTr("Propagation")
            hint: qsTr("Rogner la paire cible en décalant les plans suivants")
            active: line.rippleTrim
            onClicked: line.rippleTrim = !line.rippleTrim
        }
        Rule {}
        EditTool {
            symbol: "curve"; text: line.width>=900 ? qsTr("Courbe") : ""
            hint: qsTr("Afficher ou masquer la courbe   G")
            enabled: line.hasCurves
            active: line.graphVisible
            onClicked: line.app.toggleGraph()
        }
        EditTool {
            objectName: "curveSpeed"
            visible: line.graphVisible
            text: line.app.motion.speed ? qsTr("Vitesse") : qsTr("Valeur")
            compact: true
            active: line.app.motion.speed
            hint: qsTr("Basculer entre valeur et vitesse par seconde")
            onClicked: line.app.motion.speed = !line.app.motion.speed
        }
        EditTool {
            objectName: "compositions"
            symbol: "link"; hint: qsTr("Compositions liées")
            text: line.width>=1160 ? qsTr("Compositions") : ""
            tint: line.s.instances.length ? line.t.violet : line.t.text
            onClicked: line.app.compositions.present()
        }
        Item {
            Layout.fillWidth: true
            Layout.fillHeight: true
            Text {
                anchors.fill: parent
                anchors.rightMargin: 6
                horizontalAlignment: Text.AlignRight
                verticalAlignment: Text.AlignVCenter
                elide: Text.ElideRight
                visible: width>=80
                color: line.app.rangeSet ? line.t.accent : line.t.muted
                font.pixelSize: 12
                text: {
                    if (line.app.rangeSet) {
                        const frames = rangeRuler.end - rangeRuler.start
                        return frames === 1 ? qsTr("1 image") : qsTr("%1 images").arg(frames)
                    }
                    const count=line.s.clips.length
                    if (!count) {
                        const n=line.s.instances.length
                        return !n ? "" : n===1 ? qsTr("1 instance") : qsTr("%1 instances").arg(n)
                    }
                    const plans=count+(count>1 ? qsTr(" plans") : qsTr(" plan"))
                    const keys=line.app.motion.visibleKeys.length
                    return !line.graphVisible || !keys ? plans :
                        plans+"   ·   "+line.app.motion.spec.name+"  "+keys+(keys>1 ? qsTr(" clés") : qsTr(" clé"))
                }
            }
        }
        RowLayout {
            spacing: 2
            EditTool { objectName: "markIn"; text: "I"; hint: qsTr("Marquer l’entrée   I"); compact: true; flat: false; Layout.preferredWidth: 26; active: line.app.workRange.hasIn; onClicked: line.app.markIn() }
            EditTool { objectName: "markOut"; text: "O"; hint: qsTr("Marquer la dernière image   O"); compact: true; flat: false; Layout.preferredWidth: 26; active: line.app.workRange.hasOut; onClicked: line.app.markOut() }
            EditTool {
                objectName: "editRange"
                symbol: "range"
                text: line.width >= 940 ? qsTr("Plage") : ""
                hint: qsTr("Régler la plage   Ctrl+Maj+G")
                compact: true
                tint: line.app.rangeSet ? line.t.accent : line.t.text
                onClicked: line.app.editRange()
            }
            EditTool { objectName: "clearRange"; symbol: "close"; hint: qsTr("Effacer les bornes   Alt+X"); compact: true; visible: line.app.rangeSet; onClicked: line.app.clearRange() }
        }
        Rule {}
        RowLayout {
            spacing: 2
            EditTool { symbol: "minus"; hint: qsTr("Zoom arrière"); enabled: line.zoom>1; compact: true; onClicked: line.zoomBy(1/1.5) }
            Text {
                text: Math.round(line.zoom*100)+" %"
                visible: line.width>=800
                Layout.minimumWidth: 44
                Layout.maximumWidth: 75
                horizontalAlignment: Text.AlignHCenter
                font.pixelSize: 11; font.family: "monospace"; color: line.t.muted
                elide: Text.ElideRight
            }
            EditTool { symbol: "add"; hint: qsTr("Zoom avant"); enabled: line.zoom < line.app.duration/2; compact: true; onClicked: line.zoomBy(1.5) }
            EditTool { symbol: "fit"; hint: qsTr("Tout cadrer   Maj+Z"); compact: true; onClicked: line.fit() }
        }
    }

    Column {
        anchors.top: bar.bottom
        width: line.gutter
        Rectangle {
            width: parent.width; height: line.ruler; color: line.t.raised
            Tool {
                id: jump
                objectName: "timelineJump"
                anchors.fill: parent
                compact: true
                flat: true
                hint: qsTr("Aller à l’image…")
                Accessible.name: frameLabel.text+" · "+hint
                onClicked: line.app.dialogs.goToFrame()
                Text {
                    id: frameLabel
                    anchors.fill: parent
                    anchors.leftMargin: 10
                    anchors.rightMargin: 6
                    verticalAlignment: Text.AlignVCenter
                    text: qsTr("Image  ")+line.s.frame
                    font.pixelSize: 12
                    font.weight: Font.DemiBold
                    elide: Text.ElideLeft
                    color: jump.hovered || jump.visualFocus ? line.t.accent : line.t.text
                }
            }
        }
        TrackHeaders { line: line; width: line.gutter; height: line.trackRoom }
        CurveControls {
            id: controls
            app: line.app
            width: line.gutter
            height: graph.height
            visible: line.graphVisible
        }
    }

    Item {
        id: grid
        anchors { top: bar.bottom; bottom: parent.bottom; left: parent.left; right: parent.right; leftMargin: line.gutter }
        clip: true
        Rectangle { anchors.fill: parent; color: line.t.well }
        Rectangle { width: parent.width; height: line.ruler; color: line.t.ruler }
        Repeater {
            model: Math.min(400, Math.ceil(grid.width / (line.step*line.px))+2)
            Item {
                required property int index
                readonly property real frameIndex: (Math.floor(line.first/line.step)+index)*line.step
                visible: frameIndex < line.app.duration
                x: Math.round(line.at(frameIndex))
                height: grid.height
                width: line.step*line.px
                Rectangle { width: 1; height: parent.height; color: line.t.grid }
                Text {
                    x: 5; y: (line.ruler-height)/2 - 1
                    visible: !rangeRuler.coversLabel(parent.x + x, width)
                    text: {
                        if (line.step<line.app.fps) return parent.frameIndex+qsTr(" im")
                        const tc=line.app.tc(parent.frameIndex)
                        return tc.startsWith("00:") ? tc.slice(3,8) : tc.slice(0,Math.max(tc.lastIndexOf(":"),tc.lastIndexOf(";")))
                    }
                    font.pixelSize: 11; font.family: "monospace"; color: line.t.muted
                }
                Repeater {
                    model: line.step>=5 ? [0.2,0.4,0.6,0.8] : line.step===2 ? [0.5] : []
                    Rectangle {
                        required property real modelData
                        x: Math.round(line.step*line.px*modelData)
                        y: line.ruler-height
                        width: 1; height: 5; color: line.t.border
                    }
                }
            }
        }
        Repeater {
            model: line.shownTracks
            Rectangle {
                required property int index
                required property var modelData
                x: 0; y: line.ruler+line.titleHeight+index*line.pairHeight
                width: parent.width; height: line.pairHeight
                color: modelData.id===line.s.activeTrack ? "#0e5fe1d5" : "transparent"
                Rectangle { y: line.videoHeight; width: parent.width; height: 1; color: line.t.grid }
                Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 1; color: line.t.border }
                Text {
                    anchors.centerIn: parent
                    width: Math.max(0,Math.min(parent.width-24,implicitWidth+20))
                    visible: parent.index===0 && !!line.emptyHint
                    text: line.emptyHint
                    color: line.t.muted
                    font.pixelSize: 12
                    elide: Text.ElideRight
                    horizontalAlignment: Text.AlignHCenter
                    padding: 4
                    Rectangle { anchors.fill: parent; radius: 3; color: line.t.well; z: -1 }
                }
            }
        }
        TrackOverview {
            line: line
            width: parent.width
            y: line.ruler
            height: line.trackRoom
            visible: line.strips.small.length || line.denseTitles
        }
        Repeater {
            model: line.denseTitles ? line.visibleTitles.filter(t => t.id === line.s.selectedTitle) : line.visibleTitles
            Rectangle {
                required property var modelData
                readonly property bool selected: !line.app.clipMode && line.s.selectedTitle === modelData.id
                x: Math.max(-2,line.at(modelData.start))
                width: Math.max(1,Math.min(grid.width+2,line.at(modelData.end))-x-1)
                y: line.ruler+line.titleInset
                height: line.titleBody
                z: selected ? 2 : 1
                clip: true
                color: selected ? "#62492d" : "#493b2c"
                radius: 3
                border.width: selected && height>=17 ? 2 : 1
                border.color: selected ? line.t.amber : "#976f3e"
                Glyph {
                    visible: parent.width>38
                    symbol: "type"; ink: line.t.amber
                    x: 6; anchors.verticalCenter: parent.verticalCenter
                    implicitWidth: Math.min(15,parent.height-2)
                }
                Text {
                    x: parent.width>38 ? 26 : 4
                    width: Math.max(0,parent.width-x-5); anchors.verticalCenter: parent.verticalCenter
                    text: parent.modelData.text.replace(/\n/g, " ")
                    textFormat: Text.PlainText
                    color: "#fff2dd"; font.pixelSize: parent.height<17 ? 11 : 12; elide: Text.ElideRight
                }
            }
        }
        Repeater {
            model: line.denseTitles ? [] : line.visibleInstances
            Rectangle {
                required property var modelData
                readonly property bool overlapping: line.visibleTitles.some(t => t.start < modelData.end && t.end > modelData.start)
                z: 2
                x: Math.max(-2,line.at(modelData.start))
                width: Math.max(1,Math.min(grid.width+2,line.at(modelData.end))-x-1)
                y: line.ruler+line.titleInset
                height: overlapping ? Math.min(line.titleBody,14) : line.titleBody
                clip: true
                color: "#40355b"
                radius: 3
                border.color: line.t.violet
                Glyph {
                    symbol: "link"; ink: line.t.violet; implicitWidth: Math.min(15,parent.height-2)
                    anchors.verticalCenter: parent.verticalCenter; x: 5
                }
                Text {
                    x: 25; width: Math.max(0,parent.width - 30); anchors.verticalCenter: parent.verticalCenter
                    text: parent.modelData.name+(parent.modelData.count>1 ?
                          "   ·   "+qsTr("%1 instances").arg(parent.modelData.count) : "")
                    textFormat: Text.PlainText
                    color: "#efe2ff"; font.pixelSize: parent.height<17 ? 11 : 12; elide: Text.ElideRight
                }
            }
        }
        Repeater {
            model: line.strips.large
            Item {
                id: pose
                required property var modelData
                readonly property var media: line.app.asset(modelData.asset)
                readonly property bool selected: line.app.clipMode && line.s.selectedClip === modelData.id
                readonly property bool alt: modelData.asset % 2 === 0
                readonly property bool remapped: !!modelData.speed?.length
                readonly property bool constant: remapped && modelData.speed.length===1 && modelData.speed[0].at<=0
                readonly property string timing: !remapped ? "" : constant ?
                    (modelData.speed[0].rate===0 ? qsTr("Gel") : modelData.speed[0].rate+" %") : qsTr("Vitesse variable")
                x: Math.max(-2,line.at(modelData.start))
                width: Math.max(1,Math.min(grid.width+2,line.at(modelData.end))-x-1)
                readonly property double trackId: modelData.track ?? 1
                readonly property var track: line.routing.track(trackId)
                readonly property bool audible: line.routing.audible(track)
                readonly property real leading: {
                    const fade=line.fadesAt[trackId+"/"+(modelData.start-(modelData.hidden_head ?? 0))]
                    return fade ? Math.max(0,fade.end-Math.max(fade.start,fade.cut))*line.px : 0
                }
                readonly property real trailing: {
                    const fade=line.fadesAt[trackId+"/"+(modelData.end+(modelData.hidden_tail ?? 0))]
                    return fade ? Math.max(0,Math.min(fade.end,fade.cut)-fade.start)*line.px : 0
                }
                readonly property real labelWidth: Math.max(0,width-leading-trailing)
                readonly property real audioStart: line.soundStart(modelData)
                readonly property real audioEnd: line.soundEnd(modelData)
                y: line.rowY(trackId)
                height: line.pairHeight
                Rectangle {
                    y: 2; width: parent.width; height: line.videoHeight-4
                    visible: pose.modelData.start<=line.last && pose.modelData.end>line.first
                    clip: true
                    color: pose.media?.missing ? "#552636" : pose.track?.hidden ? line.t.panel : pose.alt ? "#353957" : "#1c4759"
                    border.color: pose.selected ? line.t.accent : pose.media?.missing ? line.t.danger : pose.alt ? "#8688cc" : "#458ab0"
                    border.width: pose.selected ? 2 : 1
                    radius: 3
                    Image {
                        id: thumb
                        x: pose.leading+3; anchors.verticalCenter: parent.verticalCenter
                        visible: !pose.media?.missing && pose.labelWidth>148 && parent.height>25
                        opacity: pose.track?.hidden ? 0.45 : 1
                        width: visible ? Math.round(height*16/9) : 0
                        height: Math.min(48,parent.height-6)
                        asynchronous: true
                        cache: false
                        source: visible ? line.app.thumbnail(pose.modelData.asset) : ""
                        fillMode: Image.PreserveAspectCrop
                    }
                    Text {
                        x: pose.leading+thumb.width+8
                        width: Math.max(0,parent.width-pose.trailing-x-(linked.visible ? 26 : 6))
                        anchors.verticalCenter: parent.verticalCenter
                        text: (pose.media?.missing ? qsTr("Manquant  ·  ") : "") +
                              (pose.remapped ? pose.timing+"  ·  " : "") + (pose.media?.name || "")
                        textFormat: Text.PlainText
                        color: pose.track?.hidden ? line.t.muted : line.t.text
                        font.pixelSize: parent.height<17 ? 11 : 12
                        font.weight: pose.selected ? Font.DemiBold : Font.Normal
                        elide: Text.ElideRight
                    }
                    Glyph {
                        id: linked
                        visible: !!pose.modelData.linked_audio && pose.labelWidth>64
                        anchors.right: parent.right; anchors.rightMargin: pose.trailing+7; anchors.verticalCenter: parent.verticalCenter
                        symbol: "link"; implicitWidth: 14; ink: "#c7dfef"
                    }
                }
                Rectangle {
                    id: sound
                    objectName: "audio_"+pose.modelData.id
                    x: Math.max(-2,line.at(pose.audioStart))-pose.x
                    y: line.videoHeight+1
                    width: Math.max(1,Math.min(grid.width+2,line.at(pose.audioEnd))-pose.x-x-1)
                    height: line.audioHeight-3
                    visible: !!pose.modelData.linked_audio && pose.audioStart<pose.audioEnd &&
                             pose.audioStart<line.last && pose.audioEnd>line.first
                    color: pose.audible ? "#153e37" : line.t.panel
                    border.color: pose.selected ? line.t.accent : "#337665"
                    radius: 3
                    clip: true
                    Canvas {
                        id: wave
                        anchors.fill: parent; anchors.margins: 2
                        visible: !pose.remapped
                        opacity: pose.audible ? 1 : 0.4
                        readonly property var peaks: pose.remapped ? [] : line.s.waveforms[pose.modelData.asset] || []
                        readonly property real sourceIn: pose.modelData.sound_in ??
                            (pose.modelData.source_in + pose.audioStart - pose.modelData.start - line.routing.delay(pose.modelData))
                        readonly property real sourceStart: sourceIn + line.first + (pose.x+sound.x+x)/line.px - pose.audioStart
                        readonly property real ratio: peaks.length / Math.max(1,pose.media?.frames || 1)
                        readonly property real stride: ratio/line.px
                        readonly property real gain: (pose.modelData.gain ?? 1)*(pose.track?.gain ?? 1)
                        onSourceStartChanged: requestPaint()
                        onStrideChanged: requestPaint()
                        onPeaksChanged: requestPaint()
                        onGainChanged: requestPaint()
                        onPaint: {
                            const c = getContext("2d")
                            c.reset()
                            if (!peaks.length) return
                            c.fillStyle = line.t.audio
                            const rows = height >= 32 ? 2 : 1
                            const amplitude = height/(2*rows)
                            for (let x=0; x<width; ++x) {
                                const from = Math.max(0,Math.floor(sourceStart*ratio+x*stride))
                                const stop = Math.min(peaks.length,Math.max(from+1,Math.ceil(sourceStart*ratio+(x+1)*stride)))
                                for (let row=0;row<rows;row++) {
                                    let low = 0, high = 0
                                    for (let k=from; k<stop; ++k) {
                                        const pair = peaks[k]
                                        low = Math.min(low,pair[2*row])
                                        high = Math.max(high,pair[2*row+1])
                                        if (rows === 1) {
                                            low = Math.min(low,pair[2])
                                            high = Math.max(high,pair[3])
                                        }
                                    }
                                    const center = amplitude*(2*row+1)
                                    const top = Math.round(center-amplitude*Math.min(1,gain*high))
                                    const bottom = Math.round(center-amplitude*Math.max(-1,gain*low))
                                    c.fillRect(x,top,1,Math.max(1,bottom-top))
                                }
                            }
                        }
                    }
                    Rectangle {
                        visible: sound.width>40 && (!wave.peaks.length || pose.modelData.gain===0 || !!pose.modelData.audio_offset)
                        x: 4; y: sound.height>=38 ? 3 : Math.round((sound.height-height)/2)
                        width: Math.max(0,Math.min(sound.width-8,soundLabel.implicitWidth+10))
                        height: Math.min(sound.height-2,17)
                        color: wave.peaks.length ? "#102a28" : "transparent"
                        radius: 2
                        Text {
                            id: soundLabel
                            anchors.centerIn: parent
                            width: Math.max(0,parent.width-8)
                            color: pose.audible ? line.t.audio : line.t.muted
                            font.pixelSize: 11
                            elide: Text.ElideRight
                            text: pose.remapped ? (pose.constant && pose.modelData.speed[0].rate===0 ? qsTr("Gel · silence") : qsTr("Son remappé")) :
                                pose.modelData.gain === 0 && !pose.modelData.curves?.gain?.length ? qsTr("Silence") : pose.modelData.audio_offset ?
                                (pose.modelData.audio_offset>0 ? "+" : "") + pose.modelData.audio_offset + qsTr(" tr") :
                                "Gain  " + Math.round(pose.modelData.gain*100) + " %"
                        }
                    }
                }
            }
        }
        Canvas {
            id: speedMarks
            readonly property var items: line.visibleClips.filter(c => !!c.speed?.length)
            readonly property real first: line.first
            readonly property real pixels: line.px
            y: line.ruler
            height: line.trackRoom
            width: parent.width
            visible: items.length>0
            onItemsChanged: requestPaint()
            onFirstChanged: requestPaint()
            onPixelsChanged: requestPaint()
            onVisibleChanged: { if (visible) requestPaint() }
            onPaint: {
                const c=getContext("2d")
                c.reset()
                c.fillStyle=line.t.amber
                for (const pose of items) {
                    const y=line.rowY(pose.track)-line.ruler+line.videoHeight-4
                    const x=(pose.start-first)*pixels
                    const w=(pose.end-pose.start)*pixels
                    c.fillRect(x,y,Math.max(1,w-1),2)
                    if (w<12) continue
                    for (const key of pose.speed) {
                        if (key.at<0 || pose.start+key.at>=pose.end) continue
                        const at=x+key.at*pixels
                        c.fillRect(at,y-4,2,4)
                    }
                }
            }
        }
        Repeater {
            model: line.s.audioOnly.filter(c => c.start<line.last && c.end>line.first && line.rowY(c.track)>=0)
            Rectangle {
                id: tail
                required property var modelData
                x: line.at(Math.max(modelData.start,line.first))
                y: line.rowY(modelData.track)+line.videoHeight+1
                width: Math.max(1,line.at(Math.min(modelData.end,line.last))-x-1)
                height: line.audioHeight-3
                color: "#153e37"
                opacity: line.routing.audible(line.routing.track(modelData.track)) ? 1 : 0.45
                border.color: "#337665"
                radius: 3
                clip: true
                Accessible.name: qsTr("Son lié hors champ · %1").arg(line.app.asset(modelData.asset)?.name || "")
                Text {
                    anchors.fill: parent
                    anchors.leftMargin: 6
                    verticalAlignment: Text.AlignVCenter
                    color: line.t.audio
                    font.pixelSize: 11
                    text: tail.Accessible.name
                    elide: Text.ElideRight
                }
            }
        }
        Repeater {
            model: line.transitions
            Rectangle {
                id: fade
                required property var modelData
                objectName: (modelData.incoming ? "transition_in_" : "transition_")+modelData.id
                x: line.at(modelData.start)
                y: line.rowY(modelData.track)+3
                width: (modelData.end-modelData.start)*line.px
                height: Math.max(8,line.videoHeight-6)
                radius: 2; color: "#b7433533"; border.color: line.t.amber
                Accessible.name: qsTr("Fondu enchaîné de %1 images").arg(modelData.length)
                Canvas {
                    anchors.fill: parent
                    onPaint: {
                        const c=getContext("2d")
                        c.reset()
                        c.strokeStyle=line.t.amber
                        // Montrer la phase réelle, même si le milieu est caché.
                        const t=fade.modelData
                        const a=(t.start-t.origin)/t.length*height
                        const b=(t.end-t.origin)/t.length*height
                        c.beginPath(); c.moveTo(0,a); c.lineTo(width,b)
                        c.moveTo(0,height-a); c.lineTo(width,height-b); c.stroke()
                    }
                }
            }
        }
        CurveEditor {
            id: graph
            app: line.app
            first: line.first
            px: line.px
            visible: line.graphVisible
            width: parent.width
            y: line.ruler+line.trackRoom
            height: Math.max(0,parent.height-y)
        }
        TrackGestures {
            id: gestures
            anchors.fill: parent
            z: 3
            line: line
        }
        DropArea {
            id: fileDrop
            objectName: "trackFileDrop"
            z: 6
            y: line.ruler + line.titleHeight
            width: parent.width
            height: line.shownTracks.length * line.pairHeight
            enabled: line.app.dialogs.canImport && !line.dragging
            readonly property var target: containsDrag ? line.rowAt(y + drag.y) : null
            readonly property real frameIndex: line.frame(drag.x)
            onEntered: event => { event.accepted = event.hasUrls && !!(event.supportedActions & Qt.CopyAction) }
            onDropped: event => {
                const row = line.rowAt(y + event.y)
                if (!row || row.locked_video || !event.hasUrls || !(event.supportedActions & Qt.CopyAction)) {
                    event.accepted = false
                    return
                }
                // Figer la paire et l’image au dépôt, avant la sonde asynchrone.
                line.app.dialogs.dropFiles(event.urls, true, row.id, line.frame(event.x))
                event.accept(Qt.CopyAction)
            }
            Rectangle {
                visible: !!fileDrop.target
                readonly property bool locked: !!fileDrop.target?.locked_video
                y: fileDrop.target ? line.rowY(fileDrop.target.id) - fileDrop.y : 0
                width: parent.width
                height: line.pairHeight
                color: locked ? "#68a13449" : "#60238085"
                border.color: locked ? line.t.danger : line.t.accent
                Rectangle {
                    visible: !parent.locked
                    x: Math.round(line.at(fileDrop.frameIndex))
                    width: 2; height: parent.height
                    color: line.t.accent
                }
                Rectangle {
                    x: line.app.clamp(fileDrop.drag.x + 8, 2, parent.width - width - 2)
                    anchors.verticalCenter: parent.verticalCenter
                    width: dropHint.implicitWidth + 18
                    height: 26
                    color: line.t.background
                    radius: 3
                    Text {
                        id: dropHint
                        anchors.centerIn: parent
                        text: !fileDrop.target ? "" : fileDrop.target.locked_video
                            ? qsTr("Piste verrouillée")
                            : qsTr("Insérer sur %1 à %2").arg(line.routing.label(fileDrop.target.id)).arg(line.app.tc(fileDrop.frameIndex))
                        color: fileDrop.target?.locked_video ? line.t.danger : line.t.text
                        font.pixelSize: 12
                    }
                }
            }
        }
        Rectangle {
            z: 5
            x: Math.round(line.headX)
            width: 2
            height: parent.height
            color: line.t.accent
            Rectangle { x: -4; width: 10; height: 6; color: line.t.accent }
            Rectangle { x: -2.5; y: 2; width: 7; height: 7; rotation: 45; color: line.t.accent }
        }
        RangeRuler {
            id: rangeRuler
            line: line
            width: parent.width
            height: line.ruler
            z: 6
        }
        WheelHandler {
            target: null
            onWheel: event => {
                if (graph.visible && event.y >= graph.y && (event.modifiers & Qt.AltModifier))
                    graph.scaleAxis(event.angleDelta.y > 0 ? 1.25 : 0.8, event.y-graph.y)
                else if (event.modifiers & Qt.ControlModifier)
                    line.scaleAt(event.angleDelta.y > 0 ? 1.25 : 0.8, event.x)
                else if (line.scrollable && event.y>=line.ruler && event.y<line.ruler+line.trackRoom && !event.angleDelta.x && !event.pixelDelta.x)
                    line.scrollBy(event.angleDelta.y>0 ? -1 : 1)
                else line.pan(line.first - (event.pixelDelta.x || event.angleDelta.x || event.angleDelta.y)*0.5/line.px)
                event.accepted = true
            }
        }
        MouseArea {
            anchors.fill: parent; z: 6
            acceptedButtons: Qt.MiddleButton
            property real origin
            onPressed: mouse => origin = line.first + mouse.x/line.px
            onPositionChanged: mouse => { if (pressed) line.pan(origin - mouse.x/line.px) }
        }
    }
}
