// Compilé uniquement pour native-validation. L'application livrée ne lie pas QtTest.
// Les événements entrent par la fenêtre Qt. Les assertions lisent l'état exposé
// par le vrai moteur après l'exécution des raccourcis et des MouseArea.
#include "../src/host.h"
#include <QtCore/QElapsedTimer>
#include <QtCore/QEventLoop>
#include <QtCore/QPointer>
#include <QtCore/QTimer>
#include <QtCore/QFile>
#include <QtCore/QJsonArray>
#include <QtCore/QJsonDocument>
#include <QtCore/QTemporaryDir>
#include <QtQml/QQmlApplicationEngine>
#include <QtQml/QQmlExpression>
#include <QtQuick/QQuickItem>
#include <QtQuick/QQuickWindow>
#include <QtTest/QSignalSpy>
#include <QtTest/QTest>
#include <QtTest/qtestkeyboard.h>
#include <QtTest/qtestmouse.h>

namespace genmovie {
namespace {
class Pilot final {
    QQuickWindow* w;
    QVariant read(const QString& expression) const {
        QQmlExpression code(qmlContext(w), w, expression);
        const auto value = code.evaluate();
        if (code.hasError()) qCritical() << code.error();
        return value;
    }
    bool check(const QString& expression) const {
        if (read(expression).toBool()) return true;
        qCritical().noquote() << "GM_FAIL" << expression
            << read("JSON.stringify([state.error,state.values,state.revision,state.gesturing,motion.kind])").toString();
        return false;
    }
    QPoint point(const QString& name, qreal x = .5) const {
        auto* item = w->findChild<QQuickItem*>(name);
        if (!item || !item->isVisible() || !item->isEnabled()) {
            qCritical().noquote() << "GM_FAIL cible absente" << name;
            return {-1,-1};
        }
        return item->mapToScene({item->width() * x, item->height() / 2}).toPoint();
    }
    void key(Qt::Key k, Qt::KeyboardModifiers m = Qt::NoModifier) {
        QTest::keyClick(w,k,m);
        QTest::qWait(18);
    }
    bool waitFor(const QString& expression, int timeout = 5000) const {
        const bool waited = QTest::qWaitFor([&] {
            return read("!!state.error || (" + expression + ")").toBool();
        }, timeout);
        if (!waited) qCritical().noquote() << "GM_FAIL délai dépassé" << expression
            << read("JSON.stringify([state.frame,state.playing,state.status,state.error,dialogs.modalActive])").toString();
        return waited && check("!state.error && (" + expression + ")");
    }
    QPoint ruler(int frame, int total) const {
        auto* tracks = w->findChild<QQuickItem*>("tracks");
        if (!tracks || !tracks->isVisible() || tracks->width() < total * 2) return {-1, -1};
        const qreal x = (frame + 0.5) * tracks->width() / total;
        return tracks->mapToScene({x, 8}).toPoint();
    }
    bool scrubGesture() {
        read("timeline.fit()");
        if (!check("duration===200 && state.frame===50 && !state.canUndo")) return false;
        const auto start = ruler(18, 200);
        const auto far = ruler(138, 200);
        const auto end = ruler(58, 200);
        if (start.x() < 0) return false;
        const auto revision = read("state.revision").toULongLong();
        const QString exact = "state.serial===state.previewRequest && state.programFrame===state.frame"
            " && !state.scrubToken && !state.playing && !state.usingProxy && state.programIntent==='exact'"
            " && state.previewIntent==='exact' && !state.canUndo && state.revision===" + QString::number(revision);
        QTest::mousePress(w, Qt::LeftButton, Qt::NoModifier, start);
        if (!check("state.scrubToken>0 && state.frame===18 && state.previewIntent==='scrub'")) return false;
        const auto first = read("state.previewRequest").toULongLong();
        QTest::mouseMove(w, far, 0);
        if (!waitFor("state.frame===138 && state.previewRequest>" + QString::number(first))) return false;
        key(Qt::Key_Escape);
        // Ce relâchement est périmé. Il ne doit pas écraser le retour à 50.
        QTest::mouseRelease(w, Qt::LeftButton, Qt::NoModifier, far);
        if (!waitFor(exact + " && state.frame===50")) return false;
        QTest::mousePress(w, Qt::LeftButton, Qt::NoModifier, start);
        for (auto pos : {far, start, far, end}) QTest::mouseMove(w, pos, 0);
        if (!waitFor("state.scrubToken>0 && state.programIntent==='scrub' && state.serial===state.previewRequest"
                     " && state.frame===58 && state.programFrame===58")) return false;
        const auto preview = read("state.serial").toULongLong();
        QTest::mouseRelease(w, Qt::LeftButton, Qt::NoModifier, end);
        if (!waitFor(exact + " && state.frame===58 && state.serial>" + QString::number(preview))) return false;
        read("seek(50)");
        if (!waitFor(exact + " && state.frame===50 && state.values.y===567")) return false;
        qInfo() << "GM_SCRUB_OK";
        return true;
    }

