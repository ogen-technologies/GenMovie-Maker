pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtQuick.Templates as T

Popup {
    id: library
    objectName: "creativeLibrary"
    required property var app
    readonly property var t: app.theme
    readonly property var s: app.state
    readonly property var dataModel: app.libraryData
    readonly property var subject: app.motion.owner
    readonly property bool canOpen: !!subject && !s.saving && app.motion.editableFor(app.clipMode ? "zoom" : "y")
    readonly property bool compact: height < 490
    readonly property var families: [qsTr("Mouvement"), qsTr("Couleur"), qsTr("Pellicule")]
    readonly property var icons: ["curve","tune","video"]
    readonly property double lengthFrames: subject ? subject.end - subject.start : 0
    readonly property var candidates: dataModel.findEntries(family, search.text)
    readonly property var current: candidates[results.currentIndex] ?? null
    readonly property var channels: family === 0 && current ? current[app.clipMode ? "clip" : "title"] : []
    readonly property var conflicts: channels.filter(c => app.motion.curve(c,false).length > 0)
    readonly property bool hiddenKeys: conflicts.some(c => app.motion.curve(c,false).some(k => !app.motion.exposed(k)))
    readonly property string problem: {
        if (!current) return ""
        if (!canOpen || subject?.id !== owner || s.session !== session || s.revision !== revision || app.clipMode !== isClip)
            return qsTr("La sélection a changé. Rouvrez la bibliothèque.")
        if (family !== 0)
            return (subject.look?.effects?.length ?? 0) >= dataModel.capacity ? qsTr("La pile est pleine. Retirez un effet.") : ""
        if (!isClip && subject.graphic?.kind === "null" && channels.some(c => c === "opacity" || c === "size"))
            return qsTr("Choisissez un mouvement de position pour cet objet nul.")
        if (hiddenKeys) return qsTr("Des clés sont masquées. Réétendez la pose pour les modifier.")
        if (Math.min(frames || lengthFrames, lengthFrames) < current.minFrames)
            return qsTr("Durée minimale de %1 images.").arg(current.minFrames)
        return ""
    }
    readonly property bool ready: !!current && !problem && (!conflicts.length || replaceKeys)
    readonly property string targetName: isClip ? (app.asset(subject?.asset)?.name ?? "") : (subject?.text ?? "")
    property int family: 0
    property double owner: 0
    property double session: 0
    property double revision: 0
    property bool isClip: false
    property bool replaceKeys: false
    property double frames: 0
    property real amount: 0
    property string failure
    property var oldFocus: null
    signal applied(bool motion)
    parent: Overlay.overlay
    x: Math.round((parent.width - width)/2)
    y: Math.round((parent.height - height)/2)
    width: Math.min(780,app.width-24)
    height: Math.min(552,app.height-20)
    modal: true
    focus: true
    padding: compact ? 12 : 16
    closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside
    background: Rectangle { radius: 8; color: library.t.panel; border.color: library.t.border }
    Overlay.modal: Rectangle { color: "#99060b10" }
    function resetEntry() {
        replaceKeys=false
        failure=""
        amount=current?.initial ?? 0
        frames=0
        if (current && !family) {
            const quick = ["rise","slidein","slideout","pop","pulse","drop","shake"]
            if (quick.includes(current.key))
                frames = Math.min(lengthFrames, Math.max(current.minFrames, Math.round(app.fps*0.6)))
        }
    }
    function show(section) {
        if (!canOpen || (section && !app.clipMode)) return
        oldFocus = app.activeFocusItem
        isClip = app.clipMode
        owner = subject.id
        session = s.session
        revision = s.revision
        switchFamily(section)
        resetEntry()
        open()
    }
    function switchFamily(section) {
        family=section
        search.clear()
        results.currentIndex=candidates.length ? 0 : -1
        results.positionViewAtBeginning()
        if (visible) search.forceActiveFocus()
    }
    function choose(index) {
        if (index >= 0 && index < results.count) {
            results.currentIndex=index
            results.positionViewAtIndex(index,ListView.Contain)
        }
    }
    function applyCurrent() {
        if (!ready) return
        const spec = current
        const isMove = family === 0
        const data = {id:owner,kind:spec.key,baseRevision:revision,baseSession:session}
        const first = channels[0]
        if (isMove) app.send("motionPreset",Object.assign(data,{frames,replace:replaceKeys}))
        else app.send("effect",Object.assign(data,{op:"add",amount:amount/spec.factor}))
        if (s.error) {
            failure = String(s.error)
            return
        }
        close()
        app.motion.clearSelection()
        app.motion.onlyAnimated=false
        if (isMove) app.motion.choose(first,true)
        applied(isMove)
    }
    onCurrentChanged: resetEntry()
    onOpened: search.forceActiveFocus(Qt.ShortcutFocusReason)
    onClosed: {
        if (oldFocus?.visible && oldFocus.enabled) oldFocus.forceActiveFocus(Qt.TabFocusReason)
        oldFocus=null
    }
    component Caption: Text {
        color: library.t.muted
        font.pixelSize: 12
        textFormat: Text.PlainText
        elide: Text.ElideRight
    }
    contentItem: ColumnLayout {
        spacing: library.compact ? 7 : 12
        RowLayout {
            spacing: 10
            Glyph { symbol:"spark"; ink:library.t.accent; implicitWidth:20 }
            Caption {
                text: qsTr("Animations et effets")
                font.pixelSize: library.compact ? 16 : 18
                font.weight: Font.DemiBold
                color: library.t.text
            }
            Caption {
                Layout.fillWidth: true
                horizontalAlignment: Text.AlignRight
                text: library.targetName + "   ·   " + library.lengthFrames + " " + qsTr("im")
            }
            Tool { symbol:"close"; compact:true; flat:true; hint:qsTr("Fermer"); onClicked:library.close() }
        }
        RowLayout {
            spacing: 6
            Repeater {
                model: library.families
                Tool {
                    required property int index
                    required property string modelData
                    objectName: "libraryGroup" + index
                    text: modelData
                    symbol: library.icons[index]
                    compact: library.compact
                    active: library.family===index
                    Accessible.checked: active
                    enabled: index===0 || library.isClip
                    hint: enabled ? modelData : qsTr("Sélectionnez un plan pour utiliser les effets.")
                    onClicked: library.switchFamily(index)
                }
            }
            Item { Layout.fillWidth: true }
            Field {
                id: search
                objectName: "librarySearch"
                Layout.preferredWidth: library.compact ? 198 : 225
                placeholderText: qsTr("Rechercher dans ce groupe")
                Accessible.name: placeholderText
                onTextChanged: {
                    results.currentIndex = library.candidates.length ? 0 : -1
                    results.positionViewAtBeginning()
                }
                onCanceled: library.close()
                Keys.onUpPressed: library.choose(results.currentIndex-1)
                Keys.onDownPressed: library.choose(results.currentIndex+1)
                Keys.onReturnPressed: library.applyCurrent()
                Keys.onEnterPressed: library.applyCurrent()
            }
        }
        RowLayout {
            Layout.fillHeight: true
            Layout.fillWidth: true
            spacing: library.compact ? 10 : 16
            Rectangle {
                radius: 5
                color: library.t.well
                Layout.preferredWidth: library.compact ? 235 : 268
                Layout.fillHeight: true
                ListView {
                    id: results
                    objectName: "libraryResults"
                    anchors.fill: parent
                    anchors.margins: 4
                    clip: true
                    boundsBehavior: Flickable.StopAtBounds
                    model: library.candidates
                    spacing: 2
                    highlightMoveDuration: 0
                    activeFocusOnTab: true
                    keyNavigationEnabled: true
                    Keys.onReturnPressed: library.applyCurrent()
                    Keys.onEnterPressed: library.applyCurrent()
                    ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }
                    delegate: T.AbstractButton {
                        id: row
                        required property int index
                        required property var modelData
                        readonly property bool selected: results.currentIndex===index
                        objectName: "libraryChoice_" + modelData.key
                        width: results.width-8
                        height: library.compact ? 32 : 38
                        focusPolicy: Qt.ClickFocus
                        hoverEnabled: true
                        Accessible.name: modelData.label
                        Accessible.description: modelData.about
                        Accessible.checked: selected
                        onClicked: { library.choose(index); results.forceActiveFocus() }
                        background: Rectangle {
                            color: row.selected ? library.t.selection : row.hovered ? library.t.raised : "transparent"
                            radius: 4
                            border.color: row.selected && results.activeFocus ? library.t.accent : "transparent"
                        }
                        contentItem: RowLayout {
                            spacing: 8
                            Image {
                                visible: row.modelData.family !== 0
                                Layout.leftMargin: 6
                                Layout.preferredWidth: library.compact ? 36 : 48
                                Layout.preferredHeight: library.compact ? 21 : 27
                                asynchronous: true
                                cache: false
                                fillMode: Image.PreserveAspectCrop
                                clip: true
                                source: visible && library.visible ? "image://frames/sample/effect/"+row.modelData.key+
                                    "/"+(row.modelData.initial/row.modelData.factor)+"/15" : ""
                            }
                            Glyph {
                                visible: row.modelData.family===0
                                Layout.leftMargin: 9
                                symbol: library.icons[row.modelData.family]
                                ink: row.selected ? library.t.accent : library.t.muted
                            }
                            Caption {
                                Layout.fillWidth: true
                                color: row.selected ? library.t.accent : library.t.text
                                font.pixelSize: 13
                                font.weight: row.selected ? Font.DemiBold : Font.Normal
                                text: row.modelData.label
                            }
                            Glyph { Layout.rightMargin: 8; visible:row.selected && !library.compact; symbol:"next"; ink:library.t.accent }
                        }
                    }
                }
                Caption { anchors.centerIn: parent; visible: !results.count; text: qsTr("Aucun résultat") }
            }
            LibraryPreview {
                Layout.fillWidth: true
                Layout.fillHeight: true
                panel: library
            }
        }
        Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: library.t.border }
        RowLayout {
            Layout.fillWidth: true
            spacing: 7
            Tool {
                id: replace
                objectName: "replaceMotionKeys"
                visible: library.conflicts.length>0 && !library.problem
                active: library.replaceKeys
                enabled: visible
                compact: true
                text: qsTr("Remplacer les clés")
                symbol: active ? "check" : "alert"
                tint: active ? library.t.accent : library.t.amber
                Accessible.checked: active
                onClicked: library.replaceKeys=!library.replaceKeys
            }
            Caption {
                Layout.fillWidth:true
                wrapMode: Text.WordWrap
                maximumLineCount: 2
                text: library.failure || library.problem || (replace.visible ?
                    library.conflicts.map(c => library.app.motion.descriptors[c].name).join(" · ") :
                    library.family ? qsTr("Ajout en fin de pile") : qsTr("Clés modifiables dans la courbe"))
                color: library.failure || library.problem ? library.t.danger : replace.visible ? library.t.amber : library.t.muted
            }
            Tool { text:qsTr("Annuler");onClicked:library.close() }
            Tool {
                objectName: "libraryApply"
                prominent: true
                enabled: library.ready
                text: library.family ? qsTr("Ajouter l’effet") : qsTr("Appliquer")
                onClicked: library.applyCurrent()
            }
        }
    }
}
