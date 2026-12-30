# Recette sur le poste Ubuntu de référence

Cette procédure complète le [registre des essais](VALIDATION.md) et les
[critères de sortie](STABILISATION.md). Elle s’exécute à la racine du dépôt. Le dossier
`mesures` désigne la campagne logicielle du candidat, avec `software.json`,
ses sept relevés et la copie locale exécutable `pilote-qt-test`. Conserver
la cible Cargo de production de cette campagne. Placer les mesures et les
captures hors des sources et du paquet.

Pour une nouvelle campagne, suivez les [instructions de préparation](STABILISATION.md#dossier-de-mesures).
Les fichiers locaux de `dist/` sont exclus de Git. Pour reprendre la **1.2.0**
sur le poste utilisé pour construire le paquet, vérifier les exécutables
de `target/release/` et créer une copie de travail neuve avant d’ajouter
les relevés natifs. Les commandes suivantes préservent les originaux.

```sh
(
  set -eu
  unset CARGO_TARGET_DIR
  dossier=dist/genmovie-maker-1.2.0-validation
  (cd dist && sha256sum --quiet -c SHA256SUMS)
  python3 -B scripts/qualify.py --software "$dossier"
  mkdir -m 700 mesures
  cp -p "$dossier"/*.json "$dossier"/scrub.csv "$dossier"/pilote-qt-test mesures/
  python3 -B scripts/qualify.py --software mesures
)
```

Si `mesures` existe déjà, vérifier son contenu avant de reprendre une
campagne. Pour les étapes suivantes, garder la même cible de production.
Un changement d’exécutable ou de code impose une nouvelle campagne.

## Préparer le poste et les acquisitions

Utiliser le bureau du poste de référence avec l’iGPU Intel, une sortie ALSA
et les deux exécutables de production vérifiés. Au cours des mesures, garder
le même démarrage, la même session, les mêmes écrans, pilotes, alimentation,
réglages audio et profil d’énergie. Fermer les charges concurrentes. Pour
le contrôle manuel du passage entre Wayland et X11, attendre la fin de la
campagne chronométrée. Noter une session XWayland comme telle.

Avant le premier passage, préparer les instruments et abaisser le volume
d’écoute. Les dix lectures et le témoin NTSC émettent des impulsions.

- Pour le contrôle RVB, acquérir une image complète avant guides, à
  l’échelle 1:1, du passage `cpu-1` puis de `qrhi-1`, à la même position
  après chauffe. Employer le même transfert de comparaison Rec.709 SDR.
- Pour les gestes, mesurer le début de l’entrée et la réponse visible sur
  la dalle avec une même base de temps. Le signal Qt `frameSwapped` et le
  délai de la dalle sont deux mesures distinctes.
- Pour les dix minutes, étalonner l’acquisition des deux zones lumineuses
  et des deux canaux audio sur une horloge commune. Établir la polarité
  et le délai instrumental avant le test. Garder les prises d’origine en
  lieu privé et relever leurs références avec la méthode utilisée.

Les scripts ne pilotent aucun instrument d’acquisition externe. L’absence
de capture, de compteur DRM exploitable ou de sortie audio empêche de
conclure. Conserver alors le statut de préversion. Les valeurs d’horloge Qt
et les tableaux synthétiques des tests ne sont pas des mesures physiques.

## 1. Contrôler et préparer le témoin

```sh
python3 -B scripts/qualify.py --software mesures
essai=$(mktemp -d)
python3 -B scripts/check-ntsc.py --output "$essai/temoin"
```

Le générateur du test Rust produit deux sources FFV1 et FLAC de 64 × 36,
dans une limite cumulée de 8 Mio. Il écrit un projet autonome dans un
dossier neuf. Le SDK local et la cible Cargo partagée restent nécessaires
pour le générateur. La CLI rouvre le projet et retrouve les indices du
témoin vérifié par le lecteur CPU. Le studio peut également ouvrir ce
dossier. Ne modifier aucun des fichiers pendant la campagne.

| Segment | Images à 30 000/1 001 i/s | Trames PCM à 48 kHz |
|---|---:|---:|
| Préroulage noir et silencieux | 60 | 96 096 |
| Séquence utile | 17 983 | 28 801 572 |
| Total | 18 043 | 28 897 668 |

Le préroulage tombe sur une trame PCM entière. Les 300 coupes et les
20 titres restent décalés ensemble. Les 60 flashes de la piste A sont
à gauche, les impulsions sur le canal gauche. Les repères de la piste B
sont à droite. B commence sept images après A et son impulsion est retardée
de 240 trames supplémentaires. Le décalage intentionnel total de son audio
est de 11 451 trames par rapport à A. Observer toutes les dix secondes en
partant du premier flash qui suit le préroulage.

## 2. Mesurer la lecture

```sh
python3 -B scripts/qualify.py --native mesures
```

Le pilote attend la première présentation de l’original à l’arrêt,
marquée `GM_STILL`, avant de lancer le transport. Vérifier ce repère
au début du journal si la mesure échoue au démarrage. Toute répétition
d’un indice d’image pendant la lecture invalide le passage, y compris
pendant la chauffe.

Chaque passage lit deux sources H.264 et FLAC, un titre et le son pendant
60 s après 50 images de chauffe. À 1 920 × 1 080 et 25 i/s, au moins 1 485
images sur 1 500 doivent être présentées dans leur fenêtre de 40 ms, sans
rupture audio. Chaque passage doit réussir. Le compositeur CPU et le
mélange QRhi sont alternés, en commençant par CPU aux paires impaires.

Le contrôle rapproche l’activité du client DRM du processus Qt avec le
pilote `i915` ou `xe` du contrôleur Intel intégré `0000:00:02.0` du poste
de référence. L’identification exige un compteur de rendu qui progresse.
Le relevé conserve également le noyau, les empreintes des écrans actifs et
du démarrage, le profil d’énergie, la session, le moteur Qt et le quantum
ALSA. Il faut relever séparément la fréquence réelle du moniteur et le
périphérique physique utilisé par la sortie audio par défaut.

Chaque relevé validé est créé sans remplacement. Après une interruption,
relancer `--native` dans le même dossier. Seul un début de série continu,
vérifié et attribuable au même candidat, peut être réutilisé. Garder tout
dossier en échec pour diagnostic. Un fichier `echec-natif.json` interdit
la reprise de la campagne concernée. Repartir des preuves logicielles et
du pilote dans un nouveau dossier pour un nouvel essai. Ne pas supprimer
un seul résultat afin de remplacer un passage défavorable.

## 3. Mesurer les gestes puis les dix minutes

```sh
python3 -B scripts/qualify.py --interactions mesures
python3 -B scripts/qualify.py --ntsc "$essai/temoin" mesures
```

Le pilote QtTest isolé effectue 100 gestes sur 2 000 plans puis 100 sauts
distincts en proxy UHD chaud et cinq retours à l’original. Le contrôle
compare chaque position à la série logicielle, vérifie les cinq images
exactes et les empreintes de la production. Les traces Qt sont réunies
dans `interactions/`. Les seuils de p95 sont de 33 ms pour les gestes et
100 ms pour les sauts.

La dernière commande démarre la lecture du témoin automatiquement.
Déclencher l’acquisition avant la commande. Le contrôle exige les
120 images de flash dans les présentations, une horloge audio sans
interruption et les 28 897 668 trames envoyées et entendues. Le relevé
`ntsc-native.json` est conservé séparément des mesures de l’instrument.
Après vérification, seul le dossier temporaire créé à l’étape 1 peut être
retiré si les prises et le témoin n’ont plus à être conservés.

## 4. Rapprocher les preuves physiques

### Simuler les mises à niveau Debian

Après construction du paquet candidat, conserver dans `dist/` les paquets
0.4.0, 0.7.0, 0.8.0, 0.9.0, 0.10.0, 0.11.0, 0.11.1 et 0.12.0 avec leurs fichiers `.deb.sha256`.
Le témoin Bibliothèque est lu dans le paquet historique installé en racine
temporaire. Vous pouvez conserver vos éditions de la démo locale. Exécuter sans
privilèges administrateur avec un répertoire temporaire disposant d’espace.

```sh
python3 -B scripts/check-upgrade.py
```

Le script exécute les huit trajets en série. Chacun dispose de sa propre
racine temporaire, de sa base dpkg et de ses copies de projets. Il vérifie
le contenu installé, la création d’une variante verticale, le retrait,
la réinstallation et la réouverture des deux projets. L’installation
système de l’hôte reste intacte.

Pour les versions 0.10.0, 0.11.0, 0.11.1 et 0.12.0, le script compare les 30 plans au
milieu de chaque séquence de 50 images de la Bibliothèque. Seule une copie
du manifeste est ouverte. Pour les versions 0.11 et 0.12, chaque ancienne CLI
enregistre le projet d’essai au schéma 7. Le contrôle vérifie
toutes les données du manifeste puis compare six images RVB rendues par
les deux versions, juste avant et juste après la mise à niveau.

| Indice | Contenu vérifié |
|---|---|
| 55 et 94 | Deux positions du panoramique lent |
| 260 | Entrée latérale du titre |
| 775 | Vibrance |
| 1 125 | Grain |
| 1 425 | Trame d’impression |

Chaque image doit mesurer 960 × 540 pixels. La sortie indique les SHA-256
du manifeste et des pixels RVB8 sans l’en-tête du PPM. Le script ne garde
qu’une image temporaire à la fois. Reporter cette sortie dans le bilan
de simulation. Ce contrôle porte sur les images synthétiques du projet.
La qualification des codecs s’appuie sur les films et les médias réels
du [registre des essais](VALIDATION.md).

### Préparer les formulaires du poste

Les contrôles sur installation Ubuntu réelle concernent les trajets
0.4.0 et 0.10.0 prévus par le protocole physique.

```sh
python3 -B scripts/qualify.py --forms mesures
```

La commande crée une seule fois `mesures/physical/`. Les deux formulaires
sont liés aux empreintes des traces. Les champs vides ou à `null` restent
invalides tant qu’ils n’ont pas été renseignés par des mesures réelles.

### Fichier `capture.json`

Tous les temps sont des entiers en nanosecondes. Laisser les indices
préremplis sur la grille du témoin. Conserver le signe des écarts. Un
son après le flash donne une différence positive.

| Champ | Données à fournir |
|---|---|
| `av` | Deux pistes, chacune avec 60 lignes `[image, trame_pcm, lumière_ns, son_ns]`. Les indices incluent le préroulage. La valeur absolue de chaque différence doit rester strictement sous 1 001/30 ms. |
| `gestures` | 100 lignes `[numéro, début_ns, visible_ns]`, dans l’ordre du pilote, de 1 à 100. |
| `scrub` | 100 lignes `[image, début_ns, visible_ns]` aux positions préremplies, sans les sauts de chauffe et les relâchements. |
| `pixels.cpu`, `pixels.qrhi` | Même `frame` dans les deux passages de la première paire, entre 50 et 1 549 inclus. Indiquer `pts_us` et l’empreinte `sha256` du fichier RVB de chaque moteur. |

Placer les captures `cpu.rgb` et `qrhi.rgb` dans `physical/`, chacune en
RVB8 entrelacé par pixel, sans en-tête, 1 920 × 1 080, soit 6 220 800 octets.
Le contrôle recalcule les écarts composante par composante. Au moins 99,9 %
des composantes doivent rester à deux codes sur 255 ou moins. Il refuse
des images vides, une origine de temps incompatible ou une position absente
de l’un des journaux Qt.

### Fichier `observations.json`

Décrire l’adaptateur, la sortie audio, l’écran et sa fréquence,
l’alimentation, les instruments, leur étalonnage et les références des
captures. Le matériel déclaré doit correspondre au profil enregistré.

Sur une installation Ubuntu 26.04 amd64 isolée et autorisée, vérifier le
paquet, GNOME, l’icône, le dock, le clavier, Orca et les deux langues.
Rejouer les scénarios de [stabilisation](STABILISATION.md), les pertes
de contexte, les 30 cycles et la récupération après coupure contrôlée
sur volume d’essai. Cocher uniquement les constats vérifiés dans `checks`.

Pour chaque entrée de `upgrades`, relever le SHA-256 du manifeste
`project.json` avant mise à niveau, après retrait du candidat et après
réinstallation. Utiliser une copie de la Bibliothèque historique pour le
trajet depuis 0.10.0. Pour ces deux versions, vérifier également que les
originaux sont intacts. Renseigner les constats à partir des essais sur
l’installation de référence.

## 5. Relire le dossier complet

```sh
python3 -B scripts/qualify.py mesures
```

Consigner le bilan et les limites à côté de la livraison. Ne signer ou
publier qu’après contrôle indépendant et autorisation. Conserver les
données brutes et les prises privées hors de l’archive de sources.
