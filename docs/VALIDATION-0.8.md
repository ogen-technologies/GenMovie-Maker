# GenMovie Maker 0.8.0 · registre des essais

**30 décembre 2026** · Préversion de développement locale pour Ubuntu amd64.
Le dossier `dist/genmovie-maker-0.8.0-validation` relie les traces brutes,
le code, le pilote QtTest et les deux exécutables de production par SHA-256.
L’archive de sources inclut la documentation et les captures. Les résultats
de la version précédente restent dans le [registre 0.7](VALIDATION-0.7.md).

## Conditions

| Élément | Configuration |
|---|---|
| Système | Ubuntu 26.04.1 LTS amd64, noyau 7.0.0-48-generic, Intel Core i7-11800H, 8 cœurs et 16 fils logiques, gouverneur powersave |
| Construction | Rust et Cargo 1.99.0, édition 2024, CXX-Qt 0.10.0, Qt 6.10.2, outils Qt Linguist 6.11.2, FFmpeg et ffprobe 8.0.1 |
| Stockage | 30 Gio de RAM visibles, cible Cargo partagée sur tmpfs, quatre tâches de compilation au maximum, incrémental désactivé. Les accès temporaires ne mesurent pas la latence d’un disque. |
| Image | Qt Quick logiciel hors écran et composition CPU. Les périphériques de rendu et la session graphique du bureau sont inaccessibles. |
| Son | PCM16 stéréo à 48 kHz, horloge de repli vidéo. Aucun périphérique physique dans `/dev/snd`. |

Le lien avec GNU ld.bfd aboutit malgré un avertissement de CXX-Qt sur le
choix de l’éditeur de liens. Les avertissements QML font échouer les essais
de la fenêtre. La livraison n’embarque ni les outils du SDK ni Qt Test.

## Reproduire les essais

Depuis `app/`, avec le SDK du [guide](../README.md) et les dépendances
Cargo en cache. Choisir un répertoire de mesures neuf. Le vérificateur de
référence se trouve dans le dossier d’intégration parent.

```sh
python3 -B ../outils/verifier.py
RUST_TEST_THREADS=3 python3 -B scripts/qualify.py --prepare mesures-08
python3 -B scripts/qualify.py --finish mesures-08
python3 -B scripts/qualify.py --software mesures-08
```

La première phase exécute les tests métier, les gestes Qt, les films et
le contrôle du glissement sur UHD. Elle restaure les binaires de production.
La seconde vérifie leurs empreintes et celles des premières mesures avant
la lecture et les exports. Le mode `--software` vérifie les résultats
conservés sans rejouer les essais.

## Contrôles fonctionnels

- Le vérificateur des documents et les quatre tests du contrat indépendant
  passent. Rustfmt et Clippy passent sur le workspace avec toutes les options.
- 279 tests Rust actifs passent, puis les cinq tests longs lancés explicitement.
  La suite comprend 30 000 images à cadence fractionnaire et 48 048 000 trames
  stéréo. Les dix tests Python vérifient les conditions de qualification.
- Les 890 messages anglais de Qt Linguist et leurs arguments concordent avec
  les sources. Certains diagnostics du moteur et du système peuvent encore
  s’afficher dans une autre langue que celle de l’interface.

### Fenêtre et navigation

QtTest injecte de vrais événements dans la fenêtre avec un profil isolé.
Chaque passage vérifie les commandes du bandeau et les huit zones de
redimensionnement. Le pilote réduit la fenêtre puis rétablit les panneaux,
redimensionne le chutier au clavier et contrôle la position du film. Au format
compact, il choisit la disposition au clavier. F11 et le bouton de retour
conservent la position.

Sur **Mouvement**, Ctrl+G rejoint l’image 42. La recherche « cre » retrouve
« Crêtes du soir ». Le menu Maj+F10 ne déplace pas la tête, Entrée sélectionne
le plan et une recherche sans résultat interdit l’insertion. Le test vérifie
aussi F6 dans les deux sens, la pause, F2, la confirmation avec un titre long,
l’annulation, les boutons de fenêtre et le double-clic dans le titre.

