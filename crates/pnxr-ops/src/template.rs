//! The readable multi-rename template (SC-257): the whole new name in one
//! line, with named placeholders in braces.
//!
//! | Placeholder        | Meaning                                         |
//! |--------------------|-------------------------------------------------|
//! | `{name}`           | the name without its extension                  |
//! | `{ext}`            | the extension, without the dot                  |
//! | `{counter}`        | the counter; `{counter:3}` pads it to 3 digits  |
//! | `{date}`           | the date of the file, `2026-12-01`              |
//! | `{parent}`         | the name of the folder                          |
//! | `{{` and `}}`      | a literal `{` and `}`                           |
//!
//! After the word, any number of changes, applied in order:
//! `lower`, `upper`, `title`, `replace A with B` (literal text),
//! `remove A`, and `regex "A" with "B"` (a regular expression, `$1`
//! groups). Text with spaces goes in quotes, or write `space`:
//! `{name replace space with _}`. A dot just before an empty `{ext}` is
//! dropped, so `{name}.{ext}` never leaves a trailing dot.

use regex::Regex;

/// Why a template cannot be used.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct TemplateError(pub String);

fn error<T>(text: impl Into<String>) -> Result<T, TemplateError> {
    Err(TemplateError(text.into()))
}

/// What a placeholder starts from.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Source {
    Name,
    Ext,
    Counter(usize),
    Date,
    Parent,
}

/// One change applied to the text of a placeholder.
#[derive(Debug, Clone)]
enum Change {
    Lower,
    Upper,
    Title,
    Replace(String, String),
    Regex(Regex, String),
}

#[derive(Debug, Clone)]
enum Part {
    Text(String),
    Field(Source, Vec<Change>),
}

/// A parsed template.
#[derive(Debug, Clone)]
pub struct NameTemplate {
    parts: Vec<Part>,
}

/// What a name is made from.
#[derive(Debug, Clone, Copy)]
pub struct Item<'a> {
    /// The full name, with its extension.
    pub name: &'a str,
    /// The name of the folder it is in.
    pub parent: &'a str,
    /// Its date as `YYYY-MM-DD` (empty when unknown).
    pub date: &'a str,
    /// A folder has no extension.
    pub is_dir: bool,
}

/// The counter of a rename: the first value and the step.
#[derive(Debug, Clone, Copy)]
pub struct Counter {
    /// Value of the first item.
    pub start: u64,
    /// Added for each next item.
    pub step: u64,
}

impl Default for Counter {
    fn default() -> Self {
        Counter { start: 1, step: 1 }
    }
}

/// The words of a template that start a placeholder, with what they mean
/// (for the insert list and the help).
pub const SOURCES: &[(&str, &str)] = &[
    ("name", "original name"),
    ("ext", "extension"),
    ("counter", "counter, e.g. counter:3"),
    ("date", "file date"),
    ("parent", "folder name"),
];

/// The changes, with what they mean and the text that is inserted.
pub const CHANGES: &[(&str, &str)] = &[
    ("lower", "lower case"),
    ("upper", "UPPER CASE"),
    ("title", "Title Case"),
    ("replace", "replace text..."),
    ("remove", "remove text..."),
    ("regex", "regular expression (advanced)"),
];

impl NameTemplate {
    /// Reads a template.
    pub fn parse(text: &str) -> Result<Self, TemplateError> {
        let mut parts = Vec::new();
        let mut literal = String::new();
        let chars: Vec<char> = text.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            match chars[i] {
                '{' if chars.get(i + 1) == Some(&'{') => {
                    literal.push('{');
                    i += 2;
                }
                '}' if chars.get(i + 1) == Some(&'}') => {
                    literal.push('}');
                    i += 2;
                }
                '}' => return error("A } without its {"),
                '{' => {
                    let mut end = i + 1;
                    let mut quoted = false;
                    while end < chars.len() && (quoted || chars[end] != '}') {
                        if chars[end] == '"' {
                            quoted = !quoted;
                        }
                        end += 1;
                    }
                    if end >= chars.len() {
                        return error("A { without its }");
                    }
                    if !literal.is_empty() {
                        parts.push(Part::Text(std::mem::take(&mut literal)));
                    }
                    let inner: String = chars[i + 1..end].iter().collect();
                    parts.push(parse_field(&inner)?);
                    i = end + 1;
                }
                c => {
                    literal.push(c);
                    i += 1;
                }
            }
        }
        if !literal.is_empty() {
            parts.push(Part::Text(literal));
        }
        Ok(NameTemplate { parts })
    }

    /// The new name of `item`, the `index`-th (from 0) of the rename.
    pub fn render(&self, item: &Item, index: u64, counter: Counter) -> String {
        let (stem, ext) = split_name(item.name, item.is_dir);
        let mut out = String::new();
        for part in &self.parts {
            match part {
                Part::Text(text) => out.push_str(text),
                Part::Field(source, changes) => {
                    let mut value = match source {
                        Source::Name => stem.to_owned(),
                        Source::Ext => ext.to_owned(),
                        Source::Counter(width) => {
                            let n = counter.start + index * counter.step;
                            format!("{n:0width$}")
                        }
                        Source::Date => item.date.to_owned(),
                        Source::Parent => item.parent.to_owned(),
                    };
                    for change in changes {
                        value = apply(change, &value);
                    }
                    if value.is_empty() && *source == Source::Ext && out.ends_with('.') {
                        out.pop();
                    }
                    out.push_str(&value);
                }
            }
        }
        out
    }
}

