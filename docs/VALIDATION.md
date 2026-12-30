# GenMovie Maker 0.12.0 · registre des essais

**30 décembre 2026** · Préversion de développement locale pour Ubuntu amd64.

La campagne logicielle vérifie le parcours de la [plage de travail](PLAGE.md),
de la saisie des bornes au contrôle de l’extrait encodé. Les mesures
physiques restent à recueillir sur le même poste. Les [résultats de la
0.11.1](VALIDATION-0.11.1.md) servent de comparaison. Le [plan de qualification
1.0](STABILISATION.md) distingue les travaux intégrés et les contrôles restants.

## Parcours vérifiés

- **382 tests Rust ordinaires** et **sept essais complémentaires**. Les
  quatre tests des contrats indépendants, 32 tests Python, Cargo fmt,
  Clippy avec avertissements refusés et les 1 164 messages anglais avec
  leurs paramètres ont été contrôlés.
- Le pilote QtTest utilise des événements de fenêtre pour les raccourcis,
  le clic, la saisie, le focus et le déplacement des deux poignées.
  Il tente une sortie avant l’entrée, corrige à une image, annule un
  déplacement puis vérifie la lecture en boucle et le retour. Le numéro
  de révision et l’état d’Annuler restent identiques. Une ancienne offre
  d’export avec une autre sortie est rejetée.
- Les cinq parcours du studio ont réussi à 680 × 450, 1 440 × 940 et
  1 540 × 980 à 100 %, à 1 366 × 768 à 125 % et à 1 100 × 700 à 150 %.
  Le même parcours en anglais à 680 × 450 inclut la recherche de
  mouvements. La saisie « zo » retrouve **Push in** depuis la correction
  du catalogue. Les autres contrôles vérifient les synonymes, les accents,
  l’ordre et la famille des résultats.
- Cinq parcours supplémentaires de plage en anglais couvrent 1 100 × 700
  à 100 et 125 %, 1 366 × 768 à 100 et 150 % ainsi que 1 536 × 864 à
  125 %, soit une surface de 1 920 × 1 080 pixels.
  Une passe complémentaire du même pilote a produit 33 captures de neuf
  configurations en français et en anglais, de 680 × 450 à 2 049 × 1 152
  pixels. Les dimensions ont été vérifiées et une sélection a été relue
  visuellement. Voir le [panneau en français](plage-0.12.png) et
  la [vue anglaise compacte](range-en-0.12.png).
- La lecture d’une image en fin de séquence garde la même surface pendant
  plusieurs tours. Les tests simulent une attente de deux secondes avant
  publication, une ancienne réponse, une expiration et un changement de
  session. À 30 000/1 001 i/s, ils contrôlent la phase après 100 000 tours
  par calcul ainsi que deux tours de PCM réellement produits en flux.
- Le PCM virtuel ALSA `null` a reproduit une lecture qui restait préparée
  après 1 920 trames envoyées pour un tampon de 3 840. Le test vérifie
  désormais le démarrage de la sortie après la dernière écriture. Le
  scénario Qt sans périphérique exerce le repli sur l’horloge vidéo.
- L’import, le déplacement d’un original, la reliaison du 513ᵉ média, le
  journal, la conversion sur copie de l’ancien projet, le presse-papiers
  des effets et les calques imbriqués ont été rejoués.

## Images et échantillons

Les **neuf films sans perte** représentent **1 521 images** et
**2 920 320 trames PCM stéréo**. Le vérificateur compare toutes les images
BGRA et le PCM16 avec le moteur, après décodage FFV1. Les 63 surfaces
exactes du moniteur Qt concordent avec leurs images de sortie, avant
guides, mise à l’échelle et présentation par le bureau. Pour les huit
films déjà présents en 0.11.1, toutes les empreintes des images et du
PCM sont restées identiques.

| Film | Images | Trames stéréo | Point contrôlé |
|---|---:|---:|---|
| Témoin | 200 | 384 000 | Révision figée, empreintes historiques |
| Raccord | 200 | 384 000 | Plans importés, coupe, titre et courbe |
| Mouvement | 200 | 384 000 | Transformations animées et mixage conservé |
| Extrait | 50 | 96 000 | Entrée 75 et dernière image 124, raccord à 100 |
| Superposition | 200 | 384 000 | Pistes liées, fondu et décalage de 240 trames |
| Portrait | 200 | 384 000 | Image verticale et même son que Superposition |
| Calques | 71 | 136 320 | Parent, forme et cache alpha |
| Séquence | 200 | 384 000 | Coupe et copie d’une séquence imbriquée |
| Bibliothèque | 200 | 384 000 | Trois mouvements, 18 effets, réouverture |

