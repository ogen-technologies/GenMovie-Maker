"""Diagnostic Qt hors écran. Exécuter python3 desktop/validation/zoom.py depuis app.

PyQt6 avec QtQml et QtTest, modules QML Qt Quick de l'application.
Studio est simulé en mémoire. La mesure s'arrête après processEvents().
Elle ne mesure ni le décodage ni le délai jusqu'à la présentation physique.
"""

import argparse
import json
import os
from pathlib import Path
import resource
import subprocess
import sys
import tempfile
import time

CLIPS = 2000
SCENE = Path(__file__).resolve().parents[1] / "qml" / "Main.qml"
VARIANTS = ("detailles", "groupes")


def trial(variant):
    from PyQt6.QtCore import QObject, QUrl, pyqtSlot, qVersion
    from PyQt6.QtGui import QGuiApplication
    from PyQt6.QtQml import QQmlApplicationEngine, QQmlEngine, QQmlExpression, qmlRegisterType
    from PyQt6.QtTest import QTest

    class Studio(QObject):
        first = True

        @pyqtSlot(result=str)
        def poll(self):
            if not self.first:
                return "{}"
            self.first = False
            keys = [{"id": 8, "at": 25, "value": 810, "mode": "smooth"},
                    {"id": 9, "at": 75, "value": 324, "mode": "hold"}]
            return json.dumps({
                "session": 1, "bounds": [640, 505, 640, 124],
                "values": {"x": 960, "y": 567, "size": 134, "opacity": 1,
                           "pan_x": 0, "pan_y": 0, "zoom": 1, "rotation": 0,
                           "mask_x": 0.5, "mask_y": 0.5, "clip_opacity": 1, "gain": 1},
                "velocities": {"y": -364.5},
                "name": "Diagnostic", "frame": 50, "y": 567,
                "selectedTitle": 7, "selectedClip": 3, "activeTrack": 1,
                "tracks": [{"id": 1, "gain": 1, "muted": False, "hidden": False,
                            "solo": False, "locked_audio": False, "locked_video": False}],
                "assets": [{"id": i + 1, "name": f"Plan {i + 1}", "frames": 125,
                            "path": None, "has_audio": True} for i in range(2)],
                "clips": [{"id": 3 + i * 2, "asset": i + 1, "start": i * 100,
                           "end": 100 * (i + 1), "source_in": i * 10, "linked_audio": 4 + i * 2,
                           "gain": 1, "track": 1, "audio_offset": 0, "opacity": 1,
                           "transition": 0, "curves": {}} for i in range(2)],
                "titles": [{"id": 7, "text": "HORIZON", "x": 960, "y": 540, "size": 134,
                            "start": 0, "end": 200, "opacity": 1,
                            "keys": keys, "curves": {"y": keys}}],
            })

        @pyqtSlot(str, str, result=str)
        def dispatch(self, command, payload):
            return "{}"

    app = QGuiApplication([])
    app.setOrganizationName("GenMovie")
    app.setApplicationName("Diagnostic de zoom")
    qmlRegisterType(Studio, "GenMovie", 1, 0, "Studio")
    engine = QQmlApplicationEngine()
    engine.rootContext().setContextProperty("studioLanguage", "fr")
    engine.load(QUrl.fromLocalFile(str(SCENE)))
    if not engine.rootObjects():
        raise RuntimeError("Chargement de Main.qml impossible")
    win = engine.rootObjects()[0]

    def evaluate(code):
        expr = QQmlExpression(QQmlEngine.contextForObject(win), win, code)
        result, _ = expr.evaluate()
        if expr.hasError():
            raise RuntimeError(expr.error().toString())
        return result

    def elapsed(code):
        start = time.monotonic_ns()
        evaluate(code)
        app.processEvents()
        return round((time.monotonic_ns() - start) / 1e6, 2)

    QTest.qWait(170)
    win.resize(1100, 700)
    evaluate("loadLayout(0)")
    if variant == "detailles":
        evaluate(f"timeline.detailLimit={CLIPS}")
    QTest.qWait(120)
    setup = elapsed("""
        s.format={width:1920,height:1080,frames:50000,audio_hz:48000,fps:[25,1]}
        s.selectedClip=0
        s.clips=Array.from({length:2000},(_,i)=>({id:i+10,asset:1+(i%2),start:i*25,
            end:(i+1)*25,source_in:0,gain:1,linked_audio:i+5000,
            track:1,audio_offset:0,opacity:1,transition:0,curves:{}}))
    """)
    zoom = elapsed("timeline.zoomBy(1.5)")
    rss = resource.getrusage(resource.RUSAGE_SELF).ru_maxrss
    QTest.qWait(90)
    visible = evaluate("timeline.visibleClips.length")
    grouped = evaluate("timeline.strips.small.length")
    if visible != 1335 or grouped != (visible if variant == "groupes" else 0):
        raise RuntimeError("La distribution des délégués diffère du scénario prévu")
    if not evaluate("clipAt(24).id === 10 && clipAt(25).id === 11 && clipAt(50000) === null"):
        raise RuntimeError("Erreur de sélection au raccord")
    print(json.dumps({"qt": qVersion(), "variante": variant, "plans": CLIPS,
                      "visibles": visible, "groupes": grouped, "chargement_ms": setup,
                      "zoom_ms": zoom, "rss_max_kio": rss}), flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--runs", type=int, default=5, help="Nombre de paires de passages")
    parser.add_argument("--trial", choices=VARIANTS, help=argparse.SUPPRESS)
    options = parser.parse_args()
    if options.runs < 1:
        parser.error("--runs doit être positif")
    if options.trial:
        with tempfile.TemporaryDirectory(prefix="genmovie-zoom-") as work:
            os.environ.update(QT_QPA_PLATFORM="offscreen", QT_QUICK_BACKEND="software",
                              QML_DISABLE_DISK_CACHE="1", XDG_CONFIG_HOME=work,
                              XDG_CACHE_HOME=work, XDG_STATE_HOME=work)
            trial(options.trial)
        return
    for index in range(options.runs):
        order = VARIANTS if index % 2 == 0 else reversed(VARIANTS)
        for variant in order:
            subprocess.run([sys.executable, "-B", __file__, "--trial", variant],
                           check=True, timeout=60)


if __name__ == "__main__":
    main()
