# GenMovie Maker • décisions d’intégration

## 2026-12-29 • contrat de raccord initial

Un seul workspace autonome. L’intégrateur possède manifests, verrou, structures partagées dans core/src/model.rs, compositeur, CLI et pont natif. Un auteur distinct pour le comportement du domaine et le stockage, un pour les médias et un pour la surface QML. Validation croisée obligatoire. Les exemples et contrats externes restent inchangés.

Le contrat Rust commun est réexporté à la racine de gm_core. Toutes les fonctions faillibles renvoient Result<T, String> avec cause lisible en français. Identifiants typés u64 non recyclés. Une pose vidéo et sa partie audio liée partagent la géométrie [start, end[ en indices de sortie u64. source_in porte la phase dans la grille de sortie, la source est normalisée à cette cadence par le décodeur. Une trame audio stéréo contient deux i16 à 48 kHz. Les bornes absolues sont calculées en rationnels. Une clé de titre est en pixels de composition (Y descendant) et son mode s’applique au segment sortant. Les calques de texte sont identifiés, dans l’ordre du fond vers le premier plan. La lecture de la fixture ne dépend jamais des résultats attendus.

Project::demo() et Project::empty() sont autonomes. Project::from_case(json: &str, base: &Path) adapte la fixture. Project::validate(), Project::plan(frame: u64) -> Result<FramePlan,String>. Les chemins résolus sont natifs. Le compositeur ne lit aucun fichier utilisateur. gm_composite::paint(plan: &FramePlan, bgra: &mut [u8]) -> Result<(),String> peint le fond synthétique si nécessaire puis les titres dans le tampon BGRA8 opaque à la définition de plan.format. Un fond réel est fourni par gm_media. Les guides sont exclus. En cas d’erreur la vue conserve le contexte et l’export ne publie rien.

gm_media::Renderer::new(), Renderer::render(&mut self, project: &Project, plan: &FramePlan) -> Result<Vec<u8>,String>, Renderer::audio(&mut self, project: &Project, plan: &FramePlan) -> Result<Vec<i16>,String> (stéréo entrelacée), gm_media::probe(path: &Path, format: &Format, allow_hdr: bool) -> Result<Asset,String> (id provisoire 0), gm_media::export(project: &Project, range: std::ops::Range<u64>, path: &Path, cancel: &std::sync::atomic::AtomicBool, progress: impl FnMut(u64)) -> Result<(),String>. Progression en images terminées. Extension mkv pour FFV1/BGRA + PCM, mp4 pour H.264/AAC, webm pour VP9/Opus. La révision exportée est figée par l’appelant.

Test de raccord obligatoire sur Horizon à 25 i/s. À 99, A99. À 100, B10, trame séquence 192000, source 19200. Fin 200 exclue. Y vaut 810, 567 et 324 aux images 25, 50, 75. Couper en 80 puis annuler et rouvrir préserve les images et le son. Vérifier séparément les refus, le journal tronqué et l’export interrompu.

Les clés utilisent la grille de séquence et sont translatées avec le titre. Bézier utilise des poignées relatives au segment, x et y normalisés. Les pistes verrouillables sont V1, A1, V2, dans cet ordre. Une source synthétique a path=None, A porte AssetId(1), B porte AssetId(2). Le silence est demandé avec gain nul. Le titre initial de la démo occupe 200 images, taille 134. Une séquence vide dispose de 200 images de travail, la première insertion adapte sa durée.

API QML sur l’objet studio créé dans Main.qml (import GenMovie 1.0, Studio { id: studio }). dispatch(action, JSON.stringify(payload)) et poll() renvoient des chaînes JSON de mise à jour partielles à fusionner avec l’état existant, {} si inchangé. Pas de JSON d’image. Le moniteur lit image://frames/<serial> avec cache désactivé quand serial change. Tableau clips, assets, titles et objet format identiques au modèle Rust (identifiants numériques), clés avec mode "smooth", "hold", "linear" ou {bezier:{x1,y1,x2,y2}}. État de vue : name, revision, dirty, readOnly, canUndo, canRedo, locked, frame, playing, serial, y, selectedTitle, selectedClip, status, error, progress (-1 si inactif, 0..1 sinon), busy, path, format, assets, clips, titles. Les changements par image ne renvoient que des scalaires. La lecture est gérée côté Rust via poll.

## 0.1.0 • décisions après intégration

### Séparation des responsabilités

Le verrou complet a été construit hors ligne avec Rust stable 1.99.0, édition 2024,
Qt 6.10.2, CXX-Qt 0.10.0, CXX 1.0.205 et FFmpeg 8.0.1. Le SDK local a servi à la
construction. Les exécutables distribués ne requièrent ni Rust ni les en-têtes Qt.
Le projet cible Linux x86-64, ce qui fixe notamment l’ordre des octets de QImage
ARGB32 et le format ALSA S16_LE.

| Crate | Entrée | Décision et invariant |
|---|---|---|
| gm-core | Project, Submit, Action | Temps réduit, grille entière, commandes transactionnelles, historique différentiel et évaluation sans Qt ni média |
| gm-store | Project, révision, dossier | Sérialisation bornée, verrou mono-écrivain, journal et instantanés atomiques, copie autonome vérifiée |
| gm-composite | FramePlan et surface BGRA | Décors procéduraux, réglages de plan, masque Noto Sans et opacité composés en lumière linéaire |
| gm-media | Projet figé, plage, annulation | Lecture FFmpeg par flux, sélection PTS, cache, proxy, précontrôle et publication exclusive |
| genmovie-render | Options et chemins natifs | Inspection, génération d’image, création du projet, export et redécodage comparé sans Qt |
| genmovie-maker | Studio, intentions QML | Session, transport, vues, travailleurs et journal. Le C++ conserve les QImage et enregistre le fournisseur Qt |

Le contrôleur crée une session à l’ouverture. Une soumission porte sa session,
la révision de base et un identifiant. Le reçu contient la révision, les plages
affectées et les identifiants alloués. Annuler et rétablir avancent la révision.
Les identifiants exposés à QML restent dans le domaine exact des entiers
JavaScript. Le schéma de sauvegarde 1 est distinct du schéma de fixture 1.
Le domaine borne l’estimation du document à 32 Mio et les différences d’historique
à 64 Mio. Le manifeste encodé est plafonné à 16 Mio.

### Montage, animation et qualité d’image

L’entrée d’une instance est en coordonnées de sa définition. Le passage parent
vers enfant utilise `source_in + temps_parent − start`. Le fil d’Ariane contient
les identifiants des instances parcourues. L’inspecteur reprojette les clés
dans la grille principale, puis traduit la commande dans la définition à la
validation du geste. L’aperçu lié utilise la même transaction sur une copie
temporaire. Il reste cohérent si plusieurs occurrences sont visibles en même
temps. Une annulation peut raccourcir le chemin courant. Cycles, profondeur
supérieure à 16, explosion du nombre de visites et regroupements qui changent
l’ordre visible sont refusés.

La durée d’une composition de titres reste fixe. Le passage au format portrait
ou carré est une transformation réversible de la séquence principale. Les
positions et tailles de titres sont adaptées une fois par définition.
L’insertion libre exige un espace vide. Écraser découpe seulement la zone cible
sur V1 et son audio lié. Insérer avec propagation conserve le fragment droit
puis le translate avec les plans suivants. Les deux modes laissent V2 en place
et produisent une seule entrée d’historique.

Le programme, le moniteur source 640 × 360, les miniatures et l’export ont des
lecteurs distincts. La dernière recherche remplace l’attente précédente.
Un retour d’une autre session, révision ou époque est ignoré. Une pause exige
l’identifiant exact. En lecture, une image réussie peut avoir jusqu’à trois
images de retard dans la même époque. Une erreur périmée ne stoppe pas une
nouvelle lecture. La sortie de référence et le moniteur à l’arrêt appellent
le même compositeur sur les originaux. Les poignées, sélections et guides
sont des objets Qt superposés. Les champs modifiés par image restent petits.
Une modification de courbe conserve les délégués des pistes V1/A1 et du chutier.

La couche Qt contient au plus 512 miniatures et les surfaces programme et
source. Le fournisseur copie le tampon BGRA emprunté avant de rendre la main
à Rust. La destruction du moteur QML précède celle de QGuiApplication.
Les méthodes du pont interceptent les erreurs internes. Aucun objet Qt
n’est transféré à un travailleur Rust. Les vues **Essentiel**, **Montage**
et **Animation** conservent leurs tailles dans les réglages Qt de l’utilisateur.
La couleur turquoise identifie l’action, l’ambre les clés, le violet les
compositions. Les formes et les libellés complètent la couleur.

### Son et réactivité

Les blocs stéréo ont des bornes absolues en trames de 48 kHz. Un producteur
alimente une file de 24 000 trames. Le fil de sortie est seul propriétaire du
périphérique ALSA et envoie des blocs d’au plus 480 trames. L’horloge corrige la
quantité envoyée du délai matériel. Le raccord boucle dans un tampon PCM
précalculé, borné à trois secondes. Si le périphérique manque, reste bloqué
500 ms ou ne démarre pas en deux secondes, l’horloge monotone reprend depuis
la dernière position audible. La lecture arrière et le moniteur source sont
muets. La forme d’onde utilise 256 pics sur les sources sonores jusqu’à vingt
minutes. Les fondus audio ont des bornes source, la coupe conserve leur phase.

### Persistance et limites opérationnelles

Dans la fenêtre, un seul fil détient le verrou du dossier. La file accepte
quatre instantanés en cours de journalisation et réserve une place à la
sauvegarde explicite. Une file pleine bloque la prochaine mutation avec
un message. Une erreur impose une sauvegarde réussie avant de continuer.
La sauvegarde attend les écritures antérieures. Les écritures sont sur le
même volume, synchronisées puis publiées atomiquement. Au-delà des limites de
128 entrées ou de 64 Mio, un point de reprise remplace les anciennes entrées.
Le dernier manifeste complet est conservé. Un projet d’une version supérieure
compatible est en lecture seule. Si sa structure est illisible, l’original
reste intact.

Les chemins restent natifs côté Rust. Sur Unix, les octets hors UTF-8 ont une
représentation réversible dans le manifeste. Le sélecteur Qt rejette les noms
qui impliqueraient une conversion destructive. Les médias locaux sont ouverts
en lecture. Un changement de fichier invalide le décodage. La reconnexion
contrôle durée, pistes, espace couleur et empreinte quand elle est connue.
Le cache de proxy est sous `genmovie-maker/proxies` dans le cache XDG.
Le précontrôle d’export se limite à la plage demandée, y compris les glyphes
visibles des compositions imbriquées. Un seul rendu tourne à la fois.

### Livraison et suite

L’identité commune de la fenêtre, du lanceur, de l’icône et d’AppStream est
`io.github.ogen_technologies.genmoviemaker`. C’est un identifiant de travail
distinct. Le statut privé des métadonnées correspond à une version d’essai
locale sans licence de publication choisie. Valider le nom public et les droits
avant diffusion. Les bibliothèques liées et les notices sont décrites dans
[DEPENDANCES.md](DEPENDANCES.md).

Les décisions de passage à un lecteur libav persistant, à un compositeur GPU et
aux variantes verticales liées restent ouvertes. Les tests de parité pixel et
PCM de la chaîne CPU serviront de référence. Les objectifs d’affichage matériel
et les écarts fonctionnels sont suivis dans [VALIDATION.md](VALIDATION.md).

### Empreinte sur le poste

Le profil de développement désactive les symboles de débogage volumineux
et la compilation incrémentale. La recette réutilise le même répertoire
Cargo et les mêmes règles de réécriture de chemins pour la validation native
et la livraison. Les vidéos de référence sont générées à la demande dans
des répertoires temporaires privés. Les tests comparent les flux en mémoire
et suppriment leurs propres sorties temporaires. Le projet livré conserve
les mesures textuelles, une capture PNG et un exemple MP4 compressé. Les proxies
n’occupent de l’espace qu’après une demande explicite de l’utilisateur.

## 0.2.0 • contrat de travail du 29 décembre 2026

L’intégration tient le verrou, les interfaces et la session desktop. Le domaine
possède core et store, le rendu possède media et composite, l’interface possède
desktop/qml. Un seul auteur par module. Les essais utilisent une seule cible
Cargo temporaire et un cache hors ligne. La v1 de référence est gardée intacte.

- `PropertyKind::{X,Y,Size,Opacity,PanX,PanY,Zoom}` sérialisé snake_case.
  `PropertyRef {owner: ClipId, kind: PropertyKind}`. Les valeurs de repos
  restent les scalaires x, y, size, opacity et look.pan_x, pan_y, zoom. Chacun
  de Title et Clip porte `curves: BTreeMap<PropertyKind,Vec<Key>>`, sans doublon
  du repos. Key.at est un i64 relatif au début de la pose. Vue Curve avec
  rest, keys, value_at(i64) et velocity_at(i64,[u32;2]). Les bornes de pose
  restent en images de séquence [début,fin[. Pan et coordonnées en pixels de
  sortie, opacité 0–1, zoom 1–4, taille 1–2048. FramePlan déjà évalué inchangé.
- `Action::EditProperty(PropertyRef,EditProperty)` en temps local, transaction
  Group et InSequence pour les titres liés. Jamais de clé cachée éditable.
  Un mauvais type, temps, doublon, dépassement Bézier, verrou ou geste périmé
  doit être refusé sans mutation. Stockage schéma 2, migration sur copie.
- QML reçoit des clés projetées en images globales avec id, at, value et mode.
  Le moniteur et les axes utilisent les valeurs évaluées, le rendu de référence
  reçoit les mêmes paramètres. Un geste fige sa cible, annulation sans révision.
- La démo Horizon conserve ses valeurs 0.1. La nouvelle démo Mouvement donne,
  aux images 25,50,75, X 720/960/1200, Y 810/567/324, taille 100/130/160,
  opacité 0,6/0,8/1, zoom 1/1,1/1,2, pan X −48/0/48 et pan Y 24/0/−24.
  Les rampes du premier plan sont douces. Raccord A99/B10 inchangé, PCM identique.

### Arbitrages de la 0.2

Le début de la pose est l’origine de chaque courbe. Un déplacement du plan
conserve les temps locaux. Un changement de bord gauche leur retranche le
déplacement du bord avant propagation. Un décalage d’entrée source seul agit
sur la phase du média. Une coupe conserve les clés nécessaires à l’interpolation
des deux côtés et alloue des identifiants distincts au fragment droit. Les
définitions partagées sont redimensionnées une fois. Le domaine borne le
projet à 100 000 clés au total en plus des plafonds en octets.

La valeur avant la première clé et après la dernière est constante. Les clés
portent le mode de leur segment sortant. L’insertion sans saut subdivise la
courbe avec de Casteljau. La validation contrôle les extrema internes des
segments ainsi que les bornes des clés. Les clés consécutives peuvent être
inversées avec leurs tangentes. Inverser un maintien non constant de plus
d’une image demanderait un maintien à droite. En l’absence de ce mode, la
commande est refusée sans changement de révision. La commande de désactivation
garde la valeur évaluée à la tête de lecture. Supprimer toutes les clés
sélectionnées conserve la valeur de la première.

Le pont convertit les coordonnées entre la grille principale, la définition
ouverte et le temps de l’objet. La plage active tient compte du rognage de
chaque instance traversée. Une clé masquée peut contribuer à la valeur visible.
Le pont et le domaine refusent une édition de clé hors plage. Un déplacement
XY fige la session, la révision, le chemin, la tête, l’objet et les axes
autorisés. Le graphe fige aussi les identifiants de clés. Chaque échantillon
réutilise la révision de départ. Le contrôleur valide le lot en mémoire puis,
au relâchement, applique une seule commande durable. Un échantillon refusé
invalide le précédent. Échap, perte d’activation, changement de projet ou de
sélection abandonnent l’aperçu. Une suppression n’arme aucun objet de repli.

Les valeurs et pentes sortantes viennent du domaine. L’éditeur utilise la
forme paramétrique pour le tracé des courbes et distingue les tangentes
verticales. Le zoom de l’axe vertical reste local à la vue. La trajectoire
du moniteur échantillonne au plus 121 instants réguliers et 128 clés par axe.
Les losanges d’un chemin très dense peuvent donc être espacés. Le tableau
complet reste accessible dans le graphe. Les contours de sélection utilisent
le même placement Noto, le même interlettrage et le même ajustement à la
largeur que les pixels du titre, y compris si l’opacité vaut zéro.

### Reprise et compatibilité

Le lecteur du schéma 1 décode l’état cohérent le plus récent dans le format
de provenance. Il convertit les anciennes clés Y en soustrayant le début du
titre, y compris dans les compositions. La source est ouverte en lecture seule
sans créer de verrou. Un manifeste de secours, un point de reprise et une
suite valide de transactions peuvent être relus. Changer de schéma au milieu
d’un journal interrompt la reprise en écriture. Seule la création explicite
d’un nouveau dossier produit un manifeste au schéma 2 et un journal neuf.
La copie de migration conserve les références aux médias. La copie autonome,
demandée séparément, inclut les originaux.

Les nouveaux proxies MOV sont vidéo seule. La lecture audio garde le catalogue
source. Les anciennes paires MOV et fiche compatibles sont réutilisées. Le
lecteur accéléré demande le GOP précédant l’image visée avec une image de
marge, uniquement après validation du profil et de la fraîcheur. Une divergence
ou un échec rétablit l’original. Les recherches à l’arrêt et les exports
utilisent les originaux. Les mesures et limites sont dans le
[registre de validation](VALIDATION.md).

### Validation et distribution

Le module Rust de validation possède son propre pont CXX et un pilote Qt Test.
Il est compilé uniquement avec la fonctionnalité `native-validation`. Les
événements passent par la fenêtre Qt. Le pilote appartient au fil graphique
et son minuteur au contexte du moteur. La version distribuée contient le
studio, les deux démos et la CLI. Les deux exemples MP4 et les paquets
versionnés sont distincts des sources et des preuves textuelles.

## 0.3 • contrat d’intégration multipiste

Schéma 3. Le domaine reste l’unique auteur du modèle. Chaque Clip porte
track: TrackId (u64, 1 par défaut, Vn/An sont une paire). Project.tracks
est un Vec<Track> ordonné du fond au premier plan. Track expose id, hidden,
muted, solo, gain: f64, locked_video, locked_audio. Les titres restent une
voie T au-dessus. Les identifiants sont stables, la sélection de piste est
un état de session. Les intervalles sont [début,fin[ en images de sortie.
Le décalage audio Clip.audio_offset: i64 est en trames stéréo 48 kHz,
positif pour retarder le son. Clip.opacity: f64 vaut 1 par défaut.
La coupe garde la phase source. Un conflit sur une piste liée annule le geste.

Commandes Action::OnTrack(TrackId, Box<Action>) pour l’insertion et la
propagation, AddTrack, RemoveTrack(TrackId), SetTrack(Track),
Opacity(ClipId,f64), AudioOffset(ClipId,i64), Transition(ClipId,u64)
pour le fondu vers le voisin suivant (durée en images, zéro retire le fondu).
Project::multitrack() fournit la démo Superposition, 200 images à 25 i/s.
Le moniteur et la CLI l’ouvrent avec --multitrack.

FramePlan conserve les champs scalaires de la projection principale pour
la compatibilité de la CLI et les extensions suivantes, évaluées une fois.
video: Vec<VideoLayer> ordonné fond vers dessus, champs track: TrackId,
clip: ClipId, asset: AssetId, synthetic: bool, source_frame: u64,
look: Look, opacity: f64. audio: Vec<AudioSpan> avec track, clip, asset,
synthetic, source_sample: u64, start et end en trames absolues de sortie,
gain: f64, look: Look. Une transition étend virtuellement les lectures
sur les réserves et augmente l’opacité de la seconde couche, sans changer
la durée de sortie. L’audio reste indépendant. Les titres sont posés une fois.
La composition est linéaire et le mixage flottant avant saturation finale.
Les plans mono-piste doivent rester identiques en BGRA et PCM. Vérifier
aussi verrou, déplacement, annulation, coupe à 80, raccord à 100, décalage
sonore à l’échantillon, sauvegarde, réouverture et export de Superposition.

## Contrat des réglages et des courbes

ClipOpacity (clip_opacity) est le facteur avant le poids du fondu. Gain
agit sur le clip lié et reste multiplié par le gain de piste. Les valeurs
de chaque AudioSpan sont évaluées en trames absolues via gain_at. Stretch
modifie les temps autour d’un pivot et refuse les collisions de clés.

Pour le rendu SDR, Look conserve sa valeur Copy et ses valeurs par défaut.
Ajout de rotation (degrés horaires, ±3600), anchor_x et anchor_y (0–1,
centre 0,5), contrast (0–2, neutre 1), temperature (−1 à 1, neutre 0),
mask: MaskShape::{None,Ellipse,Rectangle}, mask_x/y (0–1, centre 0,5),
mask_width/height (0,01–2, défaut 0,75), feather (0–1 vers l’intérieur),
invert:bool, blend:BlendMode::{Normal,Multiply,Screen,Add}. Les énumérations
sont sérialisées en minuscules. Le masque est exprimé en fractions du
cadre de sortie. Appliquer le masque à l’opacité, puis fusionner en lumière
linéaire, titres en dernier. Les contrôles sans effet sont neutres. Les
anciennes démos doivent conserver leurs empreintes. Tests de raccord sur
un damier, les bords, l’inversion et les extrêmes. Animation via les mêmes
courbes pour Rotation, MaskX et MaskY. Les corrections restent réversibles.

## Contrat graphique partagé

Les objets vectoriels et le texte partagent les mêmes temps, clés, sélection,
imbrication et ordre sur T. Conserver la structure Title avec un champ
graphic: Graphic (serde default), également sur Layer. Graphic, Copy, contient
kind: GraphicKind (Text par défaut, Rectangle, Ellipse, Bezier, Caption,
sérialisation lowercase), fill:[u8;3] RVB blanc, stroke:[u8;3] noir,
stroke_width:f64 0–64 px, aspect:f64 0,1–10 défaut 1, tracking:f64 −0,1..1
en fraction de taille (ajout à l'approche actuelle), align:TextAlign
(Left,Center,Right sérialisé en minuscules, défaut Center), path:[[f64;2];4]
normalisé 0–1, défaut [[0,1],[0,0],[1,0],[1,1]]. Sur une forme, x et y
repèrent le centre, taille la hauteur et largeur=taille × aspect. Le tracé
cubique est fermé par sa corde. Les contours concernent les formes.
Action::Graphic(ClipId,Graphic) fonctionne aussi dans InSequence.
Conserver apparence et empreintes des documents existants. Un sous-titre
importé est un objet Caption, réexportable en SRT. Seul l'objet Caption
est concerné par l'export SRT. Vérifier création, clés, coupe, imbrication,
copie indépendante et réouverture puis rendu sans perte.

## Relations des calques graphiques

Dans Graphic, parent et matte sont des Option<ClipId> locales à la composition.
La référence est validée à chaque transaction. Le parent transmet le déplacement
animé X/Y en pixels depuis sa première pose. La taille et l’opacité restent locales.
GraphicKind::Null nomme un repère non imprimé. Un cache alpha est une forme de la
même composition dont la couverture et l’opacité masquent le calque cible. La forme
utilisée comme cache n’est plus imprimée séparément. Hors de sa plage, le calque
cible est transparent. Refuser les cycles, les liens pendants et les caches en chaîne.
La projection Layer.matte: Option<Box<Layer>> contient la forme évaluée, à un
seul niveau pour préserver les limites de calcul. Vérifier la copie indépendante,
les bornes locales, une couverture partielle, la réouverture et l’annulation.

## Remappage temporel de la vidéo et du son lié

Une clé SpeedKey { at: i64, rate: i32 } contient un temps en images locales et
une vitesse entière en pour cent dans [−400, 400]. Clip.speed est un Vec<SpeedKey>
vide par défaut, au plus 256 clés triées. La vitesse vaut 100 avant la première clé.
L’intégrale est continue et exacte au centième d’image. Une marche arrière lit
l’intervalle précédant le point de rebroussement. Une pause tient une image et rend
le son silencieux. Le changement de vitesse change la hauteur du son. La grille
de sortie et les temps des clés d’effets restent inchangés. Conserver la phase
absolue en décalant les temps locaux des clés au rognage ou à la coupe, y compris
les temps devenus négatifs. Le contrôleur valide toutes les branches du parcours,
les verrous liés et les réserves. Refuser un fondu entre plans remappés si les
réserves ne peuvent être garanties. Action::Speed(ClipId,Vec<SpeedKey>) remplace
toute la série en un geste, également pour la réinitialisation.
Clip::picture_at(frame: u64) -> Result<u64,String> reçoit une position absolue.

AudioSpan.rate: i32 vaut 100 par défaut, AudioSpan.phase: u8 est le reste entre
0 et 99. La trame stéréo lue à i trames du début du bloc est
source_sample + (phase + i × rate).div_euclid(100). Découper les blocs à chaque
changement de vitesse, décalage audio compris. Réserve maximale de quatre fois la
taille du bloc plus une trame. Pas de lecteur instancié par échantillon. Tester
100 % inchangé, 50 %, 200 %, maintien, inversion, gain, décalage, recherche
directe et coupe à cadence fractionnaire puis réouverture et export sans perte.

## 30 décembre 2026 · Intégration de la version 0.3.0

### Lecture et calcul de l’image

La cadence appartient au projet. La première insertion peut suggérer une
dimension paire dans la limite de 16 777 216 pixels. La rotation de présentation
est prise en compte par quarts de tour. Les pixels non carrés, orientations
obliques et dimensions incompatibles conservent les préréglages explicites.
Le changement de format forme une opération annulable après l’insertion.

La tête suit l’horloge ALSA ou le temps monotone. Le consommateur compare
session, révision, époque de lecture, sens, numéro de requête et index temporel.
Il ne publie jamais un résultat futur. En lecture, une fenêtre de deux images
d’avance en 1080p est réduite pour maintenir les pixels BGRA supplémentaires
sous 16 Mio. En UHD elle est désactivée. Le panneau des instruments ajoute au
plus une image 384 × 256 par requête. À l’arrêt, tout déplacement invalide le
travail précédent. Les mesures comparent le numéro d’image disponible au
signal Qt et celui de l’horloge à ce moment.

La pile générale combine les couleurs en linéaire et applique les titres
après les pistes. Pour deux plans neutres en mode normal dont celui du bas
est à pleine opacité, à partir de 65 536 pixels, une table de 256 × 256 codes
par fil accélère les pixels opaques. La table est invalidée au changement
d’opacité. Le calcul flottant reste la référence pour chaque couple et pour
les pixels possédant un alpha partiel. Le test A/B inclut les paysages animés,
la composition et le titre. L’export et le moniteur utilisent la même voie.

### Frontières applicatives et reprise

Le schéma 3 porte les pistes, le temps remappé, les paramètres d’effets et les
relations des calques. Les schémas 1 et 2 sont convertis en mémoire après
lecture typée. Leurs instantanés ne peuvent pas activer les nouveaux effets
ou le remappage. Seule la sauvegarde dans un dossier distinct rend le document
converti éditable. Le manifeste d’origine et son journal restent intacts.

Chaque fiche de rendu contient une révision figée, sa plage et sa destination.
Le stockage contrôle le poids, les empreintes, le verrou détenu et l’identité
du fichier avant retrait. Une interruption pendant la préparation de la fiche
est prise en compte avant le lancement de l’encodeur. Les travaux récupérés
attendent une commande. Les originaux ne sont pas inclus dans les fiches.

Le studio sérialise des notifications typées avec arguments. Les libellés sont
résolus dans QML via Qt Linguist. La demande de consentement HDR repose sur un
code d’erreur distinct. Ni le nom du fichier ni la langue n’influencent cette
décision. Les messages techniques détaillés du moteur restent en français.

La distribution GPL-3.0-only est préparée localement. Le lanceur desktop,
l’icône, AppStream et Qt conservent l’identité
`io.github.ogen_technologies.genmoviemaker`. L’archive de sources est créée
par liste positive et contrôlée après extraction. Elle exclut les SDK, les
dépôts et les projets locaux. Le binaire de livraison exclut QtTest.

## 0.4.0 · sorties liées à un montage

Le format du montage pilote les coordonnées des plans, les titres et les
proxies. Une variante référence une seule fois la séquence principale entière.
Son identifiant typé est distinct des séquences graphiques. Cette direction
unique empêche les cycles. Les définitions graphiques gardent leur graphe et
leur temps local. L’intégrateur possède le verrou, le stockage et le passage
Rust–Qt. Le domaine, la conversion des pixels et les contrôles du studio ont
été développés séparément sur le contrat ci-dessous.

| Donnée | Contrat |
|---|---|
| Source | `Project.format` et `FramePlan.format` conservent la grille de calcul. `output_format()` donne la grille de sortie, à durée, cadence et horloge audio identiques. |
| Variante | Un format pair par variante, de 2 à 8 192 par axe, au plus 16 777 216 pixels. Huit variantes au maximum. Une variante peut avoir la même taille que la principale. |
| Cadrage | Clé d’identité stable à une image entière de la séquence. X et Y sont des fractions du débattement disponible après remplissage puis zoom de 1 à 4. La pose par défaut est centrée sans grossissement. |
| Évaluation | Interpolation douce entre les poses, maintien aux deux extrémités. Les clés devenues invisibles après raccourcissement continuent de définir la trajectoire, comme les clés de propriété. |
| Refus | Source inconnue, doublon d’identité, dimensions impaires, cadrage hors limites, image masquée à l’édition, plus de 4 096 clés ou geste d’une autre révision. Aucun changement de document en cas d’échec. |

Le scénario de raccord part de Superposition, crée le portrait à 1 080 × 1 920,
pose deux clés aux images 25 et 75 et retrouve un zoom de 110 % à l’image 50.
Il crée un carré indépendant, le supprime et l’annule, modifie le titre sur
l’original, puis vérifie la réouverture et l’export du portrait. L’édition
d’une sortie pendant l’encodage ne modifie pas la révision confiée au moteur.

La fenêtre Qt du cadrage demande à l’arrêt une miniature de la composition
avant recadrage. Le fil de rendu emprunte la surface déjà calculée. Le plus
grand côté de la miniature est borné à 640 pixels. La publication passe par
la même validation de session, révision, époque et requête que le programme.
La miniature et le cadre de manipulation n’entrent jamais dans l’image
exportée. Le relâchement du geste produit une seule commande durable.

Le schéma 4 enregistre les variantes et la sortie active. Les schémas 1 à 3
restent en lecture seule et exigent une copie dans un dossier neuf pour la
conversion. Les instantanés de rendu GMR1 de schéma 3 sont encore lisibles,
sans ajout de variante et sans réécriture du travail en attente.

Les variantes couvrent l’utilisation verticale et carrée du même montage.
Un montage de plusieurs séquences vidéo de durées et de cadences différentes
à l’intérieur d’une autre séquence nécessite encore une évolution du modèle.

## 0.7.0 · 30 décembre 2026 · montage, géométrie et reprise

Cette préversion regroupe les intégrations intermédiaires 0.5 et 0.6. Le
domaine et le stockage, le compositeur, puis les contrôles QML et la CLI ont
été traités en lots séparés. Le raccord s’appuie sur le même projet, la même
résolution géométrique et un unique plan temporel par image. Le workspace,
le verrou et les compilations sont communs. Les exemples d’origine restent
des témoins indépendants.

### Révision enregistrable et point de reprise

Le contrôleur utilise le validateur de sérialisation fourni par le stockage.
Le domaine n'a pas besoin de connaître les codecs, le système de fichiers
ou Qt. Le compteur applique la limite de 16 Mio au flux réel de sérialisation,
après projection des chemins natifs dans le dossier visé. Il évite de valider
une commande durable dont la représentation ne pourrait pas être enregistrée.
Un changement de dossier impose une nouvelle vérification. Cela ne prédit
pas l’espace libre lors de l’écriture effective.

Le journal conserve une base complète contrôlée dans `journal/point.gmj`.
L’écriture synchronisée de cette base précède le retrait des entrées couvertes.
Si le remplacement du manifeste échoue, l’état reste à confirmer. Une base
manquante est recréée avant la première extension du journal. Les bornes sont
128 entrées et 64 Mio avant compactage. Une fin invalide est isolée avant le
prochain ajout. Le cas régressif relit la révision 2 quand la révision 1 du
manifeste est illisible et que le fichier précédent indique la révision 0.

### Schéma 5 et temps des instances

Une définition de composition peut porter des paires V/A, des plans, des
calques et des instances avec une durée propre. Le document conserve un
seul ensemble de médias. Une vue empruntée `SequenceView` expose la racine
ou une définition. Les schémas 1 à 4 restent lisibles sur copie. Les
instantanés de rendu antérieurs gardent leur révision originale.

Les intervalles sont demi-ouverts. Dans une instance visible, l’image locale
vaut `source_in + image_parent - start`. Le décalage signé cumulé place
chaque fragment sur la grille principale avant conversion des bornes en
trames stéréo. Les arrondis par fragment provoqueraient une dérive aux
cadences fractionnaires. La phase du plan, le décalage audio, le remappage
et le gain de chaque instance sont évalués dans cet ordre temporel. Les
guides, les pistes graphiques et la présence d’un cache n’interviennent pas
dans le mixage.

L’éditeur projette les bords visibles du plan. Les parties masquées restent
dans la définition. Une saisie de l’entrée source retranche les images
masquées à gauche une seule fois. L’inversion du plan complet utilise sa
durée réelle. Après une coupe d’instance, la partie droite garde la même
définition et un point d’entrée avancé. Une copie indépendante remappe
les identifiants locaux et leurs références. Les identifiants de lecture
par occurrence utilisent le bit haut et un numéro de visite borné. Leur
validité se limite au plan de l’instantané, sans écriture dans le projet.

Le graphe est borné à 1 024 définitions, 16 niveaux et 65 536 visites
d’instances. Un budget séparé borne le parcours des plans. La validation
refuse une neuvième paire active simultanée. Le rendu traite d’abord la pile
vidéo puis les calques graphiques. Les définitions héritent de la cadence,
des dimensions et du taux audio de la racine. Mélanger directement des
grilles de projet différentes demanderait une conversion explicite du temps
et une autre politique d’échantillonnage.

### Calques et poignées

La rotation est horaire en degrés dans le repère à Y descendant. Les
échelles sont des facteurs positifs et l’ancre est un décalage en pixels
depuis le centre. La matrice de la base se lit par lignes. Le centre projeté
inclut l’ancre une seule fois. La pose initiale du parent fixe le repère de
l’enfant. Les rotations des calques, leurs échelles et leurs ancres sont des
réglages statiques. Les courbes de position, taille et opacité restent
animables. Les transformations neutres conservent le chemin de calcul
historique des translations et du texte.

`TitleRelations` résout le centre, la base et la base inverse du parent,
y compris pour un objet nul ou une forme de cache. La validation refuse les
cycles, les matrices non inversibles et les coefficients de base ou inverses
supérieurs à 256 en valeur absolue. Le moniteur convertit le déplacement
de la souris au moyen de l’inverse du parent pris à la pression. Un quart de
tour conserve exactement l’axe perpendiculaire. Les contours des glyphes
transformés sont projetés avant anticrénelage sur une grille 8 × 8, avec un
plafond de 65 536 segments par glyphe. L’épaisseur du trait reste exprimée
en pixels de sortie.

### Contrôle et livraison

Le contrôle avant export est annulable. Le ticket associe demande, session,
instantané, plage et chemin. La confirmation consomme ce ticket. La file
conserve l’instantané et le moteur répète les vérifications utiles avant
l’encodage. La destination est protégée par la publication exclusive.

Le pilote QtTest, le binaire distribué et la CLI sont identifiés séparément
dans les mesures. Le lecteur de preuves recalcule les seuils à partir des
traces, rattache les essais au code et refuse les données manquantes.
Le signal Qt ne prouve ni l’affichage physique ni le son entendu. Une
livraison stable exige aussi les observations du poste, les essais CPU et
QRhi, le paquet effectivement testé et une signature vérifiée. Le refus
de qualification laisse utilisables les sorties de développement locales.

### Corrections de raccord vérifiées avant la livraison

La révision croisée a reproduit une différence entre le décalage annoncé
et l’action exécutée lorsqu’une instance masquait le début d’un plan.
`EditClipRange` isole maintenant les bords sur la copie transactionnelle
avant de rogner ou retirer la portion visible. Les coupes, le changement de
phase et la propagation forment une seule étape d’annulation. Le décompte
de la boîte de confirmation inclut les fragments qui suivent la fenêtre
de travail. Les modes libre, insertion avec propagation et écrasement
vérifient la borne de fin autant que la borne de début.

La projection graphique conserve la véritable position des fondus. Le
retard du son se calcule avant le recadrage par l’instance. Les extrémités
sonores dont l’image se trouve hors champ ont un repère distinct, sans plan
vidéo fictif qui deviendrait une cible de coupe. Les tracés emploient des
fractions d’image, les commandes conservent les trames stéréo entières.
L’effacement d’une clé de vitesse devenue invisible ne doit pas confondre
une inversion en cours de plan avec une inversion depuis sa fin.

Le précontrôle et le mixage partagent le découpage en trames audibles.
Un maintien à vitesse nulle ou un palier de gain nul n’exige aucun décodage
audio sur ce segment. Une rampe qui démarre à zéro exige le média. L’analyse
de l’opacité vidéo conserve les instants signés des réserves de fondu.
Les glyphes d’un titre avec cache sont contrôlés sur l’intersection des
périodes du titre et du cache. Les tests comparent le refus ou l’acceptation
du précontrôle et de l’export réel pour ces cas.

### Identité du binaire contrôlé

La chaîne CXX-Qt 0.10 vide l’environnement avant de lancer `rcc`. Dans
cette configuration, définir `SOURCE_DATE_EPOCH` pour dpkg ne suffit pas
à fixer la date du catalogue de traduction dans les ressources liées.
L’éditeur changeait d’empreinte après une nouvelle compilation, alors que
le catalogue et le programme de rendu restaient identiques.

Le profil de livraison de `scripts/release.py` donne à CXX-Qt les arguments
`--format-version 1 --no-zstd` du compilateur de ressources. Ce format
n’incorpore pas les dates de modification. Les options sont suivies par
Cargo. Le changement de profil déclenche donc une nouvelle construction
du module. Le fichier source du catalogue et les dates des fichiers de
travail de l’utilisateur restent intacts.

Cargo surveille également les deux fichiers générés `translations.qrc` et
`en.qm`. Une écriture systématique les rendait plus récents que l’appel au
script de construction. Le script compare le contenu avant de les écrire.
Il retire la sortie intermédiaire de Qt Linguist dès sa lecture.

Pour reproduire le contrôle, définir `LRELEASE` avec le chemin absolu de
l’outil Qt utilisé.
La cible Cargo peut être externe. Le changement de chemin de l’outil force
une nouvelle génération du même catalogue. Les commandes suivantes
vérifient les deux fichiers sur le même poste avec la même chaîne.

```sh
essai=$(mktemp -d) || exit 1
python3 -B scripts/release.py
sha256sum "${CARGO_TARGET_DIR:-target}"/release/genmovie-maker \
  "${CARGO_TARGET_DIR:-target}"/release/genmovie-render > "$essai/avant"
ln -s "$LRELEASE" "$essai/lrelease-verification"
LRELEASE="$essai/lrelease-verification" python3 -B scripts/release.py
sha256sum --check "$essai/avant"
```

Deux compilations successives ont produit les mêmes fichiers. Une autre
compilation complète après passage par le pilote de test a donné une
empreinte différente pour l’éditeur. L’identité binaire entre constructions
indépendantes reste à étudier. Le lien entre le paquet et la mesure repose
sur la conservation des exécutables essayés.

La commande de paquet avec `--proof` conserve les binaires existants,
recalcule les seuils dans le répertoire de mesures et compare également
les deux copies destinées au paquet. La recompilation automatique reste
réservée à la préparation de paquets de développement sans mesures.
Le mode stable impose ce contrôle logiciel. La qualification physique du
paquet construit et sa signature viennent ensuite.

## 0.8.0 • fenêtre, identité et parcours clavier

### Du projet au moniteur

La fenêtre Qt conserve son titre système pour les sélecteurs de fenêtres.
`Qt.FramelessWindowHint` retire la décoration extérieure. `StudioHeader`
assemble la barre de titre, le menu Projet et les commandes de lecture.
`StudioTitleBar` affiche le nom, les modifications et la lecture seule à
partir du même état que l’inspecteur. Le titre reste disponible pour le
déplacement. Le renommage passe par F2 ou le menu. Les trois boutons de
fenêtre délèguent leurs actions à Qt. La fermeture suit le même chemin
que le raccourci système et le menu Quitter.

Les coordonnées sont en pixels logiques. La barre mesure 42, 44 ou 48
pixels selon la place disponible. Le glissement commence au seuil système.
`WindowEdges` réserve 5 pixels sur les bords et 10 dans les coins, en
fenêtre normale. Les opérations `startSystemMove` et `startSystemResize`
laissent au bureau le placement, les écrans et les contraintes. Les contrôles
hors écran vérifient la géométrie des huit zones. Le déplacement effectif et
l’ancrage relèvent de la recette GNOME.

En dessous de 1 070 pixels de large, la disposition se choisit dans un menu
positionné sur la disposition courante. En dessous de 990, les panneaux
latéraux partagent la place disponible sans écraser les préférences
enregistrées. Dans la vue agrandie, le transport rejoint le bandeau, les
poignées d’édition sont désactivées et la position courante est conservée.
Un projet vide redonne la hauteur du graphe aux pistes. Les premières
actions dépendent de la présence de sources et du droit d’écriture.

### Logo et distribution

Le symbole original de `desktop/qml/GenMovie.svg` est un G ouvert dont le contour
forme un bouton de lecture. La traverse découpe la pointe. Un tracé et un
carré arrondi suffisent à la silhouette. Le turquoise de sélection et les
bleus du studio assurent la continuité avec la famille visuelle OGEN.
Le SVG est original, sous GPL-3.0-only, sans police, image incorporée ni
chargement externe. Le bandeau, le moniteur vide, QIcon et l’icône scalable
du paquet utilisent ce même fichier. L’identifiant de bureau
`io.github.ogen_technologies.genmoviemaker` reste inchangé.

![Rendu Qt du dessin de 256 à 16 pixels](logo-0.8.png)

### Commandes et sauvegarde

Les raccourcis restent centralisés dans la palette. Le chutier possède son
filtre local, insensible à la casse et aux accents. Les flèches parcourent
les résultats, Entrée sélectionne et Maj+F10 ouvre les actions du média.
Un résultat masqué ne peut plus servir à une insertion. Le chutier efface
le filtre et la sélection locale au changement de session. Les séparateurs
prennent les flèches de leur axe. Les boutons activés au clavier conservent
Espace, tandis qu’après un clic souris la lecture reste accessible.

Le compteur ouvre une saisie d’indice dans [0, durée[. K met en pause et
Espace pendant la lecture revient à la position de départ. Le chutier,
l’inspecteur et les en-têtes de pistes reprennent les états du contrôleur
pour les commandes de verrouillage, de solo, de lecture seule et d’import.
Les noms et chemins sont rendus comme texte dans les infobulles.

La confirmation de changement d’un projet modifié propose la sauvegarde,
l’abandon explicite ou l’annulation. Le sélecteur de dossier consomme une
seule demande, effacée aussi en cas d’annulation. La suite exige la réussite
de la commande Rust et un projet sans modification en attente. Un refus
rend le diagnostic et garde la session. Le schéma 5, le journal et les
originaux restent inchangés.

Le pilote QtTest de validation exerce ces transitions dans la fenêtre réelle
sur des sessions isolées. Il lit le manifeste créé après un enregistrement
et provoque aussi une erreur de dossier. Il est absent du binaire distribué.
Voir le [registre des essais](VALIDATION.md) pour les limites matérielles.

## 2026-12-30 · 0.9.0, document et édition

Le schéma 6 ajoute une pile facultative au réglage de chaque plan. Les
versions 1 à 5 s’ouvrent en lecture seule et se convertissent dans un autre
dossier. Une ancienne version qui contient déjà une pile est refusée.
Les réglages historiques gardent leur ordre. Les cinq corrections
supplémentaires s’appliquent en lumière linéaire avant le fondu, dans l’ordre
de la liste. Une correction désactivée ou neutre ne modifie pas les pixels.
La pile contient au plus huit occurrences. Chaque copie ou coupe alloue
de nouvelles identités. Déplacer une occurrence conserve son identité,
sa valeur et son état. Annuler et rétablir restituent les mêmes identités.

Les reçus du contrôleur expriment les plages du programme sous forme
d’intervalles demi-ouverts en images. Ils couvrent les effets des raccords,
des pistes son et des définitions partagées. L’éditeur conserve une surface
exacte si la transaction suivante laisse intacte l’image courante, le média
et la qualité. Un geste provisoire, une lecture, une recherche en proxy,
une autre session ou une réponse tardive imposent une nouvelle évaluation.
Les reçus des producteurs asynchrones sont limités à 256 entrées et 4 Mio.
Après expiration, un rejeu est refusé avec demande de relecture du document.

Le choix d’un autre projet prépare le document cible et son verrou avant
d’abandonner l’ancien. Sauvegarder et abandonner sont ordonnés avec les
écritures du journal. Le contrôleur suspend les commandes durables jusqu’au
reçu de la révision. La création d’une copie s’exécute hors du fil graphique.
Si elle échoue, l’éditeur conserve le document courant. Lors d’un abandon
explicite, le stockage coupe la branche à la base enregistrée, y compris si
le journal a été compacté. En cas de double avarie des manifestes, la base
de secours retrouvée à l’ouverture reste protégée.

## 2026-12-30 · 0.9.0, chutier et lecture

Le sélecteur Ctrl+I et un dépôt sur le chutier ajoutent uniquement les
sources. Un dépôt sur le programme ajoute en fin de piste. Sur la timeline,
la cible du pointeur fixe la piste et l’image. Une sélection multiple est
insérée par une commande groupée. La file d’import est locale à la session
et limitée à 512 entrées. Chaque résultat est vérifié sur la génération
et la révision qui ont déclenché l’analyse. Une erreur laisse une ligne
réessayable et la conversion HDR vers SDR exige un accord pour ce fichier.

La source a sa propre tête, résolue sur la grille rationnelle du projet.
Le son en lecture avant emprunte le même producteur de blocs stéréo que le
programme avec la matrice et les automations du montage écartées. J recule
sans son. L’interface indique le passage à l’horloge monotone si la sortie
ALSA manque. Les vignettes et enveloppes sont calculées par deux tâches
sérialisées chacune. La vue ne reçoit que les nouvelles colonnes de crêtes.
Une erreur d’analyse audio laisse la vignette et le fichier disponibles.

## 2026-12-30 · 0.9.0, composition Qt

La référence de rendu et l’arrêt sur image restent sur CPU. Pour la lecture
avec `--compositor qrhi`, le moteur peut transmettre deux plans opaques
décodés à la même définition, le poids du second et une surcouche de texte
linéaire prémultipliée. Le shader décode les deux entrées Rec.709, mélange
en linéaire, applique le texte et réencode l’image. Si une transformation
ou un calque sort du périmètre, le moteur réévalue le plan complet sur CPU.
Les proxies, les instruments, les variantes et la lecture synthétique
empruntent également la voie CPU. Le mode accéléré limite l’avance à une
image triple en 1080p, aucune en UHD.

Les images empruntées à Rust sont copiées au cours de l’appel CXX, avec
taille vérifiée et publication commune du numéro de requête. Seul Qt crée
et détruit les textures du ShaderEffect sur le fil graphique. La sonde
vérifie la série, les dimensions des trois textures, le shader sélectionné
et le signal de présentation Qt. Les plateformes Qt offscreen et minimal
démarrent explicitement en logiciel. Le test d’initialisation Vulkan hors
écran a révélé l’absence de surface Vulkan sur le greffon de ce poste.

Le shader original GPL-3.0-only est fourni sous ses deux formes, source et
ressource Qt. Le fichier QSB a été produit par Qt Shader Tools 6.11.2 au
format compatible 6.4, avec les variantes SPIR-V 100 et GLSL 100 es, 120,
150. Les modules privés de Qt ne sont pas requis. Depuis `app/`, pour le
régénérer après modification du GLSL et lire les liaisons de textures, lancer

```sh
qsb --glsl "100 es,120,150" --qsbversion 64 -o desktop/shaders/mix.frag.qsb desktop/shaders/mix.frag
qsb -d desktop/shaders/mix.frag.qsb
```

Le contrôle sur pilote Intel reste nécessaire. La sonde logicielle n’établit
ni la précision de la fusion matérielle, ni son coût de transfert ou sa
récupération après perte du périphérique.

## 2026-12-30 · Bibliothèque d’effets et mouvements

L’intégrateur conserve les interfaces publiques, les identifiants des effets
dans le domaine, la pile du compositeur, les commandes Qt, le catalogue,
les traductions, le verrou Cargo et la recette. Les lots travaillent en
parallèle dans trois modules privés distincts.

- `core/src/presets.rs` expose `MotionPreset` et
  `SequenceView::motion_preset(self, id: ClipId, preset: MotionPreset, visible: Range<u64>, frames: u64, replace: bool) -> Result<(Action, PropertyKind), String>`.
  La plage est celle de la pose visible dans la définition, fin exclue.
  Zéro image de durée demande la plage entière. Un groupe de commandes
  local pose des clés ordinaires. L’intégrateur le rattache à la séquence
  active. Seules les courbes ciblées sont remplacées, après accord explicite.
  Essais de raccord sur titres, plans, verrous, annulation et cas courts.
- `composite/src/effects/grade.rs` expose `Grade::new(kind: EffectKind,
  amount: f32) -> Option<Grade>` puis `apply(self, color: Linear) -> Linear`.
  La couleur est en B, V, R linéaire droit. Le montant est signé entre
  −1 et 1 pour Shadows, Highlights, BlackPoint, Vibrance et Tint, en degrés
  de −180 à 180 pour Hue et entre 0 et 1 pour SplitTone, Silver, Sepia
  et Bleach. Le neutre est zéro.
- `composite/src/effects/finish.rs` expose `Finish::new(kind: EffectKind,
  amount: f32, size: [usize; 2], source_frame: u64) -> Option<Finish>` puis
  `apply(self, color: Linear, x: usize, y: usize) -> Linear`. Grain, Dust,
  LightLeak, Flare, Letterbox, Scanlines, Halftone et Posterize vont de
  0 à 1. Les coordonnées entières partent de zéro. Les variations temporelles
  dépendent de l’image source évaluée, jamais de l’horloge du poste.
- Les deux filtres préparés sont copiables et sans allocation par pixel.
  Un module renvoie None pour les types de l’autre. La validation des
  paramètres, des identifiants, de la taille et de la capacité précède
  le calcul. La pile évalue les effets dans l’ordre, borne chaque composante
  après chaque étape et conserve la couverture alpha. Aucune image voisine
  n’est lue. La voie de référence sur CPU s’applique aussi au repli GPU.
  Les essais comparent les voies simples et multicouches, la sérialisation,
  le contournement de chaque effet et l’image après coupe.

### Raccord de la bibliothèque et compatibilité en 0.10.0

- L’interface lit les identifiants, les valeurs initiales et neutres, les
  plages, la capacité et les propriétés du catalogue Rust. QML porte les
  familles, les libellés, les conversions en unités affichées et la recherche
  avec priorité aux noms. Les cinq corrections historiques restent dans le
  catalogue. Les 18 nouveaux types portent le schéma du document à 7.
  Les versions jusqu’au schéma 6 s’ouvrent en lecture seule et se convertissent
  sur copie. Un document qui déclare un effet plus récent que son schéma
  est refusé. Les 12 modèles de mouvement restent éditables sous forme de
  clés, sans catalogue requis à la réouverture.
- La fenêtre mémorise le sujet, la session et la révision à l’ouverture.
  Le contrôleur valide la plage visible et les limites de chaque propriété.
  Un modèle qui dépasse une limite échoue en entier. Le remplacement des
  clés visibles exige un accord. Les clés hors de la plage visible bloquent
  cette opération, y compris si l’utilisateur a accepté le remplacement.
  Une durée courte se place au début de la plage, sauf pour la sortie
  latérale qui s’aligne sur la fin. Les coordonnées sont relatives au cadre
  de la définition et aux valeurs de repos. Le zoom de compensation est
  calculé pour un centre fixe et un plan sans rotation.
- Le fournisseur Qt produit à la demande les aperçus sur deux scènes
  immuables de 320 × 180. La comparaison et l’animation sur 49 images
  utilisent la même évaluation que le projet. Un fil de chargement peut
  travailler sans accéder au document vivant, au cache média ni à un
  QObject de la fenêtre. La requête est bornée, le pont intercepte les
  paniques et l’image fournie à Qt possède ses octets. L’exemple est
  identifié comme tel. La commande appliquée affiche le plan réel.
- La première série en 1080p a révélé un coût supérieur à 100 ms sur de
  nombreuses entrées. Le filtre sans flou et la conversion de l’accumulateur
  de fusion vers BGRA répartissent maintenant les lignes entre huit fils
  au maximum, appelant inclus. Les tranches mutables sont disjointes. Le
  recadrage lit toute l’image d’entrée immuable. Les coordonnées des
  masques, des textures et de la couche voisine restent globales. La
  conversion finale par bandes a permis de réduire à son tour le coût
  des trois mouvements avec variation d’opacité.
- En dessous de 262 144 pixels, pendant un calcul concurrent qui mobilise
  déjà les fils auxiliaires ou sur un seul cœur, le chemin reste séquentiel.
  Les travaux déjà disponibles sont partagés entre les fils créés et
  l’appelant. Si la création d’un fil échoue, les autres finissent la file.
  La portée des emprunts se termine avant la publication de la surface.
  Le flou conserve son tampon circulaire et ses sommes verticales dans
  l’ordre d’origine. Ces règles n’ajoutent aucune dépendance au projet.
- Dans la série finale, chaque entrée est chronométrée sur le même plan
  de 100 images, en alternant les modes séquentiel et par bandes. L’essai
  compare les octets des deux surfaces pour chacune des 175 paires. Cinq
  passages sans correction mesurent séparément le coût de référence. Les
  [mesures](VALIDATION.md) distinguent cet essai de l’export combinant
  les 18 effets sur trois plans, qui vérifie aussi la conservation du son.

## 0.11.0 · interfaces avant intégration du 30 décembre 2026

Le schéma 7, les plages en images [entrée, sortie[, les PTS rationnels et
les trames stéréo à 48 kHz restent communs à la CLI, au studio et au rendu.
Le contrôleur est seul à modifier le projet. Un changement de session ou
de mode périme les requêtes précédentes, y compris les erreurs. Une paire
graphique est publiée ensemble ou remplacée par une composition CPU complète.

Le contrôle de destination retourne les octets disponibles pour l'utilisateur
et distingue minimum certain et estimation. L'échec est explicite avant
publication. Les chemins restent natifs. Le studio présente ces données
avec l'instantané du travail. Le cache d'aperçus est borné en octets et
indexé par session et source. La récupération prépare le dossier candidat
avant de libérer l'ancien. La sélection des absents reste temporaire.

Un intégrateur gère Cargo, les traductions, le pont et les actions communes.
Les lots export, moniteur et outillage sont indépendants. Le pilote de test
et la production ont des empreintes distinctes. Les relevés publiés doivent
former un ensemble complet, attribuable à une seule construction.

### Ouverture, révision et reprise du travail

Une requête d’ouverture porte la session et la révision de départ. Le
travailleur résout le chemin, ouvre le magasin, prépare le contrôleur et
vérifie les originaux. Il peut s’arrêter entre deux accès et pendant le
calcul des empreintes. Un appel de fichier bloqué par le système peut
retarder cette annulation. La fenêtre continue de traiter ses événements.
Le dialogue de résolution présente le chemin natif sous forme lisible et le
nombre de plans par définition, sans multiplier ce nombre par les occurrences.

Le contrôleur candidat reste indépendant de la fenêtre. La décision sur les
originaux précède toute demande d’abandon du journal de départ. En lecture
seule volontaire, le candidat rend son verrou. Un abandon en attente doit
être confirmé par le fil du journal avant le changement de session.
Une sauvegarde sous un nouveau nom crée un nouveau dossier. Le schéma reste
à 7. Aucune conversion automatique des manifestes de la version 0.10.

La méthode `submit_checked` distingue génération périmée, révision obsolète,
collision de numéro, reçu expiré et refus métier. Le résultat rejouable
reste la révision appliquée, les plages touchées et les identifiants
alloués. L’appel historique `submit` conserve sa signature. Les messages
d’ouverture, d’import, d’enregistrement et de copie associent un code
localisable à la cause technique lorsqu’elle est utile.

### Vignettes, formes d’onde et format de départ

Les demandes du chutier et de la sélection partagent une liste ordonnée
par utilisation récente. Le cache réserve un budget de 64 Mio pour les
pixels et les nombres des aperçus. Avec 320 × 180 pixels BGRA et 512
colonnes de quatre nombres en double précision, cela donne 271 entrées.
Le budget exclut les objets Qt, les décodeurs, les index disque et les
textures du graphe. Les demandes sont regroupées après 60 ms sans changement
de la zone visible et limitées à 96 sources par message. Douze entrées
peuvent démarrer avant la première demande. La limite de la file d’import
reste indépendante.

Une analyse PCM et un décodage vidéo peuvent travailler en parallèle.
L’éviction annule les deux tâches du média concerné et retire sa forme
d’onde de la vue. L’acceptation contrôle la session, l’identité et la
présence dans la liste. Une erreur de décodage du programme déclenche une
vérification ciblée sur les sources du plan temporel. Une première insertion
peut demander de nouveau les dimensions si le chutier a été rouvert. La
réponse s’applique seulement à la révision concernée.

### Surface du programme et temps affiché

Les requêtes de prévisualisation sont périmées à chaque changement de mode
de composition. Un retour tardif, y compris une erreur, ne peut remplacer la
dernière image complète. Le pont publie ensemble les trois textures, leur
poids et le numéro de l’image. Les emprunts Rust expirent après les copies
Qt. Le fournisseur peut recomposer les copies sur CPU si la surface ou le
shader devient indisponible. Voir aussi les limites de la [recette sur
le poste](RECETTE-NATIVE.md).

La numérotation compensée ne modifie que l’affichage et la saisie.
Le domaine et la CLI manipulent des indices entiers. La fonction de
présentation de Qt suit les mêmes sauts de minute avec un contrôle inverse.
La sélection des calques parcourt les intervalles actifs sur demande.
La pile d’effets copiée est un instantané de session. Le collage revalide
la révision et le jeton de copie, puis remplace la pile dans une transaction
du contrôleur. Les réglages de base et les clés du plan restent indépendants.

### Moteur et qualification

Conserver la voie des lecteurs FFmpeg persistants isolés pour la 0.11.
Les fichiers de développement de libavcodec sont absents de pkg-config.
Aucun gain mesuré ne justifie de modifier le comportement du lecteur,
les frontières d’isolation ou la voie de récupération. Toute comparaison
ultérieure devra reprendre les mêmes positions VFR, pixels, trames audio,
gestes interrompus et séries de mémoire avec un SDK disponible.
La politique de couleur, les limites de l’estimation d’export et les
contrôles sur descripteur sont détaillés dans [MEDIA.md](MEDIA.md).

Le pilote de gestes est conservé séparément, identifié et exclu du paquet.
Les mesures de fin sont vérifiées dans un dossier de préparation avant
publication. Une reprise vérifie chaque lien déjà présent et refuse un
fichier étranger. Le reçu logiciel est publié en dernier. Les données
d’une acquisition physique restent distinctes des traces hors écran.

## 0.11.1 · navigation UHD et contrôle des délais du 30 décembre 2026

### Protocole avant changement du lecteur

Reprendre la mire VFR 3 840 × 2 160, le titre, le montage à 25 i/s et
les cinq gestes Qt de vingt déplacements. Maintenir les quatre sauts de
chauffe de chaque geste hors statistique. Le budget reste de 100 ms au
95ᵉ percentile. Pour chaque relâchement, comparer l’image publiée à
la CLI de référence. Ajouter un contrôle en petite définition de toute
la trajectoire, chauffe comprise, par rapport à un décodage continu.
Vérifier séparément les recherches fractionnaires contre les PTS et les
empreintes de toutes les images de la source, avec et sans index.

### Du calcul à la fenêtre

Le lecteur programme dépose son résultat, libère le verrou puis prévient
l’interface pour les déplacements et les images à l’arrêt. Il ne transporte
aucune référence au contrôleur. Le jeton de file CXX-Qt vérifie la durée
de vie du Studio et regroupe les réveils en attente. L’appel différé de QML
évite de rentrer dans le contrôleur pendant l’émission du signal. Le
contrôleur vérifie encore session, révision, génération, demande et image
au moment de consommer le résultat. Un réveil tardif ne peut republier une
ancienne texture. Le signal est sans charge utile. La lecture audio et
vidéo conserve sa propre horloge et l’interrogation périodique reste
disponible si le signal ne peut être transmis.

Le pilote de test utilise la boucle d’événements Qt pendant chaque saut.
Une connexion en file avec contexte local le réveille après un échange.
L’horodatage utilisé est celui du premier échange de la texture demandée.
Une fermeture de la fenêtre, une erreur ou une attente supérieure à
cinq secondes invalident le résultat. Le pilote historique dormait
périodiquement dans la boucle graphique. Comparer les produits à pilote
équivalent et isoler la mesure du changement de pilote.

### Séparer l’image à l’arrêt et le départ de la lecture

La notification plus rapide de l’aperçu a révélé une course dans le
scénario de lecture. Le pilote démarrait le transport dès la publication
de l’image fixe. Son échange pouvait encore survenir après le départ de
l’horloge, puis l’image 0 repassait dans la trace avec une nouvelle requête.
Le contrôle de monotonie a refusé la première campagne.

Le scénario attend désormais le signal `frameSwapped` d’une texture
identifiée avant de commander la lecture. Le fil du graphe renvoie à la
fenêtre le numéro de requête et l’indice d’image par la file Qt. La
destruction de la fenêtre annule les rappels. Le scénario vérifie sur le
fil de l’interface que la surface est encore l’original exact, puis
inscrit `GM_STILL` et lance le transport. Le lecteur de traces exige un
seul repère initial, à l’image 0, avant les `GM_SWAP`. Les identifiants
doivent croître dès la première présentation en lecture. Les doublons
d’image restent interdits pendant la chauffe et pendant la mesure.
Le même contrôle s’applique au témoin NTSC. Le transport normal ne dépend
pas de cette instrumentation.

### Attendre la proposition de format dans le chutier

L’insertion peut déclencher une lecture des dimensions en arrière-plan.
Qt programme ensuite l’affichage du dialogue. Le contrôle par lot
échouait parfois dès le premier passage du minuteur après l’insertion.
Le scénario vérifie maintenant le dialogue et son action de confirmation
pour l’original retrouvé, le lot et le premier plan déposé. L’attente du
dialogue est bornée à cinq secondes. Le scénario refuse une autre page
et contrôle ensuite le cadrage, l’ordre des plans et l’annulation.

### Délais, coût mémoire et intégration

La fonction Cargo `preview-timings` de gm-media est activée par le pilote
`native-validation`. La mesure interne additionne les lectures d’image
abouties sur toutes les couches du rendu. Le reste du temps de travail
inclut notamment transformations, titrage, composition et gestion des
tampons. Les cinq durées internes décomposent le temps entre soumission
et publication. Le geste Qt inclut aussi le traitement avant soumission et
la présentation après publication. Cette différence est calculée pour
chaque mouvement avant d’établir ses centiles.

En un seul appel sur le workspace, Cargo unifiait les fonctionnalités
de `gm-media` pour le pilote et la CLI. Les compteurs changeaient ainsi
l’exécutable de référence. Le contrôle final des empreintes a refusé la
campagne concernée. Le script `release.py --validation` construit
maintenant le workspace de production, puis le studio instrumenté seul
dans la même cible Cargo. La préparation rapproche le pilote initial,
le pilote isolé, le relevé des gestes et les exécutables de production
avant de valider la première étape. La CLI doit rester identique et le
studio de livraison doit être distinct du pilote.

La [politique de lecture](MEDIA.md) réserve la recherche raccourcie à
des cas dont l’origine temporelle est connue. Le lecteur de la CLI et
l’export restent sur le parcours de référence. La mesure de mémoire
additionne les RSS du studio et de ses processus enfants. Elle peut
compter plusieurs fois des pages partagées et manquer un pic entre deux
observations. Le [registre](VALIDATION.md) décrit le compromis mesuré.

La simulation de mise à niveau utilise le manifeste Bibliothèque extrait
de l’ancien paquet. Elle compare 30 positions et, depuis la 0.11.0, les
empreintes RVB de six images calculées par deux versions de la CLI.
L’exemplaire modifiable de la démo peut rester ouvert pendant cette étape.

## 0.12.0 · De la sélection du plan à la livraison de l’extrait

### Une plage commune à la lecture et à la sortie

Le point de montage reste sur la grille absolue du programme, y compris
dans une composition. **X** interroge la paire active. Les commandes de
bord utilisent la recherche dichotomique des plans triés par piste. Une
coupe a une seule date et un vide en a deux. Le transport et la sortie
traitent la composition entière entre ces deux dates.

`WorkRange.qml` porte les deux marques de la fenêtre. Une borne implicite
suit le bord correspondant. Une entrée explicite à zéro reste visible.
Le panneau de précision et les poignées ont un brouillon annulable.
On valide simultanément les deux nombres entiers après contrôle des
limites. Un changement de contexte rend le geste caduc. Le raccourcissement
de la séquence borne la sortie ou efface une entrée devenue impossible.
Aucun champ ajouté au manifeste de schéma 7, aucune révision consommée.

Le panneau et le résumé d’export présentent la dernière image incluse.
La fin exclusive est celle du domaine Rust, du transport et de la CLI.
La préparation de sortie compare les bornes, la génération de session
et la révision. Après confirmation, un changement de marques dans le
studio laisse intact l’instantané confié à la file de rendus.

### Horloge et son

La commande `playRange` du studio envoie `start`, `end`, `looping`,
`baseSession` et `baseRevision`. Elle contrôle la demande avant de
suspendre une autre lecture. Le temps de l’extrait commence à la
publication de la première image de la bonne génération de prévisualisation.
Cette publication précède la présentation physique par l’écran. Le délai
d’attente de 30 secondes ramène à la position initiale en cas d’échec.
La boucle d’une seule image conserve sa surface.

L’intervalle PCM est la différence des deux positions absolues à 48 kHz,
ce qui préserve la phase à 30 000/1 001 images/s. Le test d’audibilité
utilise `needs_audio` comme le contrôle de livraison. Les boucles jusqu’à
144 000 trames stéréo peuvent réutiliser un seul décodage. Au-delà, le
producteur rejoue les plans dans une file de 24 000 trames, indépendante
de la durée du film. Pour une lecture sans boucle, le fil propriétaire
d’ALSA démarre le PCM s’il reste préparé après la dernière écriture.
Cela couvre les extraits plus courts que le seuil et les fins de lecture
après récupération. L’essai ALSA virtuel vérifie le changement d’état.
L’écoute sur le poste reste dans la [recette native](RECETTE-NATIVE.md).

### Preuve de raccord

Le scénario Qt choisit 75 à 124 sur Mouvement, confirme l’export puis
efface les marques pendant le rendu. Le contrôle sans perte recalcule
les pixels et les échantillons depuis le projet. Un second contrôle
compare au film complet décodé indépendamment, via la suite ordonnée
des 50 empreintes BGRA et les 96 000 trames PCM de la tranche. Sept
surfaces Qt de l’extrait conservent leurs indices absolus. Les trois
positions communes aux deux séries de mesures doivent aussi concorder.

### Recherche des modèles

À la saisie de « zo », l’interface française retrouvait Zoom avant mais
la version anglaise ne trouvait pas Push in. Le catalogue prépare une
représentation de recherche des noms, termes de montage, identifiants
et descriptions. La recherche reste limitée à la famille affichée.
Les préfixes des noms précèdent les autres correspondances dans le
nom, puis les synonymes et enfin les descriptions. La normalisation
des accents et des séparateurs ne change ni les libellés affichés,
ni les clés des projets. Un parcours Qt en anglais couvre désormais
cette recherche, les gestes et le retour du focus dans la petite fenêtre.

## 1.2.0 · numérotation et documentation publique du 30 décembre 2026

La version de référence vient de `workspace.package.version`. Les six
composants l’héritent. Le studio fournit cette valeur à Qt et à sa commande
`--version` sans exiger d’affichage. La fenêtre À propos lit directement
`Qt.application.version`. Le moteur de rendu suit la même version Cargo.
L’identité du lanceur, l’icône, le format de projet et la version de
l’interface QML restent inchangés. Le champ `Version=1.5` du fichier
`.desktop` décrit le format de cette entrée de bureau.

Le contrôle `scripts/release_info.py` rapproche le verrou, les manifestes
locaux, Debian, AppStream, les titres des manuels, les notes de version et
les commandes de vérification et d’installation des deux README. Le paquet
extrait est à nouveau interrogé sur la version de ses deux exécutables.
Les tests introduisent volontairement une divergence pour chaque source.
Les scripts conservent les exigences de signature et de preuve des
livraisons stables. La 1.2.0 est marquée `development` dans AppStream.

Les pages d’accueil suivent le parcours d’un utilisateur du paquet.
Le manuel, les guides de contribution et les notes de version sont livrés
dans le dépôt, l’archive des sources et le paquet. Le paquet reprend les
documents inclus dans l’archive et préserve leurs chemins relatifs.
La vérification compare les octets de chaque fichier, y compris les
captures et les exemples de montage fournis sous `docs/`.
Un clone neuf ne dépend plus des projets
préparés dans le dossier local `dist/`. Les mesures historiques gardent le
numéro des exécutables essayés et sont distinctes du nouveau registre.
