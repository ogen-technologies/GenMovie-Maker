import QtQuick

// Le moteur détient la position d'origine et le jeton du geste. Seule la
// surface ayant reçu la pression peut le terminer ou l'annuler.
QtObject {
    required property var app
    readonly property var s: app.state
    property double token: 0
    readonly property bool active: token > 0 && token === s.scrubToken

    function bound(frame) { return app.clamp(Math.round(frame),0,app.duration-1) }
    function begin(frame) {
        app.send("beginScrub",{frame:bound(frame),baseSession:s.session,baseRevision:s.revision})
        token = s.scrubToken
    }
    function move(frame) {
        const n = bound(frame)
        if (active && n !== s.frame) app.send("scrub",{token,frame:n})
    }
    function finish(frame) {
        const id = active ? token : 0
        token = 0
        if (id) app.send("endScrub",{token:id,frame:bound(frame)})
    }
    function cancel() {
        const id = active ? token : 0
        token = 0
        if (id) app.send("cancelScrub",{token:id})
    }
}
