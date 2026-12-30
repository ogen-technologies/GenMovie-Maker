# Médias, rendu et mesures par version

## 1.2.0 · compatibilité des projets et des rendus

La 1.2.0 conserve le schéma 7. Un projet de la 0.12.0 peut être rouvert
sans conversion. La [campagne de la 1.2.0](VALIDATION.md) compare les
images et le son des neuf films à leurs références de la version précédente.
Les [essais de mise à niveau](RECETTE-NATIVE.md#simuler-les-mises-à-niveau-debian)
vérifient aussi des projets enregistrés depuis les anciens paquets.

## 0.12.0 · lire et livrer la même plage

L’éditeur affiche la dernière image incluse. Le moteur utilise deux
frontières entières dont la seconde est exclue. Dans **Mouvement**, à
25 images/s, les images 75 à 124 couvrent les trames stéréo 144 000 à
239 999. Le changement de paysage se trouve à la trame 192 000 du film,
soit 48 000 dans l’extrait. Le contenu de chaque piste conserve sa position
dans la séquence. La coupe, les clés du titre et la phase du son restent
donc les mêmes qu’en lecture intégrale.

Aux cadences fractionnaires, appliquer `Format::sample_at` séparément
à chaque borne. La différence des résultats donne le nombre de trames
par tour, même après de nombreuses répétitions. Une plage silencieuse
utilise l’horloge vidéo. Quand le mixage requiert une sortie, la lecture
attend la première image publiée avant de démarrer la préparation ALSA.
Le [contrôle de la plage de travail](PLAGE.md) détaille les gestes et le
[registre de la 0.12.0](VALIDATION-0.12.md) décrit les mesures, y compris les limites de
la simulation audio.

## 0.11.1 · recherche interactive et retour à l’original

Quand un proxy est disponible et valide, les déplacements de la tête
utilisent sa vidéo. Au relâchement, le lecteur rouvre la vidéo originale
à l’indice demandé. Le studio affiche le chargement de l’original pendant
cette transition. Les pistes audio restent attachées aux sources.

Le format du cache est inchangé. Pour les MOV du cache vérifiés, le lecteur
indique le démultiplexeur MOV et limite les options `probesize` et
`analyzeduration` à 32 octets et 1 µs. Ces valeurs concernent la sonde de
FFmpeg. Le démultiplexeur lit toujours les tables du conteneur et le
décodeur récupère le groupe d’images nécessaire. L’ouverture des originaux
et l’analyse initiale des médias conservent leurs limites habituelles.
Au changement de qualité, la fermeture du lecteur en réserve permet de
libérer sa mémoire avant de rouvrir l’original.
Les allers-retours entre deux régions de même qualité peuvent toujours
réutiliser les deux lecteurs dans leur budget partagé de 48 Mio.

Le préroulage court concerne le moniteur interactif. Une seule couche
vidéo décodée doit être active, avec une fenêtre pouvant contenir au moins
deux images. Le média H.264 doit être dans un conteneur de la famille MOV
ou Matroska, avec des origines vidéo et conteneur connues et nulles. Le
correctif des cadences constantes sur une base de temps grossière conserve
son comportement précédent. Une ancre vérifiée de l’index reste prioritaire.

Hors index, le lecteur éligible vise une seconde avant la position exacte,
arrondie à la microseconde inférieure, puis le démultiplexeur revient au
point décodable. Pour la première seconde, la lecture démarre au début.
Les PTS absolus, la sélection sur la grille rationnelle et les traitements
de couleur restent identiques. Les autres originaux gardent une recherche
deux secondes avant la seconde entière cible à partir de quatre secondes.

Après repositionnement, le décodeur des grands originaux éligibles utilise
quatre fils si la machine en expose au moins huit au processus. Le seuil
porte sur la surface de l’image, supérieure à 1 920 × 1 080 et au plus
égale à 3 840 × 2 160, avec des pixels carrés et des dimensions connues.
Le lecteur garde deux fils pour les proxies, les autres ouvertures et
les exports. La CLI de référence reste indépendante du préroulage court.
Voir les [comparaisons de latence et de mémoire](VALIDATION.md).

## 0.11.0 · couleurs, proportions et volume de livraison

La sonde interprète séparément la matrice, la plage, les primaires et le
transfert. Les originaux et la création de proxies suivent la même
conversion vers le SDR Rec.709 en amont du compositeur. Le moniteur, les
instruments, les vignettes et l’export s’appuient sur le même moteur.

| Entrée | Traitement |
|---|---|
| YUV sans matrice | BT.601 jusqu’à 576 lignes, BT.709 au-delà. Une indication d’espace large BT.2020 a priorité. |
| Plage absente | Pleine plage pour le RVB, le gris et YUVJ, plage vidéo pour les autres flux YUV. |
| Primaires ou transfert absents | Rec.709 par défaut. Primaires BT.2020 si le signal indique cet espace. |
| SDR avec primaires ou transfert différents | Normalisation en YUV 4:4:4 sur 12 bits. Pour les dimensions impaires, le bord technique provisoire est retiré avant l’adaptation au cadre. |
| Canal alpha | La couverture est séparée de la conversion couleur puis recombinée. La source conserve son canal alpha sur la voie originale. |
| PQ ou HLG | Après accord à l’import, adaptation des hautes lumières et conversion vers le SDR. Aucune sortie HDR. |
| RVB en plage limitée ou profil non géré | Refus explicite avec indication de conversion préalable. |

Les anciens proxies v1 et v2 sont conservés si leur traitement reste
compatible. Le profil v3 identifie les nouvelles conversions et les sources
anamorphiques. La largeur de présentation tient compte du rapport
d’aspect des pixels, arrondie au nombre pair le plus proche si nécessaire.
Les rotations à 90° et 270° échangent ensuite largeur et hauteur.
Un rapport illisible, une rotation oblique ou un format hors budget
désactivent la proposition de taille automatique.

La capacité disponible vient du volume du dossier choisi, en blocs
accessibles à l’utilisateur. Le contrôle utilise le descripteur du dossier
puis celui du fichier partiel réservé pour le rendu. La fenêtre et la CLI
partagent ce contrôle. Un dernier changement d’espace disponible ou de
quota peut encore interrompre l’encodage.

Le minimum retient un octet par paquet d’image et, pour le profil de
référence, la taille exacte du PCM stéréo 16 bits à 48 kHz. Les bornes
audio sont évaluées sur la grille rationnelle du projet. Les estimations
utilisent 8 bits par pixel en FFV1, 0,20 en AVC et 0,12 en VP9, plus la
piste PCM ou le débit audio nominal AAC 192 kbit/s ou Opus 160 kbit/s.
La marge de conteneur est de 2 % plus 4 Kio. Ces ordres de grandeur
peuvent sous-estimer un film bruité. Le logiciel avertit quand l’estimation
dépasse l’espace libre et refuse quand le minimum dépasse cet espace.
Le rendu ne réserve pas à l’avance le volume estimé.

## 0.10.0 · effets et temps source

Le moniteur et le rendu hors ligne passent la position source de chaque
plan au compositeur. Cette position varie avec les bornes, le glissement
du contenu et la vitesse. Les motifs de grain, de poussière et de lumière
restent reproductibles après une coupe, une recherche en arrière ou une
réouverture. Une image source répétée conserve son motif. Une même position
à une autre résolution peut donner une texture de détail différent.

L’ordre des huit emplacements est celui de l’inspecteur. Chaque opération
lit la couleur linéaire du pixel courant et conserve son alpha. La composition
des couches applique ensuite le masque et l’opacité. Le mode de mélange
accéléré des paires simples laisse le moteur CPU traiter les piles actives
qui dépassent ses capacités. Le [guide](EFFETS.md) présente la mesure
par réglage à 1 920 × 1 080 et les limites de cette comparaison.

## 0.9.0 · lecture et contrôles après export

Dans la lecture interactive d’une même source, les recherches éloignées
peuvent conserver deux positions de décodage. Elles se partagent le budget
de la fenêtre de pixels. La reprise tient compte de l’identité du fichier,
de la cadence, du format et du type de lecture. En multipiste, deux plans
adjacents du même flux peuvent se transmettre le lecteur si la première
image source de la nouvelle pose suit la dernière image décodée et si
l’identité est toujours valide. Les tests observent les processus et les
pixels avant et après deux coupes simultanées. Les décodeurs sont des
processus FFmpeg 8 pilotés par Rust. Le raccord direct à libavformat et
libavcodec attend leurs en-têtes de développement.

L’enveloppe audio retient les minima et maxima signés gauche et droit avant
gain, en PCM16 à 48 kHz. Les paires de blocs sont fusionnées sans ajouter de
zéro aux blocs incomplets. La pyramide a au plus 262 144 feuilles et la
lecture de plage utilise des bornes de trames PCM, fin exclue. La timeline
reçoit une vue de 512 colonnes, avec deux canaux séparés quand la hauteur
le permet. Les plans remappés sont signalés individuellement. Les caches
occupent au maximum 64 Mio pour les enveloppes, 128 Mio pour les index et
1 856 Mio pour les proxies. Un refus du cache d’enveloppe laisse la vignette
et l’original disponibles.

Le rapport de **genmovie-render export --json** contient la révision, le
format et la plage de programme [start, end[. Dans report, frames compte
les images, duration_us la durée du conteneur vérifié, elapsed_us le temps
de calcul jusqu’à la publication et render_fps le quotient correspondant.
Le champ bytes est la taille finale. Le bloc audio précise codec, fréquence,
nombre de canaux, durée et trames PCM fournies. Le pic peak_rss_bytes est
une observation périodique de la mémoire résidente de l’hôte et des
processus suivis. Il peut inclure d’autres activités du studio et recompter
des pages partagées. Une observation impossible reste absente. La recette
compare ces informations aux dix sorties décodées par ffprobe.

Le témoin de dix minutes utilise deux pistes FFV1/FLAC réellement lues à
30 000/1 001 i/s, en 64 × 36, avec 300 coupes et 20 titres. La piste B
commence sept images plus tard et son audio ajoute 240 trames de retard.
Le test compare, sur chaque piste, 60 couples d’impulsions et de flashes
toutes les dix secondes en conservant la phase rationnelle. Le calcul est
réalisé en flux. Les entrées et les fichiers temporaires du test sont
retirés à sa sortie. Voir le [registre](VALIDATION.md) pour les résultats.

## 0.7.0 · lectures, transparence et export

Le moteur reçoit des plans temporels communs à l’éditeur et à la CLI. Dans
chaque instance, la vidéo suit les instants locaux. Les bornes des blocs
audio retombent sur la grille absolue à 48 kHz. Un essai avec de vrais
échantillons décalés à 30 000/1 001 vérifie la phase dans une instance
découpée. Les tests de montage et de mixage portent aussi sur les occurrences
simultanées d’une même définition avec différents gains et sens de lecture.

### Décodeurs et recherches

FFmpeg reste un processus externe par flux continu. Chaque enfant Unix possède
son propre groupe. Les tubes sont non bloquants et la limite d’inactivité
partagée entre image et son est de 30 s. En cas d’arrêt, le propriétaire ferme
ses tubes, arrête son groupe encore actif et confie la récupération différée
à un collecteur borné si nécessaire. L’attente du diagnostic d’erreur est
limitée à 75 ms. Un test suspend un décodeur puis vérifie la reprise des
ressources. Les vérifications concurrentes d’une même empreinte peuvent
partager le calcul.

Le témoin VFR avec images B et origine non nulle compare les pixels à une
suite de hachages de trames FFmpeg, dans l’ordre des PTS de présentation.
Le pas de sortie est de 3 003 unités à 90 kHz. Chacune des 240 positions
retient le dernier PTS inférieur ou égal au temps demandé. Douze sauts
complémentaires sont rejoués avec puis sans index. Un lecteur persistant
lié à libavformat et libavcodec reste à intégrer et à comparer à ce témoin.

### Pixels transparents

Le décodage préserve l’alpha et ajoute des marges transparentes aux sources
concernées. Le filtre géométrique et le flou interpolent la couleur linéaire
prémultipliée et la couverture. Cela empêche les couleurs d’un pixel
transparent de contaminer ses voisins. Dans un fondu, la couverture du
second plan contribue au calcul du poids du premier. Pour une transition
avec alpha filtré, la réserve temporaire est de 64 Mio, soit 8 388 608 pixels
avec deux cartes de quatre octets. Un dépassement renvoie une erreur explicite.
La composition finale est opaque. Le proxy AVC est refusé pour les sources
identifiées avec alpha, qui restent accessibles en qualité originale.

### Mesure du moniteur

La pression sur une règle ouvre un geste avec un identifiant. Les différentes
positions lancent des demandes numérotées. Échap revient à l’origine et un
relâchement tardif ne peut plus déplacer la tête. Le retour à l’arrêt demande
un original même si le proxy correspond à la même image. La lecture prépare
au plus deux images supplémentaires dans 16 Mio.

Le pilote de test repère la texture du programme après synchronisation du
graphe Qt. Il vérifie la correspondance de la série demandée, de l’image
fournie, de la publication courante et des dimensions de texture. Le signal
`frameSwapped` relève le temps monotone et la position d’horloge. Une
seconde présentation de la même série n’ajoute aucun point. En présence
d’ALSA, la mesure distingue les trames écrites, le délai de sortie, les
ruptures et les erreurs de lecture du délai. En logiciel hors écran, la
référence est l’horloge vidéo. Voir les [résultats](VALIDATION.md).

### Vérifications avant publication

Le contrôle préalable inspecte la plage demandée, les originaux et leurs
empreintes, les réserves de transition, les queues audio, les caractères
imprimés et l’initialisation des encodeurs. Une piste vidéo masquée dont le
son participe encore au mixage exige toujours son original. Le contrôle
ne crée aucun fichier à destination. Il ne garantit pas les permissions
effectives ou la capacité restante au moment de publier. La vérification
finale et la création exclusive protègent aussi un fichier apparu entre
la confirmation et la fin du calcul.

## Version 0.3.0 · 30 décembre 2026

### Index des sources à cadence variable

La commande `genmovie-render index --input VIDEO --fps 30000/1001 --frames 0,25,100 --json`
et le menu du chutier utilisent le même cache. L’indexation explicite emploie
ffprobe en ordre de présentation. Chaque entrée occupe 20 octets, avec PTS,
durée et indice d’une ancre décodable. Les calculs comparent des temps rationnels.
La dernière image d’un groupe de PTS égaux l’emporte. Le résultat indique le
nombre de doublons et les maintiens au-delà d’une durée déclarée. L’absence de
PTS, un ordre décroissant ou une première image sans ancre provoquent un refus.

Une empreinte SHA-256 du média et le numéro de flux identifient le fichier.
L’intégrité et les bornes sont contrôlées avant réutilisation. La limite est
de 64 Mio par index et de 128 Mio par dossier. Au-delà du quota, le travail est
refusé. Les autres fichiers ne sont pas supprimés. Une modification de
l’original invalide les recherches. Le proxy dispose séparément de 1 920 Mio.

Un saut sur un original, à partir de quatre secondes, peut utiliser une ancre
vérifiée. Chaque lecteur conserve au plus seize index dans 16 Mio au total.
Le décodage reprend avant l’ancre, avec une marge de 1 ms. Les sources CFR dont
la base de temps exige un arrondi au plus proche conservent le chemin de
compatibilité. Sans empreinte, sans index réutilisable ou si son poids dépasse
la limite en mémoire, le lecteur part deux secondes avant la seconde entière
ciblée. FFmpeg conserve les PTS absolus, sélectionne l’image sur la grille et
avance en ordre de présentation. Une recherche ne lance jamais une indexation
du fichier entier. Un test reprend les mêmes sauts avec et sans cache et
compare les pixels de chaque cible au décodage continu.

### Montage, couleurs et son

La pile est évaluée du bas vers le haut. Un raccord en fondu lit les réserves
des deux plans sans allonger la séquence. Le mélange normal est pondéré en
lumière linéaire. Les modes Produit, Écran et Addition portent sur la pile
déjà visible, y compris le plan sortant pendant le fondu. Le fondu vidéo et
les enveloppes audio sont indépendants. Les caches alpha des calques graphiques
sont des formes de la même composition. Leur couverture est calculée sur la
zone commune et occupe au plus 16 Mio par calque traité.

Le gain automatisé est évalué en trames stéréo à 48 kHz. Les contributions
flottantes sont additionnées avant saturation PCM16. Le remappage sélectionne
les trames selon la position rationnelle, sans correction de hauteur. Un gel
est silencieux. Le retour arrière lit des fenêtres décodées vers l’avant.
Une inversion à −400 % peut nécessiter un repositionnement par bloc.
Les 48 Mio du lecteur vidéo limitent sa fenêtre d’images décodées. La mémoire
des processus FFmpeg et les tampons de composition se comptent séparément.

L’histogramme lit tous les pixels. Forme d’onde, parade et vectorscope prennent
jusqu’à 768 × 512 positions. Leur mesure peut manquer les détails plus fins.
Les instruments utilisent les codes BGRA du programme SDR. Les guides, la
sélection et les courbes ne sont jamais incorporés à l’export.

## Reproduire les essais du 29 décembre 2026

Depuis la racine du dépôt, avec les dépendances Cargo disponibles hors ligne,
Rust 1.99.0, FFmpeg et ffprobe 8.0.1. Les entrées sont produites dans des
répertoires temporaires neufs. Les tests longs s’exécutent successivement.
Aucune image brute de longue durée n’est stockée.

```sh
cargo test --locked --offline -p gm-media -p gm-composite --lib
cargo test --locked --offline -p gm-media --lib -- --ignored real_join_1080p25 ntsc_30000_frames --test-threads=1
cargo test --locked --offline -p gm-media --lib measure_seek -- --ignored --nocapture
cargo test --release --locked --offline -p gm-media --test scrub -- --ignored --nocapture
cargo clippy --locked --offline -p gm-media --all-targets --no-deps -- -D warnings
```

Essais en profil test sur Ubuntu 26.04.1 LTS amd64, noyau 7.0.0-48-generic, Core i7-11800H à 8 cœurs et 16 threads, 30 Gio de RAM visibles, gouverneur CPU `powersave`, entrées et sorties sur tmpfs. Branche de travail sans identifiant Git. Composition CPU, décodage et encodage logiciels. Les tests ne sollicitent ni Qt, ni périphérique sonore, ni GPU. Aucun débit d’affichage ou délai de sortie audio matériel ne peut en être déduit.

## Vérifications ciblées de la version 0.2.0

Trois passages de la première commande ont chacun réussi les 11 tests de composition et les 19 tests média ordinaires. Les trois essais longs du module et le test UHD sont déclenchés séparément. Les entrées temporaires et les fichiers de contrôle appartiennent à chaque test. Aucune vidéo de test supplémentaire n’est conservée.

| Cas | Observation |
|---|---|
| Mouvement | À 30 000/1 001, les sept valeurs de position X/Y, taille, opacité, zoom et déplacement X/Y concordent avec les repères aux images 25, 50 et 75. Pour la comparaison des pixels, les dimensions et valeurs spatiales sont divisées par douze, soit une sortie de 160 × 90. |
| Coupe et export partiel | Coupe à l’image 47 dans les courbes de cadrage. Chaque image de la plage [23, 104[ après coupe coïncide avec le rendu en place du plan initial et le redécodage FFV1. Les 81 images et les 129 730 trames stéréo PCM de la plage sont vérifiées. Le son reste celui d’Horizon. Recalculer la longueur du bloc audio à partir des 81 images seules ferait perdre une trame. |
| Cadrage et titre | Un déplacement de 0,5 px à la frontière noir/blanc donne le code 180 sur les trois composantes Rec.709. Les essais couvrent aussi le zoom centré ×2, les bords noirs, un titre inchangé après recadrage du fond, un titre multiligne ajusté et les contours hors cadre. Le contrôle préalable des glyphes suit l’opacité animée sur la seule plage demandée. |
| Proxy | Pour 5 s à 25 i/s avec impulsion stéréo, le MOV vidéo seule tient dans un quota de 512 Kio. La sonde confirme l’absence de piste audio. La lecture audio sur l’original rend les valeurs +8 192 et −8 192 à l’entrée de B. Une fiche historique sans numéro de version et son MOV avec PCM sont réutilisés sous leur ancienne clé même avec un quota de génération nul. Une version incompatible est refusée. |

### Précision des recherches

Le test de régression compare des recherches à froid au décodage continu
de mires 160 × 90 à 25 et 30 000/1 001 i/s, notamment à chaque côté d’une
frontière de GOP et en fin de fichier. Il couvre le flux original, le MOV
substitué à la lecture et ce même MOV ouvert comme source ordinaire.

Le premier essai de repositionnement rapide a reproduit une différence à
l’image 48 à cadence fractionnaire. Une recherche sur le MOV ordinaire a
aussi divergé à l’image 120. Forcer le départ du filtre de cadence sur une
seconde entière déplaçait la grille. Les recherches dans les sources
conservent maintenant les horodatages absolus rapportés au début de la vidéo.
Pour le proxy contrôlé, la conversion de base de temps et le rognage au PTS
cible suffisent. Le profil de travail est produit à la cadence de la séquence
et l’encodage inscrit une unité de temps de 1/n pour une cadence n/d.

Le banc UHD compare cinq paires de lecteurs dans les deux ordres. Pour un
même proxy, une première recherche puis vingt sauts par lecteur sont contrôlés
par empreinte du bloc BGRA complet. Le calcul de cette empreinte suit l’arrêt
du chronomètre. Durées et dépassements figurent dans [VALIDATION.md](VALIDATION.md).

## Références de la version 0.1.0

| Cas | Observation |
|---|---|
| Raccord, titre et sortie de référence | Deux mires FFV1 160 × 90 distinctes de 125 images. Le second plan est retourné horizontalement et possède une impulsion stéréo à sa trame 19 200. Aux sorties 160 × 90 et 1 920 × 1 080, le fichier de 8 s à 25 i/s redécodé correspond octet par octet aux 200 images BGRA du compositeur et aux 384 000 trames stéréo PCM16. À l’image 100, l’impulsion source B tombe à 192 000. |
| Cadence 30 000/1 001 | Les 30 images d’une mire CFR à base de temps Matroska de 1 ms coïncident avec le décodage direct. Le test long rend 30 000 images à 80 × 46 pendant 1 001 s avec 300 coupes et 20 titres sur deux décors synthétiques. Le redécodage FFV1 et PCM retrouve exactement les 30 000 surfaces et les 48 048 000 trames stéréo, sans octet résiduel. |
| Recherche | Sur une mire de 7 s, suppression d’une image sur trois sans modifier les PTS. La présentation tient l’image précédente pendant chaque intervalle prolongé. Les sauts en avant et en arrière donnent les mêmes pixels que la lecture séquentielle. Une impulsion PCM à la trame 307 200 est retrouvée après recherche à 6,4 s. |
| Vidéo portrait | Une mire MP4 H.264 à intervalles variables, son AAC et matrice de rotation à 90° reproduit le cas d’un téléphone. La première image 90 × 160 coïncide avec le décodage direct. Le saut à l’image 123 coïncide avec la lecture séquentielle. Les tests emploient des fichiers générés. Les prises de téléphones physiques restent à qualifier. |
| Effets et sons liés | Un vrai signal PCM constant à deux canaux de signes opposés, avec gain ×8 et fondus de deux images, donne 0, ±17 à la trame suivante, puis ±16 384 à la trame 960 avant saturation. Deux coupes à l’intérieur des rampes conservent les 19 200 trames stéréo après export. Les dix images conservent aussi leurs octets BGRA avec recadrage, étalonnage, vignette, flou et fondus actifs. |
| Sorties partielles | Les 32 images de la plage [80, 112[ à 30 000/1 001 sont relues pour les profils MKV, MP4 et WebM. Pour les formats avec pertes, ce contrôle porte sur les pistes, la durée et les images décodables. L’égalité binaire est réservée au profil de référence. |
| HDR | Deux mires FFV1 10 bits portant respectivement les métadonnées PQ et HLG. Refus sans consentement, conversion vers une image opaque colorée après accord et lecture du proxy SDR. La fidélité colorimétrique sur écran calibré reste à mesurer. |
| Résilience | Arrêt pendant l’export, absence de fichier partiel, destination préexistante inchangée, chemin avec espaces, accents, guillemet et point-virgule, remplacement d’un original, proxy corrompu, quota insuffisant, purge refusée pour les liens physiques, symboliques et les fichiers extérieurs. |

Les deux mires historiques du dossier de passation restent intactes. La seconde est statique et les deux pistes sont silencieuses. Elles ne suffisent donc pas à établir la phase source de B ou la position exacte d’une impulsion. Les essais ci-dessus emploient des entrées distinctes générées par les tests du module.

## Décisions de traitement

- Chaque sonde reçoit un fichier ordinaire déjà ouvert en lecture. La sélection des pistes ignore la pochette intégrée. Les arguments sont séparés, le protocole d’entrée est limité à `fd` et les conteneurs autorisés sont énumérés. Sont notamment acceptés Matroska, WebM, MP4, MOV, AVI et MPEG-TS avec décodeur local. Les métadonnées sont plafonnées à 256 Kio. Les sources dépassant 24 h, 8 192 pixels sur un axe ou 35 389 440 pixels sont refusées. La surface de composition est limitée à 16 777 216 pixels.
- Un décodeur continu par flux et par lecteur alimente des tubes bornés. Les erreurs sont drainées avec rétention des premiers 4 Kio. Attente sur tube par pas de 50 ms, délai de réponse de 30 s, destruction du fils et attente de sa terminaison à la libération. Le calcul de l’empreinte SHA-256 est annulable entre blocs de 256 Kio. Les 256 dernières empreintes sont indexées en mémoire par périphérique, inode, taille et date de changement à la nanoseconde.
- La recherche s’appuie sur l’index du démultiplexeur FFmpeg et l’ordre de présentation du décodeur. Pour l’original, à partir de quatre secondes, le lecteur se repositionne deux secondes avant la seconde cible avec retour à un point décodable puis sélectionne les PTS. Le filtre `fps` projette chaque PTS sur le premier indice de sortie qui peut le présenter, suivi d’un rognage sur l’indice demandé. Lorsque les deux cadences déclarées coïncident avec celle de la séquence et que le conteneur ne représente pas exactement sa période, l’arrondi au plus proche compense la quantification CFR. Par exemple 67 ms représentent l’image 2 à 30 000/1 001. Les sources ambiguës et les PTS endommagés nécessitent encore un index persistant et des diagnostics dédiés.
- L’audio est recalé sur l’origine de la vidéo, rééchantillonné à 48 kHz et complété de silence en fin de piste. Les longueurs des blocs sont des différences de bornes absolues calculées par le domaine. Les deux décors de démonstration émettent des impulsions de diagnostic de 1 ms de polarités opposées. Les fondus audio utilisent les positions absolues de la source, converties en trames avec les mêmes bornes rationnelles. La rampe est linéaire en amplitude, commune aux deux canaux et recalculée pour chaque trame stéréo. Les rampes superposées prennent leur minimum. L’arrondi et la saturation finale interviennent après multiplication par le gain et l’enveloppe.
- Pour une matrice vidéo non précisée, le choix est BT.601 jusqu’à 576 lignes, BT.709 au-delà. Les étiquettes BT.601, BT.709 et BT.2020 non constante priment. L’orientation est celle appliquée par FFmpeg. Le cadre préserve le rapport d’aspect par des bandes noires. Les titres sont composés après la conversion. Les contenus PQ et HLG consentis passent par `zscale`, transfert linéaire à luminance nominale 100, primaires BT.709, opérateur Möbius puis retour en SDR. Aucune sortie HDR.
- Les effets de plan précèdent les titres. Le zoom centré et les déplacements en pixels de sortie utilisent un échantillonnage bilinéaire en lumière linéaire, avec noir au-delà du cadre. Un flou boîte séparable garde des sommes glissantes normalisées aux bords. L’exposition en EV, la saturation d’après la luminance BT.709, la vignette ovale et le fondu au noir sont appliqués avant le retour aux codes BGRA8. La pile d’effets neutre évite copie et allocation. Le recadrage actif demande une surface supplémentaire de 64 Mio au maximum et le flou jusqu’à 6,3 Mio de lignes. Les tests comparent les rayons 1, 3, 7 et 32 au calcul direct, avec une tolérance d’un code.
- Le domaine évalue déjà chaque propriété dans le plan de rendu. Le compositeur reçoit ses valeurs en pixels de composition. `title_bounds` partage le placement des glyphes Noto Sans avec le dessin, y compris le centrage des lignes et l’ajustement de la ligne la plus large à 94 % du cadre au maximum. Il renvoie l’union des rectangles entiers des contours avant rognage, même à opacité nulle. Ces rectangles conservateurs peuvent excéder légèrement les pixels visibles. La couverture de chaque glyphe est appliquée directement à la surface, sans deuxième masque flottant.
- La sortie MKV utilise FFV1 niveau 3 en BGRA et PCM16. MP4 utilise H.264 logiciel et AAC à 192 kbit/s. WebM utilise VP9 et Opus à 160 kbit/s. Les profils de diffusion sont YUV 4:2:0 Rec.709 à dimensions paires. Avant publication, ffprobe contrôle codecs, format vidéo, nombre de paquets vidéo, présence de l’audio stéréo 48 kHz et durée du conteneur. Tolérances de 1,1 ms pour le MKV et de 30 ms pour les profils de diffusion. La publication par lien physique atomique après synchronisation requiert un système de fichiers compatible. La vérification complète par redécodage est effectuée séparément lors des essais.

## Cache et lecture arrière

Le cache d’images brutes du moniteur conserve au maximum 24 images et 48 Mio, avec au moins une image si la surface dépasse ce budget. Une recherche arrière proche remplit une fenêtre dans l’ordre de présentation. L’export parcourt les indices de sortie sans conserver cette fenêtre.

Depuis la 0.2.0, le recadrage du moniteur lit l’image brute empruntée au cache et écrit directement dans la destination. Cela supprime une copie intermédiaire de 8 294 400 octets par image 1080p recadrée. Le test `cached_footage_is_borrowed_before_animated_effects` vérifie la même adresse et les mêmes octets bruts après trois réglages successifs. En export sans recadrage, il vérifie la réutilisation du tampon décodé. Ces constats portent sur les copies Rust. La mise en mémoire de la QImage et le temps de présentation restent à mesurer séparément.

Les proxies sont créés sur demande, dans un répertoire géré séparément du projet. Le profil v2 produit un MOV vidéo seule en AVC, avec groupes de 12 images au maximum, sans B, à dimensions paires tenant dans 1 280 × 720 ou 720 × 1 280. Le son du moniteur provient toujours de l’original. L’encodeur du proxy ne reçoit aucun tube audio. La suppression de la piste PCM16 stéréo à 48 kHz du profil v1 économise théoriquement 192 000 octets par seconde, soit 691,2 Mo par heure hors conteneur.

L’image proxy d’indice n correspond à l’indice source n sur la grille de la séquence. La fiche de cache versionnée retient les deux empreintes, les métadonnées de fichiers, la cadence, la durée, la taille et la conversion déjà effectuée. Le champ `input.has_audio` décrit l’original. La ressource dérivée est SDR. La lecture peut substituer cette ressource après vérification de fraîcheur. Le rendu exact et l’export conservent le catalogue des originaux. La clé inclut le profil. Le générateur recherche d’abord un proxy v2, puis le MOV v1 sous son ancienne clé, variantes comprises. La reprise d’une paire valide n’écrit aucun fichier. Les anciens MOV restent utilisables sans migration ni suppression automatique.

Un verrou exclusif protège les générations concurrentes. Un échec intermittent de reprise du verrou lors des essais parallèles a conduit à une libération explicite avant fermeture du descripteur. Un test détient une copie du descripteur pour reproduire une transmission transitoire au lancement d’un autre processus. Le quota initial de 2 Gio limite les générations, sans réservation d’espace à l’avance. Un manque de place refuse la génération, sans éviction globale. La purge explicite vérifie le répertoire fourni par l’application, le nom dérivé de la recette, l’identité et les deux fichiers ordinaires sans lien supplémentaire. Toute divergence empêche la suppression.

## Comparaison A/B de la version 0.1.0

Le test `measure_seek_and_reverse` alterne cinq paires A/B, sur une mire FFV1 de 5 s à 160 × 90 et 25 i/s. Chaque variante crée un lecteur neuf, demande les images `0 123 1 122 2 121 3 120 4 119`, puis lit les 20 images 109 à 90. Les deux séries arrière sont comparées octet par octet. La variante A ferme le décodeur et vide la fenêtre à chaque pas arrière. B conserve la fenêtre à mémoire bornée. Les mesures utilisent une horloge monotone, sans éviction forcée du cache système.

- Pour les 20 pas arrière, A utilise 20 processus et prend 865,341 ms en médiane. B en utilise un et prend 41,336 ms en médiane. Les maximums respectifs sont 975,702 et 43,170 ms. Avec cinq observations, les rangs p95 et p99 coïncident avec le maximum.
- Sur les 100 recherches, médiane 36,6095 ms, p95 70,085 ms, p99 78,743 ms et maximum 83,787 ms. La médiane des dix premières recherches de lecteur est 70,7055 ms. Pour les 90 suivantes elle vaut 35,885 ms. Les centiles utilisent le rang entier supérieur.
- Les temps sont ceux de la demande à la réception des pixels en mémoire. La mire est petite et tient dans le cache système. Le [registre des essais](VALIDATION.md) décrit le cas séparé d’une source UHD à cadence variable, avec première demande isolée par lecteur. Ni la mesure CPU ni le test de recherche en mémoire ne couvrent le temps de perception du geste sur écran.

Échantillons bruts en microsecondes. Les colonnes de durée totale incluent les opérations de boucle.

| Passe | Variante | Total 10 sauts | Total 20 pas arrière | Dix durées individuelles des sauts |
|---|---|---:|---:|---|
| 1 | A | 352048 | 685197 | 66946 36611 28191 35371 28029 34165 27679 33622 27976 33443 |
| 1 | B | 389382 | 39320 | 62203 37983 29367 38837 35275 40619 34895 39110 31762 39310 |
| 2 | B | 364019 | 39236 | 64256 36504 29271 38987 29122 35312 29216 36375 29304 35653 |
| 2 | A | 364700 | 764726 | 63787 36608 28316 35123 32391 35438 29025 36910 30201 36883 |
| 3 | A | 402488 | 865341 | 70085 37119 29844 39007 31511 44552 30789 38572 43567 37421 |
| 3 | B | 413096 | 42965 | 75503 39890 37517 37258 32916 44399 30536 36976 37831 40250 |
| 4 | B | 412350 | 41336 | 83787 47246 34109 39079 29562 39754 31209 39186 33114 35286 |
| 4 | A | 437582 | 951245 | 74881 48411 31986 42549 33072 41406 36568 44918 31796 51976 |
| 5 | A | 428037 | 975702 | 78743 45888 31689 39775 35019 42270 35093 43246 33869 42423 |
| 5 | B | 415281 | 43170 | 71326 36117 32822 44251 35514 43690 35054 41458 32959 42070 |

## Dépendances du module

Les exécutables FFmpeg et ffprobe sont recherchés localement. Le paquet Ubuntu testé est `ffmpeg 7:8.0.1-3ubuntu2`. Sa sortie `ffmpeg -L` déclare GPL-2.0-or-later. Les bibliothèques nécessaires dépendent des formats choisis. Les notices des paquets locaux indiquent notamment GPL-2.0-or-later pour x264, BSD-3-Clause pour libvpx et Opus, WTFPL-2 pour zimg. Les profils concernés nécessitent les encodeurs ou filtres correspondants. Une absence provoque une erreur explicite de la chaîne média. Aucun téléchargement, remplacement automatique de profil ou encodeur matériel implicite.

Les dépendances Rust directes externes de `gm-media` dans le verrou testé sont `libc 0.2.190`, `serde 1.0.229`, `serde_json 1.0.154` et `sha2 0.10.9`, chacune sous MIT ou Apache-2.0 selon son manifeste. Cet inventaire décrit l’environnement d’essai. Pour préparer une distribution, conserver les notices correspondant aux binaires et dépendances effectivement livrés.

## Cadrage des variantes en sortie

Le compositeur calcule d’abord l’image opaque du montage. Pour une source
de taille `W × H` et une sortie `w × h`, le pas en pixels source vaut
`min(W/w, H/h) / zoom`. L’origine de la fenêtre est donnée par
`(x × (W − w × pas), y × (H − h × pas))`. À 100 % le cadre est le plus grand
rectangle de même rapport que la sortie contenu dans la source.

La fonction `gm_composite::output` convertit la surface après les titres.
L’agrandissement interpole les centres des pixels et prolonge les bords.
La réduction intègre la surface de chaque pixel couvert. Les composantes
Rec.709 sont décodées puis filtrées en lumière linéaire et réencodées sur
8 bits. Le filtre séparable garde deux lignes horizontales, une ligne
d’accumulation et un noyau par colonne. Sur amd64, ces structures occupent
73 440 octets pour 1 080 colonnes. À 1 920 × 1 080 vers 1 080 × 1 920, les
deux images BGRA occupent 8 294 400 octets chacune. Ces calculs excluent les
allocations du décodeur, les caches, la table de transfert et les copies Qt.

Sans variante, le moteur rend le tampon d’origine. Les chemins des proxies
et des originaux appliquent le même filtre final. L’annulation est prise en
compte entre deux images. Le mixage PCM reste sur la grille de l’original.
Les vignettes du chutier et le moniteur source utilisent leurs formats propres.
