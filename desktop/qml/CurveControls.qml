pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls

Item {
    id: controls
    required property var app
    readonly property var m: app.motion
    readonly property bool menuOpen: channels.visible
    readonly property bool tall: height >= 72
    Tool {
        id: channel
        objectName: "curveChannel"
        x: 4; y: 1
        width: parent.width-8
        compact: true; flat: true
        text: controls.m.spec.name + "  ▾"
        hint: qsTr("Changer la propriété active") + (controls.m.positionSpeed
            ? "\n" + qsTr("Vitesse XY") + " · " + controls.m.positionSpeed : "")
        tint: controls.m.spec.ink
        enabled: !!controls.m.owner
        onClicked: channels.popup()
        Menu {
            id: channels
            width: 194
            margins: 6
            Instantiator {
                model: controls.m.channels
                delegate: MenuItem {
                    required property string modelData
                    text: controls.m.descriptors[modelData].name + (controls.m.curve(modelData).length ? "   ◆" : "")
                    checked: controls.m.kind === modelData
                    onTriggered: controls.m.choose(modelData)
                }
                onObjectAdded: (index,object) => channels.insertItem(index,object)
                onObjectRemoved: (index,object) => channels.removeItem(object)
            }
        }
    }
    Text {
        id: value
        anchors.top: channel.bottom
        anchors.horizontalCenter: parent.horizontalCenter
        width: parent.width-6
        horizontalAlignment: Text.AlignHCenter
        elide: Text.ElideRight
        visible: parent.height>=42
        text: controls.m.inside ? controls.m.formatted(controls.m.kind,controls.m.speed) : qsTr("Hors plage")
        color: controls.app.theme.muted
        font.pixelSize: 12
    }
    Text {
        objectName: "curvePositionSpeed"
        anchors.top: value.bottom
        anchors.horizontalCenter: parent.horizontalCenter
        width: parent.width-6
        horizontalAlignment: Text.AlignHCenter
        elide: Text.ElideRight
        visible: !!controls.m.positionSpeed && height+value.y+value.height <= (controls.tall ? buttons.y : controls.height)
        text: "XY · " + controls.m.positionSpeed
        color: controls.app.theme.text
        font.pixelSize: 11
        Accessible.name: qsTr("Vitesse XY") + " · " + controls.m.positionSpeed
    }
    Row {
        id: buttons
        anchors.bottom: parent.bottom
        anchors.bottomMargin: 2
        anchors.horizontalCenter: parent.horizontalCenter
        visible: controls.tall
        Tool { compact: true; symbol: "back"; flat: true; hint: qsTr("Clé précédente") + "   Alt+←"; enabled: !!controls.m.navigation.previous; onClicked: controls.m.jump(-1) }
        Tool { compact: true; symbol: controls.m.key ? "marked" : "key"; tint: controls.m.spec.ink; hint: qsTr("Ajouter ou retirer une clé"); enabled: controls.m.canWrite; onClicked: controls.m.toggleKey() }
        Tool { compact: true; symbol: "next"; flat: true; hint: qsTr("Clé suivante") + "   Alt+→"; enabled: !!controls.m.navigation.next; onClicked: controls.m.jump(1) }
    }
}