    // Horodater le premier échange portant le numéro et l'image attendus.
    // Laisser Qt servir les événements sans les pauses de qWaitFor sur
    // le fil GUI. Le signal réveille le pilote, seul firstPresentation date l'image.
    bool measureJump(QObject* state, int pass, int step, int frame, bool release) {
        using Clock = std::chrono::steady_clock;
        const auto pos = ruler(frame, 216);
        if (pos.x() < 0) return false;
        const auto before = state->property("previewRequest").toULongLong();
        const QPointer<QQuickWindow> window(w);
        const QPointer<QObject> watched(state);
        Clock::time_point start, swapped;
        quint64 serial = 0;
        const auto arrived = [window, watched, before, frame, &serial, &swapped, &start] {
            if (!window || !watched || watched->property("error").toBool()) return true;
            serial = watched->property("serial").toULongLong();
            if (serial <= before || serial != watched->property("previewRequest").toULongLong()) return false;
            swapped = firstPresentation(serial, frame);
            return swapped > start;
        };
        {
            QEventLoop events;
            QTimer timeout;
            timeout.setSingleShot(true);
            timeout.setTimerType(Qt::PreciseTimer);
            QObject::connect(&timeout, &QTimer::timeout, &events, &QEventLoop::quit);
            QObject::connect(state, &QObject::destroyed, &events, &QEventLoop::quit);
            QObject::connect(w, &QObject::destroyed, &events, &QEventLoop::quit);
            // Le rendu peut émettre depuis un autre fil. Le contexte local
            // retire tout réveil tardif avant la destruction des captures.
            QObject::connect(w, &QQuickWindow::frameSwapped, &events, [&events, arrived] {
                if (arrived()) events.quit();
            }, Qt::QueuedConnection);
            timeout.start(5000);
            start = Clock::now();
            if (release) QTest::mouseRelease(w, Qt::LeftButton, Qt::NoModifier, pos, 0);
            else QTest::mouseMove(w, pos, 0);
            if (!arrived()) events.exec();
        }
        if (!window || !watched) {
            qCritical().noquote() << "GM_FAIL fenêtre fermée pendant le déplacement";
            return false;
        }
        if (!arrived() || swapped <= start || swapped - start > std::chrono::seconds(5)) {
            qCritical().noquote() << "GM_FAIL texture absente" << frame << serial
                << read("JSON.stringify([state.error,state.frame,state.programFrame,state.previewRequest,"
                        "state.programIntent,state.scrubToken,state.usingProxy])").toString();
            return false;
        }
        if (!check("!state.error && !state.playing && !state.dirty && state.frame===state.programFrame"
                   " && state.programIntent===state.previewIntent && state.frame===" + QString::number(frame))
            || !check(release ? "!state.scrubToken && !state.usingProxy && state.programIntent==='exact'"
                              : "state.scrubToken>0 && state.usingProxy && state.programIntent==='scrub'")) return false;
        const auto us = std::chrono::duration_cast<std::chrono::microseconds>(swapped - start).count();
        const auto publishUs = qRound64(state->property("previewMs").toDouble() * 1000);
        if (release) {
            const auto rgb = programRgbHash(serial, frame);
            if (rgb.size() != 64) return false;
            qInfo().noquote() << "GM_EXACT_US" << pass << frame << serial << us << publishUs << rgb;
        } else if (step > 0) {
            qInfo().noquote() << "GM_SCRUB_US" << pass << step << frame << serial << us << publishUs;
        }
        return true;
    }
    bool benchmarkScrub() {
        auto* state = w->property("state").value<QObject*>();
        if (!state || !waitFor("duration===216 && state.assets.length===1 && state.clips.length===1"
                               " && state.serial>0 && state.serial===state.previewRequest", 15000)) return false;
        read("timeline.fit(); send('proxy',{id:state.assets[0].id})");
        if (!waitFor("!state.busy && state.proxies[state.assets[0].id]==='ready'", 90000)) return false;
        const auto start = ruler(108, 216);
        if (start.x() < 0) return false;
        for (int pass = 0; pass < 5; ++pass) {
            QTest::mousePress(w, Qt::LeftButton, Qt::NoModifier, start);
            if (!check("state.scrubToken>0 && state.frame===108")) return false;
            int frame = 0;
            // Alterner les deux moitiés, puis inverser l'ordre du passage
            // suivant. Les quatre premiers sauts sont réservés à la chauffe.
            for (int i = 0; i < 24; ++i) {
                const int n = pass * 12 + i / 2;
                frame = (i + pass) % 2 ? 125 + (n * 31 + 7) % 83 : 8 + (n * 17 + 1) % 83;
                if (!measureJump(state, pass + 1, i - 3, frame, false)) return false;
            }
            if (!measureJump(state, pass + 1, 0, frame, true)) return false;
        }
        return true;
    }

    // Ces gestes passent par la vraie fenêtre de l'application. Les pixels
    // et les états de Qt sont contrôlés, hors pilote de bureau et dalle.
    bool clickControl(const QString& name) {
        const auto pos = point(name);
        if (!QRect(QPoint(),w->size()).contains(pos)) return false;
        QTest::mouseClick(w, Qt::LeftButton, Qt::NoModifier, pos);
        QTest::qWait(55);
        return true;
    }
    bool capture(const QString& name) const {
        const auto folder = qEnvironmentVariable("GENMOVIE_CAPTURE_UI");
        if (folder.isEmpty()) return true;
        QFile file(folder + "/" + name + ".png");
        return file.open(QIODevice::NewOnly | QIODevice::WriteOnly) && w->grabWindow().save(&file,"PNG");
    }
    bool dragRange(const QString& name, int shift, bool cancel) {
        const auto start = point(name);
        const auto end = start + QPoint(qRound(read("timeline.px").toDouble() * shift), 0);
        if (start.x() < 0) return false;
        const auto unchanged = "rangeIn===" + read("rangeIn").toString()
                             + " && rangeEnd===" + read("rangeEnd").toString();
        QTest::mousePress(w, Qt::LeftButton, Qt::NoModifier, start);
        QTest::mouseMove(w, end, 5);
        if (!check("timeline.dragging && !state.scrubToken && " + unchanged)) return false;
        if (cancel) key(Qt::Key_Escape);
        QTest::mouseRelease(w, Qt::LeftButton, Qt::NoModifier, end);
        QTest::qWait(32);
        return check("!timeline.dragging && !state.scrubToken") && (!cancel || check(unchanged));
    }

