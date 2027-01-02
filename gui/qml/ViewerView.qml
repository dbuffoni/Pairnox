// The viewer (F3) and quick view. `view` is a ViewerView of the screen
// description: text or hex lines, a formatted document (lines of styled
// spans), or a picture (an image, a PDF page, a view of a 3D model) with
// its zoom. The application has already cut the lines to what fits, so
// this only draws them.

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

Item {
    id: viewer
    property var view: null
    // The quick view has no header of keys: it is half a window wide.
    property bool compact: false
    readonly property var theme: ApplicationWindow.window
    // The font of the text: the quick view has its own setting.
    readonly property font textFont: compact ? theme.quickViewFont : theme.dialogFont
    readonly property int lineHeight: compact ? theme.quickViewRowHeight : theme.dialogRowHeight
    readonly property bool showsImage: view !== null && view.image_url !== null
                                       && view.image_url !== undefined
    readonly property bool isPicture: view !== null
                                      && ["image", "pdf", "model"].indexOf(view.mode) >= 0
    readonly property bool isDocument: view !== null && view.rich.length > 0

    // The position in a JavaScript string (UTF-16 units) of character
    // number `count` (Unicode code points), as the program counts them.
    function utf16At(text, count) {
        var at = 0, seen = 0
        while (seen < count && at < text.length) {
            at += text.codePointAt(at) > 0xffff ? 2 : 1
            seen++
        }
        return at
    }
    // The other way round: the character number of a UTF-16 position.
    function charAt(text, position) {
        var at = 0, seen = 0
        while (at < position && at < text.length) {
            at += text.codePointAt(at) > 0xffff ? 2 : 1
            seen++
        }
        return seen
    }

    // Text for StyledText: special characters escaped, spaces kept.
    function escaped(text) {
        return text.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
                   .replace(/ /g, "&nbsp;")
    }

    // One document line as StyledText.
    function styledLine(spans, level) {
        let out = ""
        for (const span of spans) {
            let text = escaped(span.text)
            const style = span.style.split(" ")
            if (style.indexOf("code") >= 0)
                text = "<font color=\"" + viewer.theme.codeColor + "\">" + text + "</font>"
            if (style.indexOf("link") >= 0)
                text = "<font color=\"" + viewer.theme.linkColor + "\"><u>" + text + "</u></font>"
            if (style.indexOf("removed") >= 0)
                text = "<font color=\"" + viewer.theme.removedColor + "\">" + text + "</font>"
            if (style.indexOf("mark") >= 0)
                text = "<font color=\"" + viewer.theme.dim + "\">" + text + "</font>"
            const tones = { keyword: viewer.theme.keywordColor, string: viewer.theme.stringColor,
                            number: viewer.theme.numberColor, comment: viewer.theme.commentColor,
                            name: viewer.theme.nameColor }
            for (const tone in tones) {
                if (style.indexOf(tone) >= 0)
                    text = "<font color=\"" + tones[tone] + "\">" + text + "</font>"
            }
            if (style.indexOf("comment") >= 0)
                text = "<i>" + text + "</i>"
            if (style.indexOf("italic") >= 0)
                text = "<i>" + text + "</i>"
            if (style.indexOf("bold") >= 0 || level > 0)
                text = "<b>" + text + "</b>"
            out += text
        }
        return out
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 4

        // Header: what is shown. The keys of this mode are in the footer.
        Label {
            Layout.fillWidth: true
            visible: !viewer.compact && viewer.view !== null
            elide: Text.ElideMiddle
            font.bold: true
            text: viewer.view ? viewer.view.title : ""
        }
        Rectangle {
            Layout.fillWidth: true
            implicitHeight: 1
            visible: !viewer.compact
            color: viewer.theme.lineColor
        }

        Item {
            id: content
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true

            // Text and hex lines. A line wider than the window shrinks the
            // text, down to 60%, before anything is cut.
            FontMetrics { id: lineMetrics; font: viewer.textFont }
            readonly property real shrink: {
                if (!viewer.view || viewer.isPicture || viewer.isDocument)
                    return 1
                var widest = 0 * lineMetrics.height, lines = viewer.view.lines
                for (var i = 0; i < lines.length; i++)
                    widest = Math.max(widest, lineMetrics.advanceWidth(lines[i]))
                return viewer.view.wrap || widest <= width ? 1 : Math.max(0.6, width / widest)
            }
            Column {
                id: textColumn
                visible: !viewer.isPicture && !viewer.isDocument
                Repeater {
                    model: viewer.view && !viewer.isPicture && !viewer.isDocument
                           ? viewer.view.lines : []
                    // A TextEdit (not a Text) so that a range of the line can be
                    // selected, wrapped or not, and the tool kit tells which
                    // character is under the pointer.
                    delegate: TextEdit {
                        id: lineEdit
                        // Source and data files come with colours.
                        readonly property bool tinted:
                            viewer.view.tinted.length > index
                        readonly property var picked:
                            viewer.view.selection.length > index ? viewer.view.selection[index]
                                                                  : null
                        readOnly: true
                        selectByMouse: false
                        activeFocusOnPress: false
                        focus: false
                        text: tinted ? viewer.styledLine(viewer.view.tinted[index].spans, 0)
                                     : modelData
                        font.family: viewer.textFont.family
                        font.preferShaping: false
                        font.pointSize: viewer.textFont.pointSize * content.shrink
                        color: palette.text
                        selectionColor: palette.highlight
                        selectedTextColor: palette.highlightedText
                        // F2: a long line goes on to the next row(s).
                        readonly property bool wraps: viewer.view.wrap && viewer.view.mode === "text"
                        wrapMode: wraps ? TextEdit.Wrap : TextEdit.NoWrap
                        height: wraps ? Math.max(viewer.lineHeight, implicitHeight)
                                      : viewer.lineHeight
                        width: content.width
                        verticalAlignment: TextEdit.AlignVCenter
                        textFormat: tinted ? TextEdit.RichText : TextEdit.PlainText
                        // select() can change the text of the item in some Qt
                        // versions, which would come back here: not twice at once.
                        property bool showing: false
                        function showSelection() {
                            if (showing)
                                return
                            showing = true
                            if (picked === null) {
                                deselect()
                            } else {
                                select(viewer.utf16At(modelData, picked[0]),
                                       viewer.utf16At(modelData, picked[1]))
                            }
                            showing = false
                        }
                        onPickedChanged: showSelection()
                        onTextChanged: showSelection()
                        Component.onCompleted: showSelection()
                    }
                }
            }

            // Selecting text: a press, a drag, a double click (word), a third
            // click (line). The program keeps the selection; this only says
            // where the pointer is, in lines and characters.
            MouseArea {
                id: textMouse
                anchors.fill: parent
                visible: viewer.view !== null && viewer.view.selectable
                enabled: visible
                acceptedButtons: Qt.LeftButton
                cursorShape: Qt.IBeamCursor
                property int clicks: 0
                property bool held: false
                Timer { id: clickTimer; interval: 450 }
                function lineCount() { return viewer.view ? viewer.view.lines.length : 0 }
                // The visible line under y (-1 above the text, lineCount() below it).
                function rowAt(y) {
                    if (y < 0)
                        return -1
                    const item = textColumn.childAt(1, Math.min(y, textColumn.height - 1))
                    if (y >= textColumn.height || !item)
                        return lineCount()
                    for (var i = 0; i < textColumn.children.length; i++)
                        if (textColumn.children[i] === item)
                            return i
                    return lineCount()
                }
                function spot(mouse) {
                    const row = rowAt(mouse.y)
                    if (row < 0 || row >= lineCount())
                        return { row: row, column: 1000000 }
                    const item = textColumn.childAt(1, mouse.y)
                    const position = item.positionAt(mouse.x - item.x, mouse.y - item.y)
                    return { row: row, column: viewer.charAt(viewer.view.lines[row], position) }
                }
                onPressed: (mouse) => {
                    clicks = clickTimer.running ? Math.min(clicks + 1, 3) : 1
                    clickTimer.restart()
                    const at = spot(mouse)
                    held = true
                    viewer.theme.app.viewer_press(viewer.compact,
                        Math.max(0, Math.min(at.row, lineCount() - 1)),
                        at.row >= lineCount() ? 1000000 : at.column, clicks)
                }
                onPositionChanged: (mouse) => {
                    if (!held)
                        return
                    const at = spot(mouse)
                    viewer.theme.app.viewer_drag(viewer.compact, at.row, at.column, lineCount())
                }
                onReleased: {
                    held = false
                    viewer.theme.app.viewer_release(viewer.compact)
                }
                // Held outside the text, the text goes on scrolling.
                Timer {
                    interval: 70
                    repeat: true
                    running: textMouse.held && (textMouse.mouseY < 0
                                                 || textMouse.mouseY > textMouse.height)
                    onTriggered: viewer.theme.app.viewer_drag(viewer.compact,
                        textMouse.mouseY < 0 ? -1 : textMouse.lineCount(), 0,
                        textMouse.lineCount())
                }
            }

            // A formatted document: headings larger, rules as thin lines,
            // code on a shaded band, the rest in the fixed font so tables
            // line up.
            Column {
                width: parent.width
                visible: viewer.isDocument
                // The first picture of a video (drawn by ffmpeg), above the
                // information sheet.
                Image {
                    visible: status === Image.Ready
                    source: viewer.view && viewer.view.frame_url ? viewer.view.frame_url : ""
                    width: Math.min(content.width, 640)
                    height: Math.min(content.height / 2, 360)
                    fillMode: Image.PreserveAspectFit
                    horizontalAlignment: Image.AlignLeft
                    asynchronous: true
                    cache: false
                }
                Repeater {
                    model: viewer.view && viewer.isDocument ? viewer.view.rich : []
                    delegate: Item {
                        width: content.width
                        readonly property int level: modelData.heading
                        height: modelData.rule ? 8 : Math.max(viewer.lineHeight,
                                                                line.implicitHeight + 2)
                        Rectangle {
                            anchors.fill: parent
                            visible: modelData.code
                            color: viewer.theme.lineColor
                        }
                        Rectangle {
                            visible: modelData.rule
                            anchors.verticalCenter: parent.verticalCenter
                            width: parent.width
                            height: 1
                            color: viewer.theme.lineColor
                        }
                        Text {
                            id: line
                            visible: !modelData.rule
                            anchors.verticalCenter: parent.verticalCenter
                            width: parent.width
                            wrapMode: modelData.code ? Text.NoWrap : Text.Wrap
                            text: viewer.styledLine(modelData.spans, parent.level)
                            textFormat: Text.StyledText
                            font.family: viewer.textFont.family
                            font.preferShaping: false
                            font.pointSize: viewer.textFont.pointSize
                                            * (parent.level === 1 ? 1.5 : parent.level === 2 ? 1.25 : 1)
                            color: parent.level > 0 && parent.level <= 2 ? viewer.theme.headingColor
                                                                         : palette.text
                        }
                    }
                }
                Label {
                    visible: viewer.view && viewer.view.frame_note !== ""
                    width: parent.width
                    wrapMode: Text.Wrap
                    text: viewer.view ? viewer.view.frame_note : ""
                    color: viewer.theme.dim
                }
            }

            // A picture, fitted to the space and then zoomed around `center`.
            Image {
                id: picture
                visible: viewer.showsImage && status === Image.Ready
                source: viewer.showsImage ? viewer.view.image_url : ""
                asynchronous: true
                cache: false
                smooth: true
                mipmap: true
                // A phone's JPEG is stored sideways with a note to turn it.
                autoTransform: true
                // Qt could not read it (damaged, 16-bit, CMYK, a missing image
                // plugin): the program decodes it itself and hands over a PNG,
                // or says it cannot be read (SC-417).
                onStatusChanged: if (status === Image.Error && viewer.view
                                         && viewer.view.mode === "image")
                    viewer.theme.app.picture_failed(viewer.compact)
                // In the quick view with "do not enlarge small pictures" a picture
                // smaller than the space keeps its own size (never above 1).
                // The size comes from implicitWidth/implicitHeight (the picture as
                // it is), never from sourceSize: sourceSize follows an explicit
                // width, so a width worked out from it stays 0 once the source
                // changes (a PDF page turned, a picture after another), and the
                // picture is never drawn (SC-423).
                readonly property real fit: implicitWidth > 0
                    ? Math.min(content.width / implicitWidth,
                               content.height / implicitHeight,
                               viewer.view && viewer.view.actual_size ? 1 : 1e9) : 1
                readonly property real zoom: viewer.view ? viewer.view.zoom : 1
                width: implicitWidth * fit * zoom
                height: implicitHeight * fit * zoom
                x: content.width / 2 - (viewer.view ? viewer.view.center[0] : 0.5) * width
                y: content.height / 2 - (viewer.view ? viewer.view.center[1] : 0.5) * height
            }
            // Pages get a thin frame so white paper stands out.
            Rectangle {
                visible: picture.visible && viewer.view.mode === "pdf"
                x: picture.x
                y: picture.y
                width: picture.width
                height: picture.height
                color: "transparent"
                border.color: viewer.theme.lineColor
            }

            Label {
                anchors.centerIn: parent
                width: Math.min(implicitWidth, parent.width - 16)
                wrapMode: Text.Wrap
                horizontalAlignment: Text.AlignHCenter
                visible: text !== ""
                text: {
                    const v = viewer.view
                    if (!v)
                        return ""
                    if (v.error !== null)
                        return v.error
                    if (v.loading)
                        return "Loading…"
                    if (viewer.isPicture && !viewer.showsImage)
                        return v.rendering ? "Drawing…" : "Picture (shown for files on this computer). F4: hex"
                    return ""
                }
                color: viewer.view && viewer.view.error !== null ? viewer.theme.errorColor
                                                                 : viewer.theme.dim
            }
        }

        // Footer: details of what is shown, and how far it goes.
        RowLayout {
            Layout.fillWidth: true
            spacing: 12
            Label {
                Layout.fillWidth: true
                elide: Text.ElideRight
                color: viewer.theme.dim
                text: !viewer.view ? "" : viewer.compact ? viewer.view.info || viewer.view.title
                                                         : viewer.view.info
            }
            Label {
                color: viewer.theme.dim
                visible: viewer.view !== null && !viewer.isPicture
                text: !viewer.view ? "" : (viewer.view.truncated ? "start of the file only    " : "")
                                          + (viewer.isDocument ? "" : viewer.view.mode + "  ")
                                          + viewer.view.percent + "%"
            }
        }
        // The keys of this mode, as in every other footer: the key in bold,
        // a break only between two of them.
        Label {
            Layout.fillWidth: true
            visible: !viewer.compact && viewer.view !== null && viewer.view.keys !== ""
            wrapMode: Text.Wrap
            textFormat: Text.StyledText
            color: Qt.rgba(viewer.theme.ink.r, viewer.theme.ink.g, viewer.theme.ink.b, 0.85)
            text: !viewer.view ? "" : viewer.view.keys.split("    ").map(function (part) {
                var colon = part.indexOf(": ")
                var key = colon > 0 ? part.slice(0, colon + 1) : ""
                var rest = colon > 0 ? part.slice(colon + 1) : part
                var esc = function (t) { return t.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;") }
                var plain = function (t) { return esc(t).replace(/ /g, "&nbsp;").replace(/\//g, "/\u2060") }
                return (key ? "<b>" + plain(key) + "</b>" : "") + plain(rest)
            }).join("&nbsp;&nbsp;&nbsp; ")
        }
    }
}
