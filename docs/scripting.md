# Scripts and plugins

Pairnox runs scripts written in [Rhai](https://rhai.rs) (a small language
that looks like JavaScript or Rust) and compiled plugins built to WebAssembly
(WASM): nothing else to install. Both use **one** API, written once in Rust
(`pnxr-host`, declared in `api/pnxr-api.toml`), so a script and a
plugin see the same functions, locations, providers and copy engine as the
panels. They work the same on local folders, SFTP, S3, WebDAV, SMB, agents
and inside archives.

The server build of `pnxr` (for `pnxr agent` and `pnxr serve`) does not include
scripts.

## Scripts: `pnxr run`

```sh
pnxr run --types > api.rhai           # the whole API, for you or your assistant
pnxr run tidy.rhai --allow-write ~/Downloads -- ~/Downloads --dry-run
```

A script starts with **no access** to files. Grant it locations:

| Flag | Grants |
| --- | --- |
| `--allow-read LOCATION` | reading below the location (repeatable) |
| `--allow-write LOCATION` | reading and changing below it (repeatable) |
| `--allow-all` | everything you can reach |
| `--memory MIB` | memory limit (default 512) |
| `--timeout SECONDS` | time limit (default none) |

Arguments after `--` are `args`. A refused access raises a `PermissionDenied`
error the script can catch.

```rhai
for entry in list(args[0]) {
  if entry.kind == "file" && entry.size == 0 {
    remove(entry.path);
    log(`removed ${entry.name}`);
  }
}
```

### Archives

Packing and unpacking are jobs of the queue; looking inside an archive is
reading, so the file functions work on it:

```rhai
pack(["photos", "notes.txt"], "backup.zip");              // format by the name
pack(["photos"], "backup.7z", #{ level: 9, password: "secret" });
unpack("backup.zip", "restored");                         // #{ conflict: "skip" } and password too
let inside = archive_path("backup.zip");                  // the path of the archive's root
for e in list(inside) { print(e.name); }                  // the entries, without unpacking
let text = read_text(archive_path("backup.zip", "notes.txt"));
```

`pack`, `unpack` and `archive_path` are in the API next to `job`; they need
the same `write` permission as `copy` (and `read` on the archive for the
listing).

`read_bytes(path, offset, length)` reads only a range (both optional; at most
16 MiB; past the end gives the bytes that exist; negative values are
`InvalidArgument`), so a header can be read from a file of any size.
`hash(path, algorithm, offset, length)` answers the lowercase hex digest of a
file, streamed with constant memory (local or remote); `algorithm` is `blake3`
(default), `xxh3` or `sha256`, and a range can be hashed. It needs `read`, like
`read_bytes`, and stops when the script is stopped. Both are additive: existing
scripts and plugins run unchanged (API 2). In Rust plugins: `fs::read_range` and
`fs::hash`.

The operations (the names are the spec's in snake_case, `read_text` for
`readText`): `print`, `list`, `stat`, `exists`, `read_text`, `read_bytes`, `hash`,
`write_text`, `write_bytes`, `mkdir`, `rename`, `remove`, `copy`, `move`,
`delete` and `job` (jobs of the queue: they show in the jobs window and can be
cancelled there; `job("pack", #{sources: [...], destination: "x.zip"})` also
packs, `"unpack"` extracts, and every kind returns what it did: `done`,
`skipped`, `failed` and `bytes`), `run` (programs named in `permissions.run`), `fetch` (hosts named in
`permissions.network`), `store_get`/`store_set`/`store_remove` (a small store
each plugin has for itself), and, when a window is there, the dialogs `alert`,
`confirm`, `prompt`, `pick`, `form`, `progress`, `status`, `set_clipboard`,
`navigate`, `select` and `show_results`. `join`, `basename` and `dirname`
work on paths. `pnxr run --types` lists every one with its arguments, and
[`crates/pnxr-rhai/GUIDE.md`](../crates/pnxr-rhai/GUIDE.md) is the guide.

