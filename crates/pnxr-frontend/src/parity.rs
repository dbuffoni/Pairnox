//! One list of scenarios for both interfaces (SC-421).
//!
//! The terminal and the window draw the same screen description
//! ([`crate::view::Screen`]), so one key script must lead to the same
//! application state in both. The tests of `pnxr-tui` (which feed the keys to
//! the application directly) and of `pnxr-gui` (which starts the real window
//! with `--self-test`) run the scenarios below and check the screen
//! description with [`Scenario::check`]: what is open, what it says, and
//! what happened to the files. Pixels are not compared (see the manual, "Terminal and window").
//!
//! The first five families are the ones most used and where the two
//! interfaces differ most: the command list, the copy dialog, the settings,
//! the viewer and the dialogs made of text boxes (rename, connection).

use std::path::Path;

/// One key script and what must be true afterwards.
#[derive(Debug, Clone, Copy)]
pub struct Scenario {
    /// A name for failure messages.
    pub name: &'static str,
    /// The keys, as the window's `--self-test` takes them. The cursor of the
    /// left panel is on `notes.txt` before the first one.
    pub keys: &'static str,
    /// The kind of the open dialog or window (`None`: nothing is open).
    pub overlay: Option<&'static str>,
    /// Texts the open dialog's description must hold (anywhere in it).
    pub contains: &'static [&'static str],
    /// Files of the test folder (relative to its top) that must exist, or not.
    pub files: &'static [(&'static str, bool)],
}

/// The scenarios. The fixture: `left/notes.txt` ("first line", "second
/// line"), an empty `right/`; the left panel is active.
pub const SCENARIOS: &[Scenario] = &[
    // 1. The command list.
    Scenario {
        name: "commands: open",
        keys: "F9",
        overlay: Some("commands"),
        contains: &[],
        files: &[],
    },
    Scenario {
        name: "commands: filter by typing",
        keys: "F9 s e t t",
        overlay: Some("commands"),
        contains: &["sett", "Settings"],
        files: &[],
    },
    Scenario {
        name: "commands: run the first match",
        keys: "F9 s e t t Enter",
        overlay: Some("settings"),
        contains: &[],
        files: &[],
    },
    Scenario {
        name: "commands: Esc closes",
        keys: "F9 Esc",
        overlay: None,
        contains: &[],
        files: &[],
    },
    // 2. Copy and move.
    Scenario {
        name: "copy: the question names the other folder",
        keys: "F5",
        overlay: Some("input"),
        contains: &["Copy", "right"],
        files: &[("right/notes.txt", false)],
    },
    Scenario {
        name: "copy: Esc cancels",
        keys: "F5 Esc",
        overlay: None,
        contains: &[],
        files: &[("right/notes.txt", false)],
    },
    Scenario {
        name: "copy: Enter copies and leaves the original",
        keys: "F5 Enter",
        overlay: None,
        contains: &[],
        files: &[("right/notes.txt", true), ("left/notes.txt", true)],
    },
    Scenario {
        name: "move: Enter moves",
        keys: "F6 Enter",
        overlay: None,
        contains: &[],
        files: &[("right/notes.txt", true), ("left/notes.txt", false)],
    },
    // 3. Settings.
    Scenario {
        name: "settings: open and find",
        keys: "Ctrl+, f o n t",
        overlay: Some("settings"),
        contains: &["font"],
        files: &[],
    },
    Scenario {
        name: "settings: Esc closes",
        keys: "Ctrl+, Esc",
        overlay: None,
        contains: &[],
        files: &[],
    },
    // 4. The viewer.
    Scenario {
        name: "viewer: opens the text",
        keys: "F3",
        overlay: Some("viewer"),
        contains: &["first line", "second line", "Shift+arrows: select", "Ctrl+C: copy"],
        files: &[],
    },
    Scenario {
        name: "viewer: Esc closes",
        keys: "F3 Esc",
        overlay: None,
        contains: &[],
        files: &[],
    },
    // 5. Dialogs made of text boxes.
    Scenario {
        name: "rename: the field holds the name",
        keys: "F2",
        overlay: Some("input"),
        contains: &["notes.txt"],
        files: &[],
    },
    Scenario {
        name: "rename: typing and Enter renames",
        keys: "F2 Ctrl+U n e w . t x t Enter",
        overlay: None,
        contains: &[],
        files: &[("left/new.txt", true), ("left/notes.txt", false)],
    },
    Scenario {
        name: "connection: the form asks for an address",
        keys: "Shift+F1 End Enter",
        overlay: Some("form"),
        contains: &["Address"],
        files: &[],
    },
    Scenario {
        name: "connection: Esc closes",
        keys: "Shift+F1 End Enter Esc",
        overlay: None,
        contains: &[],
        files: &[],
    },
];

impl Scenario {
    /// Checks the screen description (`screen`, as JSON) and the files under
    /// `home` after the keys. `Err` says what is different.
    pub fn check(&self, screen: &serde_json::Value, home: &Path) -> Result<(), String> {
        let overlay = &screen["overlay"];
        let kind = overlay["kind"].as_str();
        if kind != self.overlay {
            return Err(format!("{}: overlay {kind:?}, wanted {:?}", self.name, self.overlay));
        }
        let text = overlay.to_string();
        for needle in self.contains {
            if !text.contains(needle) {
                return Err(format!("{}: {needle:?} is not in {text}", self.name));
            }
        }
        for (file, exists) in self.files {
            if home.join(file).exists() != *exists {
                return Err(format!(
                    "{}: {file} {} exist",
                    self.name,
                    if *exists { "does not" } else { "should not" }
                ));
            }
        }
        Ok(())
    }
}
