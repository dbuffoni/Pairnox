// The window icon: Qt's QIcon is not in cxx-qt-lib, so this one call is C++.

#include <QtCore/QByteArray>
#include <QtCore/QString>
#include <QtCore/QtGlobal>
#include <QtGui/QGuiApplication>
#include <QtGui/QClipboard>
#include <QtCore/QMimeData>
#include <QtCore/QUrl>
#include <QtCore/QList>
#include <string>
#include <QtGui/QColor>
#include <QtGui/QPalette>
#include <QtGui/QFontDatabase>
#include <QtGui/QIcon>
#include <QtGui/QPixmap>
#include <QtGui/QMouseEvent>
#include <QtGui/QWindow>
#include <QtCore/QMetaObject>
#include <QtCore/QVariant>
#include <QtCore/QTimer>
#include <QtCore/QElapsedTimer>
#include <QtGui/QDrag>
#include <QtGui/QPainter>
#include <QtGui/QFontMetrics>

extern "C" void pnxr_set_window_icon(const unsigned char *data, unsigned long long length)
{
    // Desktops match the window to its launcher (and icon) by this name.
    QGuiApplication::setDesktopFileName(QStringLiteral("pairnox"));
    // Each call adds one size: the title bar, the taskbar and the task
    // switcher each pick the one that fits them.
    static QIcon icon;
    QPixmap picture;
    if (picture.loadFromData(data, static_cast<uint>(length))) {
        icon.addPixmap(picture);
        QGuiApplication::setWindowIcon(icon);
    }
}

// On Windows the default Quick Controls style gives the window the light
// palette and its children the dark one, so text drawn with the window's
// colours stays black on a dark window. Fusion has one palette for both. The
// style is read when the first window is loaded; a choice made by the
// user (QT_QUICK_CONTROLS_STYLE) is kept.
extern "C" void pnxr_use_consistent_style()
{
    // For the pictures of the window (scripts/qt-screenshots.sh): the
    // offscreen platform has no theme, so PNXR_TEST_PALETTE picks dark or
    // light. The panels use the window colours, so this is what a dark
    // desktop theme gives.
    if (qEnvironmentVariable("PNXR_TEST_PALETTE") == QLatin1String("dark")) {
        QPalette dark;
        dark.setColor(QPalette::Window, QColor(0x2b, 0x2b, 0x2b));
        dark.setColor(QPalette::WindowText, QColor(0xdd, 0xdd, 0xdd));
        dark.setColor(QPalette::Base, QColor(0x1e, 0x1e, 0x1e));
        dark.setColor(QPalette::AlternateBase, QColor(0x26, 0x26, 0x26));
        dark.setColor(QPalette::Text, QColor(0xdd, 0xdd, 0xdd));
        dark.setColor(QPalette::Button, QColor(0x3a, 0x3a, 0x3a));
        dark.setColor(QPalette::ButtonText, QColor(0xdd, 0xdd, 0xdd));
        dark.setColor(QPalette::Highlight, QColor(0x2a, 0x82, 0xda));
        dark.setColor(QPalette::HighlightedText, QColor(0xff, 0xff, 0xff));
        QGuiApplication::setPalette(dark);
    }
#ifdef Q_OS_WIN
    if (!qEnvironmentVariableIsSet("QT_QUICK_CONTROLS_STYLE"))
        qputenv("QT_QUICK_CONTROLS_STYLE", "Fusion");
    // Qt's Direct3D vblank thread can fail to deliver update requests: only
    // the first frame is drawn and the layout is not updated (a panel shows
    // one row) until the window is resized. Timer-based updates avoid it.
    if (!qEnvironmentVariableIsSet("QT_D3D_NO_VBLANK_THREAD"))
        qputenv("QT_D3D_NO_VBLANK_THREAD", "1");
#endif
}

// The font the window starts with (JetBrainsMono Nerd Font Mono, OFL 1.1) is
// part of the program, so the default looks the same on every system. A font
// of the same name installed on the computer does not matter: the settings
// still pick any installed font.
extern "C" void pnxr_load_bundled_fonts()
{
    QFontDatabase::addApplicationFont(QStringLiteral(":/pnxr-fonts/JetBrainsMonoNerdFontMono-Regular.ttf"));
    QFontDatabase::addApplicationFont(QStringLiteral(":/pnxr-fonts/JetBrainsMonoNerdFontMono-Bold.ttf"));
}

