# GenMovie Maker 0.2.0 • registre des essais

**29 décembre 2026.** Dossier sans historique Git exploitable. Le verrou
Cargo fixe les versions. [Mesures brutes et empreintes de la 0.2](MESURES-0.2.txt),
[profil média et procédure détaillée](MEDIA.md), [capture native](mouvement.png).

Le parcours **deux plans → raccord → deux clés → courbe → sauvegarde → rendu**
est opérationnel en logiciel. M0, M1 et la référence CPU de M2 sont vérifiés.
Les lots M3 à M5 ont des fonctions utilisables et des points ouverts ci-dessous.

## Poste et méthode

| Élément | Valeur observée |
|---|---|
| OS | Ubuntu 26.04.1 LTS amd64, noyau 7.0.0-48-generic |
| Processeur | Intel Core i7-11800H, 8 cœurs, 16 fils logiques, gouverneur powersave |
| Mémoire et stockage | 30 Gio visibles, espace de travail sur volume local, jeux temporaires sur tmpfs |
| Graphique | Intel UHD et NVIDIA RTX 3050 Ti mobile détectés. Accès direct aux périphériques indisponible. Pilotes, temps écran et mémoire GPU non mesurés |
| Pile | Rust et Cargo 1.99.0, CXX-Qt 0.10.0, Qt 6.10.2, FFmpeg et ffprobe 8.0.1 |
| Interface | Qt Quick hors écran, backend logiciel. Composition CPU à pleine définition pour les références |
| Audio | Stéréo 48 kHz PCM16. Calcul et reprise sans périphérique testés. Pas de périphérique ALSA physique accessible, quantum matériel inconnu |

La construction est locale, sans téléchargement ni installation. Qt et Rust
sont issus d’un SDK de développement disponible hors PATH. Les dépendances
Cargo ont été lues dans des caches locaux. Un avertissement du générateur
CXX-Qt concerne l’absence de mold, lld ou gold. L’édition de liens et les
exécutions ont abouti avec la chaîne disponible.

## Reproduction depuis app/

```sh
python3 ../outils/verifier.py
cargo fmt --all -- --check
cargo clippy --locked --offline --workspace --all-targets --all-features -- -D warnings
cargo test --locked --offline --workspace
cargo test --locked --offline -p gm-media --lib -- --ignored --test-threads=1
cargo test --release --locked --offline -p gm-media --test scrub -- --ignored --nocapture
python3 scripts/check-native.py
python3 scripts/release.py
python3 scripts/check-window.py "$(mktemp -d)"
python3 scripts/package.py
```

`python3 scripts/validate.py` automatise du formatage aux captures avec une
seule cible Cargo. Le scénario temporaire de `check-native.py` exige les
outils et le cas d’entrée du dossier parent. Il reconstruit le bureau avec
la fonctionnalité `native-validation` et Qt Test. Les options `--gestures-only`
et `--pixels-only` permettent de rejouer séparément les deux parcours.
La compilation de livraison suivante
exclut ce pilote. Les tests ordinaires du domaine fonctionnent sans Qt, sans
média ni affichage. Les essais longs sont déclenchés séparément.

## Résultats fonctionnels

| Profil et scénario | Résultat observé |
|---|---|
| Contrats externes | Quatre tests de référence, charte QML et cohérence des fichiers fournis |
| Tests Cargo ordinaires | 105 réussites. 36 domaine, 21 stockage, 1 interruption réelle, 11 composition CPU, 20 média, 13 application et 3 CLI |
| Essais média explicites | Raccord 1080p25, comparaison lecture arrière, 30 000 images à cadence fractionnaire et recherche UHD VFR effectués séparément |
| Sauvegarde | Écrivain concurrent en lecture seule, journal tronqué ou endommagé, refus de révision divergente, ancienne version récupérable et contrôle du dossier portable |
| Arrêt forcé | Le processus enfant détient le verrou, journalise la coupe à 80 et Y = 612 à 50. SIGKILL, reprise de la révision 2 puis sauvegarde et nouvelle ouverture. Le manifeste ne change pas avant la sauvegarde |
| File d’écriture | Saturation, ordre, vidange à la fermeture, sauvegarde barrière et reprise après erreur testés |
| Fichier déplacé | Une mire portrait MP4 AVC à PTS variables avec audio AAC est déplacée. L’ancien lien échoue et un autre contenu est refusé. Après reconnexion et coupe à 120, les pixels et le son à 123 sont retrouvés. Annuler préserve le fichier |
| Défaillances | Média absent, export interrompu, sortie occupée, quota de cache, glyphe indisponible dans une composition imbriquée et ancien résultat de recherche refusés |
| Durée longue | 30 000 images à 30 000/1 001, 48 048 000 trames stéréo, 300 coupes et 20 titres, 80 × 46, 1 001 s de séquence. Égalité après redécodage. La grille de durée est qualifiée indépendamment de la charge UHD |

