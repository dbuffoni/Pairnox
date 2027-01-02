//! Selecting and copying text in the viewer (F3 and the quick view), the
//! same in the window and in the terminal.
//!
//! A selection is an anchor and a cursor, each a `(line, column)` of the
//! decoded text lines (the column counts characters). It survives scrolling
//! and page turns, and goes when another file is loaded or the view changes
//! to hex. Only plain and coloured text can be selected: hex, pictures, PDF
//! pages, models and formatted documents cannot.

use crate::textwin::cells;
use crate::viewer::Viewer;

/// The most text Ctrl+C copies.
pub const COPY_LIMIT: usize = 64 * 1024 * 1024;

/// A selection of the viewer's text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Selection {
    /// Where it began (a click, or where the keyboard started).
    pub anchor: (usize, usize),
    /// The moving end.
    pub cursor: (usize, usize),
}

impl Selection {
    /// The two ends in reading order.
    pub fn ordered(&self) -> ((usize, usize), (usize, usize)) {
        if self.anchor <= self.cursor {
            (self.anchor, self.cursor)
        } else {
            (self.cursor, self.anchor)
        }
    }

    /// Nothing is selected (both ends are the same place).
    pub fn is_empty(&self) -> bool {
        self.anchor == self.cursor
    }
}

/// How the keyboard moves the end of a selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    /// One line up.
    Up,
    /// One line down.
    Down,
    /// One character left.
    Left,
    /// One character right.
    Right,
    /// One page up.
    PageUp,
    /// One page down.
    PageDown,
    /// The start of the line.
    LineStart,
    /// The end of the line.
    LineEnd,
    /// The start of the text.
    FileStart,
    /// The end of the text.
    FileEnd,
}

/// The pieces a line is drawn in when it is wrapped to `width` cells:
/// `(first char, end char)` of each row, breaking after a space when one
/// fits and in the middle of a word otherwise. At least one piece.
pub fn wrap_pieces(line: &str, width: usize) -> Vec<(usize, usize)> {
    let width = width.max(1);
    let chars: Vec<char> = line.chars().collect();
    let mut pieces = Vec::new();
    let mut start = 0;
    while start < chars.len() {
        let mut used = 0;
        let mut end = start;
        let mut last_space = None;
        while end < chars.len() {
            let w = cells(chars[end]).max(1);
            if used + w > width && end > start {
                break;
            }
            used += w;
            if chars[end] == ' ' {
                last_space = Some(end + 1);
            }
            end += 1;
        }
        if end < chars.len()
            && let Some(space) = last_space.filter(|s| *s > start)
        {
            end = space;
        }
        pieces.push((start, end));
        start = end;
    }
    if pieces.is_empty() {
        pieces.push((0, 0));
    }
    pieces
}

fn class_of(c: char) -> u8 {
    if c.is_alphanumeric() || c == '_' {
        0
    } else if c.is_whitespace() {
        1
    } else {
        2
    }
}

impl Viewer {
    /// Whether the text on show can be selected.
    pub fn can_select(&self) -> bool {
        !self.hex
            && self.data.is_some()
            && !self.lines.is_empty()
            && self.image.is_none()
            && self.pdf.is_none()
            && self.model.is_none()
            && self.rich.is_none()
            && self.diff.is_none()
            && self.report.is_none()
    }

    /// The characters of line `line` (0 past the end).
    fn line_len(&self, line: usize) -> usize {
        self.lines.get(line).map_or(0, |l| l.chars().count())
    }

    /// Ends the selection.
    pub fn clear_selection(&mut self) {
        self.selection = None;
    }

    /// Whether something (not just an empty spot) is selected.
    pub fn has_selection(&self) -> bool {
        self.selection.is_some_and(|s| !s.is_empty())
    }

    /// Clips a spot to the text.
    fn clamp_spot(&self, (line, column): (usize, usize)) -> (usize, usize) {
        let line = line.min(self.lines.len().saturating_sub(1));
        (line, column.min(self.line_len(line)))
    }