Every error of these functions has a stable `error.code`: `PermissionDenied`,
`NotFound`, `Conflict`, `WrongKind`, `Unsupported`, `InvalidArgument`,
`Cancelled` or `Failed`. Match on the code; the message is for people.

```rhai
try { read_text("notes.txt"); }
catch (e) { if e.code != "NotFound" { throw e; } }
```

## Plugins

A plugin is a folder with a `plugin.json` and a main file: a Rhai script
(`main.rhai`) or a WebAssembly module (`plugin.wasm`, built from Rust with
the SDK `pnxr-sdk`). See [plugins.md](plugins.md) for the manifest, the
permissions, events, `pnxr plugin new/build/pack` and the catalogue. For
examples see the plugins of
[pairnox-plugins](https://github.com/dbuffoni/pairnox-plugins) (Rhai and Rust/WASM).

```sh
pnxr plugin install ./my-plugin
pnxr plugin list
pnxr plugin allow my-plugin      # or answer the question at first use
pnxr plugin run my-plugin sort --panel ~/Downloads ~/Downloads/*.jpg
```

Each command is in the command list (F9) as `Category/Title`. `category`
is optional: one of the built-in categories (`Files`, `Select`, `Navigate`,
`View`, `Tools`, `Pairnox`) puts it among those commands; without it,
or with another name, it goes under `Plugins`. Any command can get a
shortcut there (Ctrl+K); it is saved in `[keys]` as
`"plugin.NAME.COMMAND" = ["Shift+F9"]`.

Scripts you put in the `scripts` folder of the data folder
(`~/.local/share/pairnox/scripts` on Linux, or `$PNXR_DATA_DIR/scripts`)
are commands of the `Scripts` category, with shortcuts stored as
`"script.FILE" = [...]`. They run like a script from a panel: they may change
the active panel's folder and read the other one.

**Settings > Scripts…** (F9, "Scripts") manages them: Enter runs, F4 edits,
Ctrl+N creates, Ctrl+A creates with the AI, Delete removes (the file goes to
`scripts/.removed`). A script describes itself in its first comment lines:

```rhai
// title: Date prefix
// description: Adds the date to the names
// category: Files
// short: DatePfx
// id: date-prefix.rhai
// privileges: read=other, write=panel, run=none, net=none, api=*
```

`id` is the file name when the script was first saved; it stays when the
file is renamed, so shortcuts keep working. The edit form has Code, Metadata,
Privileges and Sandbox test tabs; Ctrl+T tests the code like `pnxr test`.

### Script privileges

The optional `privileges` line says what the script may do. It is your own file,
so whoever writes the script writes the line too; check it when a script comes
from somewhere else (the Privileges tab of the editor shows it). A script cannot
change it: the line is read once, when the script starts.

| Switch  | Values                                          | Without a line |
| ------- | ----------------------------------------------- | -------------- |
| `read`  | `none`, `panel`, `other`, `any`                 | `other`        |
| `write` | `none`, `panel`, `other`, `any` (write, rename, move, delete, pack, unpack) | `panel` |
| `run`   | programs by bare name, joined with `+`, or `none` | `none`       |
| `net`   | hosts (`api.example.com`, `*.example.com`) joined with `+`, or `none` | `none` |
| `api`   | plugin functions (`text.*`, `*`) joined with `+`, or `none` | `*` |

`panel` and `other` are the folders of the panels the script was started on. What
a script may change it may read. `read=any` needs `write=any`, because the host
has one switch for every file; a line with a switch that is not named turns it
off. A refused call says "Allow it in the script's Privileges tab".
`pnxr run script.rhai --privileges --panel DIR --other DIR` gives the script
the same permissions from the command line.

In the terminal UI and the window, **Ctrl+Shift+P** (Tools, "Plugins and
scripts…") lists the plugin commands, and offers to run the `.rhai`
file under the cursor (it may change the folder it is in, after a
confirmation). The first time a plugin runs you are asked to allow what its
manifest requests; an update asking for more asks again.

In a plugin, `context` holds the command id, both panels' folders, the
selection and, for an event handler, what happened (`context.event`).

## Testing, and writing with an AI assistant

`pnxr test` tries a script or a plugin without touching your files. It makes
a temporary folder with `panel/` (sample files, or a copy of
`--fixture DIR`) and `other/` (empty), runs the script there, or each
plugin command, and reports:

- checks: the manifest, the syntax and the API (every call exists in the
  declared version and has the permission it needs);
- for each run: whether it passed, the error, what it printed, the dialogs
  it asked for, and the files it created, removed and changed.

```sh
pnxr test tidy.rhai                                  # pnxr.args = [the test panel]
pnxr test tidy.rhai --fixture ./samples -- '$PANEL' --dry-run
pnxr test ./my-plugin --select photo.JPG --json
```

A script may change anything in the test folder. A plugin gets what its
manifest asks for `$PANEL`, `$OTHER` and `$SELECTION` (filled in with the
test folders and `--select`, default all of `panel/`); other locations are
not granted and are listed as notes. `--json` prints the report for
programs, `--keep` keeps the folder, and the exit status is 0 only when
everything passed.

This is what lets an AI coding assistant (Claude Code, for example) write
scripts and plugins on its own: give it the API and the guide,

```sh
pnxr run --types > api.rhai
pnxr run --guide > AGENTS.md     # or CLAUDE.md
```

ask for the script, and it writes it, runs `pnxr test --json`, reads what
went wrong or what changed, and fixes it until it passes.

## `pnxr ai`: scripts written by Claude

Pairnox can also do this loop itself, with your Anthropic API key:

```sh
echo "$KEY" | pnxr ai key        # once; or set ANTHROPIC_API_KEY
pnxr ai new "move files older than 30 days into a folder named old"
pnxr ai new --plugin "count the lines of the selected text files"
```

`pnxr ai new` sends the description, the guide and the API to Claude
(`claude-opus-5-5` unless `--model` says otherwise), tests the answer with
`pnxr test`, and sends the report back when it fails, up to `--tries` times
(default 3). Each try is one API request, billed to your key.

- A script that passes is saved in your scripts folder, so it is a command
  of the `Scripts` category (F9). A plugin is installed; like any plugin it
  asks for its permissions the first time it runs.
- `--out PATH` saves it elsewhere instead, `--fixture DIR` tests it on your
  own sample files, `--force` replaces one with the same name.
- If no try passes, nothing is saved and the drafts are kept in a
  temporary folder, named in the error.
- In the terminal UI and the window: F9, **Scripts…**, then Ctrl+A asks what
  the script should do and runs `pnxr ai new --draft` with it. `--draft`
  prints the script as JSON (`name`, `code`, `summary`, `passed`, `report`)
  and saves nothing; `--current FILE` sends an existing script to be
  changed. A request a script cannot do answers `unsupported` with an
  `alternative`.

`pnxr ai rename "date first, as YYYY-MM-DD" FILES...` does the same for the
multi-rename: Claude writes the rule (template, find/replace or regex, case,
counter) from the description and the file names (only the names are
sent), Pairnox checks it on the files and sends errors back, and
prints the rule as an `pnxr rename` command line with the new names (names
that already belong to other files are marked; `--json` lists them as
`conflicts`). It renames nothing. `pnxr ai template "DESCRIPTION" NAMES...`
writes the readable Multi-rename template (`photo-{counter:3}.{ext lower}`)
the same way, and is what Ctrl+A in the Multi-rename form runs.
`pnxr ai search "DESCRIPTION" NAMES...` fills the Search form the same way
(name, text, size, age and the boxes, each checked) and is what Ctrl+A in
Search runs; with `--json` it prints the form.

A passing test means the script ran without errors on sample files and the
report shows what it changed; read the script before running it on files
that matter. Server builds leave `pnxr ai` out.
