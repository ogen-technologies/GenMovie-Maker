# GenMovie Maker 0.4.0 · registre des essais

**30 décembre 2026** · Préversion de développement locale pour Ubuntu 26.04 amd64.
Le dossier reçu ne contient pas de révision Git exploitable. Les empreintes de
l’archive source et du paquet identifient la livraison.

[Mesures brutes](MESURES-0.4.txt) · [Capture du cadrage](cadrage.png) ·
[Historique 0.3](VALIDATION-0.3.md) · [Critères de stabilisation](STABILISATION.md)

## Environnement mesuré

| Élément | Condition |
|---|---|
| OS et CPU | Ubuntu 26.04.1 LTS amd64, noyau 7.0.0-48-generic, Intel Core i7-11800H, 8 cœurs, 16 fils logiques, gouverneur powersave |
| Mémoire | 30 Gio visibles, répertoire de construction partagé et jeux de tests sur tmpfs. Compilation incrémentale désactivée. |
| Chaîne | Rust et Cargo 1.99.0, CXX-Qt 0.10.0, Qt 6.10.2, outils Qt Linguist 6.11.2, FFmpeg et ffprobe 8.0.1. Édition de liens GNU ld.bfd réussie malgré l’avertissement de CXX-Qt. |
| Graphique | Qt Quick logiciel hors écran et composition CPU. Intel UHD et NVIDIA RTX 3050 Ti mobile détectés. Aucune exposition de /dev/dri. Session Wayland inaccessible. La plateforme hors écran ne permet pas de créer l’instance Vulkan demandée. |
| Audio | Calcul 48 kHz stéréo PCM16 et repli sur horloge vidéo. Aucun périphérique physique exposé dans /dev/snd. Taux matériel, quantum et dérive physique inconnus. |

## Reproduction hors ligne

Dans le workspace, avec le cache Cargo et les outils du [guide](../README.md),
lancer les commandes suivantes en série. Les tests longs utilisent des fichiers
temporaires. Pour éviter d’écrire les flux bruts ou sans perte sur le disque,
la recette de référence emploie une cible partagée et un dossier temporaire
sur un volume en mémoire disposant de plusieurs Gio libres.

```sh
python3 -B ../outils/verifier.py
python3 scripts/validate.py --full
python3 scripts/package.py
python3 scripts/distribution.py
python3 scripts/check-release.py --test-source
python3 scripts/check-upgrade.py
(cd dist && sha256sum -c genmovie-maker-0.4.0-SHA256SUMS)
```

Le contrôle de mise à niveau requiert également le paquet local 0.3.0 et
son fichier d’empreinte. Les commandes de distribution protègent les sorties
existantes. Une reconstruction destinée à publication utilise un dossier de
sortie neuf et conserve la version précédente pour la comparaison.

## Fonctionnement vérifié

La suite Rust couvre **215 tests actifs**. Le domaine en compte 73, le
compositeur 39, le studio 27 et la CLI 5. Le moteur média en comprend 40
et un témoin de dix minutes. Le stockage en comprend 29 et un arrêt forcé
de l’écrivain. Les cinq essais longs habituellement ignorés ont aussi été
exécutés explicitement. Les quatre contrats du dossier initial restent indépendants.

La recette complète a initialement exécuté 214 tests actifs. La vérification
visuelle a ensuite révélé que le « C » de « CAP » touchait le bord gauche du
portrait en fin de mouvement. Le déplacement horizontal de cette démo passe
désormais de 45 % à 55 % du débattement disponible. Un test ajouté compare la
boîte réelle du titre à la zone sûre sur les 200 images. La commande
`python3 scripts/check-native.py --portrait-only` permet de reprendre le parcours
de ce film en ne produisant qu’un Matroska temporaire.

| Montage | Images vérifiées | Trames stéréo vérifiées | Exercice |
|---|---:|---:|---|
| Horizon | 200 | 384 000 | Coupe liée, annulation et modification du titre pendant l’export figé |
| Raccord | 200 | 384 000 | Deux mires locales 640 × 360, adaptation du premier format puis annulation, rognage, deux clés, courbe de Bézier, réouverture et copie autonome |
| Mouvement | 200 | 384 000 | Position, taille, opacité, zoom et cadrage animés |
| Superposition | 200 | 384 000 | Deux pistes, fondu de 12 images, opacité de 45 %, retard A2 de 240 trames, verrous et restauration |
| Calques | 71 | 136 320 | Objet nul animé, forme de Bézier, cache elliptique, ralenti de V2, maintien puis reprise à 100 % |
| Portrait | 200 | 384 000 | Recadrage animé, modification du titre partagé, réouverture et bascule en carré pendant le rendu du portrait |
| **Total** | **1 071** | **2 056 320** | **42 images du moniteur** |

Le pilote vérifie dans Qt les actions du studio. Les six montages sont
exportés en FFV1 et PCM, puis redécodés et comparés intégralement avec le
moteur CPU. Sept images par montage sont aussi comparées aux QImage du
moniteur, avant affichage physique et hors guides. Pour Portrait, les plans
des 200 images de la démo autonome sont comparés à ceux du projet construit
dans Qt, après normalisation de la seule révision. La CLI exporte une image
source et une image carrée sans modifier le manifeste.

L’empreinte du son PCM est identique pour Superposition et Portrait. Le
compositeur vérifie le placement des centres de pixels, les bords, le filtrage
en lumière linéaire et la réduction par aire. Un essai avec un fichier local
vérifie aussi le cadrage d’une image issue d’un proxy sur une ou deux pistes.
Les originaux sans effet ni variante conservent leur chemin de calcul.

