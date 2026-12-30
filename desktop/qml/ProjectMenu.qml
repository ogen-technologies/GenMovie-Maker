pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls

Menu {
    id: projectActions
    required property var app
    required property var commands
    width: 286
    height: Math.min(implicitHeight, app.height - y - 10)

    component ProjectAction: MenuItem {
        required property string commandId
        readonly property var entry: projectActions.commands.projectCommands[commandId]
        property string label: entry[1]
        text: label + (entry[0] ? "     " + projectActions.commands.keyText(entry[0]) : "")
        enabled: projectActions.commands.canRun(entry)
        onTriggered: projectActions.commands.trigger(entry)
    }

    ProjectAction { objectName: "projectNew"; commandId: "newProject" }
    ProjectAction { commandId: "open"; label: qsTr("Ouvrir un projet…") }
    Menu {
        title: qsTr("Démonstrations")
        ProjectAction { commandId: "horizon"; label: "Horizon" }
        ProjectAction { commandId: "motion"; label: "Mouvement" }
        ProjectAction { commandId: "superposition"; label: "Superposition" }
        ProjectAction { commandId: "portrait"; label: "Portrait" }
    }
    MenuSeparator {}
    ProjectAction { commandId: "save" }
    ProjectAction { commandId: "saveAs" }
    Menu {
        title: qsTr("Projet et formats")
        width: 294
        ProjectAction { commandId: "rename"; label: qsTr("Renommer le projet…") }
        ProjectAction { commandId: "portable"; label: qsTr("Créer une copie autonome…") }
        ProjectAction { commandId: "format"; label: qsTr("Adapter le format…") }
        ProjectAction { objectName: "projectVariants"; commandId: "variants"; label: qsTr("Variantes de sortie…") }
        ProjectAction { commandId: "compositions"; label: "Compositions…" }
    }
    Menu {
        title: qsTr("Importer et créer")
        width: 270
        ProjectAction { commandId: "importBin"; label: qsTr("Ajouter au chutier…") }
        ProjectAction { commandId: "importTrack"; label: qsTr("Importer en fin de piste…") }
        ProjectAction { commandId: "subtitles"; label: qsTr("Importer des sous-titres SRT…") }
        MenuSeparator {}
        ProjectAction { commandId: "title" }
        Menu {
            title: qsTr("Ajouter une forme")
            enabled: projectActions.commands.canRun(projectActions.commands.projectCommands.title)
            ProjectAction { commandId: "nullLayer"; label: qsTr("Objet nul") }
            ProjectAction { commandId: "rectangle"; label: qsTr("Rectangle") }
            ProjectAction { commandId: "ellipse"; label: qsTr("Ellipse") }
            ProjectAction { commandId: "bezier"; label: qsTr("Tracé de Bézier") }
        }
    }
    Menu {
        title: qsTr("Plage de travail")
        width: 336
        ProjectAction { commandId: "editRange" }
        ProjectAction { commandId: "markClip" }
        ProjectAction { commandId: "fitRange" }
        MenuSeparator {}
        ProjectAction { commandId: "playRange" }
        ProjectAction { commandId: "loopRange" }
        ProjectAction { commandId: "clearRange" }
    }
    Menu {
        title: qsTr("Export et rendus")
        width: 272
        ProjectAction { commandId: "exportProject"; label: qsTr("Exporter…") }
        ProjectAction { commandId: "renders" }
        ProjectAction { commandId: "saveCaptions" }
    }
    MenuSeparator {}
    Menu {
        title: qsTr("Affichage et raccourcis")
        width: 296
        ProjectAction { commandId: "scopes" }
        ProjectAction { commandId: "resetLayout" }
        MenuItem { text: qsTr("Commandes…     Ctrl+P"); onTriggered: projectActions.commands.open() }
        ProjectAction { commandId: "help" }
        ProjectAction { commandId: "about" }
    }
    Menu {
        title: "Langue / Language"
        MenuItem { text: "Français"; checkable: true; checked: projectActions.app.currentLanguage === "fr"; onTriggered: projectActions.app.setLanguage("fr") }
        MenuItem { text: "English"; checkable: true; checked: projectActions.app.currentLanguage === "en"; onTriggered: projectActions.app.setLanguage("en") }
        MenuItem { text: qsTr("Langue du système"); onTriggered: projectActions.app.setLanguage("auto") }
    }
    MenuItem { text: qsTr("Quitter"); onTriggered: projectActions.app.close() }
}
