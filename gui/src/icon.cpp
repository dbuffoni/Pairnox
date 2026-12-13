// The window icon: Qt's QIcon is not in cxx-qt-lib, so this one call is C++.

#include <QtCore/QByteArray>
#include <QtCore/QString>
#include <QtCore/QtGlobal>
#include <QtGui/QGuiApplication>
#include <QtGui/QColor>
#include <QtGui/QPalette>
#include <QtGui/QFontDatabase>
#include <QtGui/QIcon>
#include <QtGui/QPixmap>
#include <QtGui/QMouseEvent>
#include <QtGui/QWindow>
#include <QtCore/QMetaObject>
#include <QtCore/QVariant>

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
