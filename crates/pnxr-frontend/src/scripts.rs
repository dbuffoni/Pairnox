//! The user's scripts as the Scripts window lists them: each script file
//! starts with header comments that name it.
//!
//! ```text
//! // title: Tidy the downloads
//! // description: Moves old files into a folder named old.
//! // key: Ctrl+Shift+T
//! ```
//!
//! The header is what the window and the command list show; a script
//! without one is listed under its file name.

use std::path::{Path, PathBuf};

/// What a script says about itself.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Header {
    /// The name shown in lists (empty: the file name is shown).
    pub title: String,
    /// What it does, in one sentence.
    pub description: String,
    /// The key that runs it (a chord such as `Ctrl+Shift+T`), if any.
    pub key: String,
}

/// One script of the scripts folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptInfo {
    /// The file.
    pub file: PathBuf,
    /// Its header.
    pub header: Header,
}

impl ScriptInfo {
    /// The file name.
    pub fn file_name(&self) -> String {
        self.file.file_name().unwrap_or_default().to_string_lossy().into_owned()
    }

    /// The name for lists: the title, else the file name.
    pub fn title(&self) -> String {
        if self.header.title.is_empty() { self.file_name() } else { self.header.title.clone() }
    }
}

/// A script Claude wrote and tested (`pnxr ai new --draft`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Draft {
    /// What it does and any limits, in Claude's words.
    pub summary: String,
    /// The file name Claude gave it.
    pub name: String,
    /// The code.
    pub code: String,
}

/// The draft in what `pnxr ai new --draft` printed (the last JSON line).
pub fn parse_draft(lines: &[String]) -> Result<Draft, String> {
    #[derive(serde::Deserialize)]
    struct Json {
        summary: String,
        name: String,
        code: String,
    }
    let line = lines
        .iter()
        .rev()
        .find(|l| l.trim_start().starts_with('{'))
        .ok_or_else(|| "Claude did not give a script".to_owned())?;
    let json: Json = serde_json::from_str(line).map_err(|e| format!("unexpected answer: {e}"))?;
    Ok(Draft { summary: json.summary, name: json.name, code: json.code })
}

/// The `// word: value` lines at the top of `source`.
pub fn parse_header(source: &str) -> Header {
    let mut header = Header::default();
    for line in source.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Some(comment) = line.strip_prefix("//") else { break };
        let comment = comment.trim();
        for (word, slot) in [
            ("title:", &mut header.title),
            ("description:", &mut header.description),
            ("key:", &mut header.key),
        ] {
            if let Some(value) = comment.strip_prefix(word) {
                *slot = value.trim().to_owned();
            }
        }
    }
    header
}

/// `source` with its header lines replaced by `header`; the rest (the code
/// and its comments) is kept.
pub fn with_header(source: &str, header: &Header) -> String {
    let mut lines: Vec<&str> = source.lines().collect();
    // Drop the old header lines wherever the leading comment block has them.
    let mut start = 0;
    while start < lines.len() {
        let line = lines[start].trim();
        let own = ["// title:", "// description:", "// key:"].iter().any(|w| line.starts_with(w));
        if own || line.is_empty() && start == 0 {
            start += 1;
        } else {
            break;
        }
    }
    let rest = lines.split_off(start);
    let mut text = String::new();
    for (word, value) in
        [("title", &header.title), ("description", &header.description), ("key", &header.key)]
    {
        if !value.trim().is_empty() {
            text.push_str(&format!("// {word}: {}\n", value.trim()));
        }
    }
    text.push_str(&rest.join("\n"));
    if source.ends_with('\n') && !text.ends_with('\n') {
        text.push('\n');
    }
    text
}

/// The scripts of `dir` (`.ts`, `.mts`, `.js`, `.mjs`), by title.
pub fn list(dir: &Path) -> Vec<ScriptInfo> {
    let Ok(read) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut scripts: Vec<ScriptInfo> = read
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| path.is_file())
        .filter(|path| {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            [".ts", ".mts", ".js", ".mjs"].iter().any(|ext| name.ends_with(ext))
        })
        .map(|file| {
            let source = std::fs::read_to_string(&file).unwrap_or_default();
            ScriptInfo { header: parse_header(&source), file }
        })
        .collect();
    scripts.sort_by_key(|s| s.title().to_lowercase());
    scripts
}

/// The row of a script in the Scripts window: title, key and description.
pub fn row(script: &ScriptInfo, key: &str) -> String {
    let key = if key.is_empty() { String::new() } else { format!("  [{key}]") };
    let description = if script.header.description.is_empty() {
        String::new()
    } else {
        format!("  {}", script.header.description)
    };
    format!("{}{key}{description}", script.title())
}

/// A new script's file name for `title`: lower case words joined by dashes.
pub fn file_name_for(title: &str) -> String {
    let words: Vec<String> = title
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect();
    let stem = if words.is_empty() { "script".to_owned() } else { words.join("-") };
    format!("{stem}.ts")
}

/// What a script made by hand starts with.
pub fn template(title: &str) -> String {
    format!(
        "// title: {title}\n// description: What this script does.\n\n\
         // Write the steps below. The guide (F1 in the Scripts window) lists what a script can use.\n\
         log(\"Hello from {title}\");\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_header_is_read_from_the_leading_comments() {
        let source =
            "// title: Tidy\n// description: Moves old files.\n// key: Ctrl+Shift+T\n\nlog(1);\n";
        let header = parse_header(source);
        assert_eq!(header.title, "Tidy");
        assert_eq!(header.description, "Moves old files.");
        assert_eq!(header.key, "Ctrl+Shift+T");
        assert_eq!(parse_header("log(1);\n// title: late\n"), Header::default());
    }

    #[test]
    fn rewriting_the_header_keeps_the_code() {
        let source = "// title: Old\n\n// step one\nlog(1);\n";
        let header =
            Header { title: "New".into(), description: "Does it.".into(), key: String::new() };
        let text = with_header(source, &header);
        assert_eq!(text, "// title: New\n// description: Does it.\n\n// step one\nlog(1);\n");
        assert_eq!(parse_header(&text), header);
        assert!(text.contains("log(1);"));
    }

    #[test]
    fn the_draft_is_the_last_json_line() {
        let lines = vec![
            "asking x (try 1 of 3)…".to_owned(),
            r#"{"summary":"S","name":"a.ts","code":"log(1);"}"#.to_owned(),
        ];
        let draft = parse_draft(&lines).unwrap();
        assert_eq!((draft.name.as_str(), draft.code.as_str()), ("a.ts", "log(1);"));
        assert!(parse_draft(&lines[..1]).is_err());
    }

    #[test]
    fn file_names_come_from_titles() {
        assert_eq!(file_name_for("Tidy the  Downloads!"), "tidy-the-downloads.ts");
        assert_eq!(file_name_for("???"), "script.ts");
    }

    #[test]
    fn rows_show_the_title_the_key_and_what_it_does() {
        let script = ScriptInfo {
            file: "a.ts".into(),
            header: Header { title: "A".into(), description: "Does a.".into(), key: String::new() },
        };
        assert_eq!(row(&script, "F6"), "A  [F6]  Does a.");
        let bare = ScriptInfo { file: "b.ts".into(), header: Header::default() };
        assert_eq!(row(&bare, ""), "b.ts");
    }
}
