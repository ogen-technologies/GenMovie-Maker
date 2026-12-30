#include "host.h"
#include <limits>
#include "genmovie-maker/src/bridge.cxxqt.h"
#include <QtCore/QFile>
#include <QtCore/QTranslator>
#include <QtCore/QSettings>
#include <QtCore/QLocale>
#include <QtQml/QQmlContext>
#include <QtCore/QCryptographicHash>
#include <QtCore/QMutex>
#include <QtCore/QTimer>
#include <QtGui/QGuiApplication>
#include <QtGui/QIcon>
#include <QtQuick/QQuickImageProvider>
#include <QtQuick/QQuickWindow>
#include <QtQuick/QQuickItem>
#include <QtQuick/QSGTextureProvider>
#include <QtQuick/QSGTexture>
#include <QtQuick/QSGRendererInterface>
#include <QtCore/QElapsedTimer>
#include <memory>

namespace genmovie {
namespace {
QMutex mutex;
QImage program;
QImage upperLayer;
QImage textLayer;
double mixWeight = 0;
struct FrameStamp {
    quint64 serial = 0;
    quint64 frame = 0;
};
FrameStamp published;
FrameStamp fetched;
FrameStamp presented;
std::chrono::steady_clock::time_point presentationTime;
QImage sourceMonitor;
QImage scopeImage;
QImage originalImage;
bool auditFrames=false;
QHash<quint64,QImage> thumbs;

class Frames final : public QQuickImageProvider {
public:
    Frames() : QQuickImageProvider(QQuickImageProvider::Image) {}
    QImage requestImage(const QString& name, QSize* size, const QSize&) override {
        // Qt peut calculer cet aperçu sur un fil d'images. Aucune session ni
        // texture partagée. La copie précède la destruction du vecteur Rust.
        if (name.startsWith("sample/")) {
            if (name.size() > 96) return {};
            const auto key = name.toUtf8();
            const auto pixels = library_frame(::rust::Str(key.constData(), key.size()));
            constexpr int w = 320, h = 180;
            if (pixels.size() != w * h * 4) return {};
            if (size) *size = QSize(w,h);
            return QImage(pixels.data(),w,h,w*4,QImage::Format_ARGB32).copy();
        }
        const auto id = name.startsWith("asset-") ? name.section('-',1,1).toULongLong() : 0;
        QMutexLocker lock(&mutex);
        const auto serial = name.toULongLong();
        if (serial && serial == published.serial && !upperLayer.isNull()) {
            // Une URL numérique désigne toujours le programme complet, y
            // compris dans la comparaison côte à côte du moniteur source.
            if (program.isNull() || textLayer.isNull()) return {};
            // Garder les trois QImage de la même publication en vie. Le calcul
            // ne retient ni le verrou du fournisseur ni un objet du graphe.
            const auto background = program;
            const auto foreground = upperLayer;
            const auto title = textLayer;
            const auto weight = mixWeight;
            lock.unlock();
            auto image = background.copy();
            auto bytes = [](const QImage& source) {
                return ::rust::Slice<const std::uint8_t>(source.constBits(), source.sizeInBytes());
            };
            if (image.isNull() || !fallback_frame({image.bits(), std::size_t(image.sizeInBytes())},
                                                   bytes(foreground), bytes(title),
                                                   image.width(), weight)) return {};
            if (size) *size = image.size();
            return image;
        }
        if (name.startsWith("base-") || name.startsWith("upper-") || name.startsWith("text-")) {
            if (name.section('-',1).toULongLong() != published.serial || upperLayer.isNull()) return {};
            if (name.startsWith("base-")) {
                fetched = published;
                if (size) *size=program.size();
                return program;
            }
            const auto& layer = name.startsWith("upper-") ? upperLayer : textLayer;
            if (size) *size=layer.size();
            return layer;
        }
        const bool source = name.startsWith("source-");
        if (name.startsWith("original-")) {
            if (size) *size=originalImage.size();
            return originalImage;
        }
        if (name.startsWith("scope-")) {
            if (size) *size=scopeImage.size();
            return scopeImage;
        }
        QImage result = source ? sourceMonitor : id ? thumbs.value(id) : program;
        if (!id && !source && !result.isNull()) {
            if (!serial || serial != published.serial) return {};
            fetched = published;
        }
        if (auditFrames && !id && !source && !result.isNull()) {
            const QByteArrayView data(reinterpret_cast<const char*>(result.constBits()),result.sizeInBytes());
            qInfo().noquote()<<"GM_IMAGE"<<name<<QCryptographicHash::hash(data,QCryptographicHash::Sha256).toHex();
        }
        if(size) *size = result.size();
        return result;
    }
};
}

void removeThumbnail(std::uint64_t id) {
    QMutexLocker lock(&mutex);
    thumbs.remove(id);
}

void clearImages() {
    QMutexLocker lock(&mutex);
    thumbs.clear();
    program = QImage();
    upperLayer = {};
    textLayer = {};
    published = {};
    fetched = {};
    presented = {};
    sourceMonitor = QImage();
    scopeImage = QImage();
    originalImage = QImage();
}

// Le pilote consulte uniquement la dernière texture du programme réellement
// échangée. Un rafraîchissement du curseur ou d'un guide ne suffit pas.
std::chrono::steady_clock::time_point firstPresentation(std::uint64_t serial, std::uint64_t frame) {
    QMutexLocker lock(&mutex);
    if (serial && serial == presented.serial && frame == presented.frame) return presentationTime;
    return {};
}

// Comparaison au PPM du moteur de référence après la mesure. Ne pas inclure
// l'éventuel remplissage des lignes alignées par Qt dans l'empreinte.
QByteArray programRgbHash(std::uint64_t serial, std::uint64_t frame) {
    QImage copy;
    {
        QMutexLocker lock(&mutex);
        if (!serial || serial != published.serial || frame != published.frame || !upperLayer.isNull()) return {};
        copy = program;
    }
    const auto rgb = copy.convertToFormat(QImage::Format_RGB888);
    if (rgb.isNull()) return {};
    QCryptographicHash hash(QCryptographicHash::Sha256);
    for (int y = 0; y < rgb.height(); ++y)
        hash.addData(QByteArrayView(reinterpret_cast<const char*>(rgb.constScanLine(y)), rgb.width() * 3));
    return hash.result().toHex();
}

bool publishProgram(std::uint64_t serial, std::uint64_t frame,
                    std::uint32_t width, std::uint32_t height,
                    ::rust::Slice<const std::uint8_t> bgra) {
    if (!width || !height || width > 8192 || height > 8192 ||
        bgra.size() != std::size_t(width)*height*4) return false;
    // L'emprunt Rust se termine au retour. Publier l'identité et la copie
    // ensemble, avant que le fournisseur Qt ne voie la nouvelle URL.
    auto copy = QImage(bgra.data(), int(width), int(height), int(width*4),
                       QImage::Format_ARGB32).copy();
    if (copy.isNull()) return false;
    QMutexLocker lock(&mutex);
    upperLayer = {};
    textLayer = {};
    program = std::move(copy);
    published = {serial, frame};
    return true;
}

// Les trois copies appartiennent à Qt avant le retour de l’appel Rust.
// Les nœuds et textures du ShaderEffect restent gérés par le graphe Qt Quick.
bool publishPair(std::uint64_t serial, std::uint64_t frame, std::array<std::uint32_t, 2> size,
                 double weight, ::rust::Slice<const std::uint8_t> bottom,
                 ::rust::Slice<const std::uint8_t> upper, ::rust::Slice<const std::uint8_t> overlay) {
    const auto [width, height] = size;
    const auto bytes = std::uint64_t(width)*height*4;
    if (!width || !height || width>8192 || height>8192 || bytes>3840*2160*4 ||
        !(weight > 0 && weight <= 1) || bottom.size()!=bytes || upper.size()!=bytes ||
        (overlay.size()!=4 && overlay.size()!=bytes)) return false;
    auto layer = [](auto data,int w,int h) {
        return QImage(data.data(),w,h,w*4,QImage::Format_ARGB32_Premultiplied).copy();
    };
    auto bg=layer(bottom,int(width),int(height));
    auto fg=layer(upper,int(width),int(height));
    auto text=overlay.size()==4 ? layer(overlay,1,1) : layer(overlay,int(width),int(height));
    if (bg.isNull() || fg.isNull() || text.isNull()) {
        qWarning("GM_FAIL QRhi · mémoire insuffisante pour les trois surfaces");
        return false;
    }
    QMutexLocker lock(&mutex);
    program=std::move(bg);
    upperLayer=std::move(fg);
    textLayer=std::move(text);
    mixWeight=weight;
    published={serial,frame};
    return true;
}

void publish(std::uint64_t id, std::uint32_t width, std::uint32_t height,
             ::rust::Slice<const std::uint8_t> bgra) {
    if (!id || !width || !height || width > 8192 || height > 8192 ||
        bgra.size() != std::size_t(width)*height*4) return;
    // Le tampon emprunté à Rust n'est valide que pendant cet appel.
    const QImage view(bgra.data(), int(width), int(height), int(width*4), QImage::Format_ARGB32);
    const bool source = id == std::numeric_limits<std::uint64_t>::max();
    const bool scope = id == std::numeric_limits<std::uint64_t>::max()-1;
    const bool original = id == std::numeric_limits<std::uint64_t>::max()-2;
    QImage owned = !source && !scope && !original ? view.scaled(192,108,Qt::KeepAspectRatio,Qt::SmoothTransformation).copy() : view.copy();
    QMutexLocker lock(&mutex);
    if (source) sourceMonitor = owned;
    else if (scope) scopeImage = owned;
    else if (original) originalImage = owned;
    else if (thumbs.size() < 512 || thumbs.contains(id)) thumbs.insert(id,owned);
}

void install(QQmlApplicationEngine& engine) {
    // L’extension de plateforme Qt hors écran ne dispose pas de surface
    // Vulkan. Le choix logiciel précède la création de toute QQuickWindow.
    if (QGuiApplication::platformName() == "offscreen" || QGuiApplication::platformName() == "minimal")
        QQuickWindow::setGraphicsApi(QSGRendererInterface::Software);
    qmlRegisterType<Studio>("GenMovie",1,0,"Studio");
    engine.addImageProvider("frames",new Frames);
    QGuiApplication::setWindowIcon(QIcon(":/qml/GenMovie.svg"));
    const auto args=QCoreApplication::arguments();
    // L’application vit plus longtemps que le moteur. Le traducteur est
    // donc retiré par Qt à la destruction du moteur, sur le fil graphique.
    const int option = args.indexOf("--language");
    QString preference = option > 0 && option+1 < args.size() ? args[option+1]
        : QSettings().value("Studio/language", "auto").toString();
    if (preference != "fr" && preference != "en")
        preference = QLocale::system().language() == QLocale::English ? "en" : "fr";
    if (preference == "en") {
        auto *translator = new QTranslator(&engine);
        if (!translator->load(QStringLiteral(":/i18n/en.qm")) ||
            !QCoreApplication::installTranslator(translator)) {
            qWarning("Catalogue anglais inaccessible");
            preference = "fr";
        }
    }
    engine.rootContext()->setContextProperty(QStringLiteral("studioLanguage"), preference);
    auditFrames=args.contains("--audit-frames");
    const int flag=args.indexOf("--screenshot");
    if (flag>0 && flag+1<args.size()) {
        QTimer::singleShot(2300,&engine,[&engine,path=args[flag+1]] {
            const auto objects=engine.rootObjects();
            auto* w=objects.isEmpty()? nullptr : qobject_cast<QQuickWindow*>(objects.first());
            QFile file(path);
            const bool ok=w && file.open(QIODevice::WriteOnly|QIODevice::NewOnly)
                && w->grabWindow().save(&file,"PNG");
            QCoreApplication::exit(ok?0:3);
        });
    }
}
bool loaded(const QQmlApplicationEngine& engine) {
    if (engine.rootObjects().isEmpty()) return false;
    const auto args = QCoreApplication::arguments();
    auto* w = qobject_cast<QQuickWindow*>(engine.rootObjects().first());
    auto* mix = w ? w->findChild<QQuickItem*>("programMix") : nullptr;
    const int option = args.indexOf("--compositor");
    if (mix && option > 0 && args.value(option + 1) == "qrhi") {
        // Ces signaux peuvent partir du fil de rendu. Le récepteur appartient
        // au fil GUI et sa destruction retire aussi les rappels en attente.
        auto lost = [mix, measuring=args.contains("--measure-playback")] {
            if (measuring) qWarning("GM_FAIL QRhi · contexte graphique perdu");
            QMetaObject::invokeMethod(mix, "loseContext", Qt::DirectConnection);
        };
        QObject::connect(w, &QQuickWindow::sceneGraphInvalidated, mix, lost, Qt::QueuedConnection);
        QObject::connect(w, &QQuickWindow::sceneGraphError, mix, lost, Qt::QueuedConnection);
    }
    const bool scrub = args.contains("--test-gestures") && args.contains("--measure-scrub");
    if (!scrub && !args.contains("--measure-playback")) return true;
    auto* item = w ? w->findChild<QQuickItem*>("programImage") : nullptr;
    auto* upper = w ? w->findChild<QQuickItem*>("mixUpper") : nullptr;
    auto* title = w ? w->findChild<QQuickItem*>("mixText") : nullptr;
    if (!item || !upper || !title || !mix) return false;
    struct Monitor {
        QElapsedTimer timer;
        FrameStamp synced;
        quint64 last = 0;
        const char* backend = "unknown";
        bool identified = false;
        bool gpu = false;
        bool lastGpu = false;
    };
    auto monitor = std::make_shared<Monitor>();
    monitor->timer.start();
    // Ces deux rappels directs s'exécutent sur le fil du graphe, jamais
    // via une lecture différée de l'état QML. Le propriétaire de connexion
    // est l'image, détruite avant le moteur. Aucune texture n'est conservée.
    QObject::connect(w, &QQuickWindow::afterSynchronizing, item, [w, item, upper, title, mix, monitor] {
        monitor->synced = {};
        const auto api = w->rendererInterface()->graphicsApi();
        monitor->backend = api == QSGRendererInterface::OpenGL ? "opengl"
            : api == QSGRendererInterface::Vulkan ? "vulkan"
            : api == QSGRendererInterface::Software ? "software" : "unknown";
        monitor->gpu = mix->isVisible() && mix->property("ready").toBool();
        if (!item->isVisible() && !monitor->gpu) return;
        auto surface=[](QQuickItem *image) -> QSize {
            auto* provider = image->isTextureProvider() ? image->textureProvider() : nullptr;
            auto* texture = provider ? provider->texture() : nullptr;
            return texture ? texture->textureSize() : QSize{};
        };
        const auto path = item->property("source").toUrl().path();
        const auto serial = path.mid(monitor->gpu ? 6 : 1).toULongLong();
        const auto baseSize = surface(item);
        if (!baseSize.isValid() || !serial) return;
        const auto upperSize = monitor->gpu ? surface(upper) : QSize{};
        const auto textSize = monitor->gpu ? surface(title) : QSize{};
        if (monitor->gpu && (path != "/base-"+QString::number(serial)
                          || upper->property("source").toUrl().path() != "/upper-"+QString::number(serial)
                          || title->property("source").toUrl().path() != "/text-"+QString::number(serial))) return;
        QMutexLocker lock(&mutex);
        if (monitor->gpu != !upperLayer.isNull()) return;
        if (monitor->gpu && (upperSize != upperLayer.size() || textSize != textLayer.size())) return;
        if (fetched.serial == serial && published.serial == serial && baseSize == program.size())
            monitor->synced = fetched;
    }, Qt::DirectConnection);
    QObject::connect(w, &QQuickWindow::frameSwapped, item, [w, monitor, scrub] {
        const auto stamp = monitor->synced;
        if (!stamp.serial || monitor->last == stamp.serial) return;
        monitor->last = stamp.serial;
        // Le glissement présente une image à l’arrêt, sans horloge de lecture.
        // Les deux parcours doivent néanmoins identifier le moteur effectif.
        const auto samples = scrub ? 0 : measured_samples();
        if (samples == std::numeric_limits<std::uint64_t>::max()) {
            // Avant l'armement de l'horloge, confirmer au scénario la texture
            // fixe réellement échangée. Seuls les deux entiers sont copiés
            // dans la file GUI de la fenêtre. Sa destruction retire le rappel.
            if (!monitor->identified) {
                QMetaObject::invokeMethod(w, "confirmStill", Qt::QueuedConnection,
                    Q_ARG(QVariant, QVariant::fromValue(stamp.serial)),
                    Q_ARG(QVariant, QVariant::fromValue(stamp.frame)));
            }
            return;
        }
        // Une bascule à mi-mesure produit une seconde signature. Le lecteur
        // de traces la refuse pour ne jamais attribuer un repli CPU au GPU.
        if (!monitor->identified || monitor->lastGpu != monitor->gpu) {
            qInfo().noquote() << "GM_BACKEND" << monitor->backend << (monitor->gpu ? "qrhi" : "cpu");
            monitor->identified = true;
            monitor->lastGpu = monitor->gpu;
        }
        if (scrub) {
            const auto time = std::chrono::steady_clock::now();
            QMutexLocker lock(&mutex);
            presented = stamp;
            presentationTime = time;
            return;
        }
        qInfo().noquote() << "GM_SWAP" << stamp.serial << stamp.frame
                              << samples << monitor->timer.nsecsElapsed();
    }, Qt::DirectConnection);
    return true;
}
}