    /// Ctrl+A: everything.
    pub fn select_all(&mut self) {
        if !self.can_select() {
            return;
        }
        let last = self.lines.len() - 1;
        self.selection = Some(Selection { anchor: (0, 0), cursor: (last, self.line_len(last)) });
    }

    /// A press at a spot: a new selection begins there.
    pub fn select_from(&mut self, spot: (usize, usize)) {
        if !self.can_select() {
            return;
        }
        let spot = self.clamp_spot(spot);
        self.selection = Some(Selection { anchor: spot, cursor: spot });
    }

    /// The pointer moved with the button held: the selection reaches there.
    pub fn select_to(&mut self, spot: (usize, usize)) {
        let spot = self.clamp_spot(spot);
        if let Some(selection) = &mut self.selection {
            selection.cursor = spot;
        }
    }

    /// A double click: the word (or the run of spaces or symbols) at a spot.
    pub fn select_word(&mut self, (line, column): (usize, usize)) {
        if !self.can_select() {
            return;
        }
        let (line, _) = self.clamp_spot((line, 0));
        let chars: Vec<char> = self.lines[line].chars().collect();
        if chars.is_empty() {
            self.selection = Some(Selection { anchor: (line, 0), cursor: (line, 0) });
            return;
        }
        let at = column.min(chars.len() - 1);
        let class = class_of(chars[at]);
        let mut from = at;
        while from > 0 && class_of(chars[from - 1]) == class {
            from -= 1;
        }
        let mut to = at + 1;
        while to < chars.len() && class_of(chars[to]) == class {
            to += 1;
        }
        self.selection = Some(Selection { anchor: (line, from), cursor: (line, to) });
    }

    /// A triple click: the whole line.
    pub fn select_line(&mut self, line: usize) {
        if !self.can_select() {
            return;
        }
        let (line, _) = self.clamp_spot((line, 0));
        let end =
            if line + 1 < self.lines.len() { (line + 1, 0) } else { (line, self.line_len(line)) };
        self.selection = Some(Selection { anchor: (line, 0), cursor: end });
    }

    /// Shift+arrows and friends: moves the end of the selection (a new one
    /// starts at the top of what is on screen) and keeps it in view.
    pub fn extend_selection(&mut self, reach: Reach, page: usize) {
        if !self.can_select() {
            return;
        }
        let page = page.max(1);
        let last = self.lines.len() - 1;
        let start = (self.scroll.min(last), 0);
        let mut selection = self.selection.unwrap_or(Selection { anchor: start, cursor: start });
        let (line, column) = selection.cursor;
        selection.cursor = match reach {
            Reach::Up => {
                (line.saturating_sub(1), column.min(self.line_len(line.saturating_sub(1))))
            }
            Reach::Down => {
                let next = (line + 1).min(last);
                (next, column.min(self.line_len(next)))
            }
            Reach::Left if column > 0 => (line, column - 1),
            Reach::Left if line > 0 => (line - 1, self.line_len(line - 1)),
            Reach::Left => (line, 0),
            Reach::Right if column < self.line_len(line) => (line, column + 1),
            Reach::Right if line < last => (line + 1, 0),
            Reach::Right => (line, column),
            Reach::PageUp => {
                let to = line.saturating_sub(page);
                (to, column.min(self.line_len(to)))
            }
            Reach::PageDown => {
                let to = (line + page).min(last);
                (to, column.min(self.line_len(to)))
            }
            Reach::LineStart => (line, 0),
            Reach::LineEnd => (line, self.line_len(line)),
            Reach::FileStart => (0, 0),
            Reach::FileEnd => (last, self.line_len(last)),
        };
        self.selection = Some(selection);
        // Keep the moving end in view.
        let at = selection.cursor.0;
        if at < self.scroll {
            self.scroll = at;
        } else if at >= self.scroll + page {
            self.scroll = at + 1 - page;
        }
        self.scroll = self.scroll.min(self.row_count().saturating_sub(1));
    }

