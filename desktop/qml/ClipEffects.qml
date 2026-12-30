pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ColumnLayout {
    id: stack
    objectName: "clipEffects"
    required property var app
    required property var catalog
    required property bool editable
    readonly property var t: app.theme
    readonly property var targetClip: app.clipItem
    readonly property var effects: targetClip?.look?.effects || []
    readonly property int count: effects.length
    readonly property int capacity: app.libraryData.capacity
    readonly property bool canAdd: editable && count < capacity
    readonly property bool menuOpen: app.creative?.visible ?? false
    spacing: 5

    function paste() {
        const state = app.state
        const payload = {id:targetClip.id, op:"paste", clipboard:state.clipboardToken,
            baseRevision:state.revision, baseSession:state.session, confirmed:count>0}
        const send = () => app.send("effect",payload)
        if (!count) { send(); return }
        app.dialogs.openPage("warning", qsTr("Remplacer les effets de ce plan ?"),
            qsTr("Remplacer les %1 effets du plan par les %2 effets copiés. L’ordre et les activations seront repris. Les réglages de base resteront inchangés.").arg(count).arg(state.copiedEffects),
            qsTr("Remplacer"),send)
    }
    function append(spec) {
        if (canAdd) apply("add",{kind:spec.key, amount:spec.initial / spec.factor},count)
    }
    function apply(op, fields, focusIndex = -1) {
        if (!editable || !targetClip) return
        const id = targetClip.id
        const session = app.state.session
        app.send("effect", Object.assign({id,op},fields))
        if (app.state.error || focusIndex < 0) return
        Qt.callLater(() => {
            if (!visible || id !== targetClip?.id || session !== app.state.session) return
            const target = count ? rows.itemAt(Math.min(focusIndex, count-1)) : null
            if (target) target.focusRow()
            else add.forceActiveFocus(Qt.TabFocusReason)
        })
    }

    RowLayout {
        Layout.fillWidth: true
        spacing: 6
        Tool {
            id: add
            objectName: "effectAdd"
            symbol: "add"
            text: qsTr("Ajouter un effet")
            compact: true
            enabled: stack.canAdd
            onClicked: stack.app.creative.show(1)
        }
        Text {
            Layout.fillWidth: true
            text: stack.count + "/" + stack.capacity
            horizontalAlignment: Text.AlignRight
            color: stack.count===stack.capacity ? stack.t.amber : stack.t.muted
            font.pixelSize: 12
            Accessible.name: qsTr("Pile d’effets du plan · %1/8").arg(stack.count)
        }
        Tool {
            objectName: "effectReset"
            enabled: stack.editable && stack.count>0
            compact: true
            symbol: "trash"
            flat: true
            danger: true
            hint: qsTr("Vider la pile d’effets de ce plan")
            onClicked: stack.apply("reset",{},0)
        }
    }
    RowLayout {
        Layout.fillWidth: true
        visible: stack.count > 0 || stack.app.state.copiedEffects > 0
        spacing: 4
        Tool {
            objectName: "effectCopy"
            Layout.fillWidth: true
            compact: true
            enabled: stack.count > 0
            text: qsTr("Copier")
            hint: qsTr("Copier la pile d’effets")
            onClicked: stack.app.send("copyEffects",{id:stack.targetClip.id})
        }
        Tool {
            objectName: "effectPaste"
            Layout.fillWidth: true
            compact: true
            enabled: stack.editable && stack.app.state.copiedEffects > 0
            text: stack.app.state.copiedEffects ? qsTr("Coller (%1)").arg(stack.app.state.copiedEffects) : qsTr("Coller")
            hint: qsTr("Coller les effets sur ce plan")
            onClicked: stack.paste()
        }
    }
    Text {
        Layout.fillWidth: true
        wrapMode: Text.WordWrap
        color: stack.t.muted
        font.pixelSize: 12
        visible: !stack.count || stack.count===stack.capacity
        text: !stack.count ? qsTr("Les effets s’appliquent de haut en bas. Désactivez un effet pour comparer.")
                           : qsTr("Retirez un effet pour en ajouter un autre.")
    }

    Repeater {
        id: rows
        // Garder le focus pendant les actualisations de l’image. Une ligne
        // occupe une position, les commandes ciblent toujours l’identifiant.
        model: stack.count
        ColumnLayout {
            id: row
            required property int index
            readonly property var effect: stack.effects[index]
            readonly property var spec: stack.catalog.find(s => s.key === effect?.kind) ?? stack.catalog[0]
            readonly property string label: (index+1) + " · " + spec.label
            Layout.fillWidth: true
            spacing: 3
            function focusRow() { toggle.forceActiveFocus(Qt.TabFocusReason) }
            Rectangle {
                Layout.fillWidth: true
                implicitHeight: 1
                color: stack.t.border
            }
            RowLayout {
                Layout.fillWidth: true
                spacing: 3
                Tool {
                    id: toggle
                    objectName: "effectToggle_" + row.index
                    symbol: active ? "eye" : "eyeOff"
                    active: !!row.effect?.enabled
                    Accessible.checked: active
                    compact: true
                    flat: true
                    enabled: stack.editable
                    hint: (active ? qsTr("Désactiver %1") : qsTr("Activer %1")).arg(row.label)
                    onClicked: stack.apply("enable",{effect:row.effect.id, enabled:!active})
                }
                Text {
                    Layout.fillWidth: true
                    text: row.label
                    color: toggle.active ? stack.t.text : stack.t.muted
                    font.pixelSize: 12
                    font.weight: Font.DemiBold
                    elide: Text.ElideRight
                }
                Tool {
                    objectName: "effectDuplicate_" + row.index
                    symbol: "copy"
                    compact: true
                    flat: true
                    enabled: stack.canAdd
                    hint: qsTr("Dupliquer %1").arg(row.label)
                    onClicked: stack.apply("duplicate",{effect:row.effect.id}, row.index+1)
                }
                Tool {
                    objectName: "effectRemove_" + row.index
                    symbol: "trash"
                    compact: true
                    flat: true
                    danger: true
                    enabled: stack.editable
                    hint: qsTr("Retirer %1").arg(row.label)
                    onClicked: stack.apply("remove",{effect:row.effect.id}, row.index)
                }
            }
            RowLayout {
                Layout.fillWidth: true
                spacing: 4
                ValueEditor {
                    objectName: "effectAmount_" + row.index
                    Layout.fillWidth: true
                    label: row.label
                    unit: row.spec.unit
                    minimum: row.spec.lo
                    maximum: row.spec.hi
                    decimals: 2
                    step: row.spec.step || 1
                    resetValue: row.spec.base || 0
                    enabled: stack.editable
                    value: (row.effect?.amount ?? 0)*row.spec.factor
                    readonly property string target: [stack.app.state.session,stack.targetClip?.id,row.effect?.id].join("/")
                    onTargetChanged: {
                        abort()
                        if (field.activeFocus) {
                            field.text = field.before
                            field.focus = false
                        }
                        sync()
                    }
                    onEdited: v => {
                        if (row.effect) stack.apply("set",{effect:row.effect.id,amount:v/row.spec.factor})
                    }
                }
                Tool {
                    objectName: "effectUp_" + row.index
                    symbol: "down"
                    rotation: 180
                    compact: true
                    enabled: stack.editable && row.index>0
                    hint: qsTr("Monter %1").arg(row.label)
                    onClicked: stack.apply("move",{effect:row.effect.id,index:row.index-1}, row.index-1)
                }
                Tool {
                    objectName: "effectDown_" + row.index
                    symbol: "down"
                    compact: true
                    enabled: stack.editable && row.index<stack.count-1
                    hint: qsTr("Descendre %1").arg(row.label)
                    onClicked: stack.apply("move",{effect:row.effect.id,index:row.index+1}, row.index+1)
                }
            }
        }
    }
}
