# GenMovie Maker · qualification de la version 1.2.0

La version 1.2.0 est en développement. L’éditeur utilise Qt Quick,
le moteur Rust, le compositeur CPU, FFmpeg et une horloge ALSA quand une
sortie est disponible. La [recette logicielle](VALIDATION.md) décrit les
mesures sur CPU. Les contrôles physiques et la signature restent ouverts. Le
[plan détaillé](PLAN.md) présente les critères par domaine.

## Critères et suites

| Lot | Acquis dans la préversion | Vérification restante |
|---|---|---|
| Document et reprise | Schéma 7, migration sur copie, journal borné, sauvegarde et ouverture en tâche de fond, abandon explicite de la branche et récupération après indisponibilité des manifestes | Tester la coupure de stockage sur un volume de test et la récupération après redémarrage du poste. |
| Montage et mouvement | Pistes V/A et calques imbriqués, propagation, copies, gain et coupe par instance, transformations, caches graphiques, 12 modèles de mouvement, catalogue de 23 effets et vitesse XY | Éprouver le geste au pavé tactile et les performances de plusieurs occurrences sous charge. Les définitions utilisent la grille commune du projet. |
| Médias | Index PTS, lecteurs FFmpeg persistants sur les coupes, enveloppes PCM, saisie des bornes source, transparence, contrôle du volume de sortie et vérification des pistes | Évaluer la voie directe libavformat et libavcodec avec les en-têtes de développement FFmpeg 8. Comparer les recherches, la mémoire et l’annulation aux oracles VFR et PCM sur des rushes longs. |
| GPU | Référence CPU, shader de mélange linéaire Qt Quick pour deux sources simples et un titre, repli logiciel | Vérifier les pixels sur le GPU Intel. Mesurer les transferts, la destruction sur le fil graphique, la perte du périphérique et la recréation de la fenêtre. |
| Lecture | Plage de travail et boucle, compteurs monotones, signal de présentation Qt, contrôles du délai ALSA et repli logiciel | Sur le même poste, alterner cinq essais par compositeur CPU et Intel intégré avec sortie ALSA réelle. L’essai NVIDIA éventuel reste séparé. |
| Interface | Barre intégrée, passage entre les dispositions, chutier au clavier, édition et annulation par gestes QtTest, sauvegarde avant changement, catalogues FR/EN et aide bilingue de la CLI | Vérifier le clavier, Orca, Wayland et X11 sur un bureau réel. Remplacer progressivement les erreurs internes non typées encore en français par des diagnostics traduisibles. |
| Livraison | Paquet local, sources, notices, vérification hors ligne et mise à niveau simulée | Effectuer un cycle complet sur une installation Ubuntu 26.04 amd64 distincte. Contrôler GNOME, épinglage, icône unique, raccourci facultatif, projets conservés et signature vérifiée indépendamment. |

## Vérifier la fenêtre sur le bureau

Rejouer les gestes suivants dans les sessions GNOME Wayland et X11 du poste
de recette. Consigner le compositeur, les écrans, leur échelle et les résultats.

1. Lancer depuis le menu des applications. Contrôler le nouveau G dans le
   dock, une seule entrée dans le sélecteur et une seule barre de titre.
2. Glisser le nom du projet vers un bord puis sur un second écran à une
   autre échelle. Vérifier l’ancrage, les quatre coins, les quatre côtés,
   les dimensions minimales et la restauration par double-clic.
3. Vérifier la réduction, le retour depuis le dock et la fermeture par
   **Alt+F4**. Annuler le sélecteur de dossier après **Enregistrer sous…**,
   puis reprendre le montage. Tester aussi un dossier non accessible.
4. Avec Orca, parcourir le bandeau, les zones par **F6** et **Maj+F6**, le
   chutier par **Ctrl+F** et son menu par **Maj+F10**. Vérifier le nom
   des contrôles, le focus visible et le retour depuis le moniteur agrandi.
