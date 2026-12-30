pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import QtQuick.Controls.Basic as Basic
import QtQuick.Dialogs

ColumnLayout {
    id: editor
    required property var app
    readonly property var title: app.titleItem
    readonly property var style: title?.graphic || ({})
    readonly property bool editable: !!title && app.titleEditable && !app.clipMode
    readonly property bool menuOpen: types.popup.visible || alignment.popup.visible || picker.visible || pathEditor.dragging ||
                                     parents.opened || mattes.opened
    readonly property var kinds: ["text","caption","rectangle","ellipse","bezier","null"]
    readonly property var labels: [qsTr("Texte"),qsTr("Sous-titre"),qsTr("Rectangle"),qsTr("Ellipse"),qsTr("Bézier"),qsTr("Objet nul")]
    readonly property string kind: style.kind || "text"
    readonly property bool shape: !["text","caption"].includes(kind)
    readonly property bool guide: kind==="null"
    readonly property var catalog: visible && !!title ? app.state.relations : []
    readonly property bool isMatte: catalog.some(t => t.matte===title?.id)
    readonly property var selectableKinds: isMatte ? ["rectangle","ellipse","bezier"]
        : style.matte ? kinds.filter(k => k!=="null") : kinds
    readonly property var choices: {
        const downstream = new Map()
        const hidden = new Set([title?.id])
        const todo = [title?.id]
        // Exclure les descendants transitifs des deux types de lien. Le
        // domaine valide à nouveau le graphe avant toute modification.
        for (const t of catalog) {
            for (const id of [t.parent,t.matte]) {
                if (!id) continue
                if (!downstream.has(id)) downstream.set(id,[])
                downstream.get(id).push(t.id)
            }
        }
        while (todo.length) {
            const id=todo.pop()
            for (const child of downstream.get(id) || []) {
                if (hidden.has(child)) continue
                hidden.add(child)
                todo.push(child)
            }
        }
        const none={id:null,label:qsTr("Aucun")}
        const parentItems=[none], matteItems=[none]
        for (const t of catalog) {
            if (hidden.has(t.id)) continue
            const entry={id:t.id,label:t.id+" · "+t.name.replace(/[\n\r]+/g," ")}
            parentItems.push(entry)
            if (!t.matte && ["rectangle","ellipse","bezier"].includes(t.kind)) matteItems.push(entry)
        }
        return {parents:parentItems,mattes:matteItems}
    }
    readonly property var source: style.matte ? app.state.titles.find(t => t.id===style.matte) : null
    readonly property bool matteInRange: !!source && source.start<=app.state.frame && source.end>app.state.frame
    readonly property string label: labels[kinds.indexOf(kind)] || labels[0]
    readonly property var alignments: ["left","center","right"]
    readonly property color ink: app.theme.muted
    readonly property var identity: ({rotation:0,scale_x:1,scale_y:1,anchor_x:0,anchor_y:0})
    readonly property bool transformed: Object.keys(identity).some(k => (style[k] ?? identity[k]) !== identity[k])
    spacing: 6
    function change(key,value) {
        if (!editable) return
        const data = Object.assign({},style)
        if (typeof key === "string") data[key] = value
        else Object.assign(data,key)
        app.send("graphic",{id:title.id,graphic:data})
    }
    function editColor(key) {
        picker.field=key
        picker.titleId=title.id
        const values = style[key] || [255,255,255]
        picker.selectedColor=Qt.rgba(values[0]/255,values[1]/255,values[2]/255,1)
        picker.open()
    }
    ColorDialog {
        id: picker
        property string field: "fill"
        property double titleId: 0
        title: field==="stroke" ? qsTr("Couleur du contour") : qsTr("Couleur de remplissage")
        onAccepted: {
            if (titleId!==editor.title?.id) return
            const c=selectedColor
            editor.change(field,[c.r,c.g,c.b].map(n => Math.round(n*255)))
        }
    }
    component Caption: Text {
        Layout.fillWidth: true
        color: editor.ink
        font.pixelSize: 12
        elide: Text.ElideRight
    }
    component TransformInput: ValueEditor {
        required property string channel
        readonly property bool percentage: channel.startsWith("scale_")
        readonly property real multiplier: percentage ? 100 : 1
        objectName: "graphic_" + channel
        Component.onCompleted: field.objectName = objectName + "_input"
        Layout.fillWidth: true
        Layout.minimumWidth: 80
        Layout.preferredWidth: 98
        enabled: editor.editable
        decimals: 2
        unit: percentage ? "%" : channel === "rotation" ? "°" : "px"
        minimum: percentage ? 1 : channel === "rotation" ? -3600 : -8192
        maximum: percentage ? 1600 : -minimum
        resetValue: editor.identity[channel] * multiplier
        value: (editor.style[channel] ?? editor.identity[channel]) * multiplier
        onEdited: v => editor.change(channel,v/multiplier)
    }
    component Relation: RowLayout {
        id: relation
        required property string field
        required property string label
        required property var items
        readonly property bool opened: refs.popup.visible
        readonly property double linkedId: editor.style[field] || 0
        readonly property var linked: linkedId ? editor.app.state.titles.find(t => t.id===linkedId) : null
        Layout.fillWidth: true
        spacing: 4
        Caption { text: relation.label }
        Basic.ComboBox {
            id: refs
            objectName: "graphic_"+relation.field
            Accessible.name: relation.label
            Layout.preferredWidth: 134
            implicitHeight: 30
            model: relation.items
            textRole: "label"
            currentIndex: relation.items.findIndex(t => (t.id || 0)===relation.linkedId)
            enabled: editor.editable && relation.items.length>1
            onActivated: i => {
                const next=relation.items[i]
                if (next && (next.id || 0)!==relation.linkedId) {
                    editor.change(relation.field,next.id)
                    if (editor.app.state.error) currentIndex=Qt.binding(
                        () => relation.items.findIndex(t => (t.id || 0)===relation.linkedId))
                }
            }
        }
        Tool {
            symbol: "link"; compact: true; flat: true
            enabled: !!relation.linked
            hint: qsTr("Sélectionner le calque lié")
            onClicked: {
                const item=relation.linked
                if (!item) return
                editor.app.selectTitle(item.id)
                const n=editor.app.state.frame
                if (n<item.start || n>=item.end) editor.app.seek(item.start)
            }
        }
    }
    component ColorRow: RowLayout {
        id: swatch
        required property string field
        required property string label
        readonly property var rgb: editor.style[field] || (field==="fill" ? [255,255,255] : [0,0,0])
        readonly property string hex: "#" + rgb.map(c => ("0"+c.toString(16)).slice(-2)).join("").toUpperCase()
        Layout.fillWidth: true
        Caption { text: swatch.label }
        Tool {
            objectName: "color_"+swatch.field
            hint: swatch.label
            enabled: editor.editable
            onClicked: editor.editColor(swatch.field)
            Rectangle {
                anchors.fill: parent; anchors.margins: 5
                color: swatch.hex
                border.color: editor.ink
                radius: 3
            }
        }
        Field {
            id: input
            objectName: "hex_"+swatch.field
            Accessible.name: swatch.label + qsTr(" en hexadécimal")
            Layout.preferredWidth: 94
            enabled: editor.editable
            maximumLength: 7
            font.family: "monospace"
            validator: RegularExpressionValidator { regularExpression: /#?[a-fA-F0-9]{6}/ }
            Binding on text {
                when: !input.activeFocus
                value: swatch.hex
                restoreMode: Binding.RestoreNone
            }
            onCommitted: raw => {
                if (/^#?[a-fA-F0-9]{6}$/.test(raw))
                    editor.change(swatch.field,raw.replace("#","").match(/../g).map(c => parseInt(c,16)))
            }
        }
    }
    RowLayout {
        Layout.fillWidth: true
        Caption { text: qsTr("Type") }
        Basic.ComboBox {
            id: types
            objectName: "graphicKind"
            Accessible.name: qsTr("Type du calque graphique")
            Layout.preferredWidth: 148
            implicitHeight: 30
            model: editor.selectableKinds.map(k => editor.labels[editor.kinds.indexOf(k)])
            currentIndex: editor.selectableKinds.indexOf(editor.kind)
            enabled: editor.editable
            onActivated: i => editor.change("kind",editor.selectableKinds[i])
        }
    }
    Relation {
        id: parents
        field: "parent"; label: qsTr("Parent")
        items: editor.choices.parents
    }
    Relation {
        id: mattes
        field: "matte"; label: qsTr("Cache α")
        items: editor.choices.mattes
        visible: !editor.guide && !editor.isMatte
    }
    Caption {
        visible: !!editor.style.parent
        text: qsTr("Position dans le cadre · %1 × %2 px").arg(Math.round(editor.app.state.values.world_x || 0))
            .arg(Math.round(editor.app.state.values.world_y || 0))
        color: editor.app.theme.accent
        wrapMode: Text.WordWrap
    }
    Caption {
        visible: editor.guide || editor.isMatte || !!editor.style.matte
        text: editor.guide ? qsTr("Repère invisible au rendu. Ses transformations s’appliquent aux enfants.")
            : editor.isMatte ? qsTr("Forme utilisée comme cache, masquée au rendu.")
            : editor.matteInRange ? qsTr("La forme liée détermine la zone visible.")
            : qsTr("Hors de la plage du cache, ce calque est transparent.")
        color: editor.style.matte && !editor.matteInRange ? editor.app.theme.amber : editor.ink
        wrapMode: Text.WordWrap
    }
    Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: editor.app.theme.grid }
    RowLayout {
        Layout.fillWidth: true
        spacing: 4
        Caption { text: angle.label }
        TransformInput {
            id: angle
            channel: "rotation"
            label: qsTr("Rotation horaire")
            Layout.maximumWidth: 104
        }
        Tool {
            objectName: "graphicResetTransform"
            symbol: "undo"; compact: true; flat: true
            hint: qsTr("Réinitialiser la rotation, l’échelle et l’ancre")
            enabled: editor.editable && editor.transformed
            onClicked: editor.change(editor.identity)
        }
    }
    GridLayout {
        Layout.fillWidth: true
        columns: 3
        columnSpacing: 4
        rowSpacing: 4
        Item {}
        Caption { text: "X"; horizontalAlignment: Text.AlignHCenter }
        Caption { text: "Y"; horizontalAlignment: Text.AlignHCenter }
        Caption { text: qsTr("Échelle"); Layout.fillWidth: false }
        TransformInput { channel: "scale_x"; label: qsTr("Échelle X") }
        TransformInput { channel: "scale_y"; label: qsTr("Échelle Y") }
        Caption { text: qsTr("Ancre"); Layout.fillWidth: false }
        TransformInput { channel: "anchor_x"; label: qsTr("Ancre X depuis le centre") }
        TransformInput { channel: "anchor_y"; label: qsTr("Ancre Y depuis le centre") }
    }
    Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: editor.app.theme.grid; visible: !editor.guide }
    ColorRow { field: "fill"; label: editor.shape ? qsTr("Fond") : qsTr("Texte"); visible: !editor.guide }
    ColorRow { field: "stroke"; label: qsTr("Contour"); visible: editor.shape && !editor.guide }
    RowLayout {
        Layout.fillWidth: true
        visible: editor.shape && !editor.guide
        Caption { text: qsTr("Épaisseur") }
        ValueEditor {
            objectName: "graphicStroke"
            label: qsTr("Épaisseur du contour")
            Layout.preferredWidth: 103
            minimum: 0; maximum: 64; resetValue: 0; unit: "px"
            decimals: 2; enabled: editor.editable
            value: editor.style.stroke_width ?? 0
            onEdited: v => editor.change("stroke_width",v)
        }
    }
    RowLayout {
        Layout.fillWidth: true
        visible: editor.shape && !editor.guide
        Caption { text: qsTr("Largeur / hauteur") }
        ValueEditor {
            objectName: "graphicAspect"
            label: qsTr("Rapport largeur sur hauteur")
            Layout.preferredWidth: 103
            minimum: 0.1; maximum: 10; resetValue: 1; unit: "×"
            decimals: 3; step: 0.05; enabled: editor.editable
            value: editor.style.aspect ?? 1
            onEdited: v => editor.change("aspect",v)
        }
    }
    RowLayout {
        Layout.fillWidth: true
        visible: !editor.shape
        Caption { text: qsTr("Alignement") }
        Basic.ComboBox {
            id: alignment
            objectName: "graphicAlign"
            Accessible.name: qsTr("Alignement du texte")
            Layout.preferredWidth: 121
            implicitHeight: 30
            model: [qsTr("Gauche"),qsTr("Centre"),qsTr("Droite")]
            currentIndex: editor.alignments.indexOf(editor.style.align || "center")
            enabled: editor.editable
            onActivated: i => editor.change("align",editor.alignments[i])
        }
    }
    RowLayout {
        Layout.fillWidth: true
        visible: !editor.shape
        Caption { text: qsTr("Espacement") }
        ValueEditor {
            objectName: "graphicTracking"
            label: qsTr("Espacement en pourcentage de la taille")
            Layout.preferredWidth: 103
            minimum: -10; maximum: 100; resetValue: 0; unit: "%"
            decimals: 2; enabled: editor.editable
            value: (editor.style.tracking ?? 0)*100
            onEdited: v => editor.change("tracking",v/100)
        }
    }
    Caption {
        visible: editor.kind==="caption"
        text: qsTr("Ce calque est inclus dans l’export SRT.")
        wrapMode: Text.WordWrap
    }
    BezierEditor {
        id: pathEditor
        app: editor.app
        style: editor.style
        visible: editor.kind==="bezier"
        enabled: editor.editable
        Layout.fillWidth: true
        onEdited: path => editor.change("path",path)
    }
}