    /// For each of `count` lines from the scroll position: the characters
    /// `[from, to)` of it that are selected. A line whose end of line is
    /// inside the selection reaches one past its last character.
    pub fn visible_selection(&self, count: usize) -> Vec<Option<[usize; 2]>> {
        let Some(selection) = self.selection.filter(|s| !s.is_empty() && self.can_select()) else {
            return Vec::new();
        };
        let (start, end) = selection.ordered();
        (self.scroll..(self.scroll + count).min(self.lines.len()))
            .map(|line| {
                if line < start.0 || line > end.0 {
                    return None;
                }
                let from = if line == start.0 { start.1 } else { 0 };
                let to = if line == end.0 { end.1 } else { self.line_len(line) + 1 };
                (to > from).then_some([from, to])
            })
            .collect()
    }

    /// The selected text as it is in the file: its line breaks, and its tabs
    /// (the lines on screen have them as spaces).
    pub fn selected_text(&self) -> Option<String> {
        let selection = self.selection.filter(|s| !s.is_empty())?;
        if !self.can_select() {
            return None;
        }
        let (start, end) = selection.ordered();
        let data = self.data.as_ref()?;
        let text = String::from_utf8_lossy(data);
        let mut out = String::new();
        for (line, raw) in text.lines().enumerate().skip(start.0).take(end.0 - start.0 + 1) {
            let from = if line == start.0 { start.1 } else { 0 };
            let to = if line == end.0 { end.1 } else { usize::MAX };
            out.push_str(&raw_slice(raw, self.tab_width.max(1), from, to));
            if line < end.0 {
                out.push('\n');
            }
        }
        Some(out)
    }

    /// Where a press at cell `(dx, dy)` of the text area (`width` cells wide)
    /// lands: the line and the character, with the rows wrapped as drawn
    /// when wrap is on.
    pub fn locate(&self, width: usize, dx: usize, dy: usize) -> Option<(usize, usize)> {
        if self.lines.is_empty() {
            return None;
        }
        let mut row = 0usize;
        let mut line = self.scroll;
        while line < self.lines.len() {
            let text = &self.lines[line];
            let pieces =
                if self.wrap { wrap_pieces(text, width) } else { vec![(0, text.chars().count())] };
            for (from, to) in &pieces {
                if row == dy {
                    let mut used = 0;
                    let mut column = *from;
                    for c in text.chars().skip(*from).take(to - from) {
                        let w = cells(c).max(1);
                        if used + w > dx {
                            break;
                        }
                        used += w;
                        column += 1;
                    }
                    return Some((line, column.min(*to)));
                }
                row += 1;
            }
            line += 1;
        }
        // Below the text: the end of the last line.
        let last = self.lines.len() - 1;
        Some((last, self.line_len(last)))
    }
}

