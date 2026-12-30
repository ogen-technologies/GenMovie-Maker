pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtQuick.Templates as T

Rectangle {
    id: bin
    objectName: "mediaBin"
    required property var app
    readonly property var s: app.state
    readonly property var t: app.theme
    readonly property string query: folded(search.text.trim())
    readonly property bool contextOpen: assetMenu.visible || filters.visible
    readonly property bool canImport: app.dialogs.canImport
    readonly property bool narrow: width < 220
    readonly property int total: s.assets.length + s.titles.length
    property alias sortOrder: filters.order
    readonly property bool filtering: !!query || filters.collection !== "all"
    readonly property var items: filters.sorted(s.assets.concat(s.titles).filter(it => matches(it)))
    readonly property int jobCount: app.dialogs.jobs.length
    readonly property bool hasJobs: jobCount > 0
    property bool displayJobs: true
    readonly property bool queueOnly: jobCount > 0 && displayJobs && (height < 248 || !total)
    property var markedIds: []
    property double anchorId: 0
    readonly property var marked: {
        if (!markedIds.length) return []
        const ids = new Set(markedIds)
        return items.filter(it => !it.keys && ids.has(it.id))
    }
    readonly property bool groupSelected: marked.length > 1
    readonly property bool canAppend: groupSelected && !s.readOnly && !s.breadcrumb && !!app.routing.active
        && !app.routing.active.locked_video && !marked.some(it => it.missing || (it.has_audio && app.routing.active.locked_audio))
    property double looseAsset: 0
    readonly property var currentAsset: {
        const id = looseAsset || (app.clipMode ? app.clipItem?.asset : 0)
        const asset = id ? app.asset(id) : null
        return asset && matches(asset) ? asset : null
    }
    readonly property string proxyState: currentAsset ? s.proxies[currentAsset.id] || "" : ""
    readonly property bool canInsert: !groupSelected && !!currentAsset && !currentAsset.missing && !s.readOnly
    readonly property bool canRelink: !!currentAsset?.path && !s.readOnly && !s.busy
    readonly property bool canProxy: !!currentAsset?.path && (proxyState === "pending" ||
        (!s.busy && (!currentAsset.missing || proxyState === "ready")))
    readonly property string proxyLabel: proxyState === "pending" ? qsTr("Annuler le proxy")
        : proxyState === "ready" ? qsTr("Retirer le proxy") : qsTr("Créer un proxy de lecture")
    color: t.panel
    clip: true

    function folded(text) {
        return text.toLocaleLowerCase().normalize("NFD").replace(/[\u0300-\u036f]/g,"")
    }
    function matches(item) {
        return filters.accepts(item) && (!query || folded(item.name || item.text || "").includes(query))
    }
    function duration(frames) {
        const time = app.tc(frames)
        return time.startsWith("00:") ? time.slice(3) : time
    }
    function focusRow(index) {
        if (!library.count) return
        library.forceActiveFocus(Qt.TabFocusReason)
        library.currentIndex = app.clamp(index,0,library.count-1)
        library.positionViewAtIndex(library.currentIndex, ListView.Contain)
    }
    function focusSelection() {
        if (!library.count) return
        const index = items.findIndex(it => it.keys
            ? !looseAsset && !app.clipMode && it.id === s.selectedTitle : it.id === currentAsset?.id)
        focusRow(Math.max(0,index))
    }
    function clearFilter() {
        filters.reset()
        search.clear()
        if (search.visible) search.forceActiveFocus()
        else focusSelection()
    }
    function openActions(item, point) {
        if (!item || item.keys) return
        if (!markedIds.includes(item.id)) clearMarks()
        // Inspecter un média ne doit pas déplacer la tête programme.
        looseAsset = item.id
        app.selectionArmed = false
        assetMenu.targetId = item.id
        assetMenu.popup(bin, point.x, point.y)
    }
    function rowMenu(event) {
        return event.key === Qt.Key_Menu ||
            (event.key === Qt.Key_F10 && (event.modifiers & Qt.ShiftModifier))
    }
    function clearMarks() { markedIds = []; anchorId = 0 }
    function mark(ids) {
        if (!ids.length) { clearMarks(); return }
        markedIds = ids
        looseAsset = ids[ids.length-1]
        app.motion.clearSelection()
        app.selectionArmed = false
    }
    function selectAllMedia() {
        const ids = items.filter(item => !item.keys).map(item => item.id)
        if (!ids.length) return
        anchorId = ids[0]
        mark(ids)
    }
    function choose(index, modifiers) {
        const item = items[index]
        if (!item) return
        focusRow(index)
        if (item.keys || !(modifiers & (Qt.ControlModifier | Qt.ShiftModifier))) {
            visit(item)
            return
        }
        // Une sélection de groupe ne change ni la tête ni le document.
        const origin = anchorId || currentAsset?.id || item.id
        if (modifiers & Qt.ShiftModifier) {
            const from = items.findIndex(it => !it.keys && it.id === origin)
            anchorId = from >= 0 ? origin : item.id
            const range = from < 0 ? [item] : items.slice(Math.min(index,from), Math.max(index,from)+1)
            mark(range.filter(it => !it.keys).map(it => it.id))
        } else {
            const ids = marked.length ? marked.map(it => it.id) : currentAsset ? [currentAsset.id] : []
            anchorId = item.id
            mark(ids.includes(item.id) ? ids.filter(id => id !== item.id) : ids.concat([item.id]))
        }
    }
    function appendMarked() {
        if (!canAppend) return
        const clips = app.routing.clips
        const start = clips.length ? clips[clips.length-1].end : 0
        app.dialogs.insertStored("insertAssets", {ids:marked.map(it => it.id), track:s.activeTrack, start},marked[0])
        if (!s.error) clearMarks()
    }
    onQueryChanged: clearMarks()
    onHasJobsChanged: displayJobs = true
    function titleKeys(item) {
        return item.curves ? Object.values(item.curves).reduce((all, keys) => all.concat(keys), []).filter(k => k.at>=item.start && k.at<item.end) : item.keys
    }
    function visit(item) {
        if (!item) return
        clearMarks()
        looseAsset = 0
        if (item.keys) {
            app.selectTitle(item.id)
            const first = titleKeys(item).reduce((at,k) => Math.min(at,k.at),item.end)
            app.seek(first < item.end ? first : item.start)
        } else {
            const clip = app.routing.clips.find(c => c.asset === item.id) || s.clips.find(c => c.asset === item.id)
            if (clip) {
                app.selectClip(clip.id)
                app.seek(clip.start)
            } else {
                looseAsset = item.id
                app.motion.clearSelection()
                app.selectionArmed = false
            }
            anchorId = item.id
        }
    }
    function proxyAction() {
        if (!currentAsset) return
        const action = proxyState === "pending" ? "cancelProxy" : proxyState === "ready" ? "discardProxy" : "proxy"
        app.send(action, {id:currentAsset.id})
    }
    Connections {
        target: bin.s
        function onSelectedClipChanged() { bin.looseAsset = 0; bin.clearMarks() }
        function onSelectedTitleChanged() { bin.looseAsset = 0; bin.clearMarks() }
        function onAssetsChanged() {
            if (bin.looseAsset && !bin.app.asset(bin.looseAsset)) bin.looseAsset = 0
        }
        function onSessionChanged() {
            assetMenu.close()
            filters.close()
            filters.reset()
            bin.clearMarks()
            bin.looseAsset = 0
            search.clear()
            library.positionViewAtBeginning()
        }
    }
    Connections {
        target: bin.app
        function onSelectionArmedChanged() {
            if (bin.app.selectionArmed) { bin.looseAsset = 0; bin.clearMarks() }
        }
        function onClipModeChanged() { bin.looseAsset = 0; bin.clearMarks() }
    }
    onActiveFocusChanged: if (activeFocus) {
        if (library.count) focusSelection()
        else if (search.visible) search.forceActiveFocus()
        else if (emptyAction.visible && emptyAction.enabled) emptyAction.forceActiveFocus(Qt.TabFocusReason)
    }
    function searchMedia() {
        if (total && queueOnly) displayJobs = false
        if (search.visible) {
            search.forceActiveFocus(Qt.ShortcutFocusReason)
            search.selectAll()
        } else if (emptyAction.visible && emptyAction.enabled) emptyAction.forceActiveFocus(Qt.TabFocusReason)
        else forceActiveFocus(Qt.TabFocusReason)
    }
    Rectangle {
        id: cap
        width: parent.width
        height: bin.app.shortView ? 30 : 36
        color: bin.t.raised
        RowLayout {
            anchors.fill: parent
            anchors.leftMargin: 10
            anchors.rightMargin: 6
            spacing: bin.narrow || bin.hasJobs ? 4 : 7
            Glyph { visible: !bin.hasJobs && !bin.narrow; symbol: "open"; ink: bin.t.accent; implicitWidth: 16 }
            Text { text: qsTr("Chutier"); color: bin.t.text; font.weight: Font.DemiBold }
            Text {
                Layout.fillWidth: true
                text: bin.filtering ? bin.items.length+" / "+bin.total : String(bin.total)
                color: bin.filtering ? bin.t.accent : bin.t.muted
                font.pixelSize: 12
                elide: Text.ElideRight
            }
            Tool {
                objectName: "binJobs"
                compact: true; symbol: "queue"; flat: true
                visible: bin.hasJobs
                active: bin.displayJobs
                text: bin.narrow ? "" : String(bin.jobCount)
                hint: qsTr("Imports en cours et à vérifier (%1)").arg(bin.jobCount)
                onClicked: bin.displayJobs = !bin.displayJobs
            }
            Tool {
                objectName: "binFilterButton"
                compact: true; symbol: "tune"; flat: true
                visible: bin.total > 0 && !bin.queueOnly
                active: filters.active || filters.visible
                hint: qsTr("Collections et tri") + " · " + filters.label
                onClicked: filters.open()
                BinFilters {
                    id: filters
                    app: bin.app
                    x: parent.width - width
                    y: parent.height + 4
                    onCollectionChanged: bin.clearMarks()
                    onOrderChanged: bin.clearMarks()
                    onClosed: if (bin.visible && !bin.queueOnly) bin.focusSelection()
                }
            }
            Tool {
                objectName: "binImport"
                compact: true; symbol: bin.s.breadcrumb ? "back" : "add"; flat: true
                hint: bin.s.breadcrumb ? qsTr("Revenez au montage principal pour importer.") : qsTr("Ajouter au chutier   Ctrl+I")
                enabled: !!bin.s.breadcrumb || bin.canImport
                onClicked: bin.s.breadcrumb ? bin.app.send("up") : bin.app.dialogs.importMedia()
            }
        }
    }
    Field {
        id: search
        objectName: "binSearch"
        anchors { top: cap.bottom; left: parent.left; right: parent.right; margins: 8 }
        height: visible ? 30 : 0
        visible: bin.total > 0 && !bin.queueOnly
        placeholderText: filters.collection === "all" ? qsTr("Rechercher") : filters.label
        ToolTip.text: qsTr("Rechercher dans le chutier") + "   Ctrl+F"
        ToolTip.visible: hovered && !activeFocus
        ToolTip.delay: 600
        Accessible.name: qsTr("Rechercher dans le chutier")
        leftPadding: 30
        rightPadding: clearButton.visible ? clearButton.width + 4 : 8
        Keys.onDownPressed: bin.focusRow(0)
        Keys.onUpPressed: bin.focusRow(library.count-1)
        onAccepted: {
            if (!library.count) { forceActiveFocus(); return }
            bin.focusRow(0)
            bin.visit(bin.items[0])
        }
        onCanceled: {
            clear()
            bin.focusSelection()
        }
        Glyph { anchors.left: parent.left; anchors.leftMargin: 8; anchors.verticalCenter: parent.verticalCenter; symbol: "search"; ink: bin.t.muted; implicitWidth: 15 }
        Tool {
            id: clearButton
            anchors.right: parent.right; anchors.rightMargin: 2; anchors.verticalCenter: parent.verticalCenter
            compact: true; symbol: "close"; flat: true; visible: search.text.length > 0 || filters.active
            hint: filters.active ? qsTr("Réinitialiser les filtres") : qsTr("Effacer la recherche")
            onClicked: bin.clearFilter()
        }
    }
    BinImportQueue {
        id: inbox
        app: bin.app
        anchors { top: search.bottom; left: parent.left; right: parent.right; leftMargin: 6; rightMargin: 6 }
        anchors.topMargin: search.visible && visible ? 6 : 0
        visible: bin.displayJobs && bin.hasJobs
        height: !visible ? 0 : bin.queueOnly ? Math.max(0,bin.height-y-4)
            : Math.min(Math.max(0, actions.y - y - 68), rowHeight * Math.min(bin.jobCount,2))
    }
    // Une seule demande après la stabilisation du tri, du filtre ou du
    // défilement. Les clips sélectionnés restent prioritaires, même hors liste.
    Timer {
        id: viewport
        interval: 60
        onTriggered: {
            const ids = new Set()
            if (bin.currentAsset) ids.add(bin.currentAsset.id)
            if (bin.app.clipItem?.asset) ids.add(bin.app.clipItem.asset)
            if (library.visible) {
                const row = (bin.app.compact ? 52 : 60) + library.spacing
                const first = Math.max(0, Math.floor((library.contentY-library.originY)/row)-1)
                const end = Math.min(library.count,first+Math.ceil(library.height/row)+3)
                for (let i=first; i<end && ids.size<96; ++i) {
                    const item=bin.items[i]
                    if (item && !item.keys && !item.missing) ids.add(item.id)
                }
            }
            if (ids.size) bin.app.send("visibleAssets",{session:bin.s.session,ids:Array.from(ids)})
        }
    }
    onItemsChanged: viewport.restart()
    onCurrentAssetChanged: viewport.restart()
    onVisibleChanged: viewport.restart()
    ListView {
        id: library
        onContentYChanged: viewport.restart()
        onHeightChanged: viewport.restart()
        onVisibleChanged: viewport.restart()
        objectName: "binList"
        clip: true
        visible: !bin.queueOnly
        anchors { left: parent.left; right: parent.right; top: inbox.bottom; bottom: actions.top; margins: 6 }
        model: bin.items
        spacing: 3
        boundsBehavior: Flickable.StopAtBounds
        keyNavigationEnabled: true
        currentIndex: -1
        activeFocusOnTab: count > 0
        Accessible.role: Accessible.List
        Accessible.name: qsTr("Chutier")
        Accessible.description: qsTr("Ctrl+clic pour choisir plusieurs médias, Maj+clic pour une plage, Ctrl+A pour tous les médias visibles.")
        onActiveFocusChanged: if (activeFocus && currentIndex < 0 && count) currentIndex=0
        Keys.onShortcutOverride: event => {
            if (bin.rowMenu(event) || (bin.markedIds.length && event.key === Qt.Key_Escape)
                || (event.modifiers & Qt.ControlModifier && [Qt.Key_A,Qt.Key_Space].includes(event.key)))
                event.accepted = true
        }
        Keys.onPressed: event => {
            if (event.key === Qt.Key_Escape && bin.markedIds.length) {
                bin.clearMarks()
                event.accepted = true
                return
            }
            if (event.modifiers & Qt.ControlModifier && event.key === Qt.Key_A) {
                bin.selectAllMedia()
                event.accepted = true
                return
            }
            if (event.modifiers & Qt.ControlModifier && event.key === Qt.Key_Space) {
                if (!event.isAutoRepeat) bin.choose(currentIndex,event.modifiers)
                event.accepted = true
                return
            }
            if (event.modifiers & Qt.ShiftModifier && [Qt.Key_Up,Qt.Key_Down].includes(event.key)) {
                const delta = event.key === Qt.Key_Up ? -1 : 1
                let i = currentIndex + delta
                while (bin.items[i]?.keys) i += delta
                if (bin.items[i]) bin.choose(i,event.modifiers)
                event.accepted = true
                return
            }
            if (!bin.rowMenu(event)) return
            event.accepted = true
            if (!currentItem) return
            bin.openActions(bin.items[currentIndex], currentItem.mapToItem(bin, 12, currentItem.height-3))
        }
        Keys.onReturnPressed: bin.visit(bin.items[currentIndex])
        Keys.onEnterPressed: bin.visit(bin.items[currentIndex])
        ScrollBar.vertical: ScrollBar {}
        delegate: T.AbstractButton {
            id: row
            required property int index
            required property var modelData
            readonly property bool titleRow: !!modelData.keys
            readonly property int keyCount: titleRow ? bin.titleKeys(modelData).length : 0
            readonly property string typeName: modelData.graphic?.kind === "null" ? qsTr("Objet nul")
                : modelData.graphic?.kind === "caption" ? qsTr("Sous-titre")
                : ["rectangle","ellipse","bezier"].includes(modelData.graphic?.kind) ? qsTr("Forme") : qsTr("Titre")
            readonly property string proxy: bin.s.proxies[modelData.id] || ""
            readonly property string detail: {
                if (titleRow) return typeName + "  ·  " + (keyCount
                    ? keyCount + (keyCount > 1 ? qsTr(" clés") : qsTr(" clé"))
                    : bin.duration(modelData.end-modelData.start))
                if (modelData.missing) return qsTr("Original manquant")
                const info = proxy === "ready" ? "Proxy" : proxy === "pending" ? "Proxy…"
                    : modelData.hdr ? "HDR" : modelData.has_audio ? "A/V" : qsTr("Vidéo")
                return bin.duration(modelData.frames) + "  ·  " + info
            }
            readonly property bool selected: titleRow ? !bin.looseAsset && !bin.app.clipMode && bin.s.selectedTitle === modelData.id
                                      : bin.marked.length ? bin.markedIds.includes(modelData.id) : bin.currentAsset?.id === modelData.id
            readonly property bool focused: ListView.isCurrentItem && library.activeFocus
            width: library.width
            height: bin.app.compact ? 52 : 60
            hoverEnabled: true
            focusPolicy: Qt.NoFocus
            text: titleRow ? modelData.text || typeName : modelData.name
            Accessible.role: Accessible.ListItem
            Accessible.selected: selected
            Accessible.name: text + ", " + detail
            onClicked: bin.choose(index,Qt.NoModifier)
            MouseArea {
                anchors.fill: parent
                acceptedButtons: row.titleRow ? Qt.LeftButton : Qt.LeftButton | Qt.RightButton
                onClicked: mouse => {
                    if (mouse.button === Qt.LeftButton) bin.choose(row.index,mouse.modifiers)
                    else {
                        bin.focusRow(row.index)
                        bin.openActions(row.modelData, row.mapToItem(bin,mouse.x,mouse.y))
                    }
                }
            }
            ToolTip.visible: !bin.contextOpen && hovered && (!!modelData.path || nameText.truncated || detailText.truncated)
            ToolTip.text: bin.app.plainHint(modelData.path || text + "\n" + detail)
            ToolTip.delay: 750
            background: Rectangle {
                color: row.selected ? bin.t.selection : row.hovered ? bin.t.surface : "transparent"
                radius: 4
                border.width: row.focused ? 2 : 0
                border.color: bin.t.accent
                Rectangle {
                    width: 3; height: parent.height - 12; anchors.verticalCenter: parent.verticalCenter
                    radius: 1; color: bin.t.accent; visible: row.selected
                }
            }
            contentItem: RowLayout {
                spacing: 8
                Rectangle {
                    Layout.leftMargin: 8
                    implicitWidth: bin.width < 202 ? 48 : bin.width < 230 ? 56 : 68
                    implicitHeight: Math.round(implicitWidth*9/16)
                    radius: 3
                    color: row.titleRow ? bin.t.raised : bin.t.well
                    clip: true
                    Glyph {
                        anchors.centerIn: parent
                        symbol: row.modelData.missing ? "alert" : row.titleRow ? "type" : "video"
                        ink: row.modelData.missing ? bin.t.danger : row.titleRow ? bin.t.amber : bin.t.muted
                    }
                    Image {
                        anchors.fill: parent
                        source: row.titleRow || row.modelData.missing ? "" : bin.app.thumbnail(row.modelData.id)
                        fillMode: Image.PreserveAspectCrop
                        asynchronous: true
                        cache: false
                    }
                }
                ColumnLayout {
                    Layout.fillWidth: true
                    Layout.rightMargin: 7
                    spacing: 4
                    Text {
                        id: nameText
                        Layout.fillWidth: true
                        Layout.minimumWidth: 0
                        text: row.text.replace(/[\n\r]+/g, " ")
                        textFormat: Text.PlainText
                        color: bin.t.text
                        elide: Text.ElideMiddle
                        maximumLineCount: 1
                        font.weight: Font.DemiBold
                    }
                    Text {
                        id: detailText
                        Layout.fillWidth: true
                        Layout.minimumWidth: 0
                        text: row.detail
                        textFormat: Text.PlainText
                        color: row.modelData.missing ? bin.t.danger : row.proxy === "pending" ? bin.t.amber
                            : row.selected || row.proxy === "ready" ? bin.t.accent : bin.t.muted
                        font.pixelSize: bin.narrow ? 11 : 12
                        elide: Text.ElideRight
                    }
                }
            }
        }
    }
    Column {
        anchors.centerIn: library
        visible: library.visible && !library.count
        width: library.width - 12
        spacing: 8
        Glyph {
            anchors.horizontalCenter: parent.horizontalCenter
            visible: library.height > 154
            symbol: bin.filtering ? "search" : "open"
            ink: bin.t.muted
            implicitWidth: 24
        }
        Text {
            width: parent.width
            visible: library.height > 56
            color: bin.t.text
            font.weight: Font.DemiBold
            horizontalAlignment: Text.AlignHCenter
            text: bin.filtering ? qsTr("Aucun résultat") : qsTr("Chutier vide")
        }
        Text {
            width: parent.width
            visible: !bin.filtering && library.height > 100
            color: bin.t.muted
            font.pixelSize: 12
            wrapMode: Text.WordWrap
            horizontalAlignment: Text.AlignHCenter
            text: bin.s.readOnly ? qsTr("Lecture seule") : bin.s.breadcrumb ? qsTr("Revenez au montage principal pour importer.") : qsTr("Déposez des vidéos ici.")
        }
        Tool {
            id: emptyAction
            objectName: "binEmptyAction"
            anchors.horizontalCenter: parent.horizontalCenter
            visible: bin.filtering || !bin.s.readOnly
            compact: bin.narrow || library.height < 90
            symbol: bin.filtering ? "" : bin.s.breadcrumb ? "back" : "import"
            text: filters.active ? qsTr("Réinitialiser les filtres") : bin.query ? qsTr("Effacer la recherche") : bin.s.breadcrumb ? qsTr("Remonter") : qsTr("Importer")
            enabled: bin.filtering || !!bin.s.breadcrumb || bin.canImport
            onClicked: bin.filtering ? bin.clearFilter() : bin.s.breadcrumb ? bin.app.send("up") : bin.app.dialogs.importMedia()
        }
    }
    Column {
        id: actions
        anchors { left: parent.left; right: parent.right; bottom: parent.bottom; margins: 8 }
        readonly property bool offered: !bin.queueOnly && !bin.groupSelected && !!bin.currentAsset && bin.height >= 205
        spacing: 6
        RowLayout {
            width: parent.width
            visible: !bin.queueOnly && bin.groupSelected
            spacing: 4
            Tool {
                objectName: "binAppendSelection"
                Layout.fillWidth: true
                compact: true
                text: qsTr("Insérer %1 médias").arg(bin.marked.length)
                hint: qsTr("Ajouter à la fin de %1 dans l’ordre du chutier").arg(bin.app.routing.video)
                enabled: bin.canAppend
                onClicked: bin.appendMarked()
            }
            Tool {
                compact: true; flat: true
                symbol: "close"
                hint: qsTr("Annuler la sélection")
                onClicked: { bin.clearMarks(); bin.focusSelection() }
            }
        }
        Rectangle { width: parent.width; height: 1; color: bin.t.grid; visible: actions.offered }
        Tool {
            objectName: "binProxy"
            width: parent.width
            visible: actions.offered && !!bin.currentAsset.path && bin.height > 270 && !inbox.visible
            compact: true
            flat: true
            active: bin.proxyState === "ready"
            enabled: bin.canProxy
            text: bin.proxyLabel
            hint: qsTr("Proxy en lecture et pendant le glissement. Original à l’arrêt et à l’export.")
            onClicked: bin.proxyAction()
        }
        RowLayout {
            width: parent.width
            visible: actions.offered
            spacing: 4
            Tool {
                objectName: "binInsert"
                Layout.fillWidth: true
                visible: !bin.currentAsset?.missing
                compact: bin.narrow
                symbol: "add"
                text: qsTr("Insérer")
                hint: qsTr("Choisir les bornes du média à insérer")
                enabled: bin.canInsert
                onClicked: bin.app.dialogs.insert(bin.currentAsset)
            }
            Tool {
                objectName: "binRelink"
                visible: !!bin.currentAsset?.path
                Layout.fillWidth: !!bin.currentAsset?.missing
                flat: !bin.currentAsset?.missing
                compact: bin.narrow
                text: bin.currentAsset?.missing ? qsTr("Retrouver") : bin.narrow ? "" : qsTr("Relier")
                tint: bin.currentAsset?.missing ? bin.t.amber : bin.t.text
                symbol: "link"
                hint: qsTr("Retrouver le fichier du média sélectionné")
                enabled: bin.canRelink
                onClicked: bin.app.dialogs.relink(bin.currentAsset)
            }
            Tool {
                objectName: "binActions"
                visible: !!bin.currentAsset?.path
                flat: true
                compact: bin.narrow
                symbol: "menu"
                hint: qsTr("Actions du média   Maj+F10")
                onClicked: bin.openActions(bin.currentAsset,mapToItem(bin,0,0))
            }
        }
    }
    Menu {
        id: assetMenu
        objectName: "binMenu"
        property double targetId: 0
        readonly property bool valid: !!bin.currentAsset && targetId === bin.currentAsset.id
        onValidChanged: if (visible && !valid) close()
        onClosed: {
            if (bin.visible && !bin.app.dialogs.modalActive && library.count)
                library.forceActiveFocus(Qt.TabFocusReason)
        }
        width: 244
        MenuItem {
            visible: bin.groupSelected
            height: visible ? implicitHeight : 0
            text: qsTr("Insérer %1 médias").arg(bin.marked.length)
            enabled: assetMenu.valid && bin.canAppend
            onTriggered: bin.appendMarked()
        }
        MenuItem {
            text: qsTr("Insérer une plage…")
            enabled: assetMenu.valid && bin.canInsert
            onTriggered: bin.app.dialogs.insert(bin.currentAsset)
        }
        MenuItem {
            text: qsTr("Examiner l’index vidéo…")
            enabled: !bin.groupSelected && assetMenu.valid && !!bin.currentAsset?.path && !bin.currentAsset.missing && !bin.s.busy
            onTriggered: {
                const c = bin.app.clipItem, id = bin.currentAsset.id, n = bin.s.frame
                const here = c && c.asset === id && c.start <= n && n < c.end
                bin.app.send("index", here ? {id, clip:c.id, frame:n} : {id, frame:0})
            }
        }
        MenuItem {
            text: qsTr("Retrouver l’original…")
            enabled: !bin.groupSelected && assetMenu.valid && bin.canRelink
            onTriggered: bin.app.dialogs.relink(bin.currentAsset)
        }
        MenuItem {
            text: bin.proxyLabel
            enabled: !bin.groupSelected && assetMenu.valid && bin.canProxy
            onTriggered: bin.proxyAction()
        }
        MenuSeparator {}
        MenuItem {
            text: bin.groupSelected ? qsTr("Annuler la sélection") : qsTr("Tout sélectionner   Ctrl+A")
            onTriggered: bin.groupSelected ? bin.clearMarks() : bin.selectAllMedia()
        }
    }
    DropArea {
        anchors.fill: parent
        enabled: bin.canImport
        onEntered: event => { event.accepted = event.hasUrls && !!(event.supportedActions & Qt.CopyAction) }
        onDropped: event => {
            if (!event.hasUrls || !(event.supportedActions & Qt.CopyAction)) return
            bin.app.dialogs.dropFiles(event.urls)
            event.accept(Qt.CopyAction)
        }
        Rectangle {
            anchors.fill: parent
            color: bin.t.selection
            opacity: 0.88
            border.color: bin.t.accent
            border.width: 2
            visible: parent.containsDrag
            Text {
                anchors.centerIn: parent
                color: bin.t.text
                font.weight: Font.DemiBold
                text: qsTr("Ajouter au chutier")
            }
        }
    }
}
