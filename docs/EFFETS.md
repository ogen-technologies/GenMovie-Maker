# GenMovie Maker 0.12.0 · 12 mouvements et 23 effets

Choisissez un plan, un titre ou une forme dans le montage. Ouvrez **Modèles**
avec **Ctrl+M**. La recherche porte sur la famille affichée. Les noms
qui commencent par la saisie passent en tête. Les flèches parcourent
les résultats. **Échap** ferme la bibliothèque.

Vous pouvez utiliser les termes courants du montage en français et en
anglais, sans vous soucier des accents ou des traits d’union. Essayez
**zoom in** et **Ken Burns** dans Mouvement, **N&B** et **bleach bypass**
dans Couleur, puis **lens flare** ou **bandes noires** dans Pellicule.

L’aperçu utilise la scène **Horizon**. Lancez la lecture des animations ou
déplacez le curseur pour examiner une pose. **Original** permet de comparer
la même image sans traitement. Les 49 images de cet exemple illustrent la
trajectoire. La durée saisie s’applique au montage. Pour voir votre propre
plan traité, appliquez le modèle. **Ctrl+Z** annule cet ajout en une fois.

![Bibliothèque de finitions sur la scène Horizon](bibliotheque-0.10.png)

## Réutiliser une pile d’effets

Dans l’inspecteur, sélectionnez **Effets** puis la section de la pile.
**Copier** mémorise les effets du plan courant pour cette session.
**Coller** les applique au plan sélectionné, même si la source a changé
depuis la copie. Confirmez le remplacement si la destination porte déjà
des effets. Les réglages de base, les clés et le son du plan restent
inchangés. Chaque effet collé reçoit son propre identifiant et conserve
sa position, son intensité et son état actif ou désactivé. **Ctrl+Z**
annule le collage en une seule fois.

## Examiner les exemples dans le montage

Depuis `app/`, lancez `./run.sh --project dist/Bibliotheque`. Vous pouvez
aussi copier [le manifeste fourni](Bibliotheque.json) sous le nom
`project.json` dans un dossier vide et ouvrir ce dossier dans le studio.

Le projet dure une minute et utilise les deux paysages intégrés. Chaque
exemple occupe 50 images. Les mouvements commencent à 0 s, les réglages
de couleur à 24 s et les finitions à 44 s. Pour rejoindre le début de
l’exemple 23, tapez **Ctrl+G** et saisissez **1100**.

Pour les exemples animés, sélectionnez **HORIZON** ou **HAUTE MER** dans
le chutier lorsque le titre est animé, ou le plan vidéo pour les mouvements
de caméra. Le texte numéroté sert de légende. Sur les exemples 13 à 30,
sélectionnez le plan sur V1 et désactivez l’effet dans l’inspecteur pour
comparer. Ces réglages sont accentués pour la démonstration. Les tableaux
ci-dessous donnent les valeurs proposées à l’ajout.

## Douze mouvements

Le réglage de départ est donné pour un projet à 25 images par seconde.
Les mouvements brefs durent environ 0,6 seconde. **Tout** couvre la durée
visible du sujet. Le minimum garantit une image distincte par pose clé.
La sortie latérale se termine sur la dernière image visible. Les autres
mouvements commencent sur la première.

| N° | Mouvement | Départ | Minimum | Utilisation |
|---:|---|---:|---:|---|
| 1 | Apparition en douceur | 15 im | 2 im | Le sujet monte et devient opaque en ralentissant. |
| 2 | Panoramique lent | Tout | 2 im | Un déplacement horizontal continu pour parcourir un paysage. |
| 3 | Zoom avant | Tout | 2 im | Le cadre se resserre progressivement sur le sujet. |
| 4 | Zoom arrière | Tout | 2 im | Un départ serré révèle peu à peu le décor. |
| 5 | Rebond de taille | 15 im | 4 im | Une impulsion dépasse la taille finale avant de se stabiliser. |
| 6 | Entrée latérale | 15 im | 3 im | Le sujet arrive de la gauche avec un léger dépassement. |
| 7 | Sortie latérale | 15 im | 2 im | Le sujet part à droite en disparaissant à la fin de la pose. |
| 8 | Chute amortie | 15 im | 4 im | Une arrivée verticale suivie d’un bref rebond. |
| 9 | Pulsation | 15 im | 3 im | Un agrandissement bref souligne un temps fort. |
| 10 | Lévitation | Tout | 5 im | Une oscillation verticale souple qui revient au point de départ. |
| 11 | Secousse amortie | 15 im | 7 im | Un impact en deux axes dont l’amplitude décroît. |
| 12 | Travelling diagonal | Tout | 2 im | Combinez zoom et déplacement oblique pour animer une photographie. |

