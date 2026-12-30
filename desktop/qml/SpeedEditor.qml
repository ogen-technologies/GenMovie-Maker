pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts

ColumnLayout {
    id: editor
    required property var app
    required property var previous
    readonly property var s: app.state
    readonly property var pose: app.clipItem
    readonly property var keys: pose?.speed || []
    readonly property real length: pose ? pose.end-pose.start : 0
    readonly property real frame: pose ? s.frame-pose.start : -1
    readonly property bool inside: frame>=0 && frame<length
    readonly property bool joined: !!pose?.transition || !!previous?.transition
    readonly property bool writable: !!pose && app.avEditable && !s.playing && !app.motion.editing
    readonly property bool editable: writable && !joined
    readonly property var exposed: keys.filter(k => k.at>=0 && k.at<length)
    readonly property var earlier: exposed.filter(k => k.at<frame)
    readonly property var next: exposed.find(k => k.at>frame)
    readonly property var activeKey: {
        let prior=null
        for (const k of keys) {
            if (k.at>frame) break
            prior=k
        }
        return prior
    }
    readonly property bool atKey: activeKey?.at===frame && inside
    readonly property int rate: activeKey?.rate ?? 100
    readonly property bool canSet: editable && inside && (atKey || keys.length<256)
    readonly property bool reversed: pose?.reverse_from_end ?? (keys[0]?.at<=0 && keys[0].rate===-100)
    signal showTransition(double id)
    spacing: 6

    // Temps local uniquement. Les clés masquées par un rognage ou une coupe
    // conservent leur décalage signé et leur contribution au parcours source.
    function gotoFrame(at) {
        if (pose) app.seek(pose.start+app.clamp(Math.round(at),0,length-1))
    }
    function submit(series,reverse=false) {
        if (!writable || (joined && series.length)) return
        const data={id:pose.id,keys:series}
        if (reverse) data.reverseFromEnd=true
        else if (!series.length && reversed) data.restoreFromEnd=true
        app.send("speed",data)
    }
    function setRate(value) {
        if (!canSet) return
        const n=Math.round(value)
        if (n===rate && atKey) return
        const series=keys.filter(k => k.at!==frame)
        series.push({at:frame,rate:n})
        series.sort((a,b) => a.at-b.at)
        submit(series,!keys.length && frame===0 && n===-100)
    }
    function toggleKey() {
        if (!canSet) return
        if (atKey) submit(keys.filter(k => k.at!==frame))
        else setRate(rate)
    }
    component Caption: Text {
        Layout.fillWidth: true
        color: editor.app.theme.muted
        font.pixelSize: 12
        wrapMode: Text.WordWrap
    }
    RowLayout {
        Layout.fillWidth: true
        visible: !editor.inside
        Caption { text: qsTr("Hors du plan") }
        Tool { text: qsTr("Rejoindre"); compact: true; onClicked: editor.gotoFrame(0) }
    }
    RowLayout {
        Layout.fillWidth: true
        visible: editor.joined
        Caption { text: qsTr("Retirez le fondu enchaîné pour modifier la vitesse."); color: editor.app.theme.amber }
        Tool {
            text: qsTr("Voir"); compact: true
            onClicked: editor.showTransition(editor.previous?.transition ? editor.previous.id : editor.pose.id)
        }
    }
    RowLayout {
        Layout.fillWidth: true
        spacing: 3
        Caption { text: qsTr("Image") }
        ValueEditor {
            objectName: "speedFrame"
            Layout.preferredWidth: 86
            label: qsTr("Image locale du plan")
            unit: qsTr("im"); decimals: 0
            minimum: 0; maximum: Math.max(0,editor.length-1)
            resetValue: 0
            value: editor.app.clamp(editor.frame,0,maximum)
            onEdited: v => editor.gotoFrame(v)
        }
        Tool {
            objectName: "speedPrevious"
            symbol: "back"; compact: true; flat: true
            hint: qsTr("Clé de vitesse précédente")
            enabled: editor.earlier.length>0
            onClicked: editor.gotoFrame(editor.earlier[editor.earlier.length-1].at)
        }
        Tool {
            objectName: "speedKey"
            symbol: editor.atKey ? "marked" : "key"; compact: true; flat: true
            tint: editor.keys.length ? editor.app.theme.amber : editor.app.theme.muted
            hint: editor.atKey ? qsTr("Retirer cette clé de vitesse") : qsTr("Ajouter une clé de vitesse")
            enabled: editor.canSet
            onClicked: editor.toggleKey()
        }
        Tool {
            objectName: "speedNext"
            symbol: "next"; compact: true; flat: true
            hint: qsTr("Clé de vitesse suivante")
            enabled: !!editor.next
            onClicked: editor.gotoFrame(editor.next.at)
        }
    }
    RowLayout {
        Layout.fillWidth: true
        Caption { text: qsTr("Vitesse"); color: editor.app.theme.text }
        ValueEditor {
            objectName: "speedRate"
            Layout.preferredWidth: 101
            label: qsTr("Vitesse à partir de cette image")
            unit: "%"; decimals: 0
            minimum: -400; maximum: 400; resetValue: 100
            value: editor.rate
            enabled: editor.canSet
            onEdited: v => editor.setRate(v)
        }
        Tool {
            objectName: "speedReset"
            symbol: "undo"; compact: true; flat: true
            hint: qsTr("Rétablir 100 % sur tout le plan et retirer toutes les clés, même masquées")
            enabled: editor.writable && editor.keys.length>0
            onClicked: editor.submit([])
        }
    }
    RowLayout {
        Layout.fillWidth: true
        Tool {
            objectName: "speedFreeze"
            Layout.fillWidth: true
            text: qsTr("Geler"); compact: true
            active: editor.rate===0 && editor.inside
            hint: qsTr("Arrêt sur image et silence jusqu’à la prochaine clé")
            enabled: editor.canSet && editor.rate!==0
            onClicked: editor.setRate(0)
        }
        Tool {
            objectName: "speedReverse"
            Layout.fillWidth: true
            text: editor.keys.length ? qsTr("100 % ici") : qsTr("Inverser le plan")
            compact: true
            hint: editor.keys.length ? qsTr("Reprendre la vitesse normale à cette image")
                                     : qsTr("Lire tout le plan à l’envers depuis sa fin")
            enabled: editor.keys.length ? editor.canSet && editor.rate!==100 : editor.editable
            onClicked: {
                if (editor.keys.length) editor.setRate(100)
                else editor.submit([{at:0,rate:-100}],true)
            }
        }
    }
    Caption {
        visible: editor.keys.length>0
        text: qsTr("Clés visibles · %1 sur %2").arg(editor.exposed.length).arg(editor.keys.length)
        color: editor.app.theme.amber
    }
    Caption {
        text: qsTr("De −400 à 400 % jusqu’à la prochaine clé. Une valeur négative lit à l’envers.")
    }
    Caption {
        visible: !!editor.pose?.linked_audio
        text: qsTr("La vitesse change la hauteur du son. À 0 %, l’image se fige et le son se coupe.")
    }
}
