pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts

Rectangle {
    id: view
    required property var app
    readonly property var s: app.state
    readonly property var t: app.theme
    readonly property var output: app.outputFormat
    readonly property int composerOption: Qt.application.arguments.indexOf("--compositor")
    readonly property bool preferGpu: composerOption > 0 && Qt.application.arguments[composerOption+1] === "qrhi"
    readonly property bool canMix: preferGpu && !mixFailed &&
        (GraphicsInfo.api === GraphicsInfo.OpenGL || GraphicsInfo.api === GraphicsInfo.Vulkan)
    // Le numéro et le poids changent ensemble, même lors d'une bascule
    // entre image CPU complète et paire de textures vidéo.
    readonly property var surface: s.programSurface
    readonly property bool hasPair: surface.serial > 0 && surface.weight !== null
    readonly property bool mixed: hasPair && canMix && compositor.ready
    property bool mixFailed: false
    function updateBackend() { app.send("accelerate",{available:canMix}) }
    onCanMixChanged: if (preferGpu) Qt.callLater(updateBackend)
    Component.onCompleted: if (preferGpu) Qt.callLater(updateBackend)
    readonly property bool variant: !!s.variant
    readonly property var item: app.titleItem
    readonly property bool empty: !s.clips.length && !s.titles.length && !s.audioOnly.length
                                  && !s.instances.length && !s.breadcrumb
    readonly property var sourceAsset: {
        if (s.offlineId) return app.asset(s.offlineId)
        for (const track of s.tracks) {
            if (track.hidden) continue
            const pose = app.clipAt(s.frame,track.id)
            const a = pose ? app.asset(pose.asset) : null
            if (a?.missing) return a
        }
        return null
    }
    readonly property bool missing: !!sourceAsset?.missing
    // La qualité décrit l'image affichée. Une demande de l'original ne
    // transforme pas le proxy encore visible en image de référence.
    readonly property bool loadingOriginal: s.previewIntent === "exact" && s.previewRequest > 0
        && s.serial !== s.previewRequest
    readonly property string displayedQuality: !s.serial ? qsTr("En attente") : s.usingProxy ? "Proxy" : qsTr("Original")
    color: "#0a0c0e"
    clip: true

    Rectangle {
        id: cap
        width: parent.width
        height: view.app.shortView ? 30 : 36
        color: view.t.raised
        RowLayout {
            anchors.fill: parent
            anchors.leftMargin: 12
            anchors.rightMargin: 6
            spacing: 8
            Text {
                objectName: "programLabel"
                text: view.variant ? qsTr("Variante") : qsTr("Programme")
                color: view.variant ? view.t.amber : view.t.accent
                font.weight: Font.DemiBold
            }
            Text {
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                elide: Text.ElideRight
                text: view.output.width + " × " + view.output.height + "   ·   " +
                    Number(view.app.fps.toFixed(3)).toLocaleString(Qt.locale(view.app.currentLanguage === "en" ? "en_US" : "fr_FR"), "f", Number.isInteger(view.app.fps) ? 0 : 2) + qsTr(" i/s")
                font.pixelSize: 12
                color: view.t.muted
            }
            Text {
                objectName: "monitorQuality"
                visible: !view.empty && !view.missing
                font.pixelSize: 12
                text: view.displayedQuality + (view.loadingOriginal ? "…" : "") + (view.preferGpu ? (view.mixed ? " · QRhi" : " · CPU") : "")
                color: view.loadingOriginal || view.s.usingProxy ? view.t.amber : view.t.muted
                Accessible.name: view.s.serial
                    ? qsTr("%1 · image %2").arg(view.displayedQuality).arg(view.s.programFrame)
                    : text
                Accessible.description: view.loadingOriginal ? qsTr("Chargement de l’original…") : ""
            }
            Tool {
                objectName: "trajectory"
                visible: !view.app.fullMonitor && !view.variant && !view.app.clipMode && view.s.trajectory.length > 1
                compact: true; flat: true
                symbol: "curve"
                active: view.app.motion.showPath
                hint: qsTr("Afficher ou masquer la trajectoire du titre")
                onClicked: view.app.motion.showPath = !view.app.motion.showPath
            }
            Tool {
                objectName: "monitorOriginal"
                visible: view.variant
                enabled: !view.s.readOnly
                compact: true; flat: true; symbol: "back"
                hint: qsTr("Revenir au montage original")
                onClicked: view.app.dialogs.showOriginal()
            }
            Tool { compact: true; active: view.app.guide; flat: true; symbol: "grid"; hint: qsTr("Grille et zone sûre"); onClicked: view.app.guide = !view.app.guide }
            Tool {
                objectName: "monitorVariants"
                compact: true
                active: view.variant
                visible: view.width > 330 || view.variant
                hint: qsTr("Variantes de sortie et recadrage · Ctrl+Maj+R")
                text: {
                    const w=view.output.width, h=view.output.height
                    let a=w, b=h
                    while (b>0) { const r=a%b; a=b; b=r }
                    return (w/a)+":"+(h/a)
                }
                enabled: !view.s.readOnly || view.variant
                onClicked: view.app.dialogs.showVariants()
            }
        }
    }
    Item {
        id: stage
        anchors { top: cap.bottom; bottom: parent.bottom; left: parent.left; right: parent.right; margins: view.app.compact ? 6 : 10 }
        Item {
            id: picture
            objectName: "picture"
            anchors.centerIn: parent
            readonly property real scaleFactor: Math.min(stage.width / view.output.width, stage.height / view.output.height)
            width: view.output.width * scaleFactor
            height: view.output.height * scaleFactor
            clip: true
            Image {
                id: preview
                objectName: "programImage"
                // Une paire ne contient ici que le fond. Ne jamais le
                // révéler pendant la compilation ou la perte du shader.
                visible: !view.hasPair
                anchors.fill: parent
                cache: false
                smooth: true
                retainWhileLoading: true
                source: view.surface.serial > 0 ? "image://frames/"
                        + (view.surface.weight === null ? "" : "base-") + view.surface.serial : ""
                Accessible.name: qsTr("Image programme ") + view.s.programFrame
            }
            Image {
                id: upper
                objectName: "mixUpper"
                visible: false
                cache: false
                source: view.canMix && view.surface.weight !== null ? "image://frames/upper-" + view.surface.serial : ""
                onStatusChanged: if (status === Image.Error) compositor.loseContext()
            }
            Image {
                id: titleSurface
                objectName: "mixText"
                visible: false
                cache: false
                source: view.canMix && view.surface.weight !== null ? "image://frames/text-" + view.surface.serial : ""
                onStatusChanged: if (status === Image.Error) compositor.loseContext()
            }
            ShaderEffect {
                id: compositor
                objectName: "programMix"
                visible: view.hasPair && view.canMix
                anchors.fill: parent
                property var backgroundFrame: preview
                property var foregroundFrame: upper
                property var titleFrame: titleSurface
                property real weight: view.surface.weight ?? 0
                readonly property bool ready: status === ShaderEffect.Compiled
                fragmentShader: view.canMix ? "qrc:/shaders/mix.frag.qsb" : ""
                function loseContext() { view.mixFailed = true }
                onStatusChanged: if (status === ShaderEffect.Error && view.canMix) {
                    console.warn("GM_FAIL QRhi",log)
                    loseContext()
                }
            }
            // Le fournisseur recompose à la demande les trois surfaces de
            // cette publication. Aucune copie CPU de secours en régime QRhi.
            Image {
                objectName: "programFallback"
                anchors.fill: parent
                visible: view.hasPair && !view.mixed
                cache: false
                retainWhileLoading: true
                source: view.surface.weight !== null && (!view.canMix || !compositor.ready)
                        ? "image://frames/" + view.surface.serial : ""
            }
            MouseArea {
                anchors.fill: parent
                onClicked: forceActiveFocus()
                onDoubleClicked: view.app.fullMonitor = !view.app.fullMonitor
            }
            Item {
                anchors.fill: parent
                visible: view.app.guide
                opacity: 0.62
                Rectangle { anchors.centerIn: parent; width: parent.width * 0.9; height: parent.height * 0.9; border.color: "white"; color: "transparent" }
                Repeater {
                    model: [1,2]
                    Item {
                        required property int modelData
                        anchors.fill: parent
                        Rectangle { x: parent.width*parent.modelData/3; height: parent.height; width: 1; opacity: 0.6 }
                        Rectangle { y: parent.height*parent.modelData/3; width: parent.width; height: 1; opacity: 0.6 }
                    }
                }
            }
            MotionOverlay {
                anchors.fill: parent
                app: view.app
                factor: picture.scaleFactor
                enabled: !view.app.fullMonitor && !view.variant && !view.missing
                         && (!view.app.clipMode || !view.app.routing.active?.hidden)
            }
        }
        Column {
            anchors.centerIn: parent
            visible: view.missing
            width: parent.width-20
            spacing: 10
            Text {
                anchors.horizontalCenter: parent.horizontalCenter
                horizontalAlignment: Text.AlignHCenter
                width: parent.width
                color: view.t.danger
                font.weight: Font.DemiBold
                text: qsTr("Original manquant")
            }
            Text {
                horizontalAlignment: Text.AlignHCenter
                width: parent.width
                color: view.t.text
                text: view.sourceAsset?.name || ""
                textFormat: Text.PlainText
                elide: Text.ElideMiddle
            }
            Tool {
                anchors.horizontalCenter: parent.horizontalCenter
                text: qsTr("Retrouver l’original…")
                symbol: "link"
                enabled: !view.s.readOnly && !view.s.busy
                onClicked: view.app.dialogs.relink(view.sourceAsset)
            }
        }
        Column {
            id: welcome
            anchors.centerIn: parent
            spacing: stage.height >= 200 ? 14 : 8
            visible: view.empty && !view.app.fullMonitor
            readonly property bool hasMedia: view.s.assets.length > 0
            Image {
                anchors.horizontalCenter: parent.horizontalCenter
                visible: stage.height >= 200
                width: stage.height >= 290 ? 60 : 46
                height: width
                source: Qt.resolvedUrl("GenMovie.svg")
                sourceSize: Qt.size(144,144)
                Accessible.ignored: true
            }
            Text {
                anchors.horizontalCenter: parent.horizontalCenter
                text: view.s.readOnly ? qsTr("Projet en lecture seule") : welcome.hasMedia ?
                          qsTr("Choisissez un plan du chutier") : qsTr("Déposez une vidéo ici")
                color: view.t.text
                font.pixelSize: stage.height >= 290 ? 19 : 16
                font.weight: Font.DemiBold
            }
            Row {
                anchors.horizontalCenter: parent.horizontalCenter
                spacing: 8
                Tool {
                    visible: !view.s.readOnly
                    text: welcome.hasMedia ? qsTr("Chutier") : qsTr("Importer et insérer")
                    symbol: welcome.hasMedia ? "bin" : "import"
                    prominent: true
                    enabled: welcome.hasMedia || view.app.dialogs.canImport
                    onClicked: welcome.hasMedia ? view.app.searchBin() : view.app.dialogs.importMedia(true)
                }
                Tool {
                    visible: !welcome.hasMedia && !view.s.readOnly
                    text: qsTr("Ouvrir la démo")
                    onClicked: view.app.dialogs.confirmChange("demo")
                }
                Tool {
                    visible: view.s.readOnly
                    text: qsTr("Enregistrer une copie…")
                    symbol: "save"
                    onClicked: view.app.dialogs.saveAs()
                }
            }
        }
        DropArea {
            anchors.fill: parent
            enabled: view.app.dialogs.canImport
            onEntered: event => { event.accepted = event.hasUrls && !!(event.supportedActions & Qt.CopyAction) }
            onDropped: event => {
                if (event.hasUrls && event.supportedActions & Qt.CopyAction) {
                    view.app.dialogs.dropFiles(event.urls, true)
                    event.accept(Qt.CopyAction)
                }
            }
            Rectangle {
                anchors.fill: parent
                visible: parent.containsDrag
                color: "#80224e56"
                border.color: view.t.accent
                border.width: 2
                Rectangle {
                    anchors.centerIn: parent
                    color: view.t.background
                    radius: 4
                    width: dropLabel.implicitWidth + 26
                    height: 36
                    Text {
                        id: dropLabel
                        anchors.centerIn: parent
                        font.weight: Font.DemiBold
                        color: view.t.accent
                        text: qsTr("Insérer à la fin de %1").arg(view.app.routing.video)
                    }
                }
            }
        }
    }
}
