pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtQuick.Templates as T

Item {
    id: commands
    required property var app
    required property var tracks
    required property bool available
    readonly property var s: app.state
    readonly property var pages: app.dialogs
    readonly property var t: app.theme
    readonly property bool opened: popup.visible
    // Le même prédicat filtre la commande clavier et son entrée dans la palette.
    readonly property var projectCommands: ({
        library: ["Ctrl+M",qsTr("Animations et effets"), () => app.creative.show(0), () => app.creative.canOpen],
        scopes: ["Ctrl+Shift+H",qsTr("Instruments de couleur"), () => app.setScope(s.scopeMode ? 0 : 1)],
        find: ["Ctrl+F",qsTr("Rechercher dans le chutier"), () => app.searchBin()],
        importBin: ["Ctrl+I",qsTr("Importer des médias au chutier"), () => pages.importMedia(), () => pages.canImport],
        importTrack: ["",qsTr("Importer en fin de piste"), () => pages.importMedia(true), () => pages.canImport && !!app.routing.active && !app.routing.active.locked_video],
        open: ["Ctrl+O",qsTr("Ouvrir un projet"), () => pages.confirmChange("open")],
        newProject: ["Ctrl+N",qsTr("Nouveau projet"), () => pages.confirmChange("new")],
        save: ["Ctrl+S",s.readOnly ? qsTr("Enregistrer une copie…") : qsTr("Enregistrer le projet"), () => pages.save(), () => !s.saving],
        saveAs: ["Ctrl+Shift+S",qsTr("Enregistrer sous…"), () => pages.saveAs(), () => !s.saving],
        exportProject: ["Ctrl+E",qsTr("Exporter le montage"), () => pages.prepareExport()],
        portable: ["",qsTr("Créer une copie autonome"), () => pages.portable(), () => !s.saving && !s.busy && s.progress < 0],
        rename: ["F2",qsTr("Renommer le projet"), () => pages.rename(), () => !s.readOnly],
        variants: ["Ctrl+Shift+R",qsTr("Variantes de sortie et recadrage"), () => pages.showVariants()],
        format: ["",qsTr("Adapter le format de la séquence"), () => pages.formatProject(), () => !s.readOnly],
        subtitles: ["",qsTr("Importer des sous-titres SRT"), () => pages.subtitles(), () => !s.readOnly && !s.breadcrumb],
        saveCaptions: ["",qsTr("Exporter les sous-titres SRT…"), () => pages.saveCaptions()],
        renders: ["",qsTr("File de rendus…"), () => pages.showRenders()],
        editRange: ["Ctrl+Shift+G",qsTr("Régler la plage de travail…"), () => app.editRange()],
        markClip: ["X",qsTr("Marquer le plan sous la tête"), () => app.workRange.markClip(), () => !!app.underHead],
        playRange: ["Shift+Space",qsTr("Lire la plage"), () => app.playRange(false), () => app.rangeSet],
        loopRange: ["Ctrl+Shift+Space",qsTr("Lire la plage en boucle"), () => app.playRange(true), () => app.rangeSet],
        fitRange: ["Shift+X",qsTr("Cadrer la plage"), () => app.fitRange(), () => app.rangeSet],
        clearRange: ["Alt+X",qsTr("Effacer les bornes"), () => app.clearRange(), () => app.rangeSet],
        nullLayer: ["",qsTr("Ajouter un objet nul"), () => app.addShape("null"), () => !s.readOnly && !s.locked[2]],
        rectangle: ["",qsTr("Ajouter un rectangle"), () => app.addShape("rectangle"), () => !s.readOnly && !s.locked[2]],
        ellipse: ["",qsTr("Ajouter une ellipse"), () => app.addShape("ellipse"), () => !s.readOnly && !s.locked[2]],
        bezier: ["",qsTr("Ajouter un tracé de Bézier"), () => app.addShape("bezier"), () => !s.readOnly && !s.locked[2]],
        title: ["",qsTr("Ajouter un titre"), () => app.addTitle(), () => !s.readOnly && !s.locked[2]],
        compositions: ["",qsTr("Compositions liées"), () => app.compositions.present()],
        superposition: ["",qsTr("Ouvrir la démo Superposition"), () => pages.confirmChange("multitrack")],
        portrait: ["",qsTr("Ouvrir la démo Portrait"), () => pages.confirmChange("portrait")],
        motion: ["",qsTr("Ouvrir la démo Mouvement"), () => pages.confirmChange("motion")],
        horizon: ["",qsTr("Ouvrir la démo Horizon"), () => pages.confirmChange("demo")],
        help: ["F1",qsTr("Raccourcis clavier"), () => pages.showHelp()],
        about: ["",qsTr("À propos de GenMovie Maker"), () => pages.showAbout()],
        resetLayout: ["",qsTr("Rétablir cette disposition"), () => app.loadLayout(app.layoutIndex, true)]
    })
    readonly property var actions: Object.values(projectCommands).concat([
        ["",qsTr("Revenir au montage original"), () => pages.showOriginal(), () => !!s.variant && !s.readOnly],
        ["",qsTr("Remonter dans la séquence"), () => app.send("up"), () => !!s.breadcrumb],
        ["Ctrl+L",qsTr("Liste des plans de la piste"), () => app.showClips()],
        ["F6",qsTr("Zone suivante"), () => app.cycleFocus(1)],
        ["Shift+F6",qsTr("Zone précédente"), () => app.cycleFocus(-1)],
        ["Ctrl+Up",qsTr("Cibler la paire supérieure"), () => app.routing.nextTrack(1), () => app.routing.index<s.tracks.length-1],
        ["Ctrl+Down",qsTr("Cibler la paire inférieure"), () => app.routing.nextTrack(-1), () => app.routing.index>0],
        ["PgUp",qsTr("Sélectionner le plan précédent"), () => app.routing.nextClip(-1), () => !!app.routing.clips.length],
        ["PgDown",qsTr("Sélectionner le plan suivant"), () => app.routing.nextClip(1), () => !!app.routing.clips.length],
        ["Alt+T",qsTr("Choisir un calque à cette image"), () => tracks.chooseLayers(s.frame), () => !!s.titles.length || !!s.instances.length],
        ["",qsTr("Ajouter une paire vidéo et audio"), () => app.routing.add(), () => app.routing.canAdd],
        ["",qsTr("Retirer la paire vide"), () => app.routing.remove(), () => app.routing.canRemove],
        ["",qsTr("Masquer ou afficher la piste vidéo"), () => app.routing.toggle(app.routing.active,"hidden"), () => !s.readOnly],
        ["",qsTr("Couper ou rétablir le son de la piste"), () => app.routing.toggle(app.routing.active,"muted"), () => !s.readOnly],
        ["",qsTr("Écouter la piste en solo"), () => app.routing.toggle(app.routing.active,"solo"), () => !s.readOnly],
        ["Ctrl+Z",qsTr("Annuler le dernier geste"), () => app.send("undo"), () => s.canUndo],
        ["Ctrl+Shift+Z",qsTr("Rétablir le dernier geste"), () => app.send("redo"), () => s.canRedo],
        ["S",qsTr("Couper la piste cible et son audio lié"), () => app.routing.split(s.frame), () => app.canCut],
        ["Delete",qsTr("Supprimer les clés sélectionnées ou retirer l’objet actif"), () => app.motion.remove(), () => app.motion.canDelete],
        ["V",qsTr("Outil de sélection"), () => { app.blade = false }],
        ["B",qsTr("Outil lame"), () => { app.blade = true }],
        ["A",qsTr("Activer ou désactiver l’aimant"), () => { app.snap = !app.snap }],
        ["G",qsTr("Afficher ou masquer la courbe"), () => app.toggleGraph()],
        ["U",qsTr("Filtrer les propriétés animées"), () => app.motion.filter(), () => !!app.motion.owner],
        ["Alt+Left",qsTr("Clé précédente"), () => app.motion.jump(-1), () => !!app.motion.navigation.previous],
        ["Alt+Right",qsTr("Clé suivante"), () => app.motion.jump(1), () => !!app.motion.navigation.next],
        ["",qsTr("Ajouter ou retirer une clé active"), () => app.motion.toggleKey(), () => app.motion.canWrite],
        ["",qsTr("Basculer entre valeur et vitesse"), () => { app.showGraph=true; app.motion.speed=!app.motion.speed }],
        ["",qsTr("Agrandir l’axe vertical de la courbe"), () => tracks.zoomCurve(1.5)],
        ["",qsTr("Réduire l’axe vertical de la courbe"), () => tracks.zoomCurve(1/1.5)],
        ["",qsTr("Rétablir l’échelle automatique de la courbe"), () => tracks.zoomCurve(0)],
        ["",qsTr("Sélectionner toutes les clés visibles"), () => app.motion.selectAll(), () => app.motion.visibleKeys.length > 0],
        ["",qsTr("Inverser les clés sélectionnées"), () => app.motion.operate("reverse"), () => app.motion.canReverse],
        ["",qsTr("Dupliquer les clés sélectionnées"), () => app.motion.operate("duplicate"), () => app.motion.canEditKeys],
        ["",qsTr("Copier l’interpolation du segment"), () => { app.motion.copiedMode=app.motion.segment.mode }, () => !!app.motion.segment],
        ["",qsTr("Appliquer l’interpolation aux clés"), () => app.motion.operate("mode"), () => !!app.motion.copiedMode && app.motion.canEditKeys],
        ["",qsTr("Écouter le raccord en boucle"), () => app.send("loop"), () => app.routing.canLoop],
        ["Space",qsTr("Lire et revenir au départ"), () => app.send("play")],
        ["J",qsTr("Lecture arrière"), () => app.send("reverse")],
        ["K","Pause", () => app.send("pause")],
        ["L",qsTr("Lecture avant"), () => { if (!s.playing) app.send("play") }],
        ["Left",qsTr("Image précédente"), () => app.send("step",{delta:-1}), () => s.frame>0],
        ["Right",qsTr("Image suivante"), () => app.send("step",{delta:1}), () => s.frame < app.duration-1],
        ["Ctrl+Left",qsTr("Bord de plan précédent"), () => app.routing.goToEdit(false), () => app.routing.editPoint(false) >= 0],
        ["Ctrl+Right",qsTr("Bord de plan suivant"), () => app.routing.goToEdit(true), () => app.routing.editPoint(true) >= 0],
        ["Home",qsTr("Début de la séquence"), () => app.seek(0)],
        ["End",qsTr("Fin de la séquence"), () => app.seek(app.duration-1)],
        ["Ctrl+G",qsTr("Aller à l’image…"), () => pages.goToFrame()],
        ["I",qsTr("Marquer l’entrée"), () => app.markIn()],
        ["O",qsTr("Marquer la dernière image"), () => app.markOut()],
        ["Shift+I",qsTr("Aller à l’entrée de la plage"), () => app.seek(app.rangeIn), () => app.rangeSet],
        ["Shift+O",qsTr("Aller à la dernière image de la plage"), () => app.seek(app.rangeEnd-1), () => app.rangeSet],
        ["Shift+Z",qsTr("Cadrer toute la séquence"), () => tracks.fit()],
        ["F11",qsTr("Agrandir ou rétablir le moniteur"), () => { app.fullMonitor = !app.fullMonitor }],
        ["",qsTr("Afficher ou masquer le chutier"), () => app.toggleBin()],
        ["",qsTr("Afficher ou masquer l’inspecteur"), () => app.toggleInspector()],
        ["",qsTr("Afficher ou masquer les guides"), () => { app.guide = !app.guide }],
        ["",qsTr("Disposition Essentiel"), () => app.changeLayout(0)],
        ["",qsTr("Disposition Montage"), () => app.changeLayout(1)],
        ["",qsTr("Disposition Animation"), () => app.changeLayout(2)],
        ["Escape",qsTr("Abandonner le geste"), () => app.abortInteraction()]
    ])
    function keyText(key) {
        return key.replace("Shift",qsTr("Maj")).replace("Space",qsTr("Espace")).replace("Delete",qsTr("Suppr"))
                  .replace("Escape",qsTr("Échap")).replace("Left","←").replace("Right","→")
    }
    function canRun(action) { return !action[3] || action[3]() }
    function open() {
        search.text = ""
        results.currentIndex = 0
        popup.open()
    }
    function match(text) {
        return text.toLowerCase().normalize("NFD").replace(/[\u0300-\u036f]/g,"")
    }
    function trigger(action) {
        if (!action || !canRun(action)) return
        popup.close()
        action[2]()
    }
    Shortcut {
        sequence: "Ctrl+P"
        enabled: commands.available && !commands.opened && !commands.app.motion.editing && !commands.tracks.dragging
        onActivated: commands.open()
    }
    Instantiator {
        model: commands.actions.filter(a => a[0])
        delegate: Shortcut {
            required property var modelData
            sequence: modelData[0]
            enabled: commands.available && !commands.opened
                     && (!commands.app.textFocus || ["F6","Shift+F6"].includes(modelData[0]))
                     && ((!commands.app.motion.editing && !commands.tracks.dragging) || modelData[0] === "Escape")
                     && commands.canRun(modelData)
            autoRepeat: ["Left","Right"].includes(modelData[0])
            onActivated: modelData[2]()
        }
    }
    Popup {
        id: popup
        parent: Overlay.overlay
        x: Math.round((parent.width-width)/2)
        y: Math.min(140,Math.max(14,Math.round((commands.app.height-448)/2)))
        width: Math.min(524,commands.app.width-32)
        height: Math.min(commands.app.height-36,448,66+Math.max(1,results.count)*36)
        modal: true
        focus: true
        padding: 12
        background: Rectangle { radius: 5; border.color: commands.t.border; color: commands.t.panel }
        onOpened: search.forceActiveFocus()
        contentItem: ColumnLayout {
            spacing: 10
            Field {
                id: search
                objectName: "commandSearch"
                Layout.fillWidth: true
                placeholderText: qsTr("Rechercher une commande")
                Accessible.name: placeholderText
                leftPadding: 36
                Glyph { x: 10; anchors.verticalCenter: parent.verticalCenter; symbol: "search"; ink: commands.t.muted }
                Keys.onUpPressed: results.decrementCurrentIndex()
                Keys.onDownPressed: results.incrementCurrentIndex()
                onCanceled: popup.close()
                onTextChanged: results.currentIndex = 0
                onAccepted: {
                    if (results.currentItem && results.currentItem.enabled) commands.trigger(results.model[results.currentIndex])
                    else forceActiveFocus()
                }
            }
            ListView {
                id: results
                Layout.fillHeight: true
                Layout.fillWidth: true
                model: commands.actions.filter(a => commands.match(a[1]+" "+a[0]).includes(commands.match(search.text.trim())))
                clip: true
                keyNavigationWraps: true
                currentIndex: 0
                boundsBehavior: Flickable.StopAtBounds
                ScrollBar.vertical: ScrollBar {}
                Text {
                    anchors.centerIn: parent
                    visible: results.count === 0
                    text: qsTr("Aucune commande trouvée")
                    color: commands.t.muted
                }
                delegate: T.AbstractButton {
                    id: command
                    required property var modelData
                    required property int index
                    text: modelData[1]
                    height: 36
                    width: results.width
                    enabled: commands.canRun(modelData)
                    hoverEnabled: true
                    onClicked: commands.trigger(modelData)
                    background: Rectangle {
                        color: results.currentIndex === command.index ? commands.t.selection : command.hovered ? commands.t.raised : "transparent"
                        radius: 4
                    }
                    contentItem: RowLayout {
                        Text { Layout.leftMargin: 10; Layout.fillWidth: true; text: command.text; color: command.enabled ? commands.t.text : commands.t.muted; elide: Text.ElideRight }
                        Text {
                            Layout.rightMargin: 12
                            text: commands.keyText(command.modelData[0])
                            color: commands.t.muted
                            font.pixelSize: 12
                        }
                    }
                }
            }
        }
    }
}
