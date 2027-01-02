# Changelog

## 0.9.9

- **Keys a terminal cannot send (SC-420).** When the terminal has no kitty keyboard protocol, the
  terminal interface says so once per installation (what to do: F9, Ctrl+K, *Number keys as
  function keys*); F1 has a new group "If a key does nothing"; the manual lists, in a table
  checked by a test against the default keys, the keys that need the protocol and the terminals
  that have it. The manual no longer says Pairnox does not turn the protocol on.
- **Number keys as function keys (SC-406).** *Settings, Keyboard, Number keys as function keys*
  (off by default): in the file panels 1 to 9 act as F1 to F9 and 0 as F10, for keyboards and
  terminals that cannot send function keys. The bar shows the numbers. Text fields, the filter
  and the search always get the digits; a digit bound to a command by the user keeps it.
- **First picture of a video (SC-444).** The viewer and the quick view draw the first picture of
  a video with `ffmpeg` when it is installed (Settings, Preview, *ffmpeg program*; empty: found on
  `PATH`), above the information sheet, in the window and in the terminal. It runs in the
  background (5 s limit, stopped when the cursor moves on), the last 8 pictures are cached, and
  without ffmpeg the sheet says "No picture: ffmpeg not found". `.mpg`, `.mpeg`, `.wmv`, `.asf`,
  `.flv`, `.ts`, `.m2ts` and `.ogv` are now recognised as video.
- **Open with the system application (SC-445).** Ctrl+Enter opens the file under the cursor, or
  every selected file, with the operating system's default program; Enter stays the viewer.
  Folders open in the file manager; files on servers and in archives are opened from a temporary
  copy; more than 10 items ask first. Also in the F9 list. The help text of *Open / enter* no
  longer says it opens the file with the system's program.
- **Text of the viewer can be selected and copied (SC-443).** Shift+arrows, Shift+PgUp/PgDn,
  Shift+Home/End, Ctrl+Shift+Home/End and Ctrl+A select; the mouse (window and terminal) drags,
  double-clicks a word and triple-clicks a line, also in the quick view; Ctrl+C copies exactly
  the selected text (file line breaks and tabs) and says how many characters. The selection
  survives scrolling and ends with Esc. Window and terminal work the same; hex, pictures, PDF
  and formatted documents are not selectable.
- **Plugin columns in the background (SC-427).** A column is computed in batches of 50 files,
  the rows around the cursor first, and the whole folder is filled (the 300-file cap is gone).
  Cells show `…` until their batch is done; each batch updates the panel at once. Values are
  cached for the session by plugin version, file, modification time and size, so listing a
  folder again asks the scripts for nothing. Leaving the folder stops the running batch.
- **Plugin API: `read_bytes(path, offset, length)` (SC-425).** Reads only a range of a file (at
  most 16 MiB), so a plugin can read the header of a 4 GB video. One-argument calls are
  unchanged. Rhai, WASM and the Rust SDK (`fs::read_range`).
- **Plugin API: `hash(path, algorithm, offset, length)` (SC-426).** The app hashes a file
  (blake3, xxh3, sha256), streamed with constant memory, local or remote, and stops when the
  script is stopped.
- **Release workflow (SC-442).** The macOS and Windows files of a release are named
  `Pairnox-<version>-…` (they were `Pairnox-main-…`): `installers.yml` takes the version as an
  input and the release workflow passes it.

## 0.9.8

- **Safer SSH password helper.** `ssh` now runs the program itself to read the saved password:
  no helper file is written to the temporary folder (nobody can plant one there) and Windows
  passwords with `% ^ & | < >` reach `ssh` unchanged.
- **Archives.** Checked that a symlink inside an archive cannot send later files outside the
  folder they are extracted to; the tests stay.
- **Importing settings is safer.** Replacing the scripts or plugins folder builds the new one
  first and swaps it in only when it is complete; a failure keeps what you had. Permissions of
  plugins that come in a file made on another computer are asked about first (or left out:
  `pnxr config import` skips them unless `--trust-plugin-grants`).
- **Connection test.** The log lists every step (target, host name, TCP connection, login,
  folder) with its time; a failure shows the whole error, a hint for the known ones, wraps at
  the window and scrolls; `c` copies it.
- **Packages carry the WebP and TIFF plugins.** The first release run stopped on the new
  packaging check: Qt had been installed without its image-formats module, so the AppImage,
  the Windows zip and the macOS disk image could not show WebP or TIFF pictures. The workflows
  now install `qtimageformats`.
- **Pictures the window cannot load** are decoded by the program and still shown; if that fails
  too, the viewer says so. The packages are checked for the WebP and TIFF plugins.
- **Files copied in a file manager can be pasted with Ctrl+V in the window, and the reverse**
  (Ctrl+C and Ctrl+X put the files on the system clipboard, a cut moves them). The terminal
  keeps its own clipboard.
- **PDF in the quick view (SC-423):** found with Daniele's own file: in the window, turning a
  page (Shift+PgDn) left the panel empty, because the picture's size was worked out from a
  value that stays 0 once the picture changes. Fixed; a window test turns pages and checks that
  each is drawn (it fails without the fix). Pages are also drawn opaque on white.
- **Dragging files out of the window (SC-424).** The program now starts the system drag
  itself, with the files as real file URLs (the whole selection when you drag a selected row)
  and a small picture of the name, so file managers and other programs accept the drop. It
  was checked with a real X11 drag between the panels; Windows and macOS are not checked.
- **Script privileges (SC-407, SC-422).** A script of yours can say what it may do in a
  `// privileges:` header line: read and change files (nothing, the active panel, the other
  panel, anywhere), programs to run, hosts to reach, plugin calls. No line keeps what scripts
  always had. The script editor has a Privileges tab that writes the line; a refusal tells you
  where to allow it; `pnxr run --privileges` uses the same line.
- **Terminal and window** are tested with the same key scripts; the manual has the table of
  the differences that are on purpose.
- **Housekeeping.** The workspace version is 0.9.8; `ci.yml` has read-only permissions; the
  rclone port is checked (a new one is tried when it was taken), AI key files get mode 0600
  also when they existed, and settings files are written through a temporary name of their
  own. The **Release** workflow is started by hand with the version number and prepares a
  draft release (docs/releasing.md).

## 0.9.7

