# GenMovie Maker 0.12.0

Un éditeur vidéo local pour Ubuntu amd64. La fenêtre Qt Quick et l’outil de
rendu en ligne de commande partagent le même document Rust. La première
ouverture charge **Horizon**, un projet de huit secondes avec deux paysages
animés, une coupe à quatre secondes, des impulsions de repérage stéréo et un
titre. **Mouvement** reprend ce montage et anime les sept propriétés du
titre et du premier plan. **Superposition** ajoute une seconde paire image/son,
un décalage audio et un fondu. **Portrait** recadre ce montage pour un écran
vertical avec deux clés et une variante carrée. Les quatre démos fonctionnent
sans média externe.

Cette préversion cible Ubuntu 26.04 amd64. Voir le [suivi de la version stable](docs/STABILISATION.md)
pour les essais sur GPU, sortie audio et bureau GNOME encore nécessaires.
Le code original est distribué sous [GPL-3.0-only](COPYING).

![Barre de GenMovie Maker, chutier, programme, inspecteur et pistes de Superposition](docs/studio-0.12.png)

[Animations et effets](docs/EFFETS.md) · [Démarrage en anglais](docs/QUICKSTART.md) · [Validation et limites](docs/VALIDATION.md) · [Conception](docs/DECISIONS.md) · [Moteur média](docs/MEDIA.md) · [Dépendances](docs/DEPENDANCES.md)

## Vérifier un extrait dans la 0.12

Avec `./run.sh --motion`, appuyez sur **X** pour marquer le plan sous
la tête, puis ouvrez **Plage** avec **Ctrl+Maj+G**. Entrez **75** et
**124**. Choisissez **Boucle** pour écouter une seconde de chaque côté
du raccord. **Espace** ramène au point de départ. **Ctrl+E** prépare
l’export de ces 50 images, son et titres compris.

Le [guide de la plage de travail](docs/PLAGE.md) détaille les poignées,
la saisie précise et la vérification d’un extrait sans perte. Les repères
restent locaux à la fenêtre. La version 0.12 conserve le schéma 7.

### Autres gestes utiles

- Pour parcourir les rushes, déplacez la tête de lecture sur un plan
  avec proxy. Le moniteur retrouve les pixels de l’original à l’arrêt.
- **Ctrl+O** vérifie les originaux en arrière-plan. Si un fichier a changé,
  choisissez le plan à retrouver ou ouvrez le projet en lecture seule.
- **Alt+T** présente les calques qui se superposent à la tête de lecture.
  Les flèches et Entrée permettent de sélectionner un titre ou une forme,
  ou d’ouvrir une composition. Le bouton **T** donne accès au même choix.
- Dans **Effets**, copiez une pile, sélectionnez un autre plan et collez-la.
  Les intensités, l’ordre et les désactivations suivent la copie.
- **Ctrl+G** accepte un numéro d’image ou un code temporel. Aux cadences
  30 000/1 001 et 60 000/1 001, le bouton **NDF/DF** change la numérotation.
  À 30 000/1 001, l’image 1 800 porte le code `00:01:00;02` en mode DF.
  Les images et leurs positions dans le montage restent identiques.
- **Ctrl+E** indique l’espace disponible sur le volume choisi et le poids
  estimé du fichier avant de lancer le rendu.

## Essayer la version locale

Commandes à lancer depuis ce dossier `app/`. Le lanceur utilise l’exécutable
optimisé déjà construit ou celui du paquet installé. Il ne modifie pas le système.

```sh
./run.sh --project dist/Bibliotheque
./run.sh --portrait
./run.sh --multitrack
./run.sh --motion
./run.sh --language en --multitrack
./run.sh --demo
./run.sh --project "/chemin/vers/Mon projet"
```

Sous Ubuntu 26.04, en cas de problème avec le pilote graphique, essayer
`QT_QUICK_BACKEND=software ./run.sh`. Le rendu des pixels vidéo est effectué
sur CPU par défaut. Avec `--compositor qrhi`, la lecture peut mélanger deux
pistes simples et un titre sur le GPU d’un bureau OpenGL ou Vulkan.
L’indication **CPU** ou **QRhi** suit l’image affichée. Les arrêts, les effets
complexes et les exports conservent le calcul de référence sur CPU.
Cette option attend une qualification sur le pilote Intel.

**Projet → Langue / Language** change la langue
de l’interface au prochain démarrage. `--language fr` ou `--language en`
s’applique au lancement en cours. L’outil de rendu accepte aussi cette option.
Certains détails d’erreur du moteur et des bibliothèques restent en français.

## Animer un sujet et donner une texture à un plan