### Parité Qt et export

Le scénario utilise le vrai moteur CXX-Qt, le contrôleur Rust et FFmpeg.
Il pilote les intentions de la fenêtre. Il ne reproduit pas toutes les
interactions physiques du clavier ni les sélecteurs natifs. Le hachage porte sur
la QImage programme fournie à Qt, avant les guides, l’échelle de l’écran
et sa gestion des couleurs. Le fichier MKV est redécodé et comparé aux
résultats du moteur indépendant de la fenêtre.

- **Horizon.** À 25, 50 et 75, Y vaut respectivement 810, 567 et 324 px.
  Les images 99 et 100 correspondent à A99 et B10. La première trame audio
  de B dans le montage est 192 000, issue de sa trame 19 200. Une modification
  du titre pendant l’export ne change pas la révision rendue.
- **Raccord construit dans Qt.** Import des deux mires locales, rognages et
  déplacement de B, ajout du titre, création des clés 25 et 75, modification
  des poignées de Bézier, sauvegarde, réouverture, export des images 0 à 199
  et copie autonome. La comparaison finale relit cette copie. Les mires de
  passation sont silencieuses. La phase audio est contrôlée séparément sur une
  source avec impulsion dans les tests média.
- **Mouvement.** Les sept courbes atteignent les valeurs prévues aux images
  25, 50 et 75. Le pilote vérifie également les contours, les points de la
  trajectoire, l’insertion sans saut, l’inversion, la duplication et le retrait
  ciblé de plusieurs clés. La somme PCM de tout le film est identique à celle
  de la version 0.1 d’Horizon. Les empreintes BGRA et PCM historiques d’Horizon
  sont des assertions du script de recette.
- **Résultat.** Pour chacun des trois montages, les sept surfaces 0, 25, 50,
  75, 99, 100 et 199 coïncident octet pour octet après redécodage FFV1.
  La vérification complète retrouve les 200 surfaces BGRA et 384 000 trames
  stéréo PCM de chaque fichier, sans donnée supplémentaire.

Le pilote contrôle aussi le moniteur source indépendant, la plage 10 à 19
incluse, l’écrasement et le décalage annulables, le proxy puis son retrait,
la propagation d’une clé entre deux instances décalées, leur indépendance,
le SRT, les effets, l’aller-retour paysage/portrait et le rétablissement du
lien sur un fichier manquant. Une configuration ALSA de test sans sortie
provoque volontairement le diagnostic « Unknown PCM default ». La boucle
avance au-delà du raccord, puis revient au point de départ.

### Migration et gestes

La CLI 0.2 et le binaire 0.1 ont émis des plans JSON identiques pour les
200 images d’Horizon. Le cas `store/tests/horizon-v1.json` provient de la
commande `init` de la version 0.1. Le pilote ouvre un dossier contenant ce seul
manifeste, enregistre la copie, vérifie le schéma 2, compare les 200 plans
et contrôle que la source contient toujours ce seul fichier inchangé.
Le test de reprise couvre aussi le manifeste précédent, un point de reprise,
une clé négative dans une définition, une entrée interrompue et des fichiers
originaux conservés. Une lecture incompatible reste protégée.

Le pilote Qt Test envoie des événements de souris et de clavier au
QQuickWindow de l’application compilée. Il vérifie la prévisualisation
XY, l’abandon par Échap, Maj pour le verrouillage d’axe, le redimensionnement
du titre, le déplacement et le zoom du plan, Ctrl+Z, G, U et deux appuis sur
Suppr après une sélection de clés. Les contrôles portent sur les révisions,
les valeurs et la sélection. À partir de 700 pixels logiques de hauteur, il
déplace aussi une clé et une tangente dans le graphe et change d’échelle.
Les cinq fenêtres testées ont pour dimensions 680 × 450, 1 440 × 940,
1 540 × 980 à 100 %, 1 366 × 768 à 125 % et 1 100 × 700 à 150 %.

Les tests du pont Rust contrôlent la projection des clés cachées dans une
instance rognée, les collisions, un changement de sélection en cours de
geste, l’édition atomique de deux axes, les identifiants après une coupe et
la suppression de la cible après annulation. Aucun changement de révision
entre le premier appui et le relâchement valide.

### Ressources et réactivité

Sur 30 cycles successifs, le même processus ouvre le montage autonome, attend
un vrai décodage, passe à un projet neuf puis attend sa première image.
Après fermeture du projet, 16 descripteurs et 13 fils sont observés à chacun
des 30 points. RSS de 174 940 à 176 304 Kio, médiane 176 240, p95 176 304,
p99 176 304, dernier point 176 264 Kio. Les centiles suivent le rang supérieur.
Ce contrôle ne mesure pas les ressources d’un pilote GPU.

