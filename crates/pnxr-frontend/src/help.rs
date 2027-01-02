//! F1 in the dialogs: the help of the selected row, or of the question,
//! one item at a time. The texts live here, next to each other, so that a
//! test can check that every kind of dialog has one.

use crate::dialogs::{ChoosePurpose, InputPurpose};
use crate::properties::PropRow;

/// F1 in the viewer: its keys.
pub fn viewer_lines() -> Vec<String> {
    lines(&[
        "Reads a file without changing it.",
        "",
        "  Esc, q, F3      close the viewer",
        "  Up, Down        move a line; PgUp, PgDn (or Space) a page; Home and End jump",
        "  F2, w           wrap long lines",
        "  Shift+arrows    select text; Shift+PgUp/PgDn a page, Shift+Home/End a line",
        "  Ctrl+A, Ctrl+C  select all; copy the selection to the clipboard",
        "  Mouse           drag to select; double click a word, triple click a line",
        "  F4, h           switch to the hex dump",
        "  n, p            in a comparison: the next and the previous change",
        "  Pictures        arrows move, + and - zoom, 0 fits the window",
        "  Models          arrows turn",
        "  PDF             PgUp and PgDn change page",
    ])
}

/// F1 in the transfer queue: its keys.
pub fn jobs_lines() -> Vec<String> {
    lines(&[
        "The transfers that are running, waiting or finished.",
        "",
        "  Up, Down        choose a transfer",
        "  p               pause it",
        "  r               resume it",
        "  c, Delete       cancel it",
        "  + and -         change the priority of a transfer",
        "  Files at once   [ and ] change it by hand; a leaves it to the program",
        "  x               remove the finished transfers from the list",
        "  Esc, Ctrl+J     close the queue; transfers go on in the background",
    ])
}

/// F1 on a copy conflict: what each answer does.
pub fn conflict_lines() -> Vec<String> {
    lines(&[
        "A file with this name is already in the destination.",
        "",
        "  o               overwrite it with the new one",
        "  s               skip this file",
        "  r               keep both: the new one gets a free name",
        "  a               abort the whole copy",
        "  Esc             abort",
        "",
        "With Shift (O, S or R) the answer is used for every other conflict of this copy too.",
        "Nothing is chosen for you: there is no Enter.",
    ])
}

/// The help of the quick filter bar; `open` is the key that opens it.
pub fn filter_bar_lines(open: &str) -> Vec<String> {
    lines(&[
        "The list narrows as you type. Plain text matches anywhere in the name; * and ? make it a mask (*.pdf), and a ! in front leaves names out.",
        "",
        "  Ctrl+R          read the text as a regular expression",
        "  Ctrl+T          cycle between files and folders, files only and folders only",
        "  Up, Down        move in the list while you type (also PgUp, PgDn)",
        "  Enter           keep the filter and give the keys back to the list",
        "  Esc             clear the filter",
        "",
        "The footer of the panel shows the filter that is kept; Esc in the list clears it.",
        &format!("{open} opens the bar again, with the filter that is kept."),
    ])
}

/// A help window: title and lines.
pub type Help = (String, Vec<String>);

fn lines(text: &[&str]) -> Vec<String> {
    text.iter().map(|l| (*l).to_owned()).collect()
}

fn one(title: &str, text: &[&str]) -> Option<Help> {
    Some((title.to_owned(), lines(text)))
}