Le projet modifiable **Bibliothèque** dans `dist/Bibliotheque` présente
les 30 nouveautés sur 30 plans de deux secondes. L’[exemplaire
d’origine](docs/Bibliotheque.json) est fourni dans les sources et le paquet.
Copiez-le sous le nom `project.json` dans un dossier vide pour repartir
de zéro. La vidéo `dist/genmovie-maker-0.10.0-bibliotheque.mp4` présente
les mêmes réglages avec un volet de comparaison et 30 chapitres.

Dans **Superposition**, sélectionnez un plan puis ouvrez **Modèles**
avec **Ctrl+M**. Choisissez **Mouvement → Zoom avant**, puis **Tout**
et **Appliquer**. Les clés apparaissent dans l’éditeur de courbes.

Ouvrez de nouveau la bibliothèque et choisissez **Pellicule → Fuite de
lumière**. Déplacez la tête de lecture de l’exemple, comparez avec
**Original**, puis choisissez **Ajouter l’effet** pour voir le résultat
sur votre plan. **Ctrl+Z** annule chaque ajout séparément.

Sélectionnez ensuite un nouveau titre ou une forme et essayez
**Apparition en douceur** dans **Mouvement**. Le titre **HORIZON** de
la démo a déjà des clés. Sur ce titre, vérifiez les propriétés indiquées
avant de choisir **Remplacer les clés**.

![Choix de la fuite de lumière sur la scène d’exemple](docs/bibliotheque-0.10.png)

Le [guide des 30 nouveautés](docs/EFFETS.md) détaille les 12 mouvements,
les 10 nouveaux réglages de couleur et les 8 finitions. Il propose trois
recettes de montage et indique le coût mesuré par image sur CPU.

## Prendre en main la fenêtre

Le bouton à trois traits à côté du [logo](docs/logo-0.8.png) ouvre
**Projet**. Le bandeau indique le nom du film et son état. Survolez ce nom
pour lire le chemin du dossier. **F2** renomme le projet. Faites glisser le
nom ou un espace libre du bandeau pour déplacer la fenêtre. Un double-clic
l’agrandit ou la rétablit. Les bords et les coins ajustent sa taille.

Sur un écran étroit, le nom de la disposition ouvre la liste des trois
espaces de travail. Le chutier et l’inspecteur partagent alors la place
disponible. Élargir la fenêtre restitue les panneaux précédents. Déplacez un
séparateur à la souris ou avec les flèches lorsqu’il a le focus. Un double-clic
sur ce séparateur rétablit sa dimension par défaut.

Cliquez sur le compteur pour rejoindre une **image** de la séquence, à partir
de zéro. **K** suspend la lecture à l’image courante. **Espace** pendant la
lecture revient au départ. Avec **F11**, les poignées et les pistes
s’effacent et les commandes de lecture restent accessibles dans le bandeau.
Appuyez de nouveau sur **F11** pour retrouver le montage.

![Vue compacte de Mouvement](docs/compact-0.12.png)

## Un premier montage

1. Lancez **Mouvement** ou choisissez **Projet → Démonstrations → Mouvement**.
   À l’image 50, glissez le titre **HORIZON** en diagonale. Deux clés sont
   créées sur X et Y. **Ctrl+Z** annule le geste entier.
2. Choisissez **Animation**, déplacez une poignée de la courbe orange et
   comparez le mouvement. Les modes Maintien, Linéaire, Douce et Bézier
   déterminent la sortie de la clé de gauche. Les dispositions **Essentiel**,
   **Montage** et **Animation** mémorisent la taille et la visibilité des panneaux.
3. Revenez en **Montage**. Placez la tête à l’intérieur d’un plan et appuyez
   sur **S**. L’audio lié est coupé au même instant. Annulez puis cherchez
   « raccord » dans **Ctrl+P** pour écouter en boucle une seconde de chaque côté.
4. Appuyez sur **Ctrl+S** et choisissez un dossier vide. **Ctrl+E** prépare
   l’export dans un nouveau fichier. Pour un extrait, marquez d’abord la
   première image avec **I** et la dernière incluse avec **O**. Pendant le
   calcul, vous pouvez poursuivre le montage. La révision exportée reste figée.

## Monter dans une composition liée

Pour ouvrir le résultat du parcours de validation avec ses deux parties
déjà rendues indépendantes, lancez `./run.sh --project dist/Sequence`.
Dans une archive de sources sans `dist/`, copiez le
[manifeste de la démo](docs/Sequence.json) dans un nouveau dossier
sous le nom `project.json`. Les paysages et le son sont générés en local.
La vidéo `dist/Sequence.mp4` permet de voir le résultat sans ouvrir
l’éditeur. Pour repartir de la démo après modification, utilisez une
nouvelle copie du manifeste. La démo archivée est en schéma 5. Utilisez
**Enregistrer une copie** dans un dossier vide pour la modifier en 0.12.

