# GenMovie Maker 0.3.0 · registre des essais

**30 décembre 2026** · Préversion de développement pour Ubuntu 26.04 amd64.
Le dossier ne fournit pas de révision Git exploitable. Cargo.lock, les empreintes
du paquet et de l’archive des sources identifient la livraison.

[Mesures et empreintes](MESURES-0.3.txt) · [Capture du studio](superposition.png) ·
[Protocole média](MEDIA.md) · [Historique 0.2](VALIDATION-0.2.md) ·
[Travaux avant la version stable](STABILISATION.md)

## Environnement mesuré

| Élément | Condition |
|---|---|
| OS et CPU | Ubuntu 26.04.1 LTS amd64, noyau 7.0.0-48-generic, Intel Core i7-11800H, 8 cœurs, 16 fils logiques, gouverneur powersave |
| Mémoire | 30 Gio visibles, répertoire de construction partagé et jeux de tests sur tmpfs. Compilation incrémentale désactivée. |
| Chaîne | Rust et Cargo 1.99.0, CXX-Qt 0.10.0, Qt 6.10.2, outils Qt Linguist 6.11.2, FFmpeg et ffprobe 8.0.1. Édition de liens GNU ld.bfd réussie malgré l’avertissement de CXX-Qt. |
| Graphique | Qt Quick logiciel hors écran et composition CPU. Intel UHD et NVIDIA RTX 3050 Ti mobile détectés. Aucune exposition de /dev/dri. Session Wayland inaccessible. La plateforme hors écran ne permet pas de créer l’instance Vulkan demandée. |
| Audio | Calcul 48 kHz stéréo PCM16 et repli sur horloge vidéo. Aucun périphérique physique exposé dans /dev/snd. Taux matériel, quantum et dérive physique inconnus. |

## Reproduire les essais

Depuis le workspace avec le cache Cargo et les outils indiqués dans le [guide](../README.md).

```sh
python3 scripts/validate.py --full
python3 scripts/package.py
python3 scripts/distribution.py
(cd dist && sha256sum -c genmovie-maker-0.3.0-SHA256SUMS)
```

La commande de validation enchaîne formatage, Clippy strict, tests, mesures,
pilote natif, reconstruction sans QtTest et captures isolées. Les mesures
longues s’exécutent en série. Les sorties de test sont temporaires. Le
vérificateur du dossier de conception s’exécute séparément, depuis le projet
initial, avec `python3 -B outils/verifier.py`. Il vérifie les quatre contrats
Rust et les oracles externes laissés intacts.

## Fonctionnalités et données de référence

Le workspace compte **196 tests actifs** et **5 tests ou mesures supplémentaires**
exécutés explicitement. Les premiers comprennent 68 tests du domaine, 33 du
compositeur, 37 du moteur média, un test temporel de dix minutes, 27 du stockage,
un arrêt forcé du processus d’écriture, 25 du studio et 4 de la CLI et de sa
vérification. La recette QtTest est distincte. La suite intégrale a exécuté
195 tests actifs. Le dernier contrôle du studio a repris ses 24 tests et
ajouté un test de libération des images avant changement de format.

| Montage | Images vérifiées | Trames stéréo vérifiées | Exercice |
|---|---:|---:|---|
| Horizon | 200 | 384 000 | Coupe liée, annulation et modification du titre pendant l’export figé |
| Raccord | 200 | 384 000 | Deux mires locales 640 × 360, adaptation du premier format puis annulation, rognage, deux clés, courbe de Bézier, réouverture et copie autonome |
| Mouvement | 200 | 384 000 | Position, taille, opacité, zoom et cadrage animés |
| Superposition | 200 | 384 000 | Deux pistes, fondu de 12 images, opacité de 45 %, retard A2 de 240 trames, verrous et restauration |
| Calques | 71 | 136 320 | Objet nul animé, forme de Bézier, cache elliptique, ralenti de V2, maintien puis reprise à 100 % |
| **Total** | **871** | **1 672 320** | **35 prélèvements du moniteur** |

Les fichiers FFV1 et PCM ont été relus intégralement et comparés au moteur
CPU. Le pilote compare aussi les empreintes des QImage réellement demandées
par le moniteur avec sept images décodées par montage. Les guides sont
exclus. La parité porte sur les pixels et trames de la composition avant
présentation physique. Les profils avec pertes ne sont pas soumis à une
égalité pixel à pixel.

Le parcours Qt exerce aussi les quatre instruments, le moniteur source,
l’index créé dans le studio puis rouvert dans la CLI, la réexportation SRT
sur la grille à 25 i/s, le proxy, la reconnexion, les copies indépendantes
et la migration de 200 plans sans modifier le dossier initial. Le stockage
teste le manifeste créé par la CLI 0.2, la récupération après interruption,
les conflits d’écriture et les enregistrements incomplets.

Le test de dix minutes à 30 000/1 001 i/s calcule les 17 983 images à 24 × 18
et 28 801 572 trames stéréo en mémoire. Les 300 coupes ont été effectuées
par le contrôleur. Les 20 titres et les 120 couples repère visuel / impulsion
sont vérifiés. La seconde piste est décalée de sept images puis de 240 trames
audio. La dernière image complète dépasse dix minutes de 1 572 trames.
Ce témoin réduit mesure la cohérence temporelle.