Un chemin occupé par un fichier provoque un refus de sauvegarde. La session
reste modifiée et la création du projet suivant est bloquée. Après une
sauvegarde valide, le pilote renomme le projet, choisit **Nouveau projet**
puis **Enregistrer** et relit le nom dans le manifeste. Le sélecteur natif
de dossier est remplacé par le chemin d’un dossier temporaire dans cet essai.

Un essai séparé avec le binaire de production tient le verrou d’une copie
de Séquence hors de l’application. À 1 070 × 650, le bandeau indique
« Lecture seule » et tronque le nom long, accessible au survol. L’import
et l’ajout de titre sont grisés. L’empreinte du manifeste est inchangée.

Les [captures du guide](../README.md) proviennent du programme. La
[planche du logo](logo-0.8.png) utilise QIcon avec le SVG du paquet aux
tailles 256, 128, 64, 48, 32, 24 et 16 pixels.

Les cinq passages de contrôle utilisent 1 440 × 940, 680 × 450 et
1 540 × 980 à 100 %, 1 366 × 768 à 125 % et 1 100 × 700 à 150 %.
Les manipulations vérifient également la tête de lecture, les variations
de cadrage, les compositions imbriquées et le déplacement d’un titre
avec transformation du parent. La trajectoire et les poignées de Bézier
sont manipulées lorsque le moniteur a la hauteur requise.

### Calcul CPU et décodage

L’essai de composition 1080p compare octet par octet 25 images de
**Superposition** après deux images de chauffe. Les cinq séries alternent
l’ordre des deux calculs. La référence flottante prend 43,301 ms en
médiane et 44,269 ms au 95ᵉ percentile. Pour le mélange normal par table,
ces valeurs sont de 6,489 et 6,745 ms. Cette mesure exclut le décodage
et la présentation Qt.

Après dix recherches dispersées, le retour arrière parcourt les images
109 à 90. Les deux méthodes produisent les mêmes pixels. Sur cinq passages,
vider la table à chaque retour donne 701,904 ms en médiane et 20 processus
pour 20 images. En conservant la fenêtre de décodage, la médiane vaut
38,695 ms avec un processus. Le [relevé détaillé](MESURES-0.8.txt)
contient les temps individuels, le test UHD du moteur et les cycles.

### Concordance des images et du son

Sept montages sont encodés en Matroska avec FFV1 et PCM sans perte.
L’outil de vérification contrôle toutes les images BGRA et les trames
stéréo. Les empreintes de sept images prélevées dans le moniteur Qt
de chaque film sont également comparées à un décodage FFmpeg indépendant
avec `framehash`. La comparaison précède les guides et la mise à l’échelle
de la fenêtre.

| Film | Images | Trames stéréo | Points contrôlés |
|---|---:|---:|---|
| Horizon | 200 | 384 000 | Coupe liée, annulation et instantané pris pour le rendu |
| Raccord | 200 | 384 000 | Mires locales, rognage, Bézier, réouverture et copie autonome |
| Mouvement | 200 | 384 000 | Position, taille, opacité, zoom et cadrage |
| Superposition | 200 | 384 000 | Pistes V2/A2, fondu et décalage audio de 240 trames |
| Portrait | 200 | 384 000 | Cadrage animé et changement de variante pendant l’export |
| Calques | 71 | 136 320 | Parent animé, forme, cache et changement de vitesse |
| Séquence | 200 | 384 000 | Instances, coupe à 80, gain, parent et transformations |
| **Total** | **1 271** | **2 440 320** | **49 images du moniteur identiques** |

Les sept enregistrements de `films.json` concordent aussi avec la 0.7.0,
empreintes vidéo, audio et positions du moniteur comprises. Le scénario
vérifie la reprise de la révision 9, le SRT à 25 i/s, le partage de l’index
entre le studio et la CLI et la migration d’une copie préservant les 200
plans de rendu de la source.

### Réactivité et endurance

Le geste de géométrie comporte cinq séries de vingt déplacements sur une
séquence de 2 000 plans. La recherche utilise une vidéo H.264 UHD à cadence
variable, avec un pas de 40 ou 80 ms, sur une séquence 1080p à 25 i/s.
Chaque série comporte vingt sauts alternés en proxy chaud et un retour
à l’original après relâchement. Les quantiles prennent le rang supérieur.
Le délai court de l’entrée Qt à `frameSwapped`. La dalle et le compositeur
GNOME sont hors mesure.

