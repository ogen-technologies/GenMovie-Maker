pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import QtQuick.Controls

Rectangle {
    id: panel
    required property var app
    readonly property var t: app.theme
    readonly property var s: app.state
    readonly property var names: [qsTr("Histogramme RVB"),qsTr("Forme d’onde"),qsTr("Parade RVB"),qsTr("Vectorscope")]
    readonly property var descriptions: [
        qsTr("Répartition des trois canaux, du noir au blanc."),
        qsTr("Luminance selon la position horizontale dans l’image."),
        qsTr("Rouge, vert et bleu selon la position horizontale."),
        qsTr("Chrominance Cb/Cr. Le centre correspond aux gris.")
    ]
    color: t.panel
    clip: true
    ColumnLayout {
        anchors.fill: parent
        spacing: 6
        Rectangle {
            Layout.fillWidth: true
            implicitHeight: 34
            color: panel.t.raised
            RowLayout {
                anchors.fill:parent
                anchors.leftMargin:8
                Text {
                    Layout.fillWidth:true
                    elide:Text.ElideRight
                    text:qsTr("Instruments")
                    font.weight:Font.DemiBold
                    color:panel.t.accent
                }
                Tool {compact:true; flat:true; symbol:"close"; hint:qsTr("Revenir au chutier"); onClicked:panel.app.setScope(0)}
            }
        }
        GridLayout {
            columns: 2
            Layout.fillWidth: true
            Layout.leftMargin:6
            Layout.rightMargin:6
            columnSpacing:2
            rowSpacing:2
            Repeater {
                model:[qsTr("Histogramme"),qsTr("Onde"),qsTr("Parade"),qsTr("Vecteur")]
                Tool {
                    required property int index
                    required property string modelData
                    text:modelData
                    active:panel.s.scopeMode === index+1
                    hint:panel.names[index]
                    compact:true
                    Layout.fillWidth:true
                    onClicked:panel.app.setScope(index+1)
                }
            }
        }
        Text {
            visible:panel.height>280
            Layout.leftMargin:10
            color:panel.t.text
            text:panel.names[panel.s.scopeMode-1] || ""
        }
        Image {
            objectName:"scopeImage"
            Layout.fillWidth:true
            Layout.fillHeight:true
            Layout.preferredHeight:panel.width*2/3
            Layout.maximumHeight:panel.width*2/3
            Layout.minimumHeight:1
            cache:false
            fillMode:Image.PreserveAspectFit
            source:panel.visible && panel.s.scopeSerial>0 ? "image://frames/scope-"+panel.s.scopeSerial : ""
            Accessible.name:panel.descriptions[panel.s.scopeMode-1] || ""
        }
        Text {
            visible:panel.height>350
            Layout.fillWidth:true
            Layout.leftMargin:10
            Layout.rightMargin:10
            color:panel.t.muted
            wrapMode:Text.Wrap
            text:panel.descriptions[panel.s.scopeMode-1] || ""
            font.pixelSize:12
        }
        Item { Layout.fillHeight:true; Layout.preferredHeight:0 }
        Text {
            visible:panel.height>220
            Layout.leftMargin:10
            Layout.bottomMargin:10
            color:panel.t.muted
            font.pixelSize:11
            text:"SDR Rec.709  ·  "+panel.app.tc(panel.s.scopeFrame)
        }
    }
}
