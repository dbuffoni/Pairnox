# 0065. The footer, one rule per dialog family

- Status: Accepted
- Date: 2026-12-01
- Amends: 0047

## Context

ADR 0047 gave every dialog one row of keys in one order, and said a row that
is too long loses parts "from the middle". Since then the dialogs have been
grouped in families (prompt, form, decision, pick list, browse list, manager
list, results list, message; see `analysis/dialog-families.md`), and the
rule did not say which keys belong to which family, where Tab, scroll and
clear sit, or which words Esc may use. Some rows were also built outside
`hints.rs` and so escaped `hints::check`.

## Decision

- **Priority, highest first**: main action, family keys, hint of the focused
  control, `Shift+Tab: back`, `F1: help`, `Esc`. A row that does not fit drops
  parts from the lowest priority up (`hints::fit`); the main action and Esc
  never drop. Dropped keys still work and F1 lists them.
- **Keys per family** are the table of SC-293: prompt (`Ctrl+U: clear` first,
  then ready-made and test), form (`Ctrl+A`, `Ctrl+T`, `Ctrl+O`, `Ctrl+S`,
  control hint, `Tab: next`), decision (`Enter: no` or `Enter: yes`, never
  yes for what cannot be undone), pick, browse, manager, results and
  message lists.
- **Esc words**: `cancel` (a question or a step of a chain), `close` (a list
  or a message), and `clear` only where Esc empties a find or filter.
  `back` and `back to the list` are gone.
- **`PgUp/PgDn: scroll`** follows the main action, `Shift+Tab: back` comes
  before `F1`, `Ctrl+U: clear` is first among a prompt's keys.
- **`Ctrl+O`** means saved or ready-made. The Pack question keeps its
  "more options" until it becomes a form (SC-256).
- **`F1: help` is on every screen**, the viewer and the transfer queue
  included (each has a help page with its own keys; Esc returns to it). The
  copy conflict keeps its fixed row until SC-279.
- **Every row is built in `hints.rs`**, by the builder of its family
  (`prompt`, `form`, `confirm`, `pick`, `browse`, `manager`, `results`,
  `message`, `keys`, `status`), and `hints::check` covers list footers too.

## Consequences

- No key binding changes; only the text, its order and the help pages.
- A new dialog picks a family and its builder instead of writing text.
- The per-family footer cards (SC-296 to SC-300, 273, 275 to 279) move each
  dialog of a family onto its builder and add screenshots.