Les mouvements créent des clés modifiables dans l’éditeur de courbes.
Sur un plan, le zoom accompagne les déplacements pour limiter les bords
vides. Contrôlez les quatre coins si vous avez modifié le pivot, la rotation
ou le cadrage de base. Sur un titre ou une forme, le zoom agit sur la taille.

**Remplacer les clés** concerne toutes les clés des propriétés affichées,
même si la durée demandée est courte. Les autres courbes sont conservées.
Si des clés sont masquées, réétendez la pose pour les retrouver. Pour garder
une entrée et ajouter une sortie sur les mêmes propriétés, éditez les clés
de fin à la main. Dans une composition partagée, rendez l’instance indépendante
si elle seule doit changer.

![Titre HORIZON avec confirmation des courbes de position Y et d’opacité](mouvement-0.10.png)

## Dix nouveaux réglages de couleur

Sélectionnez un plan vidéo. Dans **Couleur**, choisissez un effet,
réglez son intensité et cliquez sur **Ajouter l’effet**. Vous pouvez
aussi saisir une valeur dans le champ numérique. La pile suit l’ordre
affiché, de haut en bas. Elle accepte huit effets par plan. Utilisez
**Plan → Effets → Pile** pour déplacer ou désactiver une correction.

Les cinq réglages déjà disponibles restent accessibles dans cette famille.
Il s’agit de l’exposition, du contraste, de la température, de la saturation
et du vignettage. Avec les huit finitions, le catalogue compte donc
23 effets et 12 mouvements.

| N° | Effet | Départ | Utilisation |
|---:|---|---:|---|
| 13 | Ombres | +30 % | Débouchez ou densifiez les zones sombres. |
| 14 | Hautes lumières | −30 % | Atténuez ou renforcez les zones les plus claires. |
| 15 | Niveau des noirs | +20 % | Relevez le noir pour un fini mat ou densifiez les basses lumières. |
| 16 | Vibrance | +40 % | Renforcez les tons doux en préservant les couleurs déjà vives. |
| 17 | Balance vert-magenta | +15 % | Corrigez une dominante verte ou magenta. |
| 18 | Rotation de teinte | 30° | Décalez les teintes en degrés à luminance constante. |
| 19 | Sarcelle et ambre | 60 % | Opposez les ombres froides aux lumières chaudes. |
| 20 | Noir et blanc argentique | 100 % | Ramenez les couleurs vers un monochrome contrasté. |
| 21 | Sépia | 75 % | Donnez aux tons moyens la chaleur d’un tirage ancien. |
| 22 | Blanchiment partiel | 65 % | Désaturez et durcissez le contraste pour un rendu brut. |

Pour les cinq premiers réglages du tableau, le zéro est neutre et la plage
va de −100 à +100 %. Une valeur positive pour **Balance vert-magenta**
va vers le magenta. La **Rotation de teinte** couvre −180° à +180°.
Les autres réglages vont de 0 à 100 %. Pour contrôler la luminance et
les dominantes, ouvrez les instruments de couleur avec **Ctrl+Maj+H**.

## Huit finitions de pellicule

| N° | Effet | Départ | Utilisation |
|---:|---|---:|---|
| 23 | Grain de pellicule | 25 % | Ajoutez une texture fine qui se renouvelle à chaque image source. |
| 24 | Poussières | 35 % | Dispersez de petites poussières sur la pellicule. |
| 25 | Fuite de lumière | 30 % | Une lueur chaude se déplace lentement en bord de cadre. |
| 26 | Reflet anamorphique | 40 % | Un reflet bleuté s’étire horizontalement à travers le cadre. |
| 27 | Bandes cinéma | 50 % | Sur un plan 16/9, réglez à 50 % pour un cadre de 2,39:1. |
| 28 | Lignes de balayage | 30 % | Recréez la trame horizontale d’un écran cathodique. |
| 29 | Trame imprimée | 65 % | Remplacez les aplats par une trame de points en diagonale. |
| 30 | Postérisation | 75 % | Réduisez les niveaux de couleur pour dessiner des aplats. |

