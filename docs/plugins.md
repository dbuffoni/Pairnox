# Plugins

A plugin adds commands, panel columns or viewers to Pairnox. It is a
folder with a `plugin.json` and a main file: a Rhai script or a WebAssembly
module. This page is for people who write plugins; using them is in the
[plugin manual](manual/plugins.md). It explains how to
install plugins from the command line, how to write one, and how to publish your own repository of
plugins. The scripting API itself is in [scripting.md](scripting.md)
(`pnxr run --types` prints it, `pnxr run --guide` prints a guide for AI
assistants). The plugins
themselves do not live in the Pairnox repository: they are in
[pairnox-plugins](https://github.com/dbuffoni/pairnox-plugins), and Pairnox
works without any of them.

## Installing plugins

```sh
pnxr plugin available                    # what the repositories offer
pnxr plugin available --search rename    # filter by name or description
pnxr plugin install text-tools           # by name
pnxr plugin install NAME@REPOSITORY      # when two repositories have NAME
pnxr plugin install ./my-plugin          # from a folder
pnxr plugin install github:me/tools --subdir plugins/tidy   # from Git
pnxr plugin install ./text-tools-1.0.0.zip   # from a release zip
pnxr plugin install NAME --downgrade     # an older version than the installed one
pnxr plugin update                       # newer versions of what came from a catalogue or Git
pnxr plugin remove NAME
```

`available` marks each plugin **Official** (from the official repository) or
**Unofficial** with the repository it comes from, and says whether it is
installed and whether a newer version is available. The first time a plugin
runs, you are asked to allow what its manifest requests; an update that asks
for more asks again. A plugin that is already installed from another
repository is replaced only after a question that names both origins (`--yes`
answers it); an older version is never installed over a newer one without
`--downgrade`.

**Plugins that came with Pairnox up to 0.8.10** (`image-duplicates`,
`random-file`, `sort-by-type`, `text-tools`) are now in the catalogue like any
other. Nothing is migrated: install them again and allow them again. Pairnox
tells you once, at start, if one of them is still installed.

In the terminal UI and the window, **Settings > Plugins…** (or Ctrl+Shift+P, then
"Browse and install plugins…") is the same list: each row has its origin, name,
catalogue version and a flag (`[installed]` in blue, `[installed, update 1.3.0]`,
or `requires newer Pairnox`). Type to filter. **Enter** installs or updates the
plugin under the cursor, **Delete** uninstalls it (after a question), **F3**
shows its commands and permissions, **F5** reads the repositories again and
**F7** lists them. The dialog stays open while a plugin installs; its row
says `installing…`, then its new state, or `failed: the reason`.

### Repositories

The official repository is
[pairnox-plugins](https://github.com/dbuffoni/pairnox-plugins), built in. Your
own are added from the command line or from F7 in the plugins window:

```sh
pnxr plugin repo add github:me/my-plugins          # asks to confirm
pnxr plugin repo add https://example.com/x.git#v2  # a branch or tag
pnxr plugin repo list
pnxr plugin repo remove https://example.com/x.git#v2
pnxr plugin repo official off                      # hide the official one
pnxr plugin repo official https://example.com/mirror.git   # another address for it
pnxr plugin repo official reset                    # the built-in address again
```

The address of the official catalogue is a setting (`catalog_url`), for a
mirror or an offline copy; in the plugins window, F7 shows it and F4 changes
it. Adding a repository asks for a confirmation that names it, because its
plugins run code (still behind the permission you grant to each plugin).
Removing a repository does not uninstall its plugins. They are saved in the
settings file:

```toml
[plugins]
official = true
catalog_url = ""        # empty: the built-in address

[[plugins.repositories]]
url = "https://github.com/me/my-plugins.git"
reference = "v2"        # optional
```

Lists are kept in the data folder (`plugin-catalog`), so browsing works
offline; they are fetched again at most once a day, or with `--refresh`. A list
older than a week says so. The system's `git` does the fetching.

### How the catalogue is read

A repository is a Git repository. If it has a `catalog/` folder, each
`catalog/NAME.json` describes one plugin and its releases, newest first:

```json
{
  "name": "text-tools",
  "description": "Statistics of a text",
  "author": "...", "license": "MIT",
  "provides": ["text.stats"], "requires": [],
  "releases": [
    {
      "version": "1.2.0",
      "api": 2,
      "min_pnxr": "0.8.11",
      "url": "https://github.com/me/my-plugins/releases/download/text-tools-v1.2.0/text-tools-1.2.0.zip",
      "sha256": "...",
      "published_at": "2026-12-04",
      "ops": ["read_text", "list"],
      "yanked": "a bug that deletes files"
    }
  ]
}
```

The newest release that is not `yanked` is the one on offer (a withdrawn one
shows as `withdrawn: reason` for whoever has it). The release is a zip made by
`pnxr plugin pack`, downloaded over https (a `file://` address works for a
local mirror), checked against its `sha256`, unpacked into a temporary folder
and moved into place in one step; a zip with a path outside its folder
(`..`, absolute, links), an encrypted entry or too many or too large files is
refused. A repository without `catalog/` is still read the old way, from
the `plugin.json` files under `plugins/` (third parties may keep it so).

**Compatibility is about the operations, not a number.** A plugin works if
every operation of the scripting API it calls is in your Pairnox, with the
meaning it had (`pnxr plugin build` lists them in `release.json`, and the
module names them itself). The `api` number is information. Otherwise the
list says `requires newer Pairnox` and the plugin does not run. A release can
also ask for a minimum program (`min_pnxr`).

**Providing and requiring functions.** `provides` and `requires` of a plugin
are shown in the list. When you install a plugin that requires a function no
installed plugin provides, Pairnox says which plugin of the catalogue does
and proposes to install it too.

## Writing a plugin

Start with the tool, which makes the folder for you:

```sh
pnxr plugin new my-plugin            # a Rhai script (main.rhai)
pnxr plugin new my-plugin --rust     # a Rust crate built to WASM
pnxr test ./my-plugin --select photo.JPG --json
pnxr plugin build ./my-plugin        # builds a Rust plugin into dist/my-plugin and checks it against the API
pnxr plugin pack ./my-plugin         # dist/my-plugin-1.0.0.zip, its sha256 and release.json
```

The plugins of [pairnox-plugins](https://github.com/dbuffoni/pairnox-plugins)
are the examples: a Rhai one is a template that explains every part in
comments, and the Rust ones use the SDK (`pnxr-sdk`, the `API` constant of
which is the scripting API it is written for).

**Build and pack.** `build` and `pack` never touch the source folder: they
stage `dist/NAME` (the module, `plugin.json` with its `sha256` and the version
of `Cargo.toml`, the README and LICENSE, and the tests). In a Cargo workspace
(one repository, many plugins) `pnxr plugin new NAME --rust` adds a member to
it. `--locked` refuses a `Cargo.lock` that would change. `pack` adds the zip,
`NAME-VERSION.zip.sha256` and `release.json` (name, version, api, min_pnxr,
file, sha256, commit, Rust and Pairnox versions, the operations used,
`provides` and `requires`), which is what a catalogue entry is made from.

**Tests.** `pnxr test ./my-plugin` runs `tests/cases.json` when it exists:

```json
{
  "fixture": "files",
  "commands": [
    { "command": "sort", "select": ["photo.JPG"],
      "created": ["panel/jpg/photo.JPG"], "removed": [], "output_contains": ["moved 1 file"] },
    { "command": "sort", "select": ["missing.bin"], "error_contains": "not found" }
  ],
  "columns":   [ { "column": "pages", "select": ["a.pdf"], "values": ["3"] } ],
  "functions": [ { "name": "text.stats", "args": ["hello"], "returns": {"words": 1} } ]
}
```

Each case runs in fresh folders (`panel` and `other`), seeded from the
`fixture` folder under `tests/` or from a few sample files, and the files and
output are compared with what it expects; what differs is printed as
`expected:` lines. Commands, panel columns and provided functions are all run.
The test also fails when a command, a column or a function has no case
(`--require-cases` makes a missing `cases.json` fail too, for CI).

**Rhai or WASM?** A Rhai script is one readable file: the right start for
most plugins, and what an assistant writes best. A WASM plugin is Rust (or
any language that builds to `wasm32`) compiled with the SDK, for plugins that
compute a lot; it runs in a sandbox with fuel and an exact memory limit, and
reaches the host only through the same operations. Its `plugin.json` must carry
the `sha256` of `plugin.wasm` (`pnxr plugin build` writes it): the module is
checked against it before each run, so a changed file does not run. The
catalogue lists the plugins built in CI, with that hash, so what you install
is what was built from the source.

### plugin.json

```json
{
  "name": "sort-by-type",
  "version": "1.0.0",
  "description": "Moves the selected files into folders named after their extension",
  "author": "Your Name",
  "license": "MIT",
  "homepage": "https://example.com/sort-by-type",
  "min_pnxr": "0.8.5",
  "api": 2,
  "main": "main.rhai",
  "commands": [
    { "id": "sort", "title": "Sort selected files by type", "short": "SortType", "category": "Files" }
  ],
  "permissions": { "write": ["$PANEL"], "run": ["bsdtar"] },
  "limits": { "memory": 64, "timeout": 120 }
}
```

- `name`: lowercase letters, digits and dashes; unique among installed plugins.
- `version`, `description`: shown in the catalogue. `author`, `license`
  (an SPDX name), `homepage`, `min_pnxr` are optional.
- `api`: the scripting API version the plugin is written for (currently 2). A Pairnox with an older API lists the plugin
  as "requires newer Pairnox". It rises only when a change could break
  plugins.
- `main`: the script (`main.rhai`, the default) or the module (`plugin.wasm`),
  inside the plugin folder. `sha256` is required for a module.
- `commands`: each has an `id` (given to the script as `context.command`),
  a `title`, a `short` name and an optional `category` (`Files`, `Select`, `Navigate`, `View`,
  `Tools`, `Pairnox`; anything else goes under `Plugins`).
- `short`: 1 to 8 characters, no control characters: what the command's
  button says on the bottom bar and in the command list. Without it the first
  word of the title is used, and `pnxr plugin install` and `pnxr test` warn.
- `columns` and `previewers`: panel columns and viewers for kinds of files
  (see the manual, "Panel columns and viewers from plugins"). The contract of a
  column script: it must be fast per file; it is called per batch of up to 50
  files (`context.selection`, one printed line per file, in order), for the
  rows near the cursor first and the rest of the folder later; it is called
  again for a file only if the file changed (modification time or size) or the
  plugin was installed or updated, so the answer must depend only on the file.
  The whole folder is filled, there is no cap of files; keep the work per file
  small (read a header with `read_bytes(path, 0, n)`, not the whole file).
- `events`: commands that start by themselves (see Events below).
- `limits`: memory in MiB and time in seconds.

### Permissions

A plugin starts with no access. `permissions` lists what it asks for, and you
allow it once:

| Field | Meaning |
| --- | --- |
| `read` | locations the plugin may read |
| `write` | locations it may read and change |
| `all` | every file you can reach |
| `run` | programs it may start (`run`) |
| `network` | hosts it may fetch from (`fetch`: https, by name, never local addresses) |
| `events` | it may start by itself when a folder changes (needs your yes) |
| `apis` | functions of other plugins it may call (`text.stats`, or `text.*`) |

Locations are absolute paths or URIs, or placeholders filled in at each run:
`$PANEL` (the active panel's folder), `$OTHER` (the other panel's), `$SELECTION`
(each selected entry) and `$HOME`.

`run` is a list of program names, like `["bsdtar", "7z"]`: bare names, looked
up on your PATH, never paths and never a shell. The permission is shown in
words (“may run: bsdtar, 7z”) and a change of the list asks again. In the
script:

```rhai
let result = run("bsdtar", ["-tf", archive]);
if result.code != 0 { log(result.stderr); }
```

The arguments are a list and reach the program unchanged (spaces and quotes
included). A program that is not in the list is refused; one that is not
installed gives a clear error the script can show. The plugin's time limit
applies, and `cwd` (a folder the plugin may read) can be given as an option.

### Events

A command can start by itself when a folder shown in a panel changes:

```json
"events": [{ "on": "folder-changed", "command": "tidy", "debounce": 1500, "per_minute": 6 }],
"permissions": { "write": ["$PANEL"], "events": true }
```

Local folders are watched; remote ones are looked at every 30 seconds. A
change waits `debounce` milliseconds (at least 200) for more changes, the
handler runs at most `per_minute` times a minute, never twice at once, and
the changes it makes itself do not start it again. It runs without a
window: what it prints goes to the status line, and what it asks (dialogs)
waits its turn like any plugin's. `context.event` tells why (`{ on, path }`).
It only runs after you allowed the plugin, and the permission is shown in
words.

### Functions that plugins provide

A plugin can offer functions to scripts and to other plugins. It lists them in
`apis` and implements each as the command `api:NAME`:

```json
"apis": [{
  "name": "text.stats",
  "summary": "The number of lines, words and characters of a text file.",
  "args": [{ "name": "path", "type": "string" }],
  "returns": "TextStats",
  "version": 1
}]
```

```rhai
if context.command == "api:text.stats" {
    let text = read_text(context.api.args[0]);
    reply(#{ lines: text.split("\n").len(), words: text.split().len(), chars: text.len() });
}
```

`context.api` holds the `name` and the `args` of the call; `reply(value)`
sets the answer (the last call wins; none means `()`). A function can be
written in Rhai or in WASM (`reply` is the operation `reply`).

Another plugin or script calls it:

```rhai
let s = call_api("text.stats", [file.path]);   // #{ lines, words, chars }
let s = call_api("text.stats@1", [file.path]); // at least version 1
```

- **Names.** `namespace.name`: lowercase letters, digits and `_` on both sides.
  Pick a namespace of your own (`exif.read`). A few namespaces are *standard*:
  `api/pnxr-api.toml` declares their functions, a plugin that provides one must
  match it exactly (`text.stats`), and `pnxr plugin build` checks that. `pnxr`
  is reserved.
- **Versions.** A function has its own `version` (1 at first). Raise it for
  an optional argument or a new field of the result; callers can ask for a
  minimum with `name@2` and get `Unsupported` from an older plugin. A change
  that breaks callers needs a new name.
- **Permissions.** The caller names the functions it uses in
  `permissions.apis` (`["text.stats"]` or `["text.*"]`), the user sees them in
  words when allowing it, and a call to any other function fails with
  `PermissionDenied`. The plugin that provides the function must be allowed too
  (`NotFound` when no installed plugin provides it, `PermissionDenied` when you
  have not allowed the provider yet). The function runs with its provider's own
  permissions, **narrowed to what the caller may touch as well**: a plugin that
  can read only `$PANEL` cannot make `text.stats` read the other panel, even
  though `text-tools` may read both. Programs and hosts a provider may use stay
  its own. Your own scripts (from the Scripts window) may call any function of
  an allowed plugin; `pnxr run --allow-api NAME` does the same on the command
  line.
- **Limits.** Calls nest at most 4 deep. The provider has its own limits;
  the caller waits for it. A provider's error reaches the caller as an error it
  can catch (`try { .. } catch (e) { e.code }`).
- **Checks.** `pnxr plugin build` and `pnxr test` check that your functions
  are well-formed, follow a standard namespace's contract, and that every
  literal `call_api("name")` is in `permissions.apis`.

`text-tools` in pairnox-plugins is the small example: it provides `text.stats` and
uses it for its command.

### Dialogs, jobs, the clipboard and the store

A command can ask the user (`alert`, `confirm`, `prompt`, `pick`, `form`),
show progress, put text on the clipboard (it can never read it), open a
folder or select entries in the active panel. Copy, move and delete are
jobs of the queue. Each plugin has a small private store (`store_get`,
`store_set`, up to 1 MiB) for settings that outlive a run. Closing a dialog
cancels the call (the script gets nothing), and the footer of every dialog
says which keys work.

## Developing a plugin with AI

Any AI assistant can write a plugin if it is given the right facts. Pairnox
prints them for you: `pnxr run --types` is the scripting API
reference and `pnxr run --guide` is a guide for AI assistants (what a script
may do, the limits, the mistakes to avoid). Paste both, the prompt below and
what you want, into your assistant (Claude, ChatGPT, a local model, an editor
agent). Pairnox itself does not write plugins and has no button for it: the
Plugins dialog (F1) points here.

Ready-to-paste prompt (replace the last line):

```text
You write a plugin for Pairnox, a dual-pane file manager. A plugin is a
folder with two files: plugin.json (the manifest) and main.rhai (a Rhai
script run in a sandbox).

plugin.json fields: name (lowercase letters, digits, dashes), version,
description, author, license, min_pnxr, api (2), main (default "main.rhai"), commands
(each: id, title, short of 1 to 8 characters, category), optional columns and
previewers, permissions and limits. The script receives the command id in
context.command and the panels and selection in context.

Permissions start empty and are shown to the user, who allows them once:
  read:  locations the plugin may read
  write: locations it may read and change
  all:   every file the user can reach (avoid)
  run:   programs it may start with run (names only, never a shell)
  network: hosts it may fetch from (https, by name)
Locations are paths or the placeholders $PANEL, $OTHER, $SELECTION, $HOME.
Ask for the smallest permissions that work.

The API is in the declarations I paste below (output of `pnxr run --types`)
and the rules in the guide (output of `pnxr run --guide`). Use only what
they define. Do not invent functions. Handle errors and report results with
log or show_results. Keep to the time and memory limits.

Give me: plugin.json, main.rhai, and the command to test it:
  pnxr test ./my-plugin --select FILE --json
Then the steps to install it: pnxr plugin install ./my-plugin

[paste the output of `pnxr run --types` and `pnxr run --guide` here]

What I want the plugin to do: ...
```

Tips:

- **Start from a template.** Give the assistant a small Rhai plugin of
  [pairnox-plugins](https://github.com/dbuffoni/pairnox-plugins) too: it
  explains each part in comments.
- **Test before installing.** `pnxr test ./my-plugin --select photo.JPG --json`
  runs the plugin on sample files in a throwaway folder and reports what it
  printed and which files it created, removed or changed. Paste the report
  back to the assistant when something is wrong.
- **Read the permissions.** The manifest is what you will be asked to allow:
  if the assistant asked for `all` or a broad `write` for a small job, ask for
  a narrower one (`$SELECTION`, `$PANEL`).
- **Small steps.** One command first; columns, viewers and more commands once
  it works.
- **Share it.** Publish a release zip (`pnxr plugin pack`) and list it in a
  catalogue repository (see below), then add the repository in
  Settings > Plugins… (F7) or with `pnxr plugin repo add`.

## Making a repository of plugins

Any Git repository can be a plugin repository. The recommended shape (the one
of pairnox-plugins) is a Cargo workspace with one folder per plugin
and a catalogue:

```
Cargo.toml          (workspace; Rust plugins are members)
plugins/
  tidy/             plugin.json, main.rhai or src/, tests/cases.json, README.md
  rename-photos/
catalog/
  tidy.json         the releases of tidy (see "How the catalogue is read")
  rename-photos.json
```

Releases are tags `NAME-vX.Y.Z`. CI downloads the `pnxr` program of the
Pairnox release (`pnxr-cli-linux-x86_64`, `-windows-x86_64`, `-macos-arm64`
with `SHA256SUMS`), runs `pnxr test --require-cases` and `pnxr plugin pack`,
attaches the zip and `release.json` to the release and adds the entry to
`catalog/NAME.json`. Compatibility with each Pairnox is checked there, by the
operations the module uses, never in the program.

Push it to GitHub and tell people to run:

```sh
pnxr plugin repo add github:you/your-plugins
pnxr plugin install tidy
```

A repository without `catalog/` is still read from the `plugin.json` files
under `plugins/` (installed from Git, at the commit that was read), and may
list plugins that live elsewhere with an optional `plugins/index.json`:

```json
{
  "plugins": [
    {
      "name": "far-away",
      "version": "2.0.0",
      "description": "Lives in another repository",
      "repository": "github:someone/far-away",
      "ref": "v2",
      "subdir": "plugins/far-away"
    }
  ]
}
```

To change a plugin, release a new version: users get it with
`pnxr plugin update`, and the catalogue shows “update available” (and does not
offer an older version than the installed one, unless asked with `--downgrade`).
