"""Lecture stricte des traces brutes de GenMovie Maker, sans dépendance Qt."""
import hashlib
import json
import math
import re
from pathlib import Path


def digest(path):
    with Path(path).open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def trace_json(text):
    """Un relevé ne peut pas redéfinir un champ après sa première valeur."""
    def unique(pairs):
        data = {}
        for key, value in pairs:
            require(key not in data, f"Champ dupliqué · {key}")
            data[key] = value
        return data

    def invalid(_value):
        raise ValueError("Nombre non fini dans la trace.")

    def finite(text):
        value = float(text)
        if not math.isfinite(value):
            invalid(text)
        return value

    return json.loads(text, object_pairs_hook=unique, parse_constant=invalid, parse_float=finite)


def percentiles(values):
    require(values and all(type(v) in (float, int) and math.isfinite(v) and v >= 0 for v in values),
            "Échantillons absents ou non valides.")
    ordered = sorted(values)
    return {name: ordered[math.ceil(q * len(ordered)) - 1]
            for name, q in (("p50", .5), ("p95", .95), ("p99", .99), ("max", 1))}


PREVIEW_PHASES = ("attente_file_us", "lecture_image_us", "autre_rendu_us",
                  "attente_interface_us", "publication_us")
SCRUB_HEADER = ("qualite", "passage", "saut", "image", "requete",
                "qt_vers_frameSwapped_us", "file_vers_publication_us",
                *PREVIEW_PHASES, "driver_sha256")


def check_phases(phases, publication):
    # Rust tronque seulement les bornes cumulées. Qt arrondit le total.
    require(len(phases) == len(PREVIEW_PHASES) and min(phases) >= 0
            and 0 < sum(phases) <= publication <= sum(phases) + 1,
            "Durées internes de prévisualisation incohérentes.")


def preview_phases(log, rows):
    samples = {}
    for line in log.splitlines():
        if not line.startswith("GM_PREVIEW_US "):
            continue
        fields = line.split()[1:]
        require(len(fields) == 2 + len(PREVIEW_PHASES) and all(f.isdecimal() for f in fields),
                "Relevé de prévisualisation invalide.")
        serial, frame, *times = map(int, fields)
        require(serial not in samples, "Prévisualisation dupliquée.")
        samples[serial] = frame, times
    result = []
    for _, _, _, frame, serial, _, publication in rows:
        require(serial in samples and samples[serial][0] == frame,
                "Relevé absent ou image de prévisualisation différente.")
        times = samples[serial][1]
        check_phases(times, publication)
        result.append(times)
    return result


def budget_ms(values, limit, count=100):
    require(isinstance(values, list) and len(values) == count, f"{count} délais sont requis.")
    stats = percentiles(values)
    require(min(values) > 0, "Les durées mesurées doivent être positives.")
    require(stats["p95"] <= limit, f"p95 de {stats['p95']:.3f} ms au-dessus de {limit} ms.")
    return dict(stats, violations=sum(t > limit for t in values))


def single(log, kind, pattern):
    entries = re.findall(r"\b" + kind + r"\b(.*)$", log, re.MULTILINE)
    require(len(entries) == 1, f"Relevé {kind} absent ou dupliqué.")
    match = re.fullmatch(pattern, entries[0].strip())
    require(match, f"Relevé {kind} invalide.")
    return match.groups()


def ntsc_media(data):
    """Témoin FFV1/FLAC hors ligne. Les indices d’image et de PCM partent de zéro."""
    frames = (600 * 30_000 + 1_000) // 1_001
    expected = dict(seconds=600, hz=48_000, frames=frames, samples=frames * 8_008 // 5,
                    tracks=2, cuts=300, titles=20)
    require(isinstance(data, dict) and set(data) == set(expected) | {
        "fps", "source_bytes", "elapsed_us", "max_abs_fifths", "video_frames", "audio_samples"
    }, "Structure du témoin NTSC invalide.")
    require(all(type(data[k]) is int and data[k] == v for k, v in expected.items())
            and data["fps"] == [30_000, 1_001] and all(type(v) is int for v in data["fps"]),
            "Cadence, durée ou montage NTSC invalide.")
    require(type(data["elapsed_us"]) is int and 0 < data["elapsed_us"] < 2**128
            and type(data["source_bytes"]) is int and 0 < data["source_bytes"] < 8 * 1024**2,
            "Durée de mesure ou volume de médias NTSC invalide.")
    for key in ("video_frames", "audio_samples"):
        tracks = data[key]
        require(isinstance(tracks, list) and len(tracks) == 2 and
                all(isinstance(row, list) and len(row) == 60 and all(type(x) is int for x in row)
                    for row in tracks), f"Deux séries de 60 repères requises · {key}")
    errors = []
    for track in range(2):
        # 48 000 × 1 001 / 30 000 = 8 008 / 5 trames PCM stéréo par image.
        # B commence 7 images plus tard, puis son audio est retardé de 240 trames.
        shift = track * 7
        delay = shift * 8_008 // 5 + track * 240
        for tick in range(60):
            image = data["video_frames"][track][tick]
            sample = data["audio_samples"][track][tick]
            require(image == (tick * 300_000 + 500) // 1_001 + shift
                    and sample == tick * 480_000 + delay,
                    f"Repère NTSC incorrect · piste {track+1}, seconde {tick*10}")
            errors.append(abs(5 * sample - 8_008 * image))
    require(type(data["max_abs_fifths"]) is int and max(errors) == data["max_abs_fifths"] < 8_008,
            "Écart A/V maximal NTSC incohérent.")
    return percentiles([value / 240 for value in errors])