/// The characters of `raw` (a line of the file, tabs as they are) that the
/// display columns `[from, to)` of its tab-expanded form cover. A tab is in
/// when any of its columns are.
fn raw_slice(raw: &str, tab: usize, from: usize, to: usize) -> String {
    let mut out = String::new();
    let mut column = 0usize;
    for c in raw.chars() {
        let width = if c == '\t' { tab - column % tab } else { 1 };
        if column + width > from && column < to {
            out.push(c);
        }
        column += width;
    }
    out
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use pnxr_vfs::VfsPath;

    use super::*;

    fn viewer(text: &str) -> Viewer {
        let mut v = Viewer::new(VfsPath::from_local("/tmp/x.txt").unwrap(), false);
        v.set_data(Arc::new(text.as_bytes().to_vec()), false, 4);
        v
    }

    #[test]
    fn keyboard_selection_spans_lines_and_pages_and_copies_exactly() {
        let text: String = (0..100).map(|n| format!("line {n}\n")).collect();
        let mut v = viewer(&text);
        // Shift+PageDown twice: three lines across a page boundary would start
        // by moving the cursor a page at a time.
        v.extend_selection(Reach::PageDown, 10);
        assert_eq!(v.selection.unwrap().cursor, (10, 0));
        assert_eq!(v.scroll, 1, "the end stays in view");
        v.extend_selection(Reach::Up, 10);
        let copied = v.selected_text().unwrap();
        assert_eq!(copied.lines().count(), 9);
        assert!(
            copied.starts_with("line 0\nline 1\n") && copied.ends_with("line 8\n"),
            "{copied:?}"
        );
        // From the middle of a line to the middle of another.
        v.select_from((2, 5));
        v.select_to((4, 3));
        assert_eq!(v.selected_text().as_deref(), Some("2\nline 3\nlin"));
        // Backwards is the same text.
        v.select_from((4, 3));
        v.select_to((2, 5));
        assert_eq!(v.selected_text().as_deref(), Some("2\nline 3\nlin"));
    }

    #[test]
    fn tabs_come_out_as_in_the_file_and_characters_are_not_bytes() {
        let mut v = viewer("a\tb\tc\nèé\tü\n");
        assert_eq!(v.lines[0], "a   b   c");
        v.select_from((0, 0));
        v.select_to((0, 5));
        assert_eq!(v.selected_text().as_deref(), Some("a\tb"), "a tab is in when touched");
        v.select_from((1, 1));
        v.select_to((1, 6));
        assert_eq!(v.selected_text().as_deref(), Some("é\tü"));
        v.select_all();
        assert_eq!(v.selected_text().as_deref(), Some("a\tb\tc\nèé\tü"));
    }

    #[test]
    fn words_and_lines_are_selected_by_double_and_triple_click() {
        let mut v = viewer("foo_bar  baz.qux\nnext\n");
        v.select_word((0, 2));
        assert_eq!(v.selected_text().as_deref(), Some("foo_bar"));
        v.select_word((0, 8));
        assert_eq!(v.selected_text().as_deref(), Some("  "));
        v.select_word((0, 13));
        assert_eq!(v.selected_text().as_deref(), Some("qux"));
        v.select_line(0);
        assert_eq!(v.selected_text().as_deref(), Some("foo_bar  baz.qux\n"));
        v.select_line(1);
        assert_eq!(v.selected_text().as_deref(), Some("next"));
    }

    #[test]
    fn a_selection_survives_scrolling_and_goes_with_hex_or_a_new_file() {
        let text: String = (0..50).map(|n| format!("l{n}\n")).collect();
        let mut v = viewer(&text);
        v.select_from((1, 0));
        v.select_to((3, 1));
        v.scroll_by(10, 5);
        assert!(v.has_selection());
        assert_eq!(v.visible_selection(5), vec![None; 5], "not on screen now");
        v.scroll = 0;
        assert_eq!(
            v.visible_selection(5),
            vec![None, Some([0, 3]), Some([0, 3]), Some([0, 1]), None]
        );
        v.toggle_hex();
        assert!(v.selected_text().is_none(), "no selection in hex");
        v.toggle_hex();
        v.set_data(Arc::new(b"new".to_vec()), false, 4);
        assert!(!v.has_selection());
    }

    #[test]
    fn wrapped_rows_are_found_for_the_mouse() {
        let pieces = wrap_pieces("aaa bbb ccc", 5);
        assert_eq!(pieces, vec![(0, 4), (4, 8), (8, 11)]);
        assert_eq!(wrap_pieces("abcdefgh", 3), vec![(0, 3), (3, 6), (6, 8)]);
        assert_eq!(wrap_pieces("", 3), vec![(0, 0)]);
        let mut v = viewer("aaa bbb ccc\nxy\n");
        v.wrap = true;
        assert_eq!(v.locate(5, 1, 0), Some((0, 1)));
        assert_eq!(v.locate(5, 2, 1), Some((0, 6)), "the second row starts at character 4");
        assert_eq!(v.locate(5, 0, 3), Some((1, 0)), "the next line follows the wrapped rows");
        assert_eq!(v.locate(5, 4, 3), Some((1, 2)), "past the end of the text: its end");
        assert_eq!(v.locate(5, 0, 40), Some((1, 2)));
    }
}
