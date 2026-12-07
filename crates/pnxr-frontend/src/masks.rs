//! The question behind Select, Unselect and Keep only (`+`, `-`): the
//! patterns it understands, ready-made masks, the live count of what matches
//! and the help text.

use pnxr_index::Mask;
use pnxr_vfs::Entry;

/// The ready-made masks: name, mask.
pub const PRESETS: [(&str, &str); 9] = [
    ("All files", "*"),
    ("Images", "*.jpg;*.jpeg;*.png;*.gif;*.webp;*.bmp;*.svg;*.tif;*.tiff;*.heic"),
    (
        "Documents",
        "*.pdf;*.doc;*.docx;*.odt;*.rtf;*.txt;*.md;*.xls;*.xlsx;*.ods;*.ppt;*.pptx;*.odp",
    ),
    ("Source code", "*.rs;*.c;*.h;*.cpp;*.hpp;*.py;*.js;*.ts;*.go;*.java;*.cs;*.rb;*.sh"),
    ("Archives", "*.zip;*.7z;*.tar;*.gz;*.tgz;*.xz;*.bz2;*.zst;*.rar"),
    ("Music and video", "*.mp3;*.flac;*.ogg;*.wav;*.m4a;*.mp4;*.mkv;*.avi;*.mov;*.webm"),
    ("Hidden files", ".*"),
    ("Backups and temporary files", "*~;*.bak;*.tmp;*.swp"),
    ("Everything but hidden files", "!.*"),
];

/// The lines shown under the field: how many files match, and the first few.
/// Folders are not selected by a mask, so they are not counted.
pub fn preview(entries: &[Entry], text: &str) -> Vec<String> {
    let mask = match Mask::parse(text) {
        Ok(mask) => mask,
        Err(e) => return vec![format!("Not a valid mask: {}", e.reason)],
    };
    let files: Vec<&Entry> = entries.iter().filter(|e| e.name != ".." && !e.is_dir()).collect();
    let matching: Vec<&&Entry> = files.iter().filter(|e| mask.matches(&e.name)).collect();
    let mut lines = vec![format!("{} of {} files match", matching.len(), files.len())];
    lines.extend(matching.iter().take(4).map(|e| format!("  {}", e.name)));
    if matching.len() > 4 {
        lines.push(format!("  … and {} more", matching.len() - 4));
    }
    lines
}

/// What the mask form was last set to, offered again the next time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MaskMemory {
    /// 0 select, 1 unselect, 2 keep only.
    pub action: usize,
    /// The mask as typed.
    pub text: String,
    /// The Regex box.
    pub regex: bool,
    /// The Case box.
    pub case: bool,
    /// The Files box.
    pub files: bool,
    /// The Folders box.
    pub folders: bool,
}

impl Default for MaskMemory {
    fn default() -> Self {
        MaskMemory {
            action: 0,
            text: "*".to_owned(),
            regex: false,
            case: false,
            files: true,
            folders: false,
        }
    }
}

/// What `pnxr ai mask --json` answers: the form, filled.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct AiMask {
    /// One sentence on what it did.
    pub explanation: String,
    /// `Select`, `Unselect` or `Keep only`.
    pub action: String,
    /// The mask.
    pub mask: String,
    /// The Regex box.
    pub regex: bool,
    /// The Case box.
    pub case: bool,
    /// The Files box.
    pub files: bool,
    /// The Folders box.
    pub folders: bool,
}

/// The mask as the parser reads it: with Regex ticked the text is a regular
/// expression (`re:` in front, unless it already says what it is).
pub fn source(text: &str, regex: bool) -> String {
    let trimmed = text.trim_start();
    if regex && !trimmed.starts_with("re:") && !trimmed.starts_with("has:") {
        format!("re:{text}")
    } else {
        text.to_owned()
    }
}

/// How many of the entries the mask looks at match it: `Ok("12 of 340 match")`
/// or the reason the mask is not valid.
pub fn count(entries: &[Entry], memory: &MaskMemory) -> Result<String, String> {
    let mask =
        Mask::parse_with(&source(&memory.text, memory.regex), memory.case).map_err(|e| e.reason)?;
    let seen: Vec<&Entry> = entries
        .iter()
        .filter(|e| e.name != ".." && if e.is_dir() { memory.folders } else { memory.files })
        .collect();
    let matching = seen.iter().filter(|e| mask.matches(&e.name)).count();
    Ok(format!("{matching} of {} match", seen.len()))
}

