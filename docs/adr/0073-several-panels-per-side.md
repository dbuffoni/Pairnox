# 0073. Several panels per side, as tabs or stacked

Status: accepted (0.9.0, terminal interface and window)

## Context

A side held tabs, one visible at a time. Copying between three folders meant
switching tabs back and forth. The request (analysis `multi-pane-split-per-side`,
decisions of Daniele on 2026-12-04) was to see several panels of one side at once
without a second set of keys and without limiting the number to two.

## Decision

- **A tab and a stacked panel are the same object** (`Panel`); a side is a list
  of them with one active (`Side` in `pnxr-panel`). Only the view changes:
  `SideMode::Tabs` (as before) or `SideMode::Stacked` (one below the other).
  Each side has its own mode. `panels.stacked` is the starting mode of a side
  that has none remembered; **Ctrl+Shift+S** switches the side in focus.
- **The same keys in both modes**: Ctrl+T opens, Ctrl+W closes (the last one of
  a side stays), Ctrl+Tab / Ctrl+PageDown and Ctrl+Shift+Tab / Ctrl+PageUp move
  to the next and previous, Tab goes to the other side. The commands "Go to panel
  1…9" (`nav.panel-N`) have no default key: Shift is dropped from the chord of a
  digit (so that it does not depend on the keyboard layout), which made
  Ctrl+Shift+1…9 the same as the sort keys Ctrl+1…3.
- **Space is a threshold, not a number of panels.** `panels.min_rows` (default 6,
  between 4 and 40) is the fewest rows, border included, a stacked panel gets.
  The panels shown are `rows / min_rows` (at least one), the extra rows go to
  them in turn. The ones that do not fit disappear from the bottom and come back
  when there is room, also while the window is resized. The panel in focus is
  never hidden: the view moves just enough to keep it. A side that hides panels
  shows `▲n` / `▼n` and the place (`2/5`) in the title of the first and last
  panel shown. Panels of the list that are not shown keep their folder, cursor,
  selection and history.
- **Copy and move go to the active panel of the other side**, as always.
  **Ctrl+N** in the question goes through all the other panels (the other side
  first, then this side's), filling the field and saying which one; the key is
  in the footer only when there is more than one. While any side shows more than
  one panel, the default destination is marked with `→` in its title.
- **Swap (Ctrl+U, Ctrl+↓) exchanges only the two active panels.** The other
  panels and the mode of each side stay.
- **The layout is kept** in `layout.json` in the data folder: the mode of each
  side, which panel is active and the places of the panels. The first panel of a
  side still starts where the startup settings say (ADR 0071), so a place given
  on the command line wins; the others come back from the file, a place that
  cannot be reached going to its parent or the fallback place.
- A click or the wheel on a stacked panel that is not the active one gives it the
  focus first; it does nothing else.

## Consequences

- With one panel per side, in tabs, nothing changes for anyone.
- The window (Qt) draws the stack too: it reports how many panes fit and how
  many rows each has (`stack_size`), and the model decides what is shown, as in
  the terminal. A click on a pane behind the front one only focuses it.
- Ctrl+Shift+1..9 is not a default key: Shift is dropped for digits, so it would
  equal Ctrl+1..9 (sort keys). The commands *Go to panel N* have no key.
- Stacked panels other than the one in front show no git marks, folder text or
  plugin columns: those belong to the panel a side keeps in front.
- Moving a panel along its side is the pair of commands *Move panel up* and
  *Move panel down*, with no default key.
