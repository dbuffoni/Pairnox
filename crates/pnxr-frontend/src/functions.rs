//! What a script can call: the catalogue behind completion, the signature
//! hint and the function catalogue dialog (Ctrl+L in the script editor).
//!
//! The entries come from three places that are already the source of truth:
//! the operations of `api/pnxr-api.toml`, the helpers and objects listed in
//! the engine's reference, and the functions the installed plugins provide
//! (`call_api`). Nothing is typed twice; a test checks that every function the
//! engine registers has an entry.

/// What an entry is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    /// A function: `read_text(path)`.
    Function,
    /// A method of a value: `file.copy_to(folder)`, `text.trim()`.
    Method,
    /// A reserved word.
    Keyword,
    /// A value every script starts with: `selection`.
    Constant,
    /// A function that makes an object (`file(path)`), listed with the others.
    Object,
    /// A function an installed plugin provides, called with `call_api`.
    PluginFunction,
}

impl EntryKind {
    /// A word for the list.
    pub fn word(self) -> &'static str {
        match self {
            EntryKind::Function => "function",
            EntryKind::Method => "method",
            EntryKind::Keyword => "keyword",
            EntryKind::Constant => "constant",
            EntryKind::Object => "object",
            EntryKind::PluginFunction => "plugin function",
        }
    }
}

/// One thing a script can use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// The name as written (`read_text`, `exists`, `text.stats`).
    pub name: String,
    /// What it is.
    pub kind: EntryKind,
    /// The group it is listed in.
    pub group: String,
    /// How to call it: `read_text(path: string) -> string`.
    pub signature: String,
    /// One line about it.
    pub summary: String,
    /// What it needs: `read`, `write`, `run`, `ui`, or empty.
    pub access: String,
    /// The plugin that provides it (plugin functions only).
    pub plugin: String,
    /// A line to put into a script, with `$` where the cursor goes.
    pub example: String,
}

impl Entry {
    fn new(kind: EntryKind, group: &str, name: &str, signature: &str, summary: &str) -> Self {
        Entry {
            name: name.to_owned(),
            kind,
            group: group.to_owned(),
            signature: signature.to_owned(),
            summary: summary.to_owned(),
            access: String::new(),
            plugin: String::new(),
            example: String::new(),
        }
    }

    /// The text the catalogue inserts: the call with its arguments named, or
    /// the plain name.
    pub fn snippet(&self) -> String {
        if !self.example.is_empty() {
            return self.example.replace('$', "");
        }
        match self.kind {
            EntryKind::Function | EntryKind::Object => {
                let params = parameters(&self.signature);
                format!("{}({})", self.name, params.join(", "))
            }
            EntryKind::Method => {
                let params = parameters(&self.signature);
                format!("{}({})", self.name, params.join(", "))
            }
            EntryKind::PluginFunction => {
                let params = parameters(&self.signature);
                let args = params.join(", ");
                format!("call_api(\"{}\", [{}])", self.name, args)
            }
            _ => self.name.clone(),
        }
    }
}

/// The names of the arguments in a signature `name(a: T, b?: U) -> R`
/// (optional ones left out; `[, x]` notations are skipped).
pub fn parameters(signature: &str) -> Vec<String> {
    let Some(open) = signature.find('(') else { return Vec::new() };
    let mut depth = 0usize;
    let mut text = String::new();
    let mut parts: Vec<String> = Vec::new();
    for c in signature[open + 1..].chars() {
        match c {
            '(' | '[' | '{' | '<' => {
                depth += 1;
                text.push(c);
            }
            ')' if depth == 0 => break,
            ')' | ']' | '}' | '>' => {
                depth = depth.saturating_sub(1);
                text.push(c);
            }
            ',' if depth == 0 => parts.push(std::mem::take(&mut text)),
            _ => text.push(c),
        }
    }
    parts.push(text);
    parts
        .into_iter()
        .map(|p| p.trim().to_owned())
        .filter(|p| !p.is_empty() && !p.starts_with('['))
        .filter(|p| !p.contains("?:") && !p.contains('?'))
        .map(|p| {
            if p.starts_with('|') {
                // A closure argument: `|x| key[, descending]` is `|x| key`.
                p.split('[').next().unwrap_or("").trim().to_owned()
            } else {
                p.split([':', ' ']).next().unwrap_or("").to_owned()
            }
        })
        .filter(|p| !p.is_empty())
        .collect()
}

/// The reserved words of the language.
pub const KEYWORDS: &[&str] = &[
    "let", "const", "fn", "if", "else", "switch", "do", "while", "until", "loop", "for", "in",
    "break", "continue", "return", "throw", "try", "catch", "true", "false",
];

