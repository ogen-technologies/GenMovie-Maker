pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import QtQuick.Controls.Basic as Basic

Flickable {
    id: panel
    required property var view
    readonly property var t: view.t
    readonly property var s: view.s
    readonly property bool menuOpen: presets.popup.visible
    readonly property var sizes: [[1080,1920],[1080,1080],[1920,1080],[1080,1350],[2520,1080]]
    readonly property int choice: sizes.findIndex(s => s[0]===view.targetWidth && s[1]===view.targetHeight)
    clip: true
    contentWidth: width
    contentHeight: stack.implicitHeight
    boundsBehavior: Flickable.StopAtBounds
    flickableDirection: Flickable.VerticalFlick
    Basic.ScrollBar.vertical: Basic.ScrollBar {}
    function focusCreate() { presets.forceActiveFocus(Qt.TabFocusReason) }
    function focusCancel() { cancelRemoval.forceActiveFocus(Qt.TabFocusReason) }
    Connections {
        target: panel.view
        function onCreatingChanged() { panel.contentY=0 }
        function onDeletionChanged() { panel.contentY=0 }
    }
    Connections {
        target: panel.view.app
        function onActiveFocusItemChanged() {
            if (!panel.visible) return
            const item=panel.view.app.activeFocusItem
            let node=item
            while (node && node!==stack) node=node.parent
            if (!node) return
            const y=item.mapToItem(stack,0,0).y
            if (y<panel.contentY) panel.contentY=Math.max(0,y-3)
            else if (y+item.height>panel.height+panel.contentY)
                panel.contentY=Math.min(panel.contentHeight-panel.height,y+item.height-panel.height+3)
        }
    }

    component Caption: Text {
        Layout.fillWidth: true
        textFormat: Text.PlainText
        color: panel.t.muted
        font.pixelSize: 12
        wrapMode: Text.WordWrap
    }
    component Heading: Caption {
        font.pixelSize: 14
        font.weight: Font.DemiBold
        color: panel.t.text
    }
    component Axis: RowLayout {
        id: axis
        required property string field
        required property string label
        readonly property real minimum: field==="zoom" ? 100 : 0
        readonly property real maximum: field==="zoom" ? 400 : 100
        readonly property real amount: panel.view.pose[field]*100
        Layout.fillWidth: true
        spacing: 5
        function patch(v) {
            const values={}
            values[field]=v/100
            return values
        }
        Caption {
            Layout.fillWidth: false
            Layout.preferredWidth: 68
            text: axis.label
            color: axis.enabled ? panel.t.text : panel.t.muted
            elide: Text.ElideRight
            wrapMode: Text.NoWrap
        }
        Basic.Slider {
            id: slider
            objectName: "variantSlider_"+axis.field
            Accessible.name: axis.label
            Layout.fillWidth: true
            Layout.minimumWidth: 44
            Layout.preferredWidth: 80
            implicitHeight: 28
            from: axis.minimum; to: axis.maximum
            stepSize: 0.1
            snapMode: Basic.Slider.SnapAlways
            value: axis.amount
            background: Rectangle {
                x: slider.leftPadding+slider.handle.width/2
                y: (slider.height-height)/2
                width: slider.availableWidth-slider.handle.width
                height: 4; radius: 2; color: panel.t.border
                Rectangle {
                    width: parent.width*slider.visualPosition
                    height: parent.height; radius: 2
                    color: slider.enabled ? panel.t.accent : panel.t.muted
                }
            }
            handle: Rectangle {
                x: slider.leftPadding+slider.visualPosition*(slider.availableWidth-width)
                y: (slider.height-height)/2
                implicitWidth: 15; implicitHeight: 15; radius: 8
                color: !slider.enabled ? panel.t.muted : slider.activeFocus ? panel.t.accent : panel.t.text
                border.width: 2
                border.color: slider.visualFocus ? panel.t.text : panel.t.well
            }
            onPressedChanged: {
                if (pressed) panel.view.begin()
                else panel.view.finish(true)
            }
            onMoved: {
                if (pressed) panel.view.update(axis.patch(value))
                else panel.view.change(axis.patch(value))
            }
        }
        ValueEditor {
            id: input
            objectName: "variantValue_"+axis.field
            Layout.preferredWidth: 84
            label: axis.label
            unit: "%"
            minimum: axis.minimum; maximum: axis.maximum
            value: axis.amount
            decimals: 2; step: 0.5
            resetValue: axis.field==="zoom" ? 100 : 50
            live: true
            onEdited: v => panel.view.change(axis.patch(v))
            onPreviewed: v => {
                if (panel.view.draft || panel.view.begin()) panel.view.update(axis.patch(v))
            }
            onFinished: apply => panel.view.finish(apply)
            Connections {
                target: panel.view
                function onCancelEdit() { input.abort() }
            }
        }
    }
    ColumnLayout {
        id: stack
        width: panel.width-6
        spacing: panel.view.compact ? 6 : 11
        ColumnLayout {
            visible: panel.view.creating
            Layout.fillWidth: true
            spacing: stack.spacing
            Heading { text: qsTr("Nouvelle variante") }
            Basic.ComboBox {
                id: presets
                objectName: "variantPreset"
                Layout.fillWidth: true
                implicitHeight: 31
                Accessible.name: qsTr("Format de sortie")
                model: [qsTr("Portrait 9:16"),qsTr("Carré 1:1"),qsTr("Paysage 16:9"),
                        qsTr("Portrait 4:5"),qsTr("Panoramique 21:9")]
                currentIndex: panel.choice
                displayText: panel.choice<0 ? qsTr("Sur mesure") : currentText
                onActivated: i => panel.view.target(panel.sizes[i][0],panel.sizes[i][1])
            }
            RowLayout {
                Layout.fillWidth: true
                ValueEditor {
                    objectName: "variantWidth"
                    Layout.fillWidth: true
                    label: qsTr("Largeur de sortie")
                    unit: "px"; decimals: 0; step: 2
                    minimum: 2; maximum: 8192
                    value: panel.view.targetWidth
                    onEdited: v => panel.view.targetWidth=Math.round(v)
                }
                Text { text: "×"; color: panel.t.muted }
                ValueEditor {
                    objectName: "variantHeight"
                    Layout.fillWidth: true
                    label: qsTr("Hauteur de sortie")
                    unit: "px"; decimals: 0; step: 2
                    minimum: 2; maximum: 8192
                    value: panel.view.targetHeight
                    onEdited: v => panel.view.targetHeight=Math.round(v)
                }
            }
            Caption {
                color: panel.view.validSize ? panel.t.muted : panel.t.amber
                text: !panel.view.validSize ? qsTr("Dimensions paires requises, 16 777 216 pixels au maximum.")
                    : panel.view.matching ? qsTr("Ce format existe déjà. Vous retrouverez son cadrage et ses clés.")
                    : qsTr("Le montage, les titres et le son restent liés à l’original. Seul le cadre de sortie change.")
            }
            RowLayout {
                Layout.fillWidth: true
                Tool {
                    compact: panel.view.compact
                    flat: true
                    text: qsTr("Annuler")
                    onClicked: panel.view.cancelStep()
                }
                Tool {
                    objectName: "variantCreate"
                    Layout.fillWidth: true
                    compact: panel.view.compact
                    prominent: true
                    enabled: panel.view.canCreate
                    text: panel.view.matching ? qsTr("Activer") : qsTr("Créer")
                    onClicked: panel.view.create()
                }
            }
        }
        ColumnLayout {
            visible: !!panel.view.deletion
            Layout.fillWidth: true
            spacing: stack.spacing
            Heading { text: qsTr("Supprimer cette variante ?") }
            Caption {
                text: qsTr("La sortie %1 et ses clés de cadrage seront retirées. L’original et les autres variantes resteront intacts.")
                    .arg(panel.view.sizeText(panel.view.app.outputFormat))
            }
            Tool {
                id: cancelRemoval
                objectName: "variantCancelDelete"
                Layout.fillWidth: true
                text: qsTr("Conserver")
                onClicked: panel.view.deletion=null
            }
            Tool {
                objectName: "variantConfirmDelete"
                Layout.fillWidth: true
                danger: true
                enabled: !panel.s.readOnly && !!panel.view.current(panel.view.deletion)
                text: qsTr("Supprimer la variante")
                onClicked: panel.view.remove()
            }
        }
        ColumnLayout {
            Layout.fillWidth: true
            spacing: stack.spacing
            visible: !panel.view.creating && !panel.view.deletion && !!panel.view.active
            RowLayout {
                Layout.fillWidth: true
                Heading { text: qsTr("Cadrage") }
                Tool {
                    objectName: "variantCenter"
                    compact: true
                    text: qsTr("Recentrer")
                    hint: qsTr("Recentrer cette image et rétablir le zoom à 100 %")
                    enabled: panel.view.canKey && !panel.view.draft
                    onClicked: panel.view.change(panel.view.centered)
                }
            }
            Axis { field: "zoom"; label: qsTr("Zoom"); enabled: panel.view.canKey }
            Axis { field: "x"; label: qsTr("Horizontal"); enabled: panel.view.canKey && panel.view.canMoveX }
            Axis { field: "y"; label: qsTr("Vertical"); enabled: panel.view.canKey && panel.view.canMoveY }
            Caption {
                text: panel.s.readOnly ? qsTr("Le projet est en lecture seule.")
                    : !panel.view.canKey ? qsTr("Limite de 4 096 clés atteinte. Retirez une clé pour en créer une autre.")
                    : qsTr("Déplacez le cadre ou ajustez ses valeurs. Chaque modification pose une clé à cette image.")
            }
            Caption {
                visible: !panel.view.compact
                text: qsTr("La transition entre deux clés est douce. Avant la première et après la dernière, le cadrage reste fixe.")
            }
        }
        ColumnLayout {
            Layout.fillWidth: true
            spacing: stack.spacing
            visible: !panel.view.active && !panel.view.creating
            Heading { text: qsTr("Montage original") }
            Caption {
                text: panel.s.readOnly ? qsTr("Enregistrez une copie du projet pour créer une variante.")
                    : panel.s.variants.length>=8 ? qsTr("Huit variantes enregistrées. Choisissez une sortie pour modifier son cadrage.")
                    : qsTr("Choisissez une sortie existante ou créez une variante avec un cadrage indépendant.")
            }
            Tool {
                visible: !panel.s.readOnly && panel.s.variants.length<8
                Layout.fillWidth: true
                text: qsTr("Créer une variante")
                onClicked: panel.view.createPage()
            }
        }
    }
}
