// A dialog window drawn over the panels: a title and content. It never
// takes the keyboard: the application answers the keys and redraws it.

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

Rectangle {
    id: box
    property string title: ""
    property string hint: ""
    // Set by a text that does not fit, for a key row that says so.
    property bool overflows: false
    property color hintColor: Qt.rgba(theme.ink.r, theme.ink.g, theme.ink.b, 0.85)
    default property alias content: column.data
    readonly property var theme: ApplicationWindow.window

    // A window keeps its size while its text changes (typing, a log that
    // grows, a list that is filtered): the width is a share of the window,
    // never taken from the content, so long paths wrap instead of making the
    // window wider. A key row that is longer wraps onto more lines, so it
    // is always shown whole (also with a large font). The height follows
    // the content only for windows whose content never changes; the others
    // ask for a `fixedHeight` (a share of the window). Whoever shows it
    // centers it.
    readonly property real maxWidth: theme.width * 0.9
    property real fixedHeight: 0
    // The content height at least (a form with tabs: the tallest tab).
    property real minContent: 0
    // The height the dialog may use: the window without the key bar, so a
    // dialog in a low window does not cover the keys.
    readonly property real room: Math.max(100, theme.height - theme.keyBarSpace)
    width: Math.min(maxWidth, Math.max(theme.width * 0.6, 560))
    height: Math.min(room * 0.9, fixedHeight > 0 ? fixedHeight
            : header.height + Math.max(column.implicitHeight, minContent) + footer.implicitHeight + 44)
    color: palette.window
    border.color: palette.highlight
    border.width: 2
    radius: 4

    Label {
        id: header
        x: 16
        y: 10
        width: parent.width - 32
        text: box.title
        font.bold: true
        wrapMode: Text.Wrap
        maximumLineCount: 2
        elide: Text.ElideRight
    }

    ColumnLayout {
        id: column
        x: 16
        anchors.top: header.bottom
        anchors.topMargin: 10
        anchors.bottom: footer.visible ? footer.top : parent.bottom
        anchors.bottomMargin: 8
        width: parent.width - 32
        spacing: 4
        clip: true
    }

    Label {
        id: footer
        x: 16
        anchors.bottom: parent.bottom
        anchors.bottomMargin: 8
        width: parent.width - 32
        // Each "Key: verb" part stays whole: a break falls between parts.
        // The key is bold, so the eye finds it.
        function escaped(t) { return t.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;") }
        text: box.hint.split("    ").map(function (part) {
            var colon = part.indexOf(": ")
            var key = colon > 0 ? part.slice(0, colon + 1) : ""
            var rest = colon > 0 ? part.slice(colon + 1) : part
            var plain = function (t) { return escaped(t).replace(/ /g, "&nbsp;").replace(/\//g, "/\u2060") }
            return (key ? "<b>" + plain(key) + "</b>" : "") + plain(rest)
        }).join("&nbsp;&nbsp;&nbsp; ")
        textFormat: Text.StyledText
        visible: text !== ""
        wrapMode: Text.Wrap
        font.pointSize: box.theme.font.pointSize
        color: box.hintColor
    }
}
