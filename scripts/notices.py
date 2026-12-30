"""Liste les composants réellement résolus et réunit leurs avis hors ligne."""
from pathlib import Path
import json
import shutil
import subprocess

ROOT = Path(__file__).resolve().parents[1]


def notices(dest=None):
    info = subprocess.check_output(
        ["cargo", "metadata", "--locked", "--offline", "--format-version", "1"], cwd=ROOT
    )
    packages = [p for p in json.loads(info)["packages"] if p["source"]]
    report = """# Provenance et dépendances de GenMovie Maker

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
"""
    if dest is not None:
        dest.mkdir(parents=True, exist_ok=True)
        shutil.copyfile("/usr/share/common-licenses/Apache-2.0", dest / "Apache-2.0")
        shutil.copyfile(ROOT / "resources/Noto-LICENSE.txt", dest / "Noto-LICENSE.txt")
    for p in sorted(packages, key=lambda x: (x['name'], x['version'])):
        if not p["license"]:
            raise SystemExit("Vérifier la licence de " + p["name"])
        report += f"| {p['name']} | {p['version']} | {p['license']} |\n"
        if dest is None:
            continue
        folder = Path(p['manifest_path']).parent
        for file in sorted(folder.iterdir()):
            if file.is_file() and file.name.lower().startswith(('license', 'licence', 'copying', 'notice', 'unlicense')):
                name = f"{p['name']}-{p['version']}-{file.name}"
                shutil.copyfile(file, dest / name)
    if dest is None:
        (ROOT / "docs/DEPENDANCES.md").write_text(report, encoding="utf-8")
    elif (ROOT / "docs/DEPENDANCES.md").read_text(encoding="utf-8") != report:
        raise SystemExit("Inventaire périmé. Exécuter python3 scripts/notices.py.")
    print(len(packages), "composants externes recensés")


if __name__ == "__main__":
    notices()