1. Lancez `./run.sh --multitrack`. Placez la tête à l’image 80, puis ouvrez
   **Compositions** au-dessus des pistes ou depuis **Ctrl+P**. Choisissez
   **Nouvelle composition → Imbriquer le montage**. Les deux paires image et son,
   les fondus et le titre sont regroupés dans une séquence.
2. Cliquez sur **Scinder au curseur**. La partie droite commence à l’image 80
   de la définition. Réglez son **Gain de l’instance** à 75 %. La première
   partie conserve son propre gain.
3. Sélectionnez **Ouvrir** pour travailler sur les pistes de la définition.
   Le fil d’Ariane permet de revenir au montage principal. Les modifications
   de contenu sont partagées. **Rendre indépendante** copie la définition
   pour l’instance sélectionnée. Les fichiers vidéo restent en place.
4. Pour déplacer plusieurs calques, ajoutez un **Objet nul** et désignez-le
   comme parent. L’inspecteur règle l’angle horaire, les deux échelles et
   l’ancre en pixels depuis le centre. Les poignées restent orientées selon
   le moniteur, même lorsque le parent est tourné.

![Les deux instances de Superposition dans les pistes et l’inspecteur](docs/composition-0.8.png)

Les compositions partagent la cadence et le cadre source du projet. Les
calques graphiques passent après la pile vidéo. L’import de nouveaux médias
et l’imbrication du montage entier se font depuis le montage principal.

## Décliner le montage en plusieurs formats

Lancez `./run.sh --portrait`, puis **Ctrl+Maj+R**. Le cadre clair montre ce que
verra le public. Le reste de l’image source reste visible pour guider le geste.

![Montage au format vertical dans la démo Portrait](docs/portrait-0.8.png)

1. Dans **Portrait**, les touches **Page précédente** et **Page suivante**
   rejoignent les clés aux images 25 et 75. À l’image 50, le mouvement
   passe par le centre à 110 %. Glissez le cadre, tirez le coin inférieur
   droit ou entrez une valeur. Une modification ajoute ou remplace la clé à
   cette image. **Échap** abandonne le geste et **Ctrl+Z** annule sa validation.
2. Choisissez **Original** pour modifier un titre dans le moniteur. Retrouvez
   le portrait ou le carré dans **Projet → Projet et formats → Variantes de sortie…**. Les changements
   du montage, des titres et du mixage apparaissent dans chaque variante.
   Les coordonnées de l’inspecteur restent celles du montage original. La
   sélection directe du plan ou du titre dans le moniteur s’effectue sur l’original.
3. **Nouvelle** prépare un format parmi les cinq proposés ou une taille paire
   personnalisée. Deux sorties de mêmes dimensions retrouvent le même cadrage.
   On peut enregistrer huit variantes du montage avec 4 096 clés chacune.
   La vue choisie est enregistrée avec le projet. Retirer une variante demande
   confirmation et laisse le montage et les fichiers exportés intacts.
4. Fermez la fenêtre de cadrage et vérifiez les bords du texte avec les guides.
   **Ctrl+E** indique la taille de sortie. L’export conserve le cadrage choisi
   au départ, même si vous changez ensuite de variante.

Le recadrage s’applique après la composition des titres et des sous-titres.
Les éléments trop près du bord peuvent être coupés. La version verticale peut
agrandir les pixels de l’original. Son niveau de détail dépend de la définition
du montage principal.

## Explorer les pistes et les calques

1. Ouvrez **Superposition**. À l’image 50, V2 laisse voir V1. Cliquez sur l’œil de
   V2 pour retrouver le premier paysage seul. **M** coupe le son de cette piste et
   **S** dans son en-tête l’isole. La touche **S** coupe le plan de la piste ciblée.
   Les commandes d’ajout et de ciblage gèrent jusqu’à huit paires vidéo et audio.
2. Ciblez V2 et sélectionnez son plan. **Alt** avec un glissement sur la partie
   audio ajuste le décalage du son. Une trame stéréo vaut 1/48 000 s. Le cadenas
   protège la voie correspondante. Le panneau des pistes permet aussi de régler
   le niveau du mixage et la durée du fondu entre deux plans contigus.
3. Dans **Effets**, essayez un masque elliptique, sa progressivité et une
   fusion. Animez son centre ou la rotation dans **Propriétés**. L’exposition,
   le contraste, la saturation et la température corrigent les couleurs.
   **Ctrl+Maj+H** ouvre les instruments du programme dans le volet gauche.