    bool rangeGesture() {
        const auto initial = read("state.revision").toULongLong();
        read("timeline.fit(); timeline.forceActiveFocus()");
        key(Qt::Key_Right, Qt::ControlModifier);
        if (!check("state.frame===100")) return false;
        key(Qt::Key_Left, Qt::ControlModifier);
        key(Qt::Key_I);
        if (!check("state.frame===0 && rangeSet && workRange.hasIn && !workRange.hasOut")) return false;
        key(Qt::Key_X);
        if (!check("rangeIn===0 && rangeEnd===100 && workRange.hasOut")) return false;
        key(Qt::Key_O, Qt::ShiftModifier);
        if (!check("state.frame===99")) return false;
        key(Qt::Key_I, Qt::ShiftModifier);
        if (!check("state.frame===0")) return false;
        read("seek(50)");
        if (!waitFor("state.programFrame===50 && state.serial===state.previewRequest")) return false;

        if (!clickControl("editRange")
            || !waitFor("rangeEditor.visible && activeFocusItem?.objectName==='rangeFirst'")
            || !capture("range-editor")) return false;
        key(Qt::Key_X); // Ne doit ni marquer un plan ni atteindre la séquence.
        if (!check("rangeEditor.visible && !rangeEditor.valid && rangeEnd===100")) return false;
        key(Qt::Key_Escape);
        if (!waitFor("!rangeEditor.visible && rangeIn===0 && rangeEnd===100")) return false;
        key(Qt::Key_G, Qt::ControlModifier | Qt::ShiftModifier);
        if (!waitFor("rangeEditor.visible && textFocus")) return false;
        key(Qt::Key_2);
        key(Qt::Key_5);
        key(Qt::Key_Tab);
        if (!check("activeFocusItem?.objectName==='rangeLast' && rangeEditor.first===25")) return false;
        key(Qt::Key_2);
        key(Qt::Key_4);
        key(Qt::Key_Return);
        if (!check("rangeEditor.visible && !rangeEditor.valid && rangeIn===0 && rangeEnd===100")) return false;
        key(Qt::Key_Up);
        if (!check("rangeEditor.valid && rangeEditor.count===1")) return false;
        key(Qt::Key_Return);
        if (!waitFor("!rangeEditor.visible && rangeIn===25 && rangeEnd===26 && state.frame===50")) return false;
        key(Qt::Key_X, Qt::ShiftModifier);
        if (!check("timeline.zoom>1 && timeline.first<=25 && timeline.last>=25 && state.frame===50")) return false;
        key(Qt::Key_Z, Qt::ShiftModifier);
        if (!check("timeline.zoom===1 && workRange.setBounds(25,75)")) return false;
        QTest::qWait(35);
        if (!dragRange("rangeInHandle", 6, false) || !check("rangeIn===31 && rangeEnd===75")
            || !dragRange("rangeOutHandle", -8, true)
            || !dragRange("rangeOutHandle", -5, false)
            || !check("state.frame===50 && rangeIn===31 && rangeEnd===70 && workRange.count===39")
            || !capture("range-ruler")) return false;
        if (!check("dialogs.exportContext().start===31 && dialogs.exportContext().end===70"
                   " && !dialogs.currentExport(Object.assign({},dialogs.exportContext(),{end:69}))"
                   " && !workRange.setBounds(-1,4) && !workRange.setBounds(2,2)"
                   " && !workRange.setBounds(1.5,2) && !workRange.setBounds(199,201)"
                   " && rangeIn===31 && rangeEnd===70")) return false;

        read("workRange.setBounds(95,105)");
        key(Qt::Key_Space, Qt::ControlModifier | Qt::ShiftModifier);
        if (!waitFor("state.playing && state.rangePlaying && state.looping && state.frame>=95 && state.frame<105")) return false;
        if (!waitFor("state.programIntent==='playback' && state.programFrame>=95 && state.programFrame<105")) return false;
        key(Qt::Key_K);
        if (!check("!state.playing && !state.rangePlaying && state.frame>=95 && state.frame<105")) return false;
        read("seek(50)");
        key(Qt::Key_Space, Qt::ShiftModifier);
        if (!check("state.playing && state.rangePlaying && !state.looping")) return false;
        if (!waitFor("!state.playing && !state.rangePlaying && state.frame===50 && state.programFrame===50")) return false;
        if (!check("workRange.setBounds(199,200)")) return false;
        key(Qt::Key_Space, Qt::ControlModifier | Qt::ShiftModifier);
        if (!waitFor("state.rangePlaying && state.looping && state.programFrame===199"
                     " && state.programIntent==='playback' && state.serial===state.previewRequest")) return false;
        const auto still = read("state.serial").toULongLong();
        QTest::qWait(130);
        if (!check("state.frame===199 && state.rangePlaying && state.serial===" + QString::number(still))) return false;
        key(Qt::Key_Space);
        if (!waitFor("!state.playing && state.frame===50 && state.programFrame===50 && state.programIntent==='exact'")) return false;
        key(Qt::Key_X, Qt::AltModifier);
        if (!check("!rangeSet && rangeIn===0 && rangeEnd===200 && !state.canUndo && !state.error"
                   " && state.revision===" + QString::number(initial))) return false;
        qInfo() << "GM_RANGE_OK" << w->size();
        return true;
    }

