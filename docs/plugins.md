# Plugins

A plugin adds commands, panel columns or viewers to Pairnox. It is a
folder with a `plugin.json` and a main file: a Rhai script or a WebAssembly
module. This page explains how to
install plugins, how to write one, and how to publish your own repository of
plugins. The scripting API itself is in [scripting.md](scripting.md)
(`pnxr run --types` prints it, `pnxr run --guide` prints a guide for AI
assistants). The decisions behind it are in ADR 0068.

## Installing plugins

```sh
pnxr plugin available                    # what the repositories offer
pnxr plugin available --search rename    # filter by name or description
pnxr plugin install random-file          # by name
pnxr plugin install NAME@REPOSITORY      # when two repositories have NAME
pnxr plugin install ./my-plugin          # from a folder
pnxr plugin install github:me/tools --subdir plugins/tidy   # from Git
pnxr plugin update                       # newer versions of what came from Git
pnxr plugin remove NAME
```

`available` marks each plugin **Official** (from the official repository) or
**Unofficial** with the repository it comes from, and says whether it is
installed and whether a newer version is available. The first time a plugin
runs, you are asked to allow what its manifest requests; an update that asks
for more asks again.

In the terminal UI and the window, **Settings > Plugins…** (or Ctrl+X, then
"Browse and install plugins…") is the same list: each row has its origin, name,
catalogue version and a flag (`[installed]` in blue, `[installed, update 1.3.0]`,
or `requires newer Pairnox`). Type to filter. **Enter** installs or updates the
plugin under the cursor, **Delete** uninstalls it (after a question), **F3**
shows its commands and permissions, **F5** reads the repositories again and
**F7** lists them. The dialog stays open while a plugin installs; its row
says `installing…`, then its new state, or `failed: the reason`.

### Repositories

The official repository (the `plugins/` folder of the Pairnox
repository) is built in. Your own are added from the command line:

```sh
pnxr plugin repo add github:me/my-plugins          # asks to confirm
pnxr plugin repo add https://example.com/x.git#v2  # a branch or tag
pnxr plugin repo list
pnxr plugin repo remove https://example.com/x.git#v2
pnxr plugin repo official off                      # hide the official one
```

Adding a repository asks for a confirmation that names it, because its
plugins run code (still behind the permission you grant to each plugin).
Removing a repository does not uninstall its plugins. They are saved in the
settings file:

```toml
[plugins]
official = true

[[plugins.repositories]]
url = "https://github.com/me/my-plugins.git"
reference = "v2"        # optional
```

Lists are kept in the data folder (`plugin-catalog`), so browsing works
offline; they are fetched again at most once a day, or with `--refresh`. The
system's `git` does the fetching.

## Writing a plugin

Start with the tool, which makes the folder for you:

```sh
pnxr plugin new my-plugin            # a Rhai script (main.rhai)
pnxr plugin new my-plugin --rust     # a Rust crate built to WASM
pnxr test ./my-plugin --select photo.JPG --json
pnxr plugin build ./my-plugin        # builds a Rust plugin and checks it against the API
pnxr plugin pack ./my-plugin         # my-plugin-1.0.0.zip and its sha256
```

[`plugins/random-file`](../plugins/random-file) (Rhai) is a template that
explains every part in comments; [`plugins/image-duplicates`](../plugins/image-duplicates)
is a Rust plugin with the SDK (`crates/pnxr-sdk`).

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
- `api`: the scripting API version the plugin is written for (2: API 1 was
  TypeScript and is gone). A Pairnox with an older API lists the plugin
  as "requires newer Pairnox". It rises only when a change could break
  plugins (ADR 0066).
- `main`: the script (`main.rhai`, the default) or the module (`plugin.wasm`),
  inside the plugin folder. `sha256` is required for a module.
- `commands`: each has an `id` (given to the script as `context.command`),
  a `title`, a `short` name and an optional `category` (`Files`, `Select`, `Navigate`, `View`,
  `Tools`, `Pairnox`; anything else goes under `Plugins`).
- `short`: 1 to 8 characters, no control characters: what the command's
  button says on the bottom bar and in the command list. Without it the first
  word of the title is used, and `pnxr plugin install` and `pnxr test` warn.
- `columns` and `previewers`: panel columns and viewers for kinds of files
  (see the manual, "Panel columns and viewers from plugins").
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

`text-tools` in `plugins/` is the small example: it provides `text.stats` and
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

- **Start from a template.** Give the assistant [`plugins/random-file`](../plugins/random-file)
  too: it explains each part in comments.
- **Test before installing.** `pnxr test ./my-plugin --select photo.JPG --json`
  runs the plugin on sample files in a throwaway folder and reports what it
  printed and which files it created, removed or changed. Paste the report
  back to the assistant when something is wrong.
- **Read the permissions.** The manifest is what you will be asked to allow:
  if the assistant asked for `all` or a broad `write` for a small job, ask for
  a narrower one (`$SELECTION`, `$PANEL`).
- **Small steps.** One command first; columns, viewers and more commands once
  it works.
- **Share it.** Put the folder under `plugins/` of a Git repository (see
  below) and add the repository in Settings > Plugins… (F7) or with
  `pnxr plugin repo add`.

## Making a repository of plugins

Any Git repository can be a plugin repository. Put one folder per plugin
under `plugins/`:

```
plugins/
  tidy/
    plugin.json
    main.rhai
    README.md        (optional)
  rename-photos/
    plugin.json
    main.rhai
```

There is no index to maintain: the list is built from the `plugin.json` files.
Push it to GitHub and tell people to run:

```sh
pnxr plugin repo add github:you/your-plugins
pnxr plugin install tidy
```

A repository can also list plugins that live in other repositories, with an
optional `plugins/index.json`:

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

To change a plugin, raise its `version` in `plugin.json` and push: users get it
with `pnxr plugin update`, and the catalogue shows “update available”.
