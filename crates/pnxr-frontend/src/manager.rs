//! The manager list (SC-295): one list with a filter, per-row actions and a
//! footer that follows the focused row. Saved items (the saved masks of the
//! mask form) use it first; Scripts and Plugins will.

use crate::hints;

/// A row of a manager list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManagerRow {
    /// What the row is called.
    pub name: String,
    /// What it holds (a mask, a description).
    pub detail: String,
    /// A ready-made row: it can be used, not renamed or removed.
    pub fixed: bool,
}

impl ManagerRow {
    /// The text of the row: the name in a column, then the detail.
    pub fn text(&self, name_width: usize) -> String {
        format!("{:<name_width$}  {}", self.name, self.detail)
    }
}

/// The rows whose name or detail contain `query`, whatever the case, as
/// indexes into `rows`.
pub fn filter(rows: &[ManagerRow], query: &str) -> Vec<usize> {
    let needle = query.to_lowercase();
    (0..rows.len())
        .filter(|&i| {
            needle.is_empty()
                || rows[i].name.to_lowercase().contains(&needle)
                || rows[i].detail.to_lowercase().contains(&needle)
        })
        .collect()
}

/// The lines of the shown rows, the names lined up.
pub fn lines(rows: &[ManagerRow], shown: &[usize]) -> Vec<String> {
    let width = shown.iter().map(|&i| rows[i].name.chars().count()).max().unwrap_or(0);
    shown.iter().map(|&i| rows[i].text(width)).collect()
}

/// The footer for the focused row: what Enter does, the keys of the list,
/// and the row keys only where the row has them. A filter being typed leads.
pub fn footer(verb: &str, list_keys: &[&str], row: Option<&ManagerRow>, query: &str) -> String {
    let mut keys: Vec<&str> = list_keys.to_vec();
    if row.is_some_and(|r| !r.fixed) {
        keys.extend(["F2: rename", "Delete: remove"]);
    }
    keys.push(if query.is_empty() { "Type: filter" } else { "Backspace: erase" });
    let row = hints::manager(verb, &keys);
    if query.is_empty() { row } else { hints::status(&format!("Filter: {query}_"), &row) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows() -> Vec<ManagerRow> {
        vec![
            ManagerRow { name: "Images".into(), detail: "*.jpg;*.png".into(), fixed: true },
            ManagerRow { name: "My photos".into(), detail: "IMG_*".into(), fixed: false },
        ]
    }

    #[test]
    fn the_filter_matches_name_and_detail_in_any_case() {
        let rows = rows();
        assert_eq!(filter(&rows, ""), [0, 1]);
        assert_eq!(filter(&rows, "photo"), [1]);
        assert_eq!(filter(&rows, "PNG"), [0]);
        assert!(filter(&rows, "zzz").is_empty());
    }

    #[test]
    fn the_footer_follows_the_focused_row() {
        let rows = rows();
        let ready = footer("load", &["Ctrl+S: save current"], Some(&rows[0]), "");
        assert!(!ready.contains("F2") && !ready.contains("Delete"), "{ready}");
        let mine = footer("load", &["Ctrl+S: save current"], Some(&rows[1]), "");
        assert!(mine.contains("F2: rename    Delete: remove"), "{mine}");
        let typing = footer("load", &[], Some(&rows[1]), "ph");
        assert!(typing.starts_with("Filter: ph_    Enter: load"), "{typing}");
        for row in [ready, mine, typing] {
            hints::check(&row).unwrap();
        }
    }

    #[test]
    fn lines_line_up_the_names() {
        let rows = rows();
        assert_eq!(
            lines(&rows, &[0, 1]),
            ["Images     *.jpg;*.png".to_owned(), "My photos  IMG_*".to_owned()]
        );
    }
}