    bool checkTitleGeometry() const {
        if (!w->flags().testFlag(Qt::FramelessWindowHint)) return false;
        const QRectF frame(QPointF(), w->size());
        qreal end = 0;
        for (const auto* name : {"brandMark", "fileMenu", "projectCaption", "workspaceTabs",
                                "projectActions", "minimizeWindow", "maximizeWindow", "closeWindow"}) {
            auto* control = w->findChild<QQuickItem*>(name);
            if (!control || !control->isVisible()) {
                qCritical()<<"GM_FAIL commande absente"<<name;
                return false;
            }
            const auto rect = control->mapRectToScene(control->boundingRect());
            if (!frame.contains(rect) || rect.left() < end || rect.width() < 26 || rect.height() < 26) {
                qCritical()<<"GM_FAIL géométrie"<<name<<rect<<end;
                return false;
            }
            end = rect.right();
        }
        // Quatre côtés et quatre coins sans recouvrement des boutons.
        int count = 0;
        const auto* edges = w->findChild<QQuickItem*>("windowEdges");
        if (!edges || !edges->isEnabled()) {
            qCritical()<<"GM_FAIL bords désactivés"<<w->visibility()<<read("shortcutsAvailable");
            return false;
        }
        for (auto* item : edges->childItems()) {
            if (!item->objectName().startsWith("resizeEdge") || !item->isEnabled()) continue;
            const auto r = item->mapRectToScene(item->boundingRect());
            if (!frame.contains(r) || (r.width()!=5 && r.height()!=5 && r.size()!=QSizeF(10,10))) return false;
            ++count;
        }
        if (count != 8) qCritical()<<"GM_FAIL poignées de fenêtre"<<count;
        return count == 8;
    }
    bool windowControls() {
        read("activateProject('motion'); changeLayout(0); seek(50)");
        QTest::qWait(100);
        if (!checkTitleGeometry() || !check("state.frame===50 && !state.dirty")) return false;
        read("dialogs.showAbout()");
        if (!waitFor("dialogs.modalActive && dialogs.page==='info' && Qt.application.version.length>0"
                     " && dialogs.heading==='GenMovie Maker '+Qt.application.version"
                     " && dialogs.message.includes('GPL-3.0-only')")) return false;
        key(Qt::Key_Escape);
        if (!waitFor("!dialogs.modalActive && !state.dirty && state.frame===50")) return false;
        key(Qt::Key_M, Qt::ControlModifier);
        if (!waitFor("creative.visible && textFocus && !shortcutsAvailable")) return false;
        key(Qt::Key_Down);
        if (!check("creative.current.key==='drift' && !creative.ready && state.frame===50")) return false;
        key(Qt::Key_Z);
        key(Qt::Key_O);
        if (!waitFor("creative.current?.key==='pushin' && state.frame===50")) return false;
        if (!check("libraryData.findEntries(0,'ZOOM-IN')[0]?.key==='pushin'"
                   " && libraryData.findEntries(0,'zoom arriere')[0]?.key==='pullout'"
                   " && libraryData.findEntries(0,'Ken Burns')[0]?.key==='kenburns'"
                   " && libraryData.findEntries(1,'N&B')[0]?.key==='silver'"
                   " && libraryData.findEntries(1,'bleach bypass')[0]?.key==='bleach'"
                   " && libraryData.findEntries(2,'lens flare')[0]?.key==='flare'"
                   " && libraryData.findEntries(2,'bandes noires')[0]?.key==='letterbox'"
                   " && libraryData.findEntries(1,'lens flare').length===0")) return false;
        key(Qt::Key_Escape);
        if (!waitFor("!creative.visible && !state.dirty && !textFocus")) return false;
        // Réduire et rétablir les proportions ne doit pas oublier les panneaux.
        const auto initial = w->size();
        if (initial.width() >= 990) {
            if (!check("showInspector && showBin")) return false;
            w->resize(680,450);
            if (!waitFor("verySmall && !showBin && !showInspector") || !checkTitleGeometry()) return false;
            w->resize(initial);
            if (!waitFor("showInspector && showBin")) return false;
            QTest::qWait(55);
            const auto before = read("bin.width").toInt();
            if (!clickControl("divider0")) return false;
            key(Qt::Key_Right);
            if (!check("state.frame===50 && bin.width===" + QString::number(before+8))) return false;
            key(Qt::Key_Left);
            if (!check("state.frame===50 && bin.width===" + QString::number(before))) return false;
        }
        if (!clickControl("fileMenu") || !waitFor("studioHeader.menuOpen") || !capture("menu")) return false;
        key(Qt::Key_Escape);
        if (!waitFor("!studioHeader.menuOpen")) return false;
        if (initial.width()<1070) {
            if (!clickControl("workspaceSelector") || !waitFor("studioHeader.menuOpen")) return false;
            key(Qt::Key_Down);
            key(Qt::Key_Return);
            if (!waitFor("layoutIndex===1 && !studioHeader.menuOpen && !showGraph")) return false;
            read("changeLayout(0)");
        }
        // Le même bandeau reste utilisable quand seul le moniteur est affiché.
        key(Qt::Key_F11);
        if (!waitFor("fullMonitor && !timeline.visible") || !capture("monitor")) return false;
        if (!clickControl("expandMonitor") || !waitFor("!fullMonitor && state.frame===50")) return false;
        key(Qt::Key_G, Qt::ControlModifier);
        if (!waitFor("dialogs.modalActive && dialogs.page==='frame' && textFocus")) return false;
        key(Qt::Key_A,Qt::ControlModifier);
        key(Qt::Key_4);
        key(Qt::Key_2);
        key(Qt::Key_Return);
        if (!waitFor("!dialogs.modalActive && state.frame===42 && !textFocus")) return false;
        key(Qt::Key_F, Qt::ControlModifier);
        if (!waitFor("bin.visible && textFocus && activeFocusItem.objectName==='binSearch'")) return false;
        key(Qt::Key_C);
        key(Qt::Key_R);
        key(Qt::Key_E);
        if (!check("bin.items.length===1 && state.frame===42 && !state.dirty")) return false;
        key(Qt::Key_Down);
        key(Qt::Key_F10, Qt::ShiftModifier);
        if (!waitFor("bin.contextOpen && !timeline.contextOpen && state.frame===42")) return false;
        key(Qt::Key_Escape);
        if (!waitFor("!bin.contextOpen")) return false;
        key(Qt::Key_Return);
        if (!waitFor("state.frame===0 && !!clipItem && !!bin.currentAsset")) return false;
        key(Qt::Key_F,Qt::ControlModifier);
        key(Qt::Key_Z);
        key(Qt::Key_Z);
        if (!waitFor("bin.items.length===0 && !bin.currentAsset && !bin.canInsert") || !capture("no-results")) return false;
        key(Qt::Key_Escape);
        if (!waitFor("!bin.query && !textFocus && state.frame===0")) return false;
        key(Qt::Key_F, Qt::ControlModifier);
        key(Qt::Key_F6);
        if (!check("monitor.activeFocus && !textFocus")) return false;
        key(Qt::Key_F6, Qt::ShiftModifier);
        auto* binList = w->findChild<QQuickItem*>("binList");
        if (!binList || !binList->hasActiveFocus()) {
            qCritical()<<"GM_FAIL retour F6 au chutier"<<w->activeFocusItem();
            return false;
        }
        // Le changement de panneau compact doit avoir fini sa mise en page
        // avant de calculer les coordonnées du bouton de transport.
        if (!waitFor("state.serial>0 && state.serial===state.previewRequest && state.frame===0")) return false;
        if (!clickControl("play") || !check("state.playing") || !waitFor("state.playing && state.frame>0") ||
            !clickControl("pause") || !waitFor("!state.playing && state.frame>0")) return false;
        const auto paused = read("state.frame").toInt();
        QTest::qWait(70);
        if (!check("state.frame===" + QString::number(paused))) return false;
        key(Qt::Key_F2);
        if (!waitFor("dialogs.modalActive && dialogs.page==='name'")) return false;
        key(Qt::Key_Escape);
        if (!waitFor("!dialogs.modalActive && !state.dirty")) return false;
        // Le bouton de fermeture passe par la confirmation du projet modifié.
        read("send('rename',{name:'Film à très long titre — sortie verticale de la composition de travail'})");
        if (!waitFor("state.dirty") || !checkTitleGeometry() || !clickControl("closeWindow")) return false;
        if (!waitFor("visible && dialogs.modalActive && dialogs.page==='warning'") || !capture("closing")) return false;
        key(Qt::Key_Escape);
        if (!waitFor("!dialogs.modalActive && visible && state.dirty && !closeApproved")) return false;
        if (!clickControl("maximizeWindow") || !waitFor("visibility===Window.Maximized")) return false;
        if (!clickControl("maximizeWindow") || !waitFor("visibility===Window.Windowed")) return false;
        QTest::qWait(55);
        const auto title = point("projectCaption");
        QTest::mouseDClick(w, Qt::LeftButton, Qt::NoModifier, title);
        if (!waitFor("visibility===Window.Maximized")) return false;
        if (!clickControl("maximizeWindow") || !waitFor("visibility===Window.Windowed")) return false;
        if (!clickControl("minimizeWindow") || !waitFor("visibility===Window.Minimized")) return false;
        w->showNormal();
        if (!waitFor("visibility===Window.Windowed && state.dirty")) return false;
        QTemporaryDir work;
        if (!work.isValid()) return false;
        const auto url = [](const QString& path) {
            const QJsonArray folder{QUrl::fromLocalFile(path).toString()};
            return QString::fromUtf8(QJsonDocument(folder).toJson(QJsonDocument::Compact))+"[0]";
        };
        // Impossible d'enregistrer un projet sous un fichier. Aucune suite
        // (nouveau, ouverture, fermeture) ne doit consommer les modifications.
        QFile obstacle(work.filePath("déjà occupé"));
        if (!obstacle.open(QIODevice::NewOnly | QIODevice::WriteOnly)) return false;
        obstacle.close();
        read("dialogs.saveToFolder(" + url(obstacle.fileName()) + ",'new')");
        if (!QTest::qWaitFor([&]{
            return read("!!state.error && !state.saving && state.dirty && dialogs.page==='info' && dialogs.modalActive").toBool();
        }, 5000)) { qCritical()<<"GM_FAIL sauvegarde refusée"; return false; }
        key(Qt::Key_Escape);
        const auto folder = work.filePath("Projet à conserver");
        read("dialogs.saveToFolder(" + url(folder) + ",'')");
        if (!waitFor("!state.dirty && !!state.path && !dialogs.modalActive")) return false;
        read("send('rename',{name:'Sortie enregistrée'})");
        if (!waitFor("state.dirty") || !clickControl("fileMenu")
            || !waitFor("studioHeader.menuOpen") || !clickControl("projectNew")) return false;
        if (!waitFor("dialogs.modalActive && dialogs.saveBefore==='new'")
            || !clickControl("saveBeforeChange")) return false;
        if (!waitFor("!state.dirty && !state.assets.length && !state.clips.length && !timeline.graphVisible")
            || !capture("empty")) return false;
        QFile manifest(folder+"/project.json");
        if (!manifest.open(QIODevice::ReadOnly)
            || QJsonDocument::fromJson(manifest.readAll())["name"].toString() != "Sortie enregistrée") {
            qCritical()<<"GM_FAIL nom manquant après enregistrement";
            return false;
        }
        manifest.close();
        const auto openSaved = "activateProject('open',{url:" + url(folder) + "})";
        read(openSaved);
        if (!waitFor("state.name==='Sortie enregistrée' && !state.readOnly")) return false;
        read("send('rename',{name:'À abandonner'})");
        read("dialogs.confirmChange('new')");
        if (!waitFor("dialogs.modalActive && state.dirty") || !clickControl("acceptProjectAction")
            || !waitFor("!state.dirty && !state.saving && !state.path")) return false;
        read(openSaved);
        if (!waitFor("state.name==='Sortie enregistrée' && !state.dirty && !state.readOnly")) return false;
        read("activateProject('new')");
        qInfo()<<"GM_WINDOW_OK"<<initial;
        return true;
    }