4. Cliquez droit sur un plan et choisissez **Vitesse à cette image…**.
   Une clé fixe le pourcentage jusqu’à la suivante. 50 % ralentit, 200 %
   accélère et une valeur négative inverse le sens. Le plan conserve sa durée.
   La hauteur du son varie avec la vitesse. **Geler** tient l’image en silence.
   **Inverser le plan** part de la fin de la plage. La vitesse est limitée à
   ±400 %. Le logiciel refuse les parcours qui sortent de la source.
   Retirez le fondu enchaîné avant de modifier la vitesse.
5. Dans **Projet → Importer et créer → Ajouter une forme**, ajoutez une ellipse, puis un titre.
   Dans l’inspecteur du titre, choisissez cette ellipse comme **Cache α**.
   La forme découpe le titre et disparaît de la pile visible. Sa couleur ne
   détermine pas sa couverture. Hors de sa plage le titre devient transparent.
   Ajoutez un **Objet nul** et désignez-le comme **Parent**. Ses déplacements
   animés, sa rotation et ses échelles agissent sur les enfants. La piste T contient
   texte, sous-titres, rectangles, ellipses, tracés de Bézier et objets nuls.
6. Regroupez les éléments liés ensemble dans **Compositions**. Les références
   restent dans leur définition après duplication indépendante. Une opération
   qui laisserait un lien sans cible est refusée.

## Animer un titre ou un plan

| Sélection | Propriétés | Manipulation dans le moniteur |
|---|---|---|
| Titre | Position X, position Y, taille en pixels et opacité | Glisser le texte ou sa poignée en bas à droite |
| Plan | Cadrage X/Y, zoom, rotation, opacité, gain, centre du masque | Glisser l’image, la poignée d’échelle, de rotation ou du masque |

Cliquez sur le nom d’une propriété dans l’inspecteur. **Sans clé**, la valeur
vaut pour toute la pose. Cliquez sur le losange pour créer une clé à la tête
de lecture. Une modification ajoute ensuite une clé ou remplace celle de
l’image courante. Sur un segment, le losange subdivise la courbe en conservant
le mouvement. La croix à côté du nombre de clés propose de garder la valeur
actuelle en désactivant l’animation. Les autres propriétés restent intactes.

- Les champs acceptent la virgule décimale. Utilisez les flèches dans un
  champ ou glissez verticalement sur l’unité. **Maj** affine le réglage.
- **Maj** pendant le déplacement d’un objet contraint le geste à un axe.
  **Alt** suspend l’aimantation. Les repères et la trajectoire restent dans
  le moniteur. Un clic sur un losange de la trajectoire rejoint cette image.
- Dans la courbe, **Ctrl+clic** ajoute ou retire une clé de la sélection.
  **Maj+clic** étend la plage. L’inspecteur permet de saisir un décalage
  temporel et une variation de valeur. **Dupliquer** reprend le décalage
  temporel uniquement. Un clic droit donne accès aux opérations sur les clés.
- Le bouton **Valeur / Vitesse** change l’axe vertical. **Alt+molette**
  sur le graphe modifie son échelle. Le clic droit ou **Ctrl+P** permet de
  revenir à l’échelle automatique. Pour ajuster les tangentes, utilisez la
  vue Valeur. En mode Bézier, les quatre champs numériques règlent les
  coordonnées relatives des deux poignées.
- **Inverser** demande des clés consécutives. Un maintien non constant
  sur plusieurs images ne peut pas être inversé exactement avec ces modes.
  Le projet reste intact si une opération est refusée.

Les clés suivent l’objet déplacé. Rogner une pose masque les clés extérieures
et préserve leur influence sur les images visibles. Réétendez la pose pour
les modifier. Une coupe conserve la phase du mouvement sur les deux morceaux.
Changer l’entrée source seule conserve le temps de l’animation.

## Monter ses propres vidéos

**Ctrl+N** crée une séquence vide. Avec **Ctrl+I**, ajoutez des médias
au chutier pour les parcourir avant de monter. Vous pouvez aussi déposer les
fichiers directement sur le chutier. Un dépôt sur le moniteur ajoute les
plans en fin de piste. Sur la règle de montage, visez la position et la piste.
Si un fichier échoue, les suivants restent traités. Retrouvez, relancez ou
ignorez chaque fichier en erreur dans le chutier. Une entrée HDR exige une
confirmation avant conversion en SDR.

