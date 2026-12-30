import QtQuick
import "../qml"

// La sonde native associe l'image synchronisée et l'horloge à frameSwapped.
// La première image du projet doit être visible avant de lancer le transport.
Main {
    id: view
    property bool launched: false
    function confirmStill(serial, frame) {
        const s = view.state
        if (view.launched || s.error || s.usingProxy || s.programIntent !== "exact"
                || !s.serial || s.serial !== Number(serial) || s.programFrame !== Number(frame))
            return
        console.log("GM_STILL", s.serial, s.programFrame)
        view.launched = true
        view.send("play")
    }
    Timer {
        interval: 16
        repeat: true
        running: true
        onTriggered: {
            const s = view.state
            if (s.error || s.usingProxy) {
                console.error("GM_FAIL", s.error || "proxy")
                Qt.exit(7)
            } else if (view.launched && !s.playing) {
                console.log("GM_END")
                Qt.exit(0)
            }
        }
    }
}