/// `(name, extension)` of a file name; folders and dot files have none.
pub fn split_name(name: &str, is_dir: bool) -> (&str, &str) {
    if is_dir {
        return (name, "");
    }
    match name.rfind('.') {
        Some(0) | None => (name, ""),
        Some(at) => (&name[..at], &name[at + 1..]),
    }
}

fn apply(change: &Change, value: &str) -> String {
    match change {
        Change::Lower => value.to_lowercase(),
        Change::Upper => value.to_uppercase(),
        Change::Title => {
            let mut out = String::with_capacity(value.len());
            let mut start = true;
            for c in value.chars() {
                if start {
                    out.extend(c.to_uppercase());
                } else {
                    out.extend(c.to_lowercase());
                }
                start = !c.is_alphanumeric();
            }
            out
        }
        Change::Replace(find, with) => value.replace(find.as_str(), with),
        Change::Regex(regex, with) => regex.replace_all(value, with.as_str()).into_owned(),
    }
}

/// The words of a placeholder: plain words, or text in quotes.
fn words(inner: &str) -> Result<Vec<String>, TemplateError> {
    let mut out = Vec::new();
    let mut chars = inner.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
        } else if c == '"' {
            chars.next();
            let mut word = String::new();
            loop {
                match chars.next() {
                    Some('"') => break,
                    Some(c) => word.push(c),
                    None => return error("A quote is not closed"),
                }
            }
            // A quoted word is text, never a keyword: mark it.
            out.push(format!("\"{word}"));
        } else {
            let mut word = String::new();
            while let Some(&c) = chars.peek() {
                if c.is_whitespace() {
                    break;
                }
                word.push(c);
                chars.next();
            }
            out.push(word);
        }
    }
    Ok(out)
}

/// Text from a word: `space` is a space, a quoted word is itself.
fn text_of(word: &str) -> String {
    match word.strip_prefix('"') {
        Some(quoted) => quoted.to_owned(),
        None if word == "space" => " ".to_owned(),
        None => word.to_owned(),
    }
}

fn is_keyword(word: &str) -> bool {
    !word.starts_with('"') && (word == "with" || CHANGES.iter().any(|(w, _)| *w == word))
}

