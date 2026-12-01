//! The Multi-rename form (SC-257): the ready-made templates, the insert
//! list, the help and the preview of the new names.

use std::collections::HashSet;

use pnxr_ops::{Counter, Item, NameTemplate};
use pnxr_vfs::{Entry, EntryKind, VfsPath};

use crate::form::{ListRow, Tone};

/// Ready-made templates: what they do, and the text for the field.
pub const PRESETS: [(&str, &str); 6] = [
    ("Numbered photos", "photo-{counter:3}.{ext lower}"),
    ("Date first", "{date}-{name}.{ext}"),
    ("Remove IMG_", "{name remove IMG_}.{ext}"),
    ("Lower case", "{name lower}.{ext lower}"),
    ("Spaces to underscores", "{name replace space with _}.{ext}"),
    ("Prefix with the folder name", "{parent}-{name}.{ext}"),
];

/// A row of the insert list: what is shown, what goes into the template,
/// and the change that first asks for text (`replace`, `remove`, `regex`).
pub struct Insert {
    /// The shown word.
    pub word: &'static str,
    /// What it means.
    pub meaning: &'static str,
    /// The text inserted (complete placeholder).
    pub text: &'static str,
    /// The change that asks for text first.
    pub asks: Option<&'static str>,
}

/// What `{` offers.
pub const INSERTS: &[Insert] = &[
    Insert { word: "name", meaning: "original name", text: "{name}", asks: None },
    Insert { word: "ext", meaning: "extension", text: "{ext}", asks: None },
    Insert { word: "counter", meaning: "counter, e.g. counter:3", text: "{counter:3}", asks: None },
    Insert { word: "date", meaning: "file date", text: "{date}", asks: None },
    Insert { word: "parent", meaning: "folder name", text: "{parent}", asks: None },
    Insert { word: "name lower", meaning: "name in lower case", text: "{name lower}", asks: None },
    Insert { word: "name upper", meaning: "name in UPPER CASE", text: "{name upper}", asks: None },
    Insert { word: "name title", meaning: "name in Title Case", text: "{name title}", asks: None },
    Insert {
        word: "ext lower",
        meaning: "extension in lower case",
        text: "{ext lower}",
        asks: None,
    },
    Insert { word: "replace", meaning: "replace text...", text: "name", asks: Some("replace") },
    Insert { word: "remove", meaning: "remove text...", text: "name", asks: Some("remove") },
    Insert {
        word: "regex",
        meaning: "regular expression (advanced)",
        text: "name",
        asks: Some("regex"),
    },
];

/// What F1 says.
pub fn help_lines() -> Vec<String> {
    [
        "Rename many files at once. One template gives the whole new name.",
        "",
        "Placeholders, in braces",
        "  {name}   name without extension        {ext}      extension, no dot",
        "  {counter}  counter; {counter:3} = 3 digits   {date}  date of the file",
        "  {parent}   name of the folder          {{ and }}  a literal brace",
        "",
        "Changes, after the word",
        "  {name lower}   {name upper}   {name title}",
        "  {name replace IMG_ with photo-}        text, literally",
        "  {name replace space with _}            space is a space",
        "  {name remove IMG_}                     take text out",
        "  {name replace a with b replace c with d}   several, in order",
        "  {name replace \"my photo\" with \"pic\"}     quotes when text has spaces",
        "  {name regex \"[0-9]+\" with \"#\"}          a regular expression (advanced)",
        "",
        "Typing { opens the list of placeholders. Space on a row of the",
        "preview leaves that file out. Ctrl+A asks the AI to write the template,",
        "Ctrl+O lists saved templates, Ctrl+S saves this one.",
        "Nothing is renamed before Enter, and Ctrl+Z takes it back.",
    ]
    .iter()
    .map(|l| (*l).to_owned())
    .collect()
}

/// One item to rename.
#[derive(Debug, Clone)]
pub struct Source {
    /// Where it is.
    pub path: VfsPath,
    /// Its name.
    pub name: String,
    /// The name of its folder.
    pub parent: String,
    /// Its date, `YYYY-MM-DD`.
    pub date: String,
    /// A folder.
    pub is_dir: bool,
}

/// The items of `paths`, with what the template needs, from the folder
/// listing `entries`.
pub fn sources(paths: &[VfsPath], entries: &[Entry]) -> Vec<Source> {
    paths
        .iter()
        .map(|path| {
            let name = path.file_name().unwrap_or_default().to_owned();
            let entry = entries.iter().find(|e| e.name == name);
            Source {
                parent: path
                    .parent()
                    .and_then(|p| p.file_name().map(str::to_owned))
                    .unwrap_or_default(),
                date: entry
                    .and_then(|e| e.modified)
                    .map(|t| pnxr_panel::format::local_time(t).chars().take(10).collect())
                    .unwrap_or_default(),
                is_dir: entry.is_some_and(|e| matches!(e.kind, EntryKind::Directory)),
                path: path.clone(),
                name,
            }
        })
        .collect()
}

/// What the form shows for a template.
#[derive(Debug, Clone, Default)]
pub struct Preview {
    /// The rows of the list.
    pub rows: Vec<ListRow>,
    /// The place of each row among the items.
    pub ids: Vec<usize>,
    /// The new name of every item (its own name when it stays).
    pub names: Vec<String>,
    /// How many items are renamed (changed and not left out).
    pub renamed: usize,
    /// Names that are wrong (empty, a slash, twice, taken by another file).
    pub conflicts: usize,
    /// The line above the rows.
    pub summary: String,
    /// Why the template cannot be used.
    pub error: Option<String>,
}

