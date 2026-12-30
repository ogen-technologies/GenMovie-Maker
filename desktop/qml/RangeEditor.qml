pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

Popup {
    id: editor
    objectName: "rangeEditor"
    required property var app
    readonly property var t: app.theme
    readonly property var s: app.state
    property Item oldFocus: null
    property var context: null
    readonly property bool current: !!context && context.session === s.session
        && context.revision === s.revision && context.breadcrumb === s.breadcrumb
        && context.duration === app.duration && context.drop === app.dropFrame
        && context.num === s.format.fps[0] && context.den === s.format.fps[1]
    readonly property real first: entry.frame
    readonly property real last: exitMark.frame
    readonly property real playhead: visible ? s.frame : 0
    readonly property bool valid: current && entry.inBounds && exitMark.inBounds && last >= first
    readonly property real count: valid ? last - first + 1 : 0
    readonly property string problem: {
        if (!entry.inBounds || !exitMark.inBounds)
            return qsTr("Saisissez une image de 0 à %1 ou un code temporel valide.").arg(app.duration - 1)
        if (last < first) return qsTr("La sortie doit être égale ou postérieure à l’entrée.")
        return ""
    }

    parent: Overlay.overlay
    anchors.centerIn: parent
    width: Math.min(610, app.width - 32)
    padding: 18
    modal: true
    focus: true
    closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside
    background: Rectangle { radius: 6; color: editor.t.panel; border.color: editor.t.border }

    function present() {
        if (visible) return
        oldFocus = app.activeFocusItem
        context = { session: s.session, revision: s.revision, breadcrumb: s.breadcrumb,
                    duration: app.duration, drop: app.dropFrame,
                    num: s.format.fps[0], den: s.format.fps[1] }
        entry.input.text = app.tc(app.rangeIn)
        exitMark.input.text = app.tc(app.rangeEnd - 1)
        open()
    }
    // La sortie affichée est incluse. Seule la validation convertit les
    // deux saisies en un intervalle [début, fin[ pour la séquence.
    function apply(action) {
        if (!visible || !current) return
        if (!valid) {
            const field = !entry.inBounds ? entry.input : exitMark.input
            field.forceActiveFocus(Qt.TabFocusReason)
            field.selectAll()
            return
        }
        if (!app.workRange.setBounds(first, last + 1)) return
        close()
        if (action === "fit") app.fitRange()
        if (action === "play" || action === "loop") app.playRange(action === "loop")
    }
    onCurrentChanged: if (visible && !current) close()
    onOpened: {
        entry.input.forceActiveFocus(Qt.ShortcutFocusReason)
        entry.input.selectAll()
    }
    onClosed: {
        context = null
        if (oldFocus?.visible && oldFocus.enabled) oldFocus.forceActiveFocus(Qt.TabFocusReason)
        oldFocus = null
    }

    component Caption: Text {
        font.pixelSize: 12
        color: editor.t.muted
        textFormat: Text.PlainText
        elide: Text.ElideRight
    }
    component Boundary: ColumnLayout {
        id: mark
        required property bool isEntry
        readonly property alias input: value
        readonly property alias atHead: head
        readonly property real frame: editor.app.frameNumber(value.text)
        readonly property bool inBounds: Number.isSafeInteger(frame)
            && frame >= 0 && frame < editor.app.duration
        readonly property string label: isEntry ? qsTr("Entrée") : qsTr("Sortie incluse")
        spacing: 5
        Layout.fillWidth: true
        function setFrame(n) {
            if (n < 0 || n >= editor.app.duration) return
            value.text = /^\d+$/.test(value.text.trim()) ? String(n) : editor.app.tc(n)
        }
        function stepBy(delta) {
            if (inBounds) setFrame(frame + delta)
        }
        RowLayout {
            Caption {
                text: mark.label
                color: editor.t.text
                font.pixelSize: 13
                font.weight: Font.DemiBold
            }
            Caption {
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                text: mark.inBounds ? qsTr("Image %1").arg(mark.frame) : ""
            }
            Tool {
                id: head
                objectName: mark.isEntry ? "rangeInAtHead" : "rangeOutAtHead"
                compact: true
                symbol: "cursor"
                iconSize: 14
                text: qsTr("Tête")
                hint: mark.isEntry ? qsTr("Placer l’entrée à la tête de lecture")
                                   : qsTr("Placer la sortie à la tête de lecture")
                KeyNavigation.tab: mark.isEntry ? exitMark.atHead : play
                onClicked: mark.setFrame(editor.playhead)
            }
        }
        RowLayout {
            spacing: 5
            Tool {
                symbol: "minus"
                focusPolicy: Qt.ClickFocus
                enabled: mark.inBounds && mark.frame > 0
                hint: mark.isEntry ? qsTr("Reculer l’entrée d’une image") : qsTr("Reculer la sortie d’une image")
                onClicked: mark.stepBy(-1)
            }
            Field {
                id: value
                objectName: mark.isEntry ? "rangeFirst" : "rangeLast"
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                horizontalAlignment: TextInput.AlignHCenter
                font.family: "monospace"
                font.pixelSize: 16
                color: mark.inBounds ? editor.t.text : editor.t.danger
                Accessible.name: mark.label
                Accessible.description: feedback.text
                // Tab passe directement d’un champ à l’autre. Les flèches
                // remplacent les deux boutons de pas sans quitter le champ.
                KeyNavigation.tab: mark.isEntry ? exitMark.input : entry.atHead
                Keys.onUpPressed: mark.stepBy(1)
                Keys.onDownPressed: mark.stepBy(-1)
                Keys.onReturnPressed: event => { if (!event.isAutoRepeat) editor.apply("save") }
                Keys.onEnterPressed: event => { if (!event.isAutoRepeat) editor.apply("save") }
                onCanceled: editor.close()
            }
            Tool {
                symbol: "add"
                focusPolicy: Qt.ClickFocus
                enabled: mark.inBounds && mark.frame < editor.app.duration - 1
                hint: mark.isEntry ? qsTr("Avancer l’entrée d’une image") : qsTr("Avancer la sortie d’une image")
                onClicked: mark.stepBy(1)
            }
        }
    }

    contentItem: ColumnLayout {
        spacing: 14
        RowLayout {
            spacing: 10
            Glyph { symbol: "fit"; ink: editor.t.accent; implicitWidth: 19 }
            Caption {
                text: qsTr("Plage de travail")
                color: editor.t.text
                font.pixelSize: 17
                font.weight: Font.DemiBold
            }
            Caption {
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                text: editor.s.name
                horizontalAlignment: Text.AlignRight
            }
            Caption {
                readonly property var language: Qt.locale(editor.app.currentLanguage === "en" ? "en_US" : "fr_FR")
                text: qsTr("%1 i/s").arg(editor.app.fps.toLocaleString(language, "f",
                    Number.isInteger(editor.app.fps) ? 0 : 3)) + (editor.app.dropFrame ? " DF" : "")
            }
        }
        RowLayout {
            spacing: 22
            Boundary { id: entry; isEntry: true }
            Boundary { id: exitMark; isEntry: false }
        }
        ColumnLayout {
            spacing: 8
            Rectangle {
                id: overview
                objectName: "rangePreview"
                Layout.fillWidth: true
                Layout.preferredHeight: 24
                color: editor.t.well
                border.color: editor.t.grid
                radius: 3
                readonly property real scaleX: width / Math.max(1, editor.app.duration)
                Rectangle {
                    visible: editor.valid
                    x: Math.min(parent.width - width, Math.round(editor.first * overview.scaleX))
                    width: Math.min(parent.width, Math.max(2, Math.round(editor.count * overview.scaleX)))
                    height: parent.height
                    radius: 2
                    color: editor.t.selection
                    border.color: editor.t.accent
                }
                Repeater {
                    model: 19
                    Rectangle {
                        required property int index
                        x: Math.round((index + 1) * overview.width / 20)
                        anchors.bottom: parent.bottom
                        width: 1
                        height: (index + 1) % 5 ? 4 : 9
                        color: editor.t.muted
                        opacity: 0.6
                    }
                }
                Rectangle {
                    color: editor.t.amber
                    x: Math.min(parent.width - width, Math.round(editor.playhead * overview.scaleX))
                    y: -2
                    width: 2
                    height: parent.height + 4
                    Rectangle { anchors.horizontalCenter: parent.horizontalCenter; width: 6; height: 6; color: parent.color }
                }
            }
            RowLayout {
                Layout.fillWidth: true
                spacing: 8
                Caption { text: qsTr("Tête"); color: editor.t.amber }
                Caption { text: editor.app.tc(editor.playhead); font.family: "monospace"; color: editor.t.text }
                Item { Layout.fillWidth: true }
                Caption { text: qsTr("Durée") }
                Caption {
                    text: editor.valid ? editor.app.tc(editor.count) : "—"
                    font.family: "monospace"
                    font.weight: Font.DemiBold
                    font.pixelSize: 14
                    color: editor.t.accent
                }
                Caption {
                    objectName: "rangeCount"
                    text: !editor.valid ? "" : editor.count === 1 ? qsTr("1 image") : qsTr("%1 images").arg(editor.count)
                }
            }
            Caption {
                id: feedback
                objectName: "rangeFeedback"
                Layout.fillWidth: true
                text: editor.problem || qsTr("Numéro d’image ou code temporel. ↑ ↓ pour ajuster d’une image.")
                color: editor.problem ? editor.t.controlDanger : editor.t.muted
            }
        }
        Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: editor.t.border }
        RowLayout {
            spacing: 8
            Tool {
                id: play
                objectName: "rangePlay"
                text: qsTr("Lire")
                symbol: "play"
                hint: qsTr("Appliquer et lire la plage")
                enabled: editor.valid
                KeyNavigation.tab: loopButton
                onClicked: editor.apply("play")
            }
            Tool {
                id: loopButton
                objectName: "rangeLoop"
                text: qsTr("Boucle")
                symbol: "loop"
                hint: qsTr("Appliquer et lire la plage en boucle")
                enabled: editor.valid
                KeyNavigation.tab: fitButton
                onClicked: editor.apply("loop")
            }
            Tool {
                id: fitButton
                objectName: "rangeFit"
                text: qsTr("Cadrer")
                symbol: "fit"
                hint: qsTr("Appliquer et cadrer la plage dans la timeline")
                enabled: editor.valid
                KeyNavigation.tab: cancelButton
                onClicked: editor.apply("fit")
            }
            Item { Layout.fillWidth: true }
            Tool {
                id: cancelButton
                objectName: "rangeCancel"
                text: qsTr("Annuler")
                KeyNavigation.tab: applyButton
                onClicked: editor.close()
            }
            Tool {
                id: applyButton
                objectName: "rangeApply"
                text: qsTr("Appliquer")
                symbol: "check"
                prominent: true
                enabled: editor.valid
                KeyNavigation.tab: entry.input
                onClicked: editor.apply("save")
            }
        }
    }
}