- **Cloud drives through rclone.** `rclone:REMOTE:path` opens a remote you made with
  `rclone config` (Google Drive, Dropbox, OneDrive…) like any folder. Pairnox starts
  `rclone serve webdav` for it on 127.0.0.1 with a password made for that connection and stops
  it when the connection goes away; it never sees your cloud credentials. Needs rclone
  installed (`PNXR_RCLONE` names it when it is not in the PATH). See the manual and ADR 0075.
- **Dialogs with tabs keep their layout.** The rows of a shorter tab no longer spread out, and
  the tab bar stays where it is. **Up** at the top of a tab (first control, cursor on the first
  line) goes back to the tab bar; Left and Right change tab, Down goes in.
- **The new-connection dialog keeps its size.** All address patterns are always listed (the one
  that fits what you type in bold, `rclone:REMOTE:path` among them) and the address is red
  until it is valid, then blue; no error text while you type.

## 0.9.6

- **Script editor** in the same text window as View and Edit: line numbers, Rhai colours,
  the syntax problem under the code, a list of names, and **Ctrl+L**, the catalogue of every
  function a script can call. Scripts show a λ in the command list and have categories.
- **Text boxes** work with the mouse in every dialog (click, drag to select, double click),
  and the box to ask the AI keeps its cursor.
- **Settings export** to one zip: settings, scripts, plugins and their permissions, the state
  of the computer, and (with a passphrase, AES-256) saved logins, AI keys and certificates.
  `pnxr config export` and `import`, and the forms in the program.
- **Connection addresses** list their patterns; the user has a field of its own.

## 0.9.5

- **Ctrl+C, Ctrl+X and Ctrl+V are cut, copy and paste, everywhere.** In the panels they work on
  files: Ctrl+C or Ctrl+X puts the selection (or the item under the cursor) on the file
  clipboard, Ctrl+V in any folder copies (or, after Ctrl+X, moves) it there through the
  transfer queue. In text fields they work on text, as before. No other command can have
  these three keys any more: a key map file that gives one of them to another command gets a
  warning and the key stays with cut, copy or paste (they can be moved to other keys). The
  command that used Ctrl+X, **Plugins and scripts**, is now **Ctrl+Shift+P** (Ctrl+F9 as before).
- **image-duplicates 0.3.0 (needs 0.9.5).** Its columns (Similar, Picture) appear after
  *Find similar pictures* ran, not in every folder; **Esc** in the panel closes them, and so
  does leaving the folder. A picture with no twin says `no match` instead of an empty cell.
  Plugin manifests can mark a column `"on_demand": ["command"]` for this.

## 0.9.4

- **About shows the version of the release.** The release workflows take the version from the
  tag (`vX.Y.Z`) and write it into the Cargo workspace before building, so a tag no longer
  needs a version bump committed first (the 0.9.2 and 0.9.3 builds said 0.9.1). Nothing is
  committed back; local and `main` builds show the version in `Cargo.toml`, now 0.9.4.
- **Two new font settings** (window only; the terminal uses its own font): **Dialog text font**
  and size for code, logs and long text in dialogs (viewer, job logs, command output, help,
  text fields of forms such as the script code), and **Quick view font** and size for the quick
  view. Both start as JetBrainsMono Nerd Font Mono at 10 points, a little smaller than
  before; size 0 follows the window's text. Found with `font` in the settings.
- **Help windows share one look.** Title, a short introduction, the keys in a table (key caps
  in the window, `[keys]` in the terminal) with the description beside them, notes at the end,
  at a readable width. Every help text (F1 in forms, the viewer, the queue, a conflict, the
  filter bar, settings) goes through it, so a new help text only needs the usual lines.

- **One text window for reading, editing and new files.** **F4** on a text file opens it
  for editing in the program (a setting, *F4 opens another program*, brings back the external
  editor). Line numbers, colours, find (Ctrl+F, F3), go to line (Ctrl+G), undo and redo,
  indent and comment, copy and paste, selection. UTF-8, UTF-8 with mark, UTF-16 and Latin-1
  files are saved the way they were read, up to 4 MiB. Saving checks that the file did not
  change meanwhile (overwrite, reload, save under another name or cancel). **New text file**
  uses the same window. In the viewer, F4 now edits and `h` shows the hex dump. Mixed line
  endings are written as one kind; there is no recovery of unsaved text after a crash.
- **Script editor.** The code of a script is edited in the same window: line numbers, Rhai
  colours, the syntax problem under the code as you type, and a list of functions and names
  after two characters (Tab takes it, Esc puts it away; Ctrl+Space opens it; a setting turns
  the automatic list off). **Ctrl+L** opens the catalogue of every function a script can
  call, filtered as you type; Enter writes the name.
- **image-duplicates 0.2.0** (plugin repository): one command with a dialog for the match,
  the copy to keep and what to do with the extras (list, move aside or trash); the choices
  are remembered.

## 0.9.3 (in progress)

- **Home goes to the home folder.** The key Home is now the command *Go to home folder*
  (the user profile on Windows; the root of a remote connection). The cursor jump to the first
  entry moved to **Ctrl+Home**; Shift+Home still selects up to the top. Keys can be changed.
- **Plugins window: "requires newer Pairnox" no longer shows for plugins that run.** Operation
  names read from a plugin with letters of the next string glued on (`read_bytespnxr`) are
  resolved to the operation they start with, and the footer of the row now says why a plugin
  is flagged.
- **The AI prompt dialog is small and guided** (terminal and Qt): a line saying what to
  describe, a dim example in the box, the provider and model that will answer, and no
  "Tab: next" when there is nothing to tab to.
- **The AI says so when it cannot write a script.** A request without meaning, or a script that
  only logs a message, shows "not enough information" and puts nothing in the editor. The model
  may ask up to three closed questions first; each ends with "None of these, I'll rewrite the
  request", which goes back to the prompt with the text kept. Esc leaves without a trace.
- **Permission denied: retry as administrator** (Linux, copy, move and delete of local files).
  The error names the key (**Ctrl+Shift+E**); it shows what will run, then runs a separate
  `pnxr` through `pkexec` (graphical session) or `sudo -n` (password already given in a
  terminal). The app itself is never elevated. Files created belong to root.

## 0.9.2 (in progress)

