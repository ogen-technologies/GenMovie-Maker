pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls

// Les collections s'appliquent aux pistes de la composition ouverte.
// Leur contenu suit le montage, y compris les annulations et rétablissements.
Menu {
    id: filters
    objectName: "binFilters"
    required property var app
    property string collection: "all"
    property string order: "added"
    readonly property bool active: collection !== "all" || order !== "added"
    readonly property var collections: [
        ["all", qsTr("Tout le chutier")],
        ["assets", qsTr("Médias")],
        ["titles", qsTr("Titres et formes")],
        ["used", qsTr("Sur ces pistes")],
        ["unused", qsTr("Absents de ces pistes")],
        ["audio", qsTr("Avec son")],
        ["silent", qsTr("Sans son")],
        ["proxy", qsTr("Avec proxy")],
        ["missing", qsTr("Originaux manquants")]
    ]
    readonly property var orders: [
        ["added", qsTr("Ordre d’ajout")],
        ["name", qsTr("Nom de A à Z")],
        ["longest", qsTr("Les plus longs d’abord")],
        ["shortest", qsTr("Les plus courts d’abord")]
    ]
    readonly property string label: collections.find(row => row[0] === collection)[1]
    readonly property var used: {
        const ids = new Set()
        for (const clip of app.state.clips) ids.add(clip.asset)
        for (const clip of app.state.audioOnly) ids.add(clip.asset)
        return ids
    }
    function reset() { collection = "all"; order = "added" }
    function accepts(item) {
        if (collection === "all") return true
        if (item.keys) return collection === "titles"
        switch (collection) {
        case "assets": return true
        case "used": return used.has(item.id)
        case "unused": return !used.has(item.id)
        case "audio": return !!item.has_audio
        case "silent": return !item.has_audio
        case "proxy": return app.state.proxies[item.id] === "ready"
        case "missing": return !!item.missing
        default: return false
        }
    }
    function sorted(rows) {
        if (order === "added") return rows
        const duration = it => it.keys ? it.end - it.start : it.frames
        if (order === "name")
            return rows.sort((a,b) => (a.name || a.text || "").localeCompare(b.name || b.text || "") || a.id-b.id)
        const sign = order === "longest" ? -1 : 1
        return rows.sort((a,b) => sign * (duration(a)-duration(b)) || a.id-b.id)
    }
    width: 238
    Menu {
        id: collectionMenu
        title: qsTr("Collection")
        width: 246
        Instantiator {
            model: filters.collections
            delegate: MenuItem {
                required property var modelData
                objectName: "binCollection_" + modelData[0]
                text: modelData[1]
                checkable: true
                checked: filters.collection === modelData[0]
                onTriggered: filters.collection = modelData[0]
            }
            onObjectAdded: (i,item) => collectionMenu.insertItem(i,item)
            onObjectRemoved: (i,item) => collectionMenu.removeItem(item)
        }
    }
    Menu {
        id: orderMenu
        title: qsTr("Trier par")
        width: 246
        Instantiator {
            model: filters.orders
            delegate: MenuItem {
                required property var modelData
                objectName: "binOrder_" + modelData[0]
                text: modelData[1]
                checkable: true
                checked: filters.order === modelData[0]
                onTriggered: filters.order = modelData[0]
            }
            onObjectAdded: (i,item) => orderMenu.insertItem(i,item)
            onObjectRemoved: (i,item) => orderMenu.removeItem(item)
        }
    }
    MenuSeparator {}
    MenuItem { text: qsTr("Réinitialiser les filtres"); enabled: filters.active; onTriggered: filters.reset() }
}
