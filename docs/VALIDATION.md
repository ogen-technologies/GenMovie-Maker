# GenMovie Maker 1.2.0 · registre des essais

**30 décembre 2026** · Ubuntu 26.04 amd64, version de développement.

La campagne logicielle de la 1.2.0 s’exécute hors écran. Le studio, le
moteur de rendu et le pilote de test ont chacun une empreinte propre.
Les [mesures de cette version](MESURES-1.2.0.txt) donnent les valeurs
détaillées. Les [résultats de la 0.12.0](VALIDATION-0.12.md) restent
disponibles pour comparaison.

## Ce qui a été vérifié

- Les **382 tests Rust ordinaires** et **sept essais complémentaires** ont
  réussi. Quatre essais des contrats de référence ont aussi été exécutés
  séparément dans le dossier de conception. Cette suite indépendante reste
  extérieure au dépôt du logiciel.
- La suite comprend le formatage, Clippy, le contrôle des 1 168
  messages anglais et de leurs paramètres ainsi que 34 tests Python.
- Les contrôles de version rapprochent les six composants du workspace,
  le verrou Cargo, Debian, AppStream et les guides d’installation en
  français et en anglais. Ils détectent un numéro obsolète dans le verrou,
  les métadonnées, les guides, les notes de version ou les commandes.
- Les deux exécutables répondent à `--version` sans affichage. Le pilote
  ouvre la fenêtre **À propos**, vérifie la version Qt de l’application et
  la licence, puis la ferme avec Échap. La position et le projet restent
  intacts. Le contrôle fait partie des six parcours complets du studio.
- Les essais de fenêtre couvrent 680 × 450, 1 440 × 940 et 1 540 × 980
  à 100 %, 1 366 × 768 à 125 % et 1 100 × 700 à 150 %. La fenêtre compacte
  est aussi testée en anglais. Cinq essais ciblés de plage complètent la
  couverture des échelles, dont une surface de 1 920 × 1 080 pixels.
- Le scénario vérifie l’import local, le retour d’un original déplacé,
  le 513ᵉ média, le journal, la conversion sur copie, le montage imbriqué,
  la recherche bilingue des modèles, l’édition des clés et l’export.
- Les contrôles matériels et la signature de publication restent ouverts.

## Rendu, son et compatibilité

Les **neuf films sans perte** représentent **1 521 images** et **2 920 320
trames stéréo**. Les images BGRA et le PCM16 décodés concordent avec les
résultats du moteur. Les 63 surfaces prélevées dans le moniteur Qt
correspondent à leurs images de sortie. Les empreintes des neuf films
et de leurs points de comparaison sont identiques à celles de la 0.12.0.

| Film | Images | Trames stéréo | Scénario |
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

Le [test de la plage de travail](PLAGE.md) compare également l’extrait à
la portion correspondante du film entier. Il vérifie le son à partir
de la trame 144 000 et les images 75 à 124 après effacement des marques
dans la fenêtre. Un test dédié sollicite le PCM virtuel ALSA `null`
pour une image de 1 920 trames, plus courte que le tampon audio.

Le témoin à 30 000/1 001 i/s lit deux sources FFV1/FLAC de 64 × 36, avec
300 coupes et 20 titres. Il couvre 17 983 images et 28 801 572 trames PCM
après préroulage. Les 120 couples flash et impulsion incluent le décalage
prévu sur la deuxième piste. Ce contrôle porte sur les dates dans le média.

## Mesures de réactivité

Les durées sont données en millisecondes. Les percentiles emploient le
rang supérieur. Le geste et le proxy sont évalués sur le p95, avec des
budgets respectifs de 33 et 100 ms.

| Mesure | N | p50 | p95 | p99 | Maximum |
|---|---:|---:|---:|---:|---:|
| Geste Qt sur 2 000 plans | 100 | 5,850 | 6,563 | 9,454 | 10,046 |
| Recherche en proxy UHD | 100 | 67,701 | 74,812 | 76,134 | 76,141 |
| Original au relâchement | 5 | 242,113 | 314,007 | 314,007 | 314,007 |
| Écart son et image à cadence NTSC | 120 | 8,2708 | 16,6333 | 18,7625 | 18,8625 |
| Écart absolu à la présentation Qt | 1 500 | 19,750 | 22,417 | 23,812 | 28,938 |

