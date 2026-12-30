import QtQuick
import QtQuick.Controls

Item {
    id: number
    property real value: 0
    property real minimum: -1000000
    property real maximum: 1000000
    property real step: 1
    property real resetValue: value
    property int decimals: 1
    property string unit
    property string label
    property alias field: entry
    property bool live: false
    signal edited(real number)
    signal previewed(real number)
    signal finished(bool apply)
    function abort() {
        if (!scrub.pressed) return
        scrub.abandoned = true
        if (live) finished(false)
        entry.text = format(value)
    }
    implicitWidth: 100
    implicitHeight: 32
    opacity: enabled ? 1 : 0.6
    function format(v) {
        return Number(Number(v).toFixed(decimals)).toString().replace(".", studioLanguage === "fr" ? "," : ".")
    }
    function sync() {
        if (!entry.activeFocus && !scrub.pressed) entry.text = format(value)
    }
    function commit(v) {
        if (Number.isFinite(v) && v >= minimum && v <= maximum) {
            if (v !== value) edited(v)
        } else {
            feedback.open()
        }
        sync()
    }
    onValueChanged: sync()
    Component.onCompleted: sync()
    Field {
        id: entry
        anchors.fill: parent
        Accessible.name: number.label + " " + number.unit
        rightPadding: suffix.width + 12
        horizontalAlignment: TextInput.AlignRight
        inputMethodHints: Qt.ImhFormattedNumbersOnly
        onCommitted: input => number.commit(input.trim() ? Number(input.trim().replace(",", ".")) : NaN)
        Keys.onUpPressed: event => nudge(event, 1)
        Keys.onDownPressed: event => nudge(event, -1)
        function nudge(event, sign) {
            const v = Number(text.replace(",", "."))
            if (!Number.isFinite(v)) return
            const d = number.step * (event.modifiers & Qt.ShiftModifier ? 0.1 : 1)
            text = number.format(Math.max(number.minimum, Math.min(number.maximum, v + sign * d)))
            selectAll()
        }
    }
    Text {
        id: suffix
        anchors.right: parent.right
        anchors.rightMargin: 7
        anchors.verticalCenter: parent.verticalCenter
        color: scrub.containsMouse ? "#5fe1d5" : "#a7b6c8"
        text: number.unit
        font.pixelSize: 11
        MouseArea {
            id: scrub
            anchors.fill: parent
            anchors.margins: -5
            hoverEnabled: true
            cursorShape: Qt.SizeVerCursor
            property real origin
            property real initial
            property real pending
            property bool abandoned: false
            onPressed: mouse => {
                entry.focus = false
                origin = mouse.y
                pending = initial = number.value
                abandoned = false
                forceActiveFocus()
            }
            onPositionChanged: mouse => {
                if (!pressed || abandoned) return
                const d = number.step * (mouse.modifiers & Qt.ShiftModifier ? 0.1 : 1)
                pending = Math.max(number.minimum, Math.min(number.maximum, initial + Math.round(origin - mouse.y) * d))
                entry.text = number.format(pending)
                if (number.live) number.previewed(Number(pending.toFixed(number.decimals)))
            }
            Keys.onEscapePressed: number.abort()
            onReleased: {
                if (abandoned) return
                if (number.live) {
                    number.finished(initial !== pending)
                    number.sync()
                } else number.commit(Number(pending.toFixed(number.decimals)))
            }
            onCanceled: { if (number.live) number.finished(false); number.sync() }
            onDoubleClicked: { number.abort(); number.commit(number.resetValue) }
        }
    }
    ToolTip {
        id: feedback
        text: qsTr("De ") + number.format(number.minimum) + qsTr(" à ") + number.format(number.maximum) + " " + number.unit
        timeout: 2400
    }
}
