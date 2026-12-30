import QtQuick
import QtQuick.Controls.Basic as Basic

Basic.TextField {
    id: field
    property bool pristine: text === before
    property string before: ""
    signal committed(string value)
    signal canceled()
    implicitHeight: 32
    implicitWidth: 160
    color: "#ecf2f8"
    selectionColor: "#32746e"
    selectedTextColor: "#ffffff"
    placeholderTextColor: "#a7b6c8"
    padding: 8
    font.pixelSize: 13
    selectByMouse: true
    background: Rectangle {
        radius: 4
        color: "#101722"
        border.width: field.activeFocus ? 2 : 1
        border.color: field.activeFocus ? "#5fe1d5" : "#39495e"
    }
    onActiveFocusChanged: {
        if (activeFocus) {
            before = text
            selectAll()
        } else if (!pristine) {
            before = text
            committed(text)
        }
    }
    Keys.onEscapePressed: {
        text = before
        focus = false
        canceled()
    }
    onAccepted: focus = false
}
