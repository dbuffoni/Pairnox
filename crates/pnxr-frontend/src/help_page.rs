//! One look for every help window.
//!
//! The help texts are written as plain lines, in the same habit everywhere:
//! sentences, then a blank line, then keys with what they do
//!
//! ```text
//!   Ctrl+S  save        Ctrl+A  change it with the AI
//!   Metadata  title and description, category,
//!             the file name
//! ```
//!
//! and a sentence or two at the end. This module reads that habit into blocks
//! (paragraph, key table, rule) and both interfaces draw the same blocks: the
//! window with key caps in two aligned columns and a readable width, the
//! terminal with the keys in brackets in one column. A new help text needs
//! nothing but the usual lines.

use serde::Serialize;

/// The widest a line of help is drawn, in characters, whatever the window.
pub const READABLE_WIDTH: usize = 78;

/// One piece of a help page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum HelpBlock {
    /// A paragraph: lines that belong together, to be wrapped to the room.
    Text {
        /// The words of the paragraph.
        text: String,
    },
    /// Keys and what they do, in two columns.
    Keys {
        /// `[keys, description]` rows.
        rows: Vec<[String; 2]>,
    },
    /// A thin line between parts.
    Rule,
    /// A blank line in the text: a little room between parts.
    Gap,
}

/// Reads help `lines` into blocks.
pub fn parse(lines: &[String]) -> Vec<HelpBlock> {
    let mut blocks: Vec<HelpBlock> = Vec::new();
    // Where the descriptions start in the key table being read.
    let mut desc_col = 0usize;
    // The last block can take more lines: nothing (a blank line came) or what
    // it is.
    let mut open = false;
    for line in lines {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            open = false;
            if !blocks.is_empty() && blocks.last() != Some(&HelpBlock::Gap) {
                blocks.push(HelpBlock::Gap);
            }
            continue;
        }
        if trimmed.chars().all(|c| c == '─' || c == '-') && trimmed.chars().count() >= 3 {
            blocks.push(HelpBlock::Rule);
            open = false;
            continue;
        }
        let indent = line.chars().take_while(|c| *c == ' ').count();
        // The rest of the description above, written further in.
        if open
            && indent >= desc_col
            && desc_col > 0
            && let Some(HelpBlock::Keys { rows }) = blocks.last_mut()
            && let Some(row) = rows.last_mut()
        {
            row[1].push(' ');
            row[1].push_str(trimmed);
            continue;
        }
        if indent >= 2
            && let Some(pairs) = key_pairs(trimmed)
        {
            let first = indent
                + trimmed.find("  ").map_or(0, |at| {
                    // Where the description starts: past the key and its gap.
                    let rest = &trimmed[at..];
                    at + (rest.len() - rest.trim_start().len())
                });
            if !(open && matches!(blocks.last(), Some(HelpBlock::Keys { .. }))) {
                blocks.push(HelpBlock::Keys { rows: Vec::new() });
                desc_col = first;
            }
            if let Some(HelpBlock::Keys { rows }) = blocks.last_mut() {
                rows.extend(pairs);
            }
            open = true;
            continue;
        }
        // A sentence goes on from the line before unless that one ended it.
        if open
            && let Some(HelpBlock::Text { text }) = blocks.last_mut()
            && !text.ends_with(['.', ':', ';', '!', '?', ')'])
        {
            text.push(' ');
            text.push_str(trimmed);
            continue;
        }
        blocks.push(HelpBlock::Text { text: trimmed.to_owned() });
        open = true;
    }
    while blocks.last() == Some(&HelpBlock::Gap) {
        blocks.pop();
    }
    blocks
}

/// `key  what it does` (or several such pairs on a line, split at gaps of
/// two spaces or more); `None` when the line is a sentence.
fn key_pairs(trimmed: &str) -> Option<Vec<[String; 2]>> {
    let parts = split_gaps(trimmed);
    match parts.len() {
        0 | 1 => None,
        n if n % 2 == 0 && parts.iter().step_by(2).all(|k| key_like(k)) => {
            Some(parts.chunks(2).map(|p| [p[0].clone(), p[1].clone()]).collect())
        }
        // `Name   *.rs;*.toml  wildcards`: a key and a description with a gap.
        _ if key_like(&parts[0]) => Some(vec![[parts[0].clone(), parts[1..].join("  ")]]),
        _ => None,
    }
}

/// The text between gaps of two spaces or more.
fn split_gaps(text: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut part = String::new();
    let mut spaces = 0;
    for c in text.chars() {
        if c == ' ' {
            spaces += 1;
            continue;
        }
        if spaces >= 2 && !part.is_empty() {
            parts.push(std::mem::take(&mut part));
        } else if spaces > 0 {
            part.push(' ');
        }
        spaces = 0;
        part.push(c);
    }
    if !part.is_empty() {
        parts.push(part);
    }
    parts
}

/// Short enough to be a key or the name of a field.
fn key_like(text: &str) -> bool {
    text.chars().count() <= 24 && text.split(' ').count() <= 3
}

