# GenMovie Maker 0.11.0 · registre des essais

**30 décembre 2026** · Préversion de développement locale pour Ubuntu amd64.

La [référence précédente](VALIDATION-0.10.md) permet de comparer les
mêmes scénarios. Le [guide des effets](EFFETS.md) donne les mesures par
entrée de la bibliothèque. La [procédure native](RECETTE-NATIVE.md)
distingue les acquisitions sur le poste et les contrôles hors écran.

## Poste et profil

| Élément | Configuration |
|---|---|
| Poste | Ubuntu 26.04.1 LTS amd64, noyau 7.0.0-48-generic, Intel Core i7-11800H, 8 cœurs, 16 fils logiques, gouverneur powersave |
| Construction | Rust et Cargo 1.99.0, édition 2024, CXX-Qt 0.10.0, Qt 6.10.2, Qt Linguist et qsb 6.11.2, FFmpeg et ffprobe 8.0.1 |
| Ressources | Environ 30 Gio de RAM visibles, cible Cargo unique en mémoire temporaire, quatre tâches de compilation au maximum, incrémental désactivé. Les temps d’écriture ne caractérisent pas un SSD. |
| Fenêtre | Qt Quick logiciel hors écran et fusion sur CPU. Les mesures s’arrêtent au signal frameSwapped de Qt. |
| Son | PCM16 stéréo à 48 kHz, horloge vidéo monotone de secours, sans périphérique sonore physique. |

Les bibliothèques et outils proviennent des ressources locales du poste.
La construction GNU ld.bfd a réussi avec un avertissement de CXX-Qt sur le
choix de l’éditeur de liens. Les avertissements QML font échouer les essais
de la fenêtre. La livraison n’embarque ni les outils du SDK ni Qt Test.

## Reproduire les essais

Depuis `app/`, avec les dépendances du [guide](../README.md) et la même
cible Cargo pour les étapes successives, choisir un dossier neuf et lancer

```sh
python3 -B ../outils/verifier.py
RUST_TEST_THREADS=3 python3 -B scripts/qualify.py --prepare mesures-011
python3 -B scripts/qualify.py --finish mesures-011
python3 -B scripts/qualify.py --software mesures-011
```

Après une interruption de la préparation, `--resume mesures-011` vérifie les
lots complets et relance les suivants. Un changement du code, du système,
des exécutables ou des traces enlève la possibilité de les réutiliser.
Après la préparation, les binaires de production remplacent ceux de test.
La lecture et l’export s’exécutent sur les binaires distribués.

La ressource de mélange a été régénérée dans un répertoire temporaire
avec Qt Shader Tools 6.11.2. La comparaison binaire correspond au fichier
livré. SHA-256 `1a6060e6665dc9a022b7fced617082463a25b80c6e7e422e2ba199dc59407483`.

## Régressions vérifiées

- Les **369 tests Rust ordinaires** réussissent. Les **sept essais
  complémentaires** couvrent notamment lecture, recherche, calcul sur
  plusieurs fils et marqueurs audiovisuels. Les 27 tests Python exercent la
  validation des traces, l’interruption de la publication, la reprise et
  le rejet des dossiers incohérents. Cargo fmt, Clippy, le catalogue de
  1 120 messages anglais et les arguments de traduction ont été contrôlés.
- L’ouverture est annulée durant le chargement, refusée pour un dossier
  absent et abandonnée à la demande de résolution. La session initiale et
  sa révision journalisée sont récupérées. Pour un original remplacé,
  l’ouverture en lecture seule laisse le fichier et le manifeste identiques
  et permet à un autre écrivain de prendre le verrou.
- Un retour après désactivation du moteur graphique est écarté. La méthode
  logicielle de secours utilise les trois surfaces publiées ensemble et le
  même poids. Les essais du domaine vérifient les refus de session, de
  révision et de numéro de commande. Le collage revalide le verrou et
  refuse une confirmation ou un presse-papiers périmés.
- Les mires de couleur couvrent les niveaux noir, gris et blanc, la
  conversion SDR vers Rec.709, les primaires, les pixels transparents
  et les bords d’une image de largeur impaire. Le portrait anamorphique
  tourné d’un quart de tour remplit le cadre attendu. Les anciens profils
  de proxy incompatibles sont écartés. Voir la [politique média](MEDIA.md).
- Un volume insuffisant est simulé en injectant sa capacité disponible.
  Les essais couvrent un dossier déplacé, un encodeur absent, une création
  concurrente et l’annulation avant publication. Aucune partition n’a été
  remplie volontairement. Une coupure physique reste à tester.

## Parcours Qt

Le scénario ouvre un chutier de **513 entrées** construit avec deux fichiers
temporaires. Les 512 premières partagent une même mire. La dernière référence
un portrait VFR de 180 × 320 pixels déplacé sur disque. Le studio signale
le chemin manquant, rétablit le lien, enregistre puis rouvre le projet sans
plan. Il défile, change le tri et recherche ce portrait. Il attend sa vignette
et son enveloppe PCM, l’insère puis adapte les dimensions en conservant
25 i/s et 48 kHz. Annuler puis rétablir change seulement le format.
L’empreinte du portrait est vérifiée à la fin de la série.

