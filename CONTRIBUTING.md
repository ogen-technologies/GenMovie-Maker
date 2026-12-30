# Participer à GenMovie Maker

[Installer le logiciel](README.md) · [English instructions](#building-from-source) · [Report a problem](#report-a-problem)

Vous pouvez contribuer sans programmer. Un problème reproductible à partir
d’une démo, un libellé peu clair ou une correction du guide sont utiles.

## Signaler un problème

Consultez les [tickets du projet](https://github.com/ogen-technologies/GenMovie-Maker/issues).
Si le problème est nouveau, décrivez-le avec les éléments suivants.

- La version dans **Projet → Affichage et raccourcis → À propos de GenMovie Maker**
  ou la sortie de `genmovie-maker --version`.
- La version d’Ubuntu, la langue et le mode d’installation. Pour un problème
  graphique, indiquez aussi la carte, le type de session et l’échelle de l’écran.
- La démo ou un petit fichier que vous avez le droit de partager, les étapes
  numérotées, le résultat attendu et le résultat observé.
- Pour un problème de synchronisation, précisez la cadence, l’image ou le
  code temporel et ce que vous voyez et entendez sur le fichier exporté.

Un ticket est public. Retirez les chemins personnels, images privées et
identifiants des captures. Un fichier `project.json` peut contenir des
chemins vers les originaux. Préférez une démo intégrée à un projet privé.

## Compiler sur Ubuntu

Le dépôt Git et l’archive des sources commencent au dossier qui contient
`Cargo.toml`, `Cargo.lock`, `run.sh` et `scripts/`. Placez-vous dans ce
dossier pour toutes les commandes. Avec Git, vous pouvez l’obtenir ainsi.

```sh
git clone https://github.com/ogen-technologies/GenMovie-Maker.git
cd GenMovie-Maker
```

La configuration de référence utilise Ubuntu 26.04 amd64, Rust 1.99.0
(édition 2024), Qt 6.10.2, CXX-Qt 0.10.0, FFmpeg 8 avec ffprobe et Python 3.11
ou plus récent. Si vous choisissez d’installer les dépendances système,
la commande suivante demande les droits administrateur. Les composants
d’exécution sont aussi énumérés dans `packaging/control`.

```sh
sudo apt install build-essential python3 pkg-config libasound2-dev ffmpeg \
  qmake6 qt6-base-dev qt6-declarative-dev qt6-declarative-dev-tools \
  qt6-l10n-tools qt6-svg-plugins libqt6waylandclient6 qml6-module-qtcore \
  qml6-module-qtqml qml6-module-qtqml-models qml6-module-qtqml-workerscript \
  qml6-module-qtquick qml6-module-qtquick-window qml6-module-qtquick-controls \
  qml6-module-qtquick-layouts qml6-module-qtquick-templates qml6-module-qtquick-dialogs
```

Avec Rustup déjà installé, `rust-toolchain.toml` sélectionne Rust 1.99.0,
rustfmt et Clippy à la première commande. Pour préparer les dépendances
Rust sur une machine connectée, utilisez `cargo fetch --locked` une fois.
Les constructions suivantes utilisent le cache local. Pour un SDK Qt
installé ailleurs, définissez `QMAKE`, `LRELEASE` et `LUPDATE` avec les
chemins réels des outils.

```sh
rustc --version
qmake6 -query QT_VERSION
export QMAKE="$(command -v qmake6)"
export CARGO_BUILD_JOBS=4
cargo fetch --locked
python3 -B scripts/release.py
./run.sh --motion
```

`scripts/release.py` produit le studio et le moteur de rendu dans
`target/release/`. Le lanceur consulte aussi `CARGO_TARGET_DIR` et peut
utiliser le paquet installé si la compilation locale est absente.
Pour vérifier précisément votre construction, lancez
`target/release/genmovie-maker --version` avec la cible par défaut.

## Tester un changement

Choisissez les contrôles adaptés au changement. Le cœur du montage, le
stockage et le compositeur ont des tests sans Qt ni affichage.

```sh
cargo fmt --all -- --check
cargo test --locked --offline -p gm-core -p gm-store -p gm-composite
python3 -B scripts/release_info.py
python3 -B scripts/check-i18n.py
python3 -B scripts/test_qualification.py
```

Sur le poste complet, ajoutez les contrôles du studio et de la couche média.

```sh
cargo clippy --locked --offline --workspace --all-features --all-targets -- -D warnings
cargo test --locked --offline --workspace
```

Pour reproduire les essais longs, suivez le [registre des essais](docs/VALIDATION.md).
Les films temporaires et mesures demandent davantage de temps et d’espace.
Réutilisez une seule cible Cargo et exécutez les constructions lourdes en
série. Les répertoires de résultats doivent être neufs.
Les contrôles matériels sont décrits dans la [procédure dédiée](docs/RECETTE-NATIVE.md).

## Proposer une modification

1. Créez une branche dans votre copie du dépôt. Expliquez le problème et
   proposez une modification ciblée, accompagnée d’un test de régression.
2. Respectez le découpage du dépôt. `core/` décrit le montage sans Qt ni
   codecs. `store/` persiste le projet. `composite/` et `media/` produisent
   les images et le son. `desktop/` et `render-cli/` pilotent le même modèle.
3. Pour un changement d’interface, mettez à jour les textes français QML
   et le catalogue `desktop/i18n/en.ts`. Vérifiez les deux langues, le
   clavier et une fenêtre étroite. Joignez une capture d’une démo si utile.
4. Signalez les tests effectués, les limites et toute nouvelle dépendance.
   Pour une ressource ajoutée, précisez son origine et sa licence.
   `python3 -B scripts/notices.py` régénère l’inventaire du verrou.
5. Ouvrez une demande de fusion. Laissez hors du dépôt les médias privés,
   projets personnels, captures de diagnostic, paquets et caches locaux.

Le code original est sous [GPL-3.0-only](COPYING). Consultez les
[notices des composants](docs/DEPENDANCES.md) et les
[décisions d’architecture](docs/DECISIONS.md).

## Produire un paquet local

Les outils supplémentaires sont `dpkg-deb`, `desktop-file-utils` et
`appstream`. La commande de développement suivante construit et contrôle
le paquet sans l’installer ni le publier.

```sh
python3 -B scripts/package.py
python3 -B scripts/distribution.py
python3 -B scripts/check-release.py --test-source
```

Les résultats sont écrits dans `dist/`. Le fichier `.deb` et son
`.deb.sha256` servent à l’[installation locale](README.md#installer-sur-ubuntu).
Ouvrez un terminal dans `dist/` pour cette étape. L’archive `-source.tar.gz`
contient les sources correspondant au paquet. Une livraison existante
différente reste protégée. Pour un paquet lié aux mesures, utilisez
`python3 -B scripts/package.py --proof mesures` avec les binaires exacts de
la campagne, à la place de la première commande. Les exigences de la
[livraison stable](docs/STABILISATION.md) incluent des essais sur le poste
physique et une signature de publication.

## Building from source

Start in the directory containing `Cargo.toml`. Use Rustup with the pinned
toolchain, Python 3.11 or later and the Ubuntu 26.04 packages listed
[above](#compiler-sur-ubuntu). Run `cargo fetch --locked` once with network
access. Then run `python3 -B scripts/release.py` and
`./run.sh --language en --motion`. The two executables are built in
`target/release/` by default. The [test commands](#tester-un-changement)
also work in English environments. Include relevant results in your pull
request. Update both languages for interface changes and describe the origin
and license of new assets.

## Report a problem

Search [existing issues](https://github.com/ogen-technologies/GenMovie-Maker/issues)
first. Include the output of `genmovie-maker --version`, Ubuntu version,
a minimal set of steps, expected behavior and actual behavior. Use one of
the built-in demos if possible. Remove personal paths, private footage and
sensitive information from screenshots and logs before posting.
