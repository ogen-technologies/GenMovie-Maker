# GenMovie Maker 0.7.0 · registre des essais

**30 décembre 2026** · Préversion de développement locale pour Ubuntu 26.04 amd64.
Le dossier de départ ne fournit pas de révision Git exploitable. Le relevé
logiciel contient l’empreinte du code, du pilote QtTest, des deux exécutables
et des données de mesure. Le paquet identifie aussi l’archive source complète.

[Exemple modifiable](Sequence.json) · [Capture de la composition](imbrication.png) ·
[Historique 0.4](VALIDATION-0.4.md) · [Critères de stabilisation](STABILISATION.md)

## Environnement mesuré

| Élément | Condition |
|---|---|
| OS et CPU | Ubuntu 26.04.1 LTS amd64, noyau 7.0.0-48-generic, Intel Core i7-11800H, 8 cœurs, 16 fils logiques, gouverneur powersave |
| Mémoire | 30 Gio visibles, répertoire de construction partagé et jeux de tests sur tmpfs. Compilation incrémentale désactivée. |
| Chaîne | Rust et Cargo 1.99.0, CXX-Qt 0.10.0, Qt 6.10.2, outils Qt Linguist 6.11.2, FFmpeg et ffprobe 8.0.1. Édition de liens GNU ld.bfd réussie malgré l’avertissement de CXX-Qt. |
| Graphique | Qt Quick logiciel hors écran et composition CPU. Intel UHD et NVIDIA RTX 3050 Ti mobile détectés. Aucune exposition de /dev/dri. Session Wayland inaccessible. La plateforme hors écran ne permet pas de créer l’instance Vulkan demandée. |
| Audio | Calcul 48 kHz stéréo PCM16 et repli sur horloge vidéo. Aucun périphérique physique exposé dans /dev/snd. Taux matériel, quantum et dérive physique inconnus. |

Les flux de test et les constructions résident sur un volume temporaire
en mémoire. Les temps d’accès ne représentent donc pas un disque externe.
Les compilations lourdes sont sérialisées avec quatre tâches Cargo au plus.
Un avertissement de CXX-Qt sur le choix de l’éditeur de liens est attendu
sur ce poste. Les avertissements QML interrompent la recette.

## Reproduction hors ligne

Depuis `app/`, avec les outils du [guide](../README.md), un cache Cargo
préparé et une cible commune aux différentes commandes, exécuter en série
les commandes suivantes. Le premier contrôle s’applique au dossier initial.

```sh
python3 -B ../outils/verifier.py
RUST_TEST_THREADS=3 python3 -B scripts/qualify.py --prepare mesures-07
python3 -B scripts/qualify.py --finish mesures-07
python3 -B scripts/qualify.py --software mesures-07
python3 -B scripts/package.py --proof mesures-07
python3 -B scripts/distribution.py
python3 -B scripts/check-release.py --test-source
python3 -B scripts/check-upgrade.py
(cd dist && sha256sum --check genmovie-maker-0.7.0-SHA256SUMS)
```

Le contrôle de mise à niveau demande également le paquet local 0.4.0 et
son empreinte. Les commandes de livraison refusent de remplacer une sortie
différente. Choisir un dossier de mesures neuf pour chaque suite.
Les commandes `--prepare` et `--finish` exécutent les deux étapes de
`--record`. Une exécution interrompue au dixième export n’a pas été
retenue. En cas d’interruption pendant les essais de lecture ou les dix
exports, `--finish` vérifie le relevé initial avant de rejouer cette étape.
Le fichier `prepared.json` seul ne valide aucune livraison.

## Essais fonctionnels

Les quatre contrats d’origine sont indépendants du workspace. Le contrôle
Qt Linguist couvre 827 messages et leurs arguments. Dix tests Python
exercent entre autres les limites de cadence, la correspondance des images
et l’identité du signataire, avec des traces synthétiques. Il s’agit
d’essais du vérificateur, dont la reprise après une interruption simulée
et le refus d’un fichier de mesure ou d’un exécutable modifié.

La suite Rust couvre **279 tests actifs**. Le domaine en compte 84, le
compositeur 52, le studio 38, la CLI 11, les médias 55 dont le témoin de
dix minutes et le stockage 39 dont un arrêt forcé du processus écrivain.
Les cinq essais longs habituellement ignorés sont lancés séparément.