Le pilote efface les marques juste après confirmation de l’extrait.
La suite ordonnée des empreintes des 50 images décodées correspond aux
images 75 à 124 du film complet. Le PCM concorde avec les trames 144 000 à
239 999. Le moniteur fournit les positions 75, 76, 96, 99, 100, 101 et
124. Les trois positions également relevées sur **Mouvement** concordent.
Les tests négatifs décalent les bornes, changent le PCM ou une image du
raccord et vérifient le refus des preuves incohérentes.

À 30 000/1 001 i/s, deux sources compressées FFV1/FLAC de 64 × 36,
300 coupes et 20 titres couvrent dix minutes. Le témoin traite 17 983
images et 28 801 572 trames PCM après préroulage. Le contrôle des
120 couples flash et impulsion inclut le décalage voulu de la deuxième
piste. Les résultats caractérisent le calcul des dates dans le média.

## Réactivité et lecture

Les durées sont données en millisecondes. Les percentiles emploient le
rang supérieur. Les budgets du geste et de la recherche s’appliquent au
p95, respectivement 33 et 100 ms. La dernière colonne indique la valeur
du p95 pour la [version précédente](VALIDATION-0.11.1.md#latence-et-lecture).

| Mesure | N | p50 | p95 | p99 | Maximum | p95 en 0.11.1 |
|---|---:|---:|---:|---:|---:|---:|
| Geste Qt sur 2 000 plans | 100 | 5,698 | 6,454 | 9,116 | 11,427 | 6,425 |
| Proxy chaud, rush UHD | 100 | 63,701 | 69,504 | 70,621 | 73,000 | 67,651 |
| Original au relâchement | 5 | 220,586 | 292,740 | 292,740 | 292,740 | 290,268 |
| Écart son et image à cadence NTSC | 120 | 8,2708 | 16,6333 | 18,7625 | 18,8625 | 18,7625 |
| Écart absolu à la présentation Qt | 1 500 | 14,292 | 18,646 | 19,271 | 24,146 | 22,646 |

Les 100 gestes et les 100 recherches en proxy sont dans leur budget.
Les cinq retours à l’original coïncident en RVB avec la CLI. Les mesures
sur cinq cas décrivent ce petit échantillon. Après 50 images de chauffe,
les deux sources H.264/FLAC avec titre ont été lues pendant 60 secondes
en 1080p25. Les 1 500 images arrivent dans leur intervalle de 40 ms avec
l’horloge vidéo de secours.

Sur 30 cycles d’ouverture, le sixième et le dernier indiquent respectivement
242 812 et 240 712 Kio de mémoire résidente. Les deux relevés
comptent 16 descripteurs ouverts et 14 fils.

### Contrôle complémentaire de la recherche UHD

Un premier passage avant la correction de recherche bilingue avait donné
un p95 de 71,323 ms contre 67,651 ms lors de la campagne précédente.
Pour vérifier ce point sur la construction définitive, les deux pilotes
QtTest ont été exécutés successivement dans l’ordre 0.11.1, 0.12.0,
0.12.0, 0.11.1. La CLI de production de la 0.12.0 produit les mêmes
positions et vérifie le RVB de chaque retour à l’original. Chaque passage
utilise une source VFR UHD régénérée et un cache isolé. Les séries
regroupent 200 sauts et dix relâchements par version, en ms.

| Pilote | Proxy p50 | Proxy p95 | Proxy max | Original p50 |
|---|---:|---:|---:|---:|
| 0.11.1 | 64,007 | 70,263 | 76,983 | 220,404 |
| 0.12.0 | 63,626 | 69,869 | 75,505 | 220,954 |

Ces passages supplémentaires donnent un ordre de grandeur de la
variation sur ce poste. Deux séries par version ne suffisent pas
pour attribuer l’écart à une modification précise. Le tableau de
qualification conserve les valeurs de la campagne principale.

## Coût des traitements et de la livraison

Pour les [12 mouvements et 23 effets](EFFETS.md), les 175 comparaisons
entre traitement séquentiel et traitement par bandes concordent octet
pour octet. Chaque entrée est mesurée isolément, sur la même image 1080p
déjà décodée, en alternant l’ordre de cinq paires de passages. Le témoin
sans correction prend 0,930 ms en médiane. Les médianes par bandes vont
de 11,584 ms (Exposition) à 19,049 ms (Chute amortie).
Les titres, le décodage et la présentation ne sont pas inclus.

Les dix exports MP4 de huit secondes donnent chacun 200 images, 384 000
trames stéréo et 1 344 545 octets. L’empreinte commune est
`f58e9af0c19bd9ac5ff3a623859a7e7e463686fc425090ee4d26bffd33ae92e8`.
La médiane des dix passages est la moyenne des deux valeurs centrales.

| Mesure | Minimum | Médiane | Maximum |
|---|---:|---:|---:|
| Temps du processus en secondes | 3,470 | 3,517 | 3,558 |
| Débit de rendu en images/s | 56,261 | 56,912 | 57,675 |
| Pic de mémoire résidente en Mio | 353,523 | 366,303 | 390,859 |

## Poste et reproductibilité

| Élément | Configuration |
|---|---|
| Système | Ubuntu 26.04.1 LTS amd64, noyau 7.0.0-48-generic, Core i7-11800H, 8 cœurs, 16 fils logiques, gouverneur powersave |
| Construction | Rust et Cargo 1.99.0, édition 2024, CXX-Qt 0.10.0, Qt 6.10.2, Qt Linguist et qsb 6.11.2, FFmpeg et ffprobe 8.0.1 |
| Disque | Une cible Cargo temporaire en mémoire, quatre tâches de compilation au maximum, incrémental désactivé. Les temps d’écriture ne caractérisent pas un SSD. |
| Fenêtre | Qt Quick logiciel hors écran et composition CPU. Les mesures de présentation s’arrêtent au signal frameSwapped. |
| Audio | Stéréo 48 kHz, horloge vidéo sans sortie physique. ALSA virtuel pour le test de démarrage. |

La construction a abouti avec GNU ld.bfd, malgré l’avertissement de
CXX-Qt sur le choix de l’éditeur de liens. La régénération du shader avec
qsb 6.11.2 donne les mêmes octets que la ressource livrée. Son SHA-256
est `1a6060e6665dc9a022b7fced617082463a25b80c6e7e422e2ba199dc59407483`.

Les [relevés détaillés](MESURES-0.12.txt) regroupent empreintes, films,
durées, recherches et cycles. Pour reproduire la campagne depuis `app/`
avec le [SDK décrit dans le guide](../README.md), choisir un nom de
dossier neuf et conserver la même cible Cargo.

```sh
python3 -B ../outils/verifier.py
RUST_TEST_THREADS=3 python3 -B scripts/qualify.py --prepare mesures-012
python3 -B scripts/qualify.py --finish mesures-012
python3 -B scripts/qualify.py --software mesures-012
```

En cas d’interruption après le lot de tests, la commande `--resume`
contrôle les lots existants avant de poursuivre. Le pilote QtTest reste
séparé du studio de production. Les mesures de lecture et les dix exports
utilisent les exécutables de production.

Pour relire les preuves fournies dans l’espace de travail local, lancer
`python3 -B scripts/qualify.py --software dist/genmovie-maker-0.12.0-validation`.
Le bilan de livraison se trouve dans `dist/genmovie-maker-0.12.0-BILAN.txt`.
Le contrôle du paquet compare les exécutables à la campagne, vérifie les
sources extraites et simule les [sept mises à niveau](RECETTE-NATIVE.md#simuler-les-mises-à-niveau-debian)
dans des racines jetables.

## Limites de qualification

La recette intégrale refuse les seules traces logicielles. Son premier
relevé natif manquant est `cpu-1.json`. Il reste à réaliser sur le même
poste les cinq paires CPU et Intel avec son réel, la mesure physique
image et son, la vérification des couleurs, l’écoute des boucles et les
parcours GNOME, Orca et pavé tactile. La reprise sur volume d’essai,
l’installation réelle et la signature restent ouvertes. Voir la
[recette native](RECETTE-NATIVE.md) et les [critères de sortie](STABILISATION.md).
