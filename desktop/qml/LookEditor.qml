pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import QtQuick.Controls.Basic as Basic

ColumnLayout {
    id: editor
    required property var app
    readonly property var pose: app.clipItem
    readonly property var look: pose?.look || ({})
    readonly property int frames: pose ? pose.end-pose.start : 0
    readonly property bool editable: app.clipMode && !!pose && app.motion.editableFor("rotation")
    // Une composition purement graphique n'a pas de piste audio. Lors du
    // changement de définition, pose et piste peuvent disparaître séparément.
    readonly property bool audioEditable: editable && !!pose?.linked_audio &&
                                          app.routing.track(pose.track ?? 1)?.locked_audio === false
    readonly property bool menuOpen: blend.popup.visible || shape.popup.visible || effects.menuOpen
    readonly property var shapes: ["none","ellipse","rectangle"]
    readonly property var modes: ["normal","multiply","screen","add"]
    property int section: 0
    readonly property var groups: [
        [{key:"exposure",label:qsTr("Exposition"),unit:qsTr("IL"),lo:-3,hi:3,step:0.1},
         {key:"contrast",label:qsTr("Contraste"),unit:"%",lo:0,hi:200,base:100},
         {key:"temperature",label:qsTr("Température"),unit:"%",lo:-100,hi:100},
         {key:"saturation",label:qsTr("Saturation"),unit:"%",lo:0,hi:200,base:100},
         {key:"vignette",label:qsTr("Vignettage"),unit:"%",lo:0,hi:100},
         {key:"blur",label:qsTr("Flou"),unit:"px",lo:0,hi:32,integer:true},
         {key:"anchor_x",label:qsTr("Pivot X"),unit:"%",lo:0,hi:100,base:50},
         {key:"anchor_y",label:qsTr("Pivot Y"),unit:"%",lo:0,hi:100,base:50}],
        [{key:"fade_in",label:qsTr("Image · Entrée"),unit:qsTr("im"),lo:0,hi:frames,integer:true},
         {key:"fade_out",label:qsTr("Image · Sortie"),unit:qsTr("im"),lo:0,hi:frames,integer:true}]
            .concat(pose?.linked_audio ? [
             {key:"audio_in",label:qsTr("Son · Entrée"),unit:qsTr("im"),lo:0,hi:frames,integer:true,audio:true},
             {key:"audio_out",label:qsTr("Son · Sortie"),unit:qsTr("im"),lo:0,hi:frames,integer:true,audio:true}] : []),
        [{key:"mask_width",label:qsTr("Largeur"),unit:"%",lo:1,hi:200,base:75},
         {key:"mask_height",label:qsTr("Hauteur"),unit:"%",lo:1,hi:200,base:75},
         {key:"feather",label:qsTr("Contour doux"),unit:"%",lo:0,hi:100}]
    ]
    spacing: 6
    function patch(data) {
        if (editable) app.send("look", {id:pose.id,look:data})
    }
    function update(spec, v) {
        const data = {}
        if (spec.integer) v = Math.round(v)
        data[spec.key] = spec.unit === "%" ? v/100 : v
        patch(data)
    }
    function resetSection() {
        const data = {}
        for (const spec of groups[section]) {
            if (spec.audio && !audioEditable) continue
            data[spec.key] = (spec.base || 0) / (spec.unit === "%" ? 100 : 1)
        }
        if (section===0) data.blend="normal"
        if (section===2) { data.mask="none"; data.invert=false }
        patch(data)
    }
    component Caption: Text {
        Layout.fillWidth: true
        color: editor.app.theme.muted
        font.pixelSize: 12
        elide: Text.ElideRight
    }
    RowLayout {
        Layout.fillWidth: true
        spacing: 1
        Repeater {
            model: [qsTr("Image"),qsTr("Fondus"),qsTr("Masque"),qsTr("Pile")]
            Tool {
                required property int index
                required property string modelData
                objectName: "lookSection"+index
                Layout.fillWidth: true
                Layout.preferredWidth: implicitWidth-5
                compact: true; flat: true
                text: modelData
                active: editor.section === index
                Accessible.checked: active
                hint: index===3 ? qsTr("Pile d’effets du plan · %1/8").arg(effects.count) : ""
                tint: index===3 && effects.count ? editor.app.theme.accent : editor.app.theme.text
                onClicked: {
                    editor.section = index
                    if (index===2 && editor.app.motion.masked) editor.app.motion.choose("mask_x")
                }
            }
        }
        Tool {
            visible: editor.section!==3
            hint: qsTr("Réinitialiser cette section, conserver les courbes")
            enabled: editor.editable
            flat: true; compact: true; symbol: "undo"
            onClicked: editor.resetSection()
        }
    }
    RowLayout {
        Layout.fillWidth: true
        visible: editor.section===0
        Caption { text: qsTr("Fusion") }
        Basic.ComboBox {
            id: blend
            objectName: "look_blend"
            Layout.preferredWidth: 130
            implicitHeight: 30
            model: [qsTr("Normale"),qsTr("Produit"),qsTr("Écran"),qsTr("Addition")]
            currentIndex: editor.modes.indexOf(editor.look.blend || "normal")
            enabled: editor.editable
            Accessible.name: qsTr("Mode de fusion")
            onActivated: i => editor.patch({blend:editor.modes[i]})
        }
    }
    RowLayout {
        Layout.fillWidth: true
        visible: editor.section===2
        Basic.ComboBox {
            id: shape
            objectName: "look_mask"
            Layout.fillWidth: true
            implicitHeight: 30
            model: [qsTr("Aucun"),qsTr("Ellipse"),qsTr("Rectangle")]
            currentIndex: editor.shapes.indexOf(editor.look.mask || "none")
            enabled: editor.editable
            Accessible.name: qsTr("Forme du masque")
            onActivated: i => {
                editor.patch({mask:editor.shapes[i]})
                if (i>0 && !editor.app.state.error) editor.app.motion.choose("mask_x")
            }
        }
        Tool {
            text: qsTr("Inverser")
            active: !!editor.look.invert
            compact: true
            enabled: editor.editable && editor.app.motion.masked
            onClicked: editor.patch({invert:!editor.look.invert})
        }
    }
    Repeater {
        model: editor.groups[editor.section] || []
        RowLayout {
            id: row
            required property var modelData
            Layout.fillWidth: true
            visible: editor.section!==2 || editor.app.motion.masked
            Caption {
                text: row.modelData.label
                color: row.modelData.audio ? editor.app.theme.audio : editor.app.theme.muted
            }
            ValueEditor {
                objectName: "look_" + row.modelData.key
                Layout.preferredWidth: 103
                label: row.modelData.label
                unit: row.modelData.unit
                minimum: row.modelData.lo
                maximum: row.modelData.hi
                decimals: row.modelData.integer ? 0 : 2
                step: row.modelData.step || 1
                resetValue: row.modelData.base || 0
                enabled: row.modelData.audio ? editor.audioEditable : editor.editable
                value: editor.look[row.modelData.key] === undefined ? resetValue :
                    editor.look[row.modelData.key] * (unit === "%" ? 100 : 1)
                onEdited: v => editor.update(row.modelData,v)
            }
        }
    }
    ClipEffects {
        id: effects
        Layout.fillWidth: true
        visible: editor.section===3
        app: editor.app
        editable: editor.editable
        catalog: editor.app.libraryData.effects
    }
    Caption {
        visible: editor.section===2
        text: editor.app.motion.masked ? qsTr("Déplacez le centre dans le moniteur. Animez Masque X et Y dans les propriétés.")
                                      : qsTr("Choisissez une forme pour limiter la zone visible du plan.")
        wrapMode: Text.WordWrap
    }
}