/// Whether `text` names keys (`Ctrl+S`, `Up, Down`, `F4`) and not a field or
/// a thing (`Name`, `Pictures`).
pub fn is_key(text: &str) -> bool {
    const NAMES: [&str; 21] = [
        "Esc",
        "Enter",
        "Tab",
        "Space",
        "Delete",
        "Del",
        "Home",
        "End",
        "Up",
        "Down",
        "Left",
        "Right",
        "PgUp",
        "PgDn",
        "Ctrl",
        "Shift",
        "Alt",
        "Backspace",
        "Insert",
        "Click",
        "Wheel",
    ];
    let mut any = false;
    for part in text.split(['+', ',', '/']).map(str::trim) {
        let function_key = part.strip_prefix('F').is_some_and(|n| {
            !n.is_empty() && n.len() <= 2 && n.bytes().all(|b| b.is_ascii_digit())
        });
        if !(NAMES.contains(&part) || function_key || part.chars().count() == 1) {
            return false;
        }
        any = true;
    }
    any
}

/// The page as plain lines of at most `width` characters, for the terminal.
pub fn render_text(lines: &[String], width: usize) -> Vec<String> {
    let width = width.clamp(20, READABLE_WIDTH);
    let mut out: Vec<String> = Vec::new();
    for block in parse(lines) {
        match block {
            HelpBlock::Gap => out.push(String::new()),
            HelpBlock::Text { text } => out.extend(wrap(&text, width)),
            HelpBlock::Rule => out.push("─".repeat(width.min(24))),
            HelpBlock::Keys { rows } => {
                // Keys in brackets; the name of a field stays as it is.
                let caps: Vec<String> = rows
                    .iter()
                    .map(|r| if is_key(&r[0]) { format!("[{}]", r[0]) } else { r[0].clone() })
                    .collect();
                let key_width =
                    caps.iter().map(|c| c.chars().count()).max().unwrap_or(0).min(width / 3);
                for (cap, row) in caps.iter().zip(&rows) {
                    let room = width.saturating_sub(key_width + 3).max(10);
                    let described = wrap(&row[1], room);
                    for (i, text) in described.iter().enumerate() {
                        let left = if i == 0 { cap.as_str() } else { "" };
                        out.push(format!("  {left:<key_width$} {text}"));
                    }
                    if described.is_empty() {
                        out.push(format!("  {cap}"));
                    }
                }
            }
        }
    }
    out
}

/// `text` in lines of at most `width` characters, cut at spaces.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > width {
            lines.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(text: &[&str]) -> Vec<String> {
        text.iter().map(|l| (*l).to_owned()).collect()
    }

    #[test]
    fn sentences_join_until_one_is_ended() {
        let blocks = parse(&v(&[
            "A script is an automation on your files,",
            "written in Rhai.",
            "It cannot open windows.",
        ]));
        assert_eq!(
            blocks,
            [
                HelpBlock::Text {
                    text: "A script is an automation on your files, written in Rhai.".into()
                },
                HelpBlock::Text { text: "It cannot open windows.".into() },
            ],
            "no blank line between them: no gap"
        );
    }

    #[test]
    fn keys_continue_on_the_next_lines_and_may_share_a_line() {
        let blocks = parse(&v(&[
            "Intro.",
            "",
            "  Code            the script",
            "  Metadata        title and description,",
            "                  the file name",
            "",
            "  Ctrl+S  save        Ctrl+A  change it with the AI",
            "Nothing is written before Save.",
        ]));
        assert_eq!(blocks.len(), 6);
        assert_eq!(blocks[1], HelpBlock::Gap);
        assert_eq!(
            blocks[2],
            HelpBlock::Keys {
                rows: vec![
                    ["Code".into(), "the script".into()],
                    ["Metadata".into(), "title and description, the file name".into()],
                ]
            }
        );
        assert_eq!(blocks[3], HelpBlock::Gap);
        assert_eq!(
            blocks[4],
            HelpBlock::Keys {
                rows: vec![
                    ["Ctrl+S".into(), "save".into()],
                    ["Ctrl+A".into(), "change it with the AI".into()],
                ]
            }
        );
        assert_eq!(blocks[5], HelpBlock::Text { text: "Nothing is written before Save.".into() });
    }

    #[test]
    fn a_description_with_a_gap_stays_whole() {
        let blocks = parse(&v(&["  Name         *.rs;*.toml  wildcards, ; or ,"]));
        assert_eq!(
            blocks,
            [HelpBlock::Keys {
                rows: vec![["Name".into(), "*.rs;*.toml  wildcards, ; or ,".into()]]
            }]
        );
    }

    #[test]
    fn the_terminal_page_is_aligned_and_never_wider_than_asked() {
        let text = render_text(
            &v(&[
                "Scripts are automations.",
                "",
                "  Enter   run on the active panel",
                "  Ctrl+N  new, from a template, with a long explanation that has to wrap somewhere",
            ]),
            40,
        );
        assert!(text.iter().all(|l| l.chars().count() <= 40), "{text:#?}");
        assert_eq!(text[0], "Scripts are automations.");
        assert_eq!(text[2], "  [Enter]  run on the active panel");
        assert!(text[3].starts_with("  [Ctrl+N] new, from"), "{text:#?}");
    }

    #[test]
    fn keys_are_told_from_names() {
        for key in ["Ctrl+S", "F4", "Up, Down", "Esc, q, F3", "PgUp/PgDn", "x"] {
            assert!(is_key(key), "{key}");
        }
        for name in ["Name", "Pictures", "+ and -", "Size, Age", ""] {
            assert!(!is_key(name), "{name}");
        }
    }
}