def initial_still(log):
    """L’image à l’arrêt doit précéder les échanges de la lecture, chauffe incluse."""
    serial, = single(log, "GM_STILL", r"([1-9]\d*) 0")
    require(log.index("GM_STILL") < log.find("GM_SWAP"), "Image initiale hors séquence.")
    return int(serial)


def playback(log, seconds, hardware):
    """La fenêtre mesurée commence après 50 images, à 25 i/s et 48 kHz."""
    require(type(seconds) is int and 1 <= seconds <= 120, "Durée de mesure invalide.")
    require("GM_FAIL" not in log and "qrc:/" not in log, "Erreur QML pendant la lecture.")
    single(log, "GM_END", "")
    backend, composition = single(log, "GM_BACKEND", r"(software|opengl|vulkan) (cpu|qrhi)")
    mode, *counters = single(log, "GM_CLOCK", r"(audio|video)" + r" (\d+)" * 6)
    breaks, errors, period, capacity, sent, heard = map(int, counters)
    warm, count = 50, 25 * seconds
    end = warm + count
    if hardware:
        require(mode == "audio" and backend != "software", "Repli de l’horloge ou de Qt.")
        require(0 < period <= capacity <= sent and sent == heard == end * 1920,
                "Paramètres ALSA ou nombre de trames entendues incohérents.")
        require(not breaks and not errors, "Interruption ou erreur de délai ALSA.")
    else:
        require(mode == "video" and backend == "software" and composition == "cpu",
                "Profil logiciel incohérent.")
    rows = []
    warmed = False
    previous = (initial_still(log), -1, -1, -1)
    for payload in re.findall(r"\bGM_SWAP\b(.*)$", log, re.MULTILINE):
        require(re.fullmatch(r" (\d+ ){3}\d+", payload), "Présentation illisible.")
        serial, frame, sample, ns = map(int, payload.split())
        require(0 < serial and frame < end and 0 < ns and sample < (end + 1) * 1920,
                "Présentation hors de la plage de lecture.")
        require(serial > previous[0] and frame > previous[1] and
                sample >= previous[2] and ns > previous[3], "Série non monotone.")
        previous = serial, frame, sample, ns
        if frame >= warm:
            rows.append(previous)
        else:
            warmed = True
    require(warmed, "Préchauffage non observé.")
    require(rows, "Aucune texture présentée après préchauffage.")
    # Les horloges n’ont pas la même origine. Sur la fenêtre mesurée, leur
    # progression doit coïncider à une image et un quantum ALSA près.
    ns_elapsed = rows[-1][3] - rows[0][3]
    samples_elapsed = rows[-1][2] - rows[0][2]
    tolerance = 1920 + (period if hardware else 0)
    require(abs(ns_elapsed * 48_000 - samples_elapsed * 10**9) <= tolerance * 10**9,
            "Durées monotone et audio/vidéo incohérentes.")
    offsets = [(sample - frame * 1920) / 48 for _, frame, sample, _ in rows]
    ontime = sum(0 <= ms < 40 for ms in offsets)
    result = dict(backend=backend, composition=composition, clock=mode, seconds=seconds,
                  expected=count, displayed=len(rows), missing=count-len(rows),
                  ontime=ontime, offset_abs_ms=percentiles([abs(d) for d in offsets]),
                  early=sum(d < 0 for d in offsets), late=sum(d >= 40 for d in offsets))
    if hardware:
        result["alsa"] = dict(device="default", rate=48000, period=period, capacity=capacity,
                              sent=sent, heard=heard, interruptions=breaks, delay_errors=errors)
    return result, rows


def check_rate(result):
    actual, total = result["ontime"], result["expected"]
    require(total > 0 and 0 <= actual <= total and 100 * actual >= 99 * total,
            f"Lecture sous le seuil de 99 % ({actual}/{total} images à temps).")