Utilisez les collections pour retrouver les sources inutilisées ou manquantes
et triez-les par nom ou par durée. Dans la liste, **Ctrl+A** sélectionne
les médias visibles, **Ctrl+Espace** ajuste la sélection et **Maj+↑/↓**
l’étend. L’ajout de la sélection en fin de piste respecte l’ordre affiché.
Un seul **Ctrl+Z** retire cette insertion et conserve les médias importés.
Quand les dimensions du premier plan sont connues et compatibles, l’éditeur
propose de les reprendre à l’insertion. La cadence et le son sont conservés.
La proposition revient aussi après la réouverture d’un chutier sans plans.
Elle tient compte de l’orientation et de la forme des pixels. Miniatures et
enveloppes stéréo sont calculées indépendamment en arrière-plan. La file
d’import accepte 512 fichiers par lot. Vous pouvez ajouter plusieurs lots.
La recherche, le tri et le défilement donnent priorité aux sources visibles.

Un proxy vidéo peut être créé et retiré individuellement depuis le chutier.
La lecture conserve le son original. Les anciens proxies compatibles sont
réutilisés. Le glissement de la tête privilégie le proxy puis le relâchement
redemande l’original. Les pauses et les exports emploient toujours l’original.
Une vidéo avec canal alpha conserve son original car le proxy AVC perdrait sa transparence.

- **Ctrl+F** affiche le chutier et sélectionne sa recherche. Saisissez
  `cre` dans **Mouvement** pour trouver « Crêtes du soir ». **↓** rejoint
  les résultats. **Entrée** sélectionne le plan ou le titre et déplace la
  tête. **Maj+F10** ouvre les actions du média sans déplacer la tête.
  **Échap** dans le champ efface le filtre. **Ctrl+L** limite la recherche
  aux plans de la piste ciblée.
- **Insérer** dans le chutier ouvre le moniteur source. **L** lance la lecture,
  **K** la suspend, **J** recule sans son. **Espace** revient au point de
  départ si la lecture est en cours. **Comparer** affiche le programme à côté
  de la source quand la fenêtre est assez large. La tête du montage reste fixe.
  Marquez ses bornes avec **I** et **O**. Choisissez un emplacement libre,
  décalez la suite du montage ou écrasez la plage visée. Les titres de T
  conservent leurs positions. Une seule annulation restaure le montage.
- Déplacez un plan par son corps et rognez-le par ses bords. Activez
  explicitement la propagation pour refermer le vide. L’inspecteur rassemble
  l’entrée source, le raccord, le déplacement entre voisins, le gain, le cadrage,
  la correction des couleurs, le flou, la vignette et les fondus image et son.
- Dans **Plan → Effets → Pile**, ajoutez jusqu’à huit corrections par plan.
  Les 23 effets disponibles s’appliquent dans l’ordre affiché. Déplacez ou dupliquez
  un effet, désactivez-le pour comparer et réactivez-le sans perdre sa valeur.
  Vider la pile conserve les réglages de base.
- Ajoutez un titre puis utilisez le losange de position Y. **Compositions**
  regroupe titres et instances. La modification d’une définition est commune
  à ses occurrences. Rendez une instance indépendante avant de la personnaliser.
  Le moniteur garde le temps du montage et affiche aussi le temps local.
- **Ctrl+P** donne accès aux sous-titres SRT UTF-8, éditables comme titres,
  ainsi qu’aux formats paysage, portrait et carré. Le réglage du format de la séquence
  modifie le cadre source de toutes les variantes. Pour créer une autre
  sortie liée, utilisez **Ctrl+Maj+R**.
  Les entrées HDR identifiées demandent un accord de conversion vers le SDR.
- **Projet → Export et rendus → Exporter les sous-titres SRT…** écrit uniquement les calques de
  type sous-titre. Les bornes suivent les images du montage. Un fichier SRT
  ne conserve ni les masques ni les animations.
- Dans le chutier, **clic droit → Examiner l’index vidéo…** construit ou
  relit l’index de l’original. Si le plan sélectionné couvre la tête,
  l’inspection utilise son temps source remappé. Sinon elle montre l’origine.
  Le lecteur exploite les ancres disponibles pour les sauts longs.
  Le budget des caches répartit 1 856 Mio pour les proxies, 128 Mio pour les
  index et 64 Mio pour les formes d’onde sous `$XDG_CACHE_HOME/genmovie-maker` ou `~/.cache/genmovie-maker`.

### Repères clavier

