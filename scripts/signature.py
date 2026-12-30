"""Contrôle OpenPGP hors ligne, l'empreinte attendue vient de l'opérateur."""
import re
import subprocess


def fingerprint(value):
    clean = value.replace(" ", "").upper()
    if not re.fullmatch(r"[A-F0-9]{40}(?:[A-F0-9]{24})?", clean):
        raise SystemExit("Une empreinte OpenPGP complète est requise.")
    return clean


def check_signer(status, expected):
    expected = fingerprint(expected)
    # VALIDSIG décrit d'abord la sous-clé signataire et en dernier la clé
    # principale. Exiger une signature unique et intégralement valide.
    signatures = []
    for line in status.splitlines():
        fields = line.split()
        if len(fields) < 2 or fields[0] != "[GNUPG:]":
            continue
        if fields[1] in {"BADSIG", "ERRSIG", "EXPSIG", "EXPKEYSIG", "REVKEYSIG",
                         "NO_PUBKEY", "NODATA", "FAILURE"}:
            raise SystemExit("Signature expirée, révoquée ou invalide.")
        if fields[1] == "VALIDSIG" and len(fields) in (11, 12):
            signatures.append((fields[2], fields[11] if len(fields) == 12 else fields[2]))
    if len(signatures) != 1 or expected not in signatures[0]:
        raise SystemExit("La signature ne correspond pas au signataire attendu.")
    return signatures[0][0]


def verify_signature(sums, expected):
    expected = fingerprint(expected)
    signature = sums.with_name(sums.name + ".asc")
    if not signature.is_file() or signature.is_symlink() or sums.is_symlink() or not sums.is_file():
        raise SystemExit("Manifeste ou signature OpenPGP manquants ou non valides.")
    result = subprocess.run(["gpg", "--no-options", "--batch", "--no-auto-key-retrieve",
                             "--status-fd=1", "--verify", signature, sums],
                            capture_output=True, text=True, timeout=30)
    if result.returncode:
        raise SystemExit("Échec du contrôle OpenPGP hors ligne.")
    print("Signature OpenPGP vérifiée", check_signer(result.stdout, expected))
