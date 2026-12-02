# Plugins

A plugin adds commands, panel columns or viewers to Pairnox. It is a
folder with a `plugin.json` and a TypeScript script. This page explains how to
install plugins, how to write one, and how to publish your own repository of
plugins. The scripting API itself is in [scripting.md](scripting.md)
(`pnxr run --types` prints it, `pnxr run --guide` prints a guide for AI
assistants).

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

Copy [`plugins/random-file`](../plugins/random-file), a template that explains
every part in comments, and try it with `pnxr test`:

```sh
pnxr test ./my-plugin --select photo.JPG --json
```

### plugin.json

```json
{
  "name": "sort-by-type",
  "version": "1.0.0",
  "description": "Moves the selected files into folders named after their extension",
  "author": "Your Name",
  "license": "MIT",
  "homepage": "https://example.com/sort-by-type",
  "min_pnxr": "0.4.0",
  "api": 1,
  "main": "main.ts",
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
- `api`: the scripting API version the plugin is written for (1 when missing,
  `pnxr.apiVersion` in a script). A Pairnox with an older API lists the plugin
  as "requires newer Pairnox". It rises only when a change could break
  plugins (ADR 0066).
- `main`: the script, inside the plugin folder (default `main.ts`).
- `commands`: each has an `id` (given to the script as `pnxr.context.command`),
  a `title`, a `short` name and an optional `category` (`Files`, `Select`, `Navigate`, `View`,
  `Tools`, `Pairnox`; anything else goes under `Plugins`).
- `short`: 1 to 8 characters, no control characters: what the command's
  button says on the bottom bar and in the command list. Without it the first
  word of the title is used, and `pnxr plugin install` and `pnxr test` warn.
- `columns` and `previewers`: panel columns and viewers for kinds of files
  (see the manual, "Panel columns and viewers from plugins").
- `limits`: memory in MiB and time in seconds.

### Permissions

A plugin starts with no access. `permissions` lists what it asks for, and you
allow it once:

| Field | Meaning |
| --- | --- |
| `read` | locations the plugin may read |
| `write` | locations it may read and change |
| `all` | every file you can reach |
| `run` | programs it may start (`pnxr.run`) |

Locations are absolute paths or URIs, or placeholders filled in at each run:
`$PANEL` (the active panel's folder), `$OTHER` (the other panel's), `$SELECTION`
(each selected entry) and `$HOME`.

`run` is a list of program names, like `["bsdtar", "7z"]`: bare names, looked
up on your PATH, never paths and never a shell. The permission is shown in
words (“may run: bsdtar, 7z”) and a change of the list asks again. In the
script:

```ts
const result = await pnxr.run("bsdtar", ["-tf", archive]);
if (result.code !== 0) pnxr.print(result.stderr);
```

The arguments are a list and reach the program unchanged (spaces and quotes
included). A program that is not in the list is refused; one that is not
installed gives a clear error the script can show. The plugin's time limit
applies, and `cwd` (a folder the plugin may read) can be given as an option.

## Developing a plugin with AI

Any AI assistant can write a plugin if it is given the right facts. Pairnox
prints them for you: `pnxr run --types` is the scripting API as TypeScript
declarations and `pnxr run --guide` is a guide for AI assistants (what a script
may do, the limits, the mistakes to avoid). Paste both, the prompt below and
what you want, into your assistant (Claude, ChatGPT, a local model, an editor
agent). Pairnox itself does not write plugins and has no button for it: the
Plugins dialog (F1) points here.

Ready-to-paste prompt (replace the last line):

```text
You write a plugin for Pairnox, a dual-pane file manager. A plugin is a
folder with two files: plugin.json (the manifest) and main.ts (a TypeScript
script run in a sandbox with a global `pnxr` object).

plugin.json fields: name (lowercase letters, digits, dashes), version,
description, author, license, min_pnxr, api (1), main (default "main.ts"), commands
(each: id, title, short of 1 to 8 characters, category), optional columns and
previewers, permissions and limits. The script receives the command id in
pnxr.context.command and the panels and selection in pnxr.context.

Permissions start empty and are shown to the user, who allows them once:
  read:  locations the plugin may read
  write: locations it may read and change
  all:   every file the user can reach (avoid)
  run:   programs it may start with pnxr.run (names only, never a shell)
Locations are paths or the placeholders $PANEL, $OTHER, $SELECTION, $HOME.
Ask for the smallest permissions that work.

The API is in the declarations I paste below (output of `pnxr run --types`)
and the rules in the guide (output of `pnxr run --guide`). Use only what
they define. Do not invent functions. Handle errors and report results with
pnxr.print or pnxr.showResults. Keep to the time and memory limits.

Give me: plugin.json, main.ts, and the command to test it:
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
    main.ts
    README.md        (optional)
  rename-photos/
    plugin.json
    main.ts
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