/// The text of F1 in the question.
pub fn help_lines() -> Vec<String> {
    [
        "Select files by a mask. The files that match are shown while you type.",
        "",
        "  *.jpg              any name ending in .jpg   (case does not matter)",
        "  *.jpg;*.png        several masks, separated by ; or ,",
        "  report?.txt        ? is one character, [ab] one of the characters",
        "  *.log;!old*        ! leaves out what matches: all .log files except old*",
        "  has:report         names that contain the text",
        "  re:^img_\\d+       a regular expression, found anywhere in the name",
        "",
        "The form",
        "  Action             select, unselect or keep only the matches (Left / Right)",
        "  Regex              the mask is a regular expression, without typing re:",
        "  Case               letters must match in case",
        "  Files, Folders     what the mask looks at; the count shows how many match",
        "  Ctrl+O             ready-made masks (images, documents, archives...)",
        "  Enter              does it;  Esc closes",
        "",
        "The last settings are offered again.",
    ]
    .iter()
    .map(|l| (*l).to_owned())
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use pnxr_vfs::EntryKind;

    fn file(name: &str) -> Entry {
        Entry {
            name: name.into(),
            kind: EntryKind::File,
            size: 1,
            modified: None,
            permissions: None,
            uid: None,
            gid: None,
            symlink_target: None,
            link_is_dir: false,
            os_flags: None,
        }
    }

    #[test]
    fn the_count_follows_regex_case_files_and_folders() {
        let mut dir = file("Docs");
        dir.kind = EntryKind::Directory;
        let entries = vec![file("a.TXT"), file("b.txt"), dir];
        let mut memory = MaskMemory { text: "*.txt".into(), ..MaskMemory::default() };
        assert_eq!(count(&entries, &memory).unwrap(), "2 of 2 match");
        memory.case = true;
        assert_eq!(count(&entries, &memory).unwrap(), "1 of 2 match");
        memory.folders = true;
        memory.text = "^d".into();
        memory.regex = true;
        memory.case = false;
        assert_eq!(count(&entries, &memory).unwrap(), "1 of 3 match");
        memory.text = "(".into();
        assert!(count(&entries, &memory).is_err());
    }

    #[test]
    fn the_preview_counts_and_reports_errors() {
        let entries = vec![file("a.txt"), file("b.txt"), file("c.rs")];
        assert_eq!(preview(&entries, "*.txt")[0], "2 of 3 files match");
        assert_eq!(preview(&entries, "has:C")[1], "  c.rs");
        assert!(preview(&entries, "re:(")[0].starts_with("Not a valid mask"));
        for (_, mask) in PRESETS {
            assert!(Mask::parse(mask).is_ok(), "{mask}");
        }
    }
}

/// What `pnxr ai template --json` prints.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct AiTemplate {
    /// One sentence on what it did.
    pub explanation: String,
    /// The rename template.
    pub template: String,
}

/// What `pnxr ai search --json` prints: the Search form, filled.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct AiSearch {
    /// One sentence on what it did.
    pub explanation: String,
    /// The name mask.
    pub name: String,
    /// The Regex box beside the name.
    pub name_regex: bool,
    /// The text to find in the files.
    pub content: String,
    /// The Regex box beside the text.
    pub content_regex: bool,
    /// Smallest size.
    pub size_from: String,
    /// Largest size.
    pub size_to: String,
    /// Changed less than this long ago.
    pub newer: String,
    /// Changed more than this long ago.
    pub older: String,
    /// The Subfolders box.
    pub subfolders: bool,
    /// The Case box.
    pub case: bool,
    /// The Archives box.
    pub archives: bool,
}

impl AiSearch {
    /// What the form holds once the answer is in it.
    pub fn spec(&self) -> crate::searches::SearchSpec {
        crate::searches::SearchSpec {
            name: if self.name.trim().is_empty() { "*".to_owned() } else { self.name.clone() },
            name_regex: self.name_regex,
            content: self.content.clone(),
            content_regex: self.content_regex,
            size_from: self.size_from.clone(),
            size_to: self.size_to.clone(),
            newer: self.newer.clone(),
            older: self.older.clone(),
            subfolders: self.subfolders,
            case: self.case,
            archives: self.archives,
        }
    }
}

/// An answer of the AI helper.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AiAnswer {
    /// For the Select by mask form.
    Mask(AiMask),
    /// For the Multi-rename form.
    Template(AiTemplate),
    /// For the Search form.
    Search(AiSearch),
    /// For the script form.
    Script(AiScript),
}

/// What `pnxr ai new --draft` prints.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct AiScript {
    /// The file name of the script.
    #[serde(default)]
    pub name: String,
    /// The script, header included.
    #[serde(default)]
    pub code: String,
    /// What it does, in a sentence or two.
    #[serde(default)]
    pub summary: String,
    /// Whether it passed the sandbox test.
    #[serde(default)]
    pub passed: bool,
    /// The test's report.
    #[serde(default)]
    pub report: Vec<String>,
    /// Something to look at although it passed.
    #[serde(default)]
    pub warning: Option<String>,
    /// Not a script's job: why.
    #[serde(default)]
    pub unsupported: String,
    /// The closest a script can do.
    #[serde(default)]
    pub alternative: String,
    /// What to do instead.
    #[serde(default)]
    pub hint: String,
    /// Not empty: there is not enough information to write a script, and why.
    #[serde(default)]
    pub error: String,
    /// A closed question to ask before writing the script.
    #[serde(default)]
    pub question: String,
    /// Its answers.
    #[serde(default)]
    pub options: Vec<String>,
}
