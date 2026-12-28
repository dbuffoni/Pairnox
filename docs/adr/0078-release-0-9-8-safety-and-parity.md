# 0078. Release 0.9.8: safer helpers and imports, one clipboard, one list of scenarios

Status: accepted (0.9.8)

## Decisions

- **The SSH password helper is the program itself (SC-409).** `SSH_ASKPASS` names the running
  `pnxr` or `pnxr-gui`; `ssh` starts it with `PNXR_SSH_ASKPASS` in its environment and each
  `main` calls `pnxr_ssh::run_askpass_if_requested()` first, which prints the password and
  exits. No script is written to `/tmp` (no planted folder or symlink, nothing left behind) and
  no `cmd.exe` expands `% ^ & | < >`. Replaces the `askpass.sh` / `askpass.cmd` files.
- **A symlink in an archive cannot redirect later members (SC-411).** Checked with tests for
  tar and zip, absolute and relative targets: the archive index lists no children below a
  symlink member, so nothing is written through it. The tests stay as regression tests.
- **Settings import (SC-412).** Replacing the scripts or plugins folder writes a new folder
  next to it and swaps the two only when it is complete (`replace_folder`); an error restores
  the old folder. The export carries an id of the computer (`computer-id` in the data folder);
  permissions of plugins from another computer (or a file with no id) are asked about
  (window, terminal) or left out (`pnxr config import`, unless `--trust-plugin-grants`).
- **Picture fallback (SC-417).** When Qt's image loader fails (`Image.Error`), the window asks
  the program to decode the picture itself (`App::picture_failed`) and shows the PNG; if that
  fails too, the viewer says the picture cannot be read. The packages are checked for the WebP
  and TIFF plugins.
- **System file clipboard in the window (SC-418, decided by Daniele 2026-12-22).** Ctrl+C and
  Ctrl+X put the files on the system clipboard (URL list, `x-special/gnome-copied-files`,
  `application/x-kde-cutselection`, `Preferred DropEffect` on Windows); Ctrl+V takes files found
  there and falls back to the internal list. The terminal keeps its own clipboard.
- **One list of scenarios for both interfaces (SC-421).** `pnxr_frontend::parity::SCENARIOS`
  is run by the terminal's tests and by the window's tests; the manual has the table of
  intended differences.
- **PDF pages in the window (SC-423).** The cause was in `ViewerView.qml`: the `Image` width
  came from `sourceSize`, which follows an explicit width, so once the source changed during a
  page turn the width stayed 0 and nothing was drawn. The size now comes from `implicitWidth`.
  The self-test has a `Wait:ms` step so a test can turn a page while the first one is on show.
- **Dragging out of the window (SC-424).** QML's `Drag.Automatic` is replaced by `start_drag`
  (`gui/src/icon.cpp`, `pnxr_start_drag`): a `QDrag` with `QMimeData::setUrls` (Qt writes each
  system's own file format), the plain paths as text, `application/x-pairnox` for a drop on the
  other panel, and a drawn pixmap (a drag without one may not start on Wayland or macOS). It
  starts after the pointer event, and not again for 400 ms after one ends. Checked here with
  a real X11 session (Xvfb, xdotool): the drag from a row onto the other panel copies the
  file, and Ctrl+C offers `text/uri-list` and `x-special/gnome-copied-files` to `xclip`.
  Not checked: Wayland, Windows, macOS, and dropping into another program.
- **Script privileges (SC-407, SC-422): decided by Daniele on 2026-12-27, option A, the header
  only.** The `privileges` line of the script's header is what it may do; there is no grants
  file. The reason is that scripts are the user's own files, and a second store would only be
  a second thing to keep in step. The cost, accepted: a script that comes from elsewhere asks
  for what it likes, so the Privileges tab shows the line and docs/scripting.md says to read it.
  Defaults (no line) are what scripts always had. Code: `pnxr_host::privileges`.
- **Connection test (SC-408).** The test log has the steps target, resolve, connect, log in,
  read; the failed step shows the whole error and a hint from a small table
  (`connections::hint_for`); the log wraps and scrolls in a window of its own.
