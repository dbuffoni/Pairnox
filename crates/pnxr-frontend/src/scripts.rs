//! The user's scripts as the Scripts dialog sees them: one `.rhai`
//! file each in the scripts folder, described by a header comment.
//!
//! ```text
//! // title: Date prefix
//! // description: Adds the date to the names
//! // category: Files
//! // short: DatePfx
//! // id: date-prefix.rhai
//! // privileges: read=other, write=panel, run=none, net=none, api=*
//! ```
//!
//! The `id` is the name of the file when the script was first saved, and it
//! stays when the file is renamed, so the shortcut, function key and button
//! name given to the command in the command list (F9) stay with it.

use std::path::{Path, PathBuf};

/// Where a deleted script goes (inside the scripts folder), so it can be
/// put back by hand.
pub const REMOVED: &str = ".removed";

/// File name endings of a script.
pub const EXTENSIONS: [&str; 1] = [".rhai"];

/// The header keys, in the order they are written.
const KEYS: [&str; 6] = ["title", "description", "category", "short", "id", "privileges"];

/// What a script says about itself in its header comment.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Meta {
    /// The name in the command list.
    pub title: String,
    /// One line on what it does.
    pub description: String,
    /// The command list category (a built-in one, else Scripts).
    pub category: String,
    /// The name of its button on the bottom bar.
    pub short: String,
    /// What the command is known by; empty: the name of the file.
    pub id: String,
    /// What it may do (the `privileges` line); empty: what scripts always
    /// had. See `pnxr_script::privileges`.
    pub privileges: String,
}

/// The header of `source`: the `// key: value` lines of its leading comment.
pub fn parse(source: &str) -> Meta {
    let mut meta = Meta::default();
    for line in source.lines() {
        let line = line.trim();
        let Some(comment) = line.strip_prefix("//") else {
            if line.is_empty() || line.starts_with("#!") {
                continue;
            }
            break;
        };
        let Some((key, value)) = comment.trim().split_once(':') else { continue };
        let value = value.trim().to_owned();
        match key.trim() {
            "title" => meta.title = value,
            "description" => meta.description = value,
            "category" => meta.category = value,
            "short" => meta.short = value,
            "id" => meta.id = value,
            "privileges" => meta.privileges = value,
            _ => {}
        }
    }
    meta
}

/// `source` with its header lines replaced by `meta`'s (empty values are
/// left out). The other comment lines and the code stay as they are.
pub fn with_meta(source: &str, meta: &Meta) -> String {
    let mut kept: Vec<&str> = Vec::new();
    let mut in_header = true;
    for line in source.lines() {
        if in_header {
            let trimmed = line.trim();
            let is_key = trimmed.strip_prefix("//").is_some_and(|c| {
                c.trim().split_once(':').is_some_and(|(k, _)| KEYS.contains(&k.trim()))
            });
            if is_key {
                continue;
            }
            if !trimmed.starts_with("//") && !trimmed.is_empty() {
                in_header = false;
            }
        }
        kept.push(line);
    }
    let mut out = String::new();
    for (key, value) in [
        ("title", &meta.title),
        ("description", &meta.description),
        ("category", &meta.category),
        ("short", &meta.short),
        ("id", &meta.id),
        ("privileges", &meta.privileges),
    ] {
        if !value.trim().is_empty() {
            out.push_str(&format!("// {key}: {}\n", value.trim()));
        }
    }
    out.push_str(&kept.join("\n"));
    if source.ends_with('\n') && !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

/// A script of the scripts folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Script {
    /// Its file.
    pub file: PathBuf,
    /// The name of the file (`date-prefix.rhai`).
    pub name: String,
    /// Its header.
    pub meta: Meta,
}

impl Script {
    /// What the command is known by: the `id` of the header, else the name
    /// of the file.
    pub fn id(&self) -> &str {
        if self.meta.id.is_empty() { &self.name } else { &self.meta.id }
    }

    /// What the list shows: the title, else the file name.
    pub fn title(&self) -> &str {
        if self.meta.title.is_empty() { &self.name } else { &self.meta.title }
    }
}

/// The scripts of `dir`, sorted by title.
pub fn list(dir: &Path) -> Vec<Script> {
    let Ok(read) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut scripts: Vec<Script> = read
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| path.is_file())
        .filter_map(|file| {
            let name = file.file_name()?.to_string_lossy().into_owned();
            if name.starts_with('.') || !EXTENSIONS.iter().any(|ext| name.ends_with(ext)) {
                return None;
            }
            let meta = parse(&std::fs::read_to_string(&file).unwrap_or_default());
            Some(Script { file, name, meta })
        })
        .collect();
    scripts.sort_by_key(|s| (s.title().to_lowercase(), s.name.clone()));
    scripts
}

/// What is wrong with `name` as the file name of a script: kebab-case
/// (lower case letters, digits and single dashes) and a script ending.
pub fn check_name(name: &str) -> Result<(), String> {
    let Some(ext) = EXTENSIONS.iter().find(|ext| name.ends_with(*ext)) else {
        return Err("The name ends with .rhai".into());
    };
    let stem = &name[..name.len() - ext.len()];
    let ok = !stem.is_empty()
        && !stem.starts_with('-')
        && !stem.ends_with('-')
        && !stem.contains("--")
        && stem.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if ok {
        Ok(())
    } else {
        Err("Use lower case letters, digits and single dashes (my-script.rhai)".into())
    }
}