| Délai en ms | n | p50 | p95 | p99 | Maximum | Seuil p95 |
|---|---:|---:|---:|---:|---:|---:|
| Manipulation sur 2 000 plans | 100 | 5,776 | 6,441 | 9,183 | 9,324 | 33 |
| Recherche en proxy UHD | 100 | 77,232 | 90,427 | 96,751 | 98,146 | 100 |
| Retour à l’original vérifié en RVB | 5 | 543,104 | 561,963 | 561,963 | 561,963 | Aucun |

Aucun des 200 gestes avec seuil ne le dépasse. L’image exacte demande encore
environ une demi-seconde après relâchement. Sur les cinq retours à
l’original, le p95 correspond au plus lent des cinq.

Les 30 cycles d’ouverture gardent 16 descripteurs et 14 fils aux points
de mesure. La mémoire résidente varie de 222 472 à 229 020 Kio, avec
224 612 Kio au dernier passage. Le suivi des ressources graphiques lors
d’une perte de périphérique exige un pilote actif.

### Lecture et affichage

Deux sources H.264/FLAC en 1080p et un titre sont lus à 25 i/s pendant
60 s après 50 images de chauffe. Les 1 500 images arrivent dans leur
intervalle de 40 ms, au-dessus du seuil de 1 485. Aucune image absente,
anticipée ou tardive. La distance absolue au début de l’intervalle vaut
19,875 ms en médiane, 23,583 ms au p95, 24,563 ms au p99 et 28,479 ms
au maximum. Cette mesure utilise l’horloge de repli vidéo.

Les 21 captures de fenêtre ont les dimensions attendues, sans avertissement
QML. Les sept configurations comprennent les cinq du pilote de gestes
ainsi que 1 100 × 700 et 1 366 × 768 à 100 %. Les démos sont **Mouvement**
et **Portrait** en français et **Superposition** en anglais. La capture
française de Superposition à 1 440 × 940 est identique avec le pilote
de test et le binaire de production.

La première exécution de la seconde phase a reçu un signal d’arrêt pendant
les captures. Aucune trace partielle de cet essai n’est publiée. Le relevé
provient de la reprise complète de cette phase après contrôle des empreintes.

### Exports

Les dix exports successifs de **Mouvement** donnent chacun un fichier MP4
de 1 344 545 octets avec la même empreinte SHA-256. Le débit global sur
la série est de 13,429 images/s. Le contrôle par ffprobe retrouve 200
images H.264 en 1 920 × 1 080, deux canaux AAC à 48 kHz et huit secondes
pour les deux flux. Chaque MP4 temporaire est supprimé avant le suivant.

## Distribution et limites

Lancer depuis une copie de travail où les fichiers de livraison ne sont
pas déjà présents. Le paquet utilise les deux exécutables de production
associés au relevé. L’outil de mise à niveau demande également les paquets
0.4.0 et 0.7.0 avec leurs empreintes.

```sh
python3 -B scripts/package.py --proof mesures-08
python3 -B scripts/distribution.py
python3 -B scripts/check-release.py --test-source
python3 -B scripts/check-upgrade.py
(cd dist && sha256sum --check genmovie-maker-0.8.0-SHA256SUMS)
```

Le bilan séparé `dist/genmovie-maker-0.8.0-BILAN.txt` consigne les contrôles
effectués après création de l’archive. La préversion locale est non signée.
Le test de mise à niveau est une simulation dpkg en racine temporaire,
sans installation sur le poste.

Le contrôle `--software` réussit. La vérification complète s’arrête en
l’absence de la première mesure physique `cpu-1.json`. Le rendu accéléré,
la synchronisation ALSA sur matériel, le placement par le gestionnaire de
fenêtres Wayland et X11, la lecture par Orca et le dock restent à vérifier.
L’environnement de test interdit aussi la création d’une socket locale
pour un bureau virtuel. Voir les [critères de stabilisation](STABILISATION.md).