    bool transformedTitle() {
        read("activateProject('motion'); seek(0); addShape('null'); "
             "send('graphic',{id:state.selectedTitle,graphic:{kind:'null',rotation:90,scale_y:1.2}}); "
             "seek(50); selectTitle(state.titles[0].id); snap=false; "
             "send('graphic',{id:state.selectedTitle,graphic:{kind:'text',parent:state.titles[1].id}})");
        if (!check("!state.error && state.values.parent_inverse[2]<-0.8")) return false;
        QTest::qWait(82);
        const auto initialX = read("state.values.world_x").toDouble();
        const auto initialY = read("state.values.world_y").toDouble();
        const auto expected = QString("state.values.x===960 && state.values.y<567 && "
                                      "state.values.world_x>%1 && Math.abs(state.values.world_y-(%2))<0.01")
                              .arg(initialX).arg(initialY);
        if (!drag("titleDrag", {32,0}, expected)) return false;
        qInfo() << "GM_TRANSFORM_OK";
        return true;
    }

    bool nestedTracks() {
        read("activateProject('multitrack'); seek(80); compositions.present()");
        QTest::qWait(70);
        auto click = [this](const char* name) {
            const auto pos = point(QString::fromLatin1(name));
            if (!QRect(QPoint(),w->size()).contains(pos)) return false;
            QTest::mouseClick(w, Qt::LeftButton, Qt::NoModifier, pos);
            QTest::qWait(42);
            return true;
        };
        if (!click("nestSequence") ||
            !check("state.instances.length===1 && compositions.instance.audiovisual && !state.error") ||
            !click("cutInstance") ||
            !check("state.instances.length===2 && compositions.instance.start===80 && !state.error") ||
            !click("instanceGain")) return false;
        key(Qt::Key_A, Qt::ControlModifier);
        key(Qt::Key_7);
        key(Qt::Key_5);
        key(Qt::Key_Return);
        if (!check("state.instances[1].gain===0.75 && state.instances[0].gain===1 && !state.error")) return false;
        const auto shot = qEnvironmentVariable("GENMOVIE_CAPTURE_NESTED");
        if (!shot.isEmpty()) {
            QFile file(shot);
            if (!file.open(QIODevice::NewOnly | QIODevice::WriteOnly) || !w->grabWindow().save(&file,"PNG")) return false;
        }
        read("compositions.close(); openInstance(state.instances[1].id)");
        if (!check("state.tracks.length===2 && state.clips.length===3 && state.localFrame===80 && !dialogs.canImport")) return false;
        // À 680 × 450 une seule paire tient à l'écran. Attendre la mise
        // en page différée et vérifier la piste affichée avant son fondu.
        if (!waitFor("state.scopeStart===80 && state.scopeEnd===200 && timeline.rowY(1)>=0 && timeline.transitions.length===1 && "
                   "timeline.transitions[0].start===94 && timeline.transitions[0].end===106")) return false;
        read("send('audioOffset',{id:10,samples:19200})");
        if (!check("!state.error && timeline.soundStart(state.clips[2])===80 && "
                   "timeline.soundEnd(state.clips[2])===150 && state.clips[2].sound_in===35")) return false;
        read("send('up'); openInstance(state.instances[0].id)");
        if (!waitFor("state.scopeEnd===80 && timeline.rowY(1)>=0 && timeline.transitions.length===0")) return false;
        read("send('up'); send('splitInstance',{id:state.instances[1].id,frame:142}); "
             "openInstance(state.instances[2].id)");
        QTest::qWait(32);
        if (!check("!state.error && state.audioOnly.length===1 && state.audioOnly[0].start===142 && "
                   "state.audioOnly[0].end===150 && routing.occupied(2,143,144,0,true)")) return false;
        qInfo() << "GM_NESTED_OK";
        return true;
    }