fn parse_field(inner: &str) -> Result<Part, TemplateError> {
    let words = words(inner)?;
    let Some(first) = words.first() else { return error("An empty {}") };
    let (word, width) = match first.split_once(':') {
        Some((word, width)) => (word, Some(width)),
        None => (first.as_str(), None),
    };
    let source = match word {
        "name" => Source::Name,
        "ext" => Source::Ext,
        "date" => Source::Date,
        "parent" => Source::Parent,
        "counter" => {
            let width = match width {
                None => 1,
                Some(w) => match w.parse::<usize>() {
                    Ok(n) if n <= 20 => n,
                    _ => {
                        return error(format!(
                            "counter:{w} needs a number of digits, e.g. counter:3"
                        ));
                    }
                },
            };
            Source::Counter(width)
        }
        other => {
            let names: Vec<&str> = SOURCES.iter().map(|(n, _)| *n).collect();
            return error(format!("Unknown {{{other}}}: use {}", names.join(", ")));
        }
    };
    if width.is_some() && !matches!(source, Source::Counter(_)) {
        return error(format!("{{{word}}} has no :number"));
    }
    let mut changes = Vec::new();
    let mut i = 1;
    let need = |i: usize, what: &str| -> Result<String, TemplateError> {
        match words.get(i) {
            Some(w) if !is_keyword(w) => Ok(text_of(w)),
            _ => error(format!("{what} is missing")),
        }
    };
    while i < words.len() {
        let w = words[i].as_str();
        if words[i].starts_with('"') {
            return error(format!("Unexpected text \"{}\"", &words[i][1..]));
        }
        match w {
            "lower" => changes.push(Change::Lower),
            "upper" => changes.push(Change::Upper),
            "title" => changes.push(Change::Title),
            "remove" => {
                changes.push(Change::Replace(need(i + 1, "The text after remove")?, String::new()));
                i += 1;
            }
            "replace" | "regex" => {
                let find = need(i + 1, &format!("The text after {w}"))?;
                if words.get(i + 2).map(String::as_str) != Some("with") {
                    return error(format!("{w} {find} needs: with ..."));
                }
                // The new text may be empty only as "".
                let with = match words.get(i + 3) {
                    Some(word) if !is_keyword(word) => text_of(word),
                    _ => return error(format!("The text after {w} {find} with is missing")),
                };
                if find.is_empty() {
                    return error(format!("Nothing to find after {w}"));
                }
                if w == "replace" {
                    changes.push(Change::Replace(find, with));
                } else {
                    match Regex::new(&find) {
                        Ok(regex) => changes.push(Change::Regex(regex, with)),
                        Err(e) => return error(format!("Bad regular expression: {e}")),
                    }
                }
                i += 3;
            }
            other => {
                return error(format!(
                    "Unknown change {other}: use lower, upper, title, replace, remove or regex"
                ));
            }
        }
        i += 1;
    }
    Ok(Part::Field(source, changes))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(template: &str, name: &str) -> String {
        let t = NameTemplate::parse(template).unwrap();
        t.render(
            &Item { name, parent: "Trip", date: "2026-12-01", is_dir: false },
            0,
            Counter::default(),
        )
    }

    #[test]
    fn placeholders_give_the_parts_of_the_name() {
        assert_eq!(run("{name}.{ext}", "IMG_1.JPG"), "IMG_1.JPG");
        assert_eq!(run("{parent}-{name}.{ext lower}", "IMG_1.JPG"), "Trip-IMG_1.jpg");
        assert_eq!(run("{date}-{name}", "a.txt"), "2026-12-01-a");
        assert_eq!(run("{{{name}}}", "a.txt"), "{a}");
    }

    #[test]
    fn a_dot_before_an_empty_extension_goes() {
        assert_eq!(run("{name}.{ext}", "README"), "README");
        assert_eq!(run("{name}.{ext}", ".bashrc"), ".bashrc");
    }

    #[test]
    fn the_counter_counts_and_pads() {
        let t = NameTemplate::parse("photo-{counter:3}").unwrap();
        let item = Item { name: "x", parent: "", date: "", is_dir: false };
        let c = Counter { start: 10, step: 5 };
        assert_eq!(t.render(&item, 0, c), "photo-010");
        assert_eq!(t.render(&item, 2, c), "photo-020");
        assert_eq!(run("{counter}", "x"), "1");
    }

    #[test]
    fn changes_follow_in_order() {
        assert_eq!(run("{name replace IMG_ with photo-}.{ext}", "IMG_0001.JPG"), "photo-0001.JPG");
        assert_eq!(run("{name replace space with _}", "my file.txt"), "my_file");
        assert_eq!(run("{name remove IMG_}", "IMG_7.jpg"), "7");
        assert_eq!(
            run("{name replace IMG_ with photo- replace _ with -}", "IMG_a_b.x"),
            "photo-a-b"
        );
        assert_eq!(run("{name replace \"my photo\" with \"pic\"}", "my photo.jpg"), "pic");
        assert_eq!(run("{name title}", "my FILE"), "My File");
        assert_eq!(run("{name upper}", "abc.d"), "ABC");
        assert_eq!(run("{name regex \"[0-9]+\" with \"#\"}", "a12b3.x"), "a#b#");
        assert_eq!(run("{name replace x with \"\"}", "axb.c"), "ab");
    }

    #[test]
    fn mistakes_say_what_is_wrong() {
        for bad in [
            "{nam}",
            "{name",
            "name}",
            "{}",
            "{name:3}",
            "{counter:x}",
            "{name bogus}",
            "{name replace a}",
            "{name replace a with}",
            "{name regex \"(\" with x}",
            "{name remove}",
            "{name \"x\"}",
        ] {
            assert!(NameTemplate::parse(bad).is_err(), "{bad}");
        }
        assert!(NameTemplate::parse("{nam}").unwrap_err().0.contains("name, ext"));
    }

    #[test]
    fn folders_have_no_extension() {
        let t = NameTemplate::parse("{name}.{ext}").unwrap();
        let item = Item { name: "v1.2", parent: "", date: "", is_dir: true };
        assert_eq!(t.render(&item, 0, Counter::default()), "v1.2");
    }
}