| Action | Touches |
|---|---|
| Palette, aide, abandon du geste | Ctrl+P, F1, Échap |
| Bibliothèque de mouvements et d’effets | Ctrl+M |
| Zone suivante ou précédente | F6, Maj+F6 |
| Rechercher dans le chutier, ouvrir les actions du média | Ctrl+F, Maj+F10 |
| Lister les plans de la piste, changer de piste | Ctrl+L, Ctrl+↑ ou ↓ |
| Rejoindre une image, renommer le projet | Ctrl+G, F2 |
| Instruments de couleur | Ctrl+Maj+H |
| Lire et revenir au départ, arrière, pause, avant | Espace, J, K, L |
| Image précédente ou suivante, début et fin | ← →, Début, Fin |
| Bord de plan précédent ou suivant | Ctrl+← ou → |
| Marquer le plan, régler la plage, cadrer la plage | X, Ctrl+Maj+G, Maj+X |
| Entrée, dernière image incluse, effacer la plage | I, O, Alt+X |
| Aller à la première ou à la dernière image de la plage | Maj+I, Maj+O |
| Lire la plage une fois ou en boucle | Maj+Espace, Ctrl+Maj+Espace |
| Sélection, lame, coupe, aimant | V, B, S, A |
| Clé précédente ou suivante de la propriété active | Alt+← ou → |
| Filtrer les propriétés animées, courbe, agrandir le moniteur | U, G, F11 |
| Tout cadrer, zoom temporel, échelle verticale | Maj+Z, Ctrl+molette, Alt+molette |
| Retirer les clés sélectionnées ou l’objet explicitement choisi | Suppr |
| Variantes de sortie, clé précédente ou suivante dans le cadrage | Ctrl+Maj+R, Page précédente ou suivante |
| Annuler, rétablir | Ctrl+Z, Ctrl+Maj+Z |
| Ouvrir, enregistrer, enregistrer sous, exporter | Ctrl+O, Ctrl+S, Ctrl+Maj+S, Ctrl+E |

### Projets et récupération

Avant de fermer ou de changer de projet, choisissez **Enregistrer** ou
**Enregistrer sous…** pour conserver vos modifications. Si la sauvegarde
échoue ou si vous annulez le choix du dossier, le montage reste ouvert.
**Ne pas enregistrer** attend la confirmation de l’abandon du journal de la
session. Si le nouveau dossier est inaccessible, le projet actuel reste ouvert
avec ses modifications. En cas d’erreur d’écriture, gardez la fenêtre ouverte
et enregistrez une copie sur un volume accessible.
**Annuler** vous ramène au montage. Si un travail est en cours, la fenêtre
signale aussi son interruption avant la fermeture.

**Projet créé avec une version de 0.1 à 0.9** — Ouvrez le dossier. Le lecteur récupère
le dernier état cohérent et le présente en lecture seule. Choisissez
**Enregistrer une copie** dans un nouveau dossier pour passer au schéma 7.
Le nouveau projet référence les médias existants. L’ancien manifeste et son
journal restent dans le dossier d’origine. Gardez cette version si vous
souhaitez rouvrir le projet avec son éditeur d’origine.

Un projet enregistré est un **dossier**. Conservez `project.json`, sa révision
précédente et le répertoire `journal/` ensemble, y compris le point de reprise
`point.gmj` lorsqu’il existe. Enregistrez une première fois
pour activer le journal. Après interruption, ouvrez le dossier et vérifiez la
révision récupérée avant de l’enregistrer. Les modifications encore en attente
d’accusé peuvent être perdues lors d’un arrêt brutal. La fermeture attend les
écritures déjà soumises. Une deuxième ouverture concurrente est en lecture seule.

Les projets 0.10, 0.11 et 0.12 partagent le schéma 7. À l’ouverture, l’éditeur
contrôle les chemins et les empreintes disponibles. Cette lecture peut
prendre du temps sur un volume distant. **Annuler** préserve le montage
courant et ses modifications, même après avoir choisi de les abandonner.

Lorsqu’un original manque, la liste indique le chemin et le nombre de
plans concernés, y compris dans les définitions de compositions. Sélectionnez
une ligne et choisissez **Retrouver…** pour ouvrir le montage et choisir le
fichier. Le lien est vérifié puis inscrit dans le journal. Enregistrez pour
le conserver dans le manifeste. **Ignorer pour cette session** laisse les
références intactes et autorise l’édition. **Ouvrir en lecture seule** protège
le projet et libère le verrou pour un autre éditeur. Depuis le chutier,
vous pouvez retrouver les autres originaux ultérieurement. La copie autonome de **Ctrl+P** place les médias vérifiés
dans un nouveau dossier. Enregistrer sous conserve les références existantes.
Annuler une importation ou supprimer une pose ne supprime jamais l’original.

### Sorties

| Extension | Image et son | Usage |
|---|---|---|
| .mkv | FFV1 BGRA et PCM16 | Référence vérifiable, fichiers volumineux |
| .mp4 | H.264 et AAC | Diffusion |
| .webm | VP9 et Opus | Diffusion web |