    bool variants() {
        read("selectTitle(state.titles[0].id); send('text',{text:'CAP'})");
        key(Qt::Key_R, Qt::ControlModifier | Qt::ShiftModifier);
        QTest::qWait(100);
        if (!check("dialogs.variantEditor.visible && dialogs.variantEditor.creating")) return false;
        const auto create = point("variantCreate");
        if (!QRect(QPoint(),w->size()).contains(create)) return false;
        QTest::mouseClick(w,Qt::LeftButton,Qt::NoModifier,create);
        if (!QTest::qWaitFor([this] {return read("state.originalSerial>0 && state.variant?.width===1080").toBool();},5000))
            return check("state.originalSerial>0 && state.variant && state.variant.width===1080");
        QTest::qWait(60);
        const auto start = point("variantDrag");
        if (start.x()<0) return false;
        const auto before = read("state.revision").toULongLong();
        QTest::mousePress(w,Qt::LeftButton,Qt::NoModifier,start);
        for (int i=1;i<=5;++i) QTest::mouseMove(w,start+QPoint(6*i,0),4);
        if (!check("state.variant.keys.length===0")) return false;
        QTest::mouseRelease(w,Qt::LeftButton,Qt::NoModifier,start+QPoint(30,0));
        if (!check("state.framing.x>0.5 && state.framing.y===0.5 && state.variant.keys.length===1 && state.revision==="
                   +QString::number(before+1))) return false;
        if (!QTest::qWaitFor([this] {return read("state.originalSerial>0").toBool();},5000)) return false;
        QTest::qWait(74);
        const auto* selector = w->findChild<QQuickItem*>("variantSelector");
        if (!selector || selector->property("currentIndex").toInt() != 1
            || !selector->property("displayText").toString().contains(QStringLiteral("1080 × 1920"))) {
            qCritical() << "GM_FAIL synchronisation du sélecteur de variante";
            return false;
        }
        const auto shot = qEnvironmentVariable("GENMOVIE_CAPTURE_VARIANT");
        if (!shot.isEmpty()) {
            QFile f(shot);
            if (!f.open(QIODevice::NewOnly | QIODevice::WriteOnly) || !w->grabWindow().save(&f,"PNG")) return false;
        }
        key(Qt::Key_Z,Qt::ControlModifier);
        if (!check("state.variant.keys.length===0 && state.framing.x===0.5")) return false;
        key(Qt::Key_Escape);
        QTest::qWait(42);
        return check("!dialogs.variantEditor.visible && !state.originalSerial && !state.error");
    }
    bool graphDrag(bool tangent) {
        auto* input = w->findChild<QQuickItem*>("curveInput");
        if (!input || !input->isVisible()) return false;
        if (tangent) {
            auto* graph=input->property("graph").value<QObject*>();
            if (!graph) return false;
            read("motion.speed=true; timeline.zoomCurve(2)");
            if (!check("motion.speed && state.velocities.y<0 && !state.canUndo")
                || !graph->property("manual").isValid()) return false;
            read("timeline.zoomCurve(0); motion.speed=false");
            QTest::qWait(16);
        }
        QQmlExpression xy(qmlContext(input),input,tangent ? "graph.handlePoint(1)" : "graph.keyPoint(0)");
        const auto start = input->mapToScene(xy.evaluate().toPointF()).toPoint();
        if (xy.hasError()) return false;
        const auto end = start + (tangent ? QPoint(10,-6) : QPoint(14,0));
        const int before=read("state.revision").toInt();
        QTest::mousePress(w,Qt::LeftButton,Qt::NoModifier,start);
        QTest::mouseMove(w,end,5);
        QTest::qWait(16);
        if (!check("state.gesturing && !state.error && state.revision===" + QString::number(before))
            || !check(tangent ? "!!motion.keys[0].mode.bezier && state.values.y!==567" :
                                "motion.keys[0].at>25 && motion.stableKeys[0].at===25")) return false;
        QTest::mouseRelease(w,Qt::LeftButton,Qt::NoModifier,end);
        if (!check("!state.gesturing && state.revision===" + QString::number(before+1))) return false;
        key(Qt::Key_Z,Qt::ControlModifier);
        read("seek(50)");
        return check("!state.canUndo && !state.error && state.y===567 && motion.keys[0].at===25");
    }
    bool drag(const QString& name, QPoint by, const QString& expected,
              bool escape = false, Qt::KeyboardModifiers mods = Qt::NoModifier) {
        const auto start = point(name,name == "clipDrag" ? .30 : .50);
        if (start.x() < 0) return false;
        const int before = read("state.revision").toInt();
        const bool hadUndo = read("state.canUndo").toBool();
        QTest::mousePress(w,Qt::LeftButton,mods,start);
        for (int step=1;step<=4;++step)
            QTest::mouseEvent(QTest::MouseMove,w,Qt::NoButton,mods,start + by*step/4,2);
        QTest::qWait(20);
        if (!check("state.gesturing && !state.error && state.revision === " + QString::number(before))
            || !check(expected)) return false;
        if (escape) key(Qt::Key_Escape);
        QTest::mouseRelease(w,Qt::LeftButton,mods,start+by);
        QTest::qWait(24);
        if (!check("!state.gesturing && !state.error && state.revision === "
                   + QString::number(before + (escape ? 0 : 1)))) return false;
        if (!escape) {
            if (!check(expected)) return false;
            key(Qt::Key_Z,Qt::ControlModifier);
        }
        return check(hadUndo ? "state.canUndo" : "!state.canUndo")
            && check("state.values.x === 960 && state.values.y === 567 "
                     "&& state.values.size === 130 && state.values.pan_x === 0 && state.values.pan_y === 0 "
                     "&& Math.abs(state.values.zoom-1.1) < 1e-8");
    }