5. Avec **Ctrl+M**, rechercher un mouvement, vérifier la lecture de ses
   propriétés en conflit et le retour du focus après **Échap**. Sur un rush
   1080p, comparer la lecture des effets de pellicule à leur export, relever
   la cadence et contrôler le repli logiciel sur le poste Intel.
6. Dans **Mouvement**, [marquer les images 75 à 124](PLAGE.md). Vérifier
   la lecture du premier et du dernier repère par Orca, puis ajuster les
   deux poignées au pavé tactile à 125 et 150 %. Sur ALSA, écouter la
   première impulsion, le passage du raccord et dix retours de boucle.
   Comparer à l’extrait Matroska. Refaire avec l’image 100 seule et une
   boucle de plus de trois secondes. Noter tout trou, clic ou dérive et
   la position après **K** puis après une lecture complète.

## Dossier de mesures

Depuis la racine du dépôt, avec les outils du [guide](../CONTRIBUTING.md), choisir un nom
de dossier neuf. L’enregistrement exécute la suite logicielle complète,
rétablit les exécutables de livraison et crée le relevé pour ce code.

```sh
python3 -B scripts/qualify.py --record mesures
python3 -B scripts/qualify.py --software mesures
```

Pour répartir les essais entre deux commandes, utiliser `--prepare` puis
`--finish` à la place de `--record`, avec le même dossier de mesures et la
même cible Cargo. La première commande lance les tests, les gestes, les
neuf films, le témoin NTSC et les recherches UHD. Le montage NTSC est
rouvert dans la CLI pour vérifier les 120 couples flash et impulsion après
un préroulage de 60 images. La commande copie le pilote dans
`mesures/pilote-qt-test`, rétablit les exécutables de livraison et consigne
les trois empreintes dans `prepared.json`. Garder la copie du pilote avec
les preuves de travail pour les gestes sur le bureau. Elle ne fait partie
ni des binaires de production ni du paquet Debian.
Si cette première étape s’interrompt après les essais métier, reprendre avec
`python3 -B scripts/qualify.py --resume mesures`. Chaque lot complet est
réutilisé après comparaison du code, du système, des binaires de test et
des traces. Un lot inachevé est rejoué en entier. Si les sources ont changé,
recommencer dans un dossier neuf.

La commande `--finish` relit ces empreintes, celles du code et des premières traces
ainsi que la version du système, le noyau et l’architecture. Elle effectue
la lecture chronométrée, les captures et les dix exports dans une nouvelle
série. Une interruption pendant ces essais permet de relancer `--finish`
avec les mêmes exécutables. Si la série est déjà validée dans `final/`, la
reprise contrôle les sept fichiers et rétablit les liens manquants sans
refaire les exports. Elle refuse un fichier étranger, y compris si ses
octets sont identiques. Une modification du code impose de recommencer
avec un dossier neuf. Seul le relevé final peut accompagner le paquet.

Le fichier `software.json` identifie les deux exécutables, le pilote QtTest,
la version, le code et sept fichiers de mesures. Les textes de documentation
sont exclus de l’identité du code. Leur contenu est contrôlé avec l’archive
complète à la livraison. Une modification du code impose un nouvel essai.
Ces fichiers locaux permettent de détecter les incohérences. La validation
de leur provenance relève de l’opérateur.

Les seuils logiciels sont p95 ≤ 33 ms pour 100 gestes sur 2 000 plans,
p95 ≤ 100 ms pour 100 recherches alternées en proxy UHD chaud et au moins
1 485 images à temps sur 1 500. Un changement de binaire, un film sans ses
sept comparaisons ou une série de dix exports incomplète empêche la validation.