Le témoin à 30 000/1 001 couvre 17 983 images de 24 × 18 pixels, 300 coupes
et 20 titres sur deux pistes décalées. Il relit 28 801 572 trames stéréo,
dont 1 572 trames silencieuses après 600 s. Chaque piste présente 60 paires
d’impulsions et de repères. Ce calcul hors temps réel vérifie la grille de
temps. La dérive entre la dalle et les haut-parleurs reste à mesurer.

### Contrôles de régression

- Un projet partagé coupé à 60 conserve les images 0 à 59 et le son
  correspondant après suppression sur la droite. La suite recule de 40
  images pour la suppression, de 5 pour le rognage à 65. Annuler restaure
  les pistes complètes. Un écrasement de 20 images à partir de 50 est
  refusé dans l’instance gauche. Dix images sont acceptées.
- La fenêtre d’une instance borne aussi le dessin du son et des fondus.
  Le test du retard de 19 200 trames sur A2 distingue les images visibles
  du son restant de 142 à 150. Le geste sous un parent à 90° vérifie
  le déplacement dans le repère du programme et son annulation.
- Les comparaisons de précontrôle portent sur le son d’une piste vidéo
  masquée, le gel à 0 %, l’opacité nulle, les réserves de fondu et un titre
  dont le cache est absent sur la plage. La confirmation refuse une demande
  annulée, une ancienne révision et une destination existante.
- Un premier parcours avait révélé quatre avertissements en entrant dans
  une composition graphique sans piste audio. L’inspecteur vérifie maintenant
  le lien et la piste avant d’activer les réglages. Une série intermédiaire
  terminée pendant les corrections a été écartée, car le code avait changé.
- Une seconde compilation de l’éditeur pour le paquet avait changé son
  empreinte. Le compilateur de ressources de Qt inscrivait l’heure de
  génération du catalogue traduit dans le binaire. Les constructions de
  livraison excluent désormais cet horodatage. Deux compilations forcées
  ont produit les mêmes fichiers, puis une reconstruction après le pilote
  de test a de nouveau changé l’empreinte de l’éditeur. Avec `--proof`, le
  paquet reprend directement les exécutables contrôlés. Une tentative
  avec les anciennes mesures échoue avant la publication du fichier.

## Parité du programme et de la sortie sans perte

| Montage | Images vérifiées | Trames stéréo vérifiées | Exercice |
|---|---:|---:|---|
| Horizon | 200 | 384 000 | Coupe liée, annulation et modification du titre pendant l’export figé |
| Raccord | 200 | 384 000 | Deux mires locales 640 × 360, adaptation du premier format puis annulation, rognage, deux clés, courbe de Bézier, réouverture et copie autonome |
| Mouvement | 200 | 384 000 | Position, taille, opacité, zoom et cadrage animés |
| Superposition | 200 | 384 000 | Deux pistes, fondu de 12 images, opacité de 45 %, retard A2 de 240 trames, verrous et restauration |
| Calques | 71 | 136 320 | Objet nul animé, forme de Bézier, cache elliptique, ralenti de V2, maintien puis reprise à 100 % |
| Portrait | 200 | 384 000 | Recadrage animé, modification du titre partagé, réouverture et bascule en carré pendant le rendu du portrait |
| Séquence | 200 | 384 000 | Imbrication V1/A1 et V2/A2, coupe à 80, gain droit de 75 %, titre incliné et décentré, copie indépendante, sauvegarde, réouverture et contrôle avant export |
| **Total** | **1 271** | **2 440 320** | **49 images du moniteur** |


Pour chaque montage, la CLI recalcule les pixels BGRA et le son PCM16
sur toute la plage et les compare au film FFV1 décodé. Le pilote QtTest
enregistre aussi l’empreinte de sept images du programme et le numéro de
requête associé. Le contrôle confronte les sept empreintes au décodage
indépendant par la commande `ffmpeg -f framehash`. Cette comparaison porte
sur l’image du programme avant les guides, la mise à l’échelle de la fenêtre
et la sortie physique.

### Rejouer Séquence

Le dossier local `dist/Sequence` contient le même manifeste que
`docs/Sequence.json`. Les sources de ce montage sont synthétiques.
Pour partir de l’archive source, créer une copie de travail dans un
dossier neuf. Adapter le chemin de la CLI si la cible Cargo est externe.