## Mesures de réactivité

Les temps ci-dessous sont en millisecondes. Les sauts UHD utilisent une
source à cadence variable, une sortie 1080p25 et cinq séries alternées.
L’instrumentation de l’interface utilise des événements QtTest réels et
le signal Qt frameSwapped sur fenêtre hors écran.

| Scénario | Nombre | Médiane | p95 | p99 | Maximum |
|---|---:|---:|---:|---:|---:|
| Geste sur 2 000 plans, 1 100 × 700 | 100 | 5,756 | 6,369 | 6,488 | 7,694 |
| Proxy chaud avec prélecture de référence | 100 | 73,237 | 85,754 | 87,731 | 89,680 |
| Proxy chaud, saut ciblé | 100 | 50,857 | 56,368 | 58,649 | 59,621 |
| Original UHD chaud | 10 | 109,161 | 160,175 | 160,175 | 160,175 |

Aucun geste au-dessus de 33 ms. Aucun saut en proxy chaud au-dessus de
100 ms. Cinq recherches sur dix dépassent 100 ms sur l’original UHD.
L’image exacte peut donc arriver plus tard après le relâchement.

La composition A/B de deux couches normales et d’un titre sur 1 920 × 1 080
utilise cinq passages alternés de cinq images par variante après chauffe.
La pile flottante donne une médiane de 36,833 ms et un p95 de 39,149 ms.
La table de fusion donne 5,680 ms et 6,003 ms. Le test exige les mêmes
octets BGRA. La table est bornée à 64 Kio par fil et ne s’applique pas aux
plans avec masque ou effet actif.

Sur 30 cycles d’ouverture et fermeture, le processus conserve 16 descripteurs
et 13 fils aux points de mesure. Le RSS observé va de 208 704 à 217 108 Kio,
avec 216 980 Kio au dernier cycle. Un contrôle plus long est nécessaire pour
établir la stabilité mémoire sur une session avec GPU et sortie audio.

## Lecture et restitution

Le [relevé par image](LECTURE-0.3.txt) compare trois passages de 60 s,
précédés de deux secondes de chauffe, sur les paysages générés de
Superposition étendus en deux couches continues, avec titre et rendu 1080p25.
Avant préchargement et fusion optimisée, 1 486 indices sur 1 500 sont
observés. Le retard médian est d’une image, le p95 de deux images. Après
intégration, les 1 500 indices apparaissent au même rang que l’horloge vidéo.
La recette complète et la vérification après correction mémoire donnent chacune 1 500 sur 1 500.
Les mesures représentent le résultat du programme connu au signal Qt.
Elles ne démontrent ni la présentation physique, ni une synchronisation
ALSA sans coupure, ni les performances du décodage de deux flux compressés.

Le pilote de gestes exerce cinq configurations et une sixième avec
2 000 plans. La version sans pilote produit sept captures par langue, de
680 × 450 à 1 540 × 980, dont 1 366 × 768 à 125 % et 1 100 × 700 à 150 %.
Les 720 messages du catalogue anglais sont comparés aux sources QML et leurs
arguments de substitution sont contrôlés. Les messages techniques en français
restent documentés dans le [guide](../README.md).

## Livraison locale

`Superposition.mp4` contient 200 images H.264 en 1 920 × 1 080 à 25 i/s et
une piste AAC stéréo à 48 kHz. Les deux flux durent huit secondes. ffprobe
a compté les images et GStreamer a décodé intégralement les deux pistes vers
des sorties silencieuses. GNU time a mesuré 2,09 s de temps mural et
362 052 Kio de RSS maximal sur ce lancement unique. Ce maximum ne représente
pas la somme des mémoires résidentes de tous les processus simultanés.


Dix calculs MP4 de **Mouvement** ont été réalisés successivement, en conservant
un seul fichier temporaire à la fois. Les dix sorties de 1 344 545 octets ont
la même empreinte SHA-256 que le témoin livré. Le délai dépassé lors d’un
essai de la version 0.2 ne s’est pas reproduit. Sa cause reste indéterminée.
Les dix calculs ont pris entre 9,885 et 10,236 s, avec une médiane de 9,937 s.

La revue du code a montré la possibilité de retenir une ancienne image après
un changement de format. Le studio libère maintenant les résultats obsolètes
avant le calcul de la nouvelle fenêtre. Un test dédié contrôle la file et le
signal d’annulation. Le parcours des gestes a aussi été exécuté en anglais à
1 440 × 940. Un paquet factice au numéro 0.3.0 associé à une empreinte erronée
a été refusé avant la création des pièces de distribution.

Le paquet intègre sous `/usr/share/doc/genmovie-maker/SOURCE.SHA256` le nom
et l’empreinte de son archive source déterministe. La vérification a lieu
avant et après compilation puis à la préparation des pièces de distribution.
La recette du paquet extrait démarre Qt en anglais et capture la démonstration
multipiste aux sept tailles. Les commandes de signature et d’installation
système restent réservées à la diffusion choisie par le responsable du projet.

La [liste des validations restantes](STABILISATION.md) décrit les limites
du produit et les critères à remplir avant une version stable.
