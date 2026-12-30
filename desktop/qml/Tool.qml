import QtQuick
import QtQuick.Controls
import QtQuick.Templates as T

T.AbstractButton {
    id: b
    property string symbol
    property string hint
    property bool prominent: false
    property bool active: false
    property bool flat: false
    property bool danger: false
    property bool compact: false
    property int iconSize: 17
    property color tint: "#ecf2f8"
    readonly property var studioWindow: ApplicationWindow.window
    readonly property Tokens colors: studioWindow?.theme ?? null
    readonly property color ink: !enabled ? colors?.controlDisabled ?? "#94a5b9" : prominent ? "#071116"
                                    : danger ? colors?.controlDanger ?? "#ffabb7" : active ? "#5fe1d5" : tint
    Accessible.name: hint || text
    hoverEnabled: true
    focusPolicy: Qt.StrongFocus
    // Au clavier, Espace active le bouton ciblé. Après un clic sur un outil,
    // Espace reste disponible pour la lecture de la séquence.
    Keys.onShortcutOverride: event => {
        if (visualFocus && !event.modifiers && event.key === Qt.Key_Space)
            event.accepted = true
    }
    Keys.onReturnPressed: event => { if (!event.isAutoRepeat) b.click() }
    Keys.onEnterPressed: event => { if (!event.isAutoRepeat) b.click() }
    implicitHeight: compact ? 26 : 32
    implicitWidth: text.length ? item.implicitWidth + (compact ? 12 : 20) : implicitHeight
    ToolTip.visible: hovered && !!hint && !pressed
    ToolTip.text: hint
    ToolTip.delay: 450
    background: Rectangle {
        color: !b.enabled ? (b.flat ? "transparent" : "#202d3f")
            : b.prominent ? (b.down ? "#49c7bc" : b.hovered ? "#80ece2" : "#5fe1d5")
            : b.down ? b.colors?.controlPressed ?? "#36485e" : b.active ? "#224e56"
            : b.hovered ? b.colors?.controlHovered ?? "#324255"
            : b.flat ? "transparent" : "#273446"
        radius: 4
        border.width: b.visualFocus ? 2 : b.active ? 1 : 0
        border.color: b.visualFocus ? (b.prominent ? "#ecf2f8" : "#5fe1d5") : "#347476"
    }
    contentItem: Item {
        Row {
            id: item
            spacing: 6
            anchors.centerIn: parent
            Glyph {
                anchors.verticalCenter: parent.verticalCenter
                visible: b.symbol.length > 0
                symbol: b.symbol
                ink: b.ink
                implicitWidth: b.iconSize
            }
            Text {
                anchors.verticalCenter: parent.verticalCenter
                visible: b.text.length > 0
                text: b.text
                textFormat: Text.PlainText
                color: b.ink
                font.pixelSize: b.compact ? 12 : 13
                font.weight: (b.prominent || b.active) ? Font.DemiBold : Font.Normal
            }
        }
    }
}