Le pilote contrôle aussi les 35 entrées, la copie d’une pile entre deux
plans, sa confirmation et son annulation, puis sélectionne successivement
un objet nul, un masque et un tracé à la même image. La numérotation DF
est vérifiée dans les deux sens aux images 1 799, 1 800 et 17 982.
La vérification d’export examine l’espace du volume avant confirmation.
Les gestes QtTest passent sur cinq tailles et échelles de fenêtre, dont
680 × 450 à 100 %, 1 366 × 768 à 125 % et 1 100 × 700 à 150 %.

## Concordance du montage et des sorties

Le vérificateur compare toutes les images BGRA et le PCM décodé de huit
films sans perte, soit 1 471 images et 2 824 320 trames stéréo. Les 56
images échantillonnées sur le fournisseur du moniteur Qt sont identiques
au rendu FFV1, hors guides et affichage. Les empreintes PCM de Bibliothèque,
Mouvement et Témoin correspondent exactement.

| Film | Images | Trames PCM stéréo | Contrôle |
|---|---:|---:|---|
| Témoin | 200 | 384 000 | Révision figée pendant une modification |
| Raccord | 200 | 384 000 | Deux sources importées, coupe, titre et courbe |
| Mouvement | 200 | 384 000 | Transformations animées et mixage conservé |
| Superposition | 200 | 384 000 | Deux paires de pistes, fondu et décalage de 240 trames |
| Portrait | 200 | 384 000 | Image verticale et même son que Superposition |
| Calques | 71 | 136 320 | Parent, forme et cache alpha |
| Séquence | 200 | 384 000 | Montage imbriqué, coupe et copie indépendante |
| Bibliothèque | 200 | 384 000 | Trois mouvements, 18 effets, réouverture et export |

Le témoin à 30 000/1 001 i/s lit deux fichiers FFV1/FLAC de 64 × 36 pixels
avec 300 coupes et 20 titres. Il traite 17 983 images et 28 801 572 trames
PCM pour couvrir dix minutes. Les deux séries de 60 couples flash/impulsion
incluent le décalage voulu de la seconde piste. Les valeurs sont vérifiées
sur la grille rationnelle à 48 kHz. Une image dure environ 33,367 ms.
Le témoin logiciel ne mesure ni la dalle ni le casque.

## Calcul des mouvements et des effets

Sur une trame opaque à 1 920 × 1 080, cinq paires de passages alternés par
entrée comparent le même traitement sur un fil puis par bandes, en inversant
l’ordre à chaque paire. Les 175 comparaisons d’images sont identiques octet
pour octet. La référence sans correction prend 0,880 ms en médiane.
Les mesures par bandes vont de 11,832 à 20,900 ms selon l’entrée. Le
rapport médian des temps séquentiels aux temps par bandes est de 6,89
sur les 35 entrées. Ces résultats portent sur un seul traitement à la
fois, hors décodeurs, encodeurs, présentation et son.

## Latence et lecture

Les centiles utilisent le rang entier supérieur. Les durées sont en
millisecondes. Les seuils de 33 ms pour le geste et de 100 ms pour le
proxy s’appliquent au p95.

| Mesure | N | Médiane | p95 | p99 | Maximum | Hors budget |
|---|---:|---:|---:|---:|---:|---:|
| Geste Qt sur 2 000 plans | 100 | 5,742 | 6,397 | 9,594 | 10,982 | 0 |
| Recherche dans le proxy UHD | 100 | 77,878 | 98,717 | 100,762 | 101,532 | 4 |
| Original au relâchement | 5 | 559,952 | 573,851 | 573,851 | 573,851 | — |
| Écart son et image à cadence NTSC | 120 | 8,2708 | 16,6333 | 18,7625 | 18,8625 | — |
| Écart absolu à la présentation Qt | 1 500 | 17,750 | 20,292 | 21,292 | 22,958 | 0 |

Après 50 images de chauffe, les deux sources H.264/FLAC et le titre en
1080p25 sont présentés pendant 60 secondes. Les **1 500 images arrivent
dans leur intervalle de 40 ms**. L’horloge active est celle de la vidéo.

Les cinq retours à l’original après relâchement donnent les mêmes pixels
que la CLI à la position demandée. Sur 100 requêtes en proxy chaud, le
moteur seul atteint un p95 de 67,873 ms. Dans la fenêtre, le p95 passe de
86,723 ms sur la série 0.10 à 98,717 ms, avec quatre requêtes au-delà de
100 ms. La marge de 1,283 ms est faible. Le retour à l’original prend
en médiane 559,952 ms contre 503,410 ms précédemment.

Sur 30 cycles d’ouverture et de fermeture du document, le processus conserve
16 descripteurs et 14 fils. Du sixième au dernier cycle, la mémoire résidente
varie de 233 784 à 234 444 Kio. Elle termine à 234 444 Kio.

