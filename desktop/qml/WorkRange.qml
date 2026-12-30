pragma ComponentBehavior: Bound
import QtQuick

// Les bornes sont des repères de la fenêtre, indépendants du document.
// Une borne implicite reste attachée au bord correspondant de la séquence.
QtObject {
    id: range
    required property var app
    property var marks: ({ first: -1, end: -1 })
    readonly property bool hasIn: marks.first >= 0
    readonly property bool hasOut: marks.end > 0
    readonly property bool active: hasIn || hasOut
    readonly property real first: hasIn ? marks.first : 0
    readonly property real end: hasOut ? Math.min(app.duration, marks.end) : app.duration
    readonly property real count: end - first
    readonly property string countText: count === 1 ? qsTr("1 image") : qsTr("%1 images").arg(count)
    readonly property string description: app.tc(first) + "  →  " + app.tc(end - 1) + "  ·  " + countText

    function assign(first, end) {
        if (marks.first === first && marks.end === end) return
        // La lecture Rust est figée sur les bornes reçues. Ne jamais montrer
        // d’autres bornes pendant cette lecture.
        if (app.state.rangePlaying) app.send("pause")
        marks = { first, end }
    }
    function setBounds(first, end) {
        if (!Number.isSafeInteger(first) || !Number.isSafeInteger(end)
                || first < 0 || first >= end || end > app.duration) return false
        assign(first, end)
        return true
    }
    function markIn() {
        const n = app.state.frame
        assign(n, marks.end > n ? marks.end : -1)
    }
    function markOut() {
        const end = app.state.frame + 1
        assign(marks.first < end ? marks.first : -1, end)
    }
    function markClip() {
        const clip = app.underHead
        return !!clip && setBounds(clip.start, clip.end)
    }
    function clear() { assign(-1, -1) }
    function reconcile(replaced) {
        // Le contrôleur a déjà interrompu le transport lors d’un changement
        // de document. Ne pas envoyer de commande depuis la fusion du delta.
        if (replaced || first >= app.duration) marks = {first:-1, end:-1}
        else if (marks.end > app.duration) marks = {first:marks.first, end:app.duration}
    }
}
