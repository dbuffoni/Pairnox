# Pairnox plugin manual

This page is for people who **use** plugins. To write one, see
[plugins.md](../plugins.md); the scripting API is in
[scripting.md](../scripting.md); the rest of the program is in the
[manual](README.md).

## What a plugin is

A plugin adds something to Pairnox: commands in the command list, extra
columns in a panel, viewers for file types, functions other plugins can use,
or a handler that runs by itself when a folder changes. A plugin is a folder
with a `plugin.json` and a main file, a Rhai script or a WebAssembly (WASM)
module, and runs in a sandbox: it can only touch what you allowed.

Plugins do not come with Pairnox. They live in the official repository
[pairnox-plugins](https://github.com/dbuffoni/pairnox-plugins), which
Pairnox knows already, and in any repository you add. Pairnox works the same
without any of them.

## Installing

Open **Settings > Plugins…** (or **Ctrl+Shift+P** and "Browse and install
plugins…"). The list shows what the repositories offer. Each row has:

- where the plugin comes from: **Official**, or **Unofficial** with the name
  of the repository;
- its name and the version on offer;
- a flag: `[installed]`, `[installed, update 1.3.0]`, or `requires newer
  Pairnox` when the plugin needs an operation your Pairnox does not have.

Type to filter the list. The keys:

| Key | What it does |
| --- | --- |
| Enter | Installs or updates the plugin under the cursor |
| Delete | Uninstalls it, after a question |
| F3 | Shows its commands and the permissions it asks for |
| F5 | Reads the repositories again |
| F7 | Lists the repositories (and the address of the official one) |
| F1 | Explains the list |

The list stays open while a plugin installs. The row says `installing…`, then
shows the new state, or `failed:` and the reason. A plugin that is already
installed from another repository is replaced only after a question that
names both places.

From the command line:

```sh
pnxr plugin available                  # what the repositories offer
pnxr plugin available --search rename  # filter by name or description
pnxr plugin install text-tools         # by name
pnxr plugin install ./my-plugin        # from a folder
pnxr plugin install github:me/tools    # from Git
pnxr plugin list                       # what is installed, and from where
pnxr plugin update                     # newer versions of everything installed
pnxr plugin remove text-tools
```

A release is downloaded, checked against the sha256 the repository gives and
unpacked into place in one step; one that does not match is refused. An older
version is never installed over a newer one unless you say
`--downgrade`.

## Permissions

A plugin starts with no access. The first time one of its commands runs,
Pairnox shows what its manifest asks for, in words, and you allow it or not.
An update that asks for more asks again. What a plugin may ask for:

- to **read** or to **write** certain places: your selection, the active
  panel's folder, the other panel's folder, your home, or all files;
- to **run** named programs (never a shell, never a path);
- to **fetch** from named hosts over https (never local addresses);
- to **start by itself** when a folder changes;
- to **call functions** of other plugins.

Say no to anything you do not understand. F3 in the plugins list shows the
same words before you install.

## Using a plugin

- **Commands.** A plugin's commands are in the command list (**F9**) as
  `Category/Command`, in the category its manifest names or in **Plugins**.
  **Ctrl+Shift+P** lists only the plugin commands. Each can have a shortcut: press
  **Ctrl+K** on it in the list. No plugin command has a key until you give it
  one.
- **Columns.** A plugin can add a column to the panels (for example the pages
  of a PDF). It appears before the size; the window leaves out the ones that
  do not fit when a panel is narrow or the font is large.
- **Viewers.** A plugin can show a file type its own way in **F3** and in
  the quick view (for example a CSV as a table).
- **Results.** A command that finds files shows them in a list you can sort
  and mark, and act on like any selection.
- **Dialogs.** What a plugin asks you (a message, a yes or no, a text, a
  choice, a form, a progress bar) is Pairnox's own dialog, with the plugin's
  name in the title, so you know who is asking.
- **By itself.** A plugin with an `events` entry runs a handler when a folder
  shown in a panel changes, for example to tidy it. It needs your yes for
  that, it runs at most a few times a minute, and what it prints goes to the
  status line.

Before running a plugin on real files, you can try it on sample files:

```sh
pnxr test ./my-plugin
```

It runs in a throwaway folder and lists what the plugin printed and which
files it created, removed and changed.

## Repositories

A repository is a Git repository with a catalogue of plugins. The official one
is built in. To add your own, press **F7** in the plugins list, or:

```sh
pnxr plugin repo add github:me/my-plugins   # asks to confirm
pnxr plugin repo list
pnxr plugin repo remove github:me/my-plugins
pnxr plugin repo official off               # hide the official one
```

Adding a repository asks for a confirmation that names it, because its
plugins run code (still behind the permissions you grant to each one).
Removing a repository does not uninstall its plugins. The lists are kept on
your machine, so browsing works offline; they are fetched again at most once
a day. A list older than a week says so.

The repositories are in the settings file:

```toml
[plugins]
official = true
catalog_url = ""        # empty: the built-in address, for a mirror put its address

[[plugins.repositories]]
url = "https://github.com/me/my-plugins.git"
reference = "v2"        # optional: a branch or tag
```

## When something goes wrong

- **`requires newer Pairnox`**: the plugin uses an operation your version does
  not have. Update Pairnox.
- **`withdrawn: reason`**: the author pulled that version. Update, or remove
  the plugin.
- **A plugin does nothing or fails**: run its command again from F9 to see the
  message, or `pnxr test` it. The plugin's own page in its repository is the
  place to report a bug.
- **A plugin you no longer want**: Delete in the plugins list, or `pnxr plugin
  remove NAME`.
