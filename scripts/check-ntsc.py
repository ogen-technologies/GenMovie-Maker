"""Générer le montage NTSC autonome pour la CLI, le studio ou une capture physique."""
import argparse
import os
from pathlib import Path

from validate import measure_ntsc

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("--output", type=Path, required=True, help="Nouveau dossier de test, environ 4 Mio")
args = parser.parse_args()
if os.path.lexists(args.output):
    parser.error("Le dossier existe déjà.")
measure_ntsc(args.output)
