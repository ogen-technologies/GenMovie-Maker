pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

Rectangle {
    id: ins
    required property var app
    readonly property var s: app.state
    readonly property var t: app.theme
    readonly property var title: app.titleItem
    readonly property var clipItem: app.clipItem
    readonly property var media: clipItem ? app.asset(clipItem.asset) : null
    readonly property var previous: clipItem ? app.routing.clips.find(c => c.end === clipItem.start) : null
    readonly property var following: clipItem ? app.routing.clips.find(c => c.start === clipItem.end) : null
    readonly property bool contiguous: !!previous && !!following
    readonly property bool editingTitle: !!title && !app.clipMode
    readonly property var subject: app.motion.owner
    readonly property bool editable: !!subject && (editingTitle ? app.titleEditable : app.avEditable)
    readonly property bool menuOpen: properties.menuOpen || trackSettings.menuOpen || lookEditor.menuOpen || graphicEditor.menuOpen
    readonly property bool compact: app.compact || height < 460
    readonly property bool nested: !!s.breadcrumb
    readonly property bool hasItems: !!s.titles.length || !!s.clips.length
    readonly property bool showInstances: !subject && s.instances.length > 0
    property bool details: false
    property bool speedTab: false
    readonly property bool showSpeed: speedTab && app.clipMode && !!clipItem && !app.motion.onlyAnimated
    readonly property bool showDetails: details && !showSpeed && !app.motion.onlyAnimated
    color: t.panel
    clip: true
    function scrollTo(y) {
        scroller.contentY = app.clamp(y, 0, Math.max(0, scroller.contentHeight - scroller.height))
    }
    function enterInstance(id) {
        app.openInstance(id)
        if (!s.error && visible) {
            scroller.contentY = 0
            forceActiveFocus(Qt.TabFocusReason)
        }
    }
    function editTitle() {
        app.motion.onlyAnimated = false
        scroller.contentY = 0
        copy.forceActiveFocus()
        copy.selectAll()
    }
    function editSpeed() {
        if (!app.clipMode || !clipItem) return
        if (!app.showInspector) app.toggleInspector()
        app.motion.onlyAnimated=false
        details=false
        trackSettings.expanded=false
        speedTab=true
        Qt.callLater(() => {
            if (showSpeed) scrollTo(tabs.y+stack.y-4)
        })
    }
    function revealLibraryEdit(isMotion) {
        trackSettings.expanded=false
        speedTab=false
        details=!isMotion
        if (!isMotion) lookEditor.section=3
        Qt.callLater(() => {
            if (!visible) return
            scrollTo(isMotion ? 0 : lookEditor.y + stack.y + lookEditor.height - scroller.height + 4)
        })
    }
    onEditingTitleChanged: { details=false; speedTab=false; scroller.contentY=0 }
    onSubjectChanged: {
        if (!subject) { details=false; speedTab=false; scroller.contentY=0 }
    }

    component Caption: Text {
        color: ins.t.muted
        font.pixelSize: 12
        textFormat: Text.PlainText
        verticalAlignment: Text.AlignVCenter
        elide: Text.ElideRight
    }
    component LabelLine: RowLayout {
        property alias text: caption.text
        property alias ink: caption.color
        Layout.fillWidth: true
        spacing: 6
        Caption { id: caption; Layout.fillWidth: true }
    }
    component Section: RowLayout {
        property alias text: caption.text
        Layout.fillWidth: true
        Layout.topMargin: 4
        spacing: 8
        Caption { id: caption; color: ins.t.text; font.weight: Font.DemiBold }
        Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: ins.t.border }
    }
    component Tab: Tool {
        compact: true
        Layout.fillWidth: true
        Accessible.checked: active
        // Les flèches déplacent normalement la tête de lecture.
        Keys.onShortcutOverride: event => {
            if (!event.modifiers && (event.key === Qt.Key_Left || event.key === Qt.Key_Right))
                event.accepted = true
        }
    }
    Rectangle {
        id: cap
        width: parent.width
        height: ins.app.shortView ? 30 : 36
        color: ins.t.raised
        RowLayout {
            anchors.fill: parent
            anchors.leftMargin: 10
            anchors.rightMargin: 7
            spacing: 4
            Glyph { symbol: "tune"; ink: ins.t.accent; implicitWidth: 16; visible: ins.width >= 266 }
            Text { text: qsTr("Inspecteur"); Layout.fillWidth: true; elide: Text.ElideRight; color: ins.t.text; font.weight: Font.DemiBold }
            Tool {
                id: jump
                objectName: "inspectorTiming"
                readonly property bool below: scroller.contentY > 0
                    && scroller.contentY + scroller.height >= stack.y + timing.y + timing.height
                visible: !!ins.subject && scroller.contentHeight > scroller.height
                compact: true
                flat: true
                symbol: "down"
                rotation: below ? 180 : 0
                hint: below ? qsTr("Haut de l’inspecteur") : qsTr("Position et durée")
                onClicked: {
                    if (below) ins.scrollTo(0)
                    else {
                        ins.scrollTo(stack.y + timing.y - 6)
                        if (visualFocus) timing.forceActiveFocus(Qt.TabFocusReason)
                    }
                }
            }
            Tool {
                objectName: "selectClipMode"
                text: qsTr("Plan")
                compact: true
                flat: true
                active: ins.app.clipMode
                Accessible.checked: active
                enabled: !!ins.app.routing.active
                onClicked: ins.clipItem ? ins.app.selectClip(ins.clipItem.id) : ins.app.routing.target(ins.s.activeTrack)
            }
            Tool {
                objectName: "selectTitleMode"
                text: qsTr("Titre")
                compact: true
                flat: true
                active: ins.editingTitle
                Accessible.checked: active
                enabled: !!ins.title || ins.s.titles.length > 0
                onClicked: ins.title ? ins.app.selectTitle(ins.title.id) : ins.app.routing.selectTitleAtHead()
            }
        }
    }
    Flickable {
        id: scroller
        anchors { top: cap.bottom; bottom: parent.bottom; left: parent.left; right: parent.right }
        clip: true
        contentWidth: width
        contentHeight: stack.implicitHeight + 20
        boundsBehavior: Flickable.StopAtBounds
        flickableDirection: Flickable.VerticalFlick
        ScrollBar.vertical: ScrollBar {}
        Connections {
            target: ins.app.motion
            function onOnlyAnimatedChanged() {
                if (ins.app.motion.onlyAnimated) { ins.details=false; ins.speedTab=false }
                scroller.contentY=0
            }
        }
        Connections {
            target: ins.app
            function onActiveFocusItemChanged() {
                const node = ins.app.activeFocusItem
                if (!node) return
                let ancestor = node
                while (ancestor && ancestor !== stack) ancestor = ancestor.parent
                if (!ancestor) return
                const y = node.mapToItem(scroller.contentItem, 0, 0).y
                if (y < scroller.contentY) ins.scrollTo(y-3)
                else if (y + node.height > scroller.contentY + scroller.height)
                    ins.scrollTo(y + node.height - scroller.height + 3)
            }
        }
        ColumnLayout {
            id: stack
            x: ins.compact ? 9 : 12
            y: ins.compact ? 6 : 9
            width: parent.width - 2*x
            spacing: ins.compact ? 5 : 8

            RowLayout {
                Layout.fillWidth: true
                visible: ins.nested
                spacing: 4
                Tool {
                    symbol: "back"; compact: true; flat: true
                    hint: qsTr("Remonter d’un niveau")
                    enabled: !ins.s.busy
                    onClicked: ins.app.send("up")
                }
                Caption {
                    Layout.fillWidth: true
                    text: ins.s.breadcrumb
                    elide: Text.ElideLeft
                    color: ins.t.violet
                }
                Tool {
                    visible: ins.s.localFrame == null
                    text: qsTr("Rejoindre")
                    compact: true
                    onClicked: ins.app.seek(ins.s.scopeStart)
                }
            }
            ColumnLayout {
                visible: ins.showInstances
                Layout.fillWidth: true
                spacing: 5
                RowLayout {
                    Layout.fillWidth: true
                    spacing: 6
                    Glyph { symbol: "link"; implicitWidth: 16; ink: ins.t.violet }
                    Text { text: qsTr("Instances"); color: ins.t.text; font.weight: Font.DemiBold }
                    Caption { text: ins.s.instances.length; Layout.fillWidth: true }
                    Tool {
                        objectName: "inspectInstances"
                        text: qsTr("Gérer…")
                        compact: true
                        onClicked: ins.app.compositions.present()
                    }
                }
                Caption {
                    Layout.fillWidth: true
                    text: qsTr("Ouvrez une instance pour modifier son contenu.")
                    wrapMode: Text.WordWrap
                    Layout.bottomMargin: 3
                }
                Repeater {
                    // La liste complète est disponible dans Compositions. Ne pas
                    // créer une commande par occurrence sur les longs montages.
                    model: ins.showInstances ? ins.s.instances.slice(0, ins.compact ? 3 : 5) : []
                    delegate: Tool {
                        id: entry
                        implicitWidth: 140
                        required property var modelData
                        readonly property bool atHead: modelData.start <= ins.s.frame && ins.s.frame < modelData.end
                        readonly property string span: ins.app.tc(modelData.start) + " → " + ins.app.tc(modelData.end-1)
                        objectName: "inspectInstance_" + modelData.id
                        Layout.fillWidth: true
                        implicitHeight: ins.compact ? 46 : 52
                        hoverEnabled: true
                        focusPolicy: Qt.StrongFocus
                        enabled: !ins.s.busy
                        opacity: enabled ? 1 : 0.6
                        text: modelData.name
                        Accessible.name: qsTr("Ouvrir %1").arg(text) + ", " + span
                        ToolTip.visible: hovered && name.truncated
                        ToolTip.text: text
                        ToolTip.delay: 450
                        onClicked: ins.enterInstance(modelData.id)
                        background: Rectangle {
                            radius: 4
                            color: entry.down || entry.hovered ? ins.t.surface : entry.atHead ? ins.t.raised : ins.t.well
                            border.color: ins.t.accent
                            border.width: entry.visualFocus ? 2 : 0
                            Rectangle {
                                visible: entry.atHead
                                width: 3; height: parent.height - 14; radius: 1
                                anchors.verticalCenter: parent.verticalCenter
                                color: ins.t.violet
                            }
                        }
                        contentItem: RowLayout {
                            spacing: 6
                            Glyph {
                                Layout.leftMargin: 9
                                symbol: entry.modelData.audiovisual ? "video" : "type"
                                implicitWidth: 16
                                ink: entry.modelData.audiovisual ? ins.t.blue : ins.t.amber
                            }
                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 3
                                Text {
                                    id: name
                                    Layout.fillWidth: true
                                    text: entry.text
                                    textFormat: Text.PlainText
                                    color: ins.t.text
                                    font.weight: Font.DemiBold
                                    elide: Text.ElideMiddle
                                }
                                Caption {
                                    Layout.fillWidth: true
                                    text: entry.span
                                    font.family: "monospace"
                                    font.pixelSize: 11
                                    color: entry.atHead ? ins.t.violet : ins.t.muted
                                }
                            }
                            Glyph {
                                Layout.rightMargin: 6
                                symbol: "next"; implicitWidth: 16
                                ink: entry.hovered || entry.visualFocus ? ins.t.accent : ins.t.muted
                            }
                        }
                    }
                }
            }
            ColumnLayout {
                Layout.fillWidth: true
                visible: !ins.subject && !ins.showInstances
                spacing: 8
                RowLayout {
                    Glyph { symbol: "cursor"; ink: ins.t.muted; implicitWidth: 16 }
                    Text { text: qsTr("Aucune sélection"); color: ins.t.text; font.weight: Font.DemiBold }
                }
                Caption {
                    Layout.fillWidth: true
                    visible: ins.hasItems
                    text: qsTr("Sélectionnez un plan ou un titre pour modifier ses propriétés.")
                    wrapMode: Text.WordWrap
                }
                RowLayout {
                    Layout.fillWidth: true
                    spacing: 5
                    Tool {
                        Layout.fillWidth: true
                        visible: !!ins.app.routing.clips.length
                        symbol: "video"; compact: true
                        text: qsTr("Plans de %1").arg(ins.app.routing.video)
                        onClicked: ins.app.showClips()
                    }
                    Tool {
                        Layout.fillWidth: true
                        visible: !ins.app.routing.clips.length && ins.s.assets.length > 0
                        symbol: "open"; compact: true
                        text: qsTr("Chutier")
                        onClicked: ins.app.setScope(0)
                    }
                    Tool {
                        Layout.fillWidth: true
                        visible: !ins.nested && !ins.app.routing.clips.length && !ins.s.assets.length
                        symbol: "grid"; compact: true
                        text: qsTr("Format")
                        hint: qsTr("Adapter le format…")
                        enabled: !ins.s.readOnly
                        onClicked: ins.app.dialogs.formatProject()
                    }
                    Tool {
                        Layout.fillWidth: true
                        symbol: "type"; compact: true
                        text: ins.s.titles.length ? qsTr("Titre") : qsTr("Ajouter un titre")
                        enabled: !!ins.s.titles.length || (!ins.s.readOnly && !ins.s.locked[2] && ins.s.localFrame != null)
                        onClicked: ins.s.titles.length ? ins.app.routing.selectTitleAtHead() : ins.app.addTitle()
                    }
                }
            }
            TrackSettings {
                id: trackSettings
                Layout.fillWidth: true
                app: ins.app
                following: ins.following
                visible: ins.app.clipMode && !!ins.app.routing.active && (!ins.app.motion.onlyAnimated || !ins.subject)
            }
            RowLayout {
                Layout.fillWidth: true
                visible: !!ins.subject && !ins.app.motion.onlyAnimated
                spacing: 5
                Glyph {
                    symbol: ins.editingTitle ? "type" : ins.media?.missing ? "alert" : "video"
                    ink: ins.editingTitle ? ins.t.amber : ins.media?.missing ? ins.t.danger : ins.t.blue
                }
                Text {
                    Layout.fillWidth: true
                    text: ins.editingTitle ? graphicEditor.label + "  ·  T" : ins.media?.name || qsTr("Plan")
                    color: ins.t.text
                    textFormat: Text.PlainText
                    font.weight: Font.DemiBold
                    elide: Text.ElideMiddle
                }
                Glyph {
                    visible: !ins.editable
                    symbol: "lock"; ink: ins.t.amber; implicitWidth: 15
                    Accessible.name: ins.s.readOnly ? qsTr("Lecture seule") : qsTr("Piste verrouillée")
                }
                Tool {
                    symbol: "link"; compact: true; flat: true
                    visible: ins.editingTitle
                    enabled: ins.app.titleEditable
                    hint: qsTr("Créer une composition liée avec ce titre")
                    onClicked: ins.app.nestTitle()
                }
                Tool { symbol: "trash"; flat: true; compact: true; danger: true; hint: qsTr("Retirer de la séquence   Suppr"); enabled: ins.editable; onClicked: ins.app.removeSelection() }
            }
            Tool {
                Layout.fillWidth: true
                visible: ins.app.clipMode && !!ins.media?.missing
                enabled: !ins.s.readOnly && !ins.s.busy
                compact: ins.compact
                symbol: "link"
                text: qsTr("Retrouver l’original…")
                hint: qsTr("Original manquant") + " · " + (ins.media?.name || "")
                onClicked: ins.app.dialogs.relink(ins.media)
            }
            Field {
                id: copy
                objectName: "titleText"
                property double targetId: 0
                property double targetSession: 0
                Layout.fillWidth: true
                visible: ins.editingTitle && !ins.app.motion.onlyAnimated
                enabled: ins.app.titleEditable
                Accessible.name: graphicEditor.guide ? qsTr("Nom du repère") : graphicEditor.shape ? qsTr("Nom de la forme") : qsTr("Texte du titre")
                placeholderText: graphicEditor.guide ? qsTr("Nom du repère") : graphicEditor.shape ? qsTr("Nom de la forme") : qsTr("Texte du titre")
                maximumLength: 2048
                Binding on text {
                    when: !copy.activeFocus
                    value: ins.title?.text || ""
                    restoreMode: Binding.RestoreNone
                }
                onActiveFocusChanged: if (activeFocus) {
                    targetId = ins.s.selectedTitle
                    targetSession = ins.s.session
                }
                onCommitted: input => {
                    if (targetId === ins.s.selectedTitle && targetSession === ins.s.session && ins.app.titleEditable)
                        ins.app.send("text", {text:input})
                }
                Connections {
                    target: ins.s
                    function onSelectedTitleChanged() { if (copy.activeFocus) copy.focus = false }
                    function onSessionChanged() { if (copy.activeFocus) copy.focus = false }
                }
            }
            RowLayout {
                id: tabs
                Layout.fillWidth: true
                visible: !!ins.subject && !ins.app.motion.onlyAnimated
                spacing: 4
                Tab {
                    id: propsTab
                    objectName: "showProperties"
                    text: qsTr("Propriétés")
                    active: !ins.showDetails && !ins.showSpeed
                    KeyNavigation.right: effectsTab
                    onClicked: { ins.details=false; ins.speedTab=false }
                }
                Tab {
                    id: effectsTab
                    objectName: "showEffects"
                    text: ins.editingTitle ? qsTr("Graphique") : qsTr("Effets")
                    active: ins.showDetails
                    KeyNavigation.left: propsTab
                    KeyNavigation.right: ratesTab.visible ? ratesTab : propsTab
                    onClicked: { ins.details=true; ins.speedTab=false }
                }
                Tab {
                    id: ratesTab
                    objectName: "showSpeed"
                    visible: ins.app.clipMode
                    text: qsTr("Vitesse")
                    active: ins.showSpeed
                    tint: ins.clipItem?.speed?.length ? ins.t.amber : ins.t.text
                    KeyNavigation.left: effectsTab
                    onClicked: ins.editSpeed()
                }
            }
            PropertyPanel {
                id: properties
                Layout.fillWidth: true
                app: ins.app
                visible: !!ins.subject && !ins.showDetails && !ins.showSpeed
            }
            SpeedEditor {
                id: rates
                app: ins.app
                previous: ins.previous
                Layout.fillWidth: true
                visible: ins.showSpeed
                onShowTransition: id => {
                    ins.app.selectClip(id)
                    trackSettings.expanded=true
                    scroller.contentY=0
                }
            }
            GraphicEditor {
                id: graphicEditor
                Layout.fillWidth: true
                app: ins.app
                visible: ins.showDetails && ins.editingTitle
            }
            LookEditor {
                id: lookEditor
                Layout.fillWidth: true
                app: ins.app
                visible: ins.showDetails && ins.app.clipMode && !!ins.clipItem
            }
            Caption {
                Layout.fillWidth: true
                visible: ins.app.clipMode && !!ins.media
                color: ins.media?.missing ? ins.t.danger : ins.t.muted
                text: (ins.media?.missing ? qsTr("Original manquant") : ins.media?.path ? "Original" : qsTr("Démo")) + "  ·  " + (ins.media?.frames || 0) + qsTr(" images")
                + "  ·  " + (ins.clipItem?.linked_audio ? ins.app.routing.pair : ins.app.routing.video)
            }
            Section {
                id: timing
                visible: !!ins.subject
                text: qsTr("Position et durée")
                Accessible.name: text
                Keys.onBacktabPressed: jump.forceActiveFocus(Qt.BacktabFocusReason)
            }
            LabelLine {
                visible: !!ins.subject
                text: qsTr("Début")
                ValueEditor {
                    label: ins.editingTitle ? qsTr("Début") : qsTr("Début du plan"); unit: qsTr("im"); Layout.preferredWidth: 103
                    value: ins.subject?.start ?? 0; enabled: ins.editable
                    minimum: 0; maximum: 1e10; decimals: 0
                    onEdited: v => ins.app.send("move", {id:ins.subject.id, start:Math.round(v)})
                }
            }
            LabelLine {
                visible: !!ins.subject
                text: qsTr("Durée")
                ValueEditor {
                    label: ins.editingTitle ? qsTr("Durée") : qsTr("Durée du plan"); unit: qsTr("im"); Layout.preferredWidth: 103
                    value: ins.subject ? ins.subject.end-ins.subject.start : 1
                    minimum: 1; maximum: 1e10; decimals: 0; enabled: ins.editable
                    onEdited: v => ins.app.send("trim", {id:ins.subject.id, start:ins.subject.start, end:ins.subject.start+Math.round(v)})
                }
            }
            Tool {
                Layout.fillWidth: true
                visible: ins.app.clipMode && !!ins.clipItem
                enabled: ins.editable
                text: qsTr("Retirer avec propagation…")
                danger: true
                compact: ins.compact
                symbol: "trash"
                hint: qsTr("Prévisualiser le décalage des plans %1").arg(ins.app.routing.pair)
                onClicked: ins.app.dialogs.ripple(ins.clipItem)
            }
            Section {
                visible: ins.app.clipMode && !!ins.clipItem
                text: qsTr("Ajuster les raccords")
            }
            LabelLine {
                visible: ins.app.clipMode && !!ins.clipItem
                text: qsTr("Entrée source")
                ValueEditor {
                    label: qsTr("Décaler le contenu du plan"); unit: qsTr("im"); Layout.preferredWidth: 103
                    value: ins.clipItem?.source_in ?? 0; enabled: ins.editable
                    minimum: ins.clipItem?.hidden_head ?? 0; decimals: 0
                    maximum: ins.clipItem?.speed?.length ? 1e10 :
                        ins.media && ins.clipItem ? ins.media.frames - (ins.clipItem.end-ins.clipItem.start)
                                                     - (ins.clipItem.hidden_tail ?? 0) : 0
                    onEdited: v => ins.app.send("slip", {id:ins.clipItem.id,sourceIn:Math.round(v)})
                }
            }
            LabelLine {
                visible: ins.app.clipMode && !!ins.following
                text: qsTr("Raccord droit")
                ValueEditor {
                    label: qsTr("Déplacer le raccord droit"); unit: qsTr("im"); Layout.preferredWidth: 103
                    value: ins.clipItem?.end ?? 0; enabled: ins.editable && !!ins.following
                    decimals: 0
                    minimum: ins.clipItem && ins.following ? (ins.following.speed?.length ? ins.clipItem.start+1 :
                        Math.max(ins.clipItem.start+1,ins.following.start-ins.following.source_in)) : 0
                    maximum: ins.clipItem && ins.media && ins.following ? (ins.clipItem.speed?.length ? ins.following.end-1 :
                        Math.min(ins.following.end-1,ins.clipItem.start+ins.media.frames-ins.clipItem.source_in)) : 0
                    onEdited: v => ins.app.send("roll", {id:ins.clipItem.id,end:Math.round(v)})
                }
            }
            LabelLine {
                visible: ins.app.clipMode && ins.contiguous
                text: qsTr("Glisser le plan")
                ValueEditor {
                    label: qsTr("Ajuster les deux voisins"); unit: qsTr("im"); Layout.preferredWidth: 103
                    value: ins.clipItem?.start ?? 0; enabled: ins.editable && ins.contiguous
                    decimals: 0
                    minimum: ins.contiguous ? (ins.following.speed?.length ? ins.previous.start+1 :
                        Math.max(ins.previous.start+1,ins.clipItem.start-ins.following.source_in)) : 0
                    maximum: ins.contiguous ? ins.following.end-1-ins.clipItem.end+ins.clipItem.start : 0
                    onEdited: v => ins.app.send("slide", {id:ins.clipItem.id,start:Math.round(v)})
                }
            }
            Caption {
                Layout.fillWidth: true
                visible: ins.app.clipMode && !!ins.clipItem
                text: ins.contiguous ? qsTr("Le glissement ajuste les deux voisins et garde le contenu du plan.")
                                     : qsTr("Le glissement exige un voisin de chaque côté.")
                wrapMode: Text.WordWrap
            }
        }
    }
}
