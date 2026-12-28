# Writing Pairnox scripts and plugins

This guide is for people and for AI coding assistants (Claude Code and
others). Save it next to your scripts as `AGENTS.md` or `CLAUDE.md`:

```sh
pnxr run --guide > AGENTS.md
pnxr run --types > api.rhai
```

Scripts are written in [Rhai](https://rhai.rs): a small language that looks
like JavaScript or Rust, and runs inside Pairnox with nothing to install.

## The loop

1. Read `api.rhai` (`pnxr run --types`): it is the whole API.
2. Write the script (`.rhai`) or the plugin (a folder with `plugin.json`).
3. Run `pnxr test TARGET --json` and read the report.
4. Fix and repeat until `"passed": true`. Then try it on real files.

`pnxr test` never touches your files. It makes a temporary folder with
`panel/` (the active panel, filled with sample files or a copy of
`--fixture DIR`) and `other/` (the other panel, empty), runs the script
there and reports:

- `checks`: `manifest` and `api` (plugins), `syntax` (the script is compiled:
  a misspelt name is reported with its line).
- `runs`: one per script, or per plugin command: `passed`, `error`,
  `output` (what `print` and `log` printed), `ui` (the dialogs it asked for),
  and the files `created`, `removed` and `changed`, relative to the test
  folder (`panel/jpg/photo.JPG`).
- `notes`: plugin permissions the test did not grant.

Useful options: `--fixture DIR` (your own sample files), `--command ID`
(one plugin command), `--select NAME` (only some entries are selected;
default: all of `panel/`), `--answers FILE` (answers to the dialogs, a JSON
list, one per dialog that asks), `--keep` (keep the folder to look at it),
`-- ARGS` (a script's `args`; `$PANEL` and `$OTHER` are the test folders;
default: `$PANEL`). The exit status is 0 when everything passed.

Check the report against what the script should do: a passing run that
created nothing, or changed files it should not, is still wrong.

## The language in one minute

```rhai
// A comment. Variables: let. Constants: const.
let name = "report";
let n = 3;                      // integers; 7 / 2 is 3, 7.0 / 2 is 3.5
let items = [1, 2, 3];          // lists
let info = #{ kind: "file", size: 10 };   // maps: info.kind, info["size"]

if n > 2 { log("big"); } else { log("small"); }   // no parentheses needed
for x in items { log(x); }
for i in 0..n { log(i); }       // 0, 1, 2
while n > 0 { n -= 1; }

fn double(x) { x * 2 }          // the last expression is the result
log(`name is ${name}`);         // backticks interpolate ${...}
let big = items.filter(|x| x > 1).map(|x| x * 10);   // closures: |x| ...
```

Things that surprise people:

- **`print` takes one value**; use `log(a, b)` to print several, or a
  backtick string: ``log(`${a} ${b}`)``.
- **`trim()` and `replace(a, b)` change the string in place and return
  nothing**: write `s.trim();`, not `s = s.trim()`. `to_lower()`, `to_upper()`
  and `sub_string()` return a new string. Copy first when you need both.
- **A `fn` sees only its parameters**, not the variables or constants outside
  it (`args`, `panel`, ... must be passed in). Write the main logic at the
  top level.
- There is no `++` or `--`: write `n += 1;`.
- `default` is a reserved word: do not use it as a key of a map.
- Lists have no `join`: use `items.join(", ")` (provided) on lists of text.
  `items.len()`, `items.push(x)`, `items.sort()`, `items.contains(x)`.
- Text: `s.len()`, `s.contains("x")`, `s.starts_with("x")`, `s.ends_with("x")`,
  `s.sub_string(start, length)`, `s.split(",")` (a list), `s.to_lower()`.
- Numbers as text: `n.to_string()`; text as number: `"12".parse_int()`.
- `try { ... } catch (e) { ... }` catches errors; `throw "message"` fails the
  script with a message.

## The API

Every function is global: no `import`. They are all in `api.rhai`; here is
the shape of it.

```rhai
// Put the photos of the active panel in a folder per year.
for photo in panel.files().filter(|f| ["jpg", "png"].contains(f.ext.to_lower())) {
    let year = format_date(photo.modified ?? now(), "YYYY");
    photo.move_to(panel.dir(year).make());
    log(`${photo.name} to ${year}`);
}
```

- **Where you are**: `panel`, `other` (folders; `()` outside the panels),
  `selection` (files and folders), `args` (the arguments), `context` (a map
  with `command`, `panel`, `other`, `selection`, `results`).
- **Objects**: `file(path)`, `dir(path)`. A file has `.name`, `.stem`, `.ext`,
  `.size`, `.modified` (milliseconds, or `()`), `.dir`, `.path`, and `text()`,
  `lines()`, `json()`, `write(text)`, `write_json(value)`, `append(text)`,
  `copy_to(folder)`, `move_to(folder)`, `rename_to(name)`, `remove()`. A folder has `list()`, `files()`, `dirs()`, `all()`, `file(name)`,
  `dir(name)`, `make()`, `copy_to(folder)`, `move_to(folder)`, `rename_to(name)`,
  `remove()` and the same
  `.name`, `.path`, `.dir`, `.size`.
- **Plain functions** (the same operations over paths as text): `list`,
  `stat`, `exists`, `read_text`, `read_bytes`, `write_text`, `write_bytes`,
  `mkdir`, `rename`, `remove`, `copy(sources, folder[, #{conflict: "skip"}])`,
  `job(kind, #{sources, destination, conflict, trash, format, level, password})`
  (kind: copy, move, delete, pack or unpack; returns `#{done, skipped, failed, bytes}`),
  `run(program, args)`, `show_results(map)`, `join`,
  `basename`, `dirname`, `call_api("namespace.name", [args])` (a function another
  plugin provides; needs its name in `permissions.apis`), `reply(value)` (the
  answer of a function this plugin provides, run as the command
  `api:namespace.name` with the call in `context.api`).
- **Helpers that run natively** (use them instead of loops over many files):
  `sort_by(items, |x| key)`, `group_by(items, |x| key)`, `unique(items)`,
  `slug(text)`, `pad(7, 3)`, `today()`, `now()`, `random(max)`, `format_date(ms, "YYYY-MM-DD")`.
- **Messages**: `log(...)`, `warn(text)`, `progress(done, total)`, `status(text)`.
- **Dialogs**: `alert(text)`, `confirm(text)`, `prompt(label)`,
  `pick(title, items)`, `form(spec)`. They show the real dialog of the
  program; in `pnxr test` and `pnxr run` they take answers from `--answers`
  or the safe default (no, the proposed text, nothing chosen). A dialog
  returns `()` when the user cancels: check for it.

```rhai
// Ask before removing.
let names = selection.map(|f| f.name);
if confirm(`Remove ${names.len()} files?`, #{ destructive: true }) {
    for f in selection { f.remove(); }
}
```

## Rules of the runtime

- One file, no `import`, no `eval`, no network and no processes except the
  ones a plugin was granted with `run`. Scripts can use only the API above
  and the Rhai standard library.
- Locations are strings: local paths (relative to the active panel's
  folder) or URIs (`sftp://host/dir`, `s3://bucket/key`,
  `zip:///a.zip!/inside`). Build them with `join`, `basename`, `dirname`;
  entries from `list` carry a ready `path`.
- A script may only touch the locations it was granted. A refusal fails with
  the code `PermissionDenied`. Every error has a stable `code`
  (`PermissionDenied`, `NotFound`, `Conflict`, `WrongKind`, `Unsupported`,
  `InvalidArgument`, `Cancelled`, `Failed`): match on `e.code`, never on the
  message.
  ```rhai
  try { remove("old.txt"); } catch (e) { if e.code != "NotFound" { throw e; } }
  ```
- `remove` removes a file or an empty folder (a folder object's `remove()`
  empties it first). `rename` works within one location; across locations use
  `copy`, then `remove`. `copy` reports problems in its result (`failed`)
  instead of failing.
- Limits: strings, lists and maps have a size limit, recursion is limited, a
  script runs at most the time its manifest says, and the user can stop it.
  Heavy work belongs to the native helpers (`sort_by`, `group_by`,
  `copy`), not to loops over thousands of entries.

## Scripts

Run with `pnxr run script.rhai --allow-write LOCATION -- ARGS`. Read arguments
from `args`. In `pnxr test` the script may change everything in the test
folder. A script starts with comment lines the Scripts window reads
(`// title:`, `// description:`, `// category:`, `// short:`). A script that needs
more or less than the default (change the active panel's folder, read the other
panel's folder, call any plugin; no programs, no network) says so with
`// privileges: read=other, write=panel, run=bsdtar+git, net=api.example.com, api=*`
(`read`/`write`: `none`, `panel`, `other`, `any`; the others are names joined with
`+`, or `none`). Test it with `pnxr run script.rhai --privileges --panel DIR`.

```rhai
// title: Remove empty files
// description: Removes the empty files of the folder given after the script's name.
// Use the folder given on the command line, or the active panel.
let folder = if args.len() > 0 { dir(args[0]) } else { panel };
for f in folder.files() {
    if f.size == 0 {
        f.remove();
        log(`removed ${f.name}`);
    }
}
```

## Plugins

A folder with `plugin.json` and the script (`main`, default `main.rhai`).
Plugins that need more than a script can be compiled to WASM (`main`:
`plugin.wasm`; see `docs/plugins.md`).

```json
{
  "name": "sort-by-extension",
  "version": "1.0.0",
  "api": 2,
  "description": "Moves the selected files into folders named after their extension",
  "main": "main.rhai",
  "commands": [
    { "id": "sort", "title": "Sort selected files into folders by type", "short": "SortType", "category": "Files" }
  ],
  "permissions": { "write": ["$PANEL"] },
  "limits": { "memory": 64, "timeout": 120 }
}
```

- `name`: lowercase letters, digits and dashes. Command ids are unique.
- `api`: the version of this API the plugin was written for (2). It is not a
  gate: the plugin runs when every operation it uses exists unchanged in the
  Pairnox; otherwise the catalogue lists it as "requires newer Pairnox".
- `short`: a name of 1 to 8 characters for the bottom bar's function-key
  button. Give every command one; without it the first word of the title is
  used and `pnxr test` warns.
- `category` (optional): `Files`, `Select`, `Navigate`, `View`, `Tools`,
  `Pairnox`; anything else, or none, means `Plugins`.
- `shortcut`, `fkey` (optional): default keys of the command: a standard
  shortcut such as `Ctrl+Shift+I`, and a function key (`F1` to `F10`, with
  `Shift+` or `Ctrl+`). They are only defaults: whatever the user sets in the
  settings wins.
- `permissions`: `read` and `write` lists of `$PANEL`, `$OTHER`,
  `$SELECTION`, `$HOME`, absolute paths or URIs, or `"all": true`; `run`:
  program names. Ask for as little as possible. `pnxr test` grants only
  `$PANEL`, `$OTHER` and `$SELECTION`.
- The script reads `context` (`command` is the id of the command that was
  chosen), `panel`, `other` and `selection`.

A command that finds files can hand them over as a list with
`show_results(#{ title, columns, rows, actions })` when `context.results`
is true (the window and the terminal; print a text report otherwise). The
list is sorted and marked by the user (`a` marks all rows but those with
`keep: true`); Delete moves the marked files to the trash after the usual
question, and each action runs one of the plugin's own commands with the
marked files as `selection`. The plugins of
https://github.com/dbuffoni/pairnox-plugins are living examples.

Install and use: `pnxr plugin install FOLDER`, then Ctrl+X or F9 in the
interface, or `pnxr plugin run NAME COMMAND --panel DIR FILES...`.