**Zoom avec modèle simulé.** `python3 -B desktop/validation/zoom.py` requiert
PyQt6 et QtTest. Qt 6.10.2, logiciel, disposition Essentiel 1 100 × 700,
2 000 plans de 25 images avec audio, sans miniatures, 1 335 visibles après
zoom ×1,5. Cinq paires de processus frais en alternant l’ordre. Le chronomètre
monotone s’arrête au retour de processEvents. La sélection est vérifiée au raccord.

| Variante | Chargement en ms | Zoom en ms | RSS maximum par processus en Kio |
|---|---|---|---|
| Délégués détaillés | 373,76 / 387,73 / 358,15 / 358,67 / 360,79 | 482,09 / 466,27 / 460,61 / 466,89 / 471,51 | 306580 / 306172 / 305860 / 306040 / 306156 |
| Plans étroits regroupés | 4,33 / 4,36 / 4,50 / 4,97 / 18,22 | 11,76 / 11,73 / 11,46 / 11,63 / 16,36 | 117448 / 117520 / 117524 / 117448 / 118548 |

Le temps médian de zoom passe de 466,89 à 11,73 ms. Les p95, p99 et maxima
sont 482,09 et 16,36 ms sur cinq passages. Aucun des cinq zooms groupés ne
dépasse 33 ms dans cette série. Un essai pendant les travaux en parallèle
a donné 23,60 ms de médiane et un maximum de 44,60 ms. Les résultats
dépendent de la charge du poste.

**Geste dans la fenêtre native avec 2 000 plans.** À 1 100 × 700 en
logiciel, le projet du test contient 2 000 poses V1 liées et les sept courbes
de Mouvement. Le titre est glissé à la souris à l’image 50. Chaque passe
abandonne le geste par Échap et vérifie que la révision reste nulle.
Le chronomètre part avant l’événement Qt Test et s’arrête au premier
`frameSwapped` de la fenêtre hors écran. Les déplacements changent les
valeurs projetées. Chaque série exclut ses quatre premiers déplacements de
chauffe et conserve les vingt suivants, cinq fois.

Sur ces 100 gestes, p50 6,121 ms, p95 6,372 ms, p99 6,751 ms et maximum
6,830 ms. Aucun dépassement du seuil de 33 ms. La mesure porte sur le
retour géométrique de Qt. La vidéo est calculée en parallèle. Le délai
physique du pointeur à l’écran et le temps jusqu’à l’image exacte restent
à mesurer sur matériel.

**Recherche UHD sur mire VFR.** Vidéo H.264 de six secondes en 3 840 × 2 160
à PTS variables, sortie 1 920 × 1 080 à 25 i/s. Les deux variantes utilisent
le même MOV vidéo seule, cinq lecteurs neufs chacune en ordre alterné et les
mêmes paires de positions. Le contrôle de fraîcheur est inclus. Les cinq
premiers accès à l’image 75 sont isolés. Les 105 blocs BGRA par variante
coïncident à l’octet près, par empreinte calculée hors chronométrage.
L’original est chronométré à part sur la première paire de chaque passe.
Le temps mesure l’obtention des pixels en mémoire et inclut le plan de rendu.
Le cache système peut être chaud.

| Chemin, lecture chaude | N | Médiane | p95 | p99 | Maximum | Au-delà de 100 ms |
|---|---:|---:|---:|---:|---:|---:|
| Même proxy, recherche classique | 100 | 73,52 ms | 88,36 ms | 90,69 ms | 91,03 ms | 0 |
| Proxy contrôlé, recherche rapprochée | 100 | 51,43 ms | 57,61 ms | 60,44 ms | 63,71 ms | 0 |
| Original | 10 | 117,07 ms | 169,22 ms | 169,22 ms | 169,22 ms | 5 |

Aucun refus. Les cinq premiers accès au proxy optimisé vont de 84,37 à
90,71 ms. Un premier comparatif de cinq paires a donné 94,54 ms contre
66,87 ms au p95, avec respectivement deux et zéro dépassements. Un diagnostic
antérieur au correctif, à charge différente, avait mesuré 158,82 ms au p95
et 73 dépassements. Les séries sont dans le relevé brut. Le gain est évalué
sur les paires alternées. Les résultats restent propres à cette mire et à ce
poste. La fenêtre réserve le proxy à la lecture. Une recherche à l’arrêt et
l’export utilisent l’original.

Les [mesures 0.1](MESURES.txt) et la [capture 0.1](apercu.png) sont conservées
pour comparaison historique.

### Affichage et diffusion