- **New text file** (Ctrl+Shift+N): a form with the file name and its text, written in the
  folder of the active panel. Enter in the text is a new line; Enter in the name or Ctrl+S
  creates the file, and an existing name is refused (nothing is replaced). Ctrl+Z removes
  the new file. Terminal and Qt.
- **Coming back to the window gives the keyboard back to the application** (Qt), so a dialog
  in front takes its keys at once, without a click. The terminal version needs nothing: the
  terminal keeps the keys itself.
- **The AI "Ask" box wraps.** The request to the AI was one line that scrolled past the box;
  it is now a box of several rows (terminal and window) that wraps long text, and Enter still
  sends it.
- **Plugins window: the old official address is migrated.** Builds before 0.8.11 used
  `github.com/dbuffoni/Pairnox` as the official plugin repository; a saved entry or
  catalogue address with it now means the official `pairnox-plugins`, and a repository
  without `catalog/` or `plugins/` says so and, for the old address, where the plugins went.
- **Ctrl+Shift+Left / Right / Up open in a new panel.** Like Ctrl+Left / Right / Up
  (folder under the cursor to the left or right, this folder to the other side), but the
  folder opens in a new panel (tab) of that side instead of replacing the one there.
  The commands are *Open folder in a new left / right panel* and *Open this folder in a
  new panel of the other side*; keys can be changed as for any command.
- **The mouse works in every text box** (questions, form fields, the AI helper, the
  multi-line script field, passwords): a click puts the cursor on the character hit (wide
  characters count two columns), dragging selects, a double click selects the word, and
  typing or Backspace replaces the selection. Terminal and Qt.
- **The quick filter is a bar above the panel, not a dialog.** The dialog covered
  the files being filtered. The bar (**Ctrl+S**) filters as you type while the list
  stays in sight and keeps moving with Up, Down, PgUp and PgDn. Two options:
  **Ctrl+R** regular expression (an invalid one shows in red and filters nothing) and
  **Ctrl+T** all / files only / folders only; the mouse works on the field and on
  both. **Enter** keeps the filter, **Esc** clears it, **F1** explains it. The footer
  of the panel shows the options that are on. The same in the terminal interface and
  in the window; the open key can still be changed. Qt pictures added.
- **Quick view: zoom small pictures** is only a setting (Settings, Viewer, on by default),
  no longer a second command with Shift+F12 next to *Quick view in other panel*.
  The saved value is kept; a Shift+F12 binding left in `[keys]` is ignored without a warning.

## 0.9.1 (in progress)

- **Release with several panels per side** below. The program, About and the artifacts say 0.9.1
  (0.9.0 was never published: its release had no files, see the macOS fix below).
- **The release workflow fails at once on a tag that is not `vX.Y.Z`** (lowercase v),
  instead of building nothing.
- **Move panel up / down** commands (no default key) and the plugin manual
  (`docs/manual/plugins.md`).
- **`pnxr-sdk` version `2.0.0`.** The major is the scripting API the crate is written
  for, so the `pnxr-sdk = "2"` that `pnxr plugin new --rust` writes matches, and a test
  checks it. Publishing on crates.io is on hold.
- **The `pnxr` command line job on macOS** asked for the runner `macos-14`, which is not
  supported (cancelled after one second on every run); it uses `macos-latest`.
- **Qt pictures** of the plugin repositories (F7) and the official address (F4).
- **Several panels per side, as tabs or stacked** (ADR 0073). A side can show its
  panels one below the other (**Ctrl+Shift+S**) with the same keys as tabs. No
  panel gets fewer rows than `panels.min_rows` (6); the ones that do not fit
  disappear from the bottom and come back as the window grows, and the one you
  are on is always shown. Copy still goes to the other side's active panel,
  marked with `→`; **Ctrl+N** in the question picks another panel. **Ctrl+U**
  swaps the two active panels. The layout comes back at the next start. In the
  terminal interface and in the window. **Ctrl+Shift+1..9** cannot be a default key
  (Shift is ignored on digits, so it would clash with Ctrl+1..9 sorting); the
  commands *Go to panel N* exist and can be given a key.

## 0.8.11 (in progress)

