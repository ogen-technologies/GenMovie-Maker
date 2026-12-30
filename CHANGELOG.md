# Notes de version · GenMovie Maker

## 1.2.0 · 30 décembre 2026

**Version de développement pour Ubuntu 26.04 amd64.** La numérotation
publique passe à 1.2.0. La version précédente indiquée par les exécutables
et les paquets était 0.12.0. L’historique Git et les rapports d’essai
conservent leurs références d’origine.

### Pour les utilisateurs

- **Projet → Affichage et raccourcis → À propos de GenMovie Maker** affiche
  le numéro de version, la licence et l’adresse du projet. Les commandes
  `genmovie-maker --version` et `genmovie-render --version` fonctionnent
  sans ouvrir de fenêtre.
- Les guides en [français](README.md) et en [anglais](README.en.md)
  expliquent l’installation, la mise à jour, l’export et la récupération.
  Le [manuel détaillé](docs/GUIDE.md) est également livré dans le paquet.
- **Compatibilité** — Le format de projet reste au schéma 7. Aucune
  conversion nécessaire depuis la 0.12.0. Pour les formats plus anciens,
  enregistrez une copie dans un dossier vide. Gardez les médias d’origine.

### Pour les contributeurs

- Contrôle commun des versions Cargo, du verrou, de Debian, d’AppStream,
  des guides, des notes de version et des commandes des deux README.
- Comparaison des guides, des captures et des exemples livrés avec les
  sources. Contrôle des deux exécutables décompressés et simulation
  supplémentaire de mise à niveau depuis la 0.12.0.
- [Résultats et limites des essais de la 1.2.0](docs/VALIDATION.md).

### English summary

The desktop editor now reports its version through the About dialog and
`genmovie-maker --version`. Installation guides are included in English and
French. Projects from 0.12.0 still use schema 7 and need no conversion.
This development build awaits physical display, GPU and audio testing.

## 0.12.0 · 30 décembre 2026

La plage de travail réunit les marques d’entrée et de sortie, les poignées
de la règle, la lecture en boucle et le rendu de l’extrait. La bibliothèque
accepte des termes de montage français et anglais. Voir les
[mesures de la 0.12.0](docs/VALIDATION-0.12.md).

Les notes antérieures sont conservées dans le [journal des décisions](docs/DECISIONS.md).