Les quatre premières finitions suivent le numéro de l’image source.
Une recherche arrière ou un arrêt sur image retrouve le même motif.
**Bandes cinéma** dessine du noir sur le plan, sans changer les dimensions
de l’export. Les titres composés ensuite peuvent rester visibles sur les
bandes. En portrait, la proportion de hauteur masquée reste la même.

## Trois recettes à essayer

### Ouvrir un documentaire sur une photographie

Sur un plan fixe de quatre secondes, choisissez **Travelling diagonal**
pendant **Tout**. Ajoutez **Hautes lumières** à −20 % puis **Vibrance**
à +15 %. Regardez la dernière image pour vérifier que le sujet est
encore bien cadré. Déplacez les dernières clés si nécessaire.

### Présenter un intervenant

Créez un titre de trois secondes. Choisissez **Apparition en douceur**
sur 12 images à 25 i/s. Dans l’éditeur de courbes, ajustez la position Y
de la première clé pour que le nom arrive juste sous sa ligne de repos.
Vérifiez la lisibilité à taille réelle pendant la partie immobile.

### Donner un aspect de tirage ancien

Sur le plan vidéo, empilez **Noir et blanc argentique** à 100 %,
**Sépia** à 25 %, **Grain de pellicule** à 15 % puis **Poussières** à 10 %.
Désactivez les deux textures pour contrôler le contraste du visage.
Réactivez-les et examinez plusieurs images avant de régler le grain final.

## Enregistrer et partager

Les projets de 0.9 et des versions antérieures s’ouvrent en lecture seule.
Passez par **Enregistrer une copie** dans un nouveau dossier pour travailler
au schéma 7. Le manifeste d’origine et les fichiers médias restent en place.
Les clés, l’ordre des effets, leur intensité et leur activation sont conservés.

## Temps de calcul sur le poste de référence

Pour la 0.12.0, chaque ligne donne la médiane de cinq passages en
millisecondes. Le calcul séquentiel et le calcul par bandes alternent
à chaque passage. Le compositeur traite l’image 37
d’un plan de 100 images en 1 920 × 1 080, avec un seul modèle à la fois.
Les mouvements couvrent ici les 100 images. La source opaque est déjà décodée.
Le témoin sans traitement coûte 0,930 ms. La mesure inclut la production
du tampon de sortie et exclut le décodage, les titres et la présentation Qt.

À 25 i/s, le budget total est de 40 ms par image. Les coûts changent avec les
masques, la taille et la composition des piles. Pour faciliter le montage,
désactivez temporairement les finitions lourdes et vérifiez leur activation
avant l’export. Voir le [registre des essais](VALIDATION.md).

| Entrée | Séquentiel (ms) | Par bandes (ms) |
|---|---:|---:|
| Apparition en douceur | 101,10 | 17,69 |
| Panoramique lent | 128,66 | 18,95 |
| Zoom avant | 128,53 | 18,81 |
| Zoom arrière | 128,59 | 18,91 |
| Rebond de taille | 128,31 | 18,92 |
| Entrée latérale | 101,27 | 17,25 |
| Sortie latérale | 101,44 | 17,42 |
| Chute amortie | 129,38 | 19,05 |
| Pulsation | 128,68 | 18,82 |
| Lévitation | 128,81 | 18,78 |
| Secousse amortie | 128,53 | 18,93 |
| Travelling diagonal | 128,63 | 18,90 |
| Exposition | 79,24 | 11,58 |
| Contraste | 80,76 | 11,79 |
| Température | 79,17 | 11,60 |
| Saturation | 88,38 | 12,79 |
| Vignettage | 81,07 | 11,86 |
| Ombres | 111,66 | 16,12 |
| Hautes lumières | 114,99 | 16,49 |
| Niveau des noirs | 95,15 | 13,73 |
| Vibrance | 112,54 | 16,12 |
| Balance vert-magenta | 106,39 | 15,35 |
| Rotation de teinte | 112,19 | 16,07 |
| Sarcelle et ambre | 112,16 | 16,13 |
| Noir et blanc argentique | 113,82 | 16,37 |
| Sépia | 108,47 | 15,45 |
| Blanchiment partiel | 119,72 | 17,21 |
| Grain de pellicule | 111,75 | 15,98 |
| Poussières | 91,31 | 13,51 |
| Fuite de lumière | 110,20 | 16,33 |
| Reflet anamorphique | 89,97 | 13,37 |
| Bandes cinéma | 95,17 | 13,77 |
| Lignes de balayage | 88,57 | 12,90 |
| Trame imprimée | 130,90 | 18,76 |
| Postérisation | 114,79 | 16,50 |