- **Release with the plugins repository** below. The program, About and the artifacts say 0.8.11.
- **Plugins live in their own repository** (ADR 0072). `plugins/` and `examples/` are no
  longer in the program, which does not depend on any plugin: the four plugins
  (image-duplicates, random-file, sort-by-type, text-tools) are in
  [pairnox-plugins](https://github.com/dbuffoni/pairnox-plugins), the official
  catalogue. Nothing is migrated: if you had one installed, Pairnox says so once,
  and you install it again from the catalogue and allow it again.
  *Settings > Plugins…* (F7) and `pnxr plugin repo official ADDRESS` change the
  address of the official catalogue (`catalog_url`), for a mirror.
- **Install from a release.** A catalogue entry points at a zip made by
  `pnxr plugin pack` with its sha256; the zip is checked, unpacked safely (no paths
  outside the folder, links, encrypted or too many or too large files) and moved into
  place in one step. `pnxr plugin install FILE.zip` installs a local one. An older
  version is not installed over a newer one without `--downgrade`, and a plugin from
  another origin replaces an installed one only after a question (`--yes`).
  `pnxr plugin update` updates zip installs from the catalogue too.
- **Compatibility is by what a plugin calls**, not by an api number: a plugin runs
  when every operation it uses is in your Pairnox (else *requires newer Pairnox*).
  A release can also ask for a minimum program. A withdrawn release shows its reason.
- **Provides and requires** in the catalogue: installing a plugin that needs a function
  nobody provides proposes the plugin that provides it.
- **API 2 is frozen** (`api/released/2.toml`). `imageHash` and `File.image()` are
  gone from it with the picture hash code, which belongs to the image-duplicates
  plugin now. The SDK gets `fs::read_bytes` and `fs::write_bytes` and an `API` constant.
- **`pnxr plugin build` and `pack`** write `dist/NAME` (never into the source),
  work in a Cargo workspace, take `--locked`, and `pack` also writes `release.json`.
- **Plugin tests.** `pnxr test` runs `tests/cases.json` (commands, panel columns and
  provided functions, each in fresh folders, with expected files and output) and fails
  when something has no case (`--require-cases`).
- **`pnxr` for every system with each release.** The release has the command line
  program for Linux, Windows and macOS with `SHA256SUMS`, for plugins' CI.
- **The window carries its default font.** JetBrainsMono Nerd Font Mono (Regular and
  Bold, SIL OFL 1.1) is part of the program, so the default looks the same on Linux,
  Windows and macOS without installing it. Only the default changes: the font
  settings still take any installed font. The font, its icon sets (some need an
  attribution: Codicons and Font Awesome, CC BY 4.0) and the OFL text are in the
  `THIRD-PARTY-NOTICES.md` of every release, and About names the font.
- **Pictures of the window on three systems.** The *Qt pictures on every system* workflow
  makes the same screenshots on Linux, Windows and macOS (pushed to the branches
  `qt-shots-linux`, `qt-shots-windows`, `qt-shots-macos`) to compare before a release.

## 0.8.10 (in progress)

- **Release with the startup places** below. The program, About and the artifacts say 0.8.10.
- **Where the panels start** (ADR 0071). New *Startup* section in the settings: for
  each panel, the folder Pairnox is started from (as before, still the default),
  the *last location* the panel had when Pairnox was closed, or one of your
  *bookmarks* (by name); and a *fallback place* (empty: the home folder). A place
  given on the command line always wins. The last locations are kept in the data
  folder (`last-locations`), not in the settings file.
- **A place that cannot be reached no longer leaves an empty panel.** At startup, when
  a bookmark is opened and when the folder a panel shows disappears while Pairnox
  runs, a folder that is gone sends the panel to its nearest parent that exists
  (the cursor on the way down); a place that does not answer (offline, no
  permission, no answer in 5 s) sends it to the fallback place, then home, then
  the start folder. The status line says what happened. Folders typed by hand
  keep the old behaviour (the error shows, the panel stays).
- **A bookmark that a panel starts on cannot be removed.** Delete in the bookmarks list
  explains why and offers the settings, where the startup place is changed.

## 0.8.9 (in progress)

- **Release with the fixes of 0.8.8** (its tag was typed wrong). The program, About
  and the artifacts say 0.8.9.
- CI runs `scripts/qt-screenshots.sh` (a QML warning fails it) and attaches the
  pictures as the `qt-screenshots` artifact, so the visual check before a release
  is repeatable.
- The Plugins dialog keeps the height of its longest list instead of a share of
  the window, and its name and version columns have a wider gap.

## 0.8.8 (not released, see 0.8.9)

- **0.8.7 was never released** (its tag was made on the wrong commit); 0.8.8 is the
  first release with everything below. The program, About and the artifacts say
  0.8.8.
- **Qt window: the footer names the keys at full size, with the keys in bold, and
  wraps only between hints; the viewer's keys are in the footer, not the header**,
  like the terminal (one footer rule, ADR 0065).

## 0.8.7 (not released, see 0.8.8)

- **Plugins can provide functions that scripts and other plugins call**
  (ADR 0070). A plugin lists them in `apis` of `plugin.json` (`namespace.name`,
  arguments, result, a version) and implements each as the command
  `api:namespace.name`, answering with `reply(value)`; a script calls one with
  `call_api("namespace.name", [args])` (`name@2` asks for at least version 2),
  on Rhai and on WASM. API 2 gains the operations `callApi` and `reply`, the
  `apis` permission and standard namespaces in `api/pnxr-api.toml` (first
  `text.stats`), which follow the API lifecycle: the changelog of the API lists
  them and a breaking change needs a new version.
- **Permissions.** A plugin names the functions it calls in `permissions.apis`
  (shown in the question you answer); the provider must be allowed by you, and
  runs with its own permissions narrowed to what the caller may touch too.
  `pnxr run --allow-api NAME` gives a script the same. Calls nest at most 4 deep.
- **Checks.** `pnxr plugin build`, `pnxr test` and the CI test of the bundled
  plugins check the functions a plugin declares (form, standard contract) and
  the calls it makes (declared in `permissions.apis`). New bundled plugin
  `text-tools` (provides `text.stats`).
- The version of the program, About and the artifacts say 0.8.8 (0.8.7 was not released) (the workspace
  still said 0.7.2). The size budget of `pnxr-gui` in the release workflow is
  50 MB (was 35). The static (musl) agent builds again: the plugin build code
  is only compiled with scripting.

## 0.8.6 (in progress)

- **One queue for every file operation** (ADR 0069). Pack and unpack are jobs
  of the transfer queue now: they show in the jobs window with progress and
  can be cancelled there (`pnxr pack --queue` and `pnxr unpack --queue` too).
  Deleting to the trash goes through the queue as well; fewer than 20 items
  (setting *Delete at once below this many items*) start at once instead of
  waiting behind a big copy. One `JobKind` is shared by the window, the
  command line and scripts.
- **Scripts get the real report of a job.** `copy` and `move` return what was
  done, skipped and failed and the bytes, counted from the journal, not an
  invented "all done".
- **API 2: `job(kind, args)`** runs any kind of job (`copy`, `move`, `delete`,
  `pack`, `unpack`) with `sources`, `destination`, `conflict`, `trash`,
  `format`, `level` and `password`, and returns the same report. The Rust SDK
  has `fs::job`.
- **A script can only be more cautious about conflicts.** Of the policy a script
  asks for and the user's setting, the less destructive one runs: a script
  cannot make a copy overwrite what the setting would ask about.
- Tests now run copy, pack, unpack, delete and the reports against the real
  queue on Linux, macOS and Windows.

## 0.8.5 (in progress)

- **V8 is gone: scripts are Rhai, plugins are Rhai or WebAssembly** (ADR 0068,
  API 2). One host written once in Rust, two thin engines (`pnxr-rhai`,
  `pnxr-wasm` on wasmi), the same functions, permissions and error codes in
  both. `pnxr` is 40 MB smaller (81.5 to 40.7 MB) and the window runs plugins in process.
  TypeScript scripts and plugins (API 1) are not run any more: Pairnox says so
  once at the first start and leaves them in place; `docs/scripting.md` says
  how to rewrite them.
- **Plugins in Rust.** The SDK (`pnxr-sdk`), `pnxr plugin new/build/pack`, and
  a compiled plugin's `sha256` in `plugin.json`, checked before each run. The
  catalogue shows the API a plugin needs, its permissions in words and the hash.
  *Similar pictures* (`image-duplicates`) is now a WASM plugin; *Sort by type*
  and *Random file* are Rhai plugins, and *Generate random files* is no longer
  built in.
- **New in the API** (all through the host): `read_bytes`, dialogs (`alert`,
  `confirm`, `prompt`, `pick`, `form`) with the program's own key rows,
  `progress` and `status`, `move` and `delete` (with `copy`, jobs of the queue
  that show in the jobs window), `fetch` (hosts named in `permissions.network`),
  a private store per plugin, `set_clipboard`, `navigate` and `select`.
- **Plugins that start by themselves.** `events` in the manifest: a handler runs
  when a folder shown in a panel changes (watched locally, looked at every 30
  seconds on remote locations), debounced, at most N times a minute, and not
  again for its own changes. It needs the `events` permission and your yes.
- **The plugin API in one spec file** (ADR 0067, `docs/api-lifecycle.md`):
  `api/pnxr-api.toml` declares api 2; api 1 is frozen in `api/released/1.toml`.
  The crate `pnxr-api` checks plugins against it (`Plugin::check_api`), tests
  fail when the declarations, the error codes or the plugins of the repository
  disagree with it, and CI makes the changelog of the API from the spec files
  (`api-changes`) and fails a breaking change that keeps the version.
- **A version for the scripting API and stable error codes** (ADR 0066): a
  plugin declares `"api": 2`; one that needs a later API is listed as
  "requires newer Pairnox". Every error has `error.code` (`PermissionDenied`,
  `NotFound`, `Conflict`, `WrongKind`, `Unsupported`, `InvalidArgument`,
  `Cancelled`, `Failed`).
- **One set of cases for every engine.** `crates/pnxr-script/tests/engines.rs`
  runs each case as a Rhai script and as the requests of a WASM module on the
  same folder and compares files, printed lines, dialogs and error codes; a
  test fails when an operation or error code of the spec has no case.
  `fetch` never reaches an address of the user's own machine or network, even
  through a name that points there.
- **Pictures of the plugin dialogs** in `docs/manual/images/plugin-dialogs/`
  (window, light and dark, two sizes) and `plugin-dialogs-tui/`, made by
  `scripts/qt-screenshots.sh`. The window's self test no longer stops while a
  plugin waits for an answer.
- **Spikes written down:** `docs/spikes/wasm-engine.md` (10,000 pictures in
  18 s, about 950,000 host calls a second through the ABI, a stop noticed in
  2 ms) and `docs/spikes/rhai.md`.

## 0.8.3 (in progress)

- **The mouse in every dialog**, in the terminal and in the window: click a
  field to focus it and put the cursor there, click a box to flip it, click
  an option to change it, click a tab, click a list row (double-click chooses
  it or leaves it out); the same for questions, lists, Settings and the
  transfer queue; the wheel moves through them. The keyboard is unchanged.

## 0.8.2 (in progress)

- **Scripts dialog** (Settings > Scripts…, F9 "Scripts"; replaces "Write a
  script with AI"): the list of the scripts in your scripts folder with
  title, description and category. Enter runs, F4 edits, Ctrl+N creates,
  Ctrl+A creates with the AI, Delete removes (to `.removed`, where it can be
  put back by hand). A script is described by header comments (`// title:`,
  `// description:`, `// category:`, `// short:`, `// id:`); the edit form has
  the tabs Code, Metadata and Sandbox test (Ctrl+T runs `pnxr test`). A
  renamed script keeps its command id, so its shortcut, function key and
  button stay. Ctrl+A in the form drafts the script through `pnxr ai new
  --draft`; when the job is not a script's job the answer says so and what to
  use instead.
- **One footer rule everywhere** (ADR 0065): the key rows of the transfer
  queue, copy conflict, command list, settings, viewer, help, prompts,
  decisions, messages and every pick, browse, results and manager list are
  built by `hints.rs`, in the order Enter, family keys, control hint,
  `Shift+Tab: back`, `F1: help`, `Esc`. The queue and the command list drop
  the rarely needed keys first when narrow. F1 on a copy conflict explains
  the choices.
- The Code field of a form is a block that scrolls to the cursor.

## 0.8.1 (in progress)

- **The Plugins dialog** (SC-259, Settings > Plugins…, also Ctrl+X): one row
  per plugin with its origin, name, catalogue version and a flag, blue
  `[installed]` without a version, `[installed, update 1.3.0]`, or `requires
  newer Pairnox` in the warning colour. Type to filter. Enter installs or
  updates, Delete uninstalls (after a question), F3 shows commands and
  permissions, F5 refreshes, F7 repositories; the keys offered follow the row.
  Install, update and uninstall happen in the row (`installing…`, then the new
  state or `failed: reason`) without closing the dialog. The docs have a new
  section, "Developing a plugin with AI", with a prompt to paste.

- **Pack (advanced), Connection, Export listing and Import settings are one
  form each** (SC-256). Pack: archive, format and level on one row, password
  and repeat on the next, a Show box, a mismatch next to the field, and the
  extension follows the format. Connection (new and F4): address, name (follows
  the host), login (ask each time, keyring or `~/.aws`, keep as it is), user and
  password or S3 keys; Ctrl+T tests it and the result shows inside the form.
  Export: format, destination, Selection only. Import: file, Replace or Merge.
  Mistakes show next to the field and the form stays open.

- **Multi-rename is one form** (SC-257): a readable template for the whole new
  name (`{name}`, `{counter:3}`, `{date}`, `{name replace IMG_ with photo-}`,
  `{ext lower}`…), counter start and step, a Changed only box and a scrollable
  preview of every file (Space leaves one out; conflicts in red). Typing `{`
  opens the list of placeholders, Ctrl+O the saved templates (ready-made and
  your own), Ctrl+S saves one. The old `[N]`/`[C]` syntax is gone.
- **Ctrl+A in Multi-rename asks the AI** for the template (Refine or Clean and
  generate, Ctrl+U undoes it). The command "Multi-rename with AI" is removed;
  keys given to it open Multi-rename. New CLI: `pnxr ai template`.
- **Undo last rename** is a command that takes back the last Multi-rename.
- Pasting into a form field works (the braces of a template are text).
- **Search is one form** (SC-254, Ctrl+F2): name and text with a Regex box
  each, size and age from-to, and the Subfolders, Case (new) and Archives
  boxes. Mistakes show next to the field. The old `re:` prefix and the words
  `>10M`, `newer:7d` still work in the fields. The form starts with the last
  search, Ctrl+A asks the AI to set every control (new CLI: `pnxr ai search`),
  Ctrl+O opens the saved searches (the old ones still load), Ctrl+S saves.
- **Search results**: the list fills while the search runs; Esc stops it and
  keeps the hits, Esc again returns to the form; F3 views a hit; add-all now
  opens the basket (`Basket: N added, M in all`).
- The commands "Saved searches" and "Save the last search" and the rows
  `Search: NAME` of the command list are removed; keys given to them open
  Search.

## 0.8.0

- **One footer rule per dialog family** (ADR 0065): rows are built by the
  builders of `hints.rs`, a short row drops the lowest-priority keys first,
  Esc says `cancel`, `close` or (in a find) `clear`, and the rows that were
  written by hand (Settings find, Properties, results, basket, search
  progress, message windows) now follow it.
- **F1 in the viewer and in the transfer queue** shows their keys; Esc comes
  back to where you were.
- **Select by mask is one form** (`+`, `-`): action, mask with a Regex box,
  Case, Files and Folders boxes, and a live count. Tab moves, Space flips a
  box, Left/Right change the action, F1 explains. Ctrl+O opens the saved
  masks (ready-made ones and your own: Ctrl+S saves the form, F2 renames,
  Delete removes, typing filters) and Ctrl+S in the form saves it directly.
  The form and the list are shared components (SC-252, SC-295).
- **Command list**: a narrow first column marks the commands of plugins.
- **Ctrl+A in Select by mask asks the AI** in a small dialog of its own: write
  what you want ("the pictures from the holidays") and it fills the form. With
  the form already filled the dialog offers Refine or Clean and generate;
  Up/Down bring back earlier requests; Ctrl+U in the form undoes the AI fill.
  New CLI: `pnxr ai mask` (SC-253).
- **Analysis scripts** in `scripts/` (SC-301): five TypeScript scripts that read
  the source and write reports to `scripts/output/` (dialog catalogue, footer
  catalogue, key conflicts, footer vs handlers, shared-component usage). Run
  `npm run all` in `scripts/`; see its README. Not part of the shipped app.

## 0.7.4

- **Quick view of a folder** shows how many files and folders it holds (its own
  entries, counted in the background).
- **AI providers** is only a Settings option now, no longer also a command.
  A key bound to it in an old settings file is ignored without a warning.
- **Generate random text files** is gone from the program: the `random-file`
  plugin does it. A key bound to the old command moves to the plugin's.

## 0.7.3

Small fixes and the script library.

- **Script library**: synchronous functions with nothing to import (`panel`,
  `other`, `selection`, `file()`, `dir()`, `path`, `log`, `format`, `slug`,
  `sortBy`...). `pnxr.*` keeps working; `pnxr ai new` writes with the library.
- **Quick view**: Shift+F12 (or Settings, Viewer) keeps pictures smaller than
  the panel at their own size, centred.
- **Basket**: the footer says what Delete and Shift+Delete do.
- **Keys typed with dead keys or an input method** (accents, quotes) reach the
  window in the desktop interface.

## 0.7.2

Windows fixes, checked on a Windows PC.

- **No console windows flash** when the window starts `git`, a plugin, `ssh`
  or the key store (Windows only).
- **Readable on Windows in the dark and the light theme.** The window uses
  the Fusion style on Windows, which has one palette; headers, the function
  key bar, dialogs and the viewer were black on a dark window before.
- **Panels fill the window on Windows at start.** A Direct3D update thread
  could stop after the first frame, leaving a panel with one row until the
  window was resized.
- The git marks are readable on the highlighted row.
- **A Windows installer.** `Pairnox-<version>-windows-x86_64-setup.exe` installs
  for the current user without administrator rights (Start menu entry, an
  optional desktop shortcut and PATH entry, removal from Apps). The zip is now
  named `...-portable.zip`. Both carry the Visual C++ runtime, so they start on
  a PC that does not have it. Until a signing certificate is set up the files
  are `-unsigned` and Windows may warn.
- **Found by the full Windows test round:** fixed-width text in the viewer
  uses a real monospace font on Windows (tables and hex line up); F2 wraps
  long lines in the window's viewer; zip times are read and written as the
  wall clock of the computer (they were an hour off); "Copy full path" gives
  the real path, not `~\...`; error messages show `C:\...` instead of
  `file:///C:/...`; a refused symbolic link on Windows says why and what to
  do; `pnxr serve install localhost` on Windows says it needs `sh`.

## 0.7.1

Rough edges found while using 0.7.0.

- **The plugin list no longer breaks on one new manifest.** A plugin whose
  `plugin.json` has a field this version does not know (such as `fkey` on a
  0.6 build) is listed with "requires newer Pairnox" and cannot be installed,
  instead of putting a raw error with a path in the list. Long descriptions
  wrap onto the next line in the terminal and the window.
- **Windows window:** secondary text (headers, footers, dates) is drawn with
  more contrast on Windows only; the window no longer opens a console beside
  it. (The Windows build prints nothing for `--help` or `--self-test`.)
- **`pnxr serve install HOST --with-settings`** also sends your settings to the
  server, the same as `pnxr config push scs://HOST`.
- **Similar pictures and the viewer read HEIC and RAW.** HEIC/HEIF photos
  (iPhone and others) are decoded with a decoder written in Rust, with no
  library to install (ADR 0064); RAW camera files (CR2, CR3, NEF, ARW, DNG,
  ORF, RW2, RAF and more) are read through the JPEG preview inside them, so a
  RAW and its JPEG are found as copies. Two more commands, *nearly identical
  only* and *looser match*, give fewer or more matches than the default.
- **Pictures stored sideways** (a phone's JPEG with an EXIF orientation) are
  shown and compared upright, so such a JPEG matches the HEIC of the same
  photo. The window now shows HEIC and RAW pictures (it converts them) and
  turns JPEGs by their orientation. The hash cache restarts as
  `image-hashes-2.tsv`.
- **AppImage:** the Wayland platform plugins are bundled, and the release
  build checks that the portal theme plugin and Wayland are inside it.
- **Message log** (Pairnox menu, F9): every message of the status line since
  start, errors included, newest first. `c` copies one, `a` copies all.
- **Compare** is now *Compare two files* (Ctrl+F3) and only compares two
  files; a folder under a cursor gets a clear message. *Compare folders* is its
  own command (F9; bind a key to it), and files missing from one side are
  shown in **light red** instead of the selection blue, in the terminal and the
  window, light and dark.
- **AI providers** (ADR 0063): Settings, *AI providers…* (also in the Pairnox
  menu) holds Anthropic, OpenRouter, OpenAI, a local server (Ollama, LM Studio)
  and any other server that speaks the OpenAI API, each with address, model
  and key, and a default one. `pnxr ai new|rename` take `--provider` and
  `--model`, `pnxr ai key --provider NAME` saves a key, `pnxr ai providers`
  lists them. Keys stay out of the settings file (variable or a private file).
- **AI key help.** When the default provider has no key, *Write a script with
  AI* and *Multi-rename with AI* open a dialog that says how to get a key and
  every way to give it, with a field to paste and save it there.
- **Pairnox menu:** *Install pnxr serve on a server…* moved from Tools to the
  Pairnox menu (the command keeps its id and shortcuts). New *Install the pnxr
  command…* puts a `pnxr` launcher in `~/.local/bin` (or a folder you choose;
  `%LOCALAPPDATA%\Pairnox\bin` on Windows), shows its status, removes it, and
  adds or removes the `pnxr shell-init` line in your shell's startup file.
  *Quit without changing the shell's folder* ends the terminal interface
  without the `cd` that `shell-init` does.
- **Terminal contrast.** Secondary text (footers, the info line under the
  panel, headers, the inactive panel, comments in the viewer) is the terminal's
  own text colour, dimmed, instead of "bright black" that was nearly invisible
  on many dark themes; the F-key labels are the terminal's colours swapped
  instead of black on bright cyan.
- **Terminal logo.** The About logo is drawn from its shape (ring, chevrons,
  white and black halves) at two sizes, with nothing drawn around the disc.
- **Sharp pictures in the terminal** (SC-38): the viewer and the quick view use
  kitty graphics (kitty, Ghostty), iTerm2 images (iTerm2, WezTerm) or sixel
  (foot, mlterm, Contour, or any terminal when forced) when the terminal is
  known to have them (not inside tmux). Other terminals get a sharper block
  drawing (Lanczos scaling, no smearing), or sextants. Setting: *Pictures in the
  terminal* (or `PNXR_IMAGES`).

## 0.7.0

Released.

- **Image duplicates plugin 1.1.0** (ADR 0062). *Find similar pictures* now shows
  a list in the window and the terminal, with the columns Group, Match, Pixels,
  Size, Date and File. `s` sorts by the next column, `r` reverses, `Space` marks,
  `a` marks all but the best of each group, `Delete` moves the marked pictures to
  the trash after a question that lists them, `m` moves them to
  `_similar-extras`. Hashes are remembered between runs (`image-hashes.tsv` in
  the data folder), so a second look at a big folder is quick. Scripts get
  `pnxr.showResults()` for such lists. Not done: a virtual panel with its own
  columns, RAW/HEIC pictures, a choice of the similarity threshold.
- **Plugin manifest defaults** (ADR 0062): a command in `plugin.json` can declare
  `shortcut`, `fkey` and `label` (a second name for `short`). They are defaults
  below everything the user sets; a chord that a built-in command or another
  plugin has is not taken. image-duplicates uses Shift+F9 and Ctrl+Shift+I.
- **A note after the shortcut settings were converted.** The first start after the
  conversion to the new shortcut model (0.6.0) says so on the status line once
  and keeps the old file as `config.toml.before-shortcut-model-2`.
- **Windows:** `pnxr-gui.exe` carries the Pairnox icon (window, taskbar, Alt+Tab,
  shortcuts); the installer smoke tests check the icon resource of the exe and
  the icon of the macOS bundle.
- **Fixes from the check on a GNOME desktop** (AppImage 0.6.1): the window follows
  the dark theme (the AppImage starts with the desktop portal as Qt's platform
  theme on GNOME unless you set `QT_QPA_PLATFORMTHEME`), `pnxr desktop install`
  no longer overwrites a `pairnox.desktop` written by another tool (`--force`
  does), and the group titles of the F1 help are readable on the light theme.
- The command list no longer repeats what is obvious in its hint line (the
  category arrows and "Type: find").
- **README:** the window and the terminal side by side with real screenshots, how
  settings are shared (`pnxr config push`/`pull`) and how servers are set up.
  `scripts/tui-screenshot.py` takes terminal screenshots of the real program.

## 0.6.1

Released 2026-11-27. This release also contains everything listed under 0.6.0
below: 0.6.0 was never published on its own.

Fixes from the visual check of the 0.6.0 window on the desktop.

- The command list shows the function key and button name of every command
  next to its shortcuts.
- The window draws no font ligatures: `rw-r--r--`, `->` and diffs show the
  characters they have.
- Checksums and Git output use the fixed-width font and a window wide enough
  for their lines; help tables shrink a little before they wrap. A missing file
  in a checksum check no longer shows its whole address, and a checksum file is
  titled "Check or write checksums".
- A long Git branch name no longer covers the drive button of a narrow panel.
- Lists longer than their window show a scroll bar.
- Settings: names without a value use the whole row. The editor list says what
  the default of each setting does and no longer repeats "(terminal)".
- Key rows: Properties no longer offers "Enter: choose" or two Enter entries,
  and Multi-rename names Ctrl+O and F1.
- Image duplicates plugin 1.0.1: the report shows paths from the panel's folder.

## 0.6.0

Not published on its own; included in 0.6.1.

- **Internal: ports and adapters** (ADR 0061). Saved logins moved to a new crate
  `pnxr-secrets`; the interfaces reach terminals, Git, disks, SSH, S3 keys and
  the server install through ports (`HostTools`, `Remotes`, `SecretStore`) with
  fakes for tests, and a test fails if a front-end crate depends on an adapter
  crate. No change in behaviour.

- **Find similar pictures is now a plugin**, `image-duplicates` (ADR 0060): it
  groups pictures by a perceptual hash, adds the panel columns Similar and
  Picture and a command that moves the extra copies aside. The built-in command,
  its dialog and its code are gone; a key you had given to it follows the
  plugin. New script function `pnxr.imageHash(path)`.

- **Shortcut model** (ADR 0059): every command has standard shortcuts and,
  independently, one function key (F, Shift+F or Ctrl+F) with a short name
  shown on the bottom bar. The command list has Ctrl+K (shortcut) and Ctrl+F
  (function key, name behind Ctrl+N); Ctrl+F in the main window switches the bar
  row in a terminal. Settings of earlier versions are converted when read.

- **New Pairnox logo** (ADR 0058): the round icon and the wordmark replace the old
  picture everywhere (window and taskbar icon, About, AppImage, macOS bundle,
  Windows `.ico`, README). All pictures are made from three SVG masters by
  `scripts/make-icons.py`.

## 0.5.0

Released 2026-11-27.

- **NemesisCommander is now Pairnox, the program `pnxr`** (`pnxr-gui` for the
  window): crates, environment variables (`PNXR_*`), script global, agent
  protocol, certificates, folders and installers use the new name. Nothing is
  migrated: settings, certificates (run `pnxr tls init`), scripts and plugins of
  older installs are not read. Agents of the old and the new name cannot talk
  to each other.
- Function keys: Shift+F is the advanced variant of the plain key (Shift+F3
  quick view, Shift+F4 properties, Shift+F6 unpack, Shift+F7 link) and
  Ctrl+F holds the tools (Ctrl+F2 search, Ctrl+F3 compare, Ctrl+F4
  synchronize, Ctrl+F5 duplicates, Ctrl+F6 checksum, Ctrl+F9 plugins). The
  duplicate rename on Shift+F6 is gone. Moved: hidden files Ctrl+H, sorting
  Ctrl+1/2/3, flat view Ctrl+Shift+F. Letter shortcuts stay as aliases; keys
  you set yourself are not touched.
- Open terminal: the system's default terminal is found with
  `xdg-terminal-exec` first (Ptyxis and GNOME Console on Fedora Atomic), every
  terminal is told the folder with its own option and starts in it, the
  environment of the AppImage is not passed on (it broke other AppImages such as
  Warp), a terminal that fails shows what it said, and the setting accepts
  quotes and `{dir_url}`.
- Properties is one dialog (the separate "Change dates and permissions" is
  gone): it opens read-only, `e` or F2 turns on editing with a check box for
  each permission, the octal number kept in step and a checked date.
- Checksums: Enter in the Checksums window, or Ctrl+K on a selection or a
  folder, writes checksum files (`SHA256SUMS`, `B3SUMS`, `name.sha256`,
  `name.b3`) that `sha256sum -c` and `b3sum --check` accept, and a checksum
  file can be checked; `nmc hash --write / --per-file / --check`.
- Settings: separate editors for the window and the terminal, a list of open
  source editors (installed ones first), a Git section, the help of the
  selected setting under the list (F1 for all of it), and Find also matches
  section titles and help.
- Select by mask: the question shows how many files match while you type,
  F2 switches between select, unselect and keep only, Ctrl+O lists ready-made
  masks, F1 explains the syntax, `has:text` is a new mask, and the last mask
  is remembered.
- Multi-rename: options after the template (letter case, replace text or
  regular expression, counter start/step/width), a count of the names that
  change, ready-made rules on Ctrl+O and a help on F1.
- F1 in the lists and questions explains the row under the cursor (Properties
  rows, link kinds, synchronize modes, import, checksums, ready-made masks and
  rules, bookmarks, basket, drives...) and goes back to the dialog.
- Git actions (Ctrl+F11): stage, unstage, diff, commit, discard (asks first),
  switch branch, log, pull (fast-forward only) and push, with the system's
  `git`, on the selected files.
- The window starts with JetBrainsMono Nerd Font Mono at 11 pt; where the font
  is not installed the system fonts are used.

## 0.4.1

The first release to be published since 0.2.0; it includes everything in
0.4.0 below.

- Desktop window: the folder text is shown formatted; the main shortcuts,
  long messages and long yes or no questions scroll with the keys, and the
  key row says so; table rows stay readable at large fonts.
- The plugin list says that it is loading and why it failed.
- Install nmc serve: the option tables fit 80 columns.
- Copies record each file in the transfer journal as soon as it ends, so
  an interrupted copy repeats less; overwriting many files reads the
  destination folder less often.
- Building the window needs Qt 6.4 or later.
- macOS: the app in the disk image uses the Qt bundled with it.

## 0.4.0

Not published.

- Plugin repositories: an official catalogue and your own Git repositories,
  browsed and installed from the program; a plugin may run the programs it
  asks permission for.
- Short names for every command and plugin command; the bottom bar buttons of
  the window are equally wide.
- Removing a saved connection, bookmark or saved search, and emptying the
  basket, ask first.
- Saved logins use the Windows Credential Manager and the macOS Keychain.
- Windows paths: network shares, long paths, reserved names and folder links.
  Copies keep or drop attributes and extended attributes across systems, and
  names that clash on the destination are recognised.
- RAR archives are read with libarchive; no unRAR code is included.
- Installers: a Windows zip and a macOS dmg (signed only when signing keys
  are configured).
- Small windows and large fonts: long dialog texts scroll with the keys, the
  function key bar stays readable, the hex view fits, dialog tables keep their
  columns.
- Faster sorting and copying.
- Copyright holder, licence of the assets and third-party notices.
- CI in two tiers, with nightly tests on Linux, Windows and macOS and against
  real servers.

## 0.3.0

A consolidation release: no new features.

- Code review fixes: a mirror no longer deletes on an unreadable side, no
  panic on provider names that leave the folder, a failed job start no longer
  leaves its controls behind, the selection summary follows the quick filter.
- Traces of earlier releases and of the old name removed from code, scripts,
  workflows and documents.
- More tests, a check of keys and dialogs, documentation and open source files.

## 0.2.0

Shell exit into the last folder (`nmc shell-init`), terminal launcher, folder
text, archive quick view, plugin columns and viewers, MCP server (`nmc mcp`),
copiable log, `localhost` without SSH, bottom bar with Shift and Ctrl keys,
F1 help that fits every screen size.

## 0.1.0

First release: twin panels, local files, SFTP, SMB, WebDAV, S3 and archives,
viewer, transfer queue with resume, multi-rename, agent, plugins and scripts,
terminal interface and Qt window.