/// The help for the row `cursor` of a list, or of the list when it has no
/// help for rows. `None`: this list has no help.
pub fn choose_help(purpose: &ChoosePurpose, cursor: usize) -> Option<Help> {
    match purpose {
        ChoosePurpose::LinkKind(_) => match cursor {
            0 => one(
                "Relative symbolic link",
                &[
                    "A shortcut that stores the path from the link to the target.",
                    "It keeps working when both folders are moved together.",
                ],
            ),
            1 => one(
                "Absolute symbolic link",
                &[
                    "A shortcut that stores the whole path of the target.",
                    "It keeps working when the link is moved, but not when the target is.",
                ],
            ),
            _ => one(
                "Hard link",
                &[
                    "A second name for the same file data, not a shortcut.",
                    "Only for files, and only on the same drive. Deleting one name keeps the other.",
                ],
            ),
        },
        ChoosePurpose::SyncMode => match cursor {
            0 => one(
                "Mirror",
                &[
                    "The second folder becomes an exact copy of the first.",
                    "Files that exist only in the second folder are DELETED. A list of the changes",
                    "is shown before anything is done.",
                ],
            ),
            1 => one(
                "Update",
                &[
                    "Copies new and newer files of the first folder into the second.",
                    "Nothing is deleted and nothing newer is overwritten.",
                ],
            ),
            _ => one(
                "Two-way",
                &[
                    "Both folders end up with the newest version of every file.",
                    "Each one gets what only the other had. Nothing is deleted.",
                ],
            ),
        },
        ChoosePurpose::ImportGrants { .. } => match cursor {
            0 => one(
                "With the permissions",
                &[
                    "The plugins arrive with what they may already do (read, write, run...).",
                    "Only choose this for a file you made or trust.",
                ],
            ),
            _ => one(
                "Without the permissions",
                &[
                    "The plugins are installed, and each one asks you what it may do",
                    "the first time it is used.",
                ],
            ),
        },
        ChoosePurpose::ImportMode(_) => match cursor {
            0 => one(
                "Replace all settings",
                &[
                    "Your settings, bookmarks, connections and key overrides become exactly",
                    "what the file holds. What you had is lost (export first to keep it).",
                ],
            ),
            _ => one(
                "Merge",
                &[
                    "Adds the bookmarks, connections and key overrides of the file to yours.",
                    "Settings you already have are kept.",
                ],
            ),
        },
        ChoosePurpose::Scripts(_) => Some(("Scripts".to_owned(), crate::app::scripts_help_lines())),
        ChoosePurpose::PluginStore(_) => one(
            "Plugins",
            &[
                "A plugin adds more than a script does: several commands, panel columns, viewers,",
                "a version, a repository to update from, and its own permissions that you allow once.",
                "Enter installs or updates the plugin under the cursor, Delete uninstalls it,",
                "F3 shows its commands and permissions, F5 reads the repositories again,",
                "F7 lists the repositories. Type to filter. The list stays open while it works.",
                "Writing your own, with an AI: docs/plugins.md, \"Developing a plugin with AI\".",
            ],
        ),
        ChoosePurpose::SavedMasks { .. } => one(
            "Saved masks",
            &[
                "The first rows are ready-made masks; the others are yours.",
                "Enter puts the mask in the form, where you can still change it.",
                "Ctrl+S saves what the form holds under a name; F2 renames and Delete removes a mask of yours.",
            ],
        ),
        ChoosePurpose::InsertPlaceholder { .. } => one(
            "Insert in the template",
            &[
                "Each row is a placeholder for the new name. Enter puts it in the template,",
                "at the cursor. Type to filter the list. replace, remove and regex ask for the text first.",
            ],
        ),
        ChoosePurpose::Checksums { verify, .. } => match (verify, cursor) {
            (Some(_), 0) => one(
                "Check the files",
                &[
                    "Reads the checksum file under the cursor and compares every file it lists",
                    "with the file on disk. Nothing is changed.",
                ],
            ),
            _ => one(
                "Write a checksum file",
                &[
                    "SHA-256 files are accepted by `sha256sum -c`, BLAKE3 ones by `b3sum --check`.",
                    "Combined: one file for everything. Per file: name.sha256 next to each file.",
                ],
            ),
        },
        ChoosePurpose::Properties(state) => {
            let row = state.rows.get(cursor).copied().unwrap_or(PropRow::Info);
            match row {
                PropRow::Info => one(
                    "Properties",
                    &[
                        "What is known about the item. Press e or F2 to change the date or",
                        "the permissions.",
                    ],
                ),
                PropRow::Modified => one(
                    "Date of the last change",
                    &["Enter to type a new date: now, 2026-11-17, 10:30 or 2026-11-17 10:30."],
                ),
                PropRow::Bit(_) => one(
                    "Permission",
                    &[
                        "Space or Enter switches this permission. The octal number follows.",
                        "Special bits: setuid and setgid run a program as its owner or group;",
                        "sticky on a folder lets only an owner delete what is inside.",
                    ],
                ),
                PropRow::Octal => one(
                    "Permissions as a number",
                    &["Enter to type them: 644 (rw-r--r--), 755 (rwxr-xr-x), 4755 (setuid)..."],
                ),
                PropRow::Recursive => one(
                    "Inside the folders",
                    &["Also changes everything inside the selected folders."],
                ),
                PropRow::Apply => one(
                    "Apply",
                    &["Makes the change (Ctrl+S does the same). Nothing is changed before."],
                ),
            }
        }
        ChoosePurpose::Git { .. } => {
            let (title, text): (&str, &[&str]) = match cursor {
                0 => ("Stage", &["git add: puts the selected files in the next commit."]),
                1 => (
                    "Unstage",
                    &[
                        "git restore --staged: takes the files out of the next commit;",
                        "the files themselves are not changed.",
                    ],
                ),
                2 => (
                    "Diff",
                    &[
                        "Shows what changed in the selected files since the last commit",
                        "(all changes when nothing is selected).",
                    ],
                ),
                3 => ("Commit", &["Commits what is staged, with the message you type."]),
                4 => (
                    "Discard",
                    &[
                        "Throws away the changes of the selected files and goes back to the",
                        "last commit. It cannot be undone, so it asks first.",
                    ],
                ),
                5 => (
                    "Switch branch",
                    &["Lists the local branches; Enter switches to the one chosen."],
                ),
                6 => ("Log", &["The last 40 commits, one line each."]),
                7 => (
                    "Pull",
                    &[
                        "Fetches and fast-forwards the current branch; it never creates a",
                        "merge commit on its own.",
                    ],
                ),
                _ => ("Push", &["Sends the commits of the current branch to its upstream."]),
            };
            one(title, text)
        }
        ChoosePurpose::GitBranches { .. } => one(
            "Switch branch",
            &["Enter switches to the branch. Git refuses when changes would be lost, and says so."],
        ),
        ChoosePurpose::Bookmarks(_) => one(
            "Bookmarks and recent folders",
            &[
                "Type to filter. Enter opens the folder, Delete removes a bookmark.",
                "Bookmarks are added with the Bookmark command; recent folders are kept alone.",
            ],
        ),
        ChoosePurpose::PluginResults { .. } => one(
            "Results of a plugin",
            &[
                "Space marks a file, a marks the extras (all but the best of each group), u clears the marks.",
                "s sorts by the next column and r reverses the order. Delete moves the marked files",
                "to the trash (after a question that lists them); the other keys are the plugin's.",
                "Enter shows the file in the panel.",
            ],
        ),
        ChoosePurpose::Basket(_) => one(
            "Basket",
            &[
                "Files collected from several folders. Copy, move, delete, pack or rename",
                "work on all of them. Enter shows an item in the panel.",
            ],
        ),
        ChoosePurpose::Duplicates(_) => one(
            "Duplicates",
            &[
                "Groups of files with the same content.",
                "The first of each group is kept; the first row puts the extra copies",
                "in the basket, so you decide what to do with them.",
            ],
        ),
        ChoosePurpose::Drives(_) => one(
            "Drives",
            &[
                "Disks, saved connections and places. Enter opens the place; Delete forgets",
                "a saved connection.",
            ],
        ),
        ChoosePurpose::DiskUsage { .. } => {
            one("Disk usage", &["The biggest items first. Enter looks into a folder."])
        }
        _ => None,
    }
}