/// The new names `template` gives `sources`. `left_out` items keep their
/// name; `taken` are the names of the folder that stay where they are.
pub fn preview(
    sources: &[Source],
    template: &str,
    counter: Counter,
    changed_only: bool,
    left_out: &[bool],
    taken: &HashSet<String>,
) -> Preview {
    let parsed = match NameTemplate::parse(template) {
        Ok(parsed) => parsed,
        Err(e) => {
            return Preview {
                names: sources.iter().map(|s| s.name.clone()).collect(),
                summary: "Fix the template to see the new names".into(),
                error: Some(e.0),
                ..Preview::default()
            };
        }
    };
    let out = |i: usize| left_out.get(i) == Some(&true);
    let mut names: Vec<String> = Vec::with_capacity(sources.len());
    let mut index = 0;
    for (i, s) in sources.iter().enumerate() {
        if out(i) {
            names.push(s.name.clone());
            continue;
        }
        let item = Item { name: &s.name, parent: &s.parent, date: &s.date, is_dir: s.is_dir };
        names.push(parsed.render(&item, index, counter));
        index += 1;
    }
    // Names the folder keeps: the ones that are not renamed away.
    let leaving: HashSet<&str> = sources
        .iter()
        .enumerate()
        .filter(|(i, s)| !out(*i) && names[*i] != s.name)
        .map(|(_, s)| s.name.as_str())
        .collect();
    let mut seen: HashSet<&str> = HashSet::new();
    let (mut rows, mut ids) = (Vec::new(), Vec::new());
    let (mut changed, mut unchanged, mut conflicts) = (0, 0, 0);
    for (i, s) in sources.iter().enumerate() {
        let new = &names[i];
        let same = *new == s.name;
        let bad = if out(i) {
            None
        } else if new.is_empty() || new == "." || new == ".." || new.contains('/') {
            Some("not a name")
        } else if !seen.insert(new.as_str()) && !same {
            Some("twice")
        } else if !same && taken.contains(new) && !leaving.contains(new.as_str()) {
            Some("exists")
        } else {
            None
        };
        if out(i) {
            unchanged += 1;
        } else if bad.is_some() {
            conflicts += 1;
        } else if same {
            unchanged += 1;
        } else {
            changed += 1;
        }
        if changed_only && same && !out(i) {
            continue;
        }
        let (text, tone) = match (out(i), bad, same) {
            (true, _, _) => (format!("  {}  (left out)", s.name), Tone::Dim),
            (_, Some(reason), _) => (format!("! {} -> {new}   ({reason})", s.name), Tone::Bad),
            (_, None, true) => (format!("  {}  (unchanged)", s.name), Tone::Dim),
            _ => (format!("  {} -> {new}", s.name), Tone::Normal),
        };
        rows.push(ListRow { text, tone });
        ids.push(i);
    }
    let mut summary = format!("{changed} change, {unchanged} unchanged");
    if conflicts > 0 {
        summary.push_str(&format!(", {conflicts} conflict"));
    }
    Preview { rows, ids, names, renamed: changed, conflicts, summary, error: None }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(name: &str) -> Source {
        Source {
            path: VfsPath::from_local(std::env::temp_dir().join(name)).unwrap(),
            name: name.to_owned(),
            parent: "Trip".into(),
            date: "2026-12-01".into(),
            is_dir: false,
        }
    }

    #[test]
    fn every_preset_parses() {
        for (_, text) in PRESETS {
            NameTemplate::parse(text).unwrap();
        }
        for insert in INSERTS.iter().filter(|i| i.asks.is_none()) {
            NameTemplate::parse(insert.text).unwrap();
        }
    }

    #[test]
    fn the_preview_marks_changes_conflicts_and_left_out_items() {
        let items = [source("IMG_1.JPG"), source("notes.txt"), source("IMG_2.JPG")];
        let counter = Counter::default();
        let none = HashSet::new();
        let p = preview(&items, "{name remove IMG_}.{ext}", counter, false, &[], &none);
        assert_eq!(p.names, ["1.JPG", "notes.txt", "2.JPG"]);
        assert_eq!(p.summary, "2 change, 1 unchanged");
        assert_eq!(p.rows.len(), 3);
        // Changed only hides the unchanged one.
        let p = preview(&items, "{name remove IMG_}.{ext}", counter, true, &[], &none);
        assert_eq!(p.rows.len(), 2);
        assert_eq!(p.ids, [0, 2]);
        // Two files with one name, and a name that is taken.
        let p = preview(&items, "x", counter, false, &[], &none);
        assert!(p.summary.contains("conflict") && p.conflicts == 2, "{}", p.summary);
        let taken: HashSet<String> = ["1.JPG".to_owned()].into();
        let p = preview(&items, "{name remove IMG_}.{ext}", counter, false, &[], &taken);
        assert_eq!(p.conflicts, 1);
        // A left-out item keeps its name and the counter skips it.
        let p = preview(&items, "{counter}", counter, false, &[true, false, false], &none);
        assert_eq!(p.names, ["IMG_1.JPG", "1", "2"]);
        // A mistake in the template is reported, nothing is renamed.
        let p = preview(&items, "{nam}", counter, false, &[], &none);
        assert!(p.error.is_some() && p.renamed == 0);
    }
}
