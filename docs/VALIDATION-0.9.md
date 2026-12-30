# GenMovie Maker 0.9.0 · registre des essais

**30 décembre 2026** · Préversion de développement locale pour Ubuntu amd64.
Le dossier `dist/genmovie-maker-0.9.0-validation` relie les sept traces,
l’empreinte du code, le pilote QtTest et les deux exécutables de production.
Les essais portent sur les sources locales modifiées depuis f7975c5. Le
code exact est identifié par le champ `code` du relevé et livré en archive.
Les [mesures](MESURES-0.9.txt) en donnent les valeurs et les empreintes.
Le [registre 0.8](VALIDATION-0.8.md) conserve les essais précédents.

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
RUST_TEST_THREADS=3 python3 -B scripts/qualify.py --prepare mesures-09
python3 -B scripts/qualify.py --finish mesures-09
python3 -B scripts/qualify.py --software mesures-09
```

Après une interruption de la préparation, `--resume mesures-09` vérifie les
lots complets et relance les suivants. Un changement du code, du système,
des exécutables ou des traces enlève la possibilité de les réutiliser.
Après la préparation, les binaires de production remplacent ceux de test.
La lecture et l’export s’exécutent sur les binaires distribués.

## Couverture

- Les quatre tests du contrat indépendant restent séparés de l’application.
  Le workspace exécute 317 tests ordinaires. Les six essais Rust longs ou
  de mesure sont lancés séparément. Les contrôles Python de qualification
  couvrent 19 cas, dont la reprise, les traces altérées, les mesures
  réutilisées et les rapports d’export incohérents.
- Cargo fmt, Clippy avec tous les modules, cibles et fonctionnalités,
  et le catalogue anglais de 963 messages sont contrôlés hors connexion.
- Les tests du document couvrent l’abandon d’une branche après compactage,
  la récupération par une base vérifiée après double avarie des manifestes,
  l’absence de base fiable, les erreurs de synchronisation, la conservation
  des originaux et la migration vers une copie de schéma 6.
- Les tests du moteur contrôlent les correspondances PTS, les délais de
  démarrage des pistes, l’alpha, les décalages audio, les recherches en
  arrière, les enveloppes stéréo et les têtes de lecture conservées de
  part et d’autre de deux coupes simultanées. Un autre scénario parcourt
  30 000 images et 48 048 000 trames stéréo à cadence fractionnaire.

## Parcours de la fenêtre

Le pilote QtTest effectue les gestes de montage, navigation au clavier,
recherche, restauration du focus, redimensionnement, transport et fermeture.
Il tente une sauvegarde dans un fichier déjà occupé, sauvegarde dans un autre
dossier, modifie le nom, abandonne la révision puis rouvre le projet pour
contrôler la valeur enregistrée. Les cinq tailles et facteurs d’échelle sont
1 440 × 940 à 100 %, 680 × 450 à 100 %, 1 100 × 700 à 150 %, 1 366 × 768 à
125 % et 1 540 × 980 à 100 %. Les 21 captures de contrôle couvrent sept
configurations sur Mouvement en français, Superposition en anglais et Portrait.

Le parcours QML sur la fenêtre native introduit un média absent, puis deux
fichiers locaux. Les deux fichiers valides arrivent au chutier, sont insérés
en une transaction puis retirés par Annuler. Le scénario vérifie la proposition
de format, les bornes du moniteur source, le retour arrière, l’indépendance
de la tête programme, l’insertion avec décalage, l’écrasement et la pile
d’effets. Il contrôle aussi les variantes, les compositions, la conversion
sur copie, les sous-titres et l’index partagé avec l’outil en ligne de commande.

Un essai préliminaire a été interrompu pendant la fenêtre. Un autre a dépassé
le délai d’attente au lancement de la lecture compacte. Le pilote attend
désormais l’image exacte et la fin de la disposition, vérifie le déclenchement
du transport et isole la configuration ALSA des gestes. La série retenue
utilise cette procédure et les empreintes des lots complets.

Le contrôle du glissement a détecté une signature graphique absente lorsque
la lecture était à l’arrêt. Le pilote publie maintenant le moteur observé
dès la première texture présentée. Le contrôle refuse une signature absente,
inattendue ou multiple. Un autre passage a montré qu’un sous-dossier
d’index VFR survivait à la fin d’un test. Un test de régression couvre son
nettoyage. La création exclusive des dossiers d’essai tolère la réutilisation
d’un numéro de processus sans toucher aux répertoires précédents.

## Concordance du montage et des sorties

Le vérificateur de référence compare les pixels BGRA et le PCM décodés de
chaque film sans perte. Il vérifie aussi sept images du fournisseur Qt par
film. Les 49 images contrôlées sont identiques aux images FFV1, hors guides.

| Film | Images | Trames PCM stéréo | Contrôle |
|---|---:|---:|---|
| Témoin | 200 | 384 000 | Révision figée pendant une modification |
| Raccord | 200 | 384 000 | Deux sources importées, coupe, titre et courbe |
| Mouvement | 200 | 384 000 | Transformations animées et mixage conservé |
| Superposition | 200 | 384 000 | Deux paires de pistes, fondu et décalage de 240 trames |
| Portrait | 200 | 384 000 | Image verticale et même son que Superposition |
| Calques | 71 | 136 320 | Parent, forme et cache alpha |
| Séquence | 200 | 384 000 | Montage imbriqué, coupe et copie indépendante |

Le témoin à 30 000/1 001 i/s lit deux fichiers FFV1/FLAC de 64 × 36 pixels
avec 300 coupes et 20 titres. Il traite 17 983 images et 28 801 572 trames
PCM pour couvrir dix minutes. Les deux séries de 60 couples flash/impulsion
incluent le décalage voulu de la seconde piste. Les valeurs sont vérifiées
sur la grille rationnelle à 48 kHz. Une image dure environ 33,367 ms.
Le témoin logiciel ne mesure ni la dalle ni le casque.

## Mesures de la série retenue

Les temps sont exprimés en millisecondes. Les centiles utilisent le rang
entier supérieur. Les budgets du geste et du proxy s’appliquent au p95.

| Mesure | N | Médiane | p95 | p99 | Maximum | Hors budget |
|---|---:|---:|---:|---:|---:|---:|
| Geste Qt sur 2 000 plans | 100 | 5,688 | 6,149 | 6,318 | 9,202 | 0 |
| Recherche en proxy UHD chaud | 100 | 77,362 | 97,179 | 97,96 | 98,211 | 0 |
| Original au relâchement | 5 | 553,578 | 563,249 | 563,249 | 563,249 | — |
| Écart audio et vidéo hors ligne | 120 | 8,2708 | 16,6333 | 18,7625 | 18,8625 | 0 |
| Écart absolu aux bornes de présentation | 1 500 | 20,7708 | 23,6042 | 24,125 | 25,9167 | — |

Aucun des 100 gestes n’a dépassé 33 ms. Les 100 recherches alternées en
proxy sont restées sous 100 ms sur la série retenue. La marge au p95
est inférieure à 3 ms. Pour les cinq relâchements, l’original a été
comparé aux pixels calculés séparément par la CLI à la même position.

Après 50 images de chauffe, les 1 500 images des 60 secondes de lecture
sont arrivées dans leur intervalle de 40 ms. Aucune image absente, en
avance ou en retard. Le montage superpose deux sources H.264/FLAC et
un titre en 1080p25. La mesure utilise l’horloge de repli vidéo.

Les 30 cycles d’ouverture et de fermeture du document se terminent avec
235 920 Kio de mémoire résidente. Les cinq derniers cycles oscillent
entre 235 280 et 235 920 Kio, avec 16 descripteurs et 14 fils d’exécution.
Ce point de mesure concerne le processus de la fenêtre hors écran.

### Exports MP4

Les dix fichiers décodés ont la même empreinte SHA-256. Chacun contient
200 images AVC avec une piste AAC stéréo à 48 kHz. Les rapports du moteur
indiquent 384 000 trames PCM fournies à l’encodeur. Les durées des deux
pistes restent à moins de 30 ms de la durée attendue de huit secondes.

| Mesure sur les dix exports | Minimum | Médiane | Maximum |
|---|---:|---:|---:|
| Durée du processus en secondes | 14,435 | 14,814 | 15,195 |
| Débit du rendu en images par seconde | 13,165 | 13,426 | 13,858 |
| Pic RSS observé en Mio | 353,418 | 353,859 | 390,684 |

Le temps externe inclut le lancement de la commande. Le débit utilise
le temps interne du moteur. La mémoire résidente est échantillonnée
toutes les 100 ms pendant la production des images et à la dernière image.
La somme inclut le moteur et les processus de traitement observables.
Un pic plus court que l’intervalle peut lui échapper.

### Comparaisons sur CPU

Cinq passages alternés par variante comparent les mêmes images. Les résultats
ci-dessous expriment les médianes de traitement et excluent l’affichage Qt.

| Travail chronométré | Référence | Avec optimisation |
|---|---:|---:|
| Dix sauts entre deux zones éloignées | 364,379 ms | 138,116 ms |
| Retour de vingt images consécutives | 724,369 ms | 78,707 ms |
| Une image de Superposition à 1 920 × 1 080 | 42,154 ms | 6,260 ms |

La conservation de deux positions de lecture réduit de 20 à 2 le nombre de
processus de décodage distincts observés pendant le parcours arrière. Pour
le mélange des plans opaques, le calcul flottant et la table de mélange
donnent les mêmes octets BGRA sur les 25 images comparées. Le p95 passe de
44,225 à 6,776 ms. Les résultats s’appliquent à ces plans et à ces effets.

Le test du moteur seul donne un p95 de 64,753 ms sur 100 recherches à chaud
dans le proxy UHD. Le test Qt du tableau précédent inclut le temps de
présentation et porte sur sa propre série de mouvements.

## Livraison et limites

Le paquet local se construit et se contrôle avec les binaires mesurés.

```sh
python3 -B scripts/package.py --proof mesures-09
python3 -B scripts/distribution.py
python3 -B scripts/check-release.py --test-source
python3 -B scripts/check-upgrade.py
```

La simulation dpkg exerce trois mises à niveau depuis 0.4.0, 0.7.0 et
0.8.0 dans des racines jetables. Elle vérifie les fichiers installés et la
conservation des projets après retrait. L’installation sur le bureau réel
et l’épinglage GNOME restent à valider.

La commande de qualification complète a refusé la série logicielle seule
en signalant l’absence du premier relevé natif `cpu-1.json`. Le lancement de
`--native` a confirmé l’indisponibilité des périphériques dans cette session.
Sur le poste équipé, la commande suivante reprend les exécutables et les
preuves de cette préversion depuis le dossier `app/`.

```sh
python3 -B scripts/qualify.py --native dist/genmovie-maker-0.9.0-validation
```

La composition GPU reste expérimentale. Le shader a été compilé hors ligne,
sa réflexion et la construction de ses entrées sont contrôlées. Une tentative
Vulkan avec le greffon Qt hors écran a rencontré une erreur d’initialisation
de surface. La sélection explicite du backend logiciel pour cette plateforme
a permis le démarrage et la capture dans cette même configuration. Aucune
mesure sur Intel, aucune comparaison de sortie GPU, aucune écoute physique
ni aucune signature ne sont revendiquées. Le lecteur utilise des processus
FFmpeg persistants. L’adaptateur direct libav nécessite encore les en-têtes
de développement. La [procédure sur le poste équipé](STABILISATION.md)
conserve les critères de passage à la version stable.
