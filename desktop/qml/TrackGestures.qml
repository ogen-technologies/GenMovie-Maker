pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls

Item {
    id: surface
    required property var line
    readonly property var app: line.app
    readonly property var routing: app.routing
    readonly property bool contextOpen: contextMenu.visible
    readonly property bool editing: pointer.shifted || line.s.scrubToken > 0
    function abort() { scrub.cancel(); pointer.clear() }

    ScrubController { id: scrub; app: surface.app }

    MouseArea {
        id: pointer
        objectName: "tracks"
        width: parent.width
        height: surface.line.ruler+surface.line.trackRoom
        z: 3
        hoverEnabled: true
        preventStealing: true
        acceptedButtons: Qt.LeftButton | Qt.RightButton
        property var target: null
        property string gesture: ""
        property point origin
        property real from
        property real until
        property real clickedAt
        property var clickedInstance: null
        property var clickedItem: null
        property double destination: 0
        property int samples: 0
        property double baseSession
        property double baseRevision
        property bool shifted: false
        property bool edge: false
        readonly property bool title: !!target?.keys
        // Les commandes reçoivent les limites visibles. Pour le fantôme,
        // conserver les réserves masquées sauf si ce bord vient d'être rogné.
        readonly property real fullStart: from-((gesture==="move" || from===target?.start) ? target?.hidden_head ?? 0 : 0)
        readonly property real fullEnd: until+((gesture==="move" || until===target?.end) ? target?.hidden_tail ?? 0 : 0)
        readonly property real videoStart: Math.max(surface.line.scopeStart,fullStart)
        readonly property real videoEnd: Math.min(surface.line.scopeEnd,fullEnd)
        readonly property real delay: samples*surface.app.fps/surface.line.s.format.audio_hz
        readonly property real audioStart: Math.max(surface.line.scopeStart,fullStart+delay)
        readonly property real audioEnd: Math.min(surface.line.scopeEnd,fullEnd+delay)
        readonly property bool onTarget: !!clickedItem && clickedItem.id===surface.app.motion.ownerId &&
            (surface.app.clipMode ? surface.app.avEditable : surface.app.titleEditable)
        readonly property string problem: {
            if (!shifted || title || !target) return ""
            if (!destination) return qsTr("Choisir une paire vidéo et audio")
            const routing=surface.routing
            if (gesture!=="offset") {
                if (surface.line.rippleTrim && gesture!=="move") return ""
                if (!target.linked_audio || !routing.writable(target,destination) ||
                    routing.occupied(destination,videoStart,videoEnd,target.id))
                    return routing.conflict(target,destination,videoStart,videoEnd)
            }
            const line=surface.line
            const collision=audioStart<audioEnd && routing.occupied(destination,audioStart,audioEnd,target.id,true)
            return collision ? qsTr("Collision audio sur %1").arg(routing.label(destination,true)) : ""
        }
        cursorShape: surface.app.blade ? Qt.CrossCursor : problem ? Qt.ForbiddenCursor :
            edge ? Qt.SizeHorCursor : shifted ? Qt.ClosedHandCursor : Qt.ArrowCursor

        function chooseMode(item,x,y) {
            if (!item) return "seek"
            if (item.audio_offset && surface.line.audioAt(y)) return "move"
            const threshold=Math.min(7,(item.end-item.start)*surface.line.px/3)
            if (Math.abs(x-surface.line.at(item.start))<=threshold) return "left"
            if (Math.abs(x-surface.line.at(item.end))<=threshold) return "right"
            return "move"
        }
        function clear() { gesture=""; shifted=false; target=null; destination=0 }
        function openContext(x,y) {
            clickedAt=surface.line.frame(x)
            clickedItem=surface.line.hitAt(x,y)
            clickedInstance=surface.line.instanceAt(clickedAt,y)
            contextMenu.popup(surface,x,y)
        }
        onPressed: mouse => {
            forceActiveFocus()
            const line=surface.line
            clickedAt=line.frame(mouse.x)
            clickedInstance=line.instanceAt(clickedAt,mouse.y)
            origin=Qt.point(mouse.x,mouse.y)
            const item=line.hitAt(mouse.x,mouse.y)
            const row=line.rowAt(mouse.y)
            if (item) {
                if (item.keys) surface.app.selectTitle(item.id)
                else surface.app.selectClip(item.id)
            } else if (row && row.id!==line.s.activeTrack) surface.routing.target(row.id)
            if (mouse.button===Qt.RightButton) {
                openContext(mouse.x,mouse.y)
                return
            }
            if (surface.app.blade && item && !item.keys) {
                // Une queue audio peut survoler une autre image sur V.
                if (clickedAt>item.start && clickedAt<item.end) surface.routing.split(clickedAt,item.track)
                else surface.app.seek(clickedAt)
                return
            }
            if (item && line.s.playing) surface.app.send("pause")
            target=item
            baseSession=line.s.session
            baseRevision=line.s.revision
            destination=item?.track ?? 0
            gesture=chooseMode(item,mouse.x,mouse.y)
            if (item) {
                from=item.start
                until=item.end
                samples=item.audio_offset || 0
                if (line.audioAt(mouse.y) && item.linked_audio && (mouse.modifiers & Qt.AltModifier))
                    gesture="offset"
            } else {
                surface.app.selectionArmed=false
                surface.app.motion.clearSelection()
                scrub.begin(clickedAt)
            }
        }
        onDoubleClicked: mouse => {
            if (clickedInstance && mouse.button===Qt.LeftButton) {
                const id=clickedInstance.id
                surface.abort()
                surface.app.openInstance(id)
            }
        }
        onPositionChanged: mouse => {
            const line=surface.line
            if (!pressed) {
                const mode=chooseMode(line.hitAt(mouse.x,mouse.y),mouse.x,mouse.y)
                edge=mode==="left" || mode==="right"
                return
            }
            if (gesture==="seek") { scrub.move(line.frame(mouse.x)); return }
            if (!target || (!shifted && Math.hypot(mouse.x-origin.x,mouse.y-origin.y)<3)) return
            if (title ? !surface.app.titleEditable : gesture==="offset" ? !surface.app.motion.editableFor("gain") : !surface.app.avEditable) return
            shifted=true
            const dx=(mouse.x-origin.x)/line.px
            const delta=Math.round(dx)
            if (gesture==="offset") {
                samples=surface.app.clamp((target.audio_offset ?? 0)+Math.round(dx*line.s.format.audio_hz/surface.app.fps),-480000,480000)
                return
            }
            if (gesture==="move") {
                if (!title) destination=line.rowAt(mouse.y)?.id ?? 0
                from=Math.max(0,delta ? line.snapTo(target.start+delta,target.id) : target.start)
                until=from+target.end-target.start
            } else if (gesture==="left") {
                from=surface.app.clamp(line.snapTo(target.start+delta,target.id),0,target.end-1)
            } else if (gesture==="right") {
                until=Math.max(target.start+1,line.snapTo(target.end+delta,target.id))
            }
        }
        onReleased: mouse => {
            if (gesture==="seek") scrub.finish(surface.line.frame(mouse.x))
            else if (target && shifted) {
                const fields={id:target.id,baseRevision,baseSession}
                if (problem) surface.app.dialogs.details(problem)
                else if (gesture==="offset") surface.app.send("audioOffset",Object.assign(fields,{samples}))
                else if (gesture==="move" && !title && destination!==target.track)
                    surface.app.send("moveToTrack",Object.assign(fields,{track:destination,start:from}))
                else if (gesture==="move") surface.app.send("move",Object.assign(fields,{start:from}))
                else if (!title && surface.line.rippleTrim) surface.app.dialogs.ripple(target,from,until)
                else surface.app.send("trim",Object.assign(fields,{start:from,end:until}))
            } else if (target) surface.app.seek(clickedAt)
            clear()
        }
        onCanceled: surface.abort()
        Connections {
            target: surface.app
            function onAbortGesture() { surface.abort() }
        }
        Connections {
            target: surface.line.s
            function onRevisionChanged() { pointer.clear() }
            function onSessionChanged() { pointer.clear() }
            function onActiveTrackChanged() { pointer.clear() }
            function onBreadcrumbChanged() { pointer.clear() }
        }
    }
    Rectangle {
        id: draft
        readonly property bool audio: pointer.gesture==="offset"
        readonly property bool separate: !audio && !!pointer.target?.linked_audio &&
            (pointer.audioStart!==pointer.videoStart || pointer.audioEnd!==pointer.videoEnd)
        readonly property real begin: audio ? pointer.audioStart : pointer.videoStart
        readonly property real stop: audio ? pointer.audioEnd : pointer.videoEnd
        visible: pointer.shifted && begin<stop
        z: 4
        x: Math.max(-1,surface.line.at(begin))
        width: Math.max(1,Math.min(surface.width,surface.line.at(stop))-x)
        y: pointer.title ? surface.line.ruler : surface.line.rowY(pointer.destination || surface.line.s.activeTrack)+(audio ? surface.line.videoHeight : 0)
        height: pointer.title ? surface.line.titleHeight : audio ? surface.line.audioHeight :
            surface.line.videoHeight+(!separate && pointer.target?.linked_audio ? surface.line.audioHeight : 0)
        color: pointer.problem ? "#aa67334a" : "#77348484"
        border.color: pointer.problem ? surface.line.t.danger : surface.line.t.accent
        Rectangle {
            visible: draft.separate && pointer.audioStart<pointer.audioEnd
            x: Math.max(-1,surface.line.at(pointer.audioStart))-draft.x
            y: surface.line.videoHeight
            width: Math.max(1,Math.min(surface.width,surface.line.at(pointer.audioEnd))-draft.x-x)
            height: surface.line.audioHeight
            color: draft.color
            border.color: draft.border.color
        }
        Text {
            anchors.centerIn: parent
            width: Math.min(implicitWidth,parent.width-6)
            elide: Text.ElideRight
            text: pointer.problem || (parent.audio ? qsTr("%1 trames · %2 ms").arg(pointer.samples).arg(Number((pointer.samples/48).toFixed(2))) :
                  (pointer.title ? "T" : surface.routing.label(pointer.destination))+"    "+surface.app.tc(pointer.from)+"  →  "+surface.app.tc(pointer.until-1))
            color: surface.line.t.text; style: Text.Outline; styleColor: surface.line.t.well; font.pixelSize: 12
        }
    }
    Menu {
        id: contextMenu
        width: 272
        margins: 6
        MenuItem {
            objectName: "pickLayerHere"
            text: qsTr("Choisir un calque ici…")
            visible: !!pointer.clickedItem?.keys || !!pointer.clickedInstance
            height: visible ? implicitHeight : 0
            onTriggered: Qt.callLater(surface.line.chooseLayers, pointer.clickedAt)
        }
        MenuItem { text: qsTr("Ouvrir la composition"); visible: !!pointer.clickedInstance; height: visible ? implicitHeight : 0; onTriggered: surface.app.openInstance(pointer.clickedInstance.id) }
        MenuItem { text: qsTr("Gérer les instances…"); visible: !!pointer.clickedInstance; height: visible ? implicitHeight : 0; onTriggered: surface.app.compositions.present(pointer.clickedInstance.id) }
        MenuItem {
            text: qsTr("Couper %1 ici").arg(surface.routing.video)
            enabled: !!pointer.clickedItem && !pointer.clickedItem.keys && pointer.clickedAt>pointer.clickedItem.start &&
                pointer.clickedAt<pointer.clickedItem.end && surface.routing.writable(pointer.clickedItem,pointer.clickedItem.track)
            onTriggered: surface.routing.split(pointer.clickedAt,pointer.clickedItem.track)
        }
        MenuItem { text: qsTr("Couper %1 au curseur   S").arg(surface.routing.video); enabled: surface.app.canCut; onTriggered: surface.routing.split(surface.line.s.frame) }
        MenuItem {
            text: qsTr("Vitesse à cette image…")
            enabled: !!pointer.clickedItem && !pointer.clickedItem.keys &&
                     pointer.clickedAt>=pointer.clickedItem.start && pointer.clickedAt<pointer.clickedItem.end
            onTriggered: {
                const item=pointer.clickedItem
                surface.app.selectClip(item.id)
                if (surface.line.s.selectedClip!==item.id) return
                surface.app.seek(surface.app.clamp(pointer.clickedAt,item.start,item.end-1))
                surface.line.speedRequested()
            }
        }
        MenuItem {
            text: qsTr("Resynchroniser le son")
            enabled: pointer.onTarget && !!pointer.clickedItem?.audio_offset
            onTriggered: surface.app.send("audioOffset",{id:pointer.clickedItem.id,samples:0})
        }
        MenuSeparator {}
        MenuItem { text: qsTr("Retirer en laissant un vide"); enabled: pointer.onTarget; onTriggered: surface.app.removeSelection() }
        MenuItem { text: qsTr("Retirer avec propagation…"); enabled: pointer.onTarget && surface.app.clipMode; onTriggered: surface.app.dialogs.ripple(surface.app.clipItem) }
        MenuItem { text: qsTr("Rognage avec propagation"); checkable: true; checked: surface.line.rippleTrim; onTriggered: surface.line.rippleTrim=!surface.line.rippleTrim }
        MenuItem { text: qsTr("Liste des plans…"); onTriggered: surface.app.showClips() }
    }
    Shortcut {
        sequence: "Shift+F10"
        enabled: surface.line.visible && !surface.app.textFocus && surface.app.shortcutsAvailable
        onActivated: pointer.openContext(surface.line.headX,surface.line.rowY(surface.line.s.activeTrack)+2)
    }
}