/// The methods of files, folders and common values that scripts use.
fn methods() -> Vec<Entry> {
    use EntryKind::Method;
    let file = "File and Dir";
    let text = "Text, lists and maps";
    let mut list: Vec<Entry> = Vec::new();
    let mut add = |group: &str, name: &str, signature: &str, summary: &str| {
        list.push(Entry::new(Method, group, name, signature, summary));
    };
    // File
    add(file, "exists", "exists() -> bool", "Whether it is there.");
    add(file, "is_dir", "is_dir() -> bool", "Whether it is a folder.");
    add(file, "text", "text() -> string", "Reads the file as text.");
    add(file, "lines", "lines() -> string[]", "Reads the file as a list of lines.");
    add(file, "bytes", "bytes() -> blob", "Reads the file as bytes.");
    add(file, "json", "json() -> any", "Reads the file as JSON.");
    add(file, "write", "write(text: string)", "Replaces the content of the file.");
    add(file, "write_json", "write_json(value: any)", "Writes a value as JSON.");
    add(file, "append", "append(text: string)", "Adds text at the end of the file.");
    add(file, "image", "image() -> map", "Size and details of a picture.");
    add(file, "remove", "remove()", "Deletes the file or folder.");
    add(file, "rename_to", "rename_to(name: string)", "Renames it, in the same folder.");
    add(file, "copy_to", "copy_to(folder: string, options?: map)", "Copies it into a folder.");
    add(file, "move_to", "move_to(folder: string)", "Moves it into a folder.");
    // Dir
    add(file, "list", "list() -> (File | Dir)[]", "The entries of a folder, folders first.");
    add(file, "files", "files() -> File[]", "The files of a folder.");
    add(file, "dirs", "dirs() -> Dir[]", "The folders of a folder.");
    add(file, "all", "all() -> (File | Dir)[]", "Every entry below a folder.");
    add(file, "file", "file(name: string) -> File", "A file inside a folder.");
    add(file, "dir", "dir(name: string) -> Dir", "A folder inside a folder.");
    add(file, "make", "make()", "Creates the folder.");
    // Text, lists
    add(text, "len", "len() -> int", "The length of a text, list or map.");
    add(text, "is_empty", "is_empty() -> bool", "Whether it has nothing in it.");
    add(text, "push", "push(item: any)", "Adds an item at the end of a list.");
    add(text, "pop", "pop() -> any", "Takes the last item of a list.");
    add(text, "contains", "contains(item: any) -> bool", "Whether a text or list holds it.");
    add(text, "split", "split(separator: string) -> string[]", "Cuts a text into a list.");
    add(text, "trim", "trim() -> string", "Removes spaces at both ends.");
    add(text, "replace", "replace(from: string, to: string)", "Replaces every `from` in a text.");
    add(text, "starts_with", "starts_with(prefix: string) -> bool", "Whether a text starts so.");
    add(text, "ends_with", "ends_with(suffix: string) -> bool", "Whether a text ends so.");
    add(text, "to_upper", "to_upper() -> string", "The text in capitals.");
    add(text, "to_lower", "to_lower() -> string", "The text in small letters.");
    add(text, "sub_string", "sub_string(start: int, len: int) -> string", "A part of a text.");
    add(text, "index_of", "index_of(part: string) -> int", "Where a part starts, -1 if absent.");
    add(text, "keys", "keys() -> string[]", "The keys of a map.");
    add(text, "values", "values() -> any[]", "The values of a map.");
    add(text, "join", "join(separator: string) -> string", "Joins a list into a text.");
    add(text, "map", "map(|x| expression) -> any[]", "A list made of each item changed.");
    add(text, "filter", "filter(|x| condition) -> any[]", "The items for which the condition holds.");
    add(text, "reduce", "reduce(|total, x| expression, start) -> any", "Folds a list into one value.");
    add(text, "sort", "sort()", "Sorts a list in place.");
    add(text, "reverse", "reverse()", "Reverses a list in place.");
    add(text, "to_string", "to_string() -> string", "A value as text.");
    add(text, "to_int", "to_int() -> int", "A value as a whole number.");
    list
}

