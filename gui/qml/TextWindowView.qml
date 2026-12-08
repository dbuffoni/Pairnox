// The text window (F3 and F4 on a text file, New text file). `view` is a
// TextWindowView of the screen description: the visible rows already cut
// to the window, their colours, the selection and the cursor in character
// cells, the question on the bottom line and the keys of this mode. The
// font is fixed-width, so a cell is the width of one character.

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

Item {
    id: win
    property var view: null
    // A field of a form (a script): no title, name or keys of its own.
    property bool embedded: false
    readonly property var theme: ApplicationWindow.window
    readonly property font textFont: theme.dialogFont
    readonly property int lineHeight: theme.dialogRowHeight

    FontMetrics { id: metrics; font: win.textFont }
    readonly property real cell: metrics.advanceWidth("0")

    function escaped(text) {
        return text.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
                   .replace(/ /g, "&nbsp;")
    }

    // One row as StyledText: its pieces in the colours of the language.
    function styledLine(spans) {
        const tones = { keyword: win.theme.keywordColor, string: win.theme.stringColor,
                        number: win.theme.numberColor, comment: win.theme.commentColor,
                        name: win.theme.nameColor }
        let out = ""
        for (const span of spans) {
            let text = escaped(span.text)
            const style = span.style.split(" ")
            for (const tone in tones) {
                if (style.indexOf(tone) >= 0)
                    text = "<font color=\"" + tones[tone] + "\">" + text + "</font>"
            }
            if (style.indexOf("comment") >= 0)
                text = "<i>" + text + "</i>"
            out += text
        }
        return out
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 4

        Label {
            Layout.fillWidth: true
            visible: !win.embedded
            elide: Text.ElideMiddle
            font.bold: true
            text: win.view ? win.view.title + "   " + win.view.percent + "%" : ""
        }
        Rectangle {
            Layout.fillWidth: true
            visible: !win.embedded
            implicitHeight: 1
            color: win.theme.lineColor
        }

        // The name of a new file.
        RowLayout {
            Layout.fillWidth: true
            visible: !win.embedded && win.view !== null && win.view.name !== null
            Label { text: "Name"; color: win.theme.dim }
            Rectangle {
                Layout.fillWidth: true
                implicitHeight: win.lineHeight + 4
                color: "transparent"
                border.color: win.view && win.view.in_name ? palette.highlight : win.theme.lineColor
                Text {
                    anchors.verticalCenter: parent.verticalCenter
                    x: 4
                    text: win.view && win.view.name !== null ? win.view.name : ""
                    font: win.textFont
                    color: palette.text
                }
                Rectangle {
                    visible: win.view !== null && win.view.in_name
                    anchors.verticalCenter: parent.verticalCenter
                    x: 4 + (win.view && win.view.name ? win.view.name.length : 0) * win.cell
                    width: 2
                    height: win.lineHeight
                    color: palette.text
                }
            }
        }

        Item {
            id: body
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true

            Repeater {
                model: win.view ? win.view.lines : []
                delegate: Item {
                    y: index * win.lineHeight
                    width: body.width
                    height: win.lineHeight
                    readonly property real textX: win.view.gutter * win.cell
                    Text {
                        visible: win.view.numbers.length > index
                        text: win.view.numbers.length > index ? win.escaped(win.view.numbers[index]) : ""
                        textFormat: Text.StyledText
                        font: win.textFont
                        color: win.theme.dim
                        anchors.verticalCenter: parent.verticalCenter
                    }
                    Rectangle {
                        readonly property var sel: win.view.selections[index]
                        visible: sel !== null && sel !== undefined
                        x: parent.textX + (sel ? sel[0] : 0) * win.cell
                        width: sel ? Math.max(1, sel[1] - sel[0]) * win.cell : 0
                        height: parent.height
                        color: palette.highlight
                        opacity: 0.45
                    }
                    Text {
                        x: parent.textX
                        anchors.verticalCenter: parent.verticalCenter
                        readonly property bool tinted: win.view.tinted.length > index
                                                       && win.view.tinted[index].spans.length > 0
                        text: tinted ? win.styledLine(win.view.tinted[index].spans) : modelData
                        textFormat: tinted ? Text.StyledText : Text.PlainText
                        font.family: win.textFont.family
                        font.pointSize: win.textFont.pointSize
                        font.preferShaping: false
                        color: palette.text
                    }
                }
            }
            // The cursor.
            Rectangle {
                visible: win.view !== null && win.view.caret !== null && win.view.prompt === ""
                         && !win.view.in_name
                x: win.view && win.view.caret ? (win.view.gutter + win.view.caret[1]) * win.cell : 0
                y: win.view && win.view.caret ? win.view.caret[0] * win.lineHeight : 0
                width: 2
                height: win.lineHeight
                color: palette.text
            }
        }

        // The words offered while typing (a script): the chosen one marked.
        Column {
            Layout.fillWidth: true
            visible: win.view !== null && win.view.completion.length > 0
            Repeater {
                model: win.view ? win.view.completion : []
                delegate: Rectangle {
                    width: parent.width
                    height: win.lineHeight
                    color: modelData.selected ? palette.highlight : palette.base
                    Row {
                        anchors.verticalCenter: parent.verticalCenter
                        x: 4
                        spacing: 12
                        Text {
                            text: modelData.label
                            width: 20 * win.cell
                            font: win.textFont
                            color: modelData.selected ? palette.highlightedText : palette.text
                        }
                        Text {
                            text: modelData.detail
                            font: win.textFont
                            elide: Text.ElideRight
                            color: modelData.selected ? palette.highlightedText : win.theme.dim
                        }
                    }
                }
            }
        }

        // The question, or the news.
        Label {
            Layout.fillWidth: true
            elide: Text.ElideRight
            font.family: win.textFont.family
            font.pointSize: win.textFont.pointSize
            visible: text !== ""
            text: !win.view ? "" : win.view.prompt !== "" ? win.view.prompt : win.view.notice
            font.bold: win.view !== null && win.view.prompt !== ""
            color: win.view && win.view.prompt === "" && win.view.notice_error ? win.theme.errorColor
                   : win.view && win.view.prompt === "" ? win.theme.dim : palette.text
        }
        Label {
            Layout.fillWidth: true
            elide: Text.ElideRight
            color: win.theme.dim
            text: win.view ? win.view.status : ""
        }
        Label {
            Layout.fillWidth: true
            visible: !win.embedded
            wrapMode: Text.Wrap
            textFormat: Text.StyledText
            color: Qt.rgba(win.theme.ink.r, win.theme.ink.g, win.theme.ink.b, 0.85)
            text: !win.view ? "" : win.view.keys.split("    ").map(function (part) {
                var colon = part.indexOf(": ")
                var key = colon > 0 ? part.slice(0, colon + 1) : ""
                var rest = colon > 0 ? part.slice(colon + 1) : part
                var esc = function (t) { return t.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;") }
                var plain = function (t) { return esc(t).replace(/ /g, "&nbsp;").replace(/\//g, "/⁠") }
                return (key ? "<b>" + plain(key) + "</b>" : "") + plain(rest)
            }).join("&nbsp;&nbsp;&nbsp; ")
        }
    }
}
