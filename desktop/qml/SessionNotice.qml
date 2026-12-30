import QtQuick

QtObject {
    function failure(code, reason) {
        if (!reason) return ""
        switch (code) {
        case "stale_revision": return qsTr("Le montage a changé. Recommencez sur la sélection actuelle.")
        case "invalid_range": return qsTr("Vérifiez les bornes de la plage de travail.")
        case "range_timeout": return qsTr("Première image de l’extrait indisponible.")
        case "stale_clipboard": return qsTr("La pile copiée a changé. Copiez à nouveau les effets.")
        case "stale_import": return qsTr("Le montage a changé. Relancez l’import.")
        case "read_only": return qsTr("Lecture seule · Enregistrez une copie pour modifier le projet.")
        case "saving": return qsTr("Attendez la fin de l’enregistrement.")
        case "open_failed": return qsTr("Ouverture impossible. Le projet courant est conservé.") + "\n" + reason
        case "save_failed": return qsTr("Enregistrement impossible. Vérifiez le dossier ou enregistrez une copie.") + "\n" + reason
        case "import_failed": return qsTr("Vérifiez le fichier avant de relancer l’import.") + "\n" + reason
        case "relink_failed": return qsTr("Vérifiez le chemin, la durée et les pistes de l’original.") + "\n" + reason
        default: return reason
        }
    }
    function display(status, rangePlaying = false, looping = false) {
        if (!status) return ""
        const args = status.args
        switch (status.kind) {
        case "warning": return args
        case "demo": return qsTr("Démonstration autonome · %1").arg(args)
        case "open": return qsTr("Projet ouvert")
        case "inBin": return qsTr("Ajouté au chutier · %1").arg(args)
        case "empty": return qsTr("Projet vide · Importez un plan ou ajoutez un titre")
        case "saved": return qsTr("Projet enregistré")
        case "changed": return qsTr("Modifié · À enregistrer")
        case "writing": return qsTr("Journalisation de la révision %1…").arg(args)
        case "synced": return qsTr("Révision %1 journalisée").arg(args)
        case "unsaved": return qsTr("Modification en mémoire · Enregistrer pour reprendre")
        case "playing":
            if (rangePlaying) return looping ? qsTr("Plage en boucle") : qsTr("Lecture de la plage")
            return qsTr("Lecture")
        case "paused": return qsTr("En pause")
        case "reverse": return qsTr("Lecture arrière · Sans audio")
        case "loop": return qsTr("Boucle autour du raccord")
        case "noAudio": return qsTr("Sortie audio indisponible · Horloge vidéo")
        case "end": return qsTr("Lecture terminée")
        case "indexing": return qsTr("Indexation des images…")
        case "indexed": return qsTr("Index de présentation prêt")
        case "proxy": return qsTr("Proxy en lecture et pendant le glissement · Original à l’arrêt")
        case "noProxy": return qsTr("Proxy retiré · Original conservé")
        case "creatingProxy": return qsTr("Préparation du proxy de lecture…")
        case "creatingCopy": return qsTr("Copie autonome de la révision %1…").arg(args)
        case "copied": return qsTr("Copie autonome créée · %1").arg(args)
        case "analysing": return qsTr("Analyse de %1…").arg(args)
        case "analysed": return qsTr("Analyse terminée")
        case "found": return qsTr("Original retrouvé · %1").arg(args)
        case "imported": return qsTr("Importé sur V%1 · %2").arg(args[0]).arg(args[1])
        case "writingSrt": return qsTr("Export des sous-titres…")
        case "wroteSrt": return qsTr("Sous-titres exportés")
        case "mainSequence": return qsTr("Séquence principale")
        case "shared": return qsTr("Définition partagée · %1 instance(s)").arg(args)
        case "recover": return qsTr("Rendus à reprendre · %1").arg(args)
        case "rendering": return qsTr("Rendu · rév. %1 · %2 % · %3").arg(args[0]).arg(args[1]).arg(args[2])
                + (args[3] ? qsTr(" · montage modifié depuis") : "")
        case "rendered": return qsTr("Rendu terminé · révision %1 · %2").arg(args[0]).arg(args[1])
        default: return ""
        }
    }
}