/// Reads the engine's reference (see `pnxr_rhai::reference`) into entries.
pub fn parse_reference(reference: &str) -> Vec<Entry> {
    let mut entries = Vec::new();
    let mut group = String::from("Functions");
    let mut pending = String::new();
    for line in reference.lines() {
        let line = line.trim_end();
        if let Some(header) = line.strip_prefix("// ---- ") {
            group = header.split('(').next().unwrap_or(header).trim().to_owned();
            if group.starts_with("operations") {
                group = "Operations".into();
            }
            let mut chars = group.chars();
            group = chars
                .next()
                .map(|c| c.to_uppercase().collect::<String>() + chars.as_str())
                .unwrap_or_default();
            pending.clear();
            continue;
        }
        if line.is_empty() {
            pending.clear();
            continue;
        }
        if let Some(comment) = line.strip_prefix("// ") {
            // A comment before a signature describes it; the object notes
            // ("// File: .name ...") are covered by the methods table.
            pending = comment.to_owned();
            continue;
        }
        let (code, summary) = match line.split_once("//") {
            Some((code, comment)) => (code.trim_end(), comment.trim().to_owned()),
            None => (line, String::new()),
        };
        let summary = if summary.is_empty() { std::mem::take(&mut pending) } else { summary };
        let (access, summary) = match summary.strip_prefix("needs: ") {
            Some(a) => (a.to_owned(), std::mem::take(&mut pending)),
            None => (String::new(), summary),
        };
        pending.clear();
        let name_part = code.split(['(', ':', ' ']).next().unwrap_or("");
        if name_part.is_empty() {
            continue;
        }
        let is_constant = !code.contains('(') && code.contains(':');
        let (kind, name) = if is_constant {
            (EntryKind::Constant, name_part.to_owned())
        } else if let Some((_, method)) = name_part.split_once('.') {
            (EntryKind::Method, method.to_owned())
        } else if matches!(name_part, "file" | "dir") {
            (EntryKind::Object, name_part.to_owned())
        } else {
            (EntryKind::Function, name_part.to_owned())
        };
        let mut entry = Entry::new(kind, &group, &name, code.trim(), &summary);
        entry.access = access;
        entries.push(entry);
    }
    entries
}

/// Everything a script can use, without the plugins.
pub fn base_entries(reference: &str) -> Vec<Entry> {
    let mut entries = parse_reference(reference);
    entries.extend(methods());
    for word in KEYWORDS {
        entries.push(Entry::new(EntryKind::Keyword, "Language", word, "", ""));
    }
    entries.sort_by(|a, b| a.group.cmp(&b.group).then(a.name.cmp(&b.name)));
    entries
}

#[cfg(feature = "scripting")]
/// The catalogue of this installation: the API, the helpers, and the
/// functions of the installed plugins (`plugins_dir`).
pub fn build(plugins_dir: &std::path::Path) -> Vec<Entry> {
    let mut entries = base_entries(&pnxr_script::reference());
    let (plugins, _) = pnxr_script::plugin::discover(plugins_dir);
    for plugin in plugins {
        for api in &plugin.manifest.apis {
            let args: Vec<String> = api
                .args
                .iter()
                .map(|a| format!("{}{}: {}", a.name, if a.optional { "?" } else { "" }, a.kind))
                .collect();
            let signature = format!("{}({}) -> {}", api.name, args.join(", "), api.returns);
            let mut entry = Entry::new(
                EntryKind::PluginFunction,
                "Plugin functions",
                &api.name,
                &signature,
                &api.summary,
            );
            entry.plugin = plugin.name().to_owned();
            entry.access = "apis".into();
            entries.push(entry);
        }
    }
    entries
}

/// Entries for tests and for a build without scripting.
pub fn empty() -> Vec<Entry> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "// Pairnox API\n\n// ---- operations (spec)\n// Reads a file as text.\nread_text(path: string) -> string   // needs: read\n\n// ---- constants\nargs: string[]                 // the arguments\nselection: (File | Dir)[]      // the selected entries\n\n// ---- text and paths\narray.join(separator) -> string\nslug(text) -> string           // \"My File (1)\" gives \"my-file-1\"\n";

    #[test]
    fn the_reference_becomes_entries() {
        let e = parse_reference(SAMPLE);
        let read = e.iter().find(|e| e.name == "read_text").unwrap();
        assert_eq!(read.kind, EntryKind::Function);
        assert_eq!(read.summary, "Reads a file as text.");
        assert_eq!(read.access, "read");
        assert_eq!(read.group, "Operations");
        let args = e.iter().find(|e| e.name == "args").unwrap();
        assert_eq!(args.kind, EntryKind::Constant);
        assert_eq!(args.group, "Constants");
        let join = e.iter().find(|e| e.name == "join").unwrap();
        assert_eq!(join.kind, EntryKind::Method);
        assert!(e.iter().any(|e| e.name == "slug" && e.summary.starts_with("\"My File")));
    }

    #[test]
    fn parameters_are_named_without_optional_ones() {
        assert_eq!(parameters("copy(sources: string[], destination: string, options?: map) -> Job"), ["sources", "destination"]);
        assert_eq!(parameters("sort_by(items, |x| key[, descending]) -> array"), ["items", "|x| key"]);
        assert!(parameters("exists() -> bool").is_empty());
    }

    #[test]
    fn a_snippet_names_the_arguments() {
        let mut e = Entry::new(EntryKind::Function, "g", "pad", "pad(value, width) -> string", "");
        assert_eq!(e.snippet(), "pad(value, width)");
        e.kind = EntryKind::PluginFunction;
        e.name = "text.stats".into();
        e.signature = "text.stats(path: string) -> TextStats".into();
        assert_eq!(e.snippet(), "call_api(\"text.stats\", [path])");
    }
}
