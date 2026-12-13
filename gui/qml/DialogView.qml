// The open dialog or window over the panels (`view`, an OverlayView of the
// screen description, by `kind`), and above everything a copy conflict
// question (`conflict`). The hints name the keys, since the keyboard is
// how dialogs are answered.

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

Item {
    id: dialogs
    property var view: null
    property var conflict: null
    // Rows the keys scrolled the text of the dialog down.
    property int scroll: 0
    readonly property var theme: ApplicationWindow.window
    visible: view !== null || conflict !== null

    // Dims the panels behind a dialog.
    Rectangle {
        anchors.fill: parent
        color: "#000000"
        opacity: 0.25
    }

    // Sized by the dialog it shows.
    Loader {
        anchors.centerIn: parent
        active: dialogs.view !== null
        sourceComponent: {
            switch (dialogs.view ? dialogs.view.kind : "") {
            case "help": return help
            case "commands": return commands
            case "input": return input
            case "confirm": return confirm
            case "choose": return choose
            case "message": return message
            case "viewer": return viewer
            case "text": return textWindow
            case "jobs": return jobs
            case "settings": return settings
            case "form": return form
            default: return null
            }
        }
    }

    // The wheel moves the cursor of a list, or scrolls a form or the viewer,
    // as the arrow keys do.
    WheelHandler {
        enabled: dialogs.view !== null
                 && ["commands", "choose", "jobs", "settings", "form", "viewer", "text"].indexOf(dialogs.view.kind) >= 0
        onWheel: (event) => dialogs.theme.app.scroll_overlay(event.angleDelta.y > 0 ? -3 : 3)
    }

    // A list with a highlighted row that stays in sight.
    component CursorList: ListView {
        id: list
        property int cursor: 0
        property var stateOf: (item) => ""
        // The end of some rows (a flag) has a colour: {from, accent} per row.
        property var marks: []
        function escaped(text) {
            return text.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
                       .replace(/ /g, "&nbsp;")
        }
        function accentColor(accent) {
            return accent === "info" ? dialogs.theme.linkColor
                 : accent === "warn" ? dialogs.theme.warnColor
                 : dialogs.theme.errorColor
        }
        // The row as styled text: the flag in its colour (the row under the
        // cursor keeps the highlight's colour).
        function flagged(text, index) {
            const mark = marks && index < marks.length ? marks[index] : null
            if (!mark || index === cursor)
                return text
            const chars = Array.from(text)
            return escaped(chars.slice(0, mark.from).join(""))
                + "<font color=\"" + accentColor(mark.accent) + "\">"
                + escaped(chars.slice(mark.from).join("")) + "</font>"
        }
        function isFlagged(index) {
            return !!marks && index < marks.length && !!marks[index] && index !== cursor
        }
        // Rows laid out in columns (drives, bookmarks) need a fixed-width font.
        property bool fixed: false
        // The rows are as wide as the window; a longer row is cut in the
        // middle, where a path keeps its start and its end.
        property bool keepsSize: false
        // The tallest the list has been: a list that keeps its size while it
        // is filtered keeps that, not a share of the window, so a short
        // list is not a tall empty frame.
        property real peak: 0
        onContentHeightChanged: peak = Math.max(peak, contentHeight)
        // Descriptions go on to the next line instead.
        property bool wraps: false
        Layout.fillWidth: true
        // Whole rows only: a row is never cut in half.
        Layout.preferredHeight: wraps
            ? Math.max(dialogs.theme.rowHeight, Math.min(contentHeight, dialogs.height * 0.6))
            : Math.max(1, Math.floor(Math.min(keepsSize ? peak : contentHeight, dialogs.height * 0.6)
            / dialogs.theme.rowHeight))
            * dialogs.theme.rowHeight
        implicitWidth: 480
        interactive: false
        clip: true
        onCursorChanged: positionViewAtIndex(cursor, ListView.Contain)
        onCountChanged: positionViewAtIndex(cursor, ListView.Contain)
        boundsBehavior: Flickable.StopAtBounds
        // A list longer than its window says so.
        ScrollBar.vertical: ScrollBar {
            policy: ScrollBar.AlwaysOn
            visible: list.contentHeight > list.height + 2
        }
        // Tables in the fixed font (disks, drives) shrink a little, so that
        // fewer columns are cut; never so much that they look like fine print.
        FontMetrics { id: tableMetrics; font: dialogs.theme.fixedFont }
        readonly property real shrink: {
            if (!fixed || !model || width <= 0)
                return 1
            var widest = 0 * tableMetrics.height
            for (var i = 0; i < model.length; i++)
                widest = Math.max(widest, tableMetrics.advanceWidth(
                    typeof model[i] === "string" ? model[i] : model[i].text))
            return widest <= width - 8 ? 1 : Math.max(0.85, (width - 8) / widest)
        }
        delegate: Component {
            Rectangle {
                width: ListView.view.width
                height: list.wraps ? Math.max(dialogs.theme.rowHeight, rowText.implicitHeight + 4)
                                   : dialogs.theme.rowHeight
                color: index === list.cursor ? palette.highlight : "transparent"
                Label {
                    id: rowText
                    anchors.verticalCenter: parent.verticalCenter
                    x: 4
                    width: parent.width - 12
                    wrapMode: list.wraps ? Text.Wrap : Text.NoWrap
                    elide: list.wraps ? Text.ElideNone : Text.ElideMiddle
                    font: list.fixed ? Qt.font({ family: dialogs.theme.fixedFont.family,
                                                 preferShaping: false,
                                                 pointSize: dialogs.theme.fixedFont.pointSize * list.shrink })
                                     : Qt.application.font
                    textFormat: list.isFlagged(index) ? Text.StyledText : Text.PlainText
                    text: list.isFlagged(index)
                          ? list.flagged(typeof modelData === "string" ? modelData : modelData.text, index)
                          : (typeof modelData === "string" ? modelData : modelData.text)
                    color: index === list.cursor ? palette.highlightedText
                         : list.stateOf(modelData) === "failed" ? dialogs.theme.errorColor
                         : dialogs.theme.ink
                }
                // A click moves the cursor here; a double click chooses it.
                MouseArea {
                    anchors.fill: parent
                    onClicked: dialogs.theme.app.pick("choose", index)
                    onDoubleClicked: dialogs.theme.app.pick("choose_open", index)
                }
            }
        }
    }

    // Moves a scrolling text where the keys ask, and tells the application
    // where the wheel left it or how far it can go.
    component KeyScroll: Item {
        id: follower
        required property Flickable target
        property bool active: true
        readonly property real row: dialogs.theme.rowHeight
        // The text does not fit: the window's key row names the scroll keys.
        property Item box: null
        function follow() {
            if (!active || target.height <= 0)
                return
            if (box)
                box.overflows = target.contentHeight > target.height + 2
            const end = Math.max(0, target.contentHeight - target.height)
            const wanted = dialogs.scroll * row
            target.contentY = Math.min(wanted, end)
            if (wanted >= end + row)
                dialogs.theme.app.dialog_scrolled(Math.ceil(end / row))
        }
        // Once the text is laid out: its height settles after a few
        // passes, and a limit taken before that would be too short.
        Timer {
            id: settle
            interval: 50
            running: true
            onTriggered: follower.follow()
        }
        Connections {
            target: dialogs
            function onScrollChanged() { settle.restart() }
        }
        Connections {
            target: follower.target
            function onContentHeightChanged() { settle.restart() }
            function onHeightChanged() { settle.restart() }
        }
        Connections {
            target: follower.target
            function onMovementEnded() {
                if (follower.active)
                    dialogs.theme.app.dialog_scrolled(
                        Math.round(follower.target.contentY / follower.row))
            }
        }
    }

    component Lines: Repeater {
        id: textLines
        // All lines are output of a program (checksums, git): fixed font.
        property bool fixed: false
        // The width the lines have.
        property real room: 0
        // Indented examples and option tables (a run of spaces after the
        // text, or an option) use the fixed font, which keeps their columns.
        function isColumns(line) {
            return fixed || (line.startsWith("  ")
                             && (line.trim().indexOf("  ") > 0 || line.indexOf(" --") > 1))
        }
        // The widest of those lines, at the normal size.
        readonly property FontMetrics metrics: FontMetrics { font: dialogs.theme.dialogFont }
        readonly property real widest: {
            var width = 0 * metrics.height, list = model || []
            for (var i = 0; i < list.length; i++)
                if (isColumns(list[i]))
                    width = Math.max(width, metrics.advanceWidth(list[i]))
            return width
        }
        // They shrink together, so their columns stay aligned, but not so
        // much that they look like fine print: then they wrap.
        readonly property real shrink: room <= 0 || widest <= room ? 1
            : Math.max(0.8, (room - 4) / widest)
        delegate: Label {
            readonly property bool columns: textLines.isColumns(modelData)
            Layout.fillWidth: true
            text: modelData
            font: columns ? Qt.font({ family: dialogs.theme.dialogFont.family,
                                      preferShaping: false,
                                      pointSize: dialogs.theme.dialogFont.pointSize
                                                 * textLines.shrink })
                          : dialogs.theme.font
            wrapMode: Text.Wrap
            textFormat: Text.PlainText
        }
    }

    // F1: the groups of shortcuts in as many columns (1 to 3) as the window
    // has room for. A key column and a description column per group, the
    // descriptions cut with an ellipsis when even one column is too narrow,
    // and the whole list scrolls when it is too tall.
    Component {
        id: help
        Box {
            id: helpBox
            title: "Main shortcuts"
            hint: overflows ? dialogs.view.scroll_hint : dialogs.view.hint
            readonly property real gap: 32
            readonly property var bold: Qt.font({ family: dialogs.theme.font.family,
                                                  preferShaping: false,
                                                  pointSize: dialogs.theme.font.pointSize,
                                                  bold: true })
            FontMetrics { id: boldMetrics; font: helpBox.bold }
            FontMetrics { id: plainMetrics; font: dialogs.theme.font }
            // The widest key text and the widest description of all groups.
            readonly property var widest: {
                // The metrics change with the font: depend on them.
                var key = 0, desc = 0, groups = dialogs.view.groups
                key += 0 * (boldMetrics.height + plainMetrics.height)
                for (var i = 0; i < groups.length; i++) {
                    key = Math.max(key, boldMetrics.advanceWidth(groups[i].title))
                    for (var j = 0; j < groups[i].rows.length; j++) {
                        key = Math.max(key, boldMetrics.advanceWidth(groups[i].rows[j][0]))
                        desc = Math.max(desc, plainMetrics.advanceWidth(groups[i].rows[j][1]))
                    }
                }
                return { key: Math.ceil(key) + 2, desc: Math.ceil(desc) + 2 }
            }
            readonly property real groupWidth: widest.key + 12 + widest.desc
            readonly property int wanted: Math.min(3, Math.max(1, dialogs.view.groups.length))
            width: Math.min(maxWidth, wanted * groupWidth + (wanted - 1) * gap + 32)
            readonly property real room: width - 32
            readonly property int cols: Math.max(1, Math.min(wanted,
                Math.floor((room + gap) / (groupWidth + gap))))
            readonly property real cellWidth: (room - (cols - 1) * gap) / cols
            readonly property real keyWidth: Math.min(widest.key, cellWidth * 0.55)
            Flickable {
                id: scroller
                Layout.fillWidth: true
                // Whole lines only, so the scroll never cuts a row in half.
                readonly property real lineH: Math.max(1, Math.ceil(boldMetrics.lineSpacing))
                Layout.preferredHeight: Math.min(grid.implicitHeight,
                    Math.max(3, Math.floor((dialogs.height * 0.9 - 120) / lineH)) * lineH)
                contentWidth: width
                contentHeight: grid.implicitHeight
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                // The bar stays in sight while there is more to read.
                ScrollBar.vertical: ScrollBar {
                    policy: ScrollBar.AlwaysOn
                    visible: size < 0.999
                }
                KeyScroll { target: scroller; box: helpBox }
                GridLayout {
                    id: grid
                    width: scroller.width
                    columns: helpBox.cols
                    columnSpacing: helpBox.gap
                    rowSpacing: 0
                    Repeater {
                        model: dialogs.view.groups
                        delegate: ColumnLayout {
                            Layout.alignment: Qt.AlignTop
                            Layout.preferredWidth: helpBox.cellWidth
                            Layout.maximumWidth: helpBox.cellWidth
                            spacing: 0
                            Label {
                                Layout.fillWidth: true
                                // A blank line between the groups of a column.
                                Layout.topMargin: index >= helpBox.cols ? scroller.lineH : 0
                                text: modelData.title
                                font.bold: true
                                elide: Text.ElideRight
                                color: dialogs.theme.headingColor
                            }
                            Repeater {
                                model: modelData.rows
                                delegate: RowLayout {
                                    spacing: 12
                                    Label {
                                        text: modelData[0]
                                        font.bold: true
                                        elide: Text.ElideRight
                                        Layout.preferredWidth: helpBox.keyWidth
                                        Layout.maximumWidth: helpBox.keyWidth
                                    }
                                    Label {
                                        Layout.fillWidth: true
                                        text: modelData[1]
                                        elide: Text.ElideRight
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // The command list: category buttons, what was typed, then every
    // command as Category/Command with its shortcuts. Buttons and rows take
    // clicks too (MouseAreas, so the keyboard stays with the window).
    Component {
        id: commands
        Box {
            title: "Commands"
            // In a small window the list shrinks (down to 60%) to show more rows.
            readonly property real sc: Math.max(0.6, Math.min(1,
                dialogs.height / (dialogs.theme.rowHeight * 20)))
            hint: dialogs.view.hint
            hintColor: dialogs.view.recording ? dialogs.theme.accent : Qt.rgba(dialogs.theme.ink.r, dialogs.theme.ink.g, dialogs.theme.ink.b, 0.85)
            id: commandsBox
            width: Math.min(dialogs.theme.width * 0.9, 1000)
            fixedHeight: Math.min(dialogs.theme.height * 0.9 - dialogs.theme.keyBarSpace, 26 * dialogs.theme.rowHeight + 60)
            // Shortcuts and function key are two columns, each as wide as
            // its widest text in the rows shown.
            FontMetrics { id: commandMetrics; font: dialogs.theme.fixedFont }
            function columnWidth(field) {
                var widest = 0 * commandMetrics.height, list = dialogs.view.rows
                for (var i = 0; i < list.length; i++)
                    widest = Math.max(widest, commandMetrics.advanceWidth(list[i][field]))
                return Math.ceil(widest * sc) + (widest > 0 ? 2 : 0)
            }
            readonly property real keysWidth: columnWidth("keys")
            readonly property real fkeyWidth: columnWidth("fkey")
            Flow {
                Layout.fillWidth: true
                spacing: 6
                Repeater {
                    model: dialogs.view.categories
                    delegate: Rectangle {
                        readonly property bool chosen: index === dialogs.view.category
                        implicitWidth: name.implicitWidth + 20
                        implicitHeight: name.implicitHeight + 8
                        radius: 3
                        color: chosen ? palette.highlight : "transparent"
                        border.color: chosen ? palette.highlight : dialogs.theme.lineColor
                        Label {
                            id: name
                            anchors.centerIn: parent
                            text: modelData
                            font.pointSize: dialogs.theme.font.pointSize * sc
                            color: chosen ? palette.highlightedText : dialogs.theme.ink
                        }
                        MouseArea {
                            anchors.fill: parent
                            cursorShape: Qt.PointingHandCursor
                            onClicked: dialogs.theme.app.pick("category", index)
                        }
                    }
                }
            }
            Rectangle {
                Layout.fillWidth: true
                Layout.topMargin: 4
                implicitHeight: dialogs.theme.rowHeight + 6
                color: palette.base
                border.color: palette.highlight
                Label {
                    anchors.verticalCenter: parent.verticalCenter
                    x: 6
                    text: dialogs.view.recording
                          ? "Press the new shortcut for " + dialogs.view.recording
                          : "> " + dialogs.view.filter + "_"
                    color: dialogs.view.recording ? dialogs.theme.accent : palette.text
                    font: dialogs.theme.fixedFont
                }
            }
            Item {
                id: rowsArea
                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.minimumHeight: 3 * dialogs.theme.rowHeight * sc
                Layout.preferredHeight: 16 * dialogs.theme.rowHeight
                implicitWidth: 600
            ListView {
                id: rows
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.top: parent.top
                // Whole rows only.
                height: Math.floor(parent.height / (dialogs.theme.rowHeight * sc)) * dialogs.theme.rowHeight * sc
                interactive: false
                clip: true
                model: dialogs.view.rows
                currentIndex: dialogs.view.item
                onCurrentIndexChanged: positionViewAtIndex(currentIndex, ListView.Contain)
                onCountChanged: positionViewAtIndex(currentIndex, ListView.Contain)
                delegate: Rectangle {
                    readonly property bool current: index === dialogs.view.item
                    width: ListView.view.width
                    height: dialogs.theme.rowHeight * sc
                    radius: 2
                    color: current ? palette.highlight : "transparent"
                    RowLayout {
                        anchors.fill: parent
                        anchors.leftMargin: 6
                        anchors.rightMargin: 6
                        spacing: 16
                        // Narrow first column: the symbol of a plugin command.
                        Label {
                            Layout.preferredWidth: commandMetrics.advanceWidth("W") * sc
                            Layout.rightMargin: -8
                            horizontalAlignment: Text.AlignHCenter
                            text: modelData.mark
                            font.family: dialogs.theme.fixedFont.family
                            font.preferShaping: false
                            font.pointSize: dialogs.theme.fixedFont.pointSize * sc
                            color: current ? palette.highlightedText : dialogs.theme.dim
                        }
                        Label {
                            Layout.fillWidth: true
                            elide: Text.ElideRight
                            text: modelData.name
                            font.pointSize: dialogs.theme.font.pointSize * sc
                            color: current ? palette.highlightedText : dialogs.theme.ink
                        }
                        Label {
                            Layout.preferredWidth: commandsBox.keysWidth
                            Layout.maximumWidth: rows.width * 0.3
                            horizontalAlignment: Text.AlignRight
                            elide: Text.ElideRight
                            text: modelData.keys
                            font.family: dialogs.theme.fixedFont.family
                            font.preferShaping: false
                            font.pointSize: dialogs.theme.fixedFont.pointSize * sc
                            color: current ? palette.highlightedText : dialogs.theme.dim
                        }
                        Label {
                            Layout.preferredWidth: commandsBox.fkeyWidth
                            Layout.maximumWidth: rows.width * 0.4
                            elide: Text.ElideRight
                            text: modelData.fkey
                            font.family: dialogs.theme.fixedFont.family
                            font.preferShaping: false
                            font.pointSize: dialogs.theme.fixedFont.pointSize * sc
                            color: current ? palette.highlightedText : dialogs.theme.dim
                        }
                    }
                    MouseArea {
                        anchors.fill: parent
                        onClicked: dialogs.theme.app.pick("command", index)
                    }
                }
            }
            }
            // F1: what the highlighted command does. Its room is always
            // reserved, so showing or hiding it does not move the window.
            Label {
                Layout.fillWidth: true
                Layout.topMargin: 4
                Layout.preferredHeight: dialogs.view.help === "" ? dialogs.theme.rowHeight
                    : Math.min(contentHeight, 3 * dialogs.theme.rowHeight)
                verticalAlignment: Text.AlignTop
                clip: true
                text: dialogs.view.rows.length === 0 ? "Nothing matches" : dialogs.view.help
                wrapMode: Text.Wrap
                color: dialogs.view.rows.length === 0 ? dialogs.theme.dim : dialogs.theme.headingColor
            }
        }
    }

    Component {
        id: input
        Box {
            id: inputBox
            title: dialogs.view.title
            hint: overflows ? dialogs.view.scroll_hint : dialogs.view.hint
            Label {
                text: dialogs.view.prompt
                Layout.fillWidth: true
                wrapMode: Text.Wrap
            }
            // The answer; a longer one scrolls with the cursor (the whole
            // answer of a place is written under the field).
            Rectangle {
                id: fieldBox
                Layout.fillWidth: true
                implicitHeight: dialogs.theme.rowHeight + 6
                color: palette.base
                border.color: palette.highlight
                clip: true
                // How far the text moves left so that the cursor stays in.
                readonly property real shift: Math.min(0, width - 14 - beforeCursor.advanceWidth)
                Rectangle {
                    // The selected characters.
                    readonly property var span: dialogs.view.selection
                    visible: span[1] > span[0]
                    x: 4 + fieldBox.shift + dialogs.theme.textCells(dialogs.view.text, 0, span[0]) * cellWidth.advanceWidth
                    anchors.verticalCenter: parent.verticalCenter
                    width: dialogs.theme.textCells(dialogs.view.text, span[0], span[1]) * cellWidth.advanceWidth
                    height: dialogs.theme.rowHeight
                    color: palette.highlight
                    opacity: 0.55
                }
                Text {
                    id: field
                    anchors.verticalCenter: parent.verticalCenter
                    x: 4 + fieldBox.shift
                    text: dialogs.view.text
                    font: dialogs.theme.fixedFont
                    color: palette.text
                    textFormat: Text.PlainText
                }
                TextMetrics {
                    id: beforeCursor
                    font: dialogs.theme.fixedFont
                    text: Array.from(dialogs.view.text).slice(0, dialogs.view.cursor).join("")
                }
                Rectangle {
                    x: 4 + fieldBox.shift + beforeCursor.advanceWidth
                    anchors.verticalCenter: parent.verticalCenter
                    width: 2
                    height: dialogs.theme.rowHeight
                    color: palette.text
                }
                // A click puts the cursor at the nearest character; dragging
                // selects, a double click selects the word.
                MouseArea {
                    anchors.fill: parent
                    function column(mouse) {
                        return Math.max(0, Math.round((mouse.x - 4 - fieldBox.shift) / cellWidth.advanceWidth))
                    }
                    onPressed: (mouse) => dialogs.theme.app.input_click(column(mouse))
                    onPositionChanged: (mouse) => dialogs.theme.app.input_drag(column(mouse))
                    onDoubleClicked: (mouse) => dialogs.theme.app.input_word(column(mouse))
                }
                TextMetrics { id: cellWidth; font: dialogs.theme.fixedFont; text: "M" }
            }
            // The whole place, wrapped, with room for three rows.
            Item {
                visible: dialogs.view.is_path
                Layout.fillWidth: true
                Layout.preferredHeight: visible ? 3 * dialogs.theme.rowHeight : 0
                clip: true
                Label {
                    anchors.left: parent.left
                    anchors.right: parent.right
                    text: dialogs.view.text
                    wrapMode: Text.WrapAnywhere
                    textFormat: Text.PlainText
                    font: dialogs.theme.fixedFont
                    color: dialogs.theme.dim
                }
            }
            // Under the field: examples, what was understood, the new names.
            // The room is kept whatever is written, so the window stays put.
            Flickable {
                id: previewScroll
                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.minimumHeight: 2 * dialogs.theme.rowHeight
                Layout.preferredHeight: Math.max(dialogs.view.preview_rows * dialogs.theme.rowHeight,
                                                 previewLines.implicitHeight)
                contentWidth: width
                contentHeight: previewLines.implicitHeight
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                // The bar stays in sight while there is more to read.
                ScrollBar.vertical: ScrollBar {
                    policy: ScrollBar.AlwaysOn
                    visible: size < 0.999
                }
                KeyScroll { target: previewScroll; box: inputBox }
                ColumnLayout {
                    id: previewLines
                    width: previewScroll.width
                    spacing: 0
                    Lines { model: dialogs.view.preview; room: previewScroll.width }
                }
            }
        }
    }

    // A form: rows of controls (text, option, checkbox, password, read-only
    // line, multi-line text), the focused one marked, errors in red.
    Component {
        id: form
        Box {
            id: formBox
            title: dialogs.view.title
            hint: dialogs.view.hint
            hintVariants: dialogs.view.hint_variants
            // Every tab has the height of the tallest, so the window keeps its size.
            minContent: dialogs.view.tab_lines > 0
                ? (dialogs.view.tab_lines + 1) * dialogs.theme.dialogRowHeight
                  + (dialogs.view.tab_rows + 1) * 8 : 0
            // The labels at the start of the rows share one column, so the
            // fields start at the same place.
            FontMetrics { id: labelMetrics; font: formBox.theme.font }
            readonly property real labelColumn: {
                var widest = 0 * labelMetrics.height, rows = dialogs.view.rows
                for (var i = 0; i < rows.length; i++) {
                    var first = rows[i].length > 0 ? rows[i][0] : null
                    if (first && first.kind !== "check" && first.label !== "")
                        widest = Math.max(widest, labelMetrics.advanceWidth(first.label))
                }
                return Math.ceil(widest)
            }
            Flow {
                visible: dialogs.view.tabs.length > 0
                Layout.fillWidth: true
                // The bar keeps its place and size: nothing in the form pushes or squeezes it.
                Layout.fillHeight: false
                Layout.alignment: Qt.AlignTop
                Layout.minimumHeight: implicitHeight
                Layout.preferredHeight: implicitHeight
                spacing: 6
                Repeater {
                    model: dialogs.view.tabs
                    delegate: Rectangle {
                        readonly property bool chosen: index === dialogs.view.tab
                        // The tab bar has the focus: the shown tab is filled; otherwise
                        // it is only outlined.
                        readonly property bool filled: chosen && !dialogs.view.tab_dim
                        implicitWidth: tabName.implicitWidth + 20
                        implicitHeight: tabName.implicitHeight + 8
                        radius: 3
                        color: filled ? palette.highlight : "transparent"
                        border.width: chosen ? 2 : 1
                        border.color: chosen ? palette.highlight : dialogs.theme.lineColor
                        Label {
                            id: tabName
                            anchors.centerIn: parent
                            text: modelData
                            color: filled ? palette.highlightedText : dialogs.theme.ink
                            font.bold: chosen
                        }
                        MouseArea {
                            anchors.fill: parent
                            onClicked: dialogs.theme.app.form_tab(index)
                        }
                    }
                }
            }
            // The rows and their controls are counted, not listed: every change of
            // the screen brings new objects, and a model of objects would
            // make the Repeater build every control again, in the middle of
            // a mouse press (so dragging over a text found nothing under it).
            Repeater {
                model: dialogs.view.rows.length
                delegate: ColumnLayout {
                    id: rowItem
                    readonly property var cells: dialogs.view.rows[index] || []
                    Layout.fillWidth: true
                    // A row is as tall as its controls: a layout inside a layout would
                    // fill the height by default, and the rows would spread out.
                    Layout.fillHeight: false
                    Layout.alignment: Qt.AlignTop
                    Layout.minimumHeight: implicitHeight
                    spacing: 2
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 16
                        Repeater {
                            model: rowItem.cells.length
                            delegate: RowLayout {
                                readonly property var ctl: rowItem.cells[index] || ({})
                                readonly property bool stretchy: ctl.width === 0 && (ctl.kind === "text"
                                    || ctl.kind === "password" || ctl.kind === "multi" || ctl.kind === "readonly"
                                    || ctl.kind === "code")
                                Layout.fillWidth: stretchy
                                spacing: 6
                                Label {
                                    visible: ctl.kind !== "check" && ctl.label !== ""
                                    text: ctl.label
                                    color: dialogs.theme.ink
                                    // The first label of a row fills the shared column.
                                    Layout.preferredWidth: index === 0 ? formBox.labelColumn : implicitWidth
                                }
                                // Checkbox.
                                Rectangle {
                                    visible: ctl.kind === "check"
                                    implicitWidth: box.implicitWidth + 12
                                    implicitHeight: box.implicitHeight + 6
                                    radius: 3
                                    color: ctl.focused ? palette.highlight : "transparent"
                                    Label {
                                        id: box
                                        anchors.centerIn: parent
                                        text: (ctl.checked ? "\u2611 " : "\u2610 ") + ctl.label
                                        color: ctl.focused ? palette.highlightedText : dialogs.theme.ink
                                    }
                                    MouseArea {
                                        anchors.fill: parent
                                        onClicked: dialogs.theme.app.form_click(ctl.id, 0, 0)
                                    }
                                }
                                // Option: Left and Right change it.
                                Rectangle {
                                    visible: ctl.kind === "option"
                                    implicitWidth: choice.implicitWidth + 16
                                    implicitHeight: choice.implicitHeight + 6
                                    radius: 3
                                    color: ctl.focused ? palette.highlight : "transparent"
                                    border.color: dialogs.theme.lineColor
                                    Label {
                                        id: choice
                                        anchors.centerIn: parent
                                        text: "\u25C2 " + ctl.text + " \u25B8"
                                        color: ctl.focused ? palette.highlightedText : dialogs.theme.ink
                                    }
                                    // The left end goes back, the rest forward.
                                    MouseArea {
                                        anchors.fill: parent
                                        onClicked: (mouse) => dialogs.theme.app.form_step(ctl.id, mouse.x < 24)
                                    }
                                }
                                // Source code: the text window inside the form.
                                TextWindowView {
                                    visible: ctl.kind === "code"
                                    embedded: true
                                    view: ctl.code
                                    Layout.fillWidth: true
                                    Layout.preferredHeight: ctl.code
                                        ? (ctl.code.lines.length + 2) * dialogs.theme.dialogRowHeight + 12 : 0
                                }
                                // Text, password and multi-line fields.
                                Rectangle {
                                    // Named for the self test, which points the mouse at it.
                                    objectName: "field-" + (ctl.id || "")
                                    visible: ctl.kind === "text" || ctl.kind === "password" || ctl.kind === "multi"
                                    Layout.fillWidth: ctl.width === 0
                                    Layout.preferredWidth: ctl.width > 0 ? (ctl.width + 1) * dialogs.theme.dialogRowHeight * 0.6 : -1
                                    implicitHeight: (ctl.kind === "multi" ? (ctl.wrap ? 3 : 6) : 1) * dialogs.theme.dialogRowHeight + 6
                                    color: palette.base
                                    border.color: ctl.error !== "" ? "#d04040"
                                                 : ctl.focused ? palette.highlight : dialogs.theme.lineColor
                                    clip: true
                                    Text {
                                        // The dim example of an empty field.
                                        visible: ctl.text === "" && ctl.placeholder !== ""
                                        x: 4
                                        y: 3
                                        text: ctl.placeholder
                                        font: dialogs.theme.dialogFont
                                        color: Qt.rgba(palette.text.r, palette.text.g, palette.text.b, 0.5)
                                        width: parent.width - 8
                                        elide: Text.ElideRight
                                    }
                                    Text {
                                        id: fieldText
                                        x: 4
                                        y: 3
                                        text: ctl.text
                                        font: dialogs.theme.dialogFont
                                        // An address is red until it is valid, then blue.
                                        color: ctl.validity === false ? "#d04040"
                                             : ctl.validity === true ? "#3b82f6" : palette.text
                                        textFormat: Text.PlainText
                                        width: ctl.wrap ? parent.width - 8 : implicitWidth
                                        wrapMode: ctl.wrap ? Text.WrapAnywhere : Text.NoWrap
                                    }
                                    // Where the cursor and a click fall in a wrapping text: the
                                    // same text laid out by an editor that is never shown.
                                    TextEdit {
                                        id: ghost
                                        // Laid out only when shown: a hidden editor never
                                        // updates its cursor rectangle or its positions.
                                        visible: ctl.wrap
                                        opacity: 0
                                        enabled: false
                                        x: 4
                                        y: 3
                                        width: parent.width - 8
                                        text: ctl.text
                                        font: dialogs.theme.dialogFont
                                        textFormat: TextEdit.PlainText
                                        wrapMode: TextEdit.WrapAnywhere
                                        // The cursor in this editor's own units. Set by hand, not bound: a binding
                                        // ran before the text arrived and clamped the cursor to 0.
                                        readonly property int want: Array.from(ctl.text).slice(0, ctl.cursor).join("").length
                                        onWantChanged: cursorPosition = want
                                        onTextChanged: cursorPosition = want
                                        Component.onCompleted: cursorPosition = want
                                    }
                                    // The same layout again, shown only to paint the selection
                                    // of a wrapping text (its own cursor is never used).
                                    TextEdit {
                                        id: marker
                                        visible: ctl.wrap
                                        enabled: false
                                        color: "transparent"
                                        selectedTextColor: "transparent"
                                        selectionColor: Qt.rgba(palette.highlight.r, palette.highlight.g, palette.highlight.b, 0.55)
                                        persistentSelection: true
                                        x: 4
                                        y: 3
                                        width: parent.width - 8
                                        text: ctl.text
                                        font: dialogs.theme.dialogFont
                                        textFormat: TextEdit.PlainText
                                        wrapMode: TextEdit.WrapAnywhere
                                        function mark() {
                                            var chars = Array.from(ctl.text)
                                            if (ctl.selection[1] > ctl.selection[0])
                                                select(chars.slice(0, ctl.selection[0]).join("").length,
                                                       chars.slice(0, ctl.selection[1]).join("").length)
                                            else
                                                deselect()
                                        }
                                        // Marks again whenever the control changes.
                                        readonly property int marked: {
                                            var touch = ctl.selection[0] + ctl.selection[1] + ctl.text.length
                                            mark()
                                            return touch
                                        }
                                    }
                                    TextMetrics { id: fieldCell; font: dialogs.theme.dialogFont; text: "M" }
                                    // The selected characters, row by row.
                                    Repeater {
                                        model: !ctl.wrap && ctl.selection[1] > ctl.selection[0] ? ctl.text.split("\n") : []
                                        delegate: Rectangle {
                                            readonly property var span: dialogs.theme.rowSelection(
                                                ctl.text, index, ctl.selection[0], ctl.selection[1])
                                            visible: span[1] > span[0]
                                            x: 4 + span[0] * fieldCell.advanceWidth
                                            y: 3 + index * dialogs.theme.dialogRowHeight
                                            width: (span[1] - span[0]) * fieldCell.advanceWidth
                                            height: dialogs.theme.dialogRowHeight
                                            color: palette.highlight
                                            opacity: 0.55
                                        }
                                    }
                                    // A press puts the cursor there, dragging selects, a
                                    // double click selects the word.
                                    MouseArea {
                                        anchors.fill: parent
                                        // The row and column of the text under the pointer;
                                        // a wrapping text asks the layout, which cuts it.
                                        function spot(mouse) {
                                            if (ctl.wrap) {
                                                var at = ghost.positionAt(mouse.x - 4, mouse.y - 3)
                                                var head = ctl.text.substring(0, at)
                                                var cut = head.lastIndexOf("\n")
                                                return [head.split("\n").length - 1,
                                                        Array.from(head.substring(cut + 1)).length]
                                            }
                                            return [Math.max(0, Math.floor((mouse.y - 3) / dialogs.theme.dialogRowHeight)),
                                                    Math.max(0, Math.round((mouse.x - 4) / fieldCell.advanceWidth))]
                                        }
                                        onPressed: (mouse) => { var w = spot(mouse); dialogs.theme.app.form_click(ctl.id, w[0], w[1]) }
                                        onPositionChanged: (mouse) => { var w = spot(mouse); dialogs.theme.app.form_drag(ctl.id, w[0], w[1]) }
                                        onDoubleClicked: (mouse) => { var w = spot(mouse); dialogs.theme.app.form_word(ctl.id, w[0], w[1]) }
                                    }
                                    TextMetrics {
                                        id: upToCursor
                                        font: dialogs.theme.dialogFont
                                        text: {
                                            var before = Array.from(ctl.text).slice(0, ctl.cursor).join("")
                                            return before.substring(before.lastIndexOf("\n") + 1)
                                        }
                                    }
                                    Rectangle {
                                        visible: ctl.focused
                                        x: ctl.wrap ? 4 + ghost.cursorRectangle.x : 4 + upToCursor.advanceWidth
                                        y: ctl.wrap ? 3 + ghost.cursorRectangle.y
                                           : 3 + (Array.from(ctl.text).slice(0, ctl.cursor).join("").split("\n").length - 1)
                                               * dialogs.theme.dialogRowHeight
                                        width: 2
                                        height: dialogs.theme.dialogRowHeight
                                        color: palette.text
                                    }
                                }
                                // Read-only line.
                                Label {
                                    visible: ctl.kind === "readonly"
                                    Layout.fillWidth: true
                                    text: ctl.text
                                    // The line that fits what is typed stands out.
                                    color: ctl.marked ? palette.text : dialogs.theme.dim
                                    font.bold: ctl.marked
                                }
                            }
                        }
                    }
                    // Rows of a list (a preview): the one under the cursor
                    // marked, dim rows unchanged or left out, red ones wrong.
                    Repeater {
                        model: rowItem.cells.length
                        delegate: ColumnLayout {
                            readonly property var ctl: rowItem.cells[index] || ({})
                            visible: ctl.kind === "list"
                            Layout.fillWidth: true
                            spacing: 0
                            Label {
                                visible: ctl.more_above > 0
                                text: "\u2026 " + ctl.more_above + " above"
                                color: dialogs.theme.dim
                            }
                            Repeater {
                                model: ctl.kind === "list" ? ctl.lines.length : 0
                                delegate: Rectangle {
                                    readonly property var line: ctl.lines[index] || ({})
                                    Layout.fillWidth: true
                                    implicitHeight: lineText.implicitHeight + 2
                                    color: line.selected ? palette.highlight : "transparent"
                                    MouseArea {
                                        anchors.fill: parent
                                        onClicked: dialogs.theme.app.form_row(ctl.id, ctl.more_above + index, false)
                                        onDoubleClicked: dialogs.theme.app.form_row(ctl.id, ctl.more_above + index, true)
                                    }
                                    Text {
                                        id: lineText
                                        x: 4
                                        text: line.text
                                        font: dialogs.theme.fixedFont
                                        textFormat: Text.PlainText
                                        elide: Text.ElideRight
                                        width: parent.width - 8
                                        color: line.selected ? palette.highlightedText
                                               : line.tone === "dim" ? dialogs.theme.dim
                                               : line.tone === "bad" ? "#d04040" : palette.text
                                    }
                                }
                            }
                            Label {
                                visible: ctl.more_below > 0
                                text: "\u2026 " + ctl.more_below + " below"
                                color: dialogs.theme.dim
                            }
                        }
                    }
                    Repeater {
                        model: rowItem.cells.length
                        delegate: Label {
                            readonly property var cell: rowItem.cells[index] || ({})
                            visible: (cell.error || "") !== ""
                            text: "! " + (cell.error || "")
                            color: "#d04040"
                        }
                    }
                }
            }
            // What is left over (a tab shorter than the tallest) stays empty below
            // the rows, so the rows never spread out.
            Item { Layout.fillHeight: true }
        }
    }

    Component {
        id: confirm
        Box {
            id: confirmBox
            title: dialogs.view.title
            hint: overflows ? dialogs.view.scroll_hint : dialogs.view.hint
            // Text taller than the dialog scrolls (wheel), from its top.
            Flickable {
                id: confirmScroll
                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.preferredHeight: confirmLines.implicitHeight
                contentWidth: width
                contentHeight: confirmLines.implicitHeight
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                // The bar stays in sight while there is more to read.
                ScrollBar.vertical: ScrollBar {
                    policy: ScrollBar.AlwaysOn
                    visible: size < 0.999
                }
                KeyScroll { target: confirmScroll; box: confirmBox }
                ColumnLayout {
                    id: confirmLines
                    width: confirmScroll.width
                    Lines { model: dialogs.view.lines; room: confirmScroll.width }
                }
            }
        }
    }

    Component {
        id: choose
        Box {
            id: chooseBox
            title: dialogs.view.title
            hint: dialogs.view.footer
            FontMetrics { id: chooseMetrics; font: dialogs.theme.fixedFont }
            // Tables (disks, drives, disk usage) get the width they need, up
            // to the window, so their columns are not cut.
            readonly property real wanted: {
                var widest = 0, items = dialogs.view.items
                widest += 0 * chooseMetrics.height
                for (var i = 0; i < items.length; i++)
                    widest = Math.max(widest, chooseMetrics.advanceWidth(
                        typeof items[i] === "string" ? items[i] : items[i].text))
                return widest + 48
            }
            width: Math.min(maxWidth, Math.max(theme.width * 0.6, 560, wanted))
            CursorList {
                fixed: true
                keepsSize: dialogs.view.keeps_size
                wraps: dialogs.view.wrap
                marks: dialogs.view.marks || []
                cursor: dialogs.view.cursor
                model: dialogs.view.items
            }
        }
    }

    Component {
        id: message
        Box {
            id: messageBox
            title: dialogs.view.title
            hint: overflows ? dialogs.view.scroll_hint : dialogs.view.hint
            // A log (the steps of an install, a connection test) keeps one
            // size while lines are added, and shows its end.
            readonly property bool log: dialogs.view.busy
            fixedHeight: log ? dialogs.height * 0.7 : 0
            // Output of a program gets the width its lines need, up to the
            // window.
            FontMetrics { id: outputMetrics; font: dialogs.theme.dialogFont }
            readonly property real wanted: {
                var widest = 0 * outputMetrics.height, list = dialogs.view.lines
                if (!dialogs.view.fixed)
                    return 0
                for (var i = 0; i < list.length; i++)
                    widest = Math.max(widest, outputMetrics.advanceWidth(list[i]))
                return widest + 40
            }
            // A help window is laid out by the common help format: paragraphs
            // of a readable width and a table of key caps.
            readonly property bool helpMode: !log && dialogs.view.help.length > 0
            FontMetrics { id: capMetrics; font: dialogs.theme.dialogFont }
            readonly property real readable: capMetrics.averageCharacterWidth * 78
            readonly property real capPad: 12
            readonly property real capGap: 4
            width: helpMode ? Math.min(maxWidth, Math.max(520, Math.min(theme.width * 0.7, readable + 80)))
                            : Math.min(maxWidth, Math.max(theme.width * 0.6, 560, wanted))
            // The parts of a key as separate caps (Ctrl+S: Ctrl, S), or
            // nothing when the text is a name (a field of a form), which is
            // shown in bold.
            function capParts(key) {
                var words = ["Esc", "Enter", "Tab", "Space", "Delete", "Del", "Home", "End", "Up",
                             "Down", "Left", "Right", "PgUp", "PgDn", "Ctrl", "Shift", "Alt",
                             "Backspace", "Insert", "Click", "Wheel"]
                // Caps at even places, separators (+ / ,) between them.
                var parts = key.split(/([+,\/])\s*(?=.)/)
                for (var j = 0; j < parts.length; j += 2) {
                    var part = parts[j]
                    if (!(words.indexOf(part) >= 0 || /^F\d{1,2}$/.test(part)
                          || Array.from(part).length === 1))
                        return []
                }
                return parts
            }
            function capsWidth(key) {
                var parts = capParts(key)
                if (parts.length === 0)
                    return capMetrics.advanceWidth(key)
                var w = 0
                for (var i = 0; i < parts.length; i++)
                    w += i % 2 === 0 ? capMetrics.advanceWidth(parts[i]) + capPad + capGap
                                     : capMetrics.advanceWidth(parts[i]) + capGap
                return w
            }
            // The key column of a table: as wide as its widest key, but
            // never more than 40% of the page.
            function keyColumn(rows) {
                var w = 0
                for (var i = 0; i < rows.length; i++)
                    w = Math.max(w, capsWidth(rows[i][0]))
                return Math.min(Math.ceil(w), (width - 48) * 0.4)
            }
            // About: the logo above the text.
            Image {
                visible: !!dialogs.view.logo_url && dialogs.height >= 600
                Layout.alignment: Qt.AlignHCenter
                // Smaller in a short window, so the text keeps its room.
                readonly property real size: Math.min(128, dialogs.height * 0.16)
                Layout.preferredWidth: visible ? size : 0
                Layout.preferredHeight: visible ? size : 0
                source: dialogs.view.logo_url
                        ? (dialogs.theme.dark ? dialogs.view.logo_url : dialogs.view.logo_url_light)
                        : ""
                fillMode: Image.PreserveAspectFit
                smooth: true
                mipmap: true
            }
            // The text scrolls (wheel) when it is taller than the window.
            Flickable {
                id: messageScroll
                visible: !messageBox.log
                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.preferredHeight: messageLines.implicitHeight
                contentWidth: width
                contentHeight: messageLines.implicitHeight
                // A finished log (install, tests) is read from its result.
                readonly property bool isLog: dialogs.view.lines.length > 0
                    && dialogs.view.lines[0].charAt(0) === "["
                onContentHeightChanged: if (isLog) contentY = Math.max(0, contentHeight - height)
                onHeightChanged: if (isLog) contentY = Math.max(0, contentHeight - height)
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                // The bar stays in sight while there is more to read.
                ScrollBar.vertical: ScrollBar {
                    policy: ScrollBar.AlwaysOn
                    visible: size < 0.999
                }
                KeyScroll {
                    target: messageScroll
                    active: !messageScroll.isLog
                    box: messageBox
                }
                ColumnLayout {
                    id: messageLines
                    width: messageScroll.width
                    Lines {
                        model: messageBox.log || messageBox.helpMode ? [] : dialogs.view.lines
                        fixed: !!dialogs.view.fixed
                        room: messageScroll.width
                    }
                    Repeater {
                        model: messageBox.helpMode ? dialogs.view.help : []
                        delegate: ColumnLayout {
                            id: block
                            readonly property real keyWidth: modelData.kind === "keys"
                                ? messageBox.keyColumn(modelData.rows) : 0
                            Layout.fillWidth: true
                            Layout.topMargin: index > 0 ? 4 : 0
                            Layout.rightMargin: 14
                            spacing: 6
                            // A blank line of the text: some room.
                            Item {
                                visible: modelData.kind === "gap"
                                Layout.preferredHeight: visible ? 10 : 0
                            }
                            Label {
                                visible: modelData.kind === "text"
                                Layout.fillWidth: true
                                Layout.maximumWidth: messageBox.readable
                                text: modelData.kind === "text" ? modelData.text : ""
                                wrapMode: Text.Wrap
                                textFormat: Text.PlainText
                                font: dialogs.theme.dialogFont
                            }
                            Rectangle {
                                visible: modelData.kind === "rule"
                                Layout.fillWidth: true
                                height: 1
                                color: dialogs.theme.dim
                                opacity: 0.5
                            }
                            Repeater {
                                model: modelData.kind === "keys" ? modelData.rows : []
                                delegate: RowLayout {
                                    id: keyRow
                                    readonly property var caps: messageBox.capParts(modelData[0])
                                    Layout.fillWidth: true
                                    Layout.maximumWidth: messageBox.readable
                                    spacing: 16
                                    Item {
                                        Layout.alignment: Qt.AlignTop
                                        Layout.preferredWidth: block.keyWidth
                                        implicitHeight: capsRow.height
                                        Row {
                                            id: capsRow
                                            spacing: messageBox.capGap
                                            Repeater {
                                                model: keyRow.caps
                                                delegate: Item {
                                                    readonly property bool sep: index % 2 === 1
                                                    width: sep ? sepText.implicitWidth : capBox.width
                                                    height: sep ? sepText.implicitHeight : capBox.height
                                                    Label {
                                                        id: sepText
                                                        visible: parent.sep
                                                        text: modelData
                                                        font: dialogs.theme.dialogFont
                                                        textFormat: Text.PlainText
                                                        color: dialogs.theme.dim
                                                    }
                                                    Rectangle {
                                                        id: capBox
                                                        visible: !parent.sep
                                                        width: capText.implicitWidth + messageBox.capPad
                                                        height: capText.implicitHeight + 4
                                                        radius: 4
                                                        color: Qt.rgba(dialogs.theme.ink.r, dialogs.theme.ink.g,
                                                                       dialogs.theme.ink.b, 0.08)
                                                        border.color: Qt.rgba(dialogs.theme.ink.r, dialogs.theme.ink.g,
                                                                              dialogs.theme.ink.b, 0.35)
                                                        Label {
                                                            id: capText
                                                            anchors.centerIn: parent
                                                            text: parent.visible ? modelData : ""
                                                            font: dialogs.theme.dialogFont
                                                            textFormat: Text.PlainText
                                                        }
                                                    }
                                                }
                                            }
                                            Label {
                                                visible: keyRow.caps.length === 0
                                                text: modelData[0]
                                                font.family: dialogs.theme.dialogFont.family
                                                font.pointSize: dialogs.theme.dialogFont.pointSize
                                                font.bold: true
                                                textFormat: Text.PlainText
                                                color: dialogs.theme.headingColor
                                            }
                                        }
                                    }
                                    Label {
                                        Layout.fillWidth: true
                                        Layout.alignment: Qt.AlignTop
                                        text: modelData[1]
                                        wrapMode: Text.Wrap
                                        textFormat: Text.PlainText
                                        font: dialogs.theme.dialogFont
                                    }
                                }
                            }
                        }
                    }
                }
            }
            ListView {
                id: logLines
                visible: messageBox.log
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                interactive: false
                model: messageBox.log ? dialogs.view.lines : []
                onCountChanged: positionViewAtEnd()
                delegate: Label {
                    width: ListView.view.width
                    text: modelData
                    wrapMode: Text.WrapAnywhere
                    textFormat: Text.PlainText
                    font: dialogs.theme.dialogFont
                    color: modelData.indexOf("Failed") >= 0 || modelData.indexOf("! ") >= 0
                           || modelData.indexOf("✗") === 0 ? dialogs.theme.errorColor
                           : modelData.indexOf("✓") === 0 ? dialogs.theme.codeColor
                           : dialogs.theme.ink
                }
            }
        }
    }

    Component {
        id: viewer
        Rectangle {
            width: dialogs.width
            height: dialogs.height
            color: palette.base
            ViewerView {
                anchors.fill: parent
                anchors.margins: 8
                view: dialogs.view
            }
        }
    }

    Component {
        id: textWindow
        Rectangle {
            width: dialogs.width
            height: dialogs.height
            color: palette.base
            TextWindowView {
                anchors.fill: parent
                anchors.margins: 8
                view: dialogs.view
            }
        }
    }

    Component {
        id: jobs
        Box {
            title: "Transfer queue"
            hint: dialogs.view.hint
            fixedHeight: dialogs.height * 0.8
            width: Math.min(dialogs.theme.width * 0.9, 1000)
            Label {
                visible: dialogs.view.rows.length === 0
                text: "No transfers"
                color: dialogs.theme.dim
            }
            // Newest first. Each transfer takes a few rows: the job, then
            // where from and to, then how the data travels; long text wraps.
            ListView {
                id: jobRows
                Layout.fillWidth: true
                Layout.fillHeight: true
                interactive: false
                clip: true
                model: dialogs.view.rows
                onCurrentIndexChanged: positionViewAtIndex(currentIndex, ListView.Contain)
                currentIndex: dialogs.view.cursor
                delegate: Rectangle {
                    readonly property bool current: index === dialogs.view.cursor
                    readonly property color ink: current ? palette.highlightedText
                        : modelData.state === "failed" ? dialogs.theme.errorColor
                        : dialogs.theme.ink
                    width: ListView.view.width
                    height: jobText.implicitHeight + jobDetail.implicitHeight + 8
                    color: current ? palette.highlight : "transparent"
                    radius: 2
                    MouseArea {
                        anchors.fill: parent
                        onClicked: dialogs.theme.app.pick("job", index)
                        onDoubleClicked: dialogs.theme.app.pick("job_open", index)
                    }
                    Label {
                        id: jobText
                        x: 6
                        y: 2
                        width: parent.width - 12
                        text: modelData.text
                        font: dialogs.theme.fixedFont
                        wrapMode: Text.WrapAnywhere
                        color: ink
                    }
                    Label {
                        id: jobDetail
                        x: 6
                        anchors.top: jobText.bottom
                        width: parent.width - 12
                        text: modelData.detail
                        wrapMode: Text.WrapAnywhere
                        color: current ? palette.highlightedText : dialogs.theme.dim
                    }
                }
            }
        }
    }

    // Ctrl+,: options and shortcuts, changed in place. A dot marks values
    // that differ from the built-in ones.
    Component {
        id: settings
        Box {
            title: "Settings    " + dialogs.view.percent + "%"
            hint: dialogs.view.hint
            hintColor: dialogs.view.recording ? dialogs.theme.accent : Qt.rgba(dialogs.theme.ink.r, dialogs.theme.ink.g, dialogs.theme.ink.b, 0.85)
            width: Math.min(dialogs.theme.width * 0.9, 1000)
            Repeater {
                model: dialogs.view.rows
                delegate: Rectangle {
                    Layout.fillWidth: true
                    implicitHeight: dialogs.theme.rowHeight * dialogs.theme.settingsScale
                    readonly property bool current: index === dialogs.view.cursor
                    readonly property bool header: modelData.kind === "header"
                    color: current ? palette.highlight : "transparent"
                    radius: 2
                    MouseArea {
                        anchors.fill: parent
                        enabled: !header
                        onClicked: dialogs.theme.app.pick("setting", dialogs.view.first + index)
                        onDoubleClicked: dialogs.theme.app.pick("setting_open", dialogs.view.first + index)
                    }
                    RowLayout {
                        anchors.fill: parent
                        anchors.leftMargin: header ? 0 : 12
                        anchors.rightMargin: 6
                        spacing: 12
                        Label {
                            Layout.fillWidth: true
                            elide: Text.ElideRight
                            text: modelData.label
                            font.pointSize: dialogs.theme.font.pointSize * dialogs.theme.settingsScale
                            font.bold: header
                            color: current ? palette.highlightedText
                                 : header ? dialogs.theme.headingColor
                                 : modelData.kind === "command" ? dialogs.theme.linkColor
                                 : dialogs.theme.ink
                        }
                        Label {
                            visible: !header && modelData.kind !== "command"
                                     && (modelData.value !== "" || modelData.changed)
                            Layout.preferredWidth: parent.width * 0.38
                            elide: Text.ElideRight
                            text: (modelData.changed ? "• " : "") + modelData.value
                            font.family: dialogs.theme.fixedFont.family
                            font.pointSize: dialogs.theme.fixedFont.pointSize * dialogs.theme.settingsScale
                            color: current ? palette.highlightedText
                                 : modelData.changed ? dialogs.theme.selectedText
                                 : modelData.value === "none" ? dialogs.theme.dim
                                 : dialogs.theme.ink
                        }
                    }
                }
            }
            // The short help of the highlighted option; F1 opens the rest.
            Label {
                Layout.fillWidth: true
                elide: Text.ElideRight
                text: dialogs.view.help
                color: dialogs.theme.dim
                font.pointSize: dialogs.theme.font.pointSize * dialogs.theme.settingsScale
            }
        }
    }

    // A copy conflict waits for an answer before anything else. The paths
    // wrap, so the whole of them can be read.
    Box {
        anchors.centerIn: parent
        visible: dialogs.conflict !== null
        title: "File exists"
        hint: dialogs.conflict ? dialogs.conflict.hint : ""
        Label {
            Layout.fillWidth: true
            wrapMode: Text.WrapAtWordBoundaryOrAnywhere
            text: dialogs.conflict ? dialogs.conflict.destination + " already exists." : ""
        }
        // What is there and what comes, in two aligned columns.
        GridLayout {
            Layout.fillWidth: true
            columns: 2
            columnSpacing: 12
            rowSpacing: 2
            Label { text: "Existing:" }
            Label {
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                text: dialogs.conflict ? dialogs.conflict.existing : ""
            }
            Label { text: "New:" }
            Label {
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                text: dialogs.conflict ? dialogs.conflict.incoming : ""
            }
        }
    }
}