Dépassements individuels du budget — 0 sur 100 gestes et 0
sur 100 recherches. Les cinq retours au média original ont retrouvé les
pixels RVB de référence. Après 50 images de chauffe, les deux sources
H.264/FLAC avec titre ont été lues pendant 60 secondes en 1080p25.
**Les 1 500 images arrivent dans leur intervalle** avec l’horloge vidéo.

Au sixième et au dernier des 30 cycles d’ouverture, le processus utilise
respectivement 251 340 et 246 416 Kio de mémoire résidente. À la fin du
trentième cycle, il compte 16 descripteurs ouverts et 14 fils.

Pour les [12 mouvements et 23 effets](EFFETS.md), les 175 comparaisons de
pixels entre calcul séquentiel et calcul par bandes sont identiques.
Le témoin sans traitement coûte 1,011 ms en médiane. Les médianes par bandes
vont de 11,760 à 22,519 ms par traitement isolé sur une image 1080p déjà décodée.
Ces temps excluent le décodage, les titres, le son et la présentation.

Les dix MP4 de huit secondes ont été redécodés. Les dix fichiers sont
identiques et pèsent chacun 1 344 545 octets. La médiane des temps de processus
est de 3,712 s. Leur empreinte SHA-256 commune est
`f58e9af0c19bd9ac5ff3a623859a7e7e463686fc425090ee4d26bffd33ae92e8`.

## Reproduire les essais du dépôt

Depuis la racine du dépôt avec les [outils de construction](../CONTRIBUTING.md),
utilisez un dossier de mesures neuf et une seule cible Cargo.

```sh
python3 -B scripts/release_info.py
RUST_TEST_THREADS=3 python3 -B scripts/qualify.py --prepare mesures-1.2.0
python3 -B scripts/qualify.py --finish mesures-1.2.0
python3 -B scripts/qualify.py --software mesures-1.2.0
```

En cas d’interruption après le lot de tests, `--resume` contrôle les lots
existants avant de poursuivre. La lecture et les dix exports utilisent
les exécutables de production. Le pilote QtTest reste hors du paquet.

| Élément | Poste d’essai |
|---|---|
| Système | Ubuntu 26.04.1 LTS amd64, noyau 7.0.0-48-generic, Core i7-11800H, 8 cœurs, 16 fils logiques, gouverneur powersave |
| Construction | Rust et Cargo 1.99.0, édition 2024, CXX-Qt 0.10.0, Qt 6.10.2, Qt Linguist et qsb 6.11.2, FFmpeg et ffprobe 8.0.1 |
| Stockage | Une cible Cargo temporaire en mémoire, quatre tâches de compilation au maximum, incrémental désactivé. Les écritures ne mesurent pas la vitesse d’un SSD. |
| Fenêtre | Qt Quick logiciel hors écran et composition CPU. Les mesures de présentation s’arrêtent au signal frameSwapped. |
| Audio | Stéréo 48 kHz, horloge vidéo sans sortie physique. ALSA virtuel pour le test de démarrage. |

La construction a abouti avec GNU ld.bfd malgré l’avertissement de CXX-Qt
sur le choix de l’éditeur de liens. La régénération du shader avec
qsb 6.11.2 donne les mêmes octets que la ressource livrée.

## Paquet et limites

Le contrôle du paquet extrait compare les exécutables, les guides, les
captures et les exemples avec les fichiers vérifiés. APT a résolu les
dépendances du paquet et celles du guide de compilation en simulation.
Les copies locales de Bibliothèque et Séquence sont ouvertes avec le
moteur du paquet et réenregistrées au schéma 7. Leurs plans de rendu aux
images 0 et 50 concordent avant et après la copie. Les manifestes initiaux
restent intacts. Les sources sont extraites puis testées hors ligne.
Les [huit mises à niveau simulées](RECETTE-NATIVE.md#simuler-les-mises-à-niveau-debian)
se font dans des racines jetables. Les relevés et le bilan propres à la
construction locale sont conservés dans `dist/`, hors du dépôt Git.

La qualification native attend le premier relevé `cpu-1.json`, puis les
autres passages CPU et GPU Intel avec sortie ALSA réelle, les mesures
physiques des couleurs et du décalage audio, les parcours GNOME, Orca et
pavé tactile, ainsi que l’installation et la reprise sur volume d’essai.
Voir la [procédure](RECETTE-NATIVE.md) et les [critères de sortie](STABILISATION.md).