Sept captures sans erreur QML sur fenêtres logiques 680 × 450, 1 100 × 700, 1 366 × 768,
1 440 × 940 et 1 540 × 980 à 100 %, 1 366 × 768 à 125 % et 1 100 × 700
à 150 %. Les deux dernières produisent 1 708 × 960 et 1 650 × 1 050 pixels.
L’inspection visuelle couvre le grand format et la fenêtre 680 × 450.
Le script vérifie les dimensions et les diagnostics pour les sept variantes.

Le fichier `Mouvement.mp4` contient 200 images H.264 1 920 × 1 080 Rec.709
à 25 i/s et une piste AAC stéréo 48 kHz. Les deux flux durent 8 s.
FFprobe indique 1 344 545 octets. GStreamer a lu les deux pistes
jusqu’à la fin. Un premier lancement a dépassé le délai de réponse du
processus média sans publier de fichier. La cause n’a pas été établie.
Le lancement suivant a réussi en 10,24 s avec un RSS maximal de
361 480 Kio selon GNU time. Deux nouveaux calculs de 10,34 s et 10,19 s
ont produit des fichiers identiques octet pour octet au MP4 livré.

La sortie historique `Horizon.mp4` présente deux flux de 8 s, 200 images H.264
1 920 × 1 080 à 25 i/s Rec.709 et AAC stéréo 48 kHz. Un passage logiciel
a pris 1,36 s selon le temps monotone du moteur. GNU time indique un RSS
maximum de 397 276 Kio. Ce relevé unique ne donne pas une garantie de débit.
GStreamer a lu les deux pistes du MP4 et du MKV jusqu’à la fin avec son propre
démultiplexeur et les greffons de décodage libav. Les pixels des profils avec
pertes ne sont pas soumis au test d’égalité stricte.

```sh
gst-launch-1.0 -q filesrc location=dist/Mouvement.mp4 ! qtdemux name=d d.video_0 ! queue ! avdec_h264 ! fakesink d.audio_0 ! queue ! avdec_aac ! fakesink
gst-launch-1.0 -q filesrc location=Film.mkv ! matroskademux name=d d.video_0 ! queue ! avdec_ffv1 ! fakesink d.audio_0 ! queue ! audioconvert ! fakesink
```

### Reste à qualifier ou développer

- Installer, mettre à niveau et retirer le paquet dans une machine de test.
  Contrôler le lanceur GNOME, l’icône du dock, Wayland et X11. Vérifier la
  navigation au clavier et la sélection à échelle fractionnaire sur écran réel.
- Mesurer la lecture continue sur 60 s, les pertes d’images, la dérive A/V,
  les ruptures sonores, les latences écran, la pression mémoire, un volume
  réellement plein et les arrêts pendant une écriture. Les tests d’erreur
  actuels utilisent notamment des conflits de fichiers, des quotas et SIGKILL.
- Qualifier les téléphones réels, la conversion HDR sur moniteur calibré,
  l’index PTS persistant pour sources corrompues et les variantes GPU.
- Le périmètre actuel comporte une piste vidéo et son audio lié, des titres
  et compositions de titres. Restent notamment les transitions entre couches,
  le mixage multipiste, la désolidarisation ponctuelle, les variations de vitesse
  par plan, masques, objets parents, formes, scopes, animation d’autres propriétés,
  variantes verticales liées et file de rendus. L’interface de travail est en français.

## Vérifier la livraison locale

Le fichier desktop passe `desktop-file-validate`. Le premier contrôle
AppStream recommandait des minuscules dans l’identifiant. L’identifiant choisi
a été harmonisé sur les quatre emplacements. L’arbre extrait est contrôlé avec
`appstreamcli validate-tree --pedantic --no-net`.
La fabrication du paquet contrôle les chemins des binaires, les métadonnées,
le dépaquetage et le démarrage des deux commandes avec `--help`.
Le paquet deb contient les exécutables, l’icône, les notices et les guides.
Les démos sont générées dans l’application. Les MP4 sont fournis séparément.
La simulation locale APT sans téléchargement prévoit un seul nouveau paquet
et aucune suppression sur ce poste déjà équipé. Les deux programmes extraits ont
été lancés. Les sept dimensions de fenêtre ont été contrôlées à nouveau et la
capture 1 440 × 940 a été comparée à celle du workspace. Aucune installation
système n’a été effectuée.

```sh
(cd dist && sha256sum -c genmovie-maker_0.2.0_amd64.deb.sha256)
dossier=$(mktemp -d)
dpkg-deb -x dist/genmovie-maker_0.2.0_amd64.deb "$dossier"
appstreamcli validate-tree --no-net "$dossier"
"$dossier/usr/bin/genmovie-render" inspect --demo --frames 99,100
python3 scripts/check-window.py "$dossier/captures" --binary "$dossier/usr/bin/genmovie-maker"
```
