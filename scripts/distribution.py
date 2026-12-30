"""Prépare hors ligne les pièces d'une version GitHub. Aucun téléversement."""
import argparse
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import tomllib
import xml.etree.ElementTree as ET
from datetime import datetime, timezone

sys.dont_write_bytecode = True
from package import APP_ID, ROOT, DIST, publish

from sources import archive, checksum
from signature import fingerprint, verify_signature

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--key",help="Empreinte de la clé de signature OpenPGP, explicitement choisie")
    parser.add_argument("--proof",type=Path,help="Dossier contenant les mesures et la recette physique")
    parser.add_argument("--source-only",action="store_true",help="Vérifier uniquement l’archive dans un dossier temporaire")
    args=parser.parse_args()
    if args.key:
        args.key = fingerprint(args.key)
    version=tomllib.loads((ROOT/"Cargo.toml").read_text())["workspace"]["package"]["version"]
    entry=ET.parse(ROOT/"packaging"/(APP_ID+".metainfo.xml")).find("releases/release")
    if version!=entry.get("version") or (not args.source_only and os.getenv("GITHUB_REF_NAME","v"+version)!="v"+version):
        raise SystemExit("Étiquette ou métadonnées incompatibles.")
    stable = entry.get("type") == "stable" or version == "1.0.0"
    if not args.source_only and stable and (not args.key or not args.proof):
        raise SystemExit("Une version stable requiert --key et --proof.")
    if not args.source_only and args.proof:
        subprocess.run([sys.executable, ROOT/"scripts/qualify.py", args.proof], check=True)
    epoch=int(datetime.fromisoformat(entry.get("date")).replace(tzinfo=timezone.utc).timestamp())
    prefix="genmovie-maker-"+version
    DIST.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=DIST) as temp:
        work=Path(temp)
        src=work/(prefix+"-source.tar.gz")
        archive(src,prefix,epoch)
        print(src.name,src.stat().st_size,"octets")
        if args.source_only:
            return
        deb=DIST/f"genmovie-maker_{version}_amd64.deb"
        if deb.is_symlink() or subprocess.check_output(["dpkg-deb","-f",deb,"Version"],text=True).strip()!=version:
            raise SystemExit("Paquet incohérent")
        extracted=work/"package"
        subprocess.run(["dpkg-deb","--extract",deb,extracted],check=True)
        proof=extracted/"usr/share/doc/genmovie-maker/SOURCE.SHA256"
        if not proof.is_file() or proof.is_symlink() or proof.read_text()!=checksum(src):
            raise SystemExit("Le paquet ne correspond pas à ces sources. Reconstruire les deux ensemble.")
        sums=work/(prefix+"-SHA256SUMS")
        with sums.open("x") as f:
            f.write(checksum(deb)+checksum(src))
        files=[src,sums]
        if args.key:
            signature=work/(sums.name+".asc")
            subprocess.run(["gpg","--armor","--detach-sign","--local-user",args.key,
                            "--output",signature,sums],check=True)
            verify_signature(sums, args.key)
            files.append(signature)
        for file in files:
            publish(file)
        subprocess.run(["sha256sum","-c",sums.name],cwd=DIST,check=True)

if __name__=="__main__":
    main()
