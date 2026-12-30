# Provenance et dépendances de GenMovie Maker

Le code original de GenMovie Maker est sous GPL-3.0-only. Le texte complet
est livré dans COPYING. Chaque composant tiers et chaque ressource conserve
sa licence. Les versions 0.x sont des paquets d’essai.

Le logo vectoriel `desktop/qml/GenMovie.svg` est une création originale sous
GPL-3.0-only. La fenêtre Qt et le lanceur utilisent le même dessin.
Les paysages procéduraux, les montages Horizon, Mouvement, Superposition,
Portrait et leur déclinaison imbriquée, le titre et les impulsions
de diagnostic ont été créés pour ce projet. Noto Sans Bold est incorporée sans
modification, depuis le paquet de polices Noto du système. La notice de la police
est fournie dans `resources/Noto-LICENSE.txt` et dans le paquet. Les exemples
et captures du dossier de conception ne sont pas redistribués dans le binaire.

Qt 6 Core, Gui, Qml, Quick et les modules d’interface proviennent du système
et restent remplaçables dynamiquement. Qt Test est utilisé uniquement pour
la recette avec native-validation. ALSA est chargé via libasound.so.2.
FFmpeg et ffprobe sont des exécutables externes utilisés sans shell. Aucun SDK,
greffon de codec ni bibliothèque système n’est incorporé au paquet.
Consulter les notices des paquets système effectivement installés pour leurs
options de construction et leurs licences.

## Cargo

Inventaire du verrou, incluant la construction et les dépendances propres à
d’autres cibles. Les expressions sont celles publiées par chaque crate.
Le paquet contient le texte Apache 2.0 y compris pour les composants dont
l’archive ne contient pas de copie, ainsi que les avis et licences disponibles.

| Crate | Version | Licence déclarée |
|---|---|---|
| ab_glyph | 0.2.33 | Apache-2.0 |
| ab_glyph_rasterizer | 0.1.10 | Apache-2.0 |
| anyhow | 1.0.104 | MIT OR Apache-2.0 |
| block-buffer | 0.10.4 | MIT OR Apache-2.0 |
| cc | 1.8.0 | MIT OR Apache-2.0 |
| cfg-if | 1.0.5 | MIT OR Apache-2.0 |
| clang-format | 0.3.0 | MIT OR Apache-2.0 |
| codespan-reporting | 0.11.1 | Apache-2.0 |
| codespan-reporting | 0.13.1 | Apache-2.0 |
| convert_case | 0.6.0 | MIT |
| cpufeatures | 0.2.17 | MIT OR Apache-2.0 |
| crypto-common | 0.1.7 | MIT OR Apache-2.0 |
| cxx | 1.0.205 | MIT OR Apache-2.0 |
| cxx-build | 1.0.205 | MIT OR Apache-2.0 |
| cxx-gen | 0.7.205 | MIT OR Apache-2.0 |
| cxx-qt | 0.10.0 | MIT OR Apache-2.0 |
| cxx-qt-build | 0.10.0 | MIT OR Apache-2.0 |
| cxx-qt-gen | 0.10.0 | MIT OR Apache-2.0 |
| cxx-qt-lib | 0.10.0 | MIT OR Apache-2.0 |
| cxx-qt-macro | 0.10.0 | MIT OR Apache-2.0 |
| cxxbridge-flags | 1.0.205 | MIT OR Apache-2.0 |
| cxxbridge-macro | 1.0.205 | MIT OR Apache-2.0 |
| digest | 0.10.7 | MIT OR Apache-2.0 |
| equivalent | 1.0.2 | Apache-2.0 OR MIT |
| find-msvc-tools | 0.1.14 | MIT OR Apache-2.0 |
| foldhash | 0.2.0 | Zlib |
| generic-array | 0.14.7 | MIT |
| getrandom | 0.4.3 | MIT OR Apache-2.0 |
| hashbrown | 0.17.1 | MIT OR Apache-2.0 |
| indexmap | 2.14.2 | Apache-2.0 OR MIT |
| indoc | 2.0.6 | MIT OR Apache-2.0 |
| itoa | 1.0.18 | MIT OR Apache-2.0 |
| jobserver | 0.1.35 | MIT OR Apache-2.0 |
| libc | 0.2.190 | MIT OR Apache-2.0 |
| link-cplusplus | 1.0.12 | MIT OR Apache-2.0 |
| memchr | 2.8.3 | Unlicense OR MIT |
| owned_ttf_parser | 0.25.3 | Apache-2.0 |
| proc-macro2 | 1.0.107 | MIT OR Apache-2.0 |
| qt-build-utils | 0.10.0 | MIT OR Apache-2.0 |
| quote | 1.0.47 | MIT OR Apache-2.0 |
| r-efi | 6.0.0 | MIT OR Apache-2.0 OR LGPL-2.1-or-later |
| rtrb | 0.3.5 | MIT OR Apache-2.0 |
| scratch | 1.0.9 | MIT OR Apache-2.0 |
| semver | 1.0.28 | MIT OR Apache-2.0 |
| serde | 1.0.229 | MIT OR Apache-2.0 |
| serde_core | 1.0.229 | MIT OR Apache-2.0 |
| serde_derive | 1.0.229 | MIT OR Apache-2.0 |
| serde_json | 1.0.154 | MIT OR Apache-2.0 |
| sha2 | 0.10.9 | MIT OR Apache-2.0 |
| shlex | 2.0.1 | MIT OR Apache-2.0 |
| static_assertions | 1.1.0 | MIT OR Apache-2.0 |
| syn | 2.0.119 | MIT OR Apache-2.0 |
| syn | 3.0.9 | MIT OR Apache-2.0 |
| termcolor | 1.4.1 | Unlicense OR MIT |
| thiserror | 1.0.69 | MIT OR Apache-2.0 |
| thiserror-impl | 1.0.69 | MIT OR Apache-2.0 |
| ttf-parser | 0.25.1 | MIT OR Apache-2.0 |
| typenum | 1.20.1 | MIT OR Apache-2.0 |
| unicode-ident | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 |
| unicode-segmentation | 1.13.3 | MIT OR Apache-2.0 |
| unicode-width | 0.1.14 | MIT OR Apache-2.0 |
| unicode-width | 0.2.2 | MIT OR Apache-2.0 |
| version_check | 0.9.5 | MIT/Apache-2.0 |
| which | 8.0.6 | MIT |
| winapi-util | 0.1.11 | Unlicense OR MIT |
| windows-link | 0.2.1 | MIT OR Apache-2.0 |
| windows-sys | 0.61.2 | MIT OR Apache-2.0 |
| zmij | 1.0.23 | MIT |
