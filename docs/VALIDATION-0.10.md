# GenMovie Maker 0.10.0 · registre des essais

**30 décembre 2026** · Préversion de développement locale pour Ubuntu amd64.
Le dossier `dist/genmovie-maker-0.10.0-validation` relie sept traces, le
pilote QtTest, le code et les deux exécutables de production. Les [mesures
détaillées](MESURES-0.10.txt) donnent les empreintes, les relevés de la
bibliothèque et les valeurs brutes. Voir aussi le [guide des mouvements
et effets](EFFETS.md) et le [registre précédent](VALIDATION-0.9.md).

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
RUST_TEST_THREADS=3 python3 -B scripts/qualify.py --prepare mesures-010
python3 -B scripts/qualify.py --finish mesures-010
python3 -B scripts/qualify.py --software mesures-010
```

Après une interruption de la préparation, `--resume mesures-010` vérifie les
lots complets et relance les suivants. Un changement du code, du système,
des exécutables ou des traces enlève la possibilité de les réutiliser.
Après la préparation, les binaires de production remplacent ceux de test.
La lecture et l’export s’exécutent sur les binaires distribués.

La préparation de cette série a été interrompue pendant l’essai UHD.
La reprise a revalidé les traces et les empreintes des trois lots achevés
puis rejoué intégralement les recherches UHD.

## Ce que couvre la série

- Les quatre tests des contrats indépendants passent. Le workspace exécute
  344 tests ordinaires et sept essais de mesure ou d’intégration lancés
  séparément. Les 19 tests Python exercent entre autres la détection des
  traces altérées, les reprises et la cohérence du rapport d’export.
- Cargo fmt, Clippy sur toutes les cibles et les fonctionnalités ainsi que
  le catalogue anglais de 1 072 messages sont contrôlés hors connexion.
- Le passage d’un manifeste de schéma 6 à une copie de schéma 7 conserve
  le contenu, l’ordre et la désactivation des anciennes corrections. Les
  tests refusent chacun des nouveaux effets sous l’ancien schéma, y compris
  dans une séquence imbriquée. La conversion laisse l’original intact.
- Les contrôles de rendu couvrent le neutre de chaque effet, sa désactivation,
  l’ordre, la couverture alpha, le raccord en multicouche et les recherches
  hors ordre. Un cas de fondu avec masque et transparence sur 677 × 391
  vérifie aussi la dernière bande de hauteur irrégulière.

## Parcours de la fenêtre

Le pilote QtTest parcourt le montage, la recherche, la fenêtre **Modèles**
avec **Ctrl+M**, le focus et la sauvegarde avant fermeture. Il vérifie cinq
dispositions, dont 680 × 450 à 100 %, 1 366 × 768 à 125 % et 1 100 × 700
à 150 %. Les 21 captures de contrôle couvrent sept configurations pour
chacune des démos Mouvement, Superposition en anglais et Portrait.

Le scénario dédié essaie de remplacer les clés Y de HORIZON sans accord,
valide ensuite le remplacement sur 18 images et l’annule. Il vérifie le
chargement de chacun des 35 exemples, la position du curseur des 23 effets,
les propriétés des 12 animations, l’incrément de révision et le retour à
l’état précédent par une seule annulation. Il coupe le premier plan à
l’image 50, pose un travelling diagonal, une pulsation et un panoramique
lent, puis répartit les 18 nouveaux effets en trois piles de six.
Le film de 320 × 180 est sauvegardé, rouvert, exporté et redécodé.

Deux défauts observés pendant les essais ont été corrigés. Un changement
d’effet pouvait borner le nouveau réglage à l’ancienne plage du curseur.
Le curseur exprime maintenant une fraction de la plage de l’effet courant.
Le texte « zo » remontait une description de déplacement horizontal avant
« Zoom avant ». Les noms commençant par la recherche passent en premier.

La démonstration vidéo distribuée séparément sous le nom
`genmovie-maker-0.10.0-bibliotheque.mp4` présente les 30 nouveautés
en 60 secondes. Un outil de démonstration a produit les deux paysages et
les titres avec le contrôleur et le compositeur de cette version. Il a
ajouté un repère de progression, les libellés, les valeurs et un volet
de comparaison. FFmpeg a encodé la vidéo muette en AVC à 768 × 528.
Le contrôle du fichier a retrouvé les 1 500 images et les 30 chapitres.
Les valeurs y sont choisies pour rendre les changements visibles.

Le [montage modifiable](Bibliotheque.json) reprend les réglages de ces
30 exemples à 960 × 540, avec des légendes sur une piste de titres et la
piste audio coupée. Le contrôle a comparé les 1 500 plans de rendu avant
et après réouverture, puis calculé une image de chaque exemple. Le studio
et l’outil en ligne de commande ont ouvert une copie du seul manifeste.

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
pour octet. La référence sans correction prend 0,958 ms en médiane.
Les chiffres excluent décodage, présentation et encodage.

Le rapport des médianes séquentielle et parallèle pour les 30 nouveautés
va de 4,36 à 7,00 avec une médiane de 5,69.
La durée médiane du travelling diagonal passe de 134,773 à
23,726 ms. Pour l’entrée latérale, elle passe de
107,319 à 23,969 ms. La [table complète](EFFETS.md)
distingue les durées des 30 nouveautés. Le calcul d’un effet isolé ne
garantit aucune cadence de lecture avec une pile, un flou ou plusieurs pistes.

La première optimisation laissait la conversion finale du tampon de fusion
sur un seul fil. L’apparition et les deux glissements latéraux coûtaient
alors environ 40 à 42 ms. Répartir aussi cette conversion sur les bandes
ramène leurs médianes à une valeur comprise entre 22 et 25 ms sur ce poste.

## Latence et lecture

Les durées sont en millisecondes. Les centiles utilisent le rang entier
supérieur. Les seuils de 33 ms pour le geste et de 100 ms pour le proxy
s’appliquent au p95. La dernière colonne compte les dépassements individuels.

| Mesure | N | Médiane | p95 | p99 | Maximum | Hors budget |
|---|---:|---:|---:|---:|---:|---:|
| Geste Qt sur 2 000 plans | 100 | 5,957 | 6,799 | 10,248 | 12,01 | 0 |
| Recherche dans le proxy UHD | 100 | 76,589 | 86,723 | 87,146 | 91,023 | 0 |
| Original au relâchement | 5 | 503,41 | 512,419 | 512,419 | 512,419 | — |
| Écart son et image à cadence NTSC | 120 | 8,2708 | 16,6333 | 18,7625 | 18,8625 | — |
| Écart absolu à la présentation Qt | 1500 | 20,7083 | 23,2917 | 24,3958 | 28,4375 | — |

Les cinq images originales au relâchement sont comparées aux pixels de la
CLI à la même position. Le moteur seul, sur sa propre série de 100 recherches
dans le proxy chaud, mesure un p95 de 61,743 ms.

Après 50 images de chauffe, le montage à deux sources H.264/FLAC et un
titre en 1080p25 présente **les 1 500 images dans leur intervalle de 40 ms**
en 60 secondes. Ce scénario chronomètre la superposition
standard avec l’horloge de repli vidéo.

Les 30 cycles d’ouverture et de fermeture du document se terminent avec
235 436 Kio de mémoire résidente. Sur les cinq derniers, le processus
hors écran utilise 229 684 à 235 564 Kio, 16 descripteurs et 14
fils d’exécution.

## Exports MP4

Les dix exports de la démo **Mouvement** ont la même empreinte SHA-256. Chacun contient
200 images AVC avec une piste AAC stéréo à 48 kHz. Les rapports du moteur
indiquent 384 000 trames PCM fournies à l’encodeur. Les deux pistes durent
huit secondes avec une tolérance de 30 ms.

| Mesure sur les dix exports | Minimum | Médiane | Maximum |
|---|---:|---:|---:|
| Durée du processus en secondes | 3,531 | 3,579 | 3,632 |
| Débit du moteur en images par seconde | 55,117 | 55,932 | 56,686 |
| Pic RSS observé en Mio | 362,715 | 369,086 | 385,859 |

Le temps externe inclut le lancement de la commande. Le débit utilise
le temps interne du moteur. La mémoire résidente du moteur et des processus
observés est échantillonnée toutes les 100 ms et à la dernière image.
Un pic plus court que l’intervalle peut lui échapper.

## Autres comparaisons sur CPU

Cinq passages alternés par variante mesurent les médianes de traitement
hors affichage Qt, en millisecondes.

| Travail chronométré | Référence | Avec optimisation |
|---|---:|---:|
| Dix sauts entre deux zones éloignées | 341,511 | 130,930 |
| Retour de vingt images consécutives | 680,034 | 72,591 |
| Une image de Superposition à 1 920 × 1 080 | 20,972 | 6,094 |

## Livraison et limites

Le paquet local se construit et se contrôle avec les binaires mesurés.

```sh
python3 -B scripts/package.py --proof mesures-010
python3 -B scripts/distribution.py
python3 -B scripts/check-release.py --test-source
python3 -B scripts/check-upgrade.py
```

La simulation dpkg vérifie les mises à niveau depuis 0.4.0, 0.7.0, 0.8.0
et 0.9.0 dans des racines temporaires. Elle vérifie les fichiers installés
et les projets après retrait. L’installation réelle sur Ubuntu et l’épinglage
GNOME restent à contrôler.

La commande de qualification complète a refusé la série logicielle seule
en signalant l’absence du premier relevé natif `cpu-1.json`. Le lancement de
`--native` a confirmé l’indisponibilité des périphériques dans cette session.
Sur le poste équipé, la commande suivante reprend les exécutables et les
preuves de cette préversion depuis le dossier `app/`.

```sh
python3 -B scripts/qualify.py --native dist/genmovie-maker-0.10.0-validation
```

La présentation sur GPU Intel, l’écoute sur sortie ALSA, le bureau réel
et la signature restent à vérifier. La [procédure de qualification
sur poste équipé](STABILISATION.md) détaille les prérequis de la version stable.
