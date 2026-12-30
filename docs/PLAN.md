# GenMovie Maker 1.2.0 · plan de qualification

**30 décembre 2026** · La 1.2.0 est une version de développement.
Le [registre de la campagne](VALIDATION.md) décrit les mesures propres
à cette version. Les résultats des anciennes versions servent à la
comparaison. Les commandes de développement partent de la racine du dépôt,
dans le dossier contenant `Cargo.toml`.

## État actuel

La 1.2.0 aligne les versions du studio, de la CLI, du paquet et des deux
guides. La fenêtre À propos permet de relever la version d’un poste sans
terminal. Le statut de qualification dépend des essais sur les exécutables
livrés. Les [critères de sortie](STABILISATION.md) et la
[procédure native](RECETTE-NATIVE.md) décrivent les étapes restantes.

### Référence logicielle antérieure

La 0.12.0 complète les lots 3.2 et 3.3. Un monteur peut
[marquer un plan, contrôler le raccord et livrer un extrait](PLAGE.md)
sans découper le projet. Un neuvième film vérifie la même portion dans
la fenêtre, au rendu et dans le film entier. Les tests incluent une image
seule en fin de séquence, une zone vide et un projet en lecture seule.

La campagne finale de la 0.12.0 valide la lecture à temps de 1 500 images
sur 1 500, la parité des neuf films et dix MP4 identiques. Le p95 du
geste sur 2 000 plans vaut 6,454 ms. Celui de la recherche dans le
proxy UHD atteint 69,504 ms. Le [contrôle complémentaire](VALIDATION-0.12.md#contrôle-complémentaire-de-la-recherche-uhd)
alterne le pilote courant et celui de la 0.11.1. La recherche de modèles
est désormais éprouvée en français et en anglais à 680 × 450.

La 0.11.1 traite la régression de recherche UHD signalée dans le
[registre 0.11.0](VALIDATION-0.11.md). À pilote équivalent,
l’[essai croisé](VALIDATION-0.11.1.md#comparaison-complémentaire-des-recherches-uhd)
mesure un p95 de 70,460 ms contre 79,830 ms sur le témoin. La médiane
de retour à l’original passe de 484,583 à 222,187 ms. Les pixels des
vingt retours correspondent au rendu de référence. Surveiller les cinq
phases de la requête et la mémoire des décodeurs sur des rushes longs.

La prochaine étape sur le même poste Ubuntu est la campagne Intel et
ALSA. Reprendre le dossier logiciel de la préversion, alterner les cinq
paires de passages et archiver les écarts par rapport au CPU. Contrôler
ensuite la reprise sur volume jetable et l’intégration GNOME avant de
figer le candidat. La [procédure](RECETTE-NATIVE.md) précise les
conditions de reprise et les preuves à conserver.

| Lot | Intégration reprise dans la 1.2.0 | Contrôle restant avant qualification |
|---|---|---|
| 1.1 | Ouverture en arrière-plan, décision sur les originaux avant abandon du journal, annulation et libération du verrou | Coupure et redémarrage sur volume jetable, montée en charge sur support lent |
| 1.2 | Capacité au contrôle, à la mise en file et au départ, estimation par profil et contrôles sur descripteur | Panne réelle du volume pendant le vidage, contrôle sur quota utilisateur |
| 1.3 | Invalidation des tâches et des erreurs tardives, publication de la paire, composition CPU de secours | Perte de contexte et comparaison des couleurs sur la surface Intel |
| 2.1 | Cache borné, priorité au chutier, enveloppe indépendante, résolution du 513ᵉ média après déplacement | Mesurer de grandes collections de fichiers distincts et les décodages très longs |
| 2.2 | Primaires, plage, transfert, alpha et proportions testés sur mires, nouvelles recettes de proxy | Confronter les profils aux rushes du poste et comparer libav avec un SDK équipé |
| 2.3 | Pilote QtTest séparé, témoin NTSC autonome, cinq durées par recherche et reprise des preuves | Recueillir les dix passages et les traces du poste. Voir la [recette native](RECETTE-NATIVE.md) |
| 3.1 | DF/NDF dans la fenêtre et la CLI, refus de soumission structurés, collage transactionnel des effets | Élargir la localisation des causes techniques internes |
| 3.2 | Choix des calques, réglage de la plage au clavier, poignées de règle, contrôle de la pile et retours de focus | Parcours Orca et pavé tactile sous Wayland et X11 |
| 3.3 | Scénario Qt continu, reliaison d’un portrait VFR, contrôle de l’onde, comparaison des extraits et du rendu complet | Vérifier le son entendu, la présentation à l’écran et les actions au clavier sur le bureau |

Après les essais du poste, consigner les écarts et corriger toute régression.
Construire ensuite un candidat stable distinct et répéter la campagne sur ses
octets exacts. La signature et une éventuelle publication restent des
opérations séparées. Les neuf études prévues après qualification restent hors de
ce périmètre.

| Pour décider | Section |
|---|---|
| Ce qui est déjà prouvé et le périmètre retenu | [Point de départ](#1-point-de-départ-vérifié) |
| Ordre et auteurs des neuf lots | [Répartition](#2-ordre-de-travail-et-responsabilités) |
| Tests à livrer avec chaque correction | [Travaux](#3-travaux-et-critères-dacceptation) |
| Ressources, construction et reprise | [Candidat](#4-figer-un-candidat-reproductible) |
| Mesures Intel, ALSA et GNOME | [Recette](#5-recette-sur-le-même-poste-ubuntu) |
| Conditions de validation, signature et retrait | [Décision](#6-décision-de-sortie-et-retour-arrière) |

## 1. Point de départ vérifié

État relevé avant l’intégration des lots de la 0.11.0.

Au moment de la revue initiale, le message Git annonçait une version
stable alors que Cargo, la CLI, Debian et AppStream indiquaient la
**0.10.0** en développement. La 1.2.0 contrôle ces métadonnées et les
guides avant livraison. Les valeurs de cette section restent historiques.

| Vérification de cette revue | Résultat |
|---|---|
| Contrats d’origine, charte et dossier autonome | 4 tests Rust réussis, oracles inchangés |
| Outils de qualification | 19 tests Python réussis |
| Paquet, archive et poste | Deux exécutables conformes, 240 fichiers identiques, sommes locales vérifiées |
| Horizon dans la CLI | Y de 810, 567 et 324 px aux images 25, 50 et 75. Passage à B10 en image 100, première trame audio 192 000 |
| Export et redécodage du raccord pendant cette revue | FFV1 et PCM, 8 s, parité exacte sur 200 images et 384 000 trames stéréo, fichiers sources inchangés |
| Qualification logicielle enregistrée | Les sept traces et les exécutables de production correspondent au code |
| Qualification complète | Arrêt attendu sur `cpu-1.json` absent. Ni `/dev/dri` ni `/dev/snd` ne sont exposés dans cette session |

Le [registre de la 0.10.0](VALIDATION-0.10.md) rapporte 344 tests Rust
ordinaires et sept essais complémentaires, huit films sans perte, 56
comparaisons du moniteur, 30 cycles et dix exports MP4. Cette revue a relu
les preuves existantes. La campagne complète devra être rejouée sur chaque candidat.

| Indicateur | Référence logicielle 0.10.0 | Condition de passage à vérifier sur la cible |
|---|---:|---|
| Géométrie sur 2 000 plans | p95 de 6,799 ms | p95 ≤ 33 ms sur 100 gestes |
| Recherche alternée UHD en proxy chaud | p95 de 86,723 ms | p95 ≤ 100 ms sur 100 positions distinctes |
| Original au relâchement | p50 de 503,410 ms, p95 de 512,419 ms sur cinq cas | Image exacte à la bonne position, qualité visible pendant l’attente. Mesurer sur une série plus longue |
| Lecture 1080p25 après chauffe | 1 500 images à temps sur 1 500, horloge vidéo | Au moins 1 485 sur 1 500 à chaque passage, délai de 40 ms, aucun trou audio |
| Synchronisation sur dix minutes | Écart maximal de 18,8625 ms hors ligne | Chaque écart physique strictement inférieur à 1 001/30 ms au format 30 000/1 001 |
| Correspondance CPU et Intel | Mesure physique en attente | Écart absolu ≤ 2 codes sur 255 pour au moins 99,9 % des composantes du cas simple |

**Périmètre retenu.** Livrer toute la « version utilisable » de
`01-PRODUIT.md`, les 12 mouvements et les 23 effets présents, sur Ubuntu
26.04 LTS amd64, en français et anglais, hors connexion, en SDR Rec.709.
Préserver le dossier projet, la CLI, le logo, la barre de titre et
l’identifiant `io.github.ogen_technologies.genmoviemaker`.
Les [neuf études](STABILISATION.md)
restent après la sortie. Cela comprend stabilisation, suivi de points,
rotoscopie, multicaméra, animation par caractère, bruitage en direct, HDR,
profondeur 2,5D et OTIO.

Pour reproduire le raccord en huit secondes de contenu, utiliser un dossier
temporaire neuf. Les mires possèdent une piste PCM silencieuse. Les
impulsions du témoin de synchronisation sont contrôlées séparément.

```sh
essai=$(mktemp -d)
python3 -B scripts/fixtures.py "$essai/mires"
outil=target/release/genmovie-render
"$outil" inspect --case "$essai/mires/cas.json" --frames 0,25,50,75,99,100,199
"$outil" export --case "$essai/mires/cas.json" --output "$essai/Raccord.mkv" --json
"$outil" verify --case "$essai/mires/cas.json" --input "$essai/Raccord.mkv"
```

Le relevé ponctuel du moteur indique un pic RSS de 836 280 320 octets
pour ce rendu sans perte. Il inclut les processus de traitement observés.
Mesurer séparément la part des tampons d’images et celle des codecs avant
de conclure sur l’enveloppe mémoire. Supprimer uniquement le dossier créé
pour cet essai une fois les relevés conservés.

## 2. Ordre de travail et responsabilités

Un intégrateur tient le workspace, le verrou Cargo, les interfaces communes,
les traductions, les versions et les preuves. Trois agents au maximum
travaillent en parallèle. Chaque colonne a un seul auteur à la fois.
Les numéros renvoient aux travaux de la section suivante.

| Étape | Agent A | Agent B | Agent C | Condition pour intégrer |
|---|---|---|---|---|
| 0 · Référence | Inventaire des contrats projet | Inventaire des profils et formats | Inventaire des commandes et preuves | L’intégrateur fixe les données échangées et les tests d’échec avant toute modification |
| 1 · Fiabilité | 1.1 · Stockage et ouverture | 1.2 · Export et espace disque | 1.3 · Repli graphique | Tests reproduisant les risques, corrections, réouverture et export sur originaux |
| 2 · Médias | 2.1 · Chutier et reliaison | 2.2 · Couleur, VFR et proxies | 2.3 · Outils de recette physique | Même image, même temps et état explicite sur chaque chemin de lecture |
| 3 · Expérience | 3.1 · Temps et commandes du domaine | 3.2 · Gestes, sélection et inspecteur | 3.3 · Recette intégrée et accessibilité | Les sept étapes du parcours de référence passent dans le studio |
| 4 · Candidat | Revue croisée des données | Mesures et pression sur les ressources | Paquet et répétition de la procédure | Revue sur code figé, aucun défaut bloquant ouvert |
| 5 · Poste équipé | Un opérateur pilote les essais | Relecture des acquisitions | Relecture du paquet | Un seul essai lourd à la fois, chaque preuve est rattachée au candidat |

Avant chaque étape, inscrire les interfaces dans [DECISIONS.md](DECISIONS.md)
et le scénario dans [VALIDATION.md](VALIDATION.md). L’intégrateur
assemble les changements communs à `desktop/src/session.rs`, `actions.rs`,
`host.cpp`, `Main.qml` et aux scripts de qualification. Un autre agent
relit le résultat avec un cas contradictoire. Le suivi indique pour chaque
lot la révision, le responsable, la commande, la trace et les limites.

### Contrats à figer dès l’étape 0

- Conserver un seul modèle de projet, un seul contrôleur des commandes
  durables et un seul `FramePlan` partagé par le moniteur et le rendu.
  Les échanges portent l’identité de session, la révision, la génération
  de recherche, la requête, la qualité, le format et le mode de rendu.
  Un résultat obsolète laisse le document et l’image courante intacts.
- Les plages restent fermées à gauche et ouvertes à droite. Les temps
  et PTS restent rationnels, les décalages audio en trames à 48 kHz,
  les coordonnées en pixels de composition et les budgets en octets.
  Les valeurs présentées par Qt ne servent jamais d’horloge de calcul.
- Conserver le schéma 7 tant que les corrections n’exigent aucune nouvelle
  donnée durable. Si une rupture est indispensable, prévoir une migration
  sur copie et les tests de toutes les générations avant de modifier le format.
- Prévoir des refus structurés avec code stable, paramètres, cause interne
  et action possible. Tester les doubles soumissions, les verrous, les
  révisions périmées, l’annulation de groupe et la confirmation de sauvegarde
  distincte de la validation en mémoire.

## 3. Travaux et critères d’acceptation

Les points de départ ci-dessous décrivent les risques observés au moment
de la revue 0.10. Se reporter au tableau en tête pour le statut courant.

### 1.1 · Conserver le montage en cas de panne ou de média absent

**Point de départ** — `store/src/lib.rs`, `store/src/disk.rs`,
`desktop/src/journal.rs` et `desktop/src/session/persistence.rs`.
L’ouverture et certains contrôles de chemins passent encore dans la session
de l’interface. Le moniteur permet de retrouver un média manquant.

- Déporter l’ouverture et les accès potentiellement lents vers des tâches
  annulables. Préparer le nouveau dossier avant de libérer l’ancien.
  Préserver la décision de sauvegarder ou d’abandonner l’ancien montage.
- Présenter les originaux absents ou remplacés avec **Retrouver**,
  **Ignorer pour cette session** et **Ouvrir en lecture seule**. Vérifier
  identité, durée, orientation et pistes avant de confirmer un changement.
  Expliquer les plans touchés. Empêcher l’export des plages qui exigent un
  original absent, y compris pour un son lié ou une composition imbriquée.
- Rejouer les arrêts avant et après synchronisation, remplacement du
  manifeste, compactage du journal et publication de la copie autonome.
  Couvrir journal tronqué, deux écrivains, anciens schémas 1 à 6,
  schéma 7, version future lisible et contenu inconnu. Refuser toute
  réécriture destructrice. Un schéma incompatible donne un message précis.

**Acceptation** — comparer empreintes des originaux et du projet source,
révision récupérée, clés, mixage et ordre des effets. Une ouverture
annulée ou en échec laisse la fenêtre précédente utilisable. La coupure de
stockage réelle se teste sur volume jetable, après sauvegarde, au stade 5.

### 1.2 · Rendre l’export prévisible

**Point de départ** — `media/src/delivery.rs`, fonctions `preflight`
et `deliver`, `desktop/src/session/preflight.rs` et `store/src/renders.rs`.
Le contrôle examine le dossier, les sources, les glyphes et les encodeurs.
Il manque la capacité disponible du volume de destination.

- Présenter avant confirmation la révision, la plage, la variante, le profil,
  les codecs, les dimensions, le son, le volume libre et l’espace estimé.
  Distinguer une borne certaine d’une estimation variable selon le codec.
  Expliquer l’incertitude si la taille finale ne peut être garantie.
- Contrôler le volume réel à la mise en file et au départ, ainsi que dans
  la CLI. Préserver la création exclusive, la vérification des pistes et
  la synchronisation du fichier avant publication.
- Simuler disque plein, perte du volume, sortie créée par un tiers, encodeur
  absent, média remplacé, fermeture et annulation pendant le vidage.
  Le projet reste récupérable et seul le fichier partiel de la tâche est retiré.

**Acceptation** — réessai réussi sans écrasement. Une édition pendant
l’export ne modifie ni sa révision, ni sa plage, ni sa variante. Contrôler
FFV1/PCM image par image et par trame audio, puis décoder MP4 et WebM avec
un outil indépendant. Vérifier PTS, durée, pistes, débit et mémoire observée.

### 1.3 · Rendre le repli graphique sûr

**Risque issu de la lecture du code, à reproduire** — l’action
`accelerate` de `desktop/src/session/actions.rs` invalide le rendu lors
de la désactivation si un mélange est déjà affiché. Une paire encore
en calcul peut revenir alors que l’image précédente était sur CPU.

- Dans `desktop/src/work.rs` et `session/preview.rs`, invalider les requêtes
  incompatibles lors de chaque bascule, y compris celles en vol. Contrôler
  le mode au retour. Publier ensemble fond, couche supérieure et titre.
- Dans `Monitor.qml` et le pont Qt, conserver la dernière image complète
  jusqu’au remplacement. Revenir au CPU à la perte d’une surface, d’un
  périphérique ou du shader. Libérer les ressources sur le bon fil.
- Forcer un retour tardif après désactivation, une recherche en sens
  inverse et une recréation de fenêtre pendant un fondu. Rejouer aussi les
  combinaisons non accélérables avec masques, effets et titres.

**Acceptation** — aucun fond isolé, flash noir parasite, blocage ou résultat
périmé. Le mode indiqué correspond à l’image affichée. Toute interruption
de la voie Intel pendant sa mesure nominale invalide le passage concerné.

### 2.1 · Retrouver ses médias après réouverture

Dans `desktop/src/session.rs`, `session/jobs.rs` et `host.cpp`, les
512 premières entrées occupent la file des vignettes. L’analyse audio
est déclenchée après succès de la vignette. Les dimensions proposées
par `ProjectDialogs.qml` à la première insertion dépendent de l’import
en mémoire.

- Donner priorité aux sources visibles et sélectionnées, avec éviction
  par budget en octets, dédoublonnage des demandes et protection contre
  les retours d’une ancienne session. Découpler l’enveloppe PCM de la
  vignette vidéo. Éviter les accès au disque pour chaque rafraîchissement Qt.
- Recharger à la demande les dimensions utiles, rotation et aspect du pixel
  à partir de l’original identifié. À la première insertion, expliquer ce
  que change l’adaptation des dimensions et conserver cadence et son.

**Acceptation** — importer un portrait VFR, enregistrer le chutier vide de
plans, rouvrir, insérer et vérifier l’offre de format, puis annuler et
rétablir. Avec 513 entrées au minimum, chercher la dernière, changer le
tri, défiler dans les deux sens et relier une source déplacée. L’image
et l’onde attendues finissent par apparaître sans gonflement continu du
cache. Une vignette défaillante laisse l’analyse audio disponible.

### 2.2 · Garantir la même intention de couleur et de temps

La sonde de `media/src/probe.rs` identifie notamment la matrice et les
transferts HDR. Le chemin SDR de `media/src/lib.rs` renseigne la matrice
avant une composition Rec.709. Vérifier explicitement les autres paramètres.

- Définir la politique des primaires, de la plage et du transfert pour
  l’original, le proxy, la vignette, les instruments, le moniteur et l’export.
  Normaliser les profils pris en charge une seule fois. Documenter les
  hypothèses sur entrée non balisée. Signaler les cas incompatibles.
  Conserver l’accord explicite de conversion HDR vers SDR.
- Créer des mires indépendantes avec noir, gris, blanc, couleurs saturées,
  transparence et motif d’un pixel. Couvrir BT.601, BT.709, sRGB et BT.2020
  SDR, plage complète et limitée, rotation et pixels non carrés. Vérifier
  les bords sur fond clair et sombre. Invalider les anciens proxies si la
  recette change. Conserver l’original pour les sources avec alpha.
- Vérifier VFR à origine non nulle, PTS dupliqués, trou ou index corrompu,
  retour arrière, image tenue, vitesse négative et coupe sur rampe. Un
  déplacement périme les recherches précédentes. L’image exacte reprend
  le dernier PTS de présentation admissible. L’export utilise l’original.

**Décision d’architecture à fermer avant le gel.** Les lecteurs FFmpeg
persistants constituent la référence. Les métadonnées de développement
libav ne sont pas détectées par `pkg-config` ici. Avec le SDK approprié,
comparer un processus isolé lié à libavformat/libavcodec sur les mêmes
sources longues. Vérifier propriété des contextes, fin de flux, vidage,
annulation, pixels, PCM, p95 et mémoire. Consigner dans les décisions
l’adoption ou le maintien motivé des lecteurs actuels. Garder la référence
tant que l’équivalence et l’intérêt mesuré du changement restent à établir.
L’accélération de décodage VA-API et le GPU dédié sont des essais séparés.

### 2.3 · Préparer la campagne physique avant de mobiliser le poste

| Écart actuel | Travail à faire | Test avant campagne |
|---|---|---|
| `scripts/check-native.py` reconstruit le pilote de test dans la cible partagée et pilote Qt hors écran | Copier et identifier le pilote de validation dans le dossier d’essai avant le retour aux binaires de production. Permettre de le viser explicitement pour les gestes et le glissement natifs | Lancer les gestes puis vérifier les empreintes des deux exécutables de production et l’absence de QtTest dans le paquet |
| `scripts/check-playback.py` génère du 25 i/s pendant au plus 120 s. Le témoin NTSC de `media/tests/ntsc_media.rs` détruit ses sources après essai | Partager un générateur temporaire de projet NTSC autonome, lisible par le studio et la CLI. Prévoir préroulage et repères séparables pour les deux pistes | Retrouver 300 coupes, 20 titres, 17 983 images utiles et 28 801 572 trames PCM, avec un oracle indépendant pour les 120 couples flash et impulsion |
| `scripts/qualify.py` lit des totaux et constats saisis par l’opérateur | Relier la campagne à l’adaptateur réellement actif, au noyau, pilote, écran, alimentation, quantum audio et méthode d’acquisition. Recalculer les écarts depuis les relevés bruts. Séparer mesures et observations humaines | Refuser une capture vide, des positions différentes, un pilote logiciel, un profil changé, un relevé réutilisé et une série partielle |
| Les publications finales et natives créent plusieurs liens successifs | Publier par lot complet ou permettre une reprise vérifiant chaque fichier. Conserver les traces déjà validées et refuser tout fichier étranger | Interrompre entre deux publications de fichiers et reprendre sans remplacement. Tester aussi une interruption entre deux passages physiques |
| Les simulations dpkg s’arrêtent à la 0.9.0, les observations demandent la mise à niveau 0.4 | Ajouter le trajet 0.10.0 vers 1.2.0 et son projet Bibliothèque. Relier la version initiale, les projets et le paquet essayé au relevé | Préserver les trajets 0.4, 0.7, 0.8 et 0.9 puis vérifier la dernière préversion, le retrait et la réinstallation |

### 3.1 · Temps de montage et commandes

Le formatteur `Main.qml` arrondit la cadence pour numéroter les images.
Prévoir un choix explicite de numérotation continue ou compensée
à 30 000/1 001 i/s, commun au transport, aux bornes et à la CLI.
Tester les images 1 799, 1 800 et 17 982 et le retour à l’indice initial.
En mode compensé, la première minute saute les deux premiers numéros,
la dixième conserve le numéro zéro. La numérotation ne déplace aucune
clé, coupe, trame PCM, valeur PTS ou borne SRT.

Réutiliser les groupes atomiques du contrôleur pour les opérations de pile.
Le collage entre plans reprend `EditEffects::Replace` avec nouveaux
identifiants, conserve les activations et l’ordre, et confirme le remplacement
d’une pile existante. Vérifier verrou, limite de huit, annulation et refus
d’une révision périmée. Garder le réglage de base indépendant de la pile.

### 3.2 · Montage et animation dans la même fenêtre

- Dans `Timeline.qml`, le pointage d’éléments superposés retient le dernier
  titre rencontré. Permettre de choisir chacun des éléments présents à
  l’instant courant au clavier et au pointeur. Tester **Bibliothèque**
  avec le titre animé, la légende numérotée, une forme et une instance.
- Conserver position, sélection, échelle temporelle et cadre du moniteur
  en passant de Montage à Animation. Rendre accessibles les alternatives
  numériques des poignées, le déplacement de plusieurs clés, l’inversion,
  le collage d’une interpolation entre durées et la vitesse XY.
- Vérifier la priorité à la saisie de texte, le focus après annulation,
  les menus contextuels, les lecteurs d’écran, les contrastes et l’absence
  de commandes inaccessibles. Traduire les refus bloquants avec paramètres,
  en priorité import, projet, verrou, sortie et reprise.
- Rejouer les cinq dispositions existantes, ajouter 1 920 × 1 080, vérifier
  1 366 × 768 et 1 100 × 700 à 100, 125 et 150 %, puis 680 × 450 à 100 %.
  Capturer vide, projet, geste, erreur et retour au repos. Viser 4,5 pour 1
  pour le texte courant. Vérifier les coordonnées de sélection à 150 %.

### 3.3 · Parcours de bout en bout

Conserver les huit films historiques et l’extrait de 50 images comme
références séparées du parcours Qt. Exécuter le trajet simple avec les
mires de référence puis le trajet avec source VFR réellement déplacée.

| Étape utilisateur | Preuve de réussite |
|---|---|
| 1. Importer deux plans locaux, dont un sonorisé | Apparition progressive, offre de format, erreur isolée, relance possible, aucune modification des fichiers |
| 2. Marquer I/O, insérer, écraser, déplacer et rogner | Sortie affichée inclusive, propagation explicite et conforme à l’aperçu, roll, slip et slide, décalage audio par Alt puis resynchronisation, verrous respectés |
| 3. Couper et écouter en boucle une seconde de chaque côté | Distinguer couper ici et au curseur, retrouver transitions, mix et automations après annulation. Sur Horizon à 4 s, le plan B et le PCM changent ensemble |
| 4. Éditer le titre du moniteur à la courbe | Vérifier les trois hauteurs de référence avant modification, subdivision Bézier sans saut, poignées et saisie numérique. Réappliquer puis annuler les 35 entrées de la bibliothèque, protéger les clés masquées |
| 5. Grouper puis rendre une instance indépendante | Temps local et global visibles, impact sur les occurrences annoncé, cycles refusés, parents, objets nuls, ancre, caches alpha, masque progressif, flou et fusion corrects |
| 6. Décliner en 16/9, 9/16 et carré | Cadrage animé, guides et zones sûres hors export, sous-titres SRT conservés, instruments de couleur cohérents et son inchangé |
| 7. Exporter en continuant à monter, rouvrir et relier | Instantané inchangé, comparaison au moniteur, copie autonome ouverte sans dossier source. Le lien réparé rétablit les mêmes images et trames audio |

## 4. Figer un candidat reproductible

### Avant la construction

1. Rejouer les lots 1 à 3 sur une préversion interne. Effectuer un premier
   essai matériel court dès que le poste est accessible afin de déceler les
   erreurs de pilote, de son et de capture avant la longue campagne.
2. Stabiliser d’abord la référence Rust 1.99.0, édition 2024, CXX-Qt 0.10,
   Qt 6.10.2 et FFmpeg 8.0.1. Enregistrer les versions des outils de
   traduction et de compilation de shaders, vérifier le shader embarqué.
   Vérifier chaque bloc `unsafe`, la frontière CXX, la durée de vie des
   emprunts, la destruction et la remontée des erreurs. Confirmer les
   licences, ressources et notices sur l’archive extraite.
3. Retirer du suivi Git le seul cache Python identifié dans
   `scripts/__pycache__/` et ignorer les futurs fichiers générés. Préparer
   une vérification automatique à chaque intégration, avec formatage,
   Clippy, tests métier hors affichage, contrats, tests Python et traductions.
   Réserver les essais lourds à une file sérialisée.
4. Vérifier la version `1.2.0` dans Cargo, le verrou, les deux exécutables,
   Debian et AppStream. Conserver le statut de développement avant validation. Finaliser
   guides FR/EN, notes de version, compatibilité, limites et récupération.
   Utiliser un dossier de livraison isolé par tentative et une référence
   Git immuable. Le statut public reste en attente de qualification.

### Ressources et régressions

Utiliser une cible Cargo partagée par intégration, sans compilation
incrémentale lourde. Mesurer l’occupation réelle de la cible, des caches,
de la file et du dossier temporaire. Conserver un seul export de test à
la fois et générer les mires à la demande. Nettoyer exclusivement les
fichiers de la campagne après transfert et vérification de ses relevés.

Comparer à qualité identique, à froid puis à chaud, avec au moins cinq
passages alternés pour les comparaisons. Conserver traces monotones,
médiane, p95, p99, maximum, dépassements, abandons, RAM et mémoire graphique.
Rejouer les 35 entrées, une pile de huit, un flou, des masques, des
occurrences imbriquées et un export en parallèle de l’édition. Mesurer
la recherche exacte séparément du proxy. Le temps de calcul d’un effet
isolé ne permet pas de déduire la cadence d’un montage.

Tester la pression mémoire et disque sur le poste, y compris un profil
limité à 16 Gio si disponible. Mesurer les enveloppes initiales de 512 Mio
d’images CPU et 384 Mio GPU, les surfaces en retrait et les images en avance.
Exercer quotas, éviction et refus sans purge générale. Après chauffe et
30 cycles, vérifier le plateau RSS et GPU, les descripteurs, les fils et
la disparition des tâches. Investiguer toute croissance persistante.

### Séquence de qualification

Les commandes ci-dessous incluent les extensions du lot 2.3. Utiliser un dossier de preuves neuf hors des sources emballées,
la même cible Cargo et le même répertoire de travail durant la campagne.

```sh
python3 -B scripts/release_info.py
RUST_TEST_THREADS=3 python3 -B scripts/qualify.py --prepare mesures-1-essai-01
python3 -B scripts/qualify.py --finish mesures-1-essai-01
python3 -B scripts/qualify.py --software mesures-1-essai-01
python3 -B scripts/package.py --proof mesures-1-essai-01
```

Deux contrôles d’intégration supplémentaires utilisent des ressources
conservées en dehors d’un clone neuf. Les mainteneurs disposant du dossier de
conception peuvent vérifier les oracles avec `python3 -B ../outils/verifier.py`.
La simulation `python3 -B scripts/check-upgrade.py` utilise les paquets historiques
et leurs empreintes dans `dist/`. Conserver les preuves hors de l’archive
produite par `scripts/sources.py` et du suivi Git.

La préparation exécute formatage, lint, tests Rust et Python, catalogue
anglais, mesures, gestes, films et recherches. Elle restaure les exécutables
de production. La seconde étape mesure lecture, captures et exports. Le
paquet doit provenir de ces exécutables vérifiés. Contrôler le lanceur,
AppStream hors ligne, l’absence de chemins privés et de bibliothèques de test.

**Reprise.** Une préparation interrompue après les tests se reprend avec
`--resume` sur ce même dossier. Un lot incomplet est rejoué en entier.
Si les sources exécutables ou leurs empreintes changent, démarrer une
nouvelle campagne. La documentation entre dans l’archive et son empreinte
dans le paquet. Toute modification après emballage impose un nouveau paquet
et une nouvelle recette de ce paquet. Garder le bilan final et les mesures
du poste à côté de la livraison pour éviter de modifier les octets validés.

## 5. Recette sur le même poste Ubuntu

**Préparation.** Vérifier l’accès effectif au bureau, à la carte Intel
intégrée, à la sortie ALSA, au support de capture et à un environnement
Ubuntu 26.04 amd64 jetable pour l’installation. Le poste expose actuellement
une entrée Wayland et aucun répertoire `/usr/share/xsessions/`. Prévoir une
session Xorg de test sur ce poste pour couvrir le critère X11. Consigner
séparément une exécution XWayland. Conserver les exigences actuelles tant
que la matrice de prise en charge n’a pas été modifiée explicitement.

1. **Lecture.** Exécuter `python3 -B scripts/qualify.py --native mesures-1-essai-01`
   sur deux sources H.264/FLAC et un titre à 1 920 × 1 080. Alterner cinq
   paires CPU et QRhi Intel, ordre inversé une paire sur deux. Après 50
   images de chauffe, chronométrer 60 s par passage. Contrôler le vrai
   adaptateur, les trames envoyées et entendues, le quantum, les erreurs
   de délai et les interruptions ALSA. Un passage échoué reste visible
   dans le bilan. Les dix passages doivent réussir individuellement.
2. **Synchronisation physique.** Lire le montage NTSC de dix minutes sur
   le même poste. Acquérir lumière de l’écran et son sur une base de temps
   commune étalonnée, à faible volume. Conserver 60 écarts signés par
   piste, toutes les dix secondes. La piste B commence sept images plus
   tard et son audio ajoute 240 trames de retard. Rapporter séparément
   ce décalage intentionnel, les mesures brutes et la dérive. Rejeter
   un repère manquant ou une mesure hors du seuil du tableau initial.
3. **Image.** Comparer le mélange CPU et la surface QRhi avant guides à
   échelle 1:1, même indice, PTS, durée, profil et transfert. Calculer en
   lumière linéaire et appliquer le même encodage de comparaison sur 8 bits.
   Conserver effectif, écarts et images fautives. Tester en plus perte du
   contexte, recréation de fenêtre et reprise CPU sous pression.
4. **Gestes et accessibilité.** Reprendre les 100 gestes et 100 recherches
   sur le bureau, en distinguant événement Qt, présentation et réponse
   visible sur l’écran. Rejouer le parcours au clavier puis au pavé tactile,
   avec Orca, les deux langues, deux échelles d’affichage, fenêtre déplacée,
   maximisée puis restaurée. Contrôler le retour du focus après erreur.
5. **Installation et récupération.** Dans l’environnement isolé et avec
   autorisation, installer le paquet identifié, vérifier lancement GNOME,
   icône unique, épinglage, raccourci facultatif, ouverture sans projet
   et sans réseau. Vérifier mises à niveau depuis 0.4.0 et 0.10.0, retrait
   et réinstallation. Vérifier les projets et médias par empreinte. Tester
   la reprise après coupure contrôlée et redémarrage sur le volume d’essai.

Rassembler les dix traces natives et les [observations attendues](STABILISATION.md)
dans le dossier de qualification. Joindre les références des acquisitions,
les versions des outils, les écarts et la décision sur chaque anomalie.
Conserver hors de la distribution les chemins personnels, prises privées et
traces non expurgées. Aucune valeur simulée ne valide un essai physique.

## 6. Décision de sortie et retour arrière

**Suspendre la sortie** en cas de perte de données, écrasement, récupération
non fiable, export faux, image ou son manquant, régression reproductible
du parcours essentiel, seuil obligatoire manqué, preuve manquante ou
différence entre paquet essayé et paquet proposé. Un défaut corrigé
reçoit un test de régression et une nouvelle preuve sur le candidat.
Les limites mineures restantes sont documentées avec leur impact et la
décision de les accepter ou de les corriger.

Après vérification intégrale, utiliser la clé explicitement désignée par
le responsable. Vérifier son empreinte publique complète par un canal
indépendant. Les commandes de signature et la publication demandent une
autorisation séparée.

```sh
python3 -B scripts/qualify.py mesures-1-essai-01
python3 -B scripts/distribution.py --proof mesures-1-essai-01 --key "$EMPREINTE"
python3 -B scripts/check-release.py --test-source --signer "$EMPREINTE"
```

Le manifeste signé actuel couvre le paquet et l’archive. Prévoir un bilan
de qualification expurgé signé séparément, mentionnant les empreintes des
deux fichiers, la révision Git, les résultats et les limites. Vérifier
les sources extraites, le paquet, les notices et les signatures depuis
un environnement indépendant. Associer ensuite l’étiquette de version à la révision
exacte validée et publier seulement sur autorisation.

**Si un défaut critique est découvert après diffusion**, suspendre la
diffusion concernée, conserver les rapports et la dernière version testée.
Vérifier la compatibilité des projets avant tout retour à une version
antérieure. Restaurer sur copie si nécessaire. Livrer le correctif sous
une nouvelle version avec ses propres preuves, sans remplacer la livraison précédente.
