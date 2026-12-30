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
    readonly property var active: s.variant
    readonly property var keys: visible ? active?.keys || [] : []
    readonly property var currentKey: keys.find(k => k.frame===s.frame)
    readonly property var previousKeys: keys.filter(k => k.frame<s.frame)
    readonly property var nextKey: keys.find(k => k.frame>s.frame && k.frame<app.duration)
    readonly property bool compact: width<790 || height<530
    readonly property bool editable: !!active && !creating && !deletion && !s.readOnly && !s.playing
    readonly property bool canKey: editable && (!!currentKey || keys.length<4096)
    readonly property bool useKeys: visible && !app.textFocus && !selector.popup.visible && !settings.menuOpen
    readonly property bool idle: useKeys && !draft && !deletion && !s.scrubToken
    readonly property var targets: [{id:0,width:s.format.width,height:s.format.height}].concat(s.variants)
    readonly property int index: targets.findIndex(v => v.id===(active?.id || 0))
    readonly property var matching: s.variants.find(v => v.width===targetWidth && v.height===targetHeight)
    readonly property bool validSize: targetWidth%2===0 && targetHeight%2===0 && targetWidth>=2 &&
        targetHeight>=2 && targetWidth<=8192 && targetHeight<=8192 && targetWidth*targetHeight<=16777216
    readonly property bool canCreate: validSize && !s.readOnly && (!!matching || s.variants.length<8)
    readonly property var centered: ({x:0.5,y:0.5,zoom:1})
    readonly property var pose: draft || (active && !creating && s.framing ? s.framing : centered)
    readonly property real ratio: creating ? targetWidth/targetHeight : app.outputFormat.width/app.outputFormat.height
    readonly property bool canMoveX: pose.zoom>1 || ratio<s.format.width/s.format.height
    readonly property bool canMoveY: pose.zoom>1 || ratio>s.format.width/s.format.height
    property int targetWidth: 1080
    property int targetHeight: 1920
    property bool creating: false
    property var deletion: null
    property var draft: null
    property var stamp: null
    signal cancelEdit()

    objectName: "variantDialog"
    parent: Overlay.overlay
    anchors.centerIn: parent
    width: Math.min(1040,app.width-24)
    height: Math.min(658,app.height-24)
    modal: true
    focus: true
    padding: compact ? 10 : 16
    closePolicy: Popup.NoAutoClose
    background: Rectangle { radius: 6; color: view.t.panel; border.color: view.t.border }

    function sizeText(v) { return v.width+" × "+v.height }
    function target(w,h) { targetWidth=w; targetHeight=h }
    function createPage() {
        if (s.readOnly) return
        deletion=null
        const options=[[1080,1920],[1080,1080],[1920,1080],[1080,1350]]
        const candidate=options.find(p => !targets.some(o => o.width===p[0] && o.height===p[1])) || options[0]
        target(candidate[0],candidate[1])
        creating=true
    }
    function select(w,h) {
        if (draft || s.readOnly || deletion) return
        if (!w && !active) { creating=false; return }
        if (!w) app.dialogs.showOriginal()
        else if (!active || active.width!==w || active.height!==h)
            app.send("selectVariant",{width:w,height:h})
        if (!s.error) creating=false
    }
    function create() { if (creating && canCreate) select(targetWidth,targetHeight) }
    function capture() {
        return {id:active?.id,frame:s.frame,baseSession:s.session,baseRevision:s.revision}
    }
    function current(context) {
        return context && context.id===active?.id && context.baseSession===s.session &&
            context.baseRevision===s.revision && context.frame===s.frame
    }
    function confirmRemoval() {
        if (editable && !draft) {
            deletion=capture()
            Qt.callLater(settings.focusCancel)
        }
    }
    function remove() {
        const captured=deletion
        deletion=null
        if (!s.readOnly && current(captured))
            app.send("deleteVariant",{baseSession:captured.baseSession,baseRevision:captured.baseRevision})
    }
    // Un geste déplace uniquement le cadre sur l’image source. Seul le
    // relâchement valide la pose et produit une opération annulable.
    function begin() {
        if (!canKey || draft) return false
        stamp=capture()
        draft=Object.assign({},s.framing)
        return true
    }
    function update(values) {
        if (!draft || !current(stamp)) return
        const p=Object.assign({},draft,values)
        draft={x:app.clamp(p.x,0,1),y:app.clamp(p.y,0,1),zoom:app.clamp(p.zoom,1,4)}
    }
    function finish(apply) {
        const proposed=draft
        const valid=current(stamp)
        draft=null
        stamp=null
        if (!apply || !valid || !proposed || !canKey) return
        const old=s.framing
        if (old.x!==proposed.x || old.y!==proposed.y || old.zoom!==proposed.zoom)
            app.send("setFraming",Object.assign({frame:s.frame},proposed))
    }
    function change(values) {
        if (begin()) { update(values); finish(true) }
    }
    function toggleKey() {
        if (!canKey || draft) return
        if (currentKey) app.send("clearFraming",{frame:s.frame})
        else app.send("setFraming",Object.assign({frame:s.frame},s.framing))
    }
    function seek(n) {
        if (!draft && !deletion && n!==s.frame) app.seek(n)
    }
    function history(action) {
        if (draft || deletion || s.readOnly) return
        creating=false
        app.send(action)
    }
    function cancelStep() {
        if (s.scrubToken) transport.cancelScrub()
        else if (draft) { finish(false); cancelEdit() }
        else if (deletion) deletion=null
        else if (creating && (active || s.variants.length)) creating=false
        else close()
    }
    onAboutToShow: {
        app.abortGesture()
        if (s.playing) app.send("pause")
        creating=false
        deletion=null
        if (!active && !s.variants.length) createPage()
        app.send("variantPreview",{enabled:true})
    }
    onOpened: {
        if (creating) settings.focusCreate()
        else selector.forceActiveFocus(Qt.TabFocusReason)
    }
    onAboutToHide: {
        transport.cancelScrub()
        finish(false)
        cancelEdit()
        app.send("variantPreview",{enabled:false})
    }
    Connections {
        target: view.app
        function onActiveChanged() {
            if (view.visible && !view.app.active) transport.cancelScrub()
            if (view.visible && !view.app.active && view.draft) {
                view.finish(false)
                view.cancelEdit()
            }
        }
    }
    Shortcut { sequence: "Escape"; enabled: view.useKeys; onActivated: view.cancelStep() }
    Shortcut { sequence: "Ctrl+Z"; enabled: view.idle && view.s.canUndo; onActivated: view.history("undo") }
    Shortcut { sequence: "Ctrl+Shift+Z"; enabled: view.idle && view.s.canRedo; onActivated: view.history("redo") }

    contentItem: ColumnLayout {
        spacing: view.compact ? 6 : 10
        RowLayout {
            Layout.fillWidth: true
            Text {
                Layout.fillWidth: true
                text: qsTr("Variantes de sortie")
                font.pixelSize: view.compact ? 15 : 17
                font.weight: Font.DemiBold
                color: view.t.text
                elide: Text.ElideRight
            }
            Tool { symbol: "undo"; compact: true; flat: true; hint: qsTr("Annuler   Ctrl+Z"); enabled: !view.draft && !view.deletion && view.s.canUndo && !view.s.readOnly; onClicked: view.history("undo") }
            Tool { symbol: "redo"; compact: true; flat: true; hint: qsTr("Rétablir   Ctrl+Maj+Z"); enabled: !view.draft && !view.deletion && view.s.canRedo && !view.s.readOnly; onClicked: view.history("redo") }
            Tool {
                objectName: "variantClose"
                text: qsTr("Fermer")
                compact: view.compact
                enabled: !view.draft
                onClicked: view.close()
            }
        }
        RowLayout {
            Layout.fillWidth: true
            enabled: !view.draft && !view.deletion
            Basic.ComboBox {
                id: selector
                objectName: "variantSelector"
                Layout.fillWidth: true
                implicitHeight: 32
                Accessible.name: qsTr("Sortie active")
                model: view.targets.map(v => v.id ? qsTr("Variante · %1").arg(view.sizeText(v)) :
                                                     qsTr("Original · %1").arg(view.sizeText(v)))
                currentIndex: view.index
                // Le remplacement du modèle positionne certains styles sur la
                // première entrée. L’identité validée par le projet prime.
                displayText: model[view.index] || ""
                function syncSelection() { currentIndex=Qt.binding(() => view.index) }
                onModelChanged: Qt.callLater(syncSelection)
                enabled: !view.s.readOnly && view.targets.length>1
                onActivated: i => {
                    const target=view.targets[i]
                    if (target) view.select(target.id ? target.width : 0,target.height)
                    syncSelection()
                }
            }
            Tool {
                objectName: "variantOriginal"
                text: qsTr("Original")
                hint: qsTr("Revenir au montage original")
                symbol: "back"; compact: view.compact
                enabled: !!view.active && !view.s.readOnly
                onClicked: view.select(0,0)
            }
            Tool {
                objectName: "variantNew"
                text: qsTr("Nouvelle")
                symbol: "add"; compact: view.compact
                active: view.creating
                enabled: !view.s.readOnly && view.s.variants.length<8
                onClicked: view.createPage()
            }
            Tool {
                objectName: "variantDelete"
                symbol: "trash"; danger: true; compact: view.compact
                hint: qsTr("Supprimer la variante active…")
                enabled: view.editable
                onClicked: view.confirmRemoval()
            }
        }
        RowLayout {
            Layout.fillWidth: true; Layout.fillHeight: true
            spacing: view.compact ? 10 : 16
            VariantFraming { view: view; Layout.fillWidth: true; Layout.fillHeight: true }
            VariantControls {
                id: settings
                view: view
                Layout.preferredWidth: view.compact ? 262 : 302
                Layout.fillHeight: true
            }
        }
        Text {
            visible: !!view.s.error
            Layout.fillWidth: true
            text: typeof view.s.error==="string" ? view.s.error : ""
            textFormat: Text.PlainText
            color: view.t.danger
            font.pixelSize: 12
            wrapMode: Text.Wrap
            maximumLineCount: 2
            elide: Text.ElideRight
        }
        VariantTransport { id: transport; view: view; Layout.fillWidth: true }
    }
}
