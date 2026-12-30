# GenMovie Maker 1.2.0

[English](README.en.md) · [Guide illustré](docs/GUIDE.md) · [Animations et effets](docs/EFFETS.md) · [Contribuer](CONTRIBUTING.md)

GenMovie Maker est un logiciel libre de **montage vidéo et d’animation pour
Ubuntu**. Assemblez des plans, synchronisez le son, animez un titre et
exportez votre film en MP4, WebM ou Matroska. Le montage et le rendu
s’effectuent sur votre ordinateur, sans compte ni connexion après installation.

![Le montage Superposition avec les médias à gauche, le film au centre, les réglages à droite et les pistes en bas](docs/studio.png)

**Plateforme visée** — Ubuntu 26.04, processeur Intel ou AMD 64 bits
(`amd64`). L’interface est disponible en français et en anglais.
La 1.2.0 est une version de développement.
La [validation](docs/VALIDATION.md) décrit les tests
logiciels et les vérifications encore prévues sur écran, GPU et sortie audio.
Travaillez sur une copie de vos projets importants.

## Installer sur Ubuntu

En cas de doute, ouvrez le terminal avec **Ctrl+Alt+T** et tapez
`dpkg --print-architecture`. Ce paquet convient si la réponse est `amd64`.

1. Ouvrez la [page des versions du projet](https://github.com/ogen-technologies/GenMovie-Maker/releases).
   Si les fichiers de la 1.2.0 y sont proposés, téléchargez
   `genmovie-maker_1.2.0_amd64.deb` et `genmovie-maker_1.2.0_amd64.deb.sha256`
   dans le même dossier.
2. Dans **Fichiers**, ouvrez ce dossier. Faites un clic droit dans un espace
   vide, choisissez **Ouvrir dans un terminal**, puis collez ces commandes.
   L’installation démarre uniquement si le contrôle du fichier réussit.

```sh
sha256sum -c genmovie-maker_1.2.0_amd64.deb.sha256 &&
sudo apt install ./genmovie-maker_1.2.0_amd64.deb
```

3. Ouvrez **GenMovie Maker** depuis le menu des applications. Le paquet
   installe le lanceur et son icône. Pour garder l’icône dans le dock,
   faites un clic droit dessus et choisissez **Ajouter aux favoris**.

Si vous avez déjà la 0.12.0, fermez le logiciel et utilisez la même commande
pour le mettre à jour. Pour vérifier le numéro installé, ouvrez **Projet →
Affichage et raccourcis → À propos de GenMovie Maker** ou lancez
`genmovie-maker --version`.

**Le contrôle du fichier échoue ?** Vérifiez que les deux fichiers portent
le même numéro de version et se trouvent dans le dossier du terminal.
Si l’empreinte reste incorrecte, interrompez l’installation et téléchargez
à nouveau les deux fichiers depuis la page du projet.

**Vous avez téléchargé un ZIP de code source ou le paquet est absent ?**
Le dépôt contient les sources. Vous pouvez [construire la version locale](CONTRIBUTING.md#compiler-sur-ubuntu)
ou attendre la publication du paquet. Le contrôle SHA-256 compare le fichier
à l’empreinte fournie. La construction locale de développement est non signée.

## Faire son premier film

Le premier lancement ouvre **Horizon**, une démo de huit secondes. Appuyez
sur **Espace** pour la lire et sur **K** pour faire une pause. Vous pouvez
tout essayer sans importer de fichiers. **Ctrl+Z** annule le dernier changement.

| Pour… | Faites ceci |
|---|---|
| Commencer avec vos vidéos | **Ctrl+N** crée un projet, puis **Ctrl+I** importe vos fichiers dans le chutier, la liste des médias à gauche. |
| Assembler les plans | Faites glisser chaque vidéo du chutier sur la piste **V1** en bas de la fenêtre. Alignez le début du deuxième plan sur la fin du premier. La piste **A1** contient le son associé. |
| Couper au bon endroit | Cliquez sur la règle au-dessus des pistes, affinez avec **←** et **→**, puis appuyez sur **S**. |
| Ajouter du texte animé | Cliquez sur **Titre**, saisissez le texte, sélectionnez-le puis ouvrez **Modèles** avec **Ctrl+M**. Essayez **Apparition en douceur**. |
| Garder le projet modifiable | Appuyez sur **Ctrl+S** et choisissez un dossier vide. **Ctrl+O** rouvre le dossier contenant `project.json`. |
| Créer la vidéo à partager | **Ctrl+E**, choisissez le profil **MP4** et un nom de fichier neuf, contrôlez le résumé, puis confirmez. |

**Gardez les vidéos d’origine.** Enregistrer le projet conserve le montage et
les liens vers les médias. Pour changer de machine ou faire une sauvegarde
avec les médias, utilisez **Projet → Projet et formats → Créer une copie
autonome…**. Si un original a changé de place, choisissez **Retrouver…**
à l’ouverture.

### Exporter seulement un passage

Dans **Projet → Démonstrations → Mouvement**, ouvrez **Plage** avec
**Ctrl+Maj+G**. Entrez `75` puis `124`. Cliquez sur **Boucle** pour entendre
le raccord. Appuyez sur **Espace** pour revenir au départ, puis **Ctrl+E**
pour exporter ces deux secondes. **Alt+X** rétablit le film entier.

[Voir l’exercice illustré et tous les raccourcis de la plage](docs/PLAGE.md)

## Aide rapide

- **Il manque un panneau** — Agrandissez la fenêtre, quittez le moniteur
  agrandi avec **F11** ou utilisez **Projet → Affichage et raccourcis** pour
  rétablir la disposition.
- **Une commande est introuvable** — **Ctrl+P** recherche une commande.
  **F1** affiche les raccourcis. Le bouton à trois traits ouvre **Projet**.
- **Changer de langue** — Choisissez **Projet → Langue / Language**, puis
  redémarrez l’application.
- **L’image de la fenêtre reste noire** — Fermez l’application et essayez
  `QT_QUICK_BACKEND=software genmovie-maker` dans un terminal.
- **Pas de son** — Lancez la lecture avec **Espace**. Vérifiez la sortie
  dans les paramètres de son d’Ubuntu, puis les boutons **M** (muet) et
  **S** (solo) des pistes. La lecture en arrière avec **J** est silencieuse.
- **L’export s’arrête** — Vérifiez les originaux, la place libre et le nom de
  sortie. L’application refuse d’écraser une vidéo existante.

Pour retirer le logiciel, utilisez `sudo apt remove genmovie-maker`.
Vos dossiers de projets et vos médias personnels restent sur le disque.

## Aller plus loin

Après installation, les guides sont disponibles hors connexion. Dans
**Fichiers**, appuyez sur **Ctrl+L**, collez
`/usr/share/doc/genmovie-maker/` puis appuyez sur **Entrée**.
Ouvrez `README.md` ou `docs/GUIDE.md` dans un éditeur de texte.

- [Guide de montage](docs/GUIDE.md) et [exemples d’effets](docs/EFFETS.md).
- [Notes de version](CHANGELOG.md), [résultats des tests](docs/VALIDATION.md)
  et [limites connues](docs/STABILISATION.md).
- [Compiler, signaler un problème ou proposer une amélioration](CONTRIBUTING.md).
- [Licence GPL-3.0-only](COPYING) et [composants tiers](docs/DEPENDANCES.md).
