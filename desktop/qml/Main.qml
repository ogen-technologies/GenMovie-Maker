pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtCore
import GenMovie 1.0
import "Timecode.js" as Timecode

ApplicationWindow {
    id: win
    flags: Qt.Window | Qt.FramelessWindowHint
    visible: true
    width: Math.max(minimumWidth, Math.min(1540, Screen.width - 80))
    height: Math.max(minimumHeight, Math.min(980, Screen.height - 100))
    minimumWidth: 680
    minimumHeight: 450
    title: s.name + (s.dirty ? " *" : "") + " — GenMovie Maker"
    color: win.theme.background
    font.family: "Ubuntu"
    font.pixelSize: 13
    palette.window: win.theme.panel
    palette.windowText: win.theme.text
    palette.text: win.theme.text
    palette.button: win.theme.surface
    palette.buttonText: win.theme.text
    palette.base: win.theme.well
    palette.alternateBase: win.theme.raised
    palette.highlight: win.theme.selection
    palette.highlightedText: win.theme.accent
    palette.placeholderText: win.theme.muted
    palette.toolTipBase: win.theme.surface
    palette.toolTipText: win.theme.text

    readonly property Tokens theme: Tokens {}
    Studio {
        id: studio
        // Sortir du rappel Rust avant de réinterroger le contrôleur.
        onPreviewReady: Qt.callLater(win.collectPreview)
    }
    readonly property LibraryCatalog libraryData: LibraryCatalog {
        specs: JSON.parse(studio.dispatch("libraryCatalog","{}"))
    }
    readonly property alias creative: creativeLibrary
    readonly property QtObject state: QtObject {
        id: s
        property string name: ""
        property double revision: 0
        property bool dirty: false
        property bool readOnly: false
        property bool canUndo: false
        property bool canRedo: false
        property var locked: [false, false, false]
        property real frame: 0
        property bool playing: false
        property bool looping: false
        property bool rangePlaying: false
        property real serial: 0
        property double scrubToken: 0
        property double previewEpoch: 0
        property double previewRequest: 0
        property double previewMs: 0
        property string previewIntent: "exact"
        property string programIntent: ""
        property double programFrame: 0
        property int scopeMode: 0
        property real scopeSerial:0
        property real scopeFrame:0
        property bool sourcePlaying: false
        property real sourceCursor: 0
        property string sourceAudio: "idle"
        property real sourceSerial: 0
        property real sourceFrame: 0
        property real sourceId: 0
        property real y: 0
        property double session: 0
        property bool migration: false
        property var bounds: []
        property var trajectory: []
        property var values: ({})
        property var velocities: ({})
        property bool gesturing: false
        property var previewCurves: null
        property double selectedTitle: 0
        property double selectedClip: 0
        property var status: null
        property bool usingProxy: false
        property var error: false
        property var renders: []
        property var preflight: null
        property string errorCode: ""
        property real progress: -1
        property var mixWeight: null
        property var programSurface: ({ serial: 0, weight: null })
        property int copiedEffects: 0
        property double clipboardToken: 0
        property var offlineId: null
        property bool opening: false
        property var review: null
        property var speedXY: null
        property var busy: false
        property bool saving: false
        property string job: ""
        property var path: ""
        property var format: ({width: 1920, height: 1080, frames: 200, fps: [25,1], audio_hz: 48000})
        property var outputFormat: null
        property var variants: []
        property var variant: null
        property var framing: ({x:0.5,y:0.5,zoom:1})
        property double originalSerial: 0
        property var assets: []
        property var clips: []
        property var audioOnly: []
        property double scopeStart: 0
        property double scopeEnd: 0
        property double activeTrack: 1
        property int maxTracks: 8
        property var tracks: [{id:1,hidden:false,muted:false,solo:false,gain:1,locked_video:false,locked_audio:false}]
        property var titles: []
        property var relations: []
        property var thumbs: ({})
        property var proxies: ({})
        property var waveforms: ({})
        property var instances: []
        property string breadcrumb: ""
        property var localFrame: 0
    }
    readonly property SessionNotice notices: SessionNotice {}
    readonly property TrackController routing: TrackController { app: win }
    readonly property MotionController motion: MotionController { app: win }
    readonly property alias dialogs: dialogs
    readonly property alias compositions: compositions
    readonly property var titleItem: s.titles.find(t => t.id === s.selectedTitle) || null
    readonly property var clipItem: s.clips.find(c => c.id === s.selectedClip) || null
    readonly property var underHead: clipAt(s.frame)
    readonly property bool inTitle: !!titleItem && titleItem.start <= s.frame && s.frame < titleItem.end
    readonly property var titleKeys: titleItem?.curves?.y || titleItem?.keys || []
    readonly property bool titleEditable: !!titleItem && !s.readOnly && !s.locked[2]
    readonly property bool avEditable: routing.writable(clipItem)
    readonly property bool canCut: !!underHead && underHead.start < s.frame && routing.writable(underHead)
    readonly property var outputFormat: s.outputFormat?.width ? s.outputFormat : s.variant || s.format
    readonly property real fps: s.format.fps[0] / s.format.fps[1]
    readonly property real duration: s.format.frames
    readonly property bool textFocus: activeFocusItem instanceof TextInput || activeFocusItem instanceof TextEdit
    readonly property bool shortcutsAvailable: !creativeLibrary.visible && !clipBrowser.visible && !dialogs.modalActive && !studioHeader.menuOpen && !compositions.visible
        && !bin.contextOpen && !timeline.contextOpen && !inspector.menuOpen && !rangeEditor.visible
    readonly property bool compact: width < 1220 || height < 780
    readonly property bool verySmall: width < 990
    readonly property bool shortView: height < 650
    readonly property bool autoHideInspector: width < 775
    readonly property int layoutIndex: settings.workspace
    property bool clipMode: false
    property bool selectionArmed: false
    onClipModeChanged: { if (motion.editing) abortGesture() }
    onActiveChanged: { if (!active && motion) abortGesture() }
    property bool guide: false
    property bool fullMonitor: false
    property bool snap: true
    property bool blade: false
    property bool showGraph: true
    // Le repli imposé par la largeur reste temporaire, y compris si l'on
    // change de disposition ou ferme la fenêtre sur un petit écran.
    property bool preferBin: true
    property bool preferInspector: true
    property string compactPanel: ""
    readonly property bool showBin: verySmall ? compactPanel === "bin" : preferBin
    readonly property bool showInspector: verySmall
        ? (compactPanel ? compactPanel === "inspector" : !autoHideInspector && preferInspector)
        : preferInspector
    property int binWidth: 0
    property int inspectorWidth: 0
    property int timelineHeight: 0
    readonly property WorkRange workRange: WorkRange { app: win }
    readonly property real rangeIn: workRange.first
    readonly property real rangeEnd: workRange.end
    readonly property bool rangeSet: workRange.active
    property bool closeApproved: false
    signal abortGesture()

    readonly property string currentLanguage: studioLanguage
    Settings {
        id: preferences
        category: "Studio"
        property string language: "auto"
    }
    function setLanguage(code) {
        preferences.language = code
        preferences.sync()
        dialogs.details(qsTr("La langue changera au prochain démarrage."))
    }
    Settings {
        id: settings
        category: "Dispositions"
        property int workspace: 0
        property var sizes: ({})
    }
    function rememberLayout() {
        const all = Object.assign({}, settings.sizes)
        all[layoutIndex] = {left: binWidth, right: inspectorWidth, bottom: timelineHeight,
                            bin: preferBin, inspector: preferInspector, graph: showGraph}
        settings.sizes = all
    }
    function loadLayout(index, reset = false) {
        const saved = reset ? null : settings.sizes[index]
        binWidth = saved ? saved.left : 0
        inspectorWidth = saved ? saved.right : 0
        timelineHeight = saved ? saved.bottom : 0
        preferBin = saved ? saved.bin : index !== 2
        preferInspector = saved ? saved.inspector : true
        compactPanel = ""
        showGraph = saved ? saved.graph : index !== 1
        if (reset) rememberLayout()
    }
    onVerySmallChanged: compactPanel = ""
    function changeLayout(index) {
        if (index === layoutIndex) { fullMonitor = false; return }
        abortGesture()
        rememberLayout()
        settings.workspace = index
        loadLayout(index)
        fullMonitor = false
    }
    function toggleGraph() {
        if (!timeline.hasCurves) return
        abortGesture()
        showGraph = !showGraph
    }
    function toggleBin() {
        fullMonitor = false
        if (verySmall) compactPanel = showBin ? "" : "bin"
        else preferBin = !preferBin
    }
    function searchBin() {
        fullMonitor = false
        if (!showBin || s.scopeMode !== 0) setScope(0)
        Qt.callLater(() => bin.searchMedia())
    }
    function toggleInspector() {
        fullMonitor = false
        if (verySmall) compactPanel = showInspector ? "none" : "inspector"
        else preferInspector = !preferInspector
    }
    function revealInspector() {
        fullMonitor = false
        if (verySmall) compactPanel = "inspector"
        else preferInspector = true
    }
    function clamp(v, lo, hi) { return Math.min(hi, Math.max(lo, v)) }
    // Les infobulles Qt interprètent les balises des chemins et des noms.
    function plainHint(value) {
        return "<span>" + String(value).replace(/&/g, "&amp;").replace(/</g, "&lt;")
                            .replace(/\n/g, "<br>") + "</span>"
    }
    property bool dropFrame: false
    function tc(frame) { return Timecode.format(frame, s.format.fps, dropFrame && Timecode.supportsDropFrame(s.format.fps)) }
    function frameNumber(value) {
        const input = value.trim()
        if (/^\d+$/.test(input)) return Number(input)
        return Timecode.parse(input, s.format.fps, dropFrame && Timecode.supportsDropFrame(s.format.fps))
    }
    function asset(id) { return s.assets.find(a => a.id === id) || null }
    // Chaque paire V/A est triée indépendamment, borne de fin exclue.
    function firstClipAfter(frame, clips = routing.clips) {
        let lo=0, hi=clips.length
        while (lo<hi) {
            const mid=Math.floor((lo+hi)/2)
            if (clips[mid].end<=frame) lo=mid+1
            else hi=mid
        }
        return lo
    }
    function clipAt(frame, trackId = s.activeTrack) {
        const clips=routing.row(trackId)
        const c=clips[firstClipAfter(frame,clips)]
        return c && c.start<=frame ? c : null
    }
    function setScope(mode) {
        fullMonitor=false
        if (verySmall) compactPanel = "bin"
        else preferBin = true
        send("scope",{mode})
    }
    function cycleFocus(step) {
        const zones=[studioHeader,bin,scopes,monitor,inspector,timeline].filter(item => item.visible)
        let node=activeFocusItem
        while (node && !zones.includes(node)) node=node.parent
        const at=zones.indexOf(node)
        const next=(at<0 ? (step>0 ? 0 : zones.length-1) : (at+step+zones.length)%zones.length)
        zones[next].forceActiveFocus(step>0 ? Qt.TabFocusReason : Qt.BacktabFocusReason)
    }
    function thumbnail(id) {
        const serial = s.thumbs && s.thumbs[id]
        return serial ? "image://frames/asset-" + id + "-" + serial : ""
    }
    function merge(raw) {
        if (!raw || raw === "{}") return
        const delta = JSON.parse(raw)
        const replaced = "session" in delta && delta.session !== s.session
        const migrate = delta.migration && (!s.migration || replaced)
        for (const key of Object.keys(delta)) {
            if (key in s && s[key] !== delta[key]) s[key] = delta[key]
        }
        if (replaced || delta.invalidatedWaves || delta.waveUpdate) {
            // Les formes d’onde déjà reçues restent locales. Aucun renvoi
            // des centaines de colonnes des autres sources lors d’un ajout.
            const waves = replaced ? {} : Object.assign({},s.waveforms)
            for (const id of delta.invalidatedWaves || []) delete waves[id]
            if (delta.waveUpdate) waves[delta.waveUpdate.id] = delta.waveUpdate.peaks
            s.waveforms = waves
        }
        if (replaced) {
            if (!Timecode.supportsDropFrame(s.format.fps)) dropFrame = false
            motion.reset()
            clipMode = s.tracks.length>1 || (!titleItem && !!clipItem)
            dialogs.pendingIndex = null
        }
        if (replaced || delta.format) workRange.reconcile(replaced)
        if (migrate) Qt.callLater(dialogs.offerMigration)
        if (delta.fileResult) dialogs.fileFinished(delta.fileResult)
        if (delta.formatOffer) dialogs.offerCurrentFormat(delta.formatOffer)
        if (delta.indexInfo) dialogs.showIndex(delta.indexInfo)
    }
    function send(action, payload = {}) {
        if (motion.editing && !["previewGesture","cancelGesture","commitGesture","accelerate","visibleAssets"].includes(action)) abortGesture()
        merge(studio.dispatch(action, JSON.stringify(payload)))
    }
    function fitTimeline() { timeline.fit() }
    function activateProject(action, payload = {}) {
        send(action, payload)
        if (!s.error && !s.saving && !s.opening) {
            clipMode = s.tracks.length>1 || !titleItem
            timeline.fit()
        }
    }
    function selectTitle(id) {
        if (s.selectedTitle !== id) send("selectTitle", {id})
        if (s.selectedTitle !== id) return
        clipMode = false
        motion.clearSelection()
        selectionArmed = true
    }
    function selectClip(id) {
        if (s.selectedClip !== id) send("selectClip", {id})
        if (s.selectedClip !== id) return
        clipMode = true
        motion.clearSelection()
        selectionArmed = true
    }
    function openInstance(id) {
        send("openInstance", {id})
        if (!s.error) {
            motion.clearSelection()
            clipMode = !!clipItem && !titleItem
            if (!autoHideInspector) revealInspector()
            showGraph = !s.clips.length
        }
    }
    function nestTitle() {
        if (!titleEditable) return
        const before = s.instances.map(i => i.id)
        send("nest", {ids:[titleItem.id]})
        if (!s.error) {
            const created = s.instances.find(i => !before.includes(i.id))
            if (created) openInstance(created.id)
        }
    }
    function addShape(kind) {
        const label = kind === "null" ? qsTr("Objet nul") : kind === "rectangle" ? qsTr("Rectangle") : kind === "ellipse" ? qsTr("Ellipse") : qsTr("Tracé de Bézier")
        send("addShape", {kind, text:label})
        if (!s.error) {
            clipMode = false
            selectionArmed = true
            revealInspector()
        }
    }
    function addTitle() {
        send("addTitle", {text: qsTr("Nouveau titre")})
        if (!s.error) {
            clipMode = false
            revealInspector()
            Qt.callLater(() => inspector.editTitle())
        }
    }
    function setY(value) {
        if (titleEditable && inTitle) send("editProperty", {id:titleItem.id, property:"y", op:"set", frame:s.frame, value})
    }
    function setMode(mode) {
        if (!titleEditable || titleKeys.length < 2) return
        const end = titleKeys.findIndex(k => k.at > s.frame)
        const segment = titleKeys[end < 0 ? titleKeys.length-2 : Math.max(0,end-1)]
        if (segment.at >= titleItem.start && segment.at < titleItem.end)
            send("editProperty", {id:titleItem.id, property:"y", op:"mode", ids:[segment.id], mode})
    }
    function seek(frame) { send("seek", {frame:clamp(Math.round(frame), 0, duration - 1)}) }
    function clearRange() { workRange.clear() }
    function markIn() { workRange.markIn() }
    function markOut() { workRange.markOut() }
    function editRange() {
        if (rangeEditor.visible || dialogs.modalActive) return
        abortGesture()
        if (s.playing) send("pause")
        rangeEditor.present()
    }
    function playRange(looping) {
        if (!rangeSet) return
        send("playRange", {start:rangeIn, end:rangeEnd, looping,
                           baseSession:s.session, baseRevision:s.revision})
    }
    function fitRange() {
        if (!rangeSet) return
        fullMonitor = false
        timeline.fitRange()
    }
    function removeSelection() {
        const target = clipMode ? clipItem : titleItem
        if (target && (clipMode ? avEditable : titleEditable))
            send("remove", {id:target.id, ripple:false})
    }
    onAbortGesture: motion.finish(false)
    function abortInteraction() {
        const hadGesture = motion.editing || timeline.dragging
        abortGesture()
        if (hadGesture) return
        if (motion.selected.length) { motion.clearSelection(); return }
        selectionArmed = false
        if (fullMonitor) fullMonitor = false
        blade = false
        compactPanel = ""
    }
    function start() {
        loadLayout(settings.workspace)
        merge(studio.poll())
    }
    Component.onCompleted: start()
    onClosing: event => {
        abortGesture()
        if (!closeApproved && (dialogs.modalActive || rangeEditor.visible || s.saving)) {
            event.accepted = false
            return
        }
        if (!closeApproved && (s.dirty || s.progress >= 0 || s.busy)) {
            event.accepted = false
            dialogs.confirmChange("close")
        } else rememberLayout()
    }
    function collectPreview() {
        if (!s.playing && s.previewRequest !== s.serial) merge(studio.poll())
    }
    Timer { interval: 16; repeat: true; running: true; onTriggered: win.merge(studio.poll()) }
    function showClips() { clipBrowser.open() }
    CreativeLibrary {
        id: creativeLibrary
        app: win
        onApplied: isMotion => {
            win.revealInspector()
            inspector.revealLibraryEdit(isMotion)
        }
    }
    ClipBrowser { id: clipBrowser; app: win }
    RangeEditor { id: rangeEditor; app: win }
    ProjectDialogs { id: dialogs; app: win }
    Compositions { id: compositions; app: win }

    CommandPalette {
        id: commands
        app: win
        tracks: timeline
        available: win.shortcutsAvailable
    }
    StudioHeader {
        id: studioHeader
        ZoneFocus {}
        Accessible.name: qsTr("Projet et transport")
        width: parent.width
        app: win
        commands: commands
    }
    WindowEdges {
        anchors.fill: parent
        app: win
        enabled: win.visibility === Window.Windowed && win.shortcutsAvailable && !commands.opened
        z: 110
    }

    component Divider: Rectangle {
        id: divider
        required property int side
        objectName: "divider" + side
        property real initial
        property real startPos
        color: handle.containsMouse || activeFocus ? win.theme.selection : win.theme.background
        activeFocusOnTab: true
        Accessible.role: Accessible.Splitter
        Accessible.name: side === 0 ? qsTr("Largeur du chutier") : side === 1 ? qsTr("Largeur de l’inspecteur") : qsTr("Hauteur des pistes")
        function size() { return side === 0 ? bin.width : side === 1 ? inspector.width : timeline.height }
        function resize(value) {
            if (side === 0) win.binWidth = value
            else if (side === 1) win.inspectorWidth = value
            else win.timelineHeight = value
        }
        Keys.onShortcutOverride: event => {
            if (event.modifiers === Qt.NoModifier && (side < 2
                    ? event.key === Qt.Key_Left || event.key === Qt.Key_Right
                    : event.key === Qt.Key_Up || event.key === Qt.Key_Down)) event.accepted = true
        }
        Keys.onLeftPressed: { if (side < 2) resize(size() + (side === 0 ? -8 : 8)) }
        Keys.onRightPressed: { if (side < 2) resize(size() + (side === 0 ? 8 : -8)) }
        Keys.onUpPressed: { if (side === 2) resize(size()+8) }
        Keys.onDownPressed: { if (side === 2) resize(size()-8) }
        MouseArea {
            id: handle
            anchors.fill: parent
            hoverEnabled: true
            cursorShape: divider.side === 2 ? Qt.SplitVCursor : Qt.SplitHCursor
            function coordinate(mouse) {
                const pt = mapToItem(win.contentItem, mouse.x,mouse.y)
                return divider.side === 2 ? pt.y : pt.x
            }
            onPressed: mouse => {
                divider.forceActiveFocus()
                divider.initial = divider.size()
                divider.startPos = coordinate(mouse)
            }
            onPositionChanged: mouse => {
                if (pressed) divider.resize(Math.round(divider.initial + (coordinate(mouse)-divider.startPos)*(divider.side ? -1 : 1)))
            }
            onDoubleClicked: divider.resize(0)
        }
    }
    Item {
        id: workspace
        anchors { left: parent.left; right: parent.right; top: studioHeader.bottom; bottom: footerBar.top; margins: 5 }
        readonly property real above: win.fullMonitor ? height : timeline.y-5
        readonly property int leftSpace: (bin.visible || scopes.visible) ? bin.width+5 : 0
        readonly property int rightSpace: inspector.visible ? inspector.width+5 : 0
        Monitor {
            id: monitor
            ZoneFocus {}
            Accessible.name: qsTr("Moniteur programme")
            app: win
            x: workspace.leftSpace
            width: parent.width - workspace.leftSpace - workspace.rightSpace
            height: workspace.above
        }
        MediaBin {
            id: bin
            ZoneFocus {}
            Accessible.name: qsTr("Chutier")
            app: win
            visible: !win.fullMonitor && win.showBin && s.scopeMode === 0
            width: win.clamp(win.binWidth || (win.compact ? 212 : win.layoutIndex === 1 ? 264 : 236), 190, Math.max(238, parent.width * 0.30))
            height: workspace.above
        }
        Scopes {
            id: scopes
            app: win
            ZoneFocus {}
            Accessible.name: qsTr("Instruments")
            width: bin.width
            height: bin.height
            visible: !win.fullMonitor && win.showBin && s.scopeMode !== 0
        }
        Divider { side: 0; x: bin.width; width: 5; height: bin.height; visible: bin.visible || scopes.visible }
        Inspector {
            id: inspector
            ZoneFocus {}
            Accessible.name: qsTr("Inspecteur")
            app: win
            visible: !win.fullMonitor && win.showInspector
            anchors.right: parent.right
            width: win.clamp(win.inspectorWidth || (win.compact ? 260 : win.layoutIndex === 2 ? 318 : 288), 250, Math.max(300, parent.width*0.35))
            height: workspace.above
        }
        Divider { side: 1; x: inspector.x-width; width: 5; height: inspector.height; visible: inspector.visible }
        Divider { side: 2; y: timeline.y-5; width: parent.width; height: 5; visible: timeline.visible }
        Timeline {
            id: timeline
            onSpeedRequested: inspector.editSpeed()
            ZoneFocus {}
            objectName: "timeline"
            app: win
            visible: !win.fullMonitor
            anchors.bottom: parent.bottom
            width: parent.width
            height: win.clamp(win.timelineHeight || Math.round(parent.height * [0.37,0.44,0.46][win.layoutIndex]),
                              win.shortView ? 154 : 224, Math.max(154, parent.height - (win.shortView ? 154 : 230)))
        }
    }

    component ZoneFocus: Rectangle {
        anchors.fill: parent
        visible: parent.activeFocus
        border.color: win.theme.accent
        border.width: 2
        color: "transparent"
        z: 100
    }
    Rectangle {
        id: footerBar
        height: win.compact ? 26 : 30
        width: parent.width
        anchors.bottom: parent.bottom
        color: win.theme.background
        RowLayout {
            anchors.fill: parent
            anchors.leftMargin: 12
            anchors.rightMargin: 10
            spacing: 8
            Glyph {
                symbol: s.error ? "alert" : s.busy || s.progress >= 0 ? "loop" : "check"
                ink: s.error ? win.theme.danger : win.theme.success
                implicitWidth: 16
            }
            Text {
                id: notice
                objectName: "status"
                Layout.fillWidth: true
                text: typeof s.error === "string" && s.error.length ? win.notices.failure(s.errorCode,s.error)
                    : s.opening ? qsTr("Ouverture du projet…")
                    : s.saving ? qsTr("Écriture du projet…")
                    : s.previewIntent === "exact" && s.previewRequest > 0 && s.serial !== s.previewRequest
                      ? qsTr("Chargement de l’original…")
                      : (win.notices.display(s.status, s.rangePlaying, s.looping) || qsTr("Prêt")) + (s.usingProxy ? " · Proxy" : "")
                textFormat: Text.PlainText
                font.pixelSize: 12
                color: s.error ? win.theme.danger : win.theme.muted
                elide: Text.ElideRight
                MouseArea {
                    anchors.fill: parent
                    hoverEnabled: true
                    ToolTip.visible: containsMouse && notice.truncated
                    ToolTip.text: win.plainHint(notice.text)
                    onClicked: dialogs.details(notice.text)
                }
            }
            Rectangle {
                visible: s.progress >= 0
                implicitWidth: 120
                implicitHeight: 4
                color: win.theme.surface
                Rectangle { color: win.theme.accent; height: parent.height; width: parent.width * win.clamp(s.progress,0,1) }
            }
            Tool {
                visible: s.progress >= 0
                text: qsTr("Annuler le rendu")
                compact: true
                flat: true
                danger: true
                onClicked: win.send("cancelExport")
            }
            Tool {
                visible: !!s.job && s.job !== "captions"
                text: s.job === "index" ? qsTr("Annuler l’indexation") : s.job === "proxy" ? qsTr("Annuler le proxy") : s.job === "portable" ? qsTr("Annuler la copie") : qsTr("Annuler l’import")
                compact: true
                flat: true
                danger: true
                onClicked: dialogs.cancelJob()
            }
            Tool { visible: s.migration; compact: true; text: qsTr("Migrer une copie…"); tint: win.theme.amber; onClicked: dialogs.offerMigration() }
            Text { text: s.localFrame == null ? qsTr("Hors instance") : qsTr("Local  ") + win.tc(s.localFrame); color: win.theme.violet; font.pixelSize: 12; visible: win.verySmall && !!s.breadcrumb }
            Text { text: qsTr("Rév. ") + s.revision; color: win.theme.muted; font.pixelSize: 12; visible: !win.verySmall }
            Text { text: "  ·  SDR Rec.709  ·  48 kHz"; color: win.theme.muted; font.pixelSize: 12; visible: !win.verySmall && s.progress < 0 }
            Tool { flat: true; compact: true; visible: win.width < 1180 && !win.verySmall; symbol: "search"; text: qsTr("Commandes  Ctrl+P"); hint: qsTr("Rechercher une commande"); onClicked: commands.open() }
            Tool { flat: true; compact: true; symbol: "help"; hint: qsTr("Raccourcis clavier   F1"); onClicked: dialogs.showHelp() }
        }
    }
}