La trace `scrub.csv` conserve le temps du geste jusqu’à l’échange de
l’image Qt et cinq durées internes en microsecondes. Le code de contrôle
associe chaque résultat à sa requête et à son image. Il refuse un relevé
absent ou dupliqué, une colonne manquante, une durée négative et toute somme
incompatible avec le temps de publication. Les valeurs sont tronquées à la
microseconde sur les bornes, puis comparées au total arrondi par Qt.
Un seul écart de 1 µs est donc admis sur la somme. Le pilote attend
`frameSwapped` sans suspendre le traitement des événements de la fenêtre.
Voir la [comparaison avec le pilote historique](VALIDATION-0.12.md#contrôle-complémentaire-de-la-recherche-uhd).

## Mesures sur le poste équipé

Suivre la [recette native](RECETTE-NATIVE.md) sur le même poste Ubuntu.
Les dix lectures alternées, le pilote QtTest isolé et le témoin NTSC doivent
utiliser le même profil matériel. Préparer les acquisitions physiques
**avant** le premier passage. Les impulsions sont audibles. Commencer
avec un niveau de sortie bas. Le contrôle automatique recalcule les seuils
depuis les relevés. La provenance des captures et les constats du bureau
relèvent de l’opérateur.

Pour une vérification courte de la voie GPU et du son avant la campagne,
on peut lancer sur le bureau équipé

```sh
python3 -B scripts/check-playback.py --hardware --compressed --compositor qrhi --seconds 10
```

Ce diagnostic ne compte pas dans les dix mesures. L’accès aux compteurs
de rendu du processus et à une sortie ALSA est nécessaire.

## Préparer une livraison stable

Rejouer les mesures avec la version candidate et construire le paquet depuis
les mêmes sources avec `python3 -B scripts/package.py --proof mesures`.
Ce contrôle logiciel précède les mesures sur le matériel. L’installation
de test doit utiliser le paquet dont les empreintes ont été vérifiées.
Installer et essayer ce paquet sur le poste de test,
puis compléter les preuves. La qualification globale s’arrête au premier
manque. La signature de publication requiert la clé explicitement choisie
par le responsable de livraison, disponible dans son trousseau local.

```sh
python3 -B scripts/qualify.py mesures
python3 -B scripts/distribution.py --proof mesures --key "$EMPREINTE"
python3 -B scripts/check-release.py --test-source --signer "$EMPREINTE"
```

Vérifier l’empreinte publique complète par un canal indépendant. Aucun
script ne téléverse le paquet, ne demande une clé privée ni ne procède à
une installation sur la machine hôte.

## Après la qualification · neuf études

La 1.2.0 vise le périmètre « version utilisable ». Les neuf études ci-dessous
restent reportées après la qualification sur le poste de référence. Pour chaque sujet, conserver un fichier
de référence, un rendu CPU, les mesures du coût mémoire et temporel, le
comportement sur média absent et les effets sur la compatibilité des projets.


| Fonction | Dépendance ou coût à mesurer avant de l’activer |
|---|---|
| Stabilisation | Lecture des images voisines, passe d’analyse CPU, recadrage utile et dérive aux coupes |
| Suivi de points | Propagation avant et arrière, coût par point, correction et annulation des pertes de suivi |
| Rotoscopie assistée | Mémoire des masques temporels, propagation et retouche manuelle par forme |
| Multicaméra | Horloge commune, décodages simultanés et proxies, erreur de synchronisation à chaque coupe |
| Texte par caractère | Mise en forme typographique et nombre de glyphes animés, conservation du rendu des titres existants |
| Bruitage en direct | Entrée audio, latence aller-retour, compensation et gestion des prises |
| HDR | Chemin 10 bits, métadonnées, écran adapté et comparaison du signal. L’import actuel propose une conversion SDR explicite. |
| Profondeur 2,5D | Transformations projetées, précision des sélections et coût par calque avec repli CPU |
| OTIO | Équivalence des temps rationnels et rapport de pertes par propriété lors des allers-retours |

Ces neuf fonctions restent des études. L’application n’annonce aucune de ces capacités comme disponible.
