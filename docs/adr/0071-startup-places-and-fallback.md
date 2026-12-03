# 0071. Startup places and fallback

- Status: Accepted
- Date: 2026-12-03

## Context

Pairnox remembered nothing between runs: both panels opened on the folder the
program was started from, and a path that could not be listed (a folder that was
deleted, a server that was off) left the panel empty with the error. A folder
that disappeared while the program ran stayed on the screen until a reload, then
showed the error.

Daniele decided (2026-12-03, cards of 0.8.10): a startup place per panel (the
last location or one bookmark) that also works as a fallback; when the place
cannot be reached the panel goes to a fallback place; when only the folder is
gone, the first fallback is its parent folder; this also applies while the
program runs, and to bookmarks and tabs; a bookmark that is a startup place
cannot be removed.

## Decision

- **Settings** (`[startup]`, written only when changed): `left` and `right` are
  empty (the folder Pairnox starts in, as before), `last` or `bookmark:NAME`
  (stored by name); `fallback` is a folder or URI, empty meaning home. The command
  line always wins over `left` and `right`.
- **The last location is state, not a setting**: two lines (left, right, URIs) in
  the data folder, written when the visible folder of a side changes and after
  every command (a tab switch, quit). Only the visible tab of each side is kept;
  tabs are not restored. A folder that failed to list is not kept.
- **Recovery is in the panel model** (`pnxr-panel`), so both interfaces behave the
  same. A panel records how its outstanding listing recovers: *stay* (typed
  paths: today's behaviour), *reload* (the folder shown is listed again: only a
  folder that is gone moves the panel) or *stored* (start and bookmarks: any
  failure moves it, with a 5 s limit for places that do not answer).
- **The chain**: a folder that is gone (`not found`, `not a directory`) while the
  place answers goes to the parent, one level at a time; any other failure goes
  to the next of the fallback place, home, the start folder (the front end gives
  the list, `startup::fallback_chain`). A step that equals the failed place is
  skipped, each step is taken once, so it always ends; with nothing left the
  panel keeps its error.
- **A bookmark in use** cannot be removed: the Delete key opens a question that
  names the panel and offers the settings (and the removal itself checks again).

## Consequences

- A panel on a connection that asks for the password every time is not asked at
  startup: the listing fails and the panel goes to the fallback (the login flow
  stays with the connection list).
- A network error while the program runs does not move a panel (the existing
  reconnect flow handles it); only a folder that is gone does.
- Restoring tabs, and a different fallback per panel, can come later without
  changing this format.