La séquence par défaut est en 1 920 × 1 080, 25 i/s, SDR Rec.709 et stéréo
48 kHz. Les profils de diffusion compressent avec pertes. Utilisez un nom neuf
sur un volume acceptant les liens physiques. Avant confirmation, l’éditeur
vérifie la destination, les originaux nécessaires, les caractères du texte
et le démarrage des encodeurs. L’espace libre est mesuré de nouveau à la
mise en file et au départ. Le poids estimé varie avec la compression.
Un avertissement permet de changer de volume. Un minimum impossible bloque
le rendu. D’autres applications peuvent encore consommer l’espace libre. Une modification du projet invalide ce contrôle.
Le moteur revérifie les sources et contrôle les pistes produites avant publication.

**Projet → Export et rendus → File de rendus…** affiche les révisions figées. Vous pouvez donner
la priorité à un travail, l’arrêter, le relancer depuis le début ou retirer
sa fiche sans effacer une vidéo existante. Après interruption, les travaux
déjà journalisés sont en attente d’une relance explicite. Le dossier
`$XDG_STATE_HOME/genmovie-maker/renders` ou `~/.local/state/genmovie-maker/renders`
conserve au plus 16 fiches pour 64 Mio au total. Un seul encodage est lancé à la fois
par fenêtre. La file conserve les références aux originaux. Les huit derniers
rendus terminés restent consultables pendant la session. Leur rapport distingue
le temps de calcul de la durée du film et indique le débit, l’audio et la
mémoire observée. Le moteur sans fenêtre fournit ces valeurs avec
**export --json**. Les intervalles en images excluent la borne de fin.

## Installation facultative

Le paquet local cible Ubuntu 26.04 amd64. Lancez les commandes depuis `app/`.

Si vous disposez du workspace et des exécutables locaux de la préversion,
vous pouvez aussi contrôler la concordance des mesures, du code et des
fichiers distribués sans relancer les rendus. Cette préversion est non signée.
Ses empreintes locales permettent de repérer une différence de contenu.

```sh
python3 -B scripts/qualify.py --software dist/genmovie-maker-0.12.0-validation
python3 -B scripts/check-release.py
```

Pour essayer le paquet sans l’installer, vérifiez que les bibliothèques
d’exécution sont présentes puis extrayez-le dans un dossier temporaire.

```sh
(cd dist && sha256sum -c genmovie-maker_0.12.0_amd64.deb.sha256)
essai=$(mktemp -d)
dpkg-deb --extract dist/genmovie-maker_0.12.0_amd64.deb "$essai"
"$essai/usr/bin/genmovie-maker" --demo
```

Pour une installation système volontaire, la commande suivante demande les
droits administrateur et peut récupérer les dépendances manquantes.

```sh
sudo apt install ./dist/genmovie-maker_0.12.0_amd64.deb
genmovie-maker --demo
```

Pour désinstaller le paquet, utiliser `sudo apt remove genmovie-maker`.
Les projets sont enregistrés dans les dossiers choisis par l’utilisateur.

## Compilation

Prévoir Rust stable 1.99.0 avec Cargo, rustfmt et Clippy, une chaîne C++,
Qt 6.10.2 avec qmake6, en-têtes et outils Qt Base, Declarative et Linguist, modules
Qt Quick Controls, Layouts, Dialogs et SVG, ALSA et FFmpeg 8 avec ffprobe.
Le shader de lecture est fourni avec son code GLSL et sa version compilée
Qt Shader Tools. La construction ordinaire ne nécessite pas de compilateur
de shader. La [procédure de régénération](docs/DECISIONS.md) décrit le format.

Sous Ubuntu, les paquets de développement incluent `build-essential`,
`qt6-base-dev`, `qt6-declarative-dev` et `qt6-declarative-dev-tools` et `qt6-l10n-tools`.
Si nécessaire, définir `LRELEASE` et `LUPDATE` avec les chemins vers les outils Qt 6.
La liste des paquets d’exécution est dans `packaging/control`.
CXX-Qt 0.10.0 et les autres dépendances Rust sont verrouillés.
Le pilote de validation native utilise aussi les en-têtes et la bibliothèque
Qt Test fournis par Qt Base. Le paquet distribué ne charge pas ce pilote.

Utiliser un cache Cargo prérempli. Sur un poste connecté où le téléchargement
est souhaité, `cargo fetch --locked` permet de préparer ce cache. Pour un SDK
local, placer son Rust et ses outils Qt dans PATH et renseigner QMAKE
avec le chemin de qmake6. La construction de livraison neutralise les chemins
de compilation. Tous les profils partagent le même répertoire cible.

```sh
export QMAKE="$(command -v qmake6)"
export CARGO_BUILD_JOBS=4
cargo test --locked --offline -p gm-core -p gm-store -p gm-composite
python3 scripts/release.py
./run.sh
```

