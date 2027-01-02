//! The catalogue of what a script can call, for the editor's function list
//! (Ctrl+L): each function with what it does in a sentence, what it needs,
//! its signature and an example. The operations come from the API spec
//! (`api/pnxr-api.toml`), the helpers and objects of the Rhai library are
//! listed here; a test fails when an operation has no example.

/// One function, object or helper a script can use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunctionDoc {
    /// Its name as written in a script (`read_text`).
    pub name: String,
    /// What it does, in a sentence.
    pub summary: String,
    /// How it is called (`read_text(path) -> string`).
    pub signature: String,
    /// What the plugin must be allowed to use it (`read`, `write`, `run`,
    /// `network`, `ui`, `apis`) or `nothing`.
    pub needs: String,
    /// A few lines that use it.
    pub example: String,
}

/// The examples of the operations of the spec, by their script name.
const OPERATION_EXAMPLES: &[(&str, &str)] = &[
    ("print", "print(\"found\", selection().len(), \"files\");"),
    ("list", "for e in list(panel.path) {\n    print(e.name, e.size);\n}"),
    ("stat", "let info = stat(\"notes.txt\");\nprint(info.size, info.modified);"),
    ("exists", "if !exists(\"backup\") {\n    mkdir(\"backup\");\n}"),
    ("read_text", "let text = read_text(\"notes.txt\");\nprint(text.len());"),
    ("write_text", "write_text(\"report.txt\", \"done\\n\");"),
    ("write_bytes", "write_bytes(\"zeros.bin\", blob(16, 0));"),
    ("mkdir", "mkdir(join(panel.path, \"new folder\"));"),
    ("rename", "rename(\"draft.txt\", \"final.txt\");"),
    ("remove", "remove(\"old.tmp\");"),
    ("copy", "copy([\"a.txt\", \"b.txt\"], \"backup\", #{ conflict: \"skip\" });"),
    ("run", "let r = run(\"git\", [\"status\", \"--short\"]);\nprint(r.stdout);"),
    (
        "show_results",
        "show_results(#{ title: \"Big files\", rows: [#{ path: \"a.iso\", detail: \"4 GB\" }] });",
    ),
    ("join", "let target = join(panel.path, \"out\", \"result.txt\");"),
    ("basename", "print(basename(\"/home/me/photo.jpg\")); // photo.jpg"),
    ("dirname", "print(dirname(\"/home/me/photo.jpg\")); // /home/me"),
    (
        "read_bytes",
        "let bytes = read_bytes(\"icon.png\");\nprint(bytes.len());\n// only a range: read_bytes(path, offset, length), at most 16 MiB\nlet head = read_bytes(\"movie.mkv\", 0, 4);",
    ),
    (
        "hash",
        "// hash(path), hash(path, algorithm), hash(path, algorithm, offset, length)\nlet sum = hash(\"big.iso\", \"sha256\");\nprint(sum);",
    ),
    ("alert", "alert(\"All files were renamed\");"),
    ("confirm", "if confirm(\"Delete the copies?\") {\n    delete([\"copy1.txt\"]);\n}"),
    (
        "prompt",
        "let name = prompt(\"New name\");\nif name != () {\n    rename(\"a.txt\", name);\n}",
    ),
    ("pick", "let choice = pick(\"Format\", [\"zip\", \"tar.gz\", \"7z\"]);"),
    (
        "form",
        "let v = form(#{ title: \"Resize\", fields: [#{ name: \"width\", label: \"Width\", kind: \"number\" }] });",
    ),
    ("progress", "for i in 0..10 {\n    progress(i + 1, 10, \"working\");\n}"),
    ("status", "status(\"Reading the folder\u{2026}\");"),
    ("move", "move([\"a.txt\"], \"archive\");"),
    ("delete", "delete([\"old.tmp\"], #{ trash: true });"),
    (
        "job",
        "job(\"copy\", #{ sources: [\"a.txt\"], destination: \"backup\", conflict: \"skip\" });",
    ),
    (
        "pack",
        "pack([\"photos\", \"notes.txt\"], \"backup.zip\");\npack([\"photos\"], \"backup.7z\", #{ level: 9, password: \"secret\" });",
    ),
    (
        "unpack",
        "unpack(\"backup.zip\", \"restored\");\nunpack(\"locked.7z\", \"out\", #{ password: \"secret\" });",
    ),
    (
        "archive_path",
        "// look inside an archive without unpacking it\nlet root = archive_path(\"backup.zip\");\nfor e in list(root) {\n    print(e.name);\n}\nlet text = read_text(archive_path(\"backup.zip\", \"notes.txt\"));",
    ),
    ("fetch", "let r = fetch(\"https://example.org/data.json\");\nprint(r.status);"),
    ("store_get", "let last = store_get(\"last_run\");"),
    ("store_set", "store_set(\"last_run\", now());"),
    ("store_remove", "store_remove(\"last_run\");"),
    ("set_clipboard", "set_clipboard(selection()[0].path);"),
    ("navigate", "navigate(\"/home/me/Downloads\");"),
    ("select", "select([\"a.txt\", \"b.txt\"]);"),
    ("call_api", "let sizes = call_api(\"images.sizes\", [\"photo.jpg\"]);"),
    ("reply", "reply(#{ width: 800, height: 600 });"),
];