// Self test: where a point of the named QML item is, in window pixels
// (the window has a function `pointOf` for it); false when it is not there.
extern "C" bool pnxr_item_point(const char *name, int dx, int dy, int *x, int *y)
{
    const auto windows = QGuiApplication::topLevelWindows();
    if (windows.isEmpty())
        return false;
    QVariant result;
    const bool called = QMetaObject::invokeMethod(
        windows.first(), "pointOf", Q_RETURN_ARG(QVariant, result),
        Q_ARG(QVariant, QString::fromUtf8(name)), Q_ARG(QVariant, dx), Q_ARG(QVariant, dy));
    const QPointF point = result.toPointF();
    if (!called || point.x() < 0)
        return false;
    *x = qRound(point.x());
    *y = qRound(point.y());
    return true;
}

// Self test: a mouse event for the first window, through the same path as a
// real one (kind: 0 press, 1 move with the button down, 2 release, 3 double click).
extern "C" void pnxr_send_mouse(int kind, int x, int y)
{
    const auto windows = QGuiApplication::topLevelWindows();
    if (windows.isEmpty())
        return;
    QWindow *window = windows.first();
    const QPointF local(x, y);
    const QPointF global = window->mapToGlobal(local.toPoint());
    auto send = [&](QEvent::Type type, Qt::MouseButtons buttons) {
        QMouseEvent event(type, local, local, global, Qt::LeftButton, buttons, Qt::NoModifier);
        QCoreApplication::sendEvent(window, &event);
    };
    switch (kind) {
    case 0:
        send(QEvent::MouseButtonPress, Qt::LeftButton);
        break;
    case 1:
        send(QEvent::MouseMove, Qt::LeftButton);
        break;
    case 2:
        send(QEvent::MouseButtonRelease, Qt::NoButton);
        break;
    default:
        send(QEvent::MouseButtonDblClick, Qt::LeftButton);
        send(QEvent::MouseButtonRelease, Qt::NoButton);
        break;
    }
}

// Files on the system clipboard (SC-418). The paths come as UTF-8 text, one
// per line. Besides the URL list every file manager reads, the "cut" marker
// of each desktop goes along: GNOME, Cinnamon and MATE (x-special/gnome-copied-files),
// KDE (application/x-kde-cutselection) and Windows (Preferred DropEffect, 2 = move,
// 5 = copy). macOS has no cut marker: Finder moves with its own paste command.
extern "C" void pnxr_clipboard_set_files(const char *paths, unsigned long long length, bool cut)
{
    const QString text = QString::fromUtf8(paths, static_cast<qsizetype>(length));
    const QStringList lines = text.split(QLatin1Char('\n'), Qt::SkipEmptyParts);
    QList<QUrl> urls;
    QByteArray gnome = cut ? QByteArrayLiteral("cut") : QByteArrayLiteral("copy");
    for (const QString &line : lines) {
        const QUrl url = QUrl::fromLocalFile(line);
        urls.append(url);
        gnome += '\n' + url.toEncoded();
    }
    if (urls.isEmpty())
        return;
    auto *mime = new QMimeData;
    mime->setUrls(urls);
    mime->setText(lines.join(QLatin1Char('\n')));
    mime->setData(QStringLiteral("x-special/gnome-copied-files"), gnome);
    mime->setData(QStringLiteral("application/x-kde-cutselection"), cut ? "1" : "0");
#ifdef Q_OS_WIN
    const char effect[4] = { static_cast<char>(cut ? 2 : 5), 0, 0, 0 };
    mime->setData(QStringLiteral("application/x-qt-windows-mime;value=\"Preferred DropEffect\""),
                  QByteArray(effect, 4));
#endif
    QGuiApplication::clipboard()->setMimeData(mime);
}

// The local files on the system clipboard, as text (one path per line); the
// length is returned and `*cut` says whether the files were cut. The text is
// fetched with pnxr_clipboard_files_text.
static std::string clipboardFilesText;

