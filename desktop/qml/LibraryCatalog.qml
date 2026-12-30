pragma ComponentBehavior: Bound
import QtQuick

// Le domaine transmet les paramètres et les courbes concernées. Ces textes
// restent dans le catalogue Qt pour partager les traductions avec l'éditeur.
QtObject {
    id: catalog
    required property var specs
    readonly property var labels: ({
        rise: [0, qsTr("Apparition en douceur"), qsTr("Le sujet monte et devient opaque en ralentissant.")],
        drift: [0, qsTr("Panoramique lent"), qsTr("Un déplacement horizontal continu pour parcourir un paysage.")],
        pushin: [0, qsTr("Zoom avant"), qsTr("Le cadre se resserre progressivement sur le sujet.")],
        pullout: [0, qsTr("Zoom arrière"), qsTr("Un départ serré révèle peu à peu le décor.")],
        pop: [0, qsTr("Rebond de taille"), qsTr("Une impulsion dépasse la taille finale avant de se stabiliser.")],
        slidein: [0, qsTr("Entrée latérale"), qsTr("Le sujet arrive de la gauche avec un léger dépassement.")],
        slideout: [0, qsTr("Sortie latérale"), qsTr("Le sujet part à droite en disparaissant à la fin de la pose.")],
        drop: [0, qsTr("Chute amortie"), qsTr("Une arrivée verticale suivie d’un bref rebond.")],
        pulse: [0, qsTr("Pulsation"), qsTr("Un agrandissement bref souligne un temps fort.")],
        float: [0, qsTr("Lévitation"), qsTr("Une oscillation verticale souple qui revient au point de départ.")],
        shake: [0, qsTr("Secousse amortie"), qsTr("Un impact en deux axes dont l’amplitude décroît.")],
        kenburns: [0, qsTr("Travelling diagonal"), qsTr("Combinez zoom et déplacement oblique pour animer une photographie.")],
        exposure: [1, qsTr("Exposition"), qsTr("Réglez la lumière en indices de lumination.")],
        contrast: [1, qsTr("Contraste"), qsTr("Écartez ou rapprochez les tons autour du gris moyen.")],
        temperature: [1, qsTr("Température"), qsTr("Réchauffez ou refroidissez la balance des couleurs.")],
        saturation: [1, qsTr("Saturation"), qsTr("Réglez la densité de toutes les couleurs.")],
        vignette: [1, qsTr("Vignettage"), qsTr("Assombrissez progressivement les bords de l’image.")],
        shadows: [1, qsTr("Ombres"), qsTr("Débouchez ou densifiez les zones sombres.")],
        highlights: [1, qsTr("Hautes lumières"), qsTr("Atténuez ou renforcez les zones les plus claires.")],
        blackpoint: [1, qsTr("Niveau des noirs"), qsTr("Relevez le noir pour un fini mat ou densifiez les basses lumières.")],
        vibrance: [1, qsTr("Vibrance"), qsTr("Renforcez les tons doux en préservant les couleurs déjà vives.")],
        tint: [1, qsTr("Balance vert-magenta"), qsTr("Corrigez une dominante verte ou magenta.")],
        hue: [1, qsTr("Rotation de teinte"), qsTr("Décalez les teintes en degrés à luminance constante.")],
        splittone: [1, qsTr("Sarcelle et ambre"), qsTr("Opposez les ombres froides aux lumières chaudes.")],
        silver: [1, qsTr("Noir et blanc argentique"), qsTr("Ramenez les couleurs vers un monochrome contrasté.")],
        sepia: [1, qsTr("Sépia"), qsTr("Donnez aux tons moyens la chaleur d’un tirage ancien.")],
        bleach: [1, qsTr("Blanchiment partiel"), qsTr("Désaturez et durcissez le contraste pour un rendu brut.")],
        grain: [2, qsTr("Grain de pellicule"), qsTr("Ajoutez une texture fine qui se renouvelle à chaque image source.")],
        dust: [2, qsTr("Poussières"), qsTr("Dispersez de petites poussières sur la pellicule.")],
        lightleak: [2, qsTr("Fuite de lumière"), qsTr("Une lueur chaude se déplace lentement en bord de cadre.")],
        flare: [2, qsTr("Reflet anamorphique"), qsTr("Un reflet bleuté s’étire horizontalement à travers le cadre.")],
        letterbox: [2, qsTr("Bandes cinéma"), qsTr("Sur un plan 16/9, réglez à 50 % pour un cadre de 2,39:1.")],
        scanlines: [2, qsTr("Lignes de balayage"), qsTr("Recréez la trame horizontale d’un écran cathodique.")],
        halftone: [2, qsTr("Trame imprimée"), qsTr("Remplacez les aplats par une trame de points en diagonale.")],
        posterize: [2, qsTr("Postérisation"), qsTr("Réduisez les niveaux de couleur pour dessiner des aplats.")]
    })
    // Termes de recherche dans les deux langues, indépendants du libellé
    // affiché. Les identifiants persistants du moteur restent inchangés.
    readonly property var aliases: ({
        rise: ["apparition", "soft reveal", "fade in"],
        drift: ["panoramique", "slow pan"],
        pushin: ["zoom avant", "zoom in", "push in"],
        pullout: ["zoom arrière", "zoom out", "pull out"],
        pop: ["rebond", "bounce"],
        slidein: ["entrée latérale", "slide in"],
        slideout: ["sortie latérale", "slide out"],
        drop: ["chute", "drop"],
        pulse: ["pulsation", "pulse"],
        float: ["lévitation", "float"],
        shake: ["secousse", "camera shake"],
        kenburns: ["travelling diagonal", "Ken Burns", "pan and zoom"],
        exposure: ["exposition", "exposure"],
        temperature: ["température", "white balance", "balance des blancs"],
        vignette: ["vignettage"],
        shadows: ["ombres"],
        highlights: ["hautes lumières"],
        blackpoint: ["niveau des noirs", "black point"],
        tint: ["vert magenta", "green magenta"],
        hue: ["teinte"],
        splittone: ["sarcelle et ambre", "teal and orange", "split tone"],
        silver: ["noir et blanc", "N&B", "B&W", "black and white", "monochrome"],
        sepia: ["sépia"],
        bleach: ["blanchiment", "bleach bypass"],
        grain: ["pellicule", "film grain"],
        dust: ["poussières"],
        lightleak: ["fuite de lumière", "light leak"],
        flare: ["reflet anamorphique", "lens flare"],
        letterbox: ["bandes cinéma", "bandes noires", "black bars"],
        scanlines: ["lignes de balayage", "scan lines", "CRT"],
        halftone: ["trame imprimée", "halftone"],
        posterize: ["postérisation"]
    })
    function normalize(text) {
        return text.toLowerCase().normalize("NFD").replace(/[\u0300-\u036f]/g, "")
            .replace(/[\s\-‐‑–—'’&]+/g, " ").trim()
    }
    function findEntries(family, text) {
        const query = normalize(text)
        const groups = [[], [], [], []]
        for (const spec of family === 0 ? moves : effects) {
            if (spec.family !== family) continue
            // Conserver l’ordre du catalogue à priorité égale.
            if (!query || spec.nameIndex.startsWith(query)) groups[0].push(spec)
            else if (spec.nameIndex.includes(query)) groups[1].push(spec)
            else if (spec.terms.some(term => term.includes(query))) groups[2].push(spec)
            else if (spec.helpIndex.includes(query)) groups[3].push(spec)
        }
        return groups[0].concat(groups[1], groups[2], groups[3])
    }
    function entry(spec) {
        const [family, label, about] = labels[spec.key]
        const item = Object.assign({family, label, about}, spec)
        item.nameIndex = normalize(label)
        item.helpIndex = normalize(about)
        item.terms = [spec.key].concat(aliases[spec.key] || []).map(term => normalize(term))
        if (family === 0) return item
        item.unit = spec.key === "exposure" ? qsTr("IL") : spec.key === "hue" ? "°" : "%"
        item.step = spec.key === "exposure" ? 0.1 : 1
        item.factor = item.unit === "%" ? 100 : 1
        for (const k of ["lo", "hi", "initial", "base"])
            item[k] = Number((item[k]*item.factor).toFixed(3))
        return item
    }
    readonly property var moves: specs.moves.map(s => entry(s))
    readonly property var effects: specs.effects.map(s => entry(s))
    readonly property int capacity: specs.capacity
    readonly property int frames: specs.frames
}
