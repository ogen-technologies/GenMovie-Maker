pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import "Timecode.js" as Timecode

Rectangle {
    id: bar
    required property var app
    readonly property var s: app.state
    readonly property var t: app.theme
    readonly property bool preview: app.fullMonitor
    readonly property bool dropAvailable: Timecode.supportsDropFrame(s.format.fps)
    readonly property bool tight: width < (s.breadcrumb ? 1180 : 990) + (dropAvailable ? 54 : 0)
    readonly property bool stackClocks: !!s.breadcrumb && width < 885
    readonly property string localLabel: s.localFrame == null ? qsTr("Hors instance") : qsTr("Local  ") + app.tc(s.localFrame)
    color: preview ? "transparent" : t.panel
    objectName: "transport"
    RowLayout {
        anchors.fill: parent
        anchors.leftMargin: bar.preview ? 0 : 10
        anchors.rightMargin: bar.preview ? 0 : 10
        spacing: bar.dropAvailable && bar.width < 750 ? 2 : bar.tight ? 4 : 7
        Tool {
            objectName: "toggleBin"
            visible: !bar.preview
            symbol: "bin"
            hint: qsTr("Afficher ou masquer le chutier")
            active: bar.app.showBin
            flat: true
            onClicked: bar.app.toggleBin()
        }
        Tool { symbol: "undo"; hint: qsTr("Annuler   Ctrl+Z"); flat: true; visible: !bar.preview; enabled: bar.s.canUndo; onClicked: bar.app.send("undo") }
        Tool { symbol: "redo"; hint: qsTr("Rétablir   Ctrl+Maj+Z"); flat: true; visible: !bar.preview; enabled: bar.s.canRedo; onClicked: bar.app.send("redo") }
        Rectangle { color: bar.t.border; implicitWidth: 1; implicitHeight: 24; visible: !bar.preview }
        Tool { symbol: "previous"; hint: qsTr("Image précédente   ←"); enabled: bar.s.frame > 0; flat: true; onClicked: bar.app.send("step", {delta:-1}) }
        Tool {
            objectName: "play"
            symbol: bar.s.playing ? "stop" : "play"
            prominent: true
            implicitWidth: bar.tight ? 42 : 48
            implicitHeight: bar.height < 50 ? 32 : 38
            hint: bar.s.playing ? qsTr("Arrêter et revenir   Espace") : qsTr("Lire   Espace")
            onClicked: bar.app.send("play")
        }
        Tool {
            objectName: "pause"
            symbol: "pause"
            flat: true
            enabled: bar.s.playing
            hint: qsTr("Mettre en pause sur cette image   K")
            onClicked: bar.app.send("pause")
        }
        Tool { symbol: "forward"; hint: qsTr("Image suivante   →"); enabled: bar.s.frame < bar.app.duration-1; flat: true; onClicked: bar.app.send("step", {delta:1}) }
        Tool { symbol: "loop"; hint: qsTr("Écouter le raccord en boucle"); active: bar.s.looping && !bar.s.rangePlaying; enabled: bar.app.routing.canLoop; flat: true; onClicked: bar.app.send("loop") }
        Tool {
            id: clock
            objectName: "seekTimecode"
            implicitWidth: bar.tight ? 126 : 158
            implicitHeight: bar.height < 50 ? 32 : 38
            hint: qsTr("Aller à une image   Ctrl+G")
            Accessible.name: bar.app.tc(bar.s.frame) + (bar.s.breadcrumb ? " · " + bar.localLabel : "") + " · " + hint
            onClicked: bar.app.dialogs.goToFrame()
            background: Rectangle {
                radius: 4; color: bar.t.well
                border.width: clock.visualFocus ? 2 : 1
                border.color: clock.visualFocus || clock.hovered ? bar.t.accent : bar.t.grid
            }
            contentItem: Item {
                Text {
                    objectName: "timecode"
                    width: parent.width - 6
                    anchors.horizontalCenter: parent.horizontalCenter
                    height: bar.stackClocks ? Math.ceil(parent.height/2) : parent.height
                    text: bar.app.tc(bar.s.frame)
                    horizontalAlignment: Text.AlignHCenter
                    verticalAlignment: Text.AlignVCenter
                    color: bar.t.accent
                    font.family: "monospace"
                    font.pixelSize: bar.stackClocks ? 13 : bar.tight ? 16 : 20
                    font.weight: Font.DemiBold
                    minimumPixelSize: 13
                    fontSizeMode: Text.HorizontalFit
                }
                Text {
                    objectName: "localTimeCompact"
                    visible: bar.stackClocks
                    width: parent.width - 6
                    anchors.horizontalCenter: parent.horizontalCenter
                    anchors.bottom: parent.bottom
                    height: Math.floor(parent.height/2)
                    text: bar.localLabel
                    horizontalAlignment: Text.AlignHCenter
                    color: bar.t.violet
                    font.pixelSize: 12
                    minimumPixelSize: 10
                    fontSizeMode: Text.HorizontalFit
                }
            }
        }
        Tool {
            objectName: "timecodeMode"
            visible: bar.dropAvailable
            compact: bar.tight
            implicitWidth: bar.tight ? 38 : 50
            active: bar.app.dropFrame
            text: active ? "DF" : "NDF"
            hint: active ? qsTr("Numérotation compensée (DF). Passer en continu (NDF).")
                         : qsTr("Numérotation continue (NDF). Passer en mode compensé (DF).")
            Accessible.description: qsTr("La numérotation change sans déplacer les images ni le son.")
            onClicked: bar.app.dropFrame = !bar.app.dropFrame
        }
        Text {
            visible: !bar.s.breadcrumb && (!bar.tight || (bar.preview && bar.width > 680))
            text: "/  " + bar.app.tc(bar.app.duration)
            color: bar.t.muted
            font.family: "monospace"
            font.pixelSize: 13
        }
        Tool {
            objectName: "transportRange"
            visible: bar.app.rangeSet && !bar.s.breadcrumb && !bar.tight
            symbol: bar.s.rangePlaying ? (bar.s.looping ? "loop" : "play") : "range"
            compact: true
            active: bar.s.rangePlaying
            tint: bar.t.accent
            text: bar.width >= 1180 ? bar.app.workRange.countText : ""
            hint: qsTr("Régler la plage   Ctrl+Maj+G") + "\n" + bar.app.workRange.description
            onClicked: bar.app.editRange()
        }
        Tool {
            objectName: "up"
            visible: !!bar.s.breadcrumb
            symbol: "back"; text: bar.tight ? "" : qsTr("Remonter")
            hint: qsTr("Revenir à la séquence")
            onClicked: bar.app.send("up")
        }
        Text {
            Layout.fillWidth: true
            Layout.minimumWidth: 0
            Layout.maximumWidth: 284
            text: bar.s.breadcrumb
            textFormat: Text.PlainText
            visible: !!bar.s.breadcrumb && bar.width >= 1140
            elide: Text.ElideLeft
            color: bar.t.violet
        }
        Text {
            text: bar.localLabel
            visible: !!bar.s.breadcrumb && !bar.stackClocks
            color: bar.t.muted
            font.family: "monospace"
            font.pixelSize: 12
        }
        Item { Layout.fillWidth: true }
        Tool {
            symbol: "import"
            visible: !bar.preview && !bar.s.breadcrumb
            text: bar.tight ? "" : qsTr("Importer")
            hint: qsTr("Ajouter au chutier   Ctrl+I")
            enabled: bar.app.dialogs.canImport
            onClicked: bar.app.dialogs.importMedia()
        }
        Tool {
            objectName: "addTitle"
            visible: !bar.preview
            symbol: "type"
            text: bar.tight ? "" : qsTr("Titre")
            hint: qsTr("Ajouter un titre à la tête de lecture")
            enabled: !bar.s.readOnly && !bar.s.locked[2]
            onClicked: bar.app.addTitle()
        }
        Tool {
            objectName: "showLibrary"
            visible: !bar.preview
            symbol: "spark"
            text: bar.tight ? "" : qsTr("Modèles")
            hint: qsTr("Animations et effets   Ctrl+M")
            enabled: bar.app.creative?.canOpen ?? false
            tint: bar.t.accent
            onClicked: bar.app.creative.show(0)
        }
        Tool {
            objectName: "toggleInspector"
            symbol: "tune"
            hint: qsTr("Afficher ou masquer l’inspecteur")
            active: bar.app.showInspector; visible: !bar.preview; flat: true
            onClicked: bar.app.toggleInspector()
        }
        Tool {
            objectName: "expandMonitor"
            symbol: "fit"
            hint: qsTr("Agrandir ou rétablir le moniteur   F11")
            active: bar.preview; flat: true
            onClicked: bar.app.fullMonitor = !bar.preview
        }
    }
}