```sh
mkdir Montage && cp docs/Sequence.json Montage/project.json
./run.sh --project Montage
target/release/genmovie-render inspect --project Montage --frames 79,80,99,100 --json
target/release/genmovie-render export --project Montage --output Sequence.mp4
ffprobe -v error -count_frames -show_streams Sequence.mp4
gst-launch-1.0 -q filesrc location=Sequence.mp4 ! decodebin name=d \
  d. ! queue ! videoconvert ! fakesink sync=false \
  d. ! queue ! audioconvert ! fakesink sync=false
```

| Image | Source et image locale | Gain de l’instance | Début audio en trames |
|---:|---|---:|---:|
| 79 | 1 à 79 | 100 % | 151 680 |
| 80 | 1 à 80 | 75 % | 153 600 |
| 99 | 1 à 99 | 75 % | 190 080 |
| 100 | 2 à 10 | 75 % | 192 000 |

Les deux langues de la CLI donnent le même JSON. La relecture de
`dist/Sequence.mp4` par ffprobe compte 200 images H.264 en 1 920 × 1 080
à 25 i/s et deux canaux AAC à 48 kHz. Les deux flux durent 8 s.
GStreamer 1.28.2 décode les deux flux intégralement vers des sorties
factices. Cet essai de compatibilité ne mesure ni la fidélité d’un
encodage avec pertes ni le synchronisme à l’écoute. Une exécution de
l’export pendant la vérification des films sans perte a pris 2,93 s,
avec 364 372 Kio au maximum d’après GNU time. Cette exécution isolée
est exclue des dix mesures de Mouvement.

Un nouveau passage du scénario Qt recrée le même manifeste à l’identifiant
du projet près. Après reprise de la révision 9 depuis le journal, la CLI
produit un MP4 identique à celui du projet sauvegardé à la révision 7.
Le changement de gain puis son annulation expliquent les deux révisions
supplémentaires. Une seconde tentative avec le même chemin est refusée.
La vérification octet par octet du film après le refus confirme que le
fichier initial est intact.

## Comparaisons CPU

Pour Superposition, deux images de chauffe précèdent cinq séries de cinq
images numérotées de 50 à 74. L’ordre des variantes alterne par série.
Les 25 images calculées avec la table de mélange sont identiques octet
par octet à celles du calcul flottant. L’essai exclut décodage, Qt et
présentation. La table s’applique au mélange normal compatible.

| Calcul de l’image 1080p | Médiane en ms | p95 en ms | p99 et maximum en ms |
|---|---:|---:|---:|
| Référence flottante | 41,821 | 43,690 | 44,145 |
| Table | 6,083 | 6,951 | 7,161 |

Le second essai intercale dix sauts puis lit les images 109 à 90 en sens
inverse. La référence vide la table des décodeurs à chaque retour. En
conservant la fenêtre de décodage, le nombre de processus distincts pour
les vingt images passe de vingt à un. Sur cinq passages alternés, la
médiane du retour passe de 713,086 à 39,650 ms, à pixels identiques.
Les recherches dispersées restent coûteuses. Le détail des sauts,
des essais à froid et à chaud et les échantillons de calcul figurent
dans le [relevé des mesures](MESURES-0.7.txt).

## Mesures dans Qt et dans la CLI

Les gestes couvrent notamment 680 × 450 et les facteurs d’échelle 1,25
et 1,5. À la taille minimale, le test attend que la piste V1 soit visible
après défilement avant de contrôler la poignée du fondu. Le scénario
d’imbrication et le geste sous un parent pivoté sont rejoués dans cinq
configurations. La mesure sur 2 000 plans est distincte, en 1 100 × 700.

La source H.264 UHD à cadence variable contient 144 images de présentation
sur 8,64 s, espacées de 40 ou 80 ms. Le montage utilise 216 positions
à 25 i/s en 1080p. Chacune des cinq passes mesure vingt sauts alternés
en proxy chaud puis le retour à l’original à la dernière position.
Le premier retour utile et le retour exact sont chronométrés séparément
jusqu’au signal `frameSwapped` de la fenêtre Qt. Le 95ᵉ percentile du
retour sur cinq originaux correspond au plus lent des cinq.

Les quantiles du tableau prennent le rang supérieur. La dernière colonne
compte les délais au-delà de 33 ms pour la géométrie ou 100 ms pour le proxy.
Les deux autres lignes donnent des observations sans seuil fixé.

| Opération | Nombre | p50 | p95 | p99 | Maximum | Hors délai |
|---|---:|---:|---:|---:|---:|---:|
| Geste Qt sur 2 000 plans, ms | 100 | 5,728 | 6,380 | 8,185 | 8,699 | 0 |
| Proxy UHD VFR chaud, ms | 100 | 76,520 | 86,872 | 89,948 | 97,053 | 0 |
| Retour exact au relâchement, ms | 5 | 551,202 | 592,165 | 592,165 | 592,165 | — |
| Encodage de Mouvement, s | 10 | 14,644 | 14,893 | 14,893 | 14,893 | — |