/// The help for a question, by what it asks.
pub fn input_help(purpose: &InputPurpose) -> Option<Help> {
    match purpose {
        InputPurpose::Rename(_) => one(
            "Rename",
            &[
                "Type the new name. It never replaces another file. Changing only the",
                "letter case works. Shift+F2 renames many files with a template.",
            ],
        ),
        InputPurpose::CopyTo(_) | InputPurpose::MoveTo(_) => one(
            "Copy and move",
            &[
                "The destination is a folder, a path, or an address such as sftp://host/dir.",
                "Tab completes the path. A name that does not exist is created as a folder.",
            ],
        ),
        InputPurpose::GitCommit(_) => one(
            "Git commit",
            &["A short message that says what changed. Only what is staged is committed."],
        ),
        InputPurpose::Attributes(_) => one(
            "Dates and permissions",
            &["Words, in any order: now, 2026-11-17, 10:30, mode=755, -r (inside folders)."],
        ),
        _ => None,
    }
}

/// F1 in the text window: its keys.
pub fn text_window_lines() -> Vec<String> {
    lines(&[
        "Reads and edits a text file; New text file starts with an empty one.",
        "",
        "  F4, e           start editing (reading: Up, Down, PgUp, PgDn, Home, End)",
        "  Ctrl+S          save",
        "  Esc             leave; with changes it asks: save, discard or cancel",
        "  Ctrl+Z, Ctrl+Y  undo and redo",
        "  Ctrl+F          find; F3 and Shift+F3 the next and the previous",
        "  Ctrl+G          go to a line",
        "  F2              line numbers on and off",
        "  Ctrl+C, Ctrl+X  copy and cut the selection; Ctrl+V pastes",
        "  Tab, Shift+Tab  indent and unindent the lines selected",
        "  Ctrl+/          comment or uncomment the lines",
        "  Ctrl+A          select all",
        "  h               in reading: the hex dump",
        "",
        "If the file changed on disk meanwhile, saving asks: overwrite, reload,",
        "save under another name, or cancel.",
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_have_their_own_help() {
        let a = choose_help(&ChoosePurpose::SyncMode, 0).unwrap();
        let b = choose_help(&ChoosePurpose::SyncMode, 1).unwrap();
        assert_ne!(a.0, b.0);
        assert!(a.1.iter().any(|l| l.contains("DELETED")));
        assert!(choose_help(&ChoosePurpose::LinkKind(vec![]), 2).unwrap().0.contains("Hard"));
    }
}