### Comparaison complémentaire des recherches UHD

Quatre séries supplémentaires ont repris la mire VFR 3 840 × 2 160, le
titre et les 100 mêmes positions dans l’ordre des versions 0.10, 0.11,
0.11, 0.10. Chaque série démarre dans un dossier vide. Le pilote 0.10 a
été recompilé depuis l’archive vérifiée et comparée à la révision Git.
Son empreinte diffère de celle du pilote historique. La CLI 0.10 est
identique à celle du paquet. Pour la 0.11, le pilote et la CLI correspondent
aux exécutables de la campagne.

| Mesure sur les deux séries de chaque version | 0.10 | 0.11 |
|---|---:|---:|
| 200 recherches, p50 en ms | 77,194 | 77,476 |
| 200 recherches, p95 en ms | 87,127 | 97,530 |
| Durée de la soumission à la publication, p95 en ms | 74,212 | 84,805 |
| Durée restante par recherche, p95 en ms | 13,370 | 13,820 |
| Recherches au-delà de 100 ms | 0 | 3 |
| 10 retours à l’original, p50 en ms | 512,366 | 532,629 |

Les pixels des 20 originaux correspondent à la CLI de chaque version.
La durée restante soustrait la durée interne à chaque observation avant
de calculer les centiles. L’écart se concentre entre soumission et
publication. Ce délai englobe l’attente, le décodage, la composition,
la récupération par le studio et la copie des pixels.

Un essai distinct a fait varier les paramètres de plage du filtre BT.709
sur cette mire. Avec le même lanceur de diagnostic de FFmpeg dans les
deux cas, le p95 atteint 87,787 ms en mode automatique et 87,514 ms en
mode explicite. Ces deux séries de 100 recherches ne permettent pas
d’attribuer l’écart à ces options. Les réglages de couleur sont conservés.
La suite consiste à chronométrer les étapes internes séparément sur le
poste de référence, en relevant également la charge et la fréquence CPU.

## Exports MP4

Les dix rendus successifs de **Mouvement** donnent chacun un fichier de
1 344 545 octets avec la même empreinte SHA-256. Le redécodage confirme
200 images H.264 à 1 920 × 1 080 et une piste AAC stéréo à 48 kHz. Les deux
pistes durent huit secondes. Le moteur fournit 384 000 trames PCM par film.

| Mesure sur les dix exports | Minimum | Médiane | Maximum |
|---|---:|---:|---:|
| Durée du processus en secondes | 3,563 | 3,673 | 3,730 |
| Débit du moteur en images par seconde | 53,653 | 54,497 | 56,168 |
| Pic de mémoire résidente observé en Mio | 353,699 | 356,480 | 369,059 |

La médiane des dix exports est la moyenne des deux valeurs centrales.
La durée externe inclut le lancement de la commande. Le débit utilise le
temps du moteur. L’échantillonnage de la mémoire à intervalles de 100 ms
et à la dernière image peut manquer des pics brefs.

## Contrôle de la préversion

Les quatre tests des contrats indépendants ont réussi. Les 21 captures
automatiques couvrent Mouvement et Portrait en français et Superposition
en anglais, sur sept configurations chacune. À 1 440 × 940, la capture
française de Superposition est identique à [l’illustration du guide](studio-0.10.png).
Le dialogue de résolution d’un original déplacé a également été relu
manuellement en 680 × 450.

Les [relevés détaillés](MESURES-0.11.txt) incluent les empreintes des
deux exécutables, du pilote QtTest, du code et des sept traces. Le dossier
local `dist/genmovie-maker-0.11.0-validation` conserve le pilote à part du
paquet. Pour contrôler le dossier ou reproduire la construction dans une
copie de travail sans livraison préexistante, utiliser les mêmes binaires
que lors des essais.

```sh
python3 -B scripts/qualify.py --software dist/genmovie-maker-0.11.0-validation
python3 -B scripts/package.py --proof dist/genmovie-maker-0.11.0-validation
python3 -B scripts/distribution.py
python3 -B scripts/check-release.py --test-source
python3 -B scripts/check-upgrade.py
```

Le dernier contrôle utilise cinq paquets antérieurs et leurs empreintes
pour simuler des mises à niveau dans des racines temporaires. Le bilan
de distribution est conservé séparément dans `dist/genmovie-maker-0.11.0-BILAN.txt`.

La vérification complète refuse le dossier logiciel seul dès le relevé
`cpu-1.json` absent. Cette session n’expose ni `/dev/dri` ni `/dev/snd`.
La [recette sur le même poste Ubuntu](RECETTE-NATIVE.md) reste nécessaire
pour le GPU Intel, la sortie ALSA, la présentation réelle et le bureau
GNOME. Restent aussi à exercer la perte du contexte graphique, les
interruptions sur un volume de test et l’installation réelle. La 0.11.0
est une préversion locale non signée. Le candidat 1.0 devra repasser
l’ensemble des contrôles sur ses propres exécutables.
