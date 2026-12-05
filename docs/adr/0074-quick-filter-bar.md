# 0074. The quick filter is a bar above the panel

Status: accepted (0.9.2, terminal interface and window)

## Context

The quick filter was a one-line question. A question is a window over the
panels, so the listing being narrowed was hidden while the user typed.

## Decision

- **A bar, not an overlay.** `App::filter_bar` (module `filter_bar` of
  `pnxr-frontend`) is state beside `overlay`: a row inside the active panel, above
  the column titles. Both front ends draw it from `PanelView::filter_bar`; the key
  handling is shared, so the terminal and the window behave the same.
- **Keys go to the bar while it is open**, except Up, Down, PgUp and PgDn, which
  move the cursor in the list. Enter keeps the filter and closes the bar, Esc clears
  and closes it, F1 shows help (a message window; the bar stays). The key that opens
  the bar (`view.filter`, remappable) closes it keeping the filter. If the focus
  moves to another panel the bar is dropped and the filter stays.
- **Two options only, both already supported by the mask engine**: regular
  expression (`re:` prefix, Ctrl+R) and the kinds of entries (files and folders,
  files only, folders only; Ctrl+T). They are fixed keys of the bar, like the keys
  of the other dialogs, and can be clicked. Case stays insensitive and globs need
  no option (`*` and `?` already make a mask).
- **The filter stays on the panel** (`Panel::set_filter_with`) after the bar closes;
  Esc in the list clears text and options.
- The key row is shown in the status line while the bar is open (`hints::filter_bar`).

## Consequences

`InputPurpose::QuickFilter` is gone. Text fields drawn by the bar are display
only in the window (keys go to the application as everywhere); the mouse
selection of text boxes of PR "Mouse in every text box" can be wired to the bar
field afterwards through `App::filter_click`.
