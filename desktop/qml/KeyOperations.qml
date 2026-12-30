pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts

ColumnLayout {
    id: box
    required property var app
    readonly property var m: app.motion
    spacing: 5
    RowLayout {
        Layout.fillWidth: true
        Text {
            Layout.fillWidth: true
            text: box.m.picked.length + (box.m.picked.length > 1 ? qsTr(" clés sélectionnées") : qsTr(" clé sélectionnée"))
            color: box.app.theme.accent
            font.pixelSize: 12
        }
        Tool { compact: true; text: qsTr("Tout"); hint: qsTr("Sélectionner toutes les clés de cette propriété"); flat: true; onClicked: box.m.selectAll() }
        Tool { compact: true; symbol: "close"; hint: qsTr("Désélectionner les clés"); flat: true; onClicked: box.m.clearSelection() }
    }
    RowLayout {
        Layout.fillWidth: true
        Text { text: qsTr("Décaler de"); color: box.app.theme.muted; font.pixelSize: 12; Layout.fillWidth: true }
        ValueEditor {
            Layout.preferredWidth: 94
            label: qsTr("Décalage temporel"); unit: qsTr("im")
            minimum: -box.app.duration; maximum: box.app.duration; decimals: 0
            value: box.m.offset; resetValue: 1
            onEdited: n => box.m.offset = Math.round(n)
        }
    }
    RowLayout {
        Layout.fillWidth: true
        Text { text: qsTr("Ajouter à la valeur"); color: box.app.theme.muted; font.pixelSize: 12; Layout.fillWidth: true }
        ValueEditor {
            Layout.preferredWidth: 94
            label: qsTr("Décalage des valeurs"); unit: box.m.spec.unit
            value: box.m.valueOffset*box.m.spec.factor
            decimals: 2; resetValue: 0
            onEdited: n => box.m.valueOffset = n/box.m.spec.factor
        }
    }
    RowLayout {
        Layout.fillWidth: true
        Tool {
            Layout.fillWidth: true; compact: true; text: qsTr("Déplacer")
            enabled: box.m.canEditKeys && (!!box.m.offset || !!box.m.valueOffset)
            onClicked: box.m.operate("move")
        }
        Tool {
            Layout.fillWidth: true; compact: true; text: qsTr("Dupliquer"); hint: qsTr("Copier les clés avec le décalage temporel uniquement")
            enabled: box.m.canEditKeys && !!box.m.offset
            onClicked: box.m.operate("duplicate")
        }
        Tool {
            compact: true; symbol: "trash"; danger: true; hint: qsTr("Supprimer ces clés   Suppr")
            enabled: box.m.canEditKeys
            onClicked: box.m.operate("remove")
        }
    }
    RowLayout {
        Layout.fillWidth: true
        Text {
            text: qsTr("Pivot · %1").arg(box.app.state.frame)
            color: box.app.theme.muted; font.pixelSize: 12
            Layout.fillWidth: true; elide: Text.ElideRight
        }
        ValueEditor {
            objectName: "stretchPercent"
            Layout.preferredWidth: 84
            label: qsTr("Durée autour de la tête")
            unit: "%"; decimals: 2; resetValue: 100
            minimum: 0.01; maximum: 100000
            value: box.m.stretchPercent
            onEdited: n => box.m.stretchPercent=n
        }
        Tool {
            objectName: "stretchKeys"
            compact: true; text: qsTr("Étirer")
            hint: qsTr("Dilater les temps autour de l’image courante")
            enabled: box.m.canEditKeys && box.m.inside && box.m.stretchPercent!==100
            onClicked: box.m.operate("stretch")
        }
    }
    RowLayout {
        Layout.fillWidth: true
        Tool { compact: true; text: qsTr("Inverser"); enabled: box.m.canReverse; onClicked: box.m.operate("reverse") }
        Tool {
            compact: true; text: qsTr("Copier"); hint: qsTr("Copier l’interpolation du segment")
            enabled: !!box.m.segment
            onClicked: box.m.copiedMode = box.m.segment.mode
        }
        Tool {
            compact: true; text: qsTr("Appliquer"); hint: qsTr("Appliquer l’interpolation aux clés sélectionnées")
            enabled: !!box.m.copiedMode && box.m.canEditKeys
            onClicked: box.m.operate("mode")
        }
    }
}