/// The helpers of the Rhai library and the objects a script starts with:
/// (name, signature, summary, example).
const LIBRARY: &[(&str, &str, &str, &str)] = &[
    (
        "args",
        "args",
        "The arguments the command was started with.",
        "for a in args {\n    print(a);\n}",
    ),
    (
        "context",
        "context",
        "Where the script was started: the panel, the other panel and the selection.",
        "print(context.panel.path);",
    ),
    (
        "panel",
        "panel",
        "The active panel: its path and what it lists.",
        "print(panel.path);\nfor f in panel.files() {\n    print(f.name);\n}",
    ),
    (
        "other",
        "other",
        "The other panel, the usual place to copy or move to.",
        "copy([selection()[0].path], other.path);",
    ),
    (
        "selection",
        "selection",
        "The marked items, or the one under the cursor.",
        "for f in selection {\n    print(f.name, f.size);\n}",
    ),
    (
        "file",
        "file(path) -> File",
        "A file object: name, size, modified time, text and copy/move/delete methods.",
        "let f = file(\"notes.txt\");\nprint(f.name, f.size);",
    ),
    (
        "dir",
        "dir(path) -> Dir",
        "A folder object: its files(), dirs() and a file(name) inside it.",
        "for f in dir(\"photos\").files() {\n    print(f.name);\n}",
    ),
    (
        "slug",
        "slug(text) -> string",
        "Turns text into a file-friendly name: lower case, no accents, dashes.",
        "print(slug(\"Caf\u{e9} Menu 2024\")); // cafe-menu-2024",
    ),
    (
        "pad",
        "pad(value, width) -> string",
        "A number or text padded with zeros to a width.",
        "print(pad(7, 3)); // 007",
    ),
    (
        "random",
        "random(max) -> int",
        "A random whole number from 0 up to max (not included).",
        "let n = random(10);",
    ),
    (
        "now",
        "now() -> int",
        "The current time in milliseconds since 1970.",
        "store_set(\"last\", now());",
    ),
    (
        "today",
        "today() -> string",
        "Today's date as YYYY-MM-DD.",
        "rename(\"a.txt\", today() + \"-a.txt\");",
    ),
    (
        "format_date",
        "format_date(ms, pattern?) -> string",
        "Formats a time in milliseconds (default YYYY-MM-DD; also YYYY, MM, DD, HH, mm, ss).",
        "print(format_date(now(), \"YYYY-MM-DD HH:mm\"));",
    ),
    (
        "push",
        "items.push(item)",
        "Adds an item at the end of a list.",
        "let names = [];\nnames.push(\"a\");",
    ),
    (
        "insert",
        "items.insert(at, item)",
        "Puts an item into a list at a position.",
        "let names = [\"b\"];\nnames.insert(0, \"a\");",
    ),
    (
        "sort_by",
        "items.sort_by(key)",
        "Sorts a list by the value a function gives for each item.",
        "let sorted = selection.sort_by(|f| f.size);",
    ),
    (
        "group_by",
        "items.group_by(key) -> map",
        "Groups a list into a map by the value a function gives for each item.",
        "let by_type = selection.group_by(|f| f.ext);",
    ),
    (
        "unique",
        "items.unique(key?) -> list",
        "A list without repeats (by a key when one is given).",
        "let names = [\"a\", \"b\", \"a\"].unique(); // [\"a\", \"b\"]",
    ),
    ("log", "log(value)", "Writes a line to the script's output, like print.", "log(\"started\");"),
    (
        "warn",
        "warn(value)",
        "Writes a warning line to the script's output.",
        "warn(\"no files selected\");",
    ),
];

/// Every function of the catalogue, operations first, then the helpers and
/// objects; sorted by name inside each group.
pub fn functions() -> Vec<FunctionDoc> {
    let spec = pnxr_api::spec();
    let mut docs: Vec<FunctionDoc> = spec
        .operations
        .iter()
        .map(|op| {
            let name = pnxr_api::snake_case(&op.name);
            let args: Vec<String> = op
                .args
                .iter()
                .map(|a| format!("{}{}", a.name, if a.optional { "?" } else { "" }))
                .collect();
            let example = OPERATION_EXAMPLES
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, e)| (*e).to_owned())
                .unwrap_or_default();
            FunctionDoc {
                signature: format!("{name}({}) -> {}", args.join(", "), op.returns),
                summary: op.summary.clone(),
                needs: if op.access == "none" { "nothing".to_owned() } else { op.access.clone() },
                name,
                example,
            }
        })
        .collect();
    docs.sort_by(|a, b| a.name.cmp(&b.name));
    let mut helpers: Vec<FunctionDoc> = LIBRARY
        .iter()
        .map(|(name, signature, summary, example)| FunctionDoc {
            name: (*name).to_owned(),
            summary: (*summary).to_owned(),
            signature: (*signature).to_owned(),
            needs: "nothing".to_owned(),
            example: (*example).to_owned(),
        })
        .collect();
    helpers.sort_by(|a, b| a.name.cmp(&b.name));
    docs.extend(helpers);
    docs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_function_has_a_summary_and_an_example() {
        let docs = functions();
        assert!(docs.len() > 50, "{}", docs.len());
        for doc in &docs {
            assert!(!doc.summary.is_empty(), "{} has no summary", doc.name);
            assert!(!doc.example.is_empty(), "{} has no example: add it to the table", doc.name);
        }
        for name in ["pack", "unpack", "archive_path"] {
            assert!(docs.iter().any(|d| d.name == name), "{name} is missing");
        }
    }

    #[test]
    fn the_examples_are_valid_scripts() {
        let mut bad = Vec::new();
        for doc in functions() {
            if let Err(e) = crate::check(&doc.name, &doc.example) {
                bad.push(format!("{}: {e}", doc.name));
            }
        }
        assert!(bad.is_empty(), "examples that do not check:\n{}", bad.join("\n"));
    }
}
