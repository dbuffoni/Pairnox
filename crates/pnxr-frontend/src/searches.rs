//! The Search form: what it holds, the conditions it makes, and the
//! searches kept by name.

use std::time::SystemTime;

use pnxr_config::SavedSearch;
use pnxr_index::{ContentQuery, Mask, SearchCriteria};
use pnxr_panel::format::{parse_age, parse_size};

/// What the Search form holds: the texts as typed and the boxes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchSpec {
    /// The name mask.
    pub name: String,
    /// The Regex box beside the name.
    pub name_regex: bool,
    /// The text to find in the files.
    pub content: String,
    /// The Regex box beside the text.
    pub content_regex: bool,
    /// Smallest size (`10k`, also `>10k`).
    pub size_from: String,
    /// Largest size (`1M`, also `<1M`).
    pub size_to: String,
    /// Changed less than this long ago (`7d`, also `newer:7d`).
    pub newer: String,
    /// Changed more than this long ago (`2w`, also `older:2w`).
    pub older: String,
    /// Look in the folders below too.
    pub subfolders: bool,
    /// Letters must match in case.
    pub case: bool,
    /// Look inside archive files too.
    pub archives: bool,
}

impl Default for SearchSpec {
    fn default() -> Self {
        SearchSpec {
            name: "*".to_owned(),
            name_regex: false,
            content: String::new(),
            content_regex: false,
            size_from: String::new(),
            size_to: String::new(),
            newer: String::new(),
            older: String::new(),
            subfolders: true,
            case: false,
            archives: false,
        }
    }
}

/// The last line of an error that spreads over several (the regex crate's).
fn last_line(error: &impl std::fmt::Display) -> String {
    let text = error.to_string();
    let line = text.lines().last().unwrap_or_default();
    line.strip_prefix("error: ").unwrap_or(line).to_owned()
}