/// A file name for a script called `title`: `Date prefix` is
/// `date-prefix.rhai`.
pub fn name_from_title(title: &str) -> String {
    let mut stem = String::new();
    for c in title.trim().chars() {
        if c.is_ascii_alphanumeric() {
            stem.push(c.to_ascii_lowercase());
        } else if !stem.ends_with('-') && !stem.is_empty() {
            stem.push('-');
        }
    }
    let stem = stem.trim_end_matches('-');
    format!("{}.rhai", if stem.is_empty() { "script" } else { stem })
}

/// Puts `file` in the `.removed` folder next to it (a number is added when
/// the name is taken there); returns where it went.
pub fn remove(file: &Path) -> std::io::Result<PathBuf> {
    let dir = file.parent().unwrap_or(Path::new(".")).join(REMOVED);
    std::fs::create_dir_all(&dir)?;
    let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let mut target = dir.join(&name);
    let mut n = 1;
    while target.exists() {
        target = dir.join(format!("{name}.{n}"));
        n += 1;
    }
    std::fs::rename(file, &target)?;
    Ok(target)
}

/// The text of a new script: a header and a few commented lines of the
/// library, ready to change.
pub fn template(title: &str) -> String {
    with_meta(
        "\n// Library: panel, other, selection(), file(), dir() (see F1 in this dialog).\n\
         // Each step below does one thing; print what was done.\n\
         for (const f of selection()) {\n  print(f.name);\n}\n",
        &Meta { title: title.to_owned(), ..Meta::default() },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOURCE: &str = "// title: Date prefix\n// description: Adds the date\n// note: kept\n\
        // category: Files\nfor (const f of selection()) {}\n// title: not a header\n";

    #[test]
    fn the_header_is_read_from_the_leading_comment_only() {
        let meta = parse(SOURCE);
        assert_eq!(meta.title, "Date prefix");
        assert_eq!(meta.description, "Adds the date");
        assert_eq!(meta.category, "Files");
        assert_eq!(meta.short, "");
        assert_eq!(parse("code();\n// title: late").title, "");
    }

    #[test]
    fn writing_the_header_round_trips_and_keeps_the_rest() {
        let mut meta = parse(SOURCE);
        meta.short = "DatePfx".into();
        meta.id = "date-prefix.rhai".into();
        let text = with_meta(SOURCE, &meta);
        assert_eq!(parse(&text), meta);
        assert!(text.contains("// note: kept"), "{text}");
        assert!(text.contains("for (const f of selection()) {}"), "{text}");
        assert!(text.ends_with("// title: not a header\n"), "{text}");
        // Once more: nothing doubles.
        assert_eq!(with_meta(&text, &meta), text);
        meta.title.clear();
        assert!(!with_meta(&text, &meta).lines().next().unwrap().contains("title"));
    }

    #[test]
    fn names_are_kebab_case_with_a_script_ending() {
        for good in ["date-prefix.rhai", "a1.rhai", "x.rhai"] {
            assert!(check_name(good).is_ok(), "{good}");
        }
        for bad in [
            "Date.rhai",
            "my script.rhai",
            "-a.rhai",
            "a--b.rhai",
            "a-.rhai",
            ".rhai",
            "name",
            "a_b.rhai",
        ] {
            assert!(check_name(bad).is_err(), "{bad}");
        }
        assert_eq!(name_from_title("Date prefix"), "date-prefix.rhai");
        assert_eq!(name_from_title("  Sort by year! "), "sort-by-year.rhai");
        assert_eq!(name_from_title("???"), "script.rhai");
    }

    #[test]
    fn the_list_is_sorted_by_title_and_skips_removed_files() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("b.rhai"), "// title: Alpha\n").unwrap();
        std::fs::write(dir.path().join("a.rhai"), "// title: Zulu\n").unwrap();
        std::fs::write(dir.path().join("c.rhai"), "").unwrap();
        std::fs::write(dir.path().join("notes.txt"), "").unwrap();
        let removed = remove(&dir.path().join("c.rhai")).unwrap();
        assert!(removed.starts_with(dir.path().join(REMOVED)));
        let titles: Vec<String> = list(dir.path()).iter().map(|s| s.title().to_owned()).collect();
        assert_eq!(titles, ["Alpha", "Zulu"]);
        // A second one with the same name does not overwrite the first.
        std::fs::write(dir.path().join("c.rhai"), "x").unwrap();
        let again = remove(&dir.path().join("c.rhai")).unwrap();
        assert_ne!(again, removed);
        assert!(removed.exists() && again.exists());
    }

    #[test]
    fn the_id_is_the_file_name_until_the_header_says_otherwise() {
        let mut script = Script {
            file: PathBuf::from("/s/new-name.rhai"),
            name: "new-name.rhai".into(),
            meta: Meta::default(),
        };
        assert_eq!(script.id(), "new-name.rhai");
        assert_eq!(script.title(), "new-name.rhai");
        script.meta.id = "old-name.rhai".into();
        assert_eq!(script.id(), "old-name.rhai");
    }
}