    bool benchmark() {
        if (!check("state.clips.length === 2000 && state.frame === 50")) return false;
        const auto start = point("titleDrag");
        if (start.x() < 0) return false;
        read("snap=false");
        for (int pass=0; pass<5; ++pass) {
            QTest::mousePress(w,Qt::LeftButton,Qt::NoModifier,start);
            QStringList samples;
            QSignalSpy swaps(w, &QQuickWindow::frameSwapped);
            QPoint pos;
            for (int i=0; i<24; ++i) {
                pos = start + QPoint((pass%2 ? -1 : 1)*(i+4), i+6);
                swaps.clear();
                QElapsedTimer timer;
                timer.start();
                QTest::mouseMove(w,pos,0);
                if (swaps.isEmpty() && !swaps.wait(1000)) return false;
                const auto us=timer.nsecsElapsed()/1000;
                if (!check("state.gesturing && !state.error && state.values.y > 567")) return false;
                if (i>=4) samples.append(QString::number(us));
            }
            key(Qt::Key_Escape);
            QTest::mouseRelease(w,Qt::LeftButton,Qt::NoModifier,pos);
            if (!check("!state.gesturing && state.revision===0 && state.values.y===567")) return false;
            qInfo().noquote()<<"GM_GEOMETRY_US"<<pass+1<<samples.join(" ");
        }
        return true;
    }

public:
    explicit Pilot(QQuickWindow* window): w(window) {}
    bool run() {
        if (!w) return false;
        w->requestActivate();
        QTest::qWait(45);
        if (QCoreApplication::arguments().contains("--measure-scrub")) return benchmarkScrub();
        if (QCoreApplication::arguments().contains("--measure-gestures")) {
            read("seek(50)");
            QTest::qWait(110);
            return benchmark();
        }
        if (!check("state.name === 'Mouvement' && state.serial>0 && state.frame===50 && !state.error")) return false;
        if (QCoreApplication::arguments().contains("--interface-only")) return windowControls();
        if (!rangeGesture()) return false;
        if (QCoreApplication::arguments().contains("--range-only")) return true;
        if (!scrubGesture()) return false;
        if (w->height() >= 700 && (!graphDrag(true) || !graphDrag(false))) return false;
        if (!drag("titleDrag",{41,-32},"state.values.x>960 && state.values.y<567",true)
            || !drag("titleDrag",{42,29},"state.values.x>960 && state.values.y>567")
            || !drag("titleDrag",{45,12},"state.values.x>960 && state.values.y===567",false,Qt::ShiftModifier)
            || !drag("titleScale",{30,16},"state.values.size>130")) return false;
        // La sélection du plan se fait via le même contrôleur que la timeline.
        read("selectClip(3)");
        QTest::qWait(32);
        if (!drag("clipDrag",{32,24},"state.values.pan_x>0 && state.values.pan_y>0")
            || !drag("clipZoom",{22,16},"state.values.zoom>1.1")) return false;
        key(Qt::Key_G);
        key(Qt::Key_U);
        if (!check("clipMode && motion.onlyAnimated && showGraph && state.frame === 50")) return false;
        read("motion.choose('pan_x'); motion.selectAll()");
        key(Qt::Key_Delete);
        if (!check("state.clips.length===2 && !motion.keys.length && !state.error")) return false;
        key(Qt::Key_Delete);
        if (!check("state.clips.length===2 && !state.error")) return false;
        key(Qt::Key_Z,Qt::ControlModifier);
        if (!check("state.clips.length===2 && motion.keys.length===2 && !state.canUndo && !state.error")) return false;

        // Le même protocole conserve le pivot et le centre du masque pendant le geste.
        read("motion.choose('rotation')");
        QTest::qWait(24);
        if (!drag("clipRotate",{28,6},"state.values.rotation>0")) return false;
        read("send('look',{id:3,look:{mask:'ellipse'}}); motion.choose('mask_x')");
        QTest::qWait(24);
        if (!drag("maskDrag",{16,12},"state.values.mask_x>0.5 && state.values.mask_y>0.5")
            || !check("state.values.mask_x===0.5 && state.values.mask_y===0.5")) return false;
        key(Qt::Key_Z,Qt::ControlModifier);
        if (!check("!state.canUndo && !state.error")) return false;

        // Une coupe au clavier cible uniquement la paire activée, même si V1 est occupée.
        read("activateProject('multitrack'); seek(80)");
        QTest::qWait(36);
        key(Qt::Key_Up,Qt::ControlModifier);
        if (!check("state.activeTrack===2 && !state.selectedClip && canCut && !state.error")) return false;
        key(Qt::Key_S);
        if (!check("state.clips.length===4 && clipItem.track===2 && clipItem.start===80 "
                   "&& state.clips[0].end===100 && !state.error")) return false;
        key(Qt::Key_Z,Qt::ControlModifier);
        if (!check("state.clips.length===3 && state.activeTrack===2 && !state.selectedClip")) return false;
        key(Qt::Key_L,Qt::ControlModifier);
        QTest::qWait(64);
        if (!check("clipBrowser.visible")) return false;
        key(Qt::Key_Return);
        QTest::qWait(64);
        return check("!clipBrowser.visible && state.selectedClip===10 && state.frame===40 && !state.error")
            && variants() && nestedTracks() && transformedTitle() && windowControls();
    }
};
}

void testGestures(QQmlApplicationEngine& engine) {
    // Une connexion avec contexte QObject ne survit pas à la destruction du moteur.
    QTimer::singleShot(400,&engine,[&engine]{
        auto* w=qobject_cast<QQuickWindow*>(engine.rootObjects().value(0));
        const bool ok=Pilot(w).run();
        if (ok) qInfo()<<"GM_INPUT_OK"<<w->size()<<w->devicePixelRatio();
        QCoreApplication::exit(ok?0:8);
    });
}
}