/// A field and what is wrong with it.
pub type FieldError = (&'static str, String);

impl SearchSpec {
    /// The conditions the form stands for, or the field that is wrong.
    pub fn criteria(&self, now: SystemTime) -> Result<SearchCriteria, FieldError> {
        let name = if self.name.trim().is_empty() { "*" } else { self.name.as_str() };
        let name = Mask::parse_with(&crate::masks::source(name, self.name_regex), self.case)
            .map_err(|e| ("name", e.reason))?;
        let content =
            if self.content.is_empty() {
                None
            } else {
                let query = match self.content.strip_prefix("re:") {
                    Some(pattern) => ContentQuery::regex(pattern, self.case),
                    None if self.content_regex => ContentQuery::regex(&self.content, self.case),
                    None => Ok(ContentQuery::text(&self.content, self.case)),
                };
                Some(query.map_err(|e| {
                    ("content", format!("Not a regular expression: {}", last_line(&e)))
                })?)
            };
        let size = |id, text: &str, mark: char| -> Result<Option<u64>, FieldError> {
            let text = text.trim().trim_start_matches(mark);
            if text.is_empty() {
                return Ok(None);
            }
            parse_size(text)
                .map(Some)
                .ok_or((id, format!("Not a size: {text} (use 10k, 2.5M, 1G)")))
        };
        let age = |id, text: &str, word: &str| -> Result<Option<SystemTime>, FieldError> {
            let text = text.trim();
            let text = text.strip_prefix(word).unwrap_or(text);
            if text.is_empty() {
                return Ok(None);
            }
            parse_age(text).map(|ago| Some(now - ago)).map_err(|e| (id, e))
        };
        Ok(SearchCriteria {
            name,
            content,
            min_size: size("size_from", &self.size_from, '>')?,
            max_size: size("size_to", &self.size_to, '<')?,
            modified_after: age("newer", &self.newer, "newer:")?,
            modified_before: age("older", &self.older, "older:")?,
            max_depth: (!self.subfolders).then_some(1),
            archives: self.archives,
            ..SearchCriteria::default()
        })
    }

    /// The search as it is kept: the texts as the parser reads them.
    pub fn saved(&self, name: &str) -> SavedSearch {
        let mut words = Vec::new();
        let mut word = |prefix: &str, text: &str| {
            let text = text.trim();
            if !text.is_empty() {
                words.push(format!("{prefix}{text}"));
            }
        };
        word(">", self.size_from.trim().trim_start_matches('>'));
        word("<", self.size_to.trim().trim_start_matches('<'));
        word("newer:", self.newer.trim().trim_start_matches("newer:"));
        word("older:", self.older.trim().trim_start_matches("older:"));
        if self.archives {
            words.push("archives".to_owned());
        }
        let regex = |text: &str, on: bool| {
            if on && !text.is_empty() && !text.starts_with("re:") {
                format!("re:{text}")
            } else {
                text.to_owned()
            }
        };
        SavedSearch {
            name: name.to_owned(),
            mask: regex(&self.name, self.name_regex),
            content: regex(&self.content, self.content_regex),
            filters: words.join(" "),
            case: self.case,
            subfolders: self.subfolders,
        }
    }

    /// The form's content for a kept search (the older ones too).
    pub fn from_saved(search: &SavedSearch) -> Self {
        let regex = |text: &str| match text.strip_prefix("re:") {
            Some(pattern) => (pattern.to_owned(), true),
            None => (text.to_owned(), false),
        };
        let (name, name_regex) = regex(&search.mask);
        let (content, content_regex) = regex(&search.content);
        let mut spec = SearchSpec {
            name: if name.is_empty() { "*".to_owned() } else { name },
            name_regex,
            content,
            content_regex,
            case: search.case,
            subfolders: search.subfolders,
            ..SearchSpec::default()
        };
        for word in search.filters.split_whitespace() {
            if let Some(size) = word.strip_prefix('>') {
                spec.size_from = size.to_owned();
            } else if let Some(size) = word.strip_prefix('<') {
                spec.size_to = size.to_owned();
            } else if let Some(age) = word.strip_prefix("newer:") {
                spec.newer = age.to_owned();
            } else if let Some(age) = word.strip_prefix("older:") {
                spec.older = age.to_owned();
            } else if word == "archives" {
                spec.archives = true;
            }
        }
        spec
    }
}

/// What a kept search says in the list: its conditions.
pub fn describe(search: &SavedSearch) -> String {
    let mut parts = vec![if search.mask.is_empty() { "*".to_owned() } else { search.mask.clone() }];
    if !search.content.is_empty() {
        parts.push(format!("containing \"{}\"", search.content));
    }
    if !search.filters.is_empty() {
        parts.push(search.filters.clone());
    }
    if !search.subfolders {
        parts.push("this folder only".to_owned());
    }
    if search.case {
        parts.push("case".to_owned());
    }
    parts.join(", ")
}

/// The text of F1 in the Search form.
pub fn help_lines() -> Vec<String> {
    [
        "Finds files below the folder you are in, by name and by what they hold.",
        "",
        "  Name         *.rs;*.toml  wildcards, ; or , between masks, !x leaves x out",
        "  Containing   text to find inside the files (empty: any file)",
        "  Regex        the field is a regular expression (re: in front does the same)",
        "  Size, Age    from and to: 10k, 2.5M, 1G, and 12h, 7d, 2w, 3m, 1y;",
        "               >10k, <1M, newer:7d and older:2w are understood too",
        "  Subfolders   look in the folders below too (on)",
        "  Case         letters must match in case",
        "  Archives     look inside archive files too",
        "",
        "  Enter        search; the results list opens and fills while it runs",
        "  Ctrl+A       ask the AI to fill the form from a description",
        "  Ctrl+O       saved searches: load, Ctrl+S saves, F2 renames, Delete removes",
        "  Ctrl+S       save this search; Space flips a box; Esc cancels",
        "",
        "In the results: Enter goes to the file, F3 views it, the add-all key puts them",
        "all in the basket. Esc stops a search still running; Esc again comes back here.",
    ]
    .iter()
    .map(|l| (*l).to_owned())
    .collect()
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn spec(name: &str) -> SearchSpec {
        SearchSpec { name: name.to_owned(), ..SearchSpec::default() }
    }

    #[test]
    fn size_and_age_fields() {
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(100 * 86_400);
        let c = SearchSpec {
            size_from: "10k".into(),
            size_to: "<1M".into(),
            newer: "7d".into(),
            older: "older:1d".into(),
            ..spec("*.log")
        }
        .criteria(now)
        .unwrap();
        assert_eq!(c.min_size, Some(10_240));
        assert_eq!(c.max_size, Some(1 << 20));
        assert_eq!(c.modified_after, Some(now - Duration::from_secs(7 * 86_400)));
        assert_eq!(c.modified_before, Some(now - Duration::from_secs(86_400)));
        assert!(c.content.is_none() && !c.archives && c.max_depth.is_none());
        let c =
            SearchSpec { subfolders: false, archives: true, ..spec("*") }.criteria(now).unwrap();
        assert!(c.archives && c.max_depth == Some(1));
    }

    #[test]
    fn names_and_contents_can_be_regular_expressions() {
        let now = SystemTime::now();
        let c = SearchSpec { name_regex: true, ..spec(r"^img-\d+\.jpe?g$") }.criteria(now).unwrap();
        assert!(c.name.matches("IMG-12.jpeg") && !c.name.matches("img-x.jpg"));
        // The old prefix still works, with or without the box.
        let c =
            SearchSpec { content: r"re:TODO\(\w+\)".into(), ..spec("*") }.criteria(now).unwrap();
        assert!(c.content.is_some() && c.name.matches("a"));
        let bad = SearchSpec { content: "(".into(), content_regex: true, ..spec("*") };
        let (field, reason) = bad.criteria(now).unwrap_err();
        assert!(field == "content" && reason.contains("regular expression"), "{reason}");
        assert_eq!(
            SearchSpec { name_regex: true, ..spec("[") }.criteria(now).unwrap_err().0,
            "name"
        );
    }

    #[test]
    fn case_changes_what_matches() {
        let now = SystemTime::now();
        assert!(spec("*.TXT").criteria(now).unwrap().name.matches("a.txt"));
        let c = SearchSpec { case: true, ..spec("*.TXT") }.criteria(now).unwrap();
        assert!(!c.name.matches("a.txt") && c.name.matches("a.TXT"));
    }

    #[test]
    fn mistakes_name_the_field() {
        let now = SystemTime::now();
        let field = |s: SearchSpec| s.criteria(now).unwrap_err();
        let (id, reason) = field(SearchSpec { size_from: "lots".into(), ..spec("*") });
        assert!(id == "size_from" && reason.contains("Not a size"), "{reason}");
        assert_eq!(field(SearchSpec { size_to: "x".into(), ..spec("*") }).0, "size_to");
        let (id, reason) = field(SearchSpec { newer: "2q".into(), ..spec("*") });
        assert!(id == "newer" && reason.contains("Not an age"), "{reason}");
        assert_eq!(field(SearchSpec { older: "x".into(), ..spec("*") }).0, "older");
    }

    #[test]
    fn a_search_is_kept_and_read_back() {
        let form = SearchSpec {
            name_regex: true,
            content: "error".into(),
            size_from: "1M".into(),
            newer: "7d".into(),
            subfolders: false,
            case: true,
            archives: true,
            ..spec(r"\.log$")
        };
        let saved = form.saved("big logs");
        assert_eq!(saved.mask, r"re:\.log$");
        assert_eq!(saved.filters, ">1M newer:7d archives");
        assert_eq!(
            describe(&saved),
            "re:\\.log$, containing \"error\", >1M newer:7d archives, this folder only, case"
        );
        assert_eq!(SearchSpec::from_saved(&saved), form);
        // A search saved before the form existed.
        let old = SavedSearch {
            name: "old".into(),
            mask: "*.log".into(),
            content: "re:x+".into(),
            filters: ">1k <1M archives".into(),
            ..SavedSearch::default()
        };
        let spec = SearchSpec::from_saved(&old);
        assert!(spec.content_regex && spec.subfolders && spec.archives);
        assert_eq!((spec.size_from.as_str(), spec.size_to.as_str()), ("1k", "1M"));
    }
}
