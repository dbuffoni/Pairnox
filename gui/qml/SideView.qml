// One side of the window: its one visible panel, or, when the side shows its
// panels stacked (ADR 0073), a column of them. `screen` is the description of
// the whole screen, `index` the side (0 left, 1 right).

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

Item {
    id: sideView
    property var screen: null
    property int index: 0
    // The panel a side keeps in front: the one the window sizes itself by.
    property alias front: frontPanel
    readonly property var theme: ApplicationWindow.window
    readonly property var stack: screen ? screen.stacks[index] : null
    readonly property bool stacked: stack !== null && stack !== undefined
    readonly property int gap: 4
    // The most that fit with `min_rows` rows each (the title, the column
    // titles and the footer come on top of the rows of entries).
    readonly property real minPane: stacked
        ? theme.rowHeight * stack.min_rows + 28 : 1
    readonly property int fit: stacked
        ? Math.max(1, Math.floor((height + gap) / (minPane + gap))) : 1
    readonly property real paneHeight: (height - (fit - 1) * gap) / fit
    // Rows of entries a pane shows: what is left after its own chrome.
    readonly property real chrome: stacked && panes.count > 0 && panes.itemAt(0)
        ? panes.itemAt(0).chrome : theme.rowHeight * 3 + 36
    readonly property int rowsEach: Math.max(1, Math.floor((paneHeight - chrome) / theme.rowHeight))
    property string reported: ""

    function report() {
        if (!stacked || height <= 0)
            return
        var key = fit + ":" + rowsEach
        if (key === reported)
            return
        reported = key
        theme.app.stack_size(index, fit, rowsEach)
    }
    // Deferred: reporting refreshes `screen`, which these values depend on.
    onFitChanged: Qt.callLater(report)
    onRowsEachChanged: Qt.callLater(report)
    onStackedChanged: { reported = ""; Qt.callLater(report) }
    onHeightChanged: Qt.callLater(report)

    PanelView {
        id: frontPanel
        anchors.fill: parent
        side: sideView.index
        visible: !sideView.stacked
        view: sideView.screen ? sideView.screen.panels[sideView.index] : null
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: sideView.gap
        visible: sideView.stacked
        Repeater {
            id: panes
            model: sideView.stacked ? sideView.stack.panes.length : 0
            delegate: PanelView {
                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.preferredHeight: 1
                side: sideView.index
                view: sideView.stack.panes[index]
            }
        }
    }
}
