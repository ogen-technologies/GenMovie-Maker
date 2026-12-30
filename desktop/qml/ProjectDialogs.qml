pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtQuick.Dialogs as Files

Item {
    id: d
    required property var app
    readonly property var s: app.state
    readonly property var t: app.theme
    readonly property bool canImport: !s.readOnly && !s.busy && !s.breadcrumb
    readonly property alias sourceViewer: sourceMonitor
    readonly property alias variantEditor: variantDialog
    readonly property bool modalActive: s.opening || verification.visible || variantDialog.visible || sourceMonitor.visible || sheet.visible || openDir.visible || saveDir.visible
        || video.visible || captionsOutput.visible || destination.visible || captions.visible || reconnect.visible || portableDir.visible
    property string page
    property string heading
    property string message
    property string verb
    property var commit
    property string saveBefore: ""
    property var source
    property var jobs: []
    property double jobSequence: 0
    property var currentImport: null
    property int profile: 0
    readonly property var profiles: [qsTr("Matroska   ·   FFV1 et PCM sans perte"),qsTr("MP4   ·   H.264 et AAC"),qsTr("WebM   ·   VP9 et Opus")]
    property var exportChoice: null
    property var delivery: null
    property int aspect: 0
    readonly property var extensions: ["mkv","mp4","webm"]
    readonly property var formats: [[1920,1080],[1080,1920],[1080,1080]]
    property var locateAfterOpen: null
    OpenProject { id: openingDialog; app: d.app }
    SourceMonitor { id: sourceMonitor; app: d.app }
    VariantDialog { id: variantDialog; app: d.app }
    function showVariants() { variantDialog.open() }
    function showOriginal() {
        if (!s.variant || s.readOnly) return
        if (s.playing) app.send("pause")
        app.send("selectVariant")
    }
    function openPage(kind, title, body, accept, callback, nextAction = "") {
        page = kind
        saveBefore = nextAction
        heading = title
        message = body
        verb = accept
        commit = callback
        sheet.open()
    }
    function finish() {
        const callback = commit
        sheet.close()
        if (callback) callback()
    }
    property var pendingIndex: null
    property var pendingFormat: null
    onModalActiveChanged: {
        if (modalActive) return
        if (pendingFormat) offerCurrentFormat(pendingFormat)
        else if (pendingIndex) Qt.callLater(() => showIndex(pendingIndex))
    }
    function showIndex(info) {
        if (!info) return
        if (modalActive) {
            pendingIndex = info
            return
        }
        pendingIndex = null
        const src = info.index, hit = info.hit
        const rows = [
            info.name,
            qsTr("Flux %1 · %2 × %3 · %4° · %5 images").arg(src.stream).arg(src.width).arg(src.height).arg(src.rotation).arg(src.frames),
            qsTr("Base de temps %1 · origine %2").arg(src.time_base.join("/")).arg(src.origin_pts),
            qsTr("Image %1 à la cadence du projet → image source %2").arg(info.frame).arg(hit.index),
            qsTr("PTS %1 · image clé %2 (PTS %3)").arg(hit.pts).arg(hit.anchor_index).arg(hit.anchor_pts)
        ]
        if (hit.gap) rows.push(qsTr("Image maintenue pendant une lacune"))
        if (hit.duplicates) rows.push(qsTr("Doublons de PTS · %1").arg(hit.duplicates))
        rows.push(src.reused ? qsTr("Index en cache") : qsTr("Index créé"))
        openPage("info",qsTr("Index de présentation"),rows.join("\n"),qsTr("Fermer"),null)
    }
    function details(body) { openPage("info",qsTr("État du projet"),body,qsTr("Fermer"),null) }
    // Une suite ne peut consommer que le reçu de sa propre révision.
    property var pendingWrite: null
    property bool quitAfterJob: false
    function write(action, payload, nextAction) {
        if (s.saving || pendingWrite) return
        pendingWrite = {session:s.session, revision:s.revision, next:nextAction}
        app.send(action,payload)
        if (!s.saving) fileFinished({session:s.session,revision:s.revision,ok:!s.error,reason:s.error})
    }
    function fileFinished(result) {
        const request = pendingWrite
        pendingWrite = null
        if (!result.ok) {
            details(app.notices.failure(result.code,result.reason) || qsTr("Le projet reste ouvert. Vérifiez le dossier de sauvegarde."))
            return
        }
        if (!request) {
            if (s.session !== result.session) app.fitTimeline()
            return
        }
        if (request.session !== result.session || request.revision !== result.revision ||
            s.session !== request.session || s.revision !== request.revision || s.dirty) return
        if (request.next) change(request.next)
    }
    function change(action, discard = false) {
        if (action === "close") {
            if (discard) { write("discard",{},"close"); return }
            app.closeApproved = true
            app.close()
        } else if (action === "open") {
            openDir.discard = discard
            openDir.open()
        } else app.activateProject(action,{discard})
    }
    function confirmChange(action) {
        if (s.saving || quitAfterJob) return
        if (s.progress < 0 && !s.busy) { confirmDirty(action); return }
        if (action !== "close") {
            details(qsTr("Terminez ou annulez les travaux en cours avant de changer de projet."))
            return
        }
        openPage("warning",qsTr("Quitter GenMovie Maker ?"),
            qsTr("Les travaux en cours seront interrompus."), qsTr("Quitter"), () => {
                if (!s.busy) { confirmDirty("close"); return }
                quitAfterJob = true
                cancelJob()
            })
    }
    function confirmDirty(action) {
        if (s.dirty) openPage("warning",qsTr("Modifications non enregistrées"),
            qsTr("Enregistrer les modifications du projet « %1 » avant de continuer ?").arg(s.name),
            qsTr("Ne pas enregistrer"), () => change(action,true), action)
        else change(action)
    }
    function save(nextAction = "") {
        if (!s.path || s.readOnly) { saveAs(nextAction); return }
        write("save",{},nextAction)
    }
    function saveAs(nextAction = "") {
        if (s.saving) return
        saveDir.nextAction = nextAction
        saveDir.open()
    }
    function saveToFolder(folder, nextAction) {
        write("saveAs",{url:folder.toString()},nextAction)
    }
    function portable() { portableDir.open() }
    function importMedia(insert = false) {
        if (!canImport) return
        video.insert = insert
        video.open()
    }
    function subtitles() { if (!s.readOnly && !s.breadcrumb) captions.open() }
    function saveCaptions() { captionsOutput.open() }
    function cancelJob() {
        jobs = jobs.filter(j => j.state === "failed" || j.state === "hdr")
        currentImport = null
        app.send("cancelJob")
    }
    function relink(asset) { source = asset; reconnect.jobId = 0; reconnect.open() }
    function fileName(url) {
        const last = url.split("/").pop()
        try { return decodeURIComponent(last) } catch (_) { return last }
    }
    function updateJob(id, patch) {
        jobs = jobs.map(j => j.id === id ? Object.assign({},j,patch) : j)
    }
    function ignoreJob(id) { jobs = jobs.filter(j => j.id !== id || j.state === "running") }
    function locateJob(id) { reconnect.jobId = id; reconnect.open() }
    function retryJob(id) {
        const job = jobs.find(j => j.id === id)
        if (!job || job.state === "running") return
        const restart = () => {
            updateJob(id,{state:"pending",reason:"",allowHdr:job.state === "hdr" || job.allowHdr})
            nextImport()
        }
        if (job.state === "hdr") {
            openPage("hdr",qsTr("Convertir ce plan HDR en SDR ?"),
                qsTr("La séquence utilise le SDR Rec.709. Les hautes lumières et les couleurs seront adaptées au montage et à l’export. L’original restera intact."),
                qsTr("Convertir en SDR"),restart)
        } else restart()
    }
    function dropFiles(urls, insert = false, track = s.activeTrack, frame = undefined, assetId = 0) {
        if ((!canImport && !assetId) || !urls.length) return
        if (urls.length + jobs.length > 512) {
            details(qsTr("La file peut contenir jusqu’à 512 fichiers."))
            return
        }
        const batch = ++jobSequence
        const added = Array.from(urls, item => {
            const url = item.toString()
            return {id:++jobSequence,batch,name:fileName(url),url,allowHdr:false,track,insert,start:frame,
                    assetId,state:"pending",reason:""}
        })
        jobs = jobs.concat(added)
        nextImport()
    }
    function nextImport() {
        if (currentImport || s.busy || quitAfterJob || (sheet.visible && page === "sourceFormat")) return
        const job = jobs.find(j => j.state === "pending")
        if (!job) return
        currentImport = job
        updateJob(job.id,{state:"running"})
        const payload = {url:job.url,allowHdr:job.allowHdr,track:job.track,insert:job.insert}
        if (job.start !== undefined) payload.start = job.start
        if (job.assetId) payload.id = job.assetId
        app.send(job.assetId ? "relink" : "import", payload)
        if (!s.busy) Qt.callLater(d.endImport)
    }
    function offerFormat(size) {
        const format = {width:size[0],height:size[1],baseRevision:s.revision,baseSession:s.session}
        openPage("sourceFormat",qsTr("Adapter la séquence au premier plan ?"),
            qsTr("Le plan mesure %1 × %2 px. La séquence actuelle mesure %3 × %4 px. Seules les dimensions changeront. La cadence et le son seront conservés.")
            .arg(size[0]).arg(size[1]).arg(s.format.width).arg(s.format.height),
            qsTr("Adapter"), () => app.send("format",format))
    }
    function insertStored(command,payload,asset) {
        const first = !s.breadcrumb && !s.clips.length && !s.titles.length && !s.instances.length
        const size = asset?.dimensions
        app.send(command,payload)
        if (!first || s.error) return
        if (!size) {
            if (asset?.path) app.send("suggestFormat",{id:asset.id,baseSession:s.session,baseRevision:s.revision})
            return
        }
        if (size[0]!==s.format.width || size[1]!==s.format.height)
            offerCurrentFormat({session:s.session,revision:s.revision,size})
    }
    function offerCurrentFormat(offer) {
        pendingFormat=offer
        Qt.callLater(() => {
            if (pendingFormat!==offer || modalActive) return
            pendingFormat=null
            if (offer.session===s.session && offer.revision===s.revision) offerFormat(offer.size)
        })
    }
    function endImport() {
        if (s.busy) return
        if (quitAfterJob) {
            quitAfterJob = false
            confirmDirty("close")
            return
        }
        const media = currentImport
        currentImport = null
        if (!media) { nextImport(); return }
        if (s.error) {
            const hdr = s.errorCode === "convert_hdr" && !media.allowHdr
            updateJob(media.id,{state:hdr ? "hdr" : "failed",reason:app.notices.failure(s.errorCode,String(s.error))})
        } else {
            jobs = jobs.filter(j => j.id !== media.id)
            if (media.insert && media.start !== undefined && s.assets.length) {
                const end = media.start + s.assets[s.assets.length-1].frames
                jobs = jobs.map(j => j.batch === media.batch && j.state === "pending"
                                   ? Object.assign({},j,{start:end}) : j)
            }
            if (media.insert && app.clipItem && s.activeTrack === media.track) app.clipMode = true
            const size = s.status?.kind === "imported" ? s.status.args[2] : null
            if (media.insert && size && !modalActive) {
                offerFormat(size)
                return
            }
        }
        nextImport()
    }
    Connections {
        target: d.s
        function onBusyChanged() { if (!d.s.busy) Qt.callLater(d.endImport) }
        function onSessionChanged() {
            d.pendingFormat = null
            const request = d.locateAfterOpen
            d.locateAfterOpen = null
            if (request && request.session === d.s.session) Qt.callLater(() => {
                if (d.s.session !== request.session) return
                const item = d.app.asset(request.id)
                if (item?.missing && !d.s.readOnly) d.relink(item)
            })
            d.jobs = []
            d.currentImport = null
            if (d.delivery && d.delivery.baseSession !== d.s.session) {
                d.delivery = null
                verification.close()
            }
        }
    }
    function rename() {
        input.text = s.name
        openPage("name",qsTr("Renommer le projet"),"",qsTr("Renommer"), () => app.send("rename",{name:input.text.trim()}))
    }
    function goToFrame() {
        input.text = String(s.frame)
        openPage("frame",qsTr("Aller à l’image"),qsTr("Indice de 0 à %1 ou code temporel, par exemple %2.").arg(app.duration-1).arg(app.tc(s.frame)),qsTr("Rejoindre"), () => app.seek(app.frameNumber(input.text)))
    }
    function formatProject() {
        aspect = s.format.width === s.format.height ? 2 : s.format.width > s.format.height ? 0 : 1
        openPage("format",qsTr("Format de la séquence"),
            qsTr("Cette modification s’applique au montage original et à toutes ses variantes. La position et la taille des titres seront adaptées au nouveau cadre."),
            qsTr("Appliquer"), () => app.send("format",{width:formats[aspect][0],height:formats[aspect][1]}))
    }
    function offerMigration() {
        if (s.migration) openPage("migration",qsTr("Projet d’une version antérieure"),
            qsTr("L’original reste en lecture seule. Créez une copie au format actuel dans un nouveau dossier pour modifier ses animations."),
            qsTr("Enregistrer une copie…"), () => saveAs())
    }
    function clearKeys() {
        const m = app.motion
        const data = m.payload("clear",{frame:s.frame})
        openPage("warning",qsTr("Désactiver l’animation de « ") + m.spec.name + qsTr(" » ?"),
            qsTr("Toutes les clés de cette propriété seront retirées. La valeur de ") + m.formatted(m.kind) + qsTr(" sera conservée."),
            qsTr("Garder la valeur"), () => app.send("editProperty",data))
    }
    function insert(asset) { sourceMonitor.present(asset) }
    function ripple(item, start = 0, end = 0) {
        const count = item.ripple_count ?? app.routing.row(item.track).filter(c => c.start >= item.end).length
        const baseRevision=s.revision, baseSession=s.session
        const delta = end-start - (item.end-item.start)
        const text = end ? qsTr("Rogner avec propagation") : qsTr("Retirer avec propagation")
        const shared = s.breadcrumb ? "\n" + qsTr("Le décalage s’applique aussi aux plans hors champ de la définition partagée.") : ""
        openPage("warning",text + " ?", qsTr("%1 plan(s) sur %2 et leur audio lié seront décalés de %3 images. Les autres pistes restent en place.")
            .arg(count).arg(app.routing.label(item.track)).arg((delta>0 ? "+" : "") + delta) + shared,
            end ? qsTr("Rogner") : qsTr("Retirer"),
            () => app.send(end ? "trim" : "remove", {id:item.id,start,end,ripple:true,baseRevision,baseSession}))
    }
    function showRenders() {
        openPage("renders",qsTr("File de rendus"), "", qsTr("Ajouter un rendu…"), () => Qt.callLater(d.prepareExport))
    }
    function exportContext() {
        const start = app.rangeIn, end = app.rangeEnd
        const summary = s.name + qsTr("   ·   Révision ") + s.revision + "\n"
            + app.outputFormat.width + " × " + app.outputFormat.height + "   ·   " + Number(app.fps.toFixed(3))
            + qsTr(" i/s   ·   SDR Rec.709   ·   Stéréo 48 kHz") + "\n"
            + (app.rangeSet ? qsTr("Plage") : qsTr("Séquence entière")) + "   " + app.tc(start) + "   →   " + app.tc(end-1)
            + "   ·   " + app.workRange.countText
        const title = s.variant ? qsTr("Exporter la variante") : qsTr("Exporter le montage")
        return {baseSession:s.session,baseRevision:s.revision,start,end,summary,title}
    }
    function currentExport(choice) {
        return !!choice && choice.baseSession===s.session && choice.baseRevision===s.revision
            && choice.start===app.rangeIn && choice.end===app.rangeEnd
    }
    function prepareExport() {
        if (delivery) { verification.open(); return }
        exportChoice = exportContext()
        openPage("export",exportChoice.title,
            exportChoice.summary + "\n\n" + qsTr("Les originaux et la destination seront vérifiés avant confirmation."),
            qsTr("Choisir la destination…"), () => destination.open())
    }
    function verifyExport(url, choice) {
        const suffix = url.toString().split(".").pop().toLowerCase()
        const next = Object.assign({},choice,{url,profile:profiles[extensions.indexOf(suffix)],id:0,issue:""})
        if (currentExport(next)) {
            app.send("preflight",{url,start:next.start,end:next.end,baseSession:next.baseSession,baseRevision:next.baseRevision})
            if (s.error) next.issue = String(s.error)
            else next.id = s.preflight?.id || 0
        }
        delivery = next
        if (!verification.visible) verification.open()
    }
    function cancelCheck() {
        const id = delivery?.id
        delivery = null
        verification.close()
        if (id && s.preflight?.id===id) app.send("cancelPreflight",{id})
    }
    function confirmExport() {
        if (!verification.ready) return
        app.send("confirmExport",{id:delivery.id})
        if (s.error) {
            delivery = Object.assign({},delivery,{issue:String(s.error)})
            return
        }
        delivery = null
        verification.close()
    }
    function showAbout() {
        openPage("info", "GenMovie Maker " + Qt.application.version,
            qsTr("Montage vidéo et animation sur votre ordinateur.") + "\n\n"
            + qsTr("Pour explorer les outils, ouvrez Projet → Démonstrations. Appuyez sur F1 pour afficher les raccourcis.") + "\n\n"
            + qsTr("Code source sous licence GPL-3.0-only") + "\n"
            + "github.com/ogen-technologies/GenMovie-Maker",
            qsTr("Fermer"), null)
    }
    function showHelp() {
        openPage("info", qsTr("Raccourcis clavier"),
            qsTr("Espace     Lire puis revenir au point de départ\nJ, K, L     Reculer, suspendre, avancer\n← et →     Reculer ou avancer d’une image\nCtrl + ← ou →     Raccord précédent ou suivant\n\nX     Marquer le plan     ·     Maj+X     Cadrer la plage\nI, O     Entrée et dernière image incluse\nMaj+I, Maj+O     Rejoindre une borne\nCtrl+Maj+G     Ajuster la plage     ·     Alt+X     Effacer\nMaj+Espace     Lire la plage     ·     Ctrl+Maj+Espace     Boucle\n\nV, B     Sélection ou lame     ·     S     Couper la paire cible\nCtrl + ↑ ou ↓     Changer de piste     ·     F6     Zone suivante\nPage précédente ou suivante     Sélectionner un plan\nA     Aimant     ·     G     Courbe     ·     U     Propriétés animées\nCtrl + clic     Sélection de clés     ·     Maj + clic     Plage de clés\nMaj + glisser     Axe unique     ·     Alt     Sans aimant\nDouble clic dans la courbe     Insérer une clé\nCtrl + molette     Zoom temporel\nAlt + molette     Échelle verticale de la courbe\nMaj+Z     Tout cadrer     ·     F11     Moniteur agrandi\nÉchap     Abandonner le geste en cours\n\nCtrl+Z     Annuler     ·     Ctrl+Maj+Z     Rétablir\nCtrl+M     Animations et effets\nCtrl+P     Rechercher une commande\nCtrl+F     Rechercher dans le chutier\nCtrl+G     Aller à une image     ·     F2     Renommer le projet\nCtrl+I     Importer     ·     Ctrl+S     Enregistrer\nCtrl+E     Exporter     ·     Ctrl+O     Ouvrir"),
            qsTr("Fermer"), null)
    }

    Files.FolderDialog {
        id: openDir
        property bool discard: false
        title: qsTr("Ouvrir le dossier contenant project.json")
        onAccepted: d.app.activateProject("open", {url:selectedFolder.toString(),discard:discard})
    }
    Files.FolderDialog {
        id: saveDir
        property string nextAction: ""
        title: qsTr("Choisir un nouveau dossier pour le projet")
        onRejected: nextAction = ""
        onAccepted: {
            const action = nextAction
            nextAction = ""
            d.saveToFolder(selectedFolder, action)
        }
    }
    Files.FolderDialog {
        id: portableDir
        title: qsTr("Choisir le dossier parent de la copie autonome")
        onAccepted: {
            const parentUrl = selectedFolder.toString().replace(/\/$/, "")
            input.text = d.s.name.replace(/[\\/]/g, "-") + qsTr(" - Copie")
            d.openPage("portable",qsTr("Créer une copie autonome"),
                qsTr("Un nouveau dossier sera créé avec le projet et ses médias. Le dossier actuel ne sera pas modifié."),
                qsTr("Créer la copie"), () => d.app.send("portable", {url:parentUrl+"/"+encodeURIComponent(input.text.trim())}))
        }
    }
    Files.FileDialog {
        id: video
        property bool insert: false
        title: insert ? qsTr("Importer les médias en fin de séquence") : qsTr("Ajouter au chutier")
        fileMode: Files.FileDialog.OpenFiles
        nameFilters: [qsTr("Vidéos (*.mkv *.mp4 *.mov *.webm *.avi *.m4v *.mts *.mxf *.mpg *.mpeg)"), qsTr("Tous les fichiers (*)")]
        onAccepted: d.dropFiles(selectedFiles,insert)
    }
    Files.FileDialog {
        id: reconnect
        property double jobId: 0
        title: qsTr("Retrouver l’original")
        onAccepted: {
            if (!jobId) { d.dropFiles([selectedFile],false,d.s.activeTrack,undefined,d.source.id); return }
            const url = selectedFile.toString()
            d.updateJob(jobId,{url,name:d.fileName(url),allowHdr:false,state:"pending",reason:""})
            d.nextImport()
        }
    }
    Files.FileDialog {
        id: captions
        title: qsTr("Importer les sous-titres")
        nameFilters: [qsTr("Sous-titres SubRip (*.srt)"), qsTr("Tous les fichiers (*)")]
        onAccepted: d.app.send("subtitles", {url:selectedFile.toString()})
    }
    Files.FileDialog {
        id: captionsOutput
        title: qsTr("Exporter les sous-titres SRT…")
        fileMode: Files.FileDialog.SaveFile
        defaultSuffix: "srt"
        nameFilters: [qsTr("Sous-titres SubRip (*.srt)")]
        onAccepted: d.app.send("exportSrt",{url:selectedFile.toString()})
    }
    Files.FileDialog {
        id: destination
        title: qsTr("Choisir un nouveau fichier de sortie")
        fileMode: Files.FileDialog.SaveFile
        options: Files.FileDialog.DontConfirmOverwrite
        defaultSuffix: d.extensions[d.profile]
        nameFilters: [qsTr("Vidéo (*.") + defaultSuffix + ")"]
        onAccepted: {
            if (!selectedFile.toString().toLowerCase().endsWith("." + defaultSuffix)) {
                d.details(qsTr("Choisissez une sortie portant l’extension .") + defaultSuffix)
                return
            }
            d.verifyExport(selectedFile.toString(),d.exportChoice)
        }
    }
    // La vérification peut rester en arrière-plan. Au retour, le jeton et
    // les bornes doivent encore désigner la révision montrée dans la fiche.
    Tool {
        objectName: "preflightReopen"
        parent: d.app.contentItem
        z: 20
        anchors { right: parent.right; bottom: parent.bottom; rightMargin: 12; bottomMargin: 38 }
        visible: !!d.delivery && !d.modalActive && !d.app.fullMonitor
        symbol: verification.icon
        text: verification.label
        compact: true
        onClicked: verification.open()
    }
    Popup {
        id: verification
        objectName: "preflightDialog"
        parent: Overlay.overlay
        anchors.centerIn: parent
        modal: true
        focus: true
        width: Math.min(570,d.app.width-32)
        height: Math.min(problem || ready ? 440 : 330,d.app.height-32)
        padding: 16
        closePolicy: Popup.NoAutoClose
        background: Rectangle { radius: 5; color: d.t.panel; border.color: d.t.border }
        readonly property var result: d.delivery && d.delivery.id===d.s.preflight?.id ? d.s.preflight : null
        readonly property bool current: d.currentExport(d.delivery) && !!result
        readonly property bool ready: current && result.state==="ready"
        readonly property bool checking: current && result.state==="checking"
        readonly property bool problem: !ready && !checking
        readonly property string icon: checking ? "loop" : ready ? "check" : "alert"
        readonly property string label: checking ? qsTr("Vérification de l’export…")
            : ready ? qsTr("Export prêt à confirmer") : qsTr("Export à vérifier")
        function byteSize(bytes) {
            if (bytes < 1024 * 1024) return qsTr("%1 Kio").arg(Math.floor(bytes/1024))
            if (bytes < 1024 * 1024 * 1024) return qsTr("%1 Mio").arg((bytes/1048576).toFixed(1))
            return qsTr("%1 Gio").arg((bytes/1073741824).toFixed(2))
        }
        readonly property string capacity: {
            const disk = result?.space
            if (!disk) return ""
            return "\n\n" + qsTr("Espace libre %1   ·   Estimation %2")
                .arg(byteSize(disk.availableBytes)).arg(byteSize(disk.estimatedBytes)) + "\n"
                + (disk.warning ? qsTr("L’estimation dépasse l’espace libre. Choisissez un autre volume ou libérez de la place.")
                    : qsTr("La taille finale dépend de la compression des images et du son."))
        }
        readonly property string details: d.delivery?.issue || (!current
            ? qsTr("Le montage ou la plage a changé. Relancez la vérification pour actualiser les paramètres.")
            : checking ? qsTr("Contrôle des originaux, des polices, de l’encodeur et de la destination. Aucun fichier créé.")
            : ready ? qsTr("Vérification réussie. Le rendu utilisera les originaux de cette révision. Vous pourrez continuer à monter.") + capacity
            : result.message)
        onOpened: minimizeCheck.forceActiveFocus(Qt.TabFocusReason)
        Shortcut { sequence: "Escape"; enabled: verification.visible; onActivated: d.cancelCheck() }
        contentItem: ColumnLayout {
            spacing: 10
            RowLayout {
                Layout.fillWidth: true
                Glyph {
                    visible: verification.checking
                    symbol: "loop"
                    ink: d.t.accent
                    implicitWidth: 18
                    RotationAnimator on rotation {
                        from: 0; to: 360; duration: 1300; loops: Animation.Infinite
                        running: verification.visible && verification.checking
                    }
                }
                Glyph {
                    visible: !verification.checking
                    symbol: verification.icon
                    ink: verification.problem || verification.result?.space?.warning ? d.t.amber : d.t.accent
                    implicitWidth: 18
                }
                Text {
                    Layout.fillWidth: true
                    font.pixelSize: 17; font.weight: Font.DemiBold
                    color: d.t.text; text: verification.label
                }
            }
            Text {
                Layout.fillWidth: true
                text: d.delivery ? d.delivery.title + "   ·   " + (d.delivery.profile || "") : ""
                font.pixelSize: 13; font.weight: Font.DemiBold
                color: d.t.accent
            }
            ScrollView {
                id: review
                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.minimumHeight: 40
                clip: true
                contentWidth: availableWidth
                ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
                TextArea {
                    objectName: "preflightDetails"
                    text: {
                        if (!d.delivery) return ""
                        const destination = d.delivery.summary + "\n" + (verification.result?.path || d.delivery.url)
                        return verification.problem ? verification.details + "\n\n" + destination
                            : destination + "\n\n" + verification.details
                    }
                    textFormat: TextEdit.PlainText
                    readOnly: true
                    selectByMouse: true
                    Accessible.name: verification.label
                    font.pixelSize: 13; color: d.t.text
                    wrapMode: TextEdit.Wrap
                    leftPadding: 0; rightPadding: 16
                    background: null
                    onTextChanged: cursorPosition = 0
                }
            }
            RowLayout {
                Layout.fillWidth: true
                Tool {
                    id: minimizeCheck
                    objectName: "preflightMinimize"
                    text: qsTr("Réduire")
                    compact: true
                    flat: true
                    onClicked: verification.close()
                }
                Tool {
                    objectName: "preflightChange"
                    text: qsTr("Modifier la sortie…")
                    compact: true
                    onClicked: { d.cancelCheck(); Qt.callLater(d.prepareExport) }
                }
                Item { Layout.fillWidth: true }
                Tool {
                    objectName: "preflightCancel"
                    text: qsTr("Annuler")
                    onClicked: d.cancelCheck()
                }
                Tool {
                    objectName: "preflightSubmit"
                    text: verification.problem ? qsTr("Réessayer") : qsTr("Exporter")
                    prominent: true
                    enabled: !!d.delivery && !verification.checking
                    onClicked: {
                        if (verification.ready) d.confirmExport()
                        else d.verifyExport(d.delivery.url,d.exportContext())
                    }
                }
            }
        }
    }
    Popup {
        id: sheet
        onClosed: if (d.page === "sourceFormat") Qt.callLater(d.nextImport)
        objectName: "projectDialog"
        parent: Overlay.overlay
        anchors.centerIn: parent
        width: Math.min(d.page === "renders" || d.page === "export" ? 560 : 484,d.app.width-32)
        height: Math.min(d.app.height-36,body.implicitHeight+40)
        modal: true
        focus: true
        padding: 20
        closePolicy: Popup.CloseOnEscape
        background: Rectangle { radius: 5; border.color: d.t.border; color: d.t.panel }
        onOpened: {
            if (input.visible) input.forceActiveFocus()
            else if (d.saveBefore) saveAction.forceActiveFocus(Qt.TabFocusReason)
        }
        contentItem: Flickable {
            contentWidth: width
            contentHeight: body.implicitHeight
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            ScrollBar.vertical: ScrollBar {}
            ColumnLayout {
                id: body
                width: parent.width
                spacing: 15
                Text {
                    Layout.fillWidth: true
                    text: d.heading
                    textFormat: Text.PlainText
                    color: d.t.text
                    font.pixelSize: 17
                    font.weight: Font.DemiBold
                    wrapMode: Text.Wrap
                }
                Text {
                    Layout.fillWidth: true
                    text: d.message
                    textFormat: Text.PlainText
                    color: d.t.text
                    visible: !!text
                    font.pixelSize: 13
                    lineHeight: 1.22
                    wrapMode: Text.Wrap
                }
                Field {
                    id: input
                    onCanceled: sheet.close()
                    Layout.fillWidth: true
                    visible: d.page === "name" || d.page === "frame" || d.page === "portable"
                    Accessible.name: d.heading
                    onAccepted: { if (acceptAction.enabled) d.finish() }
                }
                RowLayout {
                    Layout.fillWidth: true
                    visible: d.page === "format"
                    Repeater {
                        model: [qsTr("Paysage 16:9"),"Portrait 9:16",qsTr("Carré 1:1")]
                        Tool {
                            required property int index
                            required property string modelData
                            text: modelData
                            active: d.aspect === index
                            Layout.fillWidth: true
                            onClicked: d.aspect = index
                        }
                    }
                }
                ColumnLayout {
                    Layout.fillWidth: true
                    visible: d.page === "export"
                    spacing: 5
                    Repeater {
                        model: d.profiles
                        Tool {
                            required property int index
                            required property string modelData
                            Layout.fillWidth: true
                            active: d.profile === index
                            text: modelData
                            onClicked: d.profile = index
                        }
                    }
                }
                RenderList {
                    app: d.app
                    Layout.fillWidth: true
                    visible: d.page === "renders"
                }
                RowLayout {
                    Layout.fillWidth: true
                    Tool {
                        visible: d.page === "export" && d.s.renders.length > 0
                        text: qsTr("File de rendus")
                        onClicked: d.showRenders()
                    }
                    Item { Layout.fillWidth: true }
                    Tool {
                        visible: d.page !== "info"
                        text: d.page === "sourceFormat" ? qsTr("Garder le format") : d.page === "migration" ? qsTr("Rester en lecture seule") : d.page === "renders" ? qsTr("Fermer") : qsTr("Annuler")
                        onClicked: sheet.close()
                    }
                    Tool {
                        id: acceptAction
                        objectName: "acceptProjectAction"
                        text: d.verb
                        prominent: d.page !== "warning"
                        danger: d.page === "warning"
                        enabled: d.page === "frame" ? d.app.frameNumber(input.text)>=0 && d.app.frameNumber(input.text)<d.app.duration
                              : d.page === "portable" ? !!input.text.trim() && ![".",".."].includes(input.text.trim()) && !/[\\/]/.test(input.text)
                              : d.page !== "name" || !!input.text.trim()
                        onClicked: d.finish()
                    }
                    Tool {
                        id: saveAction
                        objectName: "saveBeforeChange"
                        visible: !!d.saveBefore
                        prominent: true
                        symbol: "save"
                        text: d.s.path && !d.s.readOnly ? qsTr("Enregistrer") : qsTr("Enregistrer sous…")
                        onClicked: {
                            const action = d.saveBefore
                            sheet.close()
                            d.save(action)
                        }
                    }
                }
            }
        }
    }
}
