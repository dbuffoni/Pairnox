# 0076. Dialogs keep their layout across tabs, and Up goes back to the tab bar

Status: accepted (0.9.7)

## Context

Since 0.9.6 a dialog with tabs (the script editor) keeps one size on every tab. In the
window the rows of a shorter tab spread over the extra height (a layout inside a layout
fills the height by default), and the tab bar could move when the tab changed. The
keyboard could get from the tab bar into a tab (Down) but not back, except Shift+Tab
from the first control.

## Decision

- **Rows are as tall as their controls** (`Layout.fillHeight: false`, minimum height their
  implicit height); the room that is left is one empty item at the bottom, so nothing
  spreads and the tab bar, above everything, never moves or shrinks. The height is the
  tallest tab: lines of text plus the spacing of the most rows any tab has
  (`FormView::tab_lines`, `tab_rows`); a form can also reserve room (`Form::with_reserve`),
  which the connection form uses (0077).
- **Up at the top of a tab goes to the tab bar**, for every form with tabs
  (`Form::with_tabs` makes the bar reachable): in the first control of the tab, when the
  cursor is on its first line (a text, a password, an option, a checkbox, the first row of a
  list, the first line of the code box or of a multi-line box, and not while the code box
  has a prompt or a completion list open). Left and Right then change the tab, Down, Enter
  or Tab go back in. In other controls Up is unchanged. The key row says `Up: tab bar` while
  Up would do it.

## Consequences

The tab bar is reachable with the arrow keys from any tab, as from Shift+Tab. A new tabbed
dialog needs nothing: it gets both from `Form`.
