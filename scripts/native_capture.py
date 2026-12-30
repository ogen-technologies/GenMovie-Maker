"""Recalculer les mesures physiques depuis les horodatages et les pixels, hors interface Qt."""
import re
from measurements import budget_ms, digest, percentiles, require
from ntsc_fixture import PCM, PREROLL

LIBRARY_SHA256 = "7c3168dc223f1dd3fee949803009100dc7f30a08dda4de66511ceb2060ef9bef"


def physical_offsets(pairs):
    # Une image à 30 000/1 001 i/s dure 1 001/30 ms.
    require(isinstance(pairs, list) and len(pairs) == 2 and
            all(isinstance(track, list) and len(track) == 60 and
                all(type(d) in (float, int) and abs(d) < 1001/30 for d in track)
                for track in pairs),
            "Deux pistes de 60 écarts physiques strictement inférieurs à une image NTSC sont requises.")
    return [percentiles([abs(d) for d in track]) for track in pairs]


def valid_rows(rows, n, columns):
    return isinstance(rows, list) and len(rows) == n and all(
        isinstance(row, list) and len(row) == columns and all(type(x) is int and 0 <= x < 2**64 for x in row)
        for row in rows)


def av_errors(pairs, oracle):
    """Temps sur une base commune. Le signe positif signifie que le son arrive après la lumière."""
    require(isinstance(pairs, list) and len(pairs) == 2 and all(valid_rows(row, 60, 4) for row in pairs),
            "Deux pistes physiques complètes sont requises.")
    errors = [[], []]
    for track in range(2):
        for tick, (frame, sample, light, sound) in enumerate(pairs[track]):
            require(frame == PREROLL + oracle["video_frames"][track][tick]
                    and sample == PCM + oracle["audio_samples"][track][tick],
                    "Indices des repères NTSC incompatibles avec le témoin.")
            if tick:
                # Détecter un événement dupliqué ou pris à la place du suivant.
                prev = pairs[track][tick - 1]
                require(abs(light - prev[2] - 10**10) < 100_000_000
                        and abs(sound - prev[3] - 10**10) < 100_000_000,
                        "Intervalle de capture des repères NTSC incohérent.")
            if track:
                first = pairs[0][tick]
                require(abs(light - first[2] - 233_566_667) < 66_733_334
                        and abs(sound - first[3] - 238_562_500) < 66_733_334,
                        "Décalage intentionnel de la piste B absent ou invalide.")
            errors[track].append((sound-light)/1e6)
    return physical_offsets(errors)


def latency(rows, positions, limit):
    require(valid_rows(rows, 100, 3) and [r[0] for r in rows] == list(positions),
            "Série de gestes incomplète ou position différente de la présentation Qt.")
    previous = -1
    for _, start, shown in rows:
        require(previous < start < shown, "Geste réutilisé ou horodatage non monotone.")
        previous = shown
    return budget_ms([(shown-start)/1e6 for _, start, shown in rows], limit)


def visible_on_screen(capture, positions):
    gestures, scrub = capture["gestures"], capture["scrub"]
    gesture_ms = latency(gestures, range(1, 101), 33)
    scrub_ms = latency(scrub, positions, 100)
    require([row[1:] for row in gestures] != [row[1:] for row in scrub], "Mesure visible réutilisée.")
    return gesture_ms, scrub_ms


def compare_pixels(folder, pair, traces):
    # Ne charger en mémoire que deux lignes de la capture RVB, jamais une
    # série d'images complète. La sortie est en Rec.709 SDR, après le même
    # transfert et avant les guides, à un pixel de dalle par pixel du projet.
    paths = []
    position = None
    size = 1920 * 1080 * 3
    for backend in ("cpu", "qrhi"):
        info = pair[backend]
        frame = info["frame"]
        require(type(frame) is int and 50 <= frame < 1550 and info["pts_us"] == frame * 40_000
                and info["duration_us"] == 40_000 and info["format"] == "rgb24-bt709-1920x1080"
                and (position is None or position == frame), "Images CPU et GPU non comparables.")
        position = frame
        require(any(re.search(rf"\bGM_SWAP \d+ {frame} \d+ \d+$", line) for line in traces[backend]),
                "Position absente de la trace de présentation.")
        path = folder / f"{backend}.rgb"
        require(not path.is_symlink() and path.is_file() and path.stat().st_size == size
                and digest(path) == info["sha256"], "Capture RVB vide, tronquée ou modifiée.")
        paths.append(path)
    require(not paths[0].samefile(paths[1]), "Une seule capture fournie pour deux moteurs.")
    outside, peak = 0, 0
    with paths[0].open("rb") as cpu, paths[1].open("rb") as gpu:
        for _ in range(1080):
            a, b = cpu.read(5760), gpu.read(5760)
            require(len(a) == len(b) == 5760, "Lecture RVB interrompue.")
            peak = max(peak, max(a[1::3])-min(a[1::3]))
            outside += sum(abs(x-y) > 2 for x, y in zip(a, b))
    require(peak > 2 and outside * 1000 <= size, "Capture uniforme ou écart CPU/GPU supérieur au seuil.")
    return dict(components=size, outside_two_codes=outside)
