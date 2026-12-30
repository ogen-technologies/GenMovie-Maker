pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Controls.Basic as Basic
import QtQuick.Layouts

Popup {
    id: view
    required property var app
    readonly property var s: app.state
    readonly property var t: app.theme
    property var asset: null
    property real cursor: 0
    property real first: 0
    property real last: 0
    property real targetFrame: 0
    property double destination: 1
    readonly property var routing: app.routing
    readonly property var pair: routing.track(destination)
    readonly property var clips: routing.row(destination)
    readonly property string videoName: routing.label(destination)
    readonly property string audioName: routing.label(destination,true)
    readonly property string pairName: videoName+" + "+audioName
    readonly property string targetName: asset?.has_audio ? pairName : videoName
    property string mode: "free"
    readonly property bool playing: s.sourcePlaying
    property bool sideBySide: false
    property real playOrigin: 0
    readonly property bool compare: sideBySide && !narrow && s.serial > 0
    Connections {
        target: view.s
        function onSourceCursorChanged() { if (view.visible) view.cursor = view.s.sourceCursor }
    }
    readonly property real finalFrame: (asset?.frames || 1)-1
    readonly property real length: last-first+1
    readonly property bool nested: !!s.breadcrumb
    readonly property bool outside: nested && (targetFrame<s.scopeStart || targetFrame+length>s.scopeEnd)
    readonly property real afterLast: clips.length ? clips[clips.length-1].end : nested ? s.scopeStart : 0
    readonly property bool available: !!asset && s.sourceId === asset.id && s.sourceSerial > 0
    readonly property bool exact: available && s.sourceFrame === cursor
    // Même un média muet peut décaler ou couper un son déjà monté sur la piste cible.
    readonly property bool affectsAudio: !!asset?.has_audio || (visible && mode !== "free" &&
        clips.some(c => c.linked_audio && c.end > targetFrame &&
                     (mode === "ripple" || c.start < targetFrame + length)))
    readonly property bool locked: !!(s.readOnly || !pair || pair.locked_video || (affectsAudio && pair.locked_audio))
    readonly property bool conflict: visible && mode === "free" &&
        (routing.occupied(destination,targetFrame,targetFrame+length) ||
         (!!asset?.has_audio && routing.occupied(destination,targetFrame,targetFrame+length,0,true)))
    readonly property bool shortView: height < 540
    readonly property bool narrow: width < 720
    readonly property bool useKeys: visible && !app.textFocus && !targetTrack.popup.visible
    readonly property string problem: s.error ? String(s.error)
        : s.readOnly ? qsTr("Le projet est en lecture seule.")
        : !pair ? qsTr("Piste de destination absente.")
        : pair.locked_video ? qsTr("%1 est verrouillée.").arg(videoName)
        : locked ? qsTr("Cette insertion modifierait %1, qui est verrouillée.").arg(audioName)
        : outside ? qsTr("Réduisez la plage source ou déplacez l’insertion pour rester dans l’instance.")
        : !conflict ? ""
        : nested ? qsTr("Plage occupée sur %1. Choisissez un autre début ou changez de mode.").arg(targetName)
        : qsTr("Plage occupée sur %1. Choisissez un espace libre ou la fin de la piste.").arg(targetName)

    objectName: "sourceMonitor"
    parent: Overlay.overlay
    anchors.centerIn: parent
    width: Math.min(868,app.width-24)
    height: Math.min(708,app.height-24)
    modal: true
    focus: true
    padding: shortView ? 10 : 14
    background: Rectangle { radius: 5; border.color: view.t.border; color: view.t.panel }

    function defaultTarget() {
        if (nested) return app.clamp(s.frame,s.scopeStart,s.scopeEnd-1)
        return clips.length ? afterLast : s.frame
    }
    function present(item) {
        if (s.playing) app.send("pause")
        asset = item
        first = 0
        last = finalFrame
        mode = "free"
        destination = s.activeTrack
        targetFrame = defaultTarget()
        open()
        seek(0)
    }
    function seek(n) {
        cursor = app.clamp(Math.round(n),0,finalFrame)
        app.send("source", {id:asset.id, frame:cursor})
    }
    function markIn(n) {
        pause()
        first = app.clamp(Math.round(n),0,finalFrame)
        if (last < first) last = finalFrame
        if (cursor !== first) seek(first)
    }
    function markOut(n) {
        pause()
        last = app.clamp(Math.round(n),0,finalFrame)
        if (first > last) first = 0
        if (cursor !== last) seek(last)
    }
    function run(reverse) {
        if (!playing) playOrigin = cursor
        const restart = reverse ? cursor <= first || cursor > last : cursor >= last || cursor < first
        const frame = restart ? (reverse ? last : first) : cursor
        app.send("sourcePlay",{id:asset.id,first,end:last+1,frame,reverse})
    }
    function pause() { if (playing) seek(cursor) }
    function toggle() {
        if (playing) seek(playOrigin)
        else run(false)
    }
    function insert() {
        if (!insertButton.enabled) return
        pause()
        app.dialogs.insertStored("insert",{id:asset.id,start:targetFrame,sourceIn:first,duration:length,mode,track:destination},asset)
        if (s.error) return
        const pose = app.clipAt(targetFrame,destination)
        if (pose) app.selectClip(pose.id)
        app.seek(targetFrame)
        close()
    }
    onOpened: {
        if (slider.enabled) slider.forceActiveFocus(Qt.TabFocusReason)
        else playButton.forceActiveFocus(Qt.TabFocusReason)
    }
    onAboutToHide: {
        app.send("closeSource")
    }
    Shortcut { sequence: "J"; enabled: view.useKeys; autoRepeat: false; onActivated: view.run(true) }
    Shortcut { sequence: "K"; enabled: view.useKeys; autoRepeat: false; onActivated: view.pause() }
    Shortcut { sequence: "L"; enabled: view.useKeys; autoRepeat: false; onActivated: view.run(false) }
    Shortcut { sequence: "I"; enabled: view.useKeys; onActivated: view.markIn(view.cursor) }
    Shortcut { sequence: "O"; enabled: view.useKeys; onActivated: view.markOut(view.cursor) }
    Shortcut { sequence: "Left"; enabled: view.useKeys; onActivated: view.seek(view.cursor-1) }
    Shortcut { sequence: "Right"; enabled: view.useKeys; onActivated: view.seek(view.cursor+1) }
    Shortcut { sequence: "Space"; autoRepeat: false; enabled: view.useKeys; onActivated: view.toggle() }
    Shortcut { sequence: "Ctrl+Return"; autoRepeat: false; enabled: view.useKeys && insertButton.enabled; onActivated: view.insert() }

    contentItem: ColumnLayout {
        spacing: view.shortView ? 5 : 8
        // L'espace active la commande qui a reçu le focus par tabulation.
        // Sur le curseur de la source, il conserve sa fonction de lecture.
        Keys.onShortcutOverride: event => {
            if (event.key === Qt.Key_Space && !event.modifiers && view.app.activeFocusItem instanceof Tool)
                event.accepted = true
        }
        Keys.onPressed: event => {
            if ((event.key === Qt.Key_Return || event.key === Qt.Key_Enter)
                && !event.modifiers && view.app.activeFocusItem instanceof Tool) {
                event.accepted = true
                if (!event.isAutoRepeat) view.app.activeFocusItem.click()
            }
        }
        RowLayout {
            Layout.fillWidth: true
            Text { text: "Source"; color: view.t.accent; font.weight: Font.DemiBold; font.pixelSize: 15 }
            Text {
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                font.weight: Font.DemiBold
                color: view.t.text
                text: view.asset?.name || ""
                textFormat: Text.PlainText
                elide: Text.ElideMiddle
                leftPadding: 8
            }
            Text {
                Layout.maximumWidth: view.narrow ? 110 : 190
                elide: Text.ElideRight
                text: view.s.sourceAudio === "fallback" ? qsTr("Sortie audio indisponible")
                    : view.s.sourceAudio === "starting" ? qsTr("Préparation audio…")
                    : view.s.sourceAudio === "playing" ? qsTr("Audio source")
                    : view.s.sourceAudio === "silent" || !view.asset?.has_audio ? qsTr("Aperçu sans son") : "J  K  L"
                color: view.s.sourceAudio === "fallback" ? view.t.amber : view.t.muted
                font.pixelSize: 12
            }
            Tool {
                objectName: "compareSource"
                visible: !view.narrow && view.s.serial > 0
                text: qsTr("Comparer")
                hint: qsTr("Afficher le programme à côté de la source")
                active: view.sideBySide
                onClicked: view.sideBySide = !view.sideBySide
            }
            Tool { symbol: "close"; flat: true; compact: true; hint: qsTr("Fermer le moniteur source"); onClicked: view.close() }
        }
        Rectangle {
            Layout.fillWidth: true
            Layout.fillHeight: true
            color: view.t.background
            Image {
                objectName: "sourceImage"
                width: view.compare ? parent.width/2-2 : parent.width
                height: parent.height
                cache: false
                retainWhileLoading: true
                fillMode: Image.PreserveAspectFit
                source: view.visible && view.available ? "image://frames/source-" + view.s.sourceSerial : ""
                Accessible.name: qsTr("Source, image ") + view.s.sourceFrame
            }
            Image {
                anchors.right: parent.right
                width: parent.width/2-2
                height: parent.height
                visible: view.compare
                fillMode: Image.PreserveAspectFit
                cache: false
                source: visible && view.visible ? "image://frames/" + view.s.serial : ""
                Accessible.name: qsTr("Programme, image %1").arg(view.s.programFrame)
                Rectangle {
                    anchors { left: parent.left; top: parent.top; margins: 6 }
                    color: view.t.panel
                    width: programLabel.implicitWidth+16
                    height: 24
                    radius: 3
                    Text {
                        id: programLabel
                        anchors.centerIn: parent
                        text: qsTr("Programme  %1").arg(view.app.tc(view.s.programFrame))
                        color: view.t.text
                    }
                }
            }
            Text {
                visible: !view.available && !view.s.error
                text: qsTr("Chargement de l’image…")
                anchors.centerIn: parent
                color: view.t.muted
            }
            Rectangle {
                visible: view.available && !view.exact
                anchors { bottom: parent.bottom; right: parent.right; margins: 8 }
                width: waiting.implicitWidth+16
                height: 24
                color: view.t.well
                radius: 4
                Text { id: waiting; anchors.centerIn: parent; color: view.t.amber; text: qsTr("À l’écran  ") + view.s.sourceFrame + "  →  " + view.cursor }
            }
        }
        Basic.Slider {
            id: slider
            objectName: "sourceSlider"
            Layout.fillWidth: true
            Layout.preferredHeight: 24
            Accessible.name: qsTr("Image du moniteur source")
            value: view.cursor
            from: 0
            to: Math.max(1,view.finalFrame)
            enabled: view.finalFrame > 0
            stepSize: 1
            onPressedChanged: { if (pressed) view.pause() }
            onMoved: { if (Math.round(value) !== view.cursor) view.seek(value) }
            background: Rectangle {
                x: slider.leftPadding+slider.handle.width/2
                y: (slider.height-height)/2
                height: 6
                width: slider.availableWidth-slider.handle.width
                color: view.t.border
                radius: 3
                Rectangle {
                    x: view.first/slider.to*parent.width
                    width: Math.max(2,(view.last-view.first)/slider.to*parent.width)
                    height: parent.height
                    color: view.t.accent
                    radius: 3
                    Rectangle { width: 2; height: 14; anchors.verticalCenter: parent.verticalCenter; color: view.t.accent }
                    Rectangle { width: 2; height: 14; anchors.verticalCenter: parent.verticalCenter; anchors.right: parent.right; color: view.t.accent }
                }
            }
            handle: Rectangle {
                x: slider.leftPadding + slider.visualPosition*(slider.availableWidth-width)
                y: (slider.height-height)/2
                implicitWidth: 14; implicitHeight: 18; radius: 3
                color: view.t.text
                border.width: slider.visualFocus ? 2 : 1
                border.color: slider.visualFocus ? view.t.accent : view.t.ink
            }
        }
        RowLayout {
            Layout.fillWidth: true
            Tool { symbol: "previous"; flat: true; hint: qsTr("Source, image précédente   ←"); enabled: view.cursor>0; onClicked: view.seek(view.cursor-1) }
            Tool { id: playButton; symbol: view.playing ? "pause" : "play"; prominent: true; hint: qsTr("Lecture ou retour au départ   Espace"); onClicked: view.toggle() }
            Tool { symbol: "forward"; flat: true; hint: qsTr("Source, image suivante   →"); enabled: view.cursor < view.finalFrame; onClicked: view.seek(view.cursor+1) }
            Text { text: view.app.tc(view.cursor); color: view.t.accent; font.family: "monospace"; font.pixelSize: 16 }
            Text { text: "/  " + view.app.tc(view.finalFrame+1); visible: !view.narrow; color: view.t.muted; font.family: "monospace" }
            Item { Layout.fillWidth: true }
            Tool { text: qsTr("Entrée  I"); hint: qsTr("Première image source"); active: view.first === view.cursor; onClicked: view.markIn(view.cursor) }
            Tool { text: qsTr("Sortie  O"); hint: qsTr("Dernière image source incluse"); active: view.last === view.cursor; onClicked: view.markOut(view.cursor) }
            Tool {
                symbol: "undo"; hint: qsTr("Utiliser toute la source"); flat: true
                enabled: view.first !== 0 || view.last !== view.finalFrame
                onClicked: { view.pause(); view.first=0; view.last=view.finalFrame }
            }
        }
        RowLayout {
            Layout.fillWidth: true
            spacing: 6
            Text { text: qsTr("Début"); color: view.t.muted }
            ValueEditor {
                objectName: "sourceFirst"
                Layout.preferredWidth: view.narrow ? 88 : 100
                label: qsTr("Première image source"); unit: qsTr("im"); value: view.first
                minimum: 0; maximum: view.finalFrame; decimals: 0
                onEdited: v => view.markIn(v)
            }
            Text { text: qsTr("Fin incluse"); color: view.t.muted; leftPadding: 8 }
            ValueEditor {
                objectName: "sourceLast"
                Layout.preferredWidth: view.narrow ? 88 : 100
                label: qsTr("Dernière image source"); unit: qsTr("im"); value: view.last
                minimum: 0; maximum: view.finalFrame; decimals: 0
                onEdited: v => view.markOut(v)
            }
            Item { Layout.fillWidth: true }
            Text { text: qsTr("Destination"); color: view.t.muted }
            Basic.ComboBox {
                id: targetTrack
                objectName: "sourceTrack"
                Layout.preferredWidth: view.narrow ? 66 : 74
                implicitHeight: 30
                enabled: view.s.tracks.length > 0
                model: view.s.tracks.map(t => view.routing.label(t.id))
                currentIndex: view.s.tracks.findIndex(t => t.id===view.destination)
                Accessible.name: qsTr("Piste de destination")
                onActivated: i => {
                    view.destination=view.s.tracks[i].id
                    if (!view.nested) view.targetFrame=view.defaultTarget()
                }
            }
            ValueEditor {
                objectName: "sourceDestination"
                Layout.preferredWidth: view.narrow ? 88 : 100
                label: qsTr("Début dans la séquence"); unit: qsTr("im"); value: view.targetFrame
                minimum: view.nested ? view.s.scopeStart : 0
                maximum: view.nested ? view.s.scopeEnd-1 : 1e10
                decimals: 0
                onEdited: v => view.targetFrame = Math.round(v)
            }
        }
        RowLayout {
            Layout.fillWidth: true
            Text { text: "Mode"; color: view.t.muted }
            Repeater {
                model: [["free",qsTr("Libre")],["ripple",qsTr("Décaler")],["overwrite",qsTr("Écraser")]]
                Tool {
                    required property var modelData
                    objectName: "insert_" + modelData[0]
                    text: modelData[1]
                    compact: true
                    flat: true
                    active: view.mode === modelData[0]
                    danger: view.mode === "overwrite" && active
                    onClicked: view.mode = modelData[0]
                }
            }
            Item { Layout.fillWidth: true }
            Tool {
                text: qsTr("Au curseur"); compact: true; active: view.targetFrame === view.s.frame
                enabled: !view.nested || (view.s.frame >= view.s.scopeStart && view.s.frame < view.s.scopeEnd)
                onClicked: view.targetFrame = view.s.frame
            }
            Tool {
                text: qsTr("À la fin"); compact: true; active: view.targetFrame === view.afterLast
                enabled: !view.nested || view.afterLast < view.s.scopeEnd
                onClicked: view.targetFrame = view.afterLast
            }
        }
        RowLayout {
            Layout.fillWidth: true
            Layout.preferredHeight: 34
            Glyph {
                visible: !!view.problem
                symbol: view.locked ? "lock" : "alert"
                ink: view.s.error ? view.t.danger : view.t.amber
            }
            Text {
                objectName: "sourceHint"
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                text: view.problem || (view.mode === "free" ? qsTr("Insère dans un espace libre sur %1. Les autres pistes restent en place.").arg(view.targetName)
                    : view.mode === "ripple" ? qsTr("Décale %1 et son audio de %2 images. Les autres pistes restent en place.").arg(view.videoName).arg(view.length)
                    : qsTr("Remplace la plage sur %1 et son audio lié. Les autres pistes restent en place.").arg(view.videoName))
                textFormat: Text.PlainText
                color: view.s.error ? view.t.danger : view.problem || view.mode === "overwrite" ? view.t.amber : view.t.muted
                wrapMode: Text.Wrap
                maximumLineCount: 2
                elide: Text.ElideRight
                font.pixelSize: 12
            }
        }
        RowLayout {
            Layout.fillWidth: true
            Text {
                text: view.length + (view.length > 1 ? qsTr(" images") : qsTr(" image"))
                font.weight: Font.DemiBold
                color: view.t.text
            }
            Text {
                Layout.leftMargin: 8
                text: view.app.tc(view.targetFrame) + "  →  " + view.app.tc(view.targetFrame+view.length-1)
                font.family: "monospace"
                font.pixelSize: 12
                color: view.outside ? view.t.amber : view.t.muted
            }
            Item { Layout.fillWidth: true }
            Tool { text: qsTr("Annuler"); flat: true; onClicked: view.close() }
            Tool {
                id: insertButton
                objectName: "sourceInsert"
                enabled: !view.locked && !view.outside && !view.conflict && view.available
                prominent: true
                symbol: "add"
                text: qsTr("Insérer %1").arg(view.targetName)
                hint: qsTr("Insérer la plage sur %1   Ctrl+Entrée").arg(view.targetName)
                onClicked: view.insert()
            }
        }
    }
}
