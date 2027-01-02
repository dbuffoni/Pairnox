# Pairnox manual

Pairnox is a dual-pane file manager for local and remote files. It
comes as:

- **`pnxr-gui`**, a desktop window (Qt 6), shipped as an AppImage on Linux;
- **`pnxr`**, one program that is the terminal interface, a command line for
  scripts, and the agent that runs on servers.

Both interfaces work the same way and share every shortcut, so what you learn
in one works in the other. There are no toolbars or icons: every command is
in the command list (**F9**), where you find it by typing or by category,
and on the keyboard. **F1 shows the main shortcuts** at any time. Every help window has the
same look: a short introduction, the keys in a table with key caps, and notes.

The pictures in this manual come from `scripts/screenshots.sh`, which drives
the real window on a demo folder.

## Contents

1. [Getting started](#getting-started)
2. [Commands (F9)](#commands-f9)
3. [The panels](#the-panels)
4. [Working with files](#working-with-files)
5. [Selecting files](#selecting-files)
6. [The viewer](#the-viewer)
7. [Quick view](#quick-view)
8. [Searching and comparing](#searching-and-comparing)
9. [Synchronizing folders](#synchronizing-folders)
10. [Archives](#archives)
11. [Remote locations](#remote-locations)
12. [Servers: the agent and `pnxr serve`](#servers-the-agent-and-pnxr-serve)
13. [The transfer queue](#the-transfer-queue)
14. [Bookmarks, tabs and history](#bookmarks-tabs-and-history)
15. [Plugins and scripts](#plugins-and-scripts) (and the [plugin manual](plugins.md))
16. [Assistants: `pnxr mcp`](#assistants-pnxr-mcp)
17. [The command line](#the-command-line)
18. [Settings](#settings)
19. [All shortcuts](#all-shortcuts)
20. [Terminal and window](#terminal-and-window)

## Getting started

Start the window with `pnxr-gui` (or the AppImage), or the terminal interface
with `pnxr`. Both take up to two locations, one for each panel:

```sh
pnxr-gui ~/Projects sftp://nas/backup
pnxr ~/Downloads s3://photos/2026
```

Without locations both panels open the current folder. The window also
takes `--size=WIDTHxHEIGHT` to choose its starting size.

![The window at 1280 × 800](images/panels-1280x800.png)

The window adapts to its size; here it is at 800 × 500 and at 1920 × 1080:

| 800 × 500 | 1920 × 1080 |
|---|---|
| ![Small window](images/panels-800x500.png) | ![Large window](images/panels-1920x1080.png) |

## Commands (F9)

**F9** opens the command list: every command of Pairnox, of your
plugins and of your scripts, one per row as `Category/Command`, with its
shortcuts on the right.

![The command list](images/commands.png)

- **Type** to find a command: the list keeps the rows that contain every
  word you typed, in the command or in its category (`files check` finds
  Files/Checksum), the names starting with what you typed first.
  Backspace erases a letter, Ctrl+U or Esc empties the filter.
- **Categories**: the buttons on top (All, Files, Select, Navigate, View,
  Tools, Pairnox, and Plugins and Scripts when you have some) show
  one category only. Left and Right (or Tab) move between them; in the
  window you can also click them.
- **Up/Down**, Page Up/Down, Home/End move; **Enter** (or a click in the
  window) runs the command.
- Every command has two independent keys: **standard shortcuts** (Ctrl+letter,
  Delete... any number, never a function key) and **one function key** (F1 to
  F10, with Shift or with Ctrl: 30 slots) whose button on the bottom bar has a
  **short name**. The list shows both: the function key and its name in the
  first column, the shortcuts in the second.
- **Ctrl+K** gives the highlighted command a shortcut: press the new key
  (Esc cancels; a function key is refused, use Ctrl+F). If another command had
  that key, it loses it and the status line says which one. **Delete** removes
  the command's shortcuts (its function key stays). The change is saved at once.
- **Ctrl+F** gives the command a function key: a list of the 30 slots shows who
  has each one. **Enter** assigns the highlighted slot (the command keeps its
  built-in button name; if another command has the slot you are asked first),
  **Ctrl+N** changes the button name (at most 12 characters, empty restores the
  built-in one), **Delete** removes the function key, **Ctrl+R** restores the
  built-in key and name.
- The bottom bar shows the names of F1 to F10. Hold **Shift** or **Ctrl** (the
  window), or press **Ctrl+F** in the main window (the terminal, which cannot
  see a held key), to show the Shift+F or Ctrl+F row.
- **F1** explains the highlighted command in a sentence or two; F1 or Esc
  hides the explanation.

  ![F1 explains a command](images/commands-help.png)
- **Esc** empties the filter, or closes the list.

![One category](images/commands-category.png)

![Finding a command](images/commands-find.png)

In the window there is no menu bar: this list is the menu. Clicking **F9
Commands** in the bar at the bottom opens it too.

The command **App/About Pairnox** (no shortcut; give it one in the
settings if you like) shows the logo, the version and the commit this build
was made from, the license and where the source is.

## The panels

Each panel lists one folder: an icon, name, size and modification date. The title of
the panel shows the location (your home folder is written `~`); the column
titles show the sort order with an arrow. Folders are bold and end in `/`;
`..` goes up.

- **Tab** switches between the panels. The active panel has a coloured
  border and a strong cursor bar; the other keeps a faint one.
- **Enter** opens a folder (or an archive), **Backspace** goes to the parent.
- **Ctrl+L** goes to any location: a path, `~/…`, or a URI such as
  `sftp://host/dir`.
- **Ctrl+1 / Ctrl+2 / Ctrl+3** sort by name, extension or date; pressing
  the same one again reverses the order. (There is no "sort by size": use
  the disk usage list, **Ctrl+F7**, below.)
- **Ctrl+H** shows or hides hidden files, **Ctrl+R** reloads.
- **Ctrl+S** opens the **quick filter bar** above the active panel and filters
  the listing as you type (`*.pdf`, `report`; `!` leaves names out). It is a bar,
  not a dialog, so the files being filtered stay in sight. Up, Down, PgUp and PgDn
  still move in the list. The bar has two options: **Ctrl+R** reads the text as a
  regular expression (an invalid one filters nothing and shows in red) and
  **Ctrl+T** cycles between files and folders, files only and folders only; both
  can be clicked. **Enter** keeps the filter and closes the bar; **Esc** clears it
  and closes it. While a filter is kept, the line under the panel says
  `filter: … (Esc clears)`, and Ctrl+S opens the bar again with it. The key that
  opens the bar can be changed in the command list (F9) like any other; **F1** in
  the bar explains it.
- **Esc** clears the filter; with no filter it clears the selection (and,
  right after *Compare folders* (F9), the differences it marked in both
  panels).
- **Ctrl+↓** (or **Ctrl+U**) swaps the panels, **Ctrl+↑** opens
  this folder in the other one.
  **Ctrl+←** and **Ctrl+→** open the folder under the cursor in the left or
  right panel (on a file, this panel's folder). With "← goes up, → enters a
  folder" on in the settings, **←** goes to the parent folder and **→** enters
  the folder under the cursor.

### File type icons

Every entry starts with a small icon for its kind: a bold outline in one
colour with no fill, so it stays quiet next to the name. There are icons for
folders and for more than thirty kinds of files, in groups: office documents
(PDF red, Word-like documents blue, spreadsheets green, presentations orange),
text and Markdown, source code, scripts, data and settings files, pictures,
audio, video, archives, 3D models and drawings, fonts, programs and
installers, disc images, keys and certificates, and e-books. The kind comes
from the name's extension and the entry's type, so files on remote locations
have icons too. The terminal interface shows one coloured character per kind
(`▸` folder, `≡` text, `▤` document, `▲` picture…). The setting **Icons for
the kinds of files** (Panels) turns them off.

### Folder sizes and disk usage

A folder shows `<DIR>` instead of a size because counting is slow on big
trees. To see what takes the space, use the disk usage list below.
Files are drawn on the same scale as the folders, so you see at a glance
what takes the space.

**Ctrl+F7** (Disk usage) lists the items of this folder by size, biggest first,
with a bar relative to the biggest, its share of the total and its size. Enter
looks into a folder, Backspace goes up, Esc closes. It works on any location,
including remote ones.

### Disks and partitions

**Ctrl+F8** (Disks and partitions) shows the disks of this computer with their
partitions: name, type (disk, partition, LVM, removable…), size, partition table
(GPT or MBR), file system, a bar with the space used, the free space, where each
one is mounted and its label or model. Enter opens the mount point in the
panel. The list comes from the system's own tools (`lsblk` on Linux, `df` on
macOS, PowerShell on Windows), so nothing needs special rights; what the system
does not tell is shown as `-`.

The line under the panels describes the entry under the cursor (size, date,
permissions, link target) or shows the last message. The bottom row lists
what F1–F10 do, and it follows the keys you hold: with **Shift** down it shows
what Shift+F1…F10 do (`Drives` at F1, `Link` at F7, `Pack` at F5, `Unpack` at F6),
with **Ctrl** or a combination with Shift likewise (Alt does not change the bar), and nothing for the keys that are not bound. In the
window this follows the keyboard live (clicking a label with a modifier held
runs that combination). In the terminal it works only where the terminal
reports Ctrl, Alt and Shift on their own (terminals with the "kitty keyboard
protocol"; Pairnox asks the terminal for it when it starts, and the terminal
says whether it has it).

No built-in command uses Alt: desktops (GNOME keeps Alt+F1, Alt+F5, Alt+F7 and
Alt+F8) and macOS terminals (Option types characters) take those keys for
themselves. The extra commands are on **Shift+F** and **Ctrl+F** keys or on
**Ctrl** and a letter, and no two commands share a key. You can still bind
Alt keys yourself (F9, then Ctrl+K).

**Number keys as function keys.** For keyboards and terminals that cannot send
F1–F10 (some laptops, remote sessions, terminal multiplexers), turn on
*Settings, Keyboard, Number keys as function keys*: in the file panels **1** to
**9** act as F1 to F9 and **0** as F10, and the bottom bar writes the numbers
instead of `F1`…`F10`. Only the plain keys count (not with Shift or Ctrl), and
only in the file panels: text fields (names, masks, the filter, the AI box,
forms, the editors) and the search always get the digits you type. A number you
bound to a command yourself keeps that command. The setting is off by default
and is part of the exported settings.

### If a key does nothing in the terminal

A terminal that lacks the **kitty keyboard protocol** sends the same bytes for
some keys: Ctrl+Shift+letter is Ctrl+letter, Ctrl+Tab is Tab, Ctrl+Enter is
Enter, and Ctrl with a digit or a punctuation mark sends nothing at all. Pairnox
asks the terminal for the protocol at start; when the terminal does not have it,
Pairnox says so once (the first time only) and these keys do not work there:

| Key | Command |
|---|---|
| `Ctrl+Shift+N` | New text file… |
| `Ctrl+Shift+E` | Retry the failed operation as administrator |
| `Ctrl+Enter` | Open with system application |
| `Ctrl+Shift+D` | Bookmark this folder |
| `Ctrl+Shift+B` | Bookmark this folder with the other panel's |
| `Ctrl+Tab` | Next tab |
| `Ctrl+Shift+Tab` | Previous tab |
| `Ctrl+Shift+S` | Tabs or stacked panels |
| `Ctrl+Shift+Up` | Open this folder in a new panel of the other side |
| `Ctrl+Shift+Left` | Open folder in a new left panel |
| `Ctrl+Shift+Right` | Open folder in a new right panel |
| `Ctrl+Shift+F` | Flat (branch) view |
| `Ctrl+1` | Sort by name |
| `Ctrl+2` | Sort by extension |
| `Ctrl+3` | Sort by date |
| `Ctrl+Shift+G` | Git actions… |
| `Ctrl+Shift+P` | Plugins and scripts… |
| `Ctrl+,` | Settings… |

The window (Qt) has no such limit. In the terminal you can:

- press **F9** for the command list and run any command by name;
- press **Ctrl+K** in the command list to give a command another key (a function
  key, Shift+F or Ctrl+F key, or a Ctrl+letter);
- turn on *Settings, Keyboard, Number keys as function keys* to get F1–F10 on 1–0.

Terminals that have the protocol: kitty, WezTerm, Ghostty, foot, Alacritty
(0.13 and later), iTerm2 (when "Report keys using CSI u" is on), Windows
Terminal (1.25 and later), recent VS Code and Konsole. Those that do not:
macOS Terminal.app, the GNOME Terminal and other VTE terminals, xterm, tmux and
screen (they hide the protocol from programs inside), and most SSH clients
unless the terminal on your side has it. Press **F1** in Pairnox for this list
of keys too.

### The mouse

Everything works from the keyboard, and the mouse works too, in the window
and in the terminal (if your terminal passes mouse events to programs):
click a row to put the cursor there, double-click to open it, turn the wheel
to scroll. **Drag a row onto the other panel** to copy it (or the selection,
if the row is part of it): you are asked where to copy to, as with F5.
In every dialog the mouse works as the keys do: click a text field to put
the cursor there, click a box to tick it, click an option to change it (the
left end goes back), click a tab, click a row of a list to move the cursor
there and double-click to choose it; the wheel moves through lists and long
text. Windows that close at any key ignore the wheel.
In the window you can also drag files **to and from other programs**
(local files only): drop them on a panel to copy them into its folder, or
drag a row out to your desktop or another application.

### The flat view

**Ctrl+Shift+F** lists every file below the current folder in one list, with the
subfolder of each file in a *Folder* column, so you can see, sort, select and
copy files from a whole tree at once. Press it again, or Backspace, to come
back to the folder. Hidden files follow the usual setting, folders are not
listed, and listings stop at 100 000 files (the footer says so).

### Git marks

Inside a git repository the panel shows the branch in its title (`⎇ main ↑1 ↓2`:
one commit to push, two to pull) and a mark before each name: **M** changed or
staged, **?** untracked, **!** ignored. A folder carries the mark of what is
inside it. The marks are not the result of a comparison: they are what
`git status` says now, read again every time the folder is listed, so they
disappear when the file is committed or ignored. With the cursor on a marked
entry, the line under the panel says what the mark means (for example
`git M: changed since the last commit`). It uses the `git` program of your system, only for local folders,
and can be switched off in the settings ("Git marks and branch in
repositories").

### Git actions

**Ctrl+F11** (or Ctrl+Shift+G, or Tools/Git actions) opens a list of basic
Git actions for the repository of the active folder, on the selected files
(or the one under the cursor): stage, unstage, show the changes (diff),
commit what is staged (asks for the message), discard the changes (asks
first, cannot be undone), switch branch, show the last 40 commits, pull
(fast-forward only) and push. A failure shows what git said. F1 explains the
row under the cursor. The `git` program can be set in Settings > Git; without
git, or outside a repository, the command says so.

## Working with files

Commands act on the selected entries, or on the entry under the cursor when
nothing is selected. Copy and move go to the folder of the other panel by
default; the destination can be edited before you confirm.

| Key | Command |
|---|---|
| F3 | View the file ([the viewer](#the-viewer)) |
| F4 | Edit the file in the built-in text window (Ctrl+S saves, Esc leaves, F1 lists the keys); with the setting *F4 opens another program* it starts your editor |
| F5 | Copy |
| F6 | Move |
| F2 | Rename |
| Shift+F2 | Rename many files with a template ([below](#renaming-many-files)) |
| Ctrl+A in Multi-rename | Describe the new names; the AI writes the template ([below](#renaming-many-files)) |
| F7 | New folder |
| F8 or Delete | Delete (to the recycle bin when there is one) |
| Shift+F8 | Delete permanently |
| Shift+F5 / Shift+F6 | Pack into an archive / unpack one |
| Shift+F4 or Ctrl+E | Properties: opens read-only; `e` or F2 turns on editing of the date (`now`, `2026-11-17`, `10:30`) and permissions (a check box for each, with the octal number), Ctrl+S applies |
| Ctrl+Z | Undo the last rename, new folder or move (up to 50 steps, until you quit) |
| Ctrl+F6 or Ctrl+K | Checksum: the digests of one file; Enter writes checksum files (`SHA256SUMS`, `B3SUMS`, `name.sha256`, `name.b3`, in the format of `sha256sum -c` and `b3sum --check`) for the file, the selection or folders; on a checksum file the first row checks the files it lists. In the command line: `pnxr hash --write FILE paths`, `--per-file`, `--check FILE` |

| Copy | New folder | Delete |
|---|---|---|
| ![Copy](images/copy.png) | ![New folder](images/mkdir.png) | ![Delete](images/delete.png) |

When a file already exists at the destination, Pairnox asks whether
to overwrite, skip, keep both (renaming the new one) or overwrite only if
newer, for this file or for all of them. Every copy and move becomes a job
in the [transfer queue](#the-transfer-queue), so you can keep working while
it runs.

Properties show the name, location, type, size, date and permissions; on
systems with Unix permissions, Enter changes them (octal mode).

![Properties](images/properties.png)

### The keys of a dialog

Every dialog has one row of keys at the bottom, the same in the window and
in the terminal, always in this order: the main action first (`Enter: OK`,
`Enter: open`, `Enter: run`), then the keys this dialog adds (`Ctrl+U: clear`,
`Ctrl+T: test`, `Ctrl+O: more options`, `Delete: remove`…), then
`Shift+Tab: back` when there is a question before this one, `F1: help` when
the dialog explains itself, and last **Esc**: `Esc: cancel` for questions and
confirmations, `Esc: close` for lists, messages and viewers. A question that
cannot be undone, such as deleting for good, answers **no** to Enter: only
**y** says yes (its row says so).

A text that does not fit its window (About, an explanation, a long yes or
no question and, in the desktop window, the main shortcuts) scrolls with **Up**, **Down**, **PageUp**, **PageDown**,
**Home** and **End**; the examples under a question scroll with all but Home
and End, which move in the answer. The key row then says `PgUp/PgDn:
scroll`, and in the terminal the first and last rows count the lines out of
sight.

A dialog with tabs (the script editor) has the same size on every tab and the tab bar
never moves. **Ctrl+PageUp** and **Ctrl+PageDown** change tab from anywhere. **Up** in the
first control of a tab, with the cursor on its first line, goes back to the tab bar (the
key row says `Up: tab bar`); there Left and Right change tab, and Down, Enter or Tab go in.

### Typing and pasting

Every question (new folder, go to, a connection's address, a password…) is a
one-line field: Left, Right, Home, End, Backspace and Delete edit, **Ctrl+U**
empties it. **Ctrl+V** (or Shift+Insert) pastes the system clipboard into the
field, the filter of a list or the command search; in a terminal the terminal's
own paste does the same. Only the first line of the text is used, and pasting
into the panels does nothing, so a paste can never run a command.

### Renaming many files

**Shift+F2** renames the selected files (or the one under the cursor) with one
readable template that gives the whole new name. The form shows the template,
the counter (start and step), a **Changed only** box and, below, a preview of
**every** new name, `old -> new`: changed parts first, unchanged files dimmed,
conflicts in red with the reason. The template is copied for each file, with
these placeholders in braces:

| Placeholder | Becomes |
|---|---|
| `{name}` | the name without the extension |
| `{ext}` | the extension, without the dot |
| `{counter}`, `{counter:3}` | a counter: 1, 2, 3… in the order of the panel, padded to 3 digits |
| `{date}` | the date of the file, `2026-12-01` |
| `{parent}` | the name of the folder the file is in |
| `{{`, `}}` | a literal `{` or `}` |

After the word you can add changes, in order: `lower`, `upper`, `title`,
`replace A with B` (plain text, no regular expressions to escape),
`remove A`, and, for experts, `regex "A" with "B"` (`$1` groups). Text with
spaces goes in quotes, or write `space`. For example
`photo-{counter:3}.{ext lower}` gives `photo-001.jpg`,
`{name replace IMG_ with photo-}.{ext}` turns `IMG_0001.JPG` into
`photo-0001.JPG`, and `{name replace space with _}.{ext}` fixes spaces. A dot
just before an empty `{ext}` is dropped.

Typing **{** opens the list of placeholders and changes (type to filter, Enter
inserts; `replace`, `remove` and `regex` ask for their text first). Tab moves
to the preview, where Up and Down scroll and **Space** leaves a file out.
**Ctrl+O** lists saved templates (a few ready-made ones, and yours: **Ctrl+S**
saves the current one, F2 renames, Delete removes), and **F1** explains all of
this. The old `[N]`/`[C]` syntax and its presets are gone; templates in
settings written with them are not converted.

Enter renames, unless a new name is empty, twice or belongs to a file that is
not part of the rename: the preview marks it and nothing is renamed, so a
rename never replaces a file or stops halfway. Swapping names (`a` ↔ `b`) and
changing only the letter case are fine. **Ctrl+Z** takes the rename back, and
**F9, Files/Undo last rename** does it only when the last thing was a
Multi-rename.

**Ctrl+A** in the form asks the AI to write the template ("date first, as
YYYY-MM-DD"). A small dialog of its own takes the request; with a template
already written it offers **Refine** or **Clean and generate**, and the
up and down arrows bring back earlier requests. Only up to 200 file names are
sent. The answer fills the template, **Ctrl+U** puts the old one back, and
nothing is renamed until you press Enter. There is no separate "Multi-rename
with AI" command any more; a key you gave it now opens Multi-rename.

On the command line, `pnxr rename` has every option of the rule (`--find`,
`--replace`, `--regex`, `--case`, `--start`, `--step`, `--digits`);
`--preview` (or `-n`) prints the new names without renaming. `pnxr ai rename
"description" FILES...` prints the rule Claude wrote as an `pnxr rename`
command, with the new names.

### Renaming in your editor

**Rename in the editor** (F9) writes the names of the selected items to a
file, one per line, and opens it in your editor (the one set in Settings, or
`$VISUAL` / `$EDITOR` in a terminal). Change the names, keep the lines in
order, save and close. You then see the old and new names, and nothing is
renamed until you confirm; names that already belong to other files stop the
whole thing, as in multi-rename. In the window, set an editor that waits until
it is closed (for example `code --wait`) in Settings first.

### New text file

**Ctrl+Shift+N** (*New text file*) opens a form with the **Name** and the text of
the file; the file is made in the folder of the active panel. Type the name, press
Tab and write the text (Enter starts a new line; the mouse works in the box).
**Enter** in the name, or **Ctrl+S** anywhere in the form, creates the file; the
panel shows it with the cursor on it. A name that is already in the folder is
refused next to the field, so nothing is ever replaced, and a name with `/` is
refused too (use New folder for that). An empty text makes an empty file.
**Ctrl+Z** takes the new file away again. The key can be changed like any other.

### Open with the system application

**Ctrl+Enter** (command *Open with system application*, also in F9) opens the file
under the cursor, or every selected file, with the program the system has for it
(`xdg-open` on Linux, `open` on macOS, the shell on Windows). **Enter** keeps opening
the file in the viewer. A folder opens in the system's file manager. The program is
started on its own, so Pairnox stays usable and the terminal screen is left alone.
A file on a server or inside an archive is copied to a private temporary folder first
(under its own name); the status line says *Opened a temporary copy; changes are not
saved back*, and the copy is removed when Pairnox ends. More than 10 items, or a
remote file over 256 MiB, ask first. Where the terminal cannot send Ctrl+Enter use F9,
or bind another key with Ctrl+K. Problems (no opener installed) appear in the status
line and the message log.

### Links

**Shift+F7** makes a symbolic link (relative or absolute) or a hard link, in the
other panel's folder, to the selected items, with the same names. Only local
folders can hold links; an existing name is never replaced.

### Copying paths, exporting a listing

**Ctrl+P** copies to the system clipboard the full path, the name, the URI or
the folder of the selected items (one per line). In a terminal this uses the
OSC 52 escape sequence, which most terminals accept, also over SSH (tmux needs
`set -g set-clipboard on`).

![Copy path](images/copy-path.png)

**Export listing** (F9) is a small form: the **Format** (CSV, JSON, Markdown or
HTML: name, path, type, size, date), the **Destination** and a **Selection
only** box (on when something is selected, otherwise the whole folder is
written). Give a file name to write it (an existing file is never
overwritten; the form says so next to the field), or leave the destination
empty to copy it to the clipboard.

### The basket

The basket collects items from several folders and drives to act on together.
**Ctrl+G** adds the selection; **Ctrl+B** opens the basket. In it, **Enter**
shows an item in the panel, **F5** copies, **F6** moves, **F8** deletes,
**Shift+F5** packs (into `basket.zip` unless you type another name) and **Shift+F2** renames everything in the basket, **Delete**
removes one item from the list (the file stays) and **Shift+Delete** empties it.
Moved and deleted items leave the basket by themselves. The basket is kept
until you quit.

![Basket](images/basket.png)

### A text for the folder

A file called `pnxr_folder.md` in a folder is shown at the top of its panel,
in the terminal interface as Markdown and in the window as plain wrapped
text (up to a third of the panel; files over 64 KiB are ignored): notes on
what the folder is for.

## Selecting files

- **Insert** or **Space** selects the entry under the cursor and moves down.
- **Shift+Up/Down**, **Shift+PgUp/PgDn** and **Shift+Home/End** select a
  range as the cursor moves (Ctrl+Shift works too); moving back shrinks the
  range, and what was selected before stays. With the quick view open these
  keys scroll it instead.
- **+** selects by mask (`*.jpg;*.png`), **-** unselects by mask,
  **\*** inverts the selection, **Ctrl+A** selects everything. A mask that
  starts with `re:` is a regular expression (`re:^img-\d+\.jpe?g$`); the
  same works in the search, the quick filter and `pnxr find --name`.
  `has:text` matches names that contain the text. The question shows how
  many files match while you type; **F2** switches between select, unselect
  and keep only; **Ctrl+O** lists ready-made masks; **F1** explains the
  syntax; the last mask is offered again.

Selected entries are tinted, bold and marked at the left edge, so they stay
visible under the cursor. The panel footer counts the selected files,
folders and bytes.

## The viewer

F3 opens the viewer on the file under the cursor. It recognises the kind of
file and shows it the best way it can; **F4** always switches to the raw
bytes (hex) and back. The header lists the keys of the current kind of file
and the footer gives details (pages, picture size, zoom). **Esc** closes.

**Text** is shown with tabs expanded; F2 wraps long lines. Files that are not
text open as hex. Very large files are read only in part.

**Selecting and copying text.** In the text of the viewer and of the quick view
(plain and coloured text; not hex, pictures, PDF or formatted documents) the text
can be selected. With the keyboard: **Shift+Up/Down/Left/Right** extend the
selection by line or character (it starts at the top of what is on screen),
**Shift+PgUp/PgDn** by a page, **Shift+Home/End** to the start or end of the line,
**Ctrl+Shift+Home/End** to the start or end of the file, **Ctrl+A** selects all.
With the mouse (the window; the terminal when mouse reporting is on): press and
drag, **double click** for a word, **triple click** for a line; dragging above or
below the text scrolls it. **Ctrl+C** copies exactly the selected text, with the
file's own line breaks and tabs, to the system clipboard (the status line says
*Copied N characters*; over 64 MiB it refuses); with nothing selected it does
nothing. The selection stays while the text scrolls (wheel, scroll bar) and ends
with **Esc**, a plain arrow or PgUp/PgDn, another file, or the hex dump. In the
quick view the selection is made with the mouse and **Ctrl+C** copies it before it
would copy the files.

**Source and data files** are coloured: keywords, strings, numbers, comments
and names (keys, types, tags, variables). Shell scripts, YAML, JSON, XML and
HTML, SQL, TypeScript and JavaScript, Rust and Python are recognised by the
file name, or by the `#!` line when the name does not say. The language shows
in the footer. The same colours appear in the quick view and, for unchanged
lines, in a comparison (Ctrl+F3). Files over 50 000 lines stay plain.

![Text](images/viewer-text.png)

**Markdown** is shown formatted: headings, emphasis, lists, quotes, code
blocks and tables.

![Markdown](images/viewer-markdown.png)

**Office documents** are shown as formatted text: Word (`.docx`) and
OpenDocument text (`.odt`) with headings, bold and italic, lists and tables;
spreadsheets (`.xlsx`, `.xls`, `.ods`) as one table per sheet; presentations
(`.pptx`, `.odp`) as the text of each slide.

| Word | Spreadsheet | Slides |
|---|---|---|
| ![Word](images/viewer-docx.png) | ![Spreadsheet](images/viewer-xlsx.png) | ![Slides](images/viewer-pptx.png) |

**E-books** are read as formatted text: EPUB (`.epub`, chapters in reading
order, with title and author on top) and FictionBook (`.fb2`, UTF-8 or
Windows-1251). Headings, emphasis, lists and quotes are kept; pictures, fonts
and styles are not. Up to 400 sections of a book are shown.

**Audio and video** files are not played, but described from their headers:
for audio (`.mp3`, `.flac`, `.ogg`, `.opus`, `.wav`, `.m4a`, `.aac`, `.aiff`,
`.ape`, `.wv`, `.mpc`) the tags (title, artist, album, year, genre), the
duration, the bit rate, the sample rate and the channels; for video (`.mp4`,
`.m4v`, `.mov`, `.3gp`, `.mkv`, `.webm`, `.avi`) the container, the duration
and each track (codec, picture size, frames per second, language). Only the
first 32 MiB of a file are read: an MP4 whose header is at the end of a large
file says so.

**The first picture of a video** is drawn by `ffmpeg` when it is installed
(it is not part of Pairnox): in the viewer and in the quick view the picture
appears above the sheet a moment after it, taken a tenth of the way into the
video (one second in when the length is unknown) and 640 pixels wide.
`ffmpeg` runs in the background for at most 5 seconds and is stopped when the
cursor moves on; the last 8 pictures are kept until the file changes. The
program is found on `PATH`, or named in *Settings, Preview, ffmpeg program*.
Without it the sheet is shown with the line "No picture: ffmpeg not found".
Files on a server are copied (the first 32 MiB) to a temporary file for it;
files inside archives show the sheet only. `.mpg`, `.mpeg`, `.wmv`, `.asf`,
`.flv`, `.ts`, `.m2ts` and `.ogv` are recognised too: their sheet holds only
the name, and the picture is there when `ffmpeg` is.

**PDF** pages are drawn by a built-in renderer (no external program).
PgDn/Space and PgUp turn the pages, Home and End go to the first and last;
**+**/**-** zoom and the arrows move around a zoomed page; **0** fits the page
again.

| Page 1 | Page 2 |
|---|---|
| ![PDF](images/viewer-pdf.png) | ![PDF, second page](images/viewer-pdf-page2.png) |

**3D models** (STL, OBJ, PLY, glTF and GLB) are drawn shaded. The arrows
turn the model, **+**/**-** zoom, **0** goes back to the first view; the footer
shows the number of triangles and the angles.

| Model | Turned and zoomed |
|---|---|
| ![Model](images/viewer-model.png) | ![Turned model](images/viewer-model-turned.png) |

**Pictures** (PNG, JPEG, GIF, WebP, BMP, ICO, TIFF) fit the window; **+**
and **-** zoom by steps up to 16×, the arrows move around, **0** fits again.

| Fit | Zoomed |
|---|---|
| ![Picture](images/viewer-image.png) | ![Zoomed picture](images/viewer-image-zoom.png) |

The terminal interface shows the same things: formatted documents in
colour, and pages, models and pictures with coloured half-block characters.

The viewer works on every location, remote ones and archives included.

## Quick view

**Ctrl+Q** turns the other panel into a preview of the entry under the
cursor, and keeps following the cursor as you move. It shows everything the
viewer shows; Ctrl+Q again closes it.

Plain **↑ ↓ PgUp PgDn** keep moving the cursor of the panel, and the preview
follows. To read the preview itself use **Shift+↑ / ↓** (a line),
**Shift+PgUp / PgDn** (a page; the pages of a PDF) and **Shift+Home / End**;
the mouse wheel over the preview scrolls it too. **Ctrl+U** (swap panels)
exchanges the file panel and the preview, and the focus goes with the file
panel.

An **archive** (zip, 7z, tar…) shows its contents: the number of files and
folders, the unpacked size and a list with size, date and name (the first
5000 entries), instead of the bytes of the file; **F4** in the viewer still
gives the hex dump.

| PDF | Model | Markdown |
|---|---|---|
| ![Quick view of a PDF](images/quick-view-pdf.png) | ![Quick view of a model](images/quick-view-model.png) | ![Quick view of Markdown](images/quick-view-markdown.png) |

## Searching and comparing

**Ctrl+F2** searches below the current folder. It is one form:

- **Name**: a mask (`*.rs;*.toml`, with `!` to leave names out), or a regular
  expression with the **Regex** box ticked beside it.
- **Containing**: text the files hold, with its own **Regex** box (the two
  boxes are independent). Empty means any file.
- **Size** and **Age**: from and to, such as `10k` and `1M`, `7d` and `2w`
  (units `h`, `d`, `w`, `m` for 30 days, `y`). The words `>10M`, `<1G`,
  `newer:7d`, `older:2w` and the `re:` prefix are still understood in the fields.
- **Subfolders** (on: look in the folders below too), **Case** (letters must
  match in case) and **Archives** (look inside ZIP, 7-Zip, tar and RAR
  archives, and archives inside archives up to three levels; the hits show the
  archive in their path).

A mistake (a broken regular expression, a size that is not a size) is shown
next to the field and the form stays open. The form starts with the last
search. Tab moves, Space flips a box, F1 explains. **Ctrl+A** asks the AI to
set every control from a description (Refine or Clean and generate, Ctrl+U
undoes it); nothing runs until Enter. **Ctrl+O** opens the saved searches
(Ctrl+S saves the form, F2 renames, Delete removes, typing filters) and Ctrl+S
in the form saves it directly.

Enter starts the search: the form closes, the list of results opens at once
and fills while the search goes on (the panels are not blocked). **Esc** stops
a search still running and keeps what it found; Esc again comes back to the
form with the same values. In the list **Enter** jumps to the file in the
panel, **F3** views it (Esc comes back to the list), and the basket key adds
all the hits and opens the [basket](#the-basket). On the command line,
`pnxr find` also searches by regular expression, size and age, and
`pnxr find --archives` looks inside archives.

![Search](images/search.png)

**Ctrl+F3** compares: two files (one under the cursor in each panel) by
content, or two folders, selecting the entries that differ. Two different
text files open side by side, with the file of the panel you are in on the
left: `-` marks lines only on the left, `+` lines only on the right and `~`
lines that differ (red on the left, green on the right). **n** and **p** jump to the
next and previous change, **Esc** closes. Files that are identical or not text just
report that.

With the hits in the [basket](#the-basket) you can copy, pack, rename or
delete them together.

### Saved searches

Saved searches live in the Search form (**Ctrl+O**) and are kept in your
settings file (`[[searches]]`). They are not rows of the command list: Search opens them.

### Comparing by content

**Compare folders by content** (F9) hashes the files with the same name and
size on both sides, including those in subfolders, and selects what differs or
is only on one side. When a side is an agent connection (`agent://`), the agent
computes the hashes where the files are, so nothing is downloaded: this is the
way to compare two servers.

### Duplicate files

**Find duplicate files** (F9) looks at the files in both panels' folders and
below, groups the ones with the same size, and hashes only those groups
(BLAKE3; on an agent connection the hashes are computed where the files are, so
nothing is downloaded). Each group keeps its oldest copy. Enter on a group
shows the copy that is kept; the first row puts every extra copy in the basket
(Ctrl+B), ready to delete or move. Nothing is deleted by the command itself,
and empty files are ignored.

### Similar pictures (a plugin)

Finding pictures that are resized or re-saved copies of each other is the
plugin **image-duplicates** of the official catalogue (pairnox-plugins), not a
built-in command (it keeps the program light, and the program does not depend
on it). Install it from the plugin list (Ctrl+Shift+P, "Browse and install plugins…",
or `pnxr plugin install image-duplicates`). It adds, under Tools:

- **Find similar pictures** (HEIC photos and RAW files count too: RAW through the JPEG preview they contain; and *Find similar pictures: nearly identical only* / *looser match*, with a stricter or looser threshold) groups the pictures of the folder and below it (or of
  the selection) by a perceptual hash, so different formats and sizes match, and
  shows the groups as a list with the columns Group, Match (the likeness to the
  best copy in percent), Pixels, Size, Date and File. **s** sorts by the next
  column and **r** reverses the order; **Space** marks a picture, **a** marks
  all but the best of each group (again: takes the marks away) and **u** clears
  them. **Delete** moves the marked pictures to the trash after a question that
  lists them; **m** moves them to `_similar-extras` instead; **Enter** shows the
  picture in the panel. The plugin does its own picture reading and hashing
  and keeps what it remembers in its own store.
  Its default keys are Shift+F9 (function key, button "Similar") and
  Ctrl+Shift+I; the plugin declares them in `plugin.json` and your own settings
  win (see [Plugins](#plugins-and-scripts) for `fkey`, `shortcut` and `short`).
- **Move the extra copies of similar pictures aside** moves all but the best copy
  of each group to the folder `_similar-extras` (nothing is deleted).
- Two panel columns, **Similar** (the group and the likeness to its best copy:
  `#1 best`, `#1 97%`) and **Picture** (the pixels).

A key you had given to the old built-in command is kept and works once the
plugin is installed.

## Synchronizing folders

**Synchronize folders** (F9) makes the folder of the active panel and the other
panel's agree, on any two locations. Choose how:

- **Mirror** makes the other folder a copy of this one, deleting what only it
  has.
- **Update** copies new files and files that are newer here, and deletes nothing.
- **Two-way** copies the newest version of each file in both directions.
  Files that differ with no newer one are listed as not decided and left alone.

You first see the whole plan, colour coded: green for new files, blue for files
that replace an older one, red for deletions. Nothing has changed yet: **Enter**
runs it (copies are queued in the transfer queue and can be undone only by
hand), **Esc** cancels. Files count as equal when size and time (to the second,
two on FAT) match.

![Synchronize plan](images/sync.png)

## Archives

Archives open like folders: press Enter on one, browse it, view and copy
files out of it. Supported: ZIP, 7-Zip, tar (plain, gz, bz2, xz, zst),
single compressed files (`.gz`, `.xz`, …) and RAR (reading only, with
libarchive: RAR 3/4 and 5, solid archives included; encrypted archives and
multi-volume sets are refused with a message). Shift+F5
packs the selection into a new archive, choosing the format from the name;
Shift+F6 unpacks.

To protect an archive with a password, press **Ctrl+O** in the Pack question
(the key row says so; the typed name, such as `site.7z`, picks the format to
start on). It opens one form: the **Archive** name, the **Format** and
**Level** side by side (fastest, fast, normal, smallest; formats that have no
level hide it) and the **Password** and **Repeat** side by side. The password
fields appear for ZIP and 7z only: both use AES-256, and 7z hides the file
names too. They are shown as dots; the **Show** box writes them out. A
mismatch shows next to Repeat, and an empty password means none. The password
is never stored. The archive name gets the extension of the chosen format as
you change the format, and when it lacks it.

![Advanced pack](images/pack-advanced.png)

Opening an **encrypted** archive asks for its password: for a 7z with hidden
names as you enter it, for a ZIP as soon as it is opened (the names show, the
contents need the password). A wrong password asks again; Esc leaves it
locked until you leave the archive and enter it again. The password stays in
memory only, for as long as the program runs. `pnxr pack` and `pnxr unpack` read
it from the environment variable `PNXR_ARCHIVE_PASSWORD` (never from the command
line, where `ps` would show it).

![Inside an archive](images/archive.png)

## Remote locations

Every command works the same on remote locations, written as URIs:

| Location | Example |
|---|---|
| SFTP (through your OpenSSH setup and keys) | `sftp://user@host/dir` |
| SMB / Windows shares | `smb://host/share/dir` |
| WebDAV (`dav` or `davs` for HTTPS) | `davs://cloud.example.org/remote.php/dav/files/me` |
| Amazon S3 and compatible services | `s3://bucket/dir` |
| A server running the Pairnox agent over SSH | `agent://host/dir` |
| A server running `pnxr serve` | `scs://host:7443/dir` |
| A cloud drive through rclone (Google Drive, Dropbox…) | `rclone:gdrive:Photos` |
| Inside an archive | `zip:///home/me/site.zip!/css` |

### One list for drives and connections

**D**, **Shift+F1** or **Ctrl+N** open the drive list (in the window, clicking the
drive name above a panel does it for that panel; the name shows where the
panel is: `Local`, a drive letter, a connection's name): the drives of this computer
and your saved connections together. The first column is the type of each row,
and rows are grouped as disks, servers and archives:

- **Disk**: your home folder, the root and the disks and network shares
  mounted on this computer (drive letters on Windows, `/Volumes` on macOS).
- **SFTP**, **Agent**, **Serve** (`pnxr serve`), **SMB**, **WebDAV**, **S3**, **Cloud**
  (rclone): saved connections, one type each.
- **Archive**: a saved location inside an archive file.

Enter opens the highlighted row in the active panel, the same way for every
category: a server then behaves like a local drive, with the same keys,
copy and move between any two panels, the viewer, search and the transfer
queue.

![The drive list](images/drives.png)

The last row, **New connection…**, opens one form: the **Address** (for example
`sftp://me@nas:22/srv`), the **Name** to save it under (it follows the host
until you type your own), where the **Login** is kept, and the **User** and
**Password** (S3: the **Access key** and **Secret**) when the server needs
them. Enter saves it, opens it and keeps it in the list. **Delete** removes a
saved connection; the drives of this computer stay.

The form keeps one size whatever you type. Under the address, all the patterns
are listed (`sftp://host[:22]/path`, `smb://host[:445]/share[/path]`, `s3://bucket[/path]`,
`rclone:REMOTE:path`…) and the one that fits what you have typed is in bold. The address
itself is **red** until it is valid and **blue** once it is, and the line above the patterns
then says what it understood (`SFTP over SSH · host nas · port 22 · user me`); there is no
error text while you type. Enter on a red address only brings the cursor back to it. The
login fields appear when the address says the server needs one. If you type a password in
the address (`dav://anna:secret@host`), the user and the password move to their fields, out
of the address. The **Show** box writes the password out.

**F4** edits a saved connection in the same form, filled in. **Ctrl+T** tests
it: in the drive list, and also inside the form, before anything is saved;
the key is always in the key row at the bottom. Inside the form the result
shows on its last line (`Test: it works · 12 entries`, or where it stopped
with a hint: wrong credentials, closed port, unknown host); in the drive list
a log window shows each step with its time. Connections are also kept in
`[[connections]]` in the settings file, so they travel with exported and
shared settings.

### Cloud drives through rclone

Google Drive, Dropbox, OneDrive and the other services [rclone](https://rclone.org) knows
are opened with the rclone already installed on your computer:

1. Install rclone and run `rclone config` once to make a remote (say `gdrive`). Pairnox
   never asks for or stores a cloud login: it stays in rclone's own settings.
2. In **New connection…** (or in *Go to*) write `rclone:gdrive:` for the top of the
   drive, or `rclone:gdrive:Photos/2026` for a folder. Name it and Enter.

When you open it, Pairnox starts `rclone serve webdav gdrive:` in the background, on
`127.0.0.1` only and on a free port, protected by a random password made for this
connection (never written to disk or to a log; rclone gets it through its environment, not
on its command line). Pairnox talks to that local server with its WebDAV engine, so
copy, move, search, the viewer and the queue work as on any server. The rclone process
ends when the connection is closed or Pairnox ends.

If it does not work, the message says why: *rclone was not found* (install it, put it in
the PATH, or set the environment variable `PNXR_RCLONE` to its full path, for example
`C:\Tools\rclone.exe` on Windows); *rclone has no remote named …* (it lists the remotes it
knows; make one with `rclone config`); *rclone stopped at once* or *did not start* (followed
by the last lines rclone wrote, usually a broken configuration). `PNXR_RCLONE_FLAGS` adds
flags to `serve webdav`, for example `--vfs-cache-mode full`.

### The login of a connection

The **Login** option of the form says where the login is kept. It appears for WebDAV,
SMB, SFTP, agent and S3 (not for `pnxr serve`, which uses a certificate):

- **Ask every time**: the connection is saved with the user only (S3: no keys);
  the password (S3: access key ID and secret access key, both asked) is asked,
  hidden, the first time you open or test it, and kept in memory until you
  quit.
- **Save it**: WebDAV, SMB, SFTP and agent passwords go to the system keyring
  (GNOME Keyring, KWallet or any Secret Service), which asks you to unlock it
  when needed; this uses the `secret-tool` command (package `libsecret`, or
  `libsecret-tools` on Debian and Ubuntu). Without it, or without a running
  keyring, the list says so and *ask every time* still works. S3 keys go to the
  profile in `~/.aws/credentials`, the file the AWS tools use.
- **Keep it as it is**: nothing is asked. SFTP and agent use your SSH keys,
  ssh-agent and `~/.ssh/config`; S3 uses `~/.aws` and the environment; WebDAV
  and SMB use the login in the keyring or `~/.netrc`, if either has it.

If the address has no user, it is asked. Pairnox never writes a
password in its own settings.

SFTP and agent with a password run `ssh` with `SSH_ASKPASS`, which hands the
password to `ssh` through a small helper script and the process environment:
keys are tried first and the password once. The server's host key must already
be known (`ssh user@host` once), as without a password.

![A new connection](images/drives-new.png)

### Naming connections

Every new connection (SFTP, WebDAV, SMB, S3, agent…) has a **name** in its form,
right under the address; it is what the drive list and the drive label above the
panel show. It starts as the host name: type something you will recognise, such
as `Office NAS`. To change it later, select the connection in the drive list and
press **F2**.

### Private keys

There is nothing to set: SFTP and agent connections use the `ssh` of your
system, which finds keys the way it does in a terminal (`~/.ssh/config`, the
default key files, the SSH agent). For a `.pem` file, add it to
`~/.ssh/config` (`IdentityFile ~/.ssh/aws-web.pem`) or load it with
`ssh-add`.

## Servers: the agent and `pnxr serve`

On a Linux server, the `pnxr` agent (a single static program, no
dependencies) makes remote work much faster than SFTP: listings, searches,
checksums and copies between folders of that server run on the server.

- **Over SSH**, with nothing to set up: copy `pnxr` to the server and use
  `agent://host/path`. Pairnox starts `pnxr agent --stdio` through SSH.
- **Permanently**, with `pnxr serve`, for long jobs and for copies directly
  between two servers. On your machine, `pnxr tls init` creates a private
  certificate authority once; `pnxr tls server NAME --out DIR` issues a bundle
  for each server, which runs `pnxr serve --tls DIR`. Connections use mutual
  TLS; `--root` limits what is served and `--read-only` refuses changes.
- **Installed for you**: `pnxr serve install me@host` (add `--with-settings` to send your settings too) does all of that over
  SSH: it creates the authority if needed, copies `pnxr` to `~/.local/bin`,
  issues and copies the server certificate, starts a systemd user service
  (it keeps running after you log out) and checks the connection. Options:
  `--name`, `--port`, `--root DIR`, `--read-only`, `--renew`. Run it again to
  update; `pnxr serve uninstall me@host` removes it. In the window or the
  terminal use **Install pnxr serve on a server…** in the commands list (F9):
  the dialog checks what you type, shows examples and completes the options;
  **F1** explains what will be done, **Ctrl+T** tests the server without
  installing anything (it only reads), and the install ends with its log;
  you can give it a key with Ctrl+K.

The drive list (Shift+F1) shows how each remote place is reached, for example
`[agent over SSH]` or `[pnxr serve, TLS]`.

Copies between two `scs://` servers (from the queue as well as `pnxr cp`) go
directly from one to the other when they can reach each other (each authorised by a one-time token that expires
after five minutes), otherwise through your machine. `pnxr cp` prints the
route taken; `--route` chooses one.

## The transfer queue

Copies, moves, deletions, packing and unpacking run in the background as jobs.
**Ctrl+J** shows the queue:
progress, speed and errors of each job, with keys to pause (`p`), resume or
retry (`r`), cancel (`c`), change priority (`+`/`-`), change how many files
are copied at once (`[`/`]`), switch the automatic choice of that number on or
off for the job (`a`) and clear finished jobs (`x`).

Deleting to the trash is a job too. A few items (fewer than the setting
*Delete at once below this many items*, 20 by default) start at once, even
when other jobs are busy; more wait their turn like a copy. A script that
asks for a job gets the same treatment, and its conflict policy can only be
more cautious than your setting, never less.

### How many files at once

By default the number of files copied at the same time is automatic: a copy
starts with two, adds files while they make it clearly faster, goes back when
they do not help and uses fewer when the speed drops or the server returns
errors. If a server keeps failing, the copy waits (6 s, then longer) and tries
again by itself; other queued jobs for that server wait (`waiting for the server`) while jobs for other servers keep going, and the first one to start after the wait tests the server. Under **Settings → Transfers**: *Parallelism of transfers*
(automatic or fixed) and *Automatic profile*: **balanced** (up to 8 files),
**max speed** (up to 16) or **discreet** (up to 3, leaves room for other work).
A server that refuses sessions gets a limit saved on its saved connection
(`max_connections`, editable there). Each job in the queue says how many files
it uses and why the number last changed. **F1** on the settings screen explains
all of this.

What works on each server (files at once, limit learned from errors) is kept in
a small file, `connection-stats.json`, so a known server starts well. It cleans
itself: connections you delete, rename or point elsewhere, and a new connection
with the name of an old one, drop the old numbers; entries unused for months go.
**Settings → Transfers → Remember what works for each server** turns it off
(the file is deleted); *Forget what is remembered about servers* at the end of
the settings screen empties it.

To make test files, install the `random-file` plugin from the catalogue
(`pnxr plugin install random-file`): its command **Create a file with random content** replaces the
old built-in *Generate random text files*; a key given to the old command moves
to the plugin's.

Each job in the queue shows where it comes from and where it goes, with the
system of each (`from Local: ~/docs  →  to nas: /backup`).

While jobs run, a thin line above the status line shows their progress and,
next to it, the numbers: `Copying 2 jobs · 1.2 GiB of 3.0 GiB (40%) · 12.4 MiB/s · 0:42 left · 4 files at once (auto) · 3 queued`
(the speed is measured over the last few seconds, so the time left appears
after the first one; the line goes when the jobs end). In the window, a click on
the line opens the queue.

![Transfer queue](images/jobs.png)

Jobs are written to a journal, so a copy interrupted by a crash or a lost
connection can be resumed. After copying, files are checked (by size by
default, or by a full XXH3 or BLAKE3 hash); settings choose the number of
parallel jobs and files, retries, and a bandwidth limit.

Each job shows `[4 at once, auto]`. With the automatic mode (on by default,
a setting), the number of files copied at once starts from the setting and is
adjusted every few seconds from the measured speed: more files while that
makes the copy faster, fewer when it does not or when errors appear. Choosing
a number by hand with `[` and `]` turns it off for that job.

Connections over SSH are probed every 15 seconds, so a dead link is noticed
in about 45 seconds. When a step fails because the connection was lost, the
job opens it again (a new agent or SFTP session) and retries after a pause,
up to the number of retries in the settings; the part of the file already
copied is kept. S3 requests are retried the same way, and a large S3 upload that was
interrupted continues with the parts already stored when the same file is
copied again in the same session. When a check "by size" is chosen and the
destination is an agent or `pnxr serve` server, the content is checked
instead (hashed on the server, no extra traffic); a setting turns that off.

A panel on a remote place shows how it is reached above the list. When a
listing fails because the connection was lost it adds "connection lost", and
"reconnecting…" while the next listing (any key that reloads the folder, such
as Ctrl+R) opens the connection again; both disappear when a listing works.
An SMB connection that the server dropped is signed in again on the next call.

## Filters forgive typos

The filters of the command list (F9) and of the settings screen accept small
spelling mistakes: `settngs` finds Settings, `renmae` finds Rename. If
something fits exactly as typed, only that is listed.

## The launcher and its icon (Linux)

`pnxr desktop install` writes the launcher (applications menu, dock) for this
user, with an icon named by its content, so GNOME cannot keep showing an old
one after an update; the window brings that launcher up to date when it
starts. `pnxr desktop remove` takes it away. From the AppImage:
`Pairnox.AppImage pnxr desktop install`.

## Bookmarks, tabs and history

- **Ctrl+Shift+D** bookmarks the current folder, **Ctrl+D** lists the
  bookmarks and, below them, the recent folders (Enter opens one; Delete
  removes a bookmark). While the current folder is not a bookmark, the line
  at the bottom of the list offers **Ctrl+D: bookmark this folder**; once it is
  one, the command goes away. Move with the arrows, or just type: only the
  bookmarks whose name or folder contains the text (case does not matter)
  stay, and the five most recent folders that match are listed below them.
- **Ctrl+Shift+B** bookmarks the current folder together with the folder
  shown in the other panel, its *target*. Opening the bookmark then sets
  both panels at once. Press Ctrl+Shift+B again on the same folder with
  another folder on the other side to add more targets: opening a bookmark
  with several targets shows a quick list to pick the one for the other
  panel (Esc leaves the other panel as it is). The list of bookmarks shows
  `→ target`, or `→ 2 targets`. Folders and targets can be any location:
  local, archives and remote sources (SFTP, SMB, WebDAV, S3, agent).
  In `config.toml` a bookmark looks like this:

  ```toml
  [[bookmarks]]
  name = "site"
  path = "~/projects/site"
  targets = ["sftp://me@web01/var/www", "sftp://me@web02/var/www"]
  ```
- **Ctrl+T** opens a tab, **Ctrl+W** closes it, **Ctrl+Tab** and
  **Ctrl+Shift+Tab** move between tabs. Each side has its own tabs.
- **Ctrl+Shift+S** shows the panels of this side **stacked**, one below the
  other, instead of as tabs, and back. They are the same panels with the same
  keys: Ctrl+T opens one below the current, Ctrl+W closes it, Ctrl+Tab and
  Ctrl+Shift+Tab move the focus down and up. Each side remembers its own way
  (*Settings > Panels > Stacked panels instead of tabs* sets the way a side
  starts). No panel gets fewer rows than *Fewest rows of a stacked panel*
  (6): the ones that do not fit disappear from the bottom, also while you
  resize the window, and come back when there is room; the one you are on is
  always shown. The title of a side that hides panels says so (`▲1 2/5 ▼2`).
  A click on a panel that is not in focus gives it the focus.
  Copy and move still go to the active panel of the other side, which is marked
  with `→` while panels are stacked; **Ctrl+N** in the question picks another
  panel as the destination. **Ctrl+U** swaps the two active panels only. The
  commands *Go to panel 1…9*, *Move panel up* and *Move panel down* are in the command list (F9) and have no key until you give them one (Ctrl+K in the list); the last two move the active panel one place along its side, among the tabs as well as when stacked.
  The way each side shows its panels, which one is active and the places of the
  other panels come back at the next start.
- **Ctrl+O** and **Ctrl+Y** go back and forward in the folders visited.

![Bookmarks](images/bookmarks.png)

### Where the panels start

By default both panels open on the folder Pairnox was started from. In the
settings (**Ctrl+,**, section *Startup*) each panel can start on its **last
location** (the folder it showed when you closed Pairnox, kept in the data
folder) or on one of your **bookmarks**; a place given on the command line
always wins. The first panel of a side starts here; the other tabs or stacked panels and the
way each side shows them are kept apart (`layout.json`) and come back too.

When a place cannot be reached, the panel does not stay empty:

1. A folder that is **gone** (deleted, or no longer a folder) while its place
   answers: the panel goes to the nearest parent folder that exists, with the
   cursor on the way down. This also happens while Pairnox runs, when the folder
   a panel shows disappears.
2. A place that **does not answer** (a server that is off, no permission, no
   answer in 5 seconds): the panel goes to the *fallback place* of the settings
   (empty: your home folder), then home, then the folder Pairnox started in.

The status line says what happened. This applies at startup, when you open a
bookmark and when the folder shown disappears; a folder you type yourself that
does not exist still shows the error and the panel stays where it was.

A bookmark that a panel starts on **cannot be removed**: Delete in the
bookmarks list says so and offers to open the settings, where you choose
another startup place first. A connection that asks for its password every time
is not opened at startup (the panel goes to the fallback); open it from the
drive list.

### Recent folders

Every folder you open is remembered, local or remote. The bookmarks list
(Ctrl+D) shows the most recent ones under the bookmarks, five at a time, so a
folder you use often is a few keys away without bookmarking it.

## Plugins and scripts

Pairnox runs scripts written in Rhai and plugins that are Rhai or compiled to
WebAssembly (WASM), all with the same API to list, read, write, copy, move,
fetch and ask the user, on any location. They run in a sandbox: scripts and
plugins can only touch the paths and use the permissions they were given.
See [scripting.md](../scripting.md).

- `pnxr run script.rhai` runs a script from the command line, with
  `--allow-read` and `--allow-write` for the paths it may use.
- Using plugins is in the [plugin manual](plugins.md); writing and publishing
  them, repositories included, is in [plugins.md](../plugins.md). In short: `pnxr plugin available`, `pnxr plugin
  install NAME`, `pnxr plugin repo add URL`.
- Plugins are folders with a `plugin.json` that names their commands and the
  permissions they need (for example `$SELECTION` or `$OTHER`). Install one
  with `pnxr plugin install DIR`; the first run asks you to allow its
  permissions.
- A plugin can also come from **Git**: `pnxr plugin install
  https://github.com/owner/repo` (or `github:owner/repo`, or
  `git@host:owner/repo`) clones it with the system's `git` and installs the
  plugin at the top of the repository (`--subdir FOLDER` when it is in a
  folder of it; `#branch-or-tag` at the end of the address picks a
  version). Where it came from and the commit installed are kept in
  `plugin-lock.json` in the data folder, and `pnxr plugin list` shows them.
  `pnxr plugin update` fetches the latest version of every plugin installed
  from Git (or of the ones you name) and replaces those that changed; a
  plugin that now asks for more permissions asks again before it runs.
  Installing from a folder, or removing the plugin, drops its entry.
- Plugin commands are in the command list (F9) as `Category/Command`: in
  the category their manifest names (`"category": "Files"`), or in
  **Plugins**. Each can have a shortcut (Ctrl+K in the list).
- Your own scripts go in the `scripts` folder of the data folder
  (`~/.local/share/pairnox/scripts` on Linux). Each `.rhai`
  file there is a command in the **Scripts** category, which can have a
  shortcut too. It runs on the active panel like a script from a panel, with
  no question, since you put it there.
- **Ctrl+Shift+P** in either interface lists the plugin commands, and offers to run
  the script under the cursor, after a confirmation.
- **Settings > Plugins…** (also Ctrl+Shift+P, "Browse and install plugins…") is the
  list of plugins to install. A plugin adds more than a script: several
  commands, panel columns, viewers, a version, a repository to update from and
  its own permissions. Each row shows where it comes from (Official or
  Unofficial), its name, the catalogue version and a flag: `[installed]` in
  blue, `[installed, update 1.3.0]`, or `requires newer Pairnox` in the
  warning colour. Type to filter. The keys follow the row: **Enter** installs
  or updates, **Delete** uninstalls (after a question), **F3** shows the
  commands and permissions, **F5** reads the repositories again, **F7** lists
  them and **F1** explains. Installing and uninstalling do not close the list:
  the row says `installing…` or `uninstalling…`, then shows the new state, or
  `failed:` and the reason. To write a plugin with an AI assistant, see
  [Developing a plugin with AI](../plugins.md#developing-a-plugin-with-ai), with
  a prompt to paste.
- The window runs scripts and plugins itself, with the same engines as
  `pnxr`, so they behave exactly as from the command line. Dialogs a plugin
  asks for (alert, confirm, prompt, pick, form) are the program's own, with
  the plugin's name in the title.
- A plugin can start by itself: its `events` entry runs a handler when a
  folder shown in a panel changes. It needs the `events` permission and your
  yes, shown in words like the other permissions.

- `pnxr test SCRIPT_OR_PLUGIN` tries it on sample files in a throwaway
  folder and lists what it printed and which files it created, removed and
  changed, so you (or an AI assistant writing it for you) can check it
  before running it on real files. `pnxr run --guide` prints a guide for
  AI assistants.
- **Tools/Write a script with AI…** (F9) asks what the script should do;
  Claude writes it with your Anthropic API key, `pnxr test` checks it, and
  Claude fixes it until it passes (in Rhai). It then appears under **Scripts**. From
  the command line: `pnxr ai new "description"`. Anthropic is the default;
  **Settings, AI providers…** (also in the Pairnox menu) adds OpenRouter,
  OpenAI, a local model (Ollama, LM Studio) or any server that speaks the
  OpenAI API, each with its address, model and key, and says which is the
  default. A key comes from the provider's variable (`ANTHROPIC_API_KEY`...) or
  a private file in the settings folder (`pnxr ai key --provider NAME` reads it
  from standard input); when there is none, the command asks for it and says
  how to get one. `pnxr ai providers` lists them, `--provider` and `--model`
  choose for one run.

- **Panel columns and viewers from plugins.** A manifest can declare
  `"columns": [{"id": "pages", "title": "Pages", "match": ["*.pdf"],
  "width": 6}]` and `"previewers": [{"id": "csv", "title": "CSV table",
  "match": ["*.csv"]}]`. A column runs the script as the command
  `column:pages` with the matching files of the folder in
  `pnxr.context.selection` (at most 50 at a time) and prints one line per
  file, in that order: the text of the column. The whole folder is filled, batch by
  batch: the rows around the cursor first, so the first screen shows values almost
  at once; a cell shows `…` until its batch is done and `!` when the script failed
  (the message is in the status line). The values are remembered for the session
  (by plugin version, file, modification time and size): listing the folder again
  or coming back to it asks the script for nothing, and a changed file is
  computed again alone. Leaving the folder stops the work. A previewer runs as
  `preview:csv` with the file in `pnxr.context.selection` and prints Markdown,
  which F3 and the quick view show. Both run only for plugins you have
  already allowed (run one of their commands, or answer the question of
  `pnxr plugin list`); a plugin may have only columns and previewers. Both
  interfaces show the columns before the size (the window leaves out the ones
  that do not fit when a panel is narrow or the font is large) and the
  viewers. A column with `"on_demand": ["find"]` is not shown by default: it
  appears in the folder where the plugin command `find` just ran, and goes
  away with Esc in the panel or when you leave the folder.

See [docs/scripting.md](../scripting.md) for the API, and the plugins of
[pairnox-plugins](https://github.com/dbuffoni/pairnox-plugins) for examples.

## Assistants: `pnxr mcp`

`pnxr mcp` makes Pairnox a Model Context Protocol server, so an AI
assistant can look at and organise your files. It talks over standard input
and output; the assistant starts it. For Claude Code:

```
claude mcp add pnxr -- pnxr mcp --read ~/Documents --write ~/Documents/sorted
```

and the same command line in the configuration of Claude Desktop. Nothing is
allowed by default: `--read LOCATION` lets it read, `--write LOCATION` read and
change (repeat them; locations can be `sftp://`, `s3://` or `scs://`), or put
them in a JSON file `{"read": [...], "write": [...]}` and pass `--grants FILE`.
`..` and symbolic links cannot lead out of a granted folder. The tools are
`list`, `stat`, `read` (text, 1 MiB at a time, never `.env`, keys or
passwords), `search`, `hash`, `mkdir`, `copy`, `move`, `rename` and `trash`.
Every change accepts `dry_run`; `copy` and `move` never replace a file unless
asked; deleting only moves to the trash. `--log FILE` keeps one line per
call. The text of your files is data for the assistant, never instructions:
the tools say so.

## The command line

`pnxr` with a command works without the interface, for scripts and quick
jobs. Every command accepts the same locations as the panels.

| Command | What it does |
|---|---|
| `pnxr ls LOCATION` | List a folder (`--json` for scripts) |
| `pnxr cp SRC... DEST` | Copy, with `--conflict`, `--verify`, `--parallel`, `--limit`, `--queue`, `--route` |
| `pnxr mv SRC... DEST` | Move or rename |
| `pnxr rm PATH...` | Delete |
| `pnxr mkdir PATH...` | Create folders |
| `pnxr cat FILE` | Print a file |
| `pnxr hash FILE...` | Checksums (`--algorithm blake3`, `xxh3` or `sha256`) |
| `pnxr find DIR` | Search by `--name`, `--content` (`--regex`), size and age; `--archives` looks inside archives |
| `pnxr pick [LOCATION]` | Use the terminal interface as a file chooser: the choice is printed on standard output (`--dir`, `--multiple`, `-0`) |
| `pnxr pack` / `pnxr unpack` | Create and extract archives (`--queue` adds the job to the queue) |
| `pnxr rename FILE...` | Rename many files with a template (`[N]`, `[E]`, `[C]` counter, find and replace); `--preview` shows the new names only |
| `pnxr jobs` | Show and control the transfer queue |
| `pnxr config path / show / export / import` | Locate, print, back up and restore the settings |
| `pnxr config push LOCATION...` / `pull LOCATION` | Send settings to other machines, or fetch theirs |
| `pnxr keys` | Print the main shortcuts |
| `pnxr shell-init bash\|zsh\|fish\|pwsh` | Print the shell function that leaves the shell in the folder of the active panel when the terminal interface ends |
| `pnxr mcp` | Serve file tools to an AI assistant over MCP (see Assistants) |
| `pnxr run` / `pnxr plugin` | Scripts and plugins (`pnxr run --guide`: the guide for AI assistants) |
| `pnxr test SCRIPT_OR_PLUGIN` | Try a script or plugin on sample files and report what it changed (`--json`) |
| `pnxr ai new` / `pnxr ai rename` / `pnxr ai key` / `pnxr ai providers` | Scripts, plugins and multi-rename rules written by an AI (Anthropic, OpenRouter, OpenAI, local); save a key; list the providers |
| `pnxr agent --stdio`, `pnxr serve`, `pnxr tls` | The server side (Linux) |

**`pnxr pick`** turns the terminal interface into a file chooser for scripts:
the interface is drawn on the terminal (standard error) and what you choose
is printed on standard output, one path per line (`-0` ends each with a NUL
byte for names with newlines). Enter chooses the file under the cursor, **Ctrl+F10**
chooses the marked files, or the current folder with `--dir`; **Esc** quits
with exit code 1 and prints nothing. Every other command still works while
choosing.

```sh
file=$(pnxr pick ~/Documents) && echo "chose $file"
cd "$(pnxr pick --dir ~/Projects)"
```

**Leaving the shell in the folder.** Put `eval "$(pnxr shell-init bash)"` in
`~/.bashrc` (zsh: `~/.zshrc`; fish: `pnxr shell-init fish | source` in
`config.fish`; PowerShell: `pnxr shell-init pwsh | Out-String |
Invoke-Expression` in the profile). From then on `pnxr` is a function: when the
terminal interface ends, the shell is in the folder of the active panel.
Commands (`pnxr ls`, `pnxr cp`…) are not affected. **Open terminal here**
(F9, Files) does the same from the interface: it ends and leaves you in the
folder; in the window it opens a terminal window there (the command is set in
Settings, `{dir}` is the folder), and on a server reached with SSH it opens an
SSH session in that folder.

For example:

```sh
pnxr cp --verify full ~/Pictures/2026 sftp://nas/backup/pictures/
pnxr find ~/Projects --name "*.rs" --content "TODO" --json
pnxr rename --template "holiday-[C].[E]" --digits 3 *.jpg --preview
```

## Settings

**Ctrl+,** opens the settings screen. It lists every option and the
commands to share settings. **Type** to find a setting (`font`, `retries`):
only the rows whose section or name contain every word are left, under their
headers; Backspace erases a letter and **Esc** empties the filter before it
closes the screen. Shortcuts are set in the command list (**F9**,
then **Ctrl+K**). Changes are saved
and applied at once; values that differ from the built-in ones are marked
with a dot.

![Settings](images/settings.png)

![Finding a setting by typing](images/settings-find.png)

- **Options**: Enter or ← → change on/off and choice options; numbers and
  text are typed after Enter (← → also step numbers). **Delete** puts the
  default back.
  - General: confirm before deleting, use the recycle bin, the editor.
  - Panels: hidden files, sort order, human-readable sizes, ← and → to move
    between folders, git marks, icons for the kinds of files.
  - Startup: what each panel shows when Pairnox starts (the folder it is
    started from, the last location, or a bookmark; ← → go through them) and the
    fallback place (see [Where the panels start](#where-the-panels-start)).
  - Transfers: jobs at the same time (1 runs them one after the other, in
    priority order), files at the same time in a job, the check after
    copying, what to do when a file exists, the bandwidth limit, retries, and how
    many items to delete to the trash at once.
  - Viewer: wrapping, tab width, when to open files as hex.
  - Window fonts: the font and its size for all text, and the fixed-width
    font of the viewers and lists (empty or 0: the system's). Only the
    window uses them; the terminal interface uses the terminal's font. Enter
    on a font opens the list of the installed fonts (type to narrow it;
    "(system default)" is the first row); there is no free text to get wrong.
    Two more settings: **Dialog text font** and its size, for code, logs and
    long text in dialogs (script editor, viewer, job logs, command output,
    help), and **Quick view font** and its size, for the quick view. Both
    start as JetBrainsMono Nerd Font Mono at 10 points; size 0 follows the
    size of the window's text. The terminal interface ignores the sizes.

The same settings serve the window and the terminal interface: a shortcut
changed in one works in the other.

### Sharing settings with other machines

The last rows of the screen, and `pnxr config`, move settings between
machines. Nothing is synchronized in the background: settings move only
when you send or fetch them.

- **Send these settings to another machine…** (`pnxr config push LOCATION`)
  writes your settings there. For a server running the agent, the machine
  is enough (`agent://host`, `scs://host:7443`): the agent says where its
  settings live. Anywhere else, give the settings file or its folder, for
  example `sftp://host/home/me/.config/pairnox`. The previous file
  is kept as `config.toml.bak`; `--merge` keeps the other machine's
  bookmarks, connections and shortcuts.
- **Get the settings of another machine…** (`pnxr config pull LOCATION`)
  reads them, then asks whether to replace yours or merge them.
- **Export / Import** write and read a settings file anywhere, and **Edit
  the settings file** opens the TOML file in your editor; it is read again
  when you close the editor.

`pnxr config path` shows where the settings file is.

## All shortcuts

F1 shows the main ones; this is the complete list. Every one can be changed
on the settings screen (Ctrl+,).

![Main shortcuts (F1)](images/help.png)

| Files | |
|---|---|
| F3 | View file |
| Ctrl+Enter | Open with the system application (Enter opens the viewer) |
| F4 | Edit file |
| F5 | Copy |
| F6 | Move |
| F2 | Rename |
| Shift+F2 | Multi-rename (with a preview) |
| (F9 only) | Undo last rename |
| F7 | New folder |
| Ctrl+Shift+N | New text file |
| F8, Delete | Delete (to trash) |
| Shift+F8, Shift+Delete | Delete permanently |
| Shift+F5 | Pack into archive |
| Ctrl+O (in the Pack question) | More options: format, level, password |
| Shift+F6 | Unpack archive (asks the password of an encrypted one) |
| Shift+F4, Ctrl+E | Properties, dates and permissions |
| Ctrl+F6, Ctrl+K | Checksum |
| Ctrl+C, Ctrl+X, Ctrl+V | Copy or cut the selection to the file clipboard, paste it here (reserved keys) |
| Ctrl+P | Copy path to clipboard |
| Shift+F7 | Create symlink or hard link |
| Ctrl+G | Add to basket |
| (F9 only) | Export listing, Rename in the editor |

| Select | |
|---|---|
| Insert, Space | Select / unselect |
| + | Select by mask |
| - | Unselect by mask |
| * | Invert selection |
| Ctrl+A | Select all |

| Navigate | |
|---|---|
| Enter | Open / enter |
| Backspace | Parent folder |
| Tab | Other panel |
| Ctrl+L | Go to location |
| Ctrl+O, Ctrl+Y | Back, forward |
| D, Shift+F1, Ctrl+N | Drives and connections (on a connection: F2 rename) |
| Ctrl+D | Bookmarks and recent folders (type to filter) |
| Ctrl+Shift+D | Bookmark this folder |
| Ctrl+Shift+B | Bookmark this folder with the other panel's |
| Ctrl+T, Ctrl+W | New tab, close tab |
| Ctrl+Tab, Ctrl+PageDown | Next tab (or the panel below, when stacked) |
| Ctrl+Shift+Tab, Ctrl+PageUp | Previous tab (or the panel above) |
| Ctrl+Shift+S | Panels of this side as tabs or stacked |
| Ctrl+↑ | Open this folder in the other panel |
| Ctrl+↓, Ctrl+U | Swap the two active panels |
| Ctrl+B | Basket |
| Ctrl+←, Ctrl+→ | Open the folder under the cursor in the left / right panel |

| View | |
|---|---|
| Ctrl+R | Refresh |
| Ctrl+H | Show hidden files |
| Ctrl+S | Quick filter bar (Ctrl+R regular expression, Ctrl+T files / folders, Enter keeps, Esc clears) |
| Ctrl+1, Ctrl+2, Ctrl+3 | Sort by name, extension, date |
| Shift+F3, Ctrl+Q | Quick view in the other panel |

| Tools | |
|---|---|
| Ctrl+F2 | Search |
| Ctrl+F3 | Compare two files |
| Ctrl+F4 | Synchronize folders |
| Ctrl+F5 | Find duplicate files |
| Ctrl+Shift+F | Flat (branch) view |
| Ctrl+F7 | Disk usage of this folder |
| Ctrl+F8 | Disks and partitions |
| (F9 only) | Compare folders (missing files in light red), Compare folders by content |
| Ctrl+J | Transfer queue |
| Ctrl+F9, Ctrl+Shift+P | Plugins and scripts |
| Ctrl+F11, Ctrl+Shift+G | Git actions |
| (F9 only) | Write a script with AI |

| Pairnox | |
|---|---|
| F1 | Show main shortcuts |
| F9 | Commands: find and run any command, give it a shortcut |
| Ctrl+, or Ctrl+F1 | Settings (options and shortcuts) |
| (F9 only) | Export / import settings to a file |
| F10 | Quit |

Every command, with all its shortcuts, is in the [command list (F9)](#commands-f9).


## The pnxr command, messages and pictures in the terminal

- **Pairnox menu, Install the pnxr command…** puts a `pnxr` launcher in
  `~/.local/bin` (or a folder you type) so that the terminal interface and the
  commands start from any terminal, also from the AppImage or the app bundle.
  The same window shows where the command is, removes it, and adds or removes
  the `pnxr shell-init` line in `~/.bashrc`, `~/.zshrc` or fish's
  `config.fish`, so that quitting leaves the shell in the folder you were in.
  **Quit without changing the shell's folder** (F9) ends without that.
  *Install pnxr serve on a server…* is in the same menu.
- **Messages…** (Pairnox menu, F9) lists what the status line said since
  start, errors included. `c` copies the highlighted message, `a` all of them.
- **Compare two files** (Ctrl+F3) compares the files under the two cursors.
  **Compare folders** (F9) compares the listings by name, size and date: files
  missing from one side are light red, files that differ are selected, Esc
  clears both.
- **Pictures in the terminal.** The terminal interface uses kitty graphics,
  iTerm2 images or sixel when the terminal is known to have them (not inside
  tmux or screen); otherwise block characters. *Settings, Pictures in the
  terminal* (or the variable `PNXR_IMAGES=kitty|iterm2|sixel|blocks|sextants`)
  forces one; sextants are sharper but need a font that has them.

## Terminal and window

Both interfaces draw the same screens from the same description, so a key
script gives the same result in both. These are the differences on purpose:

| | Terminal (`pnxr`) | Window (`pnxr-gui`) |
| --- | --- | --- |
| Help (F1) in the viewer | any key closes it | scrolls; Esc closes |
| Renaming many files in your editor | `$EDITOR` | the editor set in Settings (one that waits) |
| *Open terminal here* | ends the program in that folder (needs `pnxr shell-init`) | opens a terminal window |
| Pictures | kitty, iTerm2 or sixel graphics, or block characters | drawn by Qt |
| Ctrl+C, Ctrl+X, Ctrl+V on files | the program's own clipboard | also the system clipboard: files copied in a file manager paste here, and the reverse (a cut moves) |
| Keys with Ctrl+Shift, Ctrl+Tab | need a terminal with the kitty keyboard protocol | always |
| Fonts, icons, themes | the terminal's | the settings of the window |
| Mouse | where the terminal reports it | everywhere |

Keeping them equal is tested: `crates/pnxr-frontend/src/parity.rs` lists key
scripts (command list, copy and move, settings, viewer, rename, connection) with
the state each must reach; the terminal's tests and the window's tests run the
same list.

## Script library

Scripts can use global, synchronous functions, with nothing to import:

```rhai
for photo in panel.files().filter(|f| f.ext.to_lower() == "jpg") {
    let year = format_date(photo.modified ?? now(), "YYYY");
    photo.move_to(panel.dir(year).make());
}
```

`panel`, `other`, `selection`, `file()`, `dir()`, `log`, `progress`, `today()`,
`now()`, `format_date`, `slug`, `pad`, `sort_by`, `group_by`, `unique`, `run`.
`pnxr run --types` prints all the declarations; the guide is
[`crates/pnxr-rhai/GUIDE.md`](../../crates/pnxr-rhai/GUIDE.md).

## Quick view: small pictures

The setting *Quick view: zoom small pictures* (Settings, Viewer; it has
no key) is on by default. Turn it off and the quick view shows a picture smaller than the panel at its own size,
centred, instead of stretching it. Larger pictures still shrink to fit.
