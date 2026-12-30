import QtQuick
import "../qml"
import "../qml/Timecode.js" as ClockCode

// Ce scénario utilise le point d'entrée natif, son vrai Studio et ses décodeurs.
Main {
    id: editor
    property var links
    property string base: Qt.application.arguments[Qt.application.arguments.indexOf("--exercise")+1]
    property var samples: [0,25,50,75,99,100,199]
    property int sampleIndex: -1
    readonly property bool portraitOnly: Qt.application.arguments.includes("--portrait-only")
    readonly property bool nestedOnly: Qt.application.arguments.includes("--nested-only")
    property int step: nestedOnly ? 21 : portraitOnly ? 19 : 0
    property int cycle: 0
    property double serialBefore: 0
    property double savedRevision: 0
    property real deadline: Date.now()+300000
    property real formatDeadline: 0

    function previewY(y) {
        const target = {id:state.selectedTitle,property:"y"}
        send("beginGesture",target)
        send("previewGesture",Object.assign(target,{op:"set",frame:state.frame,value:y}))
    }

    function check(ok,details) {
        if (!ok) {
            console.error("GM_FAIL", step, details, editor.state.error)
            runner.stop()
            Qt.exit(9)
            throw new Error(details)
        }
    }

    function findControl(name, item = contentItem) {
        if (item.objectName===name) return item
        for (const child of item.children) {
            const found = findControl(name, child)
            if (found) return found
        }
        return null
    }

    function clickControl(name) {
        const button = findControl(name)
        check(button?.visible && button.enabled, "Commande accessible · " + name)
        button.click()
        check(!state.error, "Commande du studio · " + name)
    }

    // L’insertion et la proposition de cadrage sont deux événements.
    // La sonde du média ou Qt.callLater peuvent encore être en attente.
    function formatDialogReady(details) {
        if (!dialogs.modalActive) {
            if (!formatDeadline) formatDeadline = Date.now() + 5000
            check(Date.now() < formatDeadline, details + " · dialogue absent")
            return false
        }
        formatDeadline = 0
        check(dialogs.page === "sourceFormat" && typeof dialogs.commit === "function", details)
        return true
    }

    readonly property int shotIndex: Qt.application.arguments.indexOf("--library-shot")
    readonly property bool libraryOnly: Qt.application.arguments.includes("--library-only")
    function showLibraryItem(key) {
        const panel = creative
        const catalog = libraryData.moves.concat(libraryData.effects)
        const item = catalog.find(entry => entry.key === key)
        check(!!item, "Entrée du catalogue · " + key)
        panel.show(item.family)
        panel.choose(panel.candidates.findIndex(spec => spec.key === key))
        check(panel.current?.key===key, "Sélection · " + key)
    }
    // Le premier parcours exerce chaque entrée avec un aller-retour Annuler.
    // Le second construit un film pour le contrôle indépendant des pixels.
    property int libraryIndex: 0
    function exerciseLibrary() {
        const panel = creative
        const controls = name => findControl(name,panel.contentItem)
        const s = state
        const entries = libraryData.moves.concat(libraryData.effects)
        switch (step) {
        case 0:
            if (!s.serial) return
            check(entries.length===35 && new Set(entries.map(i=>i.key)).size===35,"Catalogue complet")
            send("format",{width:320,height:180})
            selectTitle(s.titles[0].id)
            clickControl("showLibrary")
            check(panel.conflicts.length===1 && !panel.ready,"Protection des clés")
            panel.applyCurrent()
            check(!s.error && !panel.ready && panel.visible,"Clés inchangées sans accord")
            controls("replaceMotionKeys").click()
            controls("libraryDuration").commit(18)
            controls("libraryApply").click()
            check(!s.error && !panel.visible && titleKeys[titleKeys.length-1].at===17,"Entrée du titre en 18 images")
            send("undo")
            check(titleKeys[0].at===25,"Annulation du modèle")
            selectClip(s.clips[0].id)
            step=1
            return
        case 1:
            showLibraryItem(entries[libraryIndex].key)
            step=2
            return
        case 2: {
            const spec=entries[libraryIndex]
            const sample=controls("librarySample")
            if (sample.status===Image.Loading) return
            check(sample.status===Image.Ready && sample.sourceSize.width===320 && panel.ready,"Exemple · "+spec.key)
            if (spec.family!==0) {
                const dial = controls("libraryIntensity")
                const wanted = (spec.initial-spec.lo)/(spec.hi-spec.lo)
                check(Math.abs(dial.position-wanted)<0.0001 && panel.amount===spec.initial,"Position du curseur · "+spec.key)
            }
            const before=s.revision
            controls("libraryApply").click()
            check(!s.error && !panel.visible && s.revision===before+1,"Commande unique · "+spec.key)
            if (spec.family===0)
                check(spec.clip.every(k => motion.curve(k).length>=spec.minFrames) && motion.kind===spec.clip[0],"Canaux · "+spec.key)
            else check(clipItem.look.effects[0].kind===spec.key,"Effet · "+spec.key)
            send("undo")
            check(!s.error && !clipItem.look.effects?.length && !Object.keys(clipItem.curves||{}).length,"Annulation · "+spec.key)
            console.log("GM_LIBRARY",spec.key)
            step = ++libraryIndex<entries.length ? 1 : 3
            return
        }
        case 3: {
            send("split",{frame:50})
            check(s.clips.length===3,"Trois plans pour la pile")
            const effects=libraryData.effects.slice(5)
            const ids=s.clips.map(c=>c.id)
            const moves=["kenburns","pulse","drift"]
            for(let i=0;i<ids.length;i++) {
                selectClip(ids[i])
                send("motionPreset",{id:ids[i],kind:moves[i],frames:0})
                for (const e of effects.slice(i*6,i*6+6))
                    send("effect",{id:ids[i],op:"add",kind:e.key,amount:e.initial/e.factor})
                check(!s.error && clipItem.look.effects.length===6 && !!clipItem.curves.zoom,"Pile animée")
            }
            send("saveAs",{url:base+"/bibliotheque"})
            step=4
            return
        }
        case 4:
            check(!s.dirty,"Sauvegarde des effets")
            activateProject("new")
            activateProject("open",{url:base+"/bibliotheque"})
            step=200
            return
        case 200:
            check(s.clips.every(c=>c.look.effects.length===6 && !!c.curves.zoom),"Réouverture de la pile")
            send("export",{url:base+"/bibliotheque.mkv",start:0,end:200})
            step=5
            return
        case 5:
            if (!sample("bibliotheque")) return
            console.log("GM_LIBRARY_OK")
            runner.stop()
            Qt.exit(0)
        }
    }

    function exerciseEffects() {
        revealInspector()
        clickControl("showEffects")
        clickControl("lookSection3")
        const stack = findControl("clipEffects")
        check(stack?.visible && stack.canAdd && stack.count===0, "Pile du plan sélectionné")
        const baseExposure = clipItem.look.exposure
        stack.append(stack.catalog.find(spec=>spec.key==="saturation"))
        check(!state.error && stack.count===1 && stack.effects[0].amount===1.1, "Ajout de saturation")
        const first = stack.effects[0].id
        clickControl("effectDuplicate_0")
        check(stack.count===2 && stack.effects[1].id!==first, "Deux effets indépendants")
        const second = stack.effects[1].id
        findControl("effectAmount_1").commit(75)
        check(!state.error && stack.effects[1].amount===0.75 && stack.effects[0].amount===1.1, "Intensité en pourcentage")
        clickControl("effectToggle_1")
        clickControl("effectUp_1")
        check(!stack.effects[0].enabled && stack.effects[0].id===second && stack.effects[1].id===first,
              "Montée et désactivation sans perte de la cible")
        clickControl("effectCopy")
        check(state.copiedEffects===2,"Copie des deux effets")
        clickControl("effectPaste")
        check(dialogs.modalActive && dialogs.page==="warning","Confirmation avant remplacement")
        dialogs.commit=null
        dialogs.finish()
        const previous=clipItem.id
        const destination=state.clips.find(c=>c.id!==previous)
        selectClip(destination.id)
        clickControl("effectPaste")
        check(stack.count===2 && !stack.effects[0].enabled && stack.effects[0].id!==second
            && stack.effects[1].enabled && stack.effects[1].id!==first,"Copie indépendante ordonnée")
        send("undo")
        check(stack.count===0,"Un seul Annuler pour la pile")
        selectClip(previous)
        check(stack.effects[0].id===second,"Pile d’origine conservée")
        console.log("GM_COPY_OK")
        clickControl("effectDown_0")
        clickControl("effectRemove_0")
        check(stack.count===1 && stack.effects[0].id===second, "Retrait ciblé")
        clickControl("effectReset")
        check(stack.count===0 && clipItem.look.exposure===baseExposure, "Réglages de base conservés")
        send("undo")
        check(!state.error && stack.count===1 && stack.effects[0].amount===0.75 && !stack.effects[0].enabled,
              "Annuler la suppression de la pile")
        send("redo")
        check(!state.error && stack.count===0, "Rétablir la pile vide")
        clickControl("lookSection0")
        clickControl("showProperties")
    }

    function sample(label) {
        if (sampleIndex >= 0) {
            if (state.serial <= serialBefore || state.serial !== state.previewRequest) return false
            check(state.frame===samples[sampleIndex] && state.programFrame===state.frame &&
                  state.programIntent==="exact" && !state.usingProxy, "Image exacte du moniteur · "+label)
            console.log("GM_FRAME",label,state.frame,state.serial)
        }
        sampleIndex++
        if (sampleIndex === samples.length) {
            sampleIndex=-1
            return true
        }
        serialBefore=state.serial
        seek(samples[sampleIndex])
        return false
    }

    Timer {
        id: runner
        interval: 45
        repeat: true
        running: true
        onTriggered: {
            const root = editor
            const s = editor.state
            editor.check(Date.now() < editor.deadline, "Délai dépassé")
            // Le premier fichier du lot est volontairement absent. Laisser
            // la file traiter l'erreur avant de vérifier les deux suivants.
            if (editor.step===110 && (root.dialogs.currentImport ||
                root.dialogs.jobs.some(j => j.state==="pending" || j.state==="running"))) return
            editor.check(!s.error, "Erreur de session")
            if (editor.step===215 && s.review) {
                editor.check(s.review.items.length===1 && s.review.items[0].id===513 &&
                    s.review.items[0].count===0, "Original déplacé hors montage")
                root.send("acceptOpen",{candidate:s.review.candidate,readOnly:false})
                return
            }
            if (editor.step===204 && s.review) {
                editor.check(s.review.items.length===1 && s.review.items[0].count===1, "Original absent et plan concerné")
                root.send("acceptOpen",{candidate:s.review.candidate,readOnly:false})
                return
            }
            if (s.busy || s.saving || s.progress >= 0) return
            if (editor.shotIndex>0) {
                if (!s.serial) return
                runner.stop()
                editor.showLibraryItem(Qt.application.arguments[editor.shotIndex+1])
                return
            }
            if (editor.libraryOnly) {
                editor.exerciseLibrary()
                return
            }
            switch (editor.step) {
            case 0:
                if (!s.serial) return
                editor.check(s.frame === 50 && s.y === 567 && s.clips.length === 2, "Ouverture Horizon")
                for (const [index,code] of [[1799,"00:00:59;29"],[1800,"00:01:00;02"],[17982,"00:10:00;00"]])
                    editor.check(ClockCode.format(index,[30000,1001],true)===code &&
                        ClockCode.parse(code,[30000,1001],true)===index, "Code temporel compensé")
                root.send("split",{frame:50})
                editor.check(s.clips.length === 3 && s.canUndo, "Coupe liée")
                root.send("undo")
                editor.check(s.clips.length === 2, "Annulation")
                editor.previewY(490)
                editor.check(s.y === 490 && s.titles[0].keys.length === 2,"Geste provisoire")
                root.send("cancelGesture")
                editor.check(s.y === 567,"Abandon du geste")
                root.changeLayout(1)
                root.changeLayout(2)
                root.changeLayout(0)
                editor.check(s.frame === 50 && s.y === 567 && root.titleItem,"Dispositions")
                root.send("export",{url:editor.base+"/temoin.mkv"})
                editor.check(s.progress === 0,"Démarrage export")
                root.setY(660)
                editor.check(s.y === 660 && root.titleKeys.length === 3, "Montage en cours de rendu")
                root.send("undo")
                break
            case 1:
                if (!editor.sample("temoin")) return
                root.activateProject("new")
                if (!root.showBin) root.toggleBin()
                root.activateProject("open",{url:editor.base+"/chutier"})
                editor.step=215
                return
            case 215:
                editor.check(s.assets[512].missing,"Portrait manquant dans le chutier")
                root.send("relink",{id:513,url:editor.base+"/mires/aurore.mkv"})
                editor.step=216
                return
            case 216:
                editor.check(!s.assets[512].missing && s.dirty,"Identité du portrait retrouvé")
                root.send("save")
                editor.step=217
                return
            case 217:
                editor.check(!s.dirty,"Reliaison enregistrée")
                root.activateProject("new")
                root.activateProject("open",{url:editor.base+"/chutier"})
                editor.step=220
                return
            case 220:
                editor.check(s.assets.length===513 && !s.clips.length,"Chutier enregistré sans plans")
                editor.findControl("binList").positionViewAtEnd()
                editor.step=221
                return
            case 221:
                editor.findControl("binList").positionViewAtBeginning()
                editor.findControl("mediaBin").sortOrder="name"
                editor.check(editor.findControl("binList").model[0].id===513,"Tri par nom")
                editor.findControl("binSearch").text="Aurore 513"
                editor.step=222
                return
            case 222: {
                const list=editor.findControl("binList")
                const last=s.assets[512]
                editor.check(list.count===1 && list.model[0].id===513,"Recherche du portrait VFR")
                if (!s.thumbs[last.id] || !s.waveforms[last.id]?.length) return
                root.dialogs.insertStored("insertAssets",{ids:[last.id],track:s.activeTrack,start:0},last)
                editor.step=223
                return
            }
            case 223:
                if (!editor.formatDialogReady("Proposition après réouverture")) return
                root.dialogs.finish()
                editor.check(s.format.width===180 && s.format.height===320 && s.format.fps[0]===25
                    && s.format.audio_hz===48000,"Format portrait, grille temporelle inchangée")
                root.send("undo")
                editor.check(s.format.width===1920 && s.clips.length===1,"Annuler le cadrage")
                root.send("redo")
                editor.check(s.format.width===180,"Rétablir le cadrage")
                console.log("GM_BIN_513_OK")
                root.activateProject("new",{discard:true})
                editor.step=224
                return
            case 224:
                root.dialogs.dropFiles(["absent","plan-a","plan-b"].map(name=>editor.base+"/mires/"+name+".mkv"))
                editor.step=110
                return
            case 110: {
                const failures = root.dialogs.jobs
                editor.check(failures.length===1 && failures[0].state==="failed" && failures[0].name==="absent.mkv"
                    && failures[0].reason.length>0, "Seul le fichier absent reste à traiter")
                editor.check(s.assets.length===2 && !s.clips.length && !root.dialogs.modalActive, "Import au chutier seul")
                root.dialogs.ignoreJob(failures[0].id)
                const bin = editor.findControl("mediaBin")
                bin.selectAllMedia()
                editor.check(!root.dialogs.jobs.length && bin.canAppend, "Sélection des deux médias du chutier")
                editor.clickControl("binAppendSelection")
                editor.step=111
                return
            }
            case 111:
                if (!editor.formatDialogReady("Format à l’insertion depuis le chutier")) return
                root.dialogs.commit = null
                root.dialogs.finish()
                editor.check(s.clips.length===2 && s.clips[0].asset===s.assets[0].id && s.clips[1].asset===s.assets[1].id &&
                    s.clips[0].start===0 && s.clips[1].start===s.clips[0].end, "Insertion groupée dans l’ordre du chutier")
                root.send("undo")
                editor.check(!s.error && !s.clips.length && s.assets.length===2, "Un seul Annuler préserve les originaux du chutier")
                root.activateProject("new")
                root.dialogs.dropFiles([editor.base+"/mires/plan-a.mkv"],true)
                editor.step=2
                return
            case 2:
                if (root.dialogs.currentImport) return
                if (!editor.formatDialogReady("Format proposé au premier plan")) return
                root.dialogs.finish()
                editor.check(!s.error && s.format.width===640 && s.format.height===360 && s.format.fps[0]===25, "Dimensions de la première source")
                root.send("undo")
                editor.check(!s.error && s.format.width===1920 && s.format.height===1080,"Retour au 1080p")
                editor.check(s.clips.length===1 && s.assets[0].frames===125,"Premier plan")
                root.send("trim",{id:s.clips[0].id,start:0,end:100})
                root.send("import",{url:editor.base+"/mires/plan-b.mkv"})
                break
            case 3:
                editor.check(s.clips.length===2, "Deuxième plan")
                root.send("trim",{id:s.clips[1].id,start:110,end:210})
                root.seek(105)
                editor.check(!root.workRange.markClip() && !root.rangeSet &&
                             root.routing.editPoint(false)===100 && root.routing.editPoint(true)===110,
                             "Les deux bords du vide sont accessibles sans marquer un plan")
                root.send("move",{id:s.clips[1].id,start:100})
                editor.check(s.clips[1].source_in===10 && s.clips[1].start===100,"Raccord")
                root.seek(0)
                root.send("addTitle",{text:"HORIZON"})
                root.seek(25)
                root.send("setKey",{frame:25,y:810,mode:"smooth"})
                root.seek(75)
                root.send("setKey",{frame:75,y:324,mode:"hold"})
                root.seek(50)
                editor.check(s.y===567 && root.titleKeys.length===2,"Animation")
                root.setMode({bezier:{x1:0.25,y1:0,x2:0.5,y2:1}})
                editor.check(s.y!==567 && root.titleKeys.length===2,"Tangentes")
                root.send("saveAs",{url:editor.base+"/montage"})
                editor.step=101
                return
            case 101:
                editor.step=3
                editor.check(!s.dirty,"Sauvegarde")
                editor.savedRevision=s.revision
                root.activateProject("new")
                root.activateProject("open",{url:editor.base+"/montage"})
                editor.step=201
                return
            case 201:
                editor.step=3
                editor.check(s.revision===editor.savedRevision && !s.readOnly,"Réouverture")
                root.send("export",{url:editor.base+"/raccord.mkv",start:0,end:200})
                break
            case 4:
                if (!editor.sample("raccord")) return
                editor.check(s.clips.length===2 && root.titleKeys.length===2,"Persistance")
                root.send("portable",{url:editor.base+"/portable"})
                break
            case 5:
                root.activateProject("open",{url:editor.base+"/portable"})
                editor.step=202
                return
            case 202:
                editor.check(s.assets.length===2 && s.clips[1].source_in===10,"Copie autonome")
                root.send("index",{id:s.assets[1].id,frame:19})
                editor.step=15
                return
            case 15:
                editor.check(s.status.kind==="indexed" && root.dialogs.modalActive &&
                             root.dialogs.message.includes("source 19"),"Index des images")
                root.dialogs.finish()
                root.dialogs.insert(s.assets[1])
                editor.step=9
                return
            case 9:
                if (!s.sourceSerial) return
                editor.check(s.sourceId===s.assets[1].id && s.sourceFrame===0,"Moniteur source")
                root.dialogs.sourceViewer.sideBySide = true
                root.dialogs.sourceViewer.run(false)
                editor.check(s.sourcePlaying && !s.playing,"Transport source autonome")
                editor.step=112
                return
            case 112:
                if (s.sourceCursor < 5) return
                editor.check(s.frame===0 && (s.sourceAudio==="silent" || s.sourceAudio==="fallback"),
                             "Repli audio de la source sans déplacer le programme")
                root.dialogs.sourceViewer.pause()
                editor.check(!s.sourcePlaying,"Pause source")
                root.dialogs.sourceViewer.run(true)
                editor.step=113
                return
            case 113:
                if (s.sourcePlaying || s.sourceFrame!==0) return
                editor.check(s.sourceCursor===0 && s.frame===0, "Lecture inverse de la source")
                root.dialogs.sourceViewer.sideBySide = false
                root.dialogs.sourceViewer.markIn(10)
                root.dialogs.sourceViewer.markOut(19)
                editor.step=10
                return
            case 10: {
                if (s.sourceFrame!==19) return
                editor.check(s.frame===0,"Indépendance de la tête programme")
                const viewer=root.dialogs.sourceViewer
                viewer.targetFrame=40
                viewer.mode="overwrite"
                viewer.insert()
                editor.check(!s.error && s.clips.length===4 && s.clips[1].start===40 && s.clips[1].end===50 && s.clips[1].source_in===10,"Écrasement")
                root.send("undo")
                root.send("insert",{id:s.assets[1].id,sourceIn:10,duration:10,start:40,mode:"ripple"})
                editor.check(s.clips.length===4 && s.clips[3].start===110,"Insertion avec décalage")
                root.send("undo")
                root.send("save")
                editor.step=102
                return
            }
            case 102: {
                editor.step=10
                editor.check(!s.dirty && s.clips.length===2 && !s.error,"Barrière de sauvegarde")
                root.send("proxy",{id:s.assets[0].id})
                editor.step=6
                return
            }
            case 6: {
                const asset=s.assets[0].id
                editor.check(s.proxies[asset]==="ready","Proxy prêt")
                root.send("discardProxy",{id:asset})
                editor.check(!s.proxies[asset],"Retrait du proxy")
                root.activateProject("demo")
                const title=s.titles[0].id
                root.send("nest",{ids:[title]})
                editor.check(s.instances.length===1 && !s.titles.length,"Regrouper")
                const first=s.instances[0].id
                root.send("duplicateInstance",{id:first,start:25})
                editor.check(s.instances.length===2 && s.instances[0].count===2,"Lien")
                const second=s.instances[1].id
                root.send("openInstance",{id:second})
                editor.check(s.breadcrumb && s.frame===50 && s.localFrame===25 && s.y===810,"Temps local")
                editor.previewY(520)
                editor.check(s.y===520,"Geste dans la définition")
                root.send("cancelGesture")
                root.setY(515)
                root.send("up")
                root.send("openInstance",{id:first})
                root.seek(25)
                editor.check(s.y===515 && s.titles[0].keys.length===2,"Propagation")
                root.send("up")
                root.send("independent",{id:second})
                editor.check(s.instances[0].count===1 && s.instances[1].count===1,"Délier")
                root.send("openInstance",{id:second})
                root.seek(50)
                root.setY(420)
                root.send("up")
                root.send("openInstance",{id:first})
                root.seek(25)
                editor.check(s.y===515 && !s.error,"Définitions distinctes")
                root.send("up")
                root.send("look",{id:s.clips[0].id,look:{zoom:1.26,exposure:2,audio_in:12}})
                editor.check(s.clips[0].look.audio_in===12 && s.clips[0].look.end===100,"Fondus et effets")
                root.send("subtitles",{url:editor.base+"/titres.srt"})
                editor.check(s.titles.length===1 && s.titles[0].start===13,"Sous-titres")
                root.send("format",{width:1080,height:1920})
                editor.check(s.format.width===1080 && s.format.height===1920,"Format portrait")
                root.send("undo")
                editor.check(s.format.height===1080,"Annuler portrait")
                root.send("exportSrt",{url:editor.base+"/reexport.srt"})
                editor.step=16
                return
            }
            case 16:
                editor.check(s.status.kind==="wroteSrt", "Réexport des sous-titres")
                root.activateProject("new")
                editor.step=7
                return
            case 7:
                if (!s.serial) return
                if (editor.cycle > 0) root.send("measure",{cycle:editor.cycle})
                if (editor.cycle < 30) {
                    root.activateProject("open",{url:editor.base+"/portable"})
                    editor.step=203
                    return
                }
                root.activateProject("open",{url:editor.base+"/retrouver"})
                editor.step=204
                return
            case 203:
                editor.check(s.assets.length===2 && !s.readOnly,"Cycle ouverture")
                editor.cycle++
                editor.step=8
                return
            case 204:
                editor.check(s.assets[1].missing && !s.assets[0].missing, "Média manquant")
                root.send("relink",{id:s.assets[1].id,url:editor.base+"/mires/plan-b.mkv"})
                editor.step=11
                return
            case 11:
                editor.check(!s.assets[1].missing && s.dirty,"Média retrouvé")
                root.send("save")
                editor.step=103
                return
            case 103:
                editor.step=11
                editor.check(!s.dirty && !s.error,"Rétablissement du lien")
                root.activateProject("demo")
                root.seek(99)
                root.send("loop")
                editor.check(s.looping && s.frame===75,"Début de boucle")
                editor.step=12
                return
            case 12:
                if (s.frame<102) return
                editor.check(s.playing && s.looping && s.frame<125,"Avance sans périphérique sonore")
                root.send("play")
                editor.check(s.frame===99 && !s.playing,"Retour au départ")
                root.activateProject("open",{url:editor.base+"/ancien"})
                editor.step=205
                return
            case 205:
                editor.check(s.migration && s.readOnly && s.name==="Horizon", "Ancien projet protégé")
                root.seek(50)
                editor.check(s.values.y===567 && root.titleKeys[0].at===25, "Anciennes clés projetées")
                root.markIn()
                root.markOut()
                editor.check(root.rangeIn===50 && root.rangeEnd===51 && !s.dirty && s.readOnly,
                             "Plage de travail en lecture seule")
                root.send("saveAs",{url:editor.base+"/converti"})
                editor.step=104
                return
            case 104:
                editor.step=12
                editor.check(!s.migration && !s.readOnly && !s.dirty,"Conversion sur copie")
                root.activateProject("motion")
                editor.check(s.frame===50 && s.values.x===960 && s.values.y===567 &&
                       s.values.size===130 && s.values.opacity===0.8 && Math.abs(s.values.zoom-1.1)<1e-8 &&
                       s.values.pan_x===0 && s.values.pan_y===0, "Sept propriétés à mi-course")
                editor.check(s.trajectory.some(p => p.key && p.frame===25 && p.x===720 && p.y===810) &&
                             s.bounds.length===4 && s.bounds[2]>100, "Trajectoire et contours")
                root.send("export",{url:editor.base+"/mouvement.mkv"})
                break
            case 13:
                if (!editor.sample("mouvement")) return
                editor.check(!root.rangeSet, "Plage effacée au changement de document")
                root.seek(75)
                root.markIn()
                root.seek(124)
                root.markOut()
                editor.check(root.rangeIn===75 && root.rangeEnd===125, "Dernière image incluse")
                editor.samples=[75,76,96,99,100,101,124]
                editor.step=230
                return
            case 230:
                if (!editor.sample("extrait")) return
                editor.samples=[0,25,50,75,99,100,199]
                root.dialogs.verifyExport(editor.base+"/extrait.mkv",root.dialogs.exportContext())
                editor.step=231
                return
            case 231:
                if (s.preflight?.state==="checking") return
                editor.check(s.preflight?.state==="ready" && s.progress<0, "Préparation de l’extrait")
                root.dialogs.confirmExport()
                editor.check(!s.preflight && s.progress===0, "Export de l’extrait")
                root.clearRange()
                editor.step=232
                return
            case 232:
                editor.step=13
                editor.check(!root.rangeSet && !s.dirty, "Bornes figées pendant le rendu")
                root.seek(50)
                root.motion.choose("x")
                editor.check(s.speedXY>0 && Math.abs(s.speedXY-Math.hypot(s.velocities.x,s.velocities.y))<1e-6
                    && root.motion.positionSpeed.endsWith(" px/s"),"Vitesse XY du titre")
                root.motion.jump(-1)
                editor.check(s.frame===25 && !root.motion.navigation.previous && root.motion.navigation.ordinal===1,
                             "Clé précédente et limite gauche")
                root.motion.jump(1)
                editor.check(s.frame===75 && !root.motion.navigation.next && root.motion.navigation.ordinal===2,
                             "Clé suivante et limite droite")
                root.motion.clearSelection()
                root.seek(50)
                root.motion.toggleKey()
                editor.check(root.motion.keys.length===3 && s.values.x===960, "Subdivision de X")
                root.motion.selectAll()
                root.motion.operate("reverse")
                editor.check(!s.error && root.motion.keys[0].value===1200, "Inversion de trois clés")
                root.motion.offset=3
                root.motion.operate("duplicate")
                editor.check(!s.error && root.motion.keys.length===6 && root.motion.picked.length===3, "Duplication")
                root.motion.operate("remove")
                editor.check(!s.error && root.motion.keys.length===3 && s.clips.length===2, "Retrait ciblé")
                root.send("undo")
                editor.check(!s.error && root.motion.keys.length===6,"Retour à six clés")
                root.activateProject("multitrack")
                editor.check(s.tracks.length===2 && root.routing.clips.length===2 &&
                             root.clipAt(99,1).id===3 && root.clipAt(100,1).id===5 &&
                             root.clipAt(99,2).id===10 && !root.clipAt(140,2), "Cibles V1 et V2")
                root.routing.target(2)
                root.seek(80)
                editor.check(!s.selectedClip && root.canCut && !root.selectionArmed, "Cible V2 sans objet")
                root.routing.split(80)
                editor.check(!s.error && s.clips.length===4 && s.activeTrack===2 &&
                             root.clipItem.start===80 && root.clipAt(80,1).end===100, "Coupe de V2 seulement")
                root.send("undo")
                editor.check(!s.selectedClip && s.activeTrack===2 && s.clips.length===3,"Aucun repli après annulation")
                root.routing.patch(2,"locked_audio",true)
                const lockedRevision=s.revision
                root.send("split",{frame:80,track:2})
                editor.check(!!s.error && s.revision===lockedRevision && !root.canCut,"Verrou A2")
                root.send("undo")
                root.selectClip(10)
                root.send("moveToTrack",{id:10,track:1,start:40})
                editor.check(!!s.error && s.activeTrack===2 && root.clipItem.track===2,"Refus de collision")
                root.send("audioOffset",{id:10,samples:-1})
                editor.check(!s.error && root.clipItem.audio_offset===-1,"Avance d’une trame stéréo")
                root.send("undo")
                root.send("opacity",{id:10,opacity:0.6})
                editor.check(!s.error && root.clipItem.opacity===0.6, "Opacité du plan")
                root.send("undo")
                root.send("setTrack",{id:2,patch:{muted:true,hidden:true,gain:0.75}})
                editor.check(!s.error && root.routing.active.hidden && !root.routing.audible(root.routing.active),"Commutateurs de la paire")
                root.send("undo")
                root.send("transition",{id:3,frames:0})
                editor.check(!s.error && root.clipAt(99,1).transition===0,"Retrait du fondu")
                root.send("undo")
                root.send("saveAs",{url:editor.base+"/superposition"})
                editor.step=105
                return
            case 105:
                editor.step=13
                editor.check(!s.error && !s.dirty,"Sauvegarde multipiste")
                root.activateProject("new")
                root.activateProject("open",{url:editor.base+"/superposition"})
                editor.step=206
                return
            case 206:
                editor.step=13
                editor.check(!s.error && s.tracks.length===2 && root.clipAt(99,1).transition===12 &&
                             root.clipAt(80,2).opacity===0.45 && root.clipAt(80,2).audio_offset===240,"Réouverture multipiste")
                root.send("export",{url:editor.base+"/superposition.mkv"})
                break
            case 14:
                if (!editor.sample("superposition")) return
                root.setScope(1)
                editor.step=17
                return
            case 17:
                if (!s.scopeSerial) return
                editor.check(s.scopeSerial===s.serial && s.scopeFrame===s.frame, "Instrument sur la bonne image")
                if (s.scopeMode<4) {
                    root.setScope(s.scopeMode+1)
                    return
                }
                root.setScope(0)
                root.selectClip(10)
                editor.exerciseEffects()
                const originalIn=root.clipItem.source_in
                root.send("speed",{id:10,keys:[{at:0,rate:-100}],reverseFromEnd:true})
                editor.check(!s.error && root.clipItem.source_in===originalIn+100 && root.clipItem.speed[0].rate===-100,"Inversion de V2 et A2")
                root.send("speed",{id:10,keys:[],restoreFromEnd:true})
                editor.check(!s.error && root.clipItem.source_in===originalIn,"Retour à vitesse normale")
                root.send("speed",{id:10,keys:[{at:0,rate:50},{at:20,rate:0},{at:25,rate:100}]})
                editor.check(!s.error && root.clipItem.speed.length===3,"Vitesse et arrêt sur image")
                root.seek(0)
                root.addShape("null")
                const parentId=s.selectedTitle
                root.send("setKey",{frame:0,y:400,mode:"linear"})
                root.seek(5)
                root.send("setKey",{frame:5,y:480,mode:"linear"})
                root.seek(0)
                root.addShape("ellipse")
                const maskId=s.selectedTitle
                root.addShape("bezier")
                const graphic=Object.assign({},root.titleItem.graphic,{parent:parentId,matte:maskId,stroke_width:3})
                root.send("graphic",{id:s.selectedTitle,graphic})
                editor.check(!s.error && root.titleItem.graphic.matte===maskId, "Cache alpha et parent")
                editor.links = {maskId,parentId}
                root.send("saveAs",{url:editor.base+"/calques"})
                editor.step=106
                return
            case 106:
                editor.step=17
                root.activateProject("new")
                root.activateProject("open",{url:editor.base+"/calques"})
                editor.step=207
                return
            case 207:
                const layer=s.titles.find(t=>t.graphic.matte===editor.links.maskId)
                editor.check(!!layer && layer.graphic.parent===editor.links.parentId,"Conservation des liens")
                const tracks=editor.findControl("timeline")
                tracks.chooseLayers(5)
                const picker=tracks.layerPicker
                editor.check(picker.visible && picker.entries.length>=3, "Choix parmi les calques superposés")
                for (const id of [editor.links.parentId,editor.links.maskId,layer.id]) {
                    if (!picker.visible) tracks.chooseLayers(5)
                    picker.choose(picker.entries.findIndex(item=>item.id===id))
                    editor.check(s.selectedTitle===id && s.frame===5,"Sélection de chaque calque")
                }
                console.log("GM_LAYERS_OK")
                root.seek(5)
                editor.check(Math.abs(s.values.world_y-s.values.y-80)<0.001,"Position du parent animé")
                editor.serialBefore=s.serial
                root.send("export",{url:editor.base+"/calques.mkv",start:0,end:71})
                editor.step=18
                return
            case 18:
                if (s.serial<=editor.serialBefore) return
                console.log("GM_FRAME","calques",s.frame,s.serial)
                editor.samples=[40,59,60,64,65,70]
                editor.step=19
                return
            case 19:
                if (!editor.portraitOnly && !editor.sample("calques")) return
                root.activateProject("multitrack")
                root.send("selectVariant",{width:1080,height:1920})
                editor.check(s.variant && s.outputFormat.width===1080 && s.format.width===1920,
                             "Vue verticale liée")
                root.send("setFraming",{frame:25,x:0.45,y:0.5,zoom:1})
                root.send("setFraming",{frame:75,x:0.55,y:0.5,zoom:1.2})
                root.seek(50)
                editor.check(s.framing.x===0.5 && s.framing.zoom===1.1,"Pose interpolée")
                root.send("selectVariant",{width:1080,height:1080})
                editor.check(s.variant.keys.length===0 && s.variants.length===2,"Cadrage indépendant du carré")
                root.send("deleteVariant")
                root.send("undo")
                editor.check(s.variant.height===1080 && s.variants.length===2,"Restaurer la variante")
                root.send("selectVariant")
                root.selectTitle(s.titles[0].id)
                root.send("text",{text:"CAP"})
                root.send("selectVariant",{width:1080,height:1920})
                editor.check(s.titles[0].text==="CAP" && s.variant.keys.length===2,"Titre partagé et retour aux clés")
                root.send("saveAs",{url:editor.base+"/portrait"})
                editor.step=107
                return
            case 107:
                editor.step=19
                root.activateProject("new")
                root.activateProject("open",{url:editor.base+"/portrait"})
                editor.step=208
                return
            case 208:
                editor.check(!s.error && s.outputFormat.height===1920 && s.variant.keys.length===2 &&
                             s.variants.length===2 && s.titles[0].text==="CAP","Variantes réouvertes")
                root.send("export",{url:editor.base+"/portrait.mkv"})
                editor.check(s.progress===0, "Rendu vertical")
                root.send("selectVariant",{width:1080,height:1080})
                root.send("undo")
                root.send("save")
                editor.step=108
                return
            case 108:
                editor.step=19
                editor.check(!s.error && s.outputFormat.height===1920,"Rendu figé pendant la bascule")
                editor.samples=[0,25,50,75,99,100,199]
                editor.step=20
                return
            case 20:
                if (!editor.sample("portrait")) return
                if (!editor.portraitOnly) { editor.step=21; return }
                console.log("GM_OK")
                runner.stop()
                Qt.exit(0)
                return
            case 21:
                root.activateProject("multitrack")
                root.seek(80)
                root.compositions.present()
                root.compositions.nest(true)
                editor.check(s.clips.length===0 && s.instances[0]?.audiovisual, "Imbrication du montage")
                root.compositions.modify("splitInstance")
                editor.check(s.instances.length===2 && s.instances[1].source_in===80, "Coupe de l’instance")
                const right=s.instances[1].id
                root.send("gain", {id:right,gain:0.75})
                root.compositions.close()
                root.openInstance(right)
                editor.check(s.breadcrumb && s.tracks.length===2 && s.clips.length===3 &&
                             s.localFrame===80 && s.clips[2].start===80, "Repère de la définition")
                root.send("split", {track:2,frame:90})
                editor.check(!s.error && s.clips.length===4 && s.clips[3].source_in===55, "Coupe interne V2")
                root.send("undo")
                root.selectTitle(s.titles[0].id)
                root.send("graphic",{id:s.selectedTitle,graphic:Object.assign({},root.titleItem.graphic,
                    {rotation:12,scale_x:1.15,anchor_x:14})})
                editor.check(!s.error && root.titleItem.graphic.rotation===12, "Transformation interne")
                root.send("up")
                editor.check(!s.breadcrumb && s.instances[1].gain===0.75, "Gain d’instance")
                root.send("independent",{id:right})
                editor.check(s.instances.every(i=>i.count===1), "Copie indépendante")
                root.send("saveAs",{url:editor.base+"/sequence"})
                editor.step=109
                return
            case 109:
                editor.step=21
                root.activateProject("new")
                root.activateProject("open",{url:editor.base+"/sequence"})
                editor.step=209
                return
            case 209:
                editor.step=21
                editor.check(s.instances.length===2 && !s.migration, "Réouverture de la séquence")
                root.dialogs.verifyExport(editor.base+"/sequence.mkv",root.dialogs.exportContext())
                break
            case 22:
                if (s.preflight?.state==="checking") return
                editor.check(s.preflight?.state==="ready" && s.preflight.space.availableBytes>0 && s.preflight.space.estimatedBytes>s.preflight.space.minimumBytes && s.progress<0 && s.renders.every(r=>r.state==="completed"),
                             "Préparation avant export " + s.preflight?.message)
                root.dialogs.confirmExport()
                editor.check(!s.preflight && s.progress===0, "Confirmation de la livraison")
                root.send("gain",{id:s.instances[1].id,gain:0.5})
                root.send("undo")
                editor.samples=[0,40,79,80,99,100,199]
                break
            case 23:
                if (!editor.sample("sequence")) return
                root.dialogs.verifyExport(editor.base+"/sequence.mkv",root.dialogs.exportContext())
                break
            case 24:
                if (s.preflight?.state==="checking") return
                editor.check(s.preflight?.state==="failed" && s.renders.every(r=>r.state==="completed"), "Refus d’écraser la sortie")
                root.dialogs.cancelCheck()
                console.log("GM_OK")
                runner.stop()
                Qt.exit(0)
                return
            case 8:
                if (!s.serial) return
                root.activateProject("new")
                editor.step=7
                return
            }
            editor.check(!s.error,"Commande")
            editor.step++
        }
    }
}