Après chaque relâchement, les pixels RVB du moniteur correspondent au
rendu de l’original par la CLI. Les cinq vérifications d’image ont lieu
après la mesure. Le manifeste ne change pas. Le délai de retour exact
justifie de poursuivre les essais de décodage persistant.

### Lecture et endurance

Deux mires 1080p H.264 avec son FLAC et un titre sont lues en même temps.
Après 50 images de chauffe, la fenêtre de 60 s à 25 i/s compte
**1500 images à temps sur 1 500**. Aucune image ne manque et aucune
ne sort de sa plage. Une image est à temps lorsque l’horloge
vidéo atteint le début de son intervalle de 40 ms et reste strictement
avant sa fin au signal Qt. Sur les images présentées, la médiane de
l’écart absolu au début de l’intervalle est de 19,896 ms, le p95
de 23,979 ms, le p99 de 24,542 ms et le maximum de 26,312 ms.
La mesure utilise le compositeur CPU et le rendu logiciel de Qt. Le
périphérique audio est désactivé pour ce profil. Les compteurs de cette
série ne permettent aucune conclusion sur la dérive audio physique.

Sur 30 cycles, les 16 descripteurs ouverts et les 14 fils d’exécution
restent constants aux points de mesure. La mémoire résidente varie de
216 824 à 226 072 Kio. Le premier relevé est de 217 356 Kio et le dernier
de 226 068 Kio. Les cinq derniers relevés restent entre 225 880 et
226 068 Kio. Le suivi des ressources graphiques requiert un pilote actif.

La suite vérifie les dimensions de 21 captures de fenêtre et l’absence
d’avertissement QML. Les sept configurations comprennent 680 × 450,
1 440 × 940, 1 100 × 700 et 1 366 × 768 à 100 %, 1 366 × 768 à 125 %,
1 100 × 700 à 150 % et 1 540 × 980 à 100 %. Les montages sont Mouvement
et Portrait en français et Superposition en anglais.

Les dix exports successifs de Mouvement produisent chacun 1 344 545 octets
et la même empreinte SHA-256. Le débit moyen sur la série, mesuré au
lancement et à la fin de chaque commande, est de 13,612 images/s.
Le décodage de contrôle retrouve 200 images H.264 et du son AAC stéréo
à 48 kHz, pendant huit secondes. Un seul MP4 temporaire existe à la fois.
Chaque tour vérifie l’absence de fichier résiduel après son retrait.

## Relevé et limites de livraison

La commande de vérification logicielle accepte le dossier local
`dist/genmovie-maker-0.7.0-validation`. Il conserve les temps individuels,
les présentations Qt, les empreintes des films et les résultats des exports.
Une modification d’un octet de la trace de géométrie sur une copie de
contrôle entraîne un refus. La qualification globale s’arrête à la
première preuve matérielle absente, `cpu-1.json`. Le profil de lecture
matériel refuse de démarrer faute de session avec GPU et sortie ALSA.
Les résultats de la suite logicielle ne valent que pour les binaires
et le code identifiés dans le relevé.

Le contrôle de distribution compare les sources de l’archive et les
exécutables du paquet avec le workspace. Il relance les tests depuis les
sources extraites. Le contrôle de mise à niveau utilise une racine dpkg
temporaire sans privilège, des paquets réassemblés avec le propriétaire
courant, les dépendances de l’hôte et les déclencheurs désactivés.
Il vérifie le passage de 0.4.0 à 0.7.0, la création d’une variante
verticale sur copie, puis la conservation des deux projets après retrait.
Le bilan de ces contrôles est joint à la livraison locale dans
`dist/genmovie-maker-0.7.0-BILAN.txt`.

La sortie est une préversion non signée. Les en-têtes libavformat et
libavcodec de FFmpeg 8 ainsi que QRhi et qsb de Qt 6.10.2 manquent ici.
Les processus FFmpeg et la composition CPU restent actifs. L’intégration
du lecteur persistant et du compositeur GPU, les mesures physiques sur
Intel et ALSA, le contrôle du bureau et du paquet sur un autre système
et la signature restent ouverts. Voir la [recette sur poste équipé](STABILISATION.md).