Pour le paquet, ajouter Python 3, dpkg-deb, desktop-file-utils, appstream et
les licences communes Debian. `python3 scripts/package.py` produit le paquet
et son empreinte dans `dist/`. Une livraison existante différente est protégée.
Déplacer la précédente dans ses archives ou changer la version avant un nouveau lot.
Lorsque les mesures sont disponibles, utiliser
`python3 -B scripts/package.py --proof mesures-012`. Cette option vérifie
le code, les mesures et les deux exécutables copiés dans le paquet.
Elle reprend directement les fichiers essayés. Garder la même cible
Cargo et les exécutables issus de la recette jusqu’à la fin des contrôles.
Cette option est obligatoire pour construire une version stable.

## Moteur sans fenêtre

```sh
outil=target/release/genmovie-render
"$outil" --version
"$outil" --language en --help
"$outil" export --portrait --output "Portrait.mp4"
"$outil" export --portrait --variant 1080x1080 --output "Carré.mp4"
"$outil" frame --portrait --variant source --start 50 --output "Original.ppm"
"$outil" inspect --motion --frames 25,50,75 --json
"$outil" timecode --fps 30000/1001 --mode df --frames 1799,1800,17982
"$outil" timecode --fps 30000/1001 --mode df --codes '00:01:00;02,00:10:00;00' --json
"$outil" export --motion --output "Mouvement.mp4"
"$outil" init --project "Ancien projet" --output "Copie 0.12"
"$outil" inspect --multitrack --frames 0,25,50,75,99,100,199
"$outil" index --input "Prise.mkv" --fps 30000/1001 --frames 0,25,50 --json
"$outil" captions --project "Projet sous-titré" --output "Titres.srt"
"$outil" init --demo --output "Mon projet"
"$outil" export --project "Mon projet" --output "Film.mkv"
"$outil" verify --project "Mon projet" --input "Film.mkv"
"$outil" export --demo --start 75 --end 125 --output "Raccord.mp4"
```

L’option `--variant` choisit une sortie pour cette commande. Une taille absente
du projet crée un cadrage centré en mémoire. Seul `init` l’enregistre dans un
nouveau dossier. Le projet ouvert reste intact.

Le dernier extrait contient les images 75 à 124. Le format JSON d’`inspect`
s’obtient avec `--json`. Le cas fourni décrit le temps des sources.
Pour le rendre avec ses véritables mires, générer celles-ci dans un dossier
neuf avec `python3 scripts/fixtures.py DOSSIER` et utiliser son `cas.json`.

Pour rejouer les contrôles logiciels et conserver les mesures dans un dossier
neuf, lancer `python3 -B scripts/qualify.py --record mesures-012`, puis
`python3 -B scripts/qualify.py --software mesures-012`. Pour les sessions
limitées en durée, la [procédure en deux étapes](docs/STABILISATION.md)
permet de séparer les essais de montage des mesures de lecture et d’export.
Sans conservation,
`python3 scripts/validate.py --full` exécute la même suite. Elle inclut les
essais longs, le scénario Qt hors écran, les recherches en proxy UHD, la
lecture de 60 s et dix exports successifs. Les résultats, le matériel
et les limites figurent dans le [registre des essais](docs/VALIDATION.md).

Après construction du paquet, `python3 scripts/distribution.py` produit
l’archive des sources et les empreintes des deux fichiers. La commande reste
locale. La signature est possible avec `--key EMPREINTE` et une clé GPG déjà
configurée. Une livraison stable requiert aussi `--proof DOSSIER` et la
[qualification sur poste équipé](docs/STABILISATION.md).
Aucun téléversement ou changement du système n’est effectué.

La recette facultative `python3 scripts/check-upgrade.py` vérifie les passages
de 0.4.0, 0.7.0, 0.8.0, 0.9.0, 0.10.0, 0.11.0 et 0.11.1 vers 0.12.0 avec les huit
paquets et leurs empreintes dans `dist/`. Elle lit la démo Bibliothèque
dans chaque ancien paquet qui la fournit. Dans une racine temporaire
sans privilèges, elle réassemble les paquets avec le
propriétaire courant et vérifie la mise à niveau, la conversion d’un projet
sur copie, le retrait et la réinstallation. La [recette sur le même poste
Ubuntu](docs/RECETTE-NATIVE.md) décrit les contrôles du bureau GNOME,
de la carte Intel et du son.

Pour rapprocher la livraison des fichiers sources et réexécuter la suite Rust
hors ligne depuis l’archive extraite, lancer `python3 scripts/check-release.py --test-source`.
La vérification s’appuie sur les empreintes locales. Pour une livraison signée,
ajouter `--signer EMPREINTE` avec l’empreinte complète obtenue indépendamment.