Le projet de schéma 3 du corpus est issu de la CLI 0.3.0. Les essais rouvrent
le manifeste en lecture seule, créent une copie de schéma 4 et récupèrent les
clés après interruption. Un essai distinct retrouve la révision verticale
figée malgré la suppression ultérieure de la variante dans le montage.
Le témoin à 30 000/1 001 i/s calcule 17 983 images de 24 × 18 et 28 801 572
trames stéréo. Les 300 coupes, 20 titres et 120 couples repère visuel et
impulsion mesurent la cohérence temporelle sur des entrées synthétiques.

## Réactivité sur la machine de référence

Les temps sont exprimés en millisecondes. Les recherches UHD à cadence
variable utilisent cinq passages alternés avec une cible de 1 920 × 1 080.
Les gestes sont transmis à la fenêtre Qt par QtTest jusqu’au signal de
présentation de Qt, hors écran physique.

| Essai | Nombre | Médiane | p95 | p99 | Maximum |
|---|---:|---:|---:|---:|---:|
| Geste, 2 000 plans, 1 100 × 700 | 100 | 5,694 | 6,455 | 7,736 | 7,865 |
| Proxy chaud avec prélecture de référence | 100 | 73,906 | 87,193 | 91,090 | 91,098 |
| Proxy chaud, saut ciblé | 100 | 51,740 | 57,914 | 59,451 | 62,674 |
| Original UHD chaud | 10 | 118,112 | 167,619 | 167,619 | 167,619 |

Aucun geste au-dessus de 33 ms. Aucun saut en proxy chaud au-dessus de
100 ms. Cinq sauts sur dix au-dessus de 100 ms avec l’original. Le délai
avant l’image exacte après relâchement varie donc selon la source.

Pour la composition de deux couches normales et d’un titre en 1080p,
cinq passages alternés de cinq images par méthode ont donné une médiane
de 36,977 ms et un p95 de 37,607 ms sur la pile flottante. La table de
fusion donne 5,811 ms et 5,941 ms pour les mêmes octets. Ce témoin mesure
la fusion avant tout recadrage de variante.

Trente cycles d’ouverture et fermeture conservent 16 descripteurs et 13
fils aux points de mesure. Le RSS observé va de 212 024 à 219 380 Kio et
finit à 214 204 Kio. Les essais du cadrage au clavier et à la souris
couvrent cinq configurations dont 680 × 450 et deux échelles fractionnaires.
Le contrôle du catalogue compare 792 messages anglais aux sources QML.
Une capture a révélé que le sélecteur pouvait revenir au libellé de la
source après un geste. QtTest contrôle désormais le texte affiché et son
indice après le déplacement, puis l’annulation de la clé.

## Lecture et restitution

Le test de lecture 1080p25 utilise deux paysages synthétiques continus et un
titre. Après 50 images de chauffe, les 1 500 indices attendus sur 60 secondes
sont observés à `frameSwapped` au même rang que l’horloge vidéo. Le test
porte sur la séquence principale. La cadence de lecture avec recadrage de
sortie et celle de deux flux compressés restent à mesurer séparément.

Ce résultat hors écran exclut la latence de la dalle et toute mesure du son
physique. Le poste de validation ne donne accès ni à un périphérique de rendu
ni à une sortie ALSA. L’essai du GPU intégré, la dérive du son et le cycle
d’installation sous GNOME restent ouverts.

La version sans pilote QtTest a produit les captures des projets Mouvement,
Superposition en anglais et Portrait. Chaque série couvre sept fenêtres, de
680 × 450 à 1 540 × 980, dont 1 366 × 768 à 125 % et 1 100 × 700 à 150 %.
Les captures de Portrait ont précédé l’ajustement des deux clés. Après cet
ajustement, les 200 images et les 384 000 trames stéréo ont de nouveau été
comparées après décodage sans perte. Les sept sondes Qt correspondent.

Dix exports successifs de Mouvement ont donné dix MP4 de 1 344 545 octets
identiques au témoin. Les temps vont de 10,285 à 10,837 s, avec une médiane
de 10,535 s. Un seul fichier temporaire a été conservé à la fois pour cette
série. Les enregistrements et projets d’essai sont supprimés à la fin de chaque
parcours.

## Distribution locale

Le paquet référence son archive source dans `SOURCE.SHA256`. Les scripts
contrôlent les licences, la version, les métadonnées, le lanceur, la présence
des bibliothèques nécessaires et l’absence de QtTest dans le paquet. Le contrôle
de la livraison rapproche chaque fichier de l’archive de son original dans
le workspace et peut exécuter Cargo depuis l’arborescence extraite.

La recette de mise à niveau utilise une racine temporaire, la liste des
dépendances de l’hôte et des fichiers identiques au paquet. Elle adapte le
propriétaire des entrées Debian à l’utilisateur courant et désactive les
déclencheurs. Elle vérifie la création du projet sous 0.3.0, l’installation
simulée de 0.4.0, la création d’une copie verticale et la conservation des
deux manifestes après retrait. Elle n’installe rien sur le système hôte.

Le fichier livré `Portrait.mp4` contient 200 images H.264 en 1 080 × 1 920
à 25 i/s avec une piste AAC stéréo à 48 kHz. ffprobe a mesuré huit secondes
pour les deux flux et GStreamer a décodé intégralement le son et l’image vers
des sorties silencieuses. GNU time indique 9,89 s et 332 328 Kio de RSS
maximal pour ce lancement. Ce relevé unique ne donne ni une moyenne ni la
somme de la mémoire instantanée des processus.