extern "C" unsigned long long pnxr_clipboard_files(bool *cut)
{
    clipboardFilesText.clear();
    *cut = false;
    const QMimeData *mime = QGuiApplication::clipboard()->mimeData();
    if (!mime || !mime->hasUrls())
        return 0;
    QStringList paths;
    for (const QUrl &url : mime->urls()) {
        if (url.isLocalFile())
            paths.append(url.toLocalFile());
    }
    if (paths.isEmpty())
        return 0;
    const QByteArray gnome = mime->data(QStringLiteral("x-special/gnome-copied-files"));
    if (gnome.startsWith("cut"))
        *cut = true;
    if (mime->data(QStringLiteral("application/x-kde-cutselection")) == "1")
        *cut = true;
    const QByteArray effect =
        mime->data(QStringLiteral("application/x-qt-windows-mime;value=\"Preferred DropEffect\""));
    if (effect.size() >= 1 && (static_cast<unsigned char>(effect[0]) & 2) != 0
        && (static_cast<unsigned char>(effect[0]) & 1) == 0)
        *cut = true;
    const QByteArray bytes = paths.join(QLatin1Char('\n')).toUtf8();
    clipboardFilesText.assign(bytes.constData(), static_cast<size_t>(bytes.size()));
    return clipboardFilesText.size();
}

extern "C" void pnxr_clipboard_files_text(char *out)
{
    std::copy(clipboardFilesText.begin(), clipboardFilesText.end(), out);
}

// Dragging files out of the window, to a file manager or any other program.
// The drag is started here, not by QML's `Drag.Automatic`: the data carries the
// files as URLs (which Qt turns into each system's own file format: a URI list
// on Linux, CF_HDROP on Windows, public.file-url on macOS), and the drag has a
// picture, without which Wayland compositors and macOS may not start it. A
// drag between the two panels carries `internal` ("side:row") as well.
// Returns 1 when a drag was started (it runs when the event that asked for it
// is over), 0 when there is nothing to drag.
static bool dragging = false;
static QElapsedTimer dragEnded;

extern "C" int pnxr_start_drag(const char *urls, unsigned long long urls_length,
                               const char *internal, unsigned long long internal_length,
                               const char *label, unsigned long long label_length)
{
    // The pointer that ended a drag may still look like the start of another.
    if (dragging || (dragEnded.isValid() && dragEnded.elapsed() < 400))
        return 0;
    const QString text = QString::fromUtf8(urls, static_cast<qsizetype>(urls_length));
    QList<QUrl> list;
    for (const QString &line : text.split(QLatin1Char('\n'), Qt::SkipEmptyParts)) {
        const QUrl url = QUrl::fromEncoded(line.trimmed().toUtf8());
        if (url.isLocalFile())
            list.append(url);
    }
    if (list.isEmpty())
        return 0;
    const QByteArray inside(internal, static_cast<qsizetype>(internal_length));
    const QString name = QString::fromUtf8(label, static_cast<qsizetype>(label_length));
    dragging = true;
    QTimer::singleShot(0, qGuiApp, [list, inside, name]() {
        auto *mime = new QMimeData;
        mime->setUrls(list);
        QStringList plain;
        for (const QUrl &url : list)
            plain.append(url.toLocalFile());
        mime->setText(plain.join(QLatin1Char('\n')));
        if (!inside.isEmpty())
            mime->setData(QStringLiteral("application/x-pairnox"), inside);
        QFont font = QGuiApplication::font();
        const QFontMetrics metrics(font);
        const QString shown = metrics.elidedText(name, Qt::ElideMiddle, 260);
        const int width = metrics.horizontalAdvance(shown) + 24;
        const int height = metrics.height() + 12;
        QPixmap picture(width, height);
        picture.fill(QColor(0x2a, 0x2a, 0x2a, 0xf0));
        QPainter painter(&picture);
        painter.setPen(QColor(0x3d, 0x8b, 0xfd));
        painter.drawRect(0, 0, width - 1, height - 1);
        painter.setPen(QColor(0xee, 0xee, 0xee));
        painter.setFont(font);
        painter.drawText(QRect(0, 0, width, height), Qt::AlignCenter, shown);
        painter.end();
        auto *drag = new QDrag(qGuiApp);
        drag->setMimeData(mime);
        drag->setPixmap(picture);
        drag->setHotSpot(QPoint(12, height / 2));
        drag->exec(Qt::CopyAction | Qt::MoveAction | Qt::LinkAction, Qt::CopyAction);
        dragging = false;
        dragEnded.start();
    });
    return 1;
}
