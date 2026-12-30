# GenMovie Maker 0.11.1 · registre des essais

**30 décembre 2026** · Préversion de développement locale pour Ubuntu amd64.

La [référence précédente](VALIDATION-0.11.md) permet de comparer les
mêmes scénarios. Le [guide des effets](EFFETS.md) donne les mesures par
entrée de la bibliothèque. La [procédure native](RECETTE-NATIVE.md)
distingue les acquisitions sur le poste et les contrôles hors écran.
L’[essai croisé](#comparaison-complémentaire-des-recherches-uhd) sépare
l’effet des modifications du pilote de celui des modifications du studio.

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
RUST_TEST_THREADS=3 python3 -B scripts/qualify.py --prepare mesures-0111
python3 -B scripts/qualify.py --finish mesures-0111
python3 -B scripts/qualify.py --software mesures-0111
```

Après une interruption de la préparation, `--resume mesures-0111` vérifie les
lots complets et relance les suivants. Un changement du code, du système,
des exécutables ou des traces enlève la possibilité de les réutiliser.
Après la préparation, le studio de production remplace le pilote de test.
La lecture et l’export s’exécutent sur les binaires distribués.

La ressource de mélange a été régénérée dans un répertoire temporaire
avec Qt Shader Tools 6.11.2. La comparaison binaire correspond au fichier
livré. SHA-256 `1a6060e6665dc9a022b7fced617082463a25b80c6e7e422e2ba199dc59407483`.

## Régressions vérifiées

- Les **373 tests Rust ordinaires** réussissent. Les **sept essais
  complémentaires** couvrent notamment lecture, recherche, calcul sur
  plusieurs fils et marqueurs audiovisuels. Les 32 tests Python exercent la
  validation des traces, l’interruption de la publication, la reprise et
  le rejet des dossiers incohérents. Cargo fmt, Clippy, le catalogue de
  1 120 messages anglais et les arguments de traduction ont été contrôlés.
- Une lecture continue de 216 positions sur une source VFR H.264
  de 160 × 90 avec images B sert de référence. Les 120 déplacements
  dans le proxy, chauffe incluse, donnent les mêmes pixels que sa lecture
  en continu. Les cinq relâchements retrouvent les pixels de l’original
  et libèrent le lecteur de proxy en réserve. Les essais NTSC comparent
  également les recherches à la suite des horodatages décodés avec et
  sans index, à origine nulle et décalée de 680 ms.
- Pour chaque demande mesurée, le pilote rapproche le numéro de requête
  et l’image des cinq durées internes. Les doubles relevés, les absences,
  les positions erronées et les durées incohérentes sont refusés.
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
Pour les trois insertions qui proposent un format, le scénario attend
l’ouverture du dialogue et vérifie son action de confirmation. Une autre
page ou une attente de plus de cinq secondes fait échouer le contrôle.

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
pour octet. La référence sans correction prend 1,050 ms en médiane.
Les mesures par bandes vont de 11,605 à 23,108 ms selon l’entrée. Le
rapport médian des temps séquentiels aux temps par bandes est de 6,89
sur les 35 entrées. Ces résultats portent sur un seul traitement à la
fois, hors décodeurs, encodeurs, présentation et son.

## Latence et lecture

Les centiles utilisent le rang entier supérieur. Les durées sont en
millisecondes. Les seuils de 33 ms pour le geste et de 100 ms pour le
proxy s’appliquent au p95.

| Mesure | N | Médiane | p95 | p99 | Maximum | Hors budget |
|---|---:|---:|---:|---:|---:|---:|
| Geste Qt sur 2 000 plans | 100 | 5,666 | 6,425 | 11,146 | 11,274 | 0 |
| Recherche dans le proxy UHD | 100 | 63,419 | 67,651 | 68,276 | 68,441 | 0 |
| Original au relâchement | 5 | 225,171 | 290,268 | 290,268 | 290,268 | — |
| Écart son et image à cadence NTSC | 120 | 8,2708 | 16,6333 | 18,7625 | 18,8625 | — |
| Écart absolu à la présentation Qt | 1 500 | 18,812 | 22,646 | 22,979 | 23,750 | 0 |

Une première tentative de lecture a échoué au contrôle de monotonie.
Sur trois reproductions courtes, les requêtes 1 et 2 présentaient toutes
deux l’image 0 après le départ de l’horloge. Le scénario corrigé attend
l’échange de la première image fixe avant de commander la lecture. Les
trois essais de deux secondes corrigés présentent chacun 50 images sur
50 dans leur intervalle après la chauffe. La deuxième tentative a réussi la
lecture et les dix exports. La vérification des empreintes a ensuite
refusé la CLI instrumentée des gestes. La construction du pilote a été
isolée. Pendant les essais suivants, le contrôle d’insertion au
chutier a aussi révélé une attente de dialogue trop courte. Les résultats
publiés ici proviennent de la campagne complète relancée avec les trois
correctifs et la même CLI de production pour toutes les étapes.

Après 50 images de chauffe, le studio lit les deux sources H.264/FLAC
et le titre en 1080p25 pendant 60 secondes. L’horloge active est celle de
la vidéo. **Les 1 500 images sont présentées dans leur intervalle de 40 ms.**

Pour la recherche, les pixels RVB au relâchement coïncident cinq fois
sur cinq avec l’original rendu par la CLI de la 0.11.1. Le microtest
indépendant du moteur donne un p95 de 61,628 ms en proxy chaud.
La fenêtre est mesurée séparément. Voici le détail de ses 100 requêtes
en proxy, depuis le geste jusqu’au signal `frameSwapped`.

| Phase du geste | Médiane en ms | p95 en ms |
|---|---:|---:|
| Attente dans la file | 0,040 | 0,102 |
| Lecture des images | 52,132 | 56,317 |
| Autres opérations de rendu | 2,762 | 3,540 |
| Attente de l’interface | 0,089 | 0,165 |
| Publication | 0,435 | 0,562 |
| Avant soumission et après publication | 7,772 | 8,123 |

Chaque ligne est calculée par position. Les centiles des phases ne
s’additionnent pas. La lecture inclut le repositionnement et la récupération
des pixels. Le reste du rendu inclut notamment la composition et le titre.

Sur 30 cycles d’ouverture et de fermeture, du sixième au dernier cycle,
le processus compte 16 descripteurs et 14 fils. La mémoire résidente varie
de 242 144 à 247 436 Kio et termine à 242 812 Kio.

### Comparaison complémentaire des recherches UHD

Sur le même processeur, le même montage 1080p25 avec titre reçoit une
source H.264 de 3 840 × 2 160 à cadence variable, au pas de 40 ou 80 ms.
Chaque série comprend cinq gestes avec quatre positions de chauffe et
vingt positions mesurées par geste. Les cent positions mesurées sont
distinctes. La CLI 0.11.0 crée le témoin et vérifie au relâchement les
images RVB 141, 68, 138, 61 et 135. Les [traces par position](COMPARAISON-UHD-0.11.1.txt)
incluent l’empreinte des pilotes et les maxima mémoire relevés.

Le pilote historique réinterrogeait périodiquement la fenêtre. La nouvelle
attente laisse la boucle Qt traiter les événements et se termine au signal
`frameSwapped`. Sur le même moteur 0.11.0, les séries H1 et Q1 donnent
respectivement **96,224 et 80,126 ms** au p95. Ces deux passages isolés
décrivent la sensibilité de la mesure. Ils sont exclus du calcul du gain.

La première comparaison alterne I1, W1, W2, I2. Le témoin I utilise la
nouvelle attente et la mesure des phases. W avertit en plus l’interface
dès qu’une image demandée est prête. L’attente médiane de l’interface
passe de 11,498 à 0,084 ms et le délai médian du geste de 78,788 à
69,696 ms. Le p95 bouge peu, de 80,230 à 80,034 ms.

La seconde comparaison alterne I5, R1, R2, I6. R inclut la notification,
la sonde réduite du proxy, la recherche adaptée aux originaux éligibles
et la libération du lecteur en réserve au changement de qualité. Chaque
colonne réunit deux séries, soit 200 positions et dix retours.

| Mesure en ms | Témoin I | 0.11.1 R |
|---|---:|---:|
| Geste en proxy, médiane | 78,960 | 66,843 |
| Geste en proxy, p95 | 80,604 | 73,809 |
| Geste en proxy, p99 | 83,948 | 78,205 |
| Geste en proxy, maximum | 94,844 | 84,000 |
| Attente de l’interface en proxy, médiane | 12,357 | 0,085 |
| Retour à l’original, médiane | 515,020 | 238,538 |
| Retour à l’original, maximum | 559,477 | 308,461 |

Les vingt images originales contrôlées dans cette comparaison sont
identiques à la référence. Le budget de 100 ms concerne le glissement.
Le retour en pleine qualité reste perceptible. Les dix retours par variante
sont insuffisants pour caractériser les cas extrêmes sur des rushes longs.

Pendant le décodage des cinq positions originales, la somme instantanée
des mémoires résidentes du studio et de ses enfants directs atteint
761,3 Mio sur I et 598,0 Mio sur R. Une version intermédiaire F qui
conservait le lecteur en réserve atteignait 832,7 Mio. La mesure lit
`VmRSS` environ toutes les 25 ms. Elle peut compter plusieurs fois les
pages partagées et manquer des pics brefs. Ces valeurs concernent ces
positions et cette machine.

Un dernier essai reprend le pilote exact de la campagne après la
correction du démarrage de la lecture. Cette correction ne concerne
que le scénario de lecture continue. L’ordre I7, Z1, Z2, I8 compare à
nouveau le témoin et la 0.11.1. La CLI du témoin contrôle les vingt
retours à l’original.

| Mesure en ms | Témoin I7 + I8 | Pilote final Z1 + Z2 |
|---|---:|---:|
| Geste en proxy, médiane | 78,301 | 64,210 |
| Geste en proxy, p95 | 79,830 | 70,460 |
| Geste en proxy, p99 | 80,200 | 73,161 |
| Geste en proxy, maximum | 82,174 | 73,621 |
| Attente de l’interface en proxy, médiane | 10,314 | 0,086 |
| Retour à l’original, médiane | 484,583 | 222,187 |
| Retour à l’original, maximum | 528,463 | 319,617 |

La somme des mémoires résidentes échantillonnées sur les mêmes positions
atteint 775,7 Mio sur le témoin et 604,4 Mio sur le pilote final.
Les valeurs de cette répétition sont conservées séparément des mesures
de qualification. Cette dernière utilise la CLI de la 0.11.1 pour toutes
les vérifications de pixels.

## Exports MP4

Les dix rendus successifs de **Mouvement** donnent chacun un fichier de
1 344 545 octets avec la même empreinte SHA-256. Le redécodage confirme
200 images H.264 à 1 920 × 1 080 et une piste AAC stéréo à 48 kHz. Les deux
pistes durent huit secondes. Le moteur fournit 384 000 trames PCM par film.

| Mesure sur les dix exports | Minimum | Médiane | Maximum |
|---|---:|---:|---:|
| Durée du processus en secondes | 3,440 | 3,493 | 3,523 |
| Débit du moteur en images par seconde | 56,818 | 57,308 | 58,202 |
| Pic de mémoire résidente observé en Mio | 353,555 | 365,721 | 376,645 |

La médiane des dix exports est la moyenne des deux valeurs centrales.
La durée externe inclut le lancement de la commande. Le débit utilise le
temps du moteur. L’échantillonnage de la mémoire à intervalles de 100 ms
et à la dernière image peut manquer des pics brefs.

## Contrôle de la préversion

Les quatre tests des contrats indépendants ont réussi. Les 21 captures
automatiques couvrent Mouvement et Portrait en français et Superposition
en anglais, sur sept configurations chacune. À 1 440 × 940, la capture
française de Superposition est identique à [l’illustration du guide](studio-0.10.png).

Les [relevés détaillés](MESURES-0.11.1.txt) incluent les empreintes des
deux exécutables, du pilote QtTest, du code et des sept traces. Le dossier
local `dist/genmovie-maker-0.11.1-validation` conserve le pilote à part du
paquet. Pour contrôler le dossier ou reproduire la construction dans une
copie de travail sans livraison préexistante, utiliser les mêmes binaires
que lors des essais.

```sh
python3 -B scripts/qualify.py --software dist/genmovie-maker-0.11.1-validation
python3 -B scripts/package.py --proof dist/genmovie-maker-0.11.1-validation
python3 -B scripts/distribution.py
python3 -B scripts/check-release.py --test-source
python3 -B scripts/check-upgrade.py
```

Le dernier contrôle utilise six paquets antérieurs et leurs empreintes
pour simuler des mises à niveau dans des racines temporaires. Les trajets
depuis la 0.10.0 et la 0.11.0 contrôlent 30 plans de rendu de Bibliothèque.
Depuis la 0.11.0, les deux CLI comparent aussi le RVB de six images.
La simulation lit les projets des paquets extraits et préserve toute
copie de travail de la démo. Le bilan de distribution est conservé
séparément dans `dist/genmovie-maker-0.11.1-BILAN.txt`.

La vérification complète refuse le dossier logiciel seul dès le relevé
`cpu-1.json` absent. Cette session n’expose ni `/dev/dri` ni `/dev/snd`.
La [recette sur le même poste Ubuntu](RECETTE-NATIVE.md) reste nécessaire
pour le GPU Intel, la sortie ALSA, la présentation réelle et le bureau
GNOME. Restent aussi à exercer la perte du contexte graphique, les
interruptions sur un volume de test et l’installation réelle. La 0.11.1
est une préversion locale non signée. Le candidat 1.0 devra repasser
l’ensemble des contrôles sur ses propres exécutables.
