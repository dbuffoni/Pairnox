//! The text being edited: lines, a cursor, a selection and undo.
//!
//! One buffer serves the text window (View, Edit, New) and the code control of
//! the script form, so they behave the same. Positions are `(line, column)`
//! with the column counted in characters, not bytes or screen cells.

/// A place in the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Pos {
    /// Line, from 0.
    pub line: usize,
    /// Column in characters, from 0.
    pub col: usize,
}

impl Pos {
    /// A position.
    pub fn new(line: usize, col: usize) -> Self {
        Pos { line, col }
    }
}

/// One change, kept to undo and redo it: at `at`, `removed` was replaced by
/// `inserted`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Edit {
    at: Pos,
    removed: String,
    inserted: String,
    /// Where the cursor was before, and is after.
    before: Pos,
    after: Pos,
    /// Edits of one command (indenting several lines) share a group and are
    /// undone together.
    group: u64,
}

/// The kind of the last change, so that typing a word is one undo step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Last {
    None,
    Typing,
    Backspace,
    Delete,
}

/// How far the cursor moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Move {
    /// One character left.
    Left,
    /// One character right.
    Right,
    /// One line up.
    Up,
    /// One line down.
    Down,
    /// Start of the line (first non-blank first, then column 0).
    LineStart,
    /// End of the line.
    LineEnd,
    /// Start of the previous word.
    WordLeft,
    /// Start of the next word.
    WordRight,
    /// A page up (the number of rows).
    PageUp(usize),
    /// A page down.
    PageDown(usize),
    /// Start of the text.
    DocStart,
    /// End of the text.
    DocEnd,
}

/// The text, the cursor and the history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Buffer {
    lines: Vec<String>,
    cursor: Pos,
    /// The other end of the selection; the selection runs from here to the
    /// cursor.
    anchor: Option<Pos>,
    /// The column the cursor tries to keep when moving up and down.
    wanted_col: usize,
    undo: Vec<Edit>,
    redo: Vec<Edit>,
    last: Last,
    /// Counts changes; the owner compares it with the value it saved at.
    version: u64,
    saved_version: u64,
    group: u64,
    grouping: bool,
}

impl Default for Buffer {
    fn default() -> Self {
        Buffer::new(vec![String::new()])
    }
}

fn len(s: &str) -> usize {
    s.chars().count()
}

/// The byte index of character `col` of `s` (the end when past it).
fn byte_at(s: &str, col: usize) -> usize {
    s.char_indices().nth(col).map_or(s.len(), |(i, _)| i)
}

/// Where text that starts at `at` ends.
fn end_of(at: Pos, text: &str) -> Pos {
    Pos {
        line: at.line + text.matches('\n').count(),
        col: if text.contains('\n') {
            len(text.rsplit('\n').next().unwrap_or(""))
        } else {
            at.col + len(text)
        },
    }
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

impl Buffer {
    /// A buffer with `lines` (an empty list becomes one empty line).
    pub fn new(mut lines: Vec<String>) -> Self {
        if lines.is_empty() {
            lines.push(String::new());
        }
        Buffer {
            lines,
            cursor: Pos::default(),
            anchor: None,
            wanted_col: 0,
            undo: Vec::new(),
            redo: Vec::new(),
            last: Last::None,
            version: 0,
            saved_version: 0,
            group: 0,
            grouping: false,
        }
    }

    /// The lines.
    pub fn lines(&self) -> &[String] {
        &self.lines
    }

    /// The cursor.
    pub fn cursor(&self) -> Pos {
        self.cursor
    }

    /// The number of lines.
    pub fn line_count(&self) -> usize {
        self.lines.len()
    }

    /// The text changed since it was loaded or last marked as saved.
    pub fn is_dirty(&self) -> bool {
        self.version != self.saved_version
    }

    /// Notes that the text now equals what is on disk.
    pub fn mark_saved(&mut self) {
        self.saved_version = self.version;
        self.last = Last::None;
    }

    /// Counts the changes (for the owner to know when to redraw or recolour).
    pub fn version(&self) -> u64 {
        self.version
    }

    /// The selection as an ordered pair, when there is one.
    pub fn selection(&self) -> Option<(Pos, Pos)> {
        let a = self.anchor?;
        (a != self.cursor)
            .then(|| if a < self.cursor { (a, self.cursor) } else { (self.cursor, a) })
    }

    /// The selected text.
    pub fn selected_text(&self) -> Option<String> {
        let (from, to) = self.selection()?;
        Some(self.text_between(from, to))
    }

    fn clamp(&self, p: Pos) -> Pos {
        let line = p.line.min(self.lines.len() - 1);
        Pos { line, col: p.col.min(len(&self.lines[line])) }
    }

    fn text_between(&self, from: Pos, to: Pos) -> String {
        if from.line == to.line {
            let l = &self.lines[from.line];
            return l[byte_at(l, from.col)..byte_at(l, to.col)].to_owned();
        }
        let mut out = String::new();
        let first = &self.lines[from.line];
        out.push_str(&first[byte_at(first, from.col)..]);
        for l in &self.lines[from.line + 1..to.line] {
            out.push('\n');
            out.push_str(l);
        }
        out.push('\n');
        let last = &self.lines[to.line];
        out.push_str(&last[..byte_at(last, to.col)]);
        out
    }

    /// Replaces `from..to` with `text` without recording anything; returns
    /// the position after the new text.
    fn splice(&mut self, from: Pos, to: Pos, text: &str) -> Pos {
        let head = self.lines[from.line][..byte_at(&self.lines[from.line], from.col)].to_owned();
        let tail = self.lines[to.line][byte_at(&self.lines[to.line], to.col)..].to_owned();
        let mut new: Vec<String> = text.split('\n').map(str::to_owned).collect();
        let end_col = len(new.last().map_or("", String::as_str))
            + if new.len() == 1 { len(&head) } else { 0 };
        let end_line = from.line + new.len() - 1;
        new[0] = format!("{head}{}", new[0]);
        let last = new.len() - 1;
        new[last].push_str(&tail);
        self.lines.splice(from.line..=to.line, new);
        Pos { line: end_line, col: end_col }
    }

    /// Records and applies one change.
    fn apply(&mut self, from: Pos, to: Pos, text: &str, kind: Last) {
        let removed = if from == to { String::new() } else { self.text_between(from, to) };
        let before = self.cursor;
        let after = self.splice(from, to, text);
        self.cursor = after;
        self.wanted_col = after.col;
        self.anchor = None;
        self.version += 1;
        self.redo.clear();
        if !self.grouping {
            self.group += 1;
        }
        // Typing and deleting in a row join into one step.
        if kind != Last::None
            && self.last == kind
            && let Some(prev) = self.undo.last_mut()
            && ((kind == Last::Typing && prev.after == from && removed.is_empty())
                || (kind == Last::Backspace && from == after && prev.at == to)
                || (kind == Last::Delete && prev.at == from))
            && !text.contains('\n')
        {
            match kind {
                Last::Typing => {
                    prev.inserted.push_str(text);
                    prev.after = after;
                }
                Last::Backspace => {
                    prev.removed.insert_str(0, &removed);
                    prev.at = from;
                    prev.after = after;
                }
                _ => {
                    prev.removed.push_str(&removed);
                }
            }
            self.last = kind;
            return;
        }
        let group = self.group;
        self.undo.push(Edit { at: from, removed, inserted: text.to_owned(), before, after, group });
        self.last = kind;
    }

    fn delete_selection(&mut self) -> bool {
        if let Some((from, to)) = self.selection() {
            self.apply(from, to, "", Last::None);
            true
        } else {
            false
        }
    }

    /// Types `text` (it may hold line breaks) over the selection.
    pub fn insert(&mut self, text: &str) {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        let (from, to) = self.selection().unwrap_or((self.cursor, self.cursor));
        let kind = if from == to && !text.contains('\n') { Last::Typing } else { Last::None };
        self.apply(from, to, &text, kind);
    }

    /// Enter: a new line that starts with the indentation of the line above.
    pub fn newline(&mut self) {
        let line = &self.lines[self.cursor.line];
        let upto = &line[..byte_at(line, self.cursor.col)];
        let indent: String = upto.chars().take_while(|c| *c == ' ' || *c == '\t').collect();
        self.insert(&format!("\n{indent}"));
    }

    /// Backspace.
    pub fn backspace(&mut self) {
        if self.delete_selection() {
            return;
        }
        let p = self.cursor;
        let from = if p.col > 0 {
            Pos::new(p.line, p.col - 1)
        } else if p.line > 0 {
            Pos::new(p.line - 1, len(&self.lines[p.line - 1]))
        } else {
            return;
        };
        self.apply(from, p, "", Last::Backspace);
    }

    /// Delete.
    pub fn delete(&mut self) {
        if self.delete_selection() {
            return;
        }
        let p = self.cursor;
        let to = if p.col < len(&self.lines[p.line]) {
            Pos::new(p.line, p.col + 1)
        } else if p.line + 1 < self.lines.len() {
            Pos::new(p.line + 1, 0)
        } else {
            return;
        };
        self.apply(p, to, "", Last::Delete);
    }

    /// Cuts the selection, or the whole line when nothing is selected;
    /// returns what was cut.
    pub fn cut(&mut self) -> Option<String> {
        if let Some(text) = self.selected_text() {
            self.delete_selection();
            return Some(text);
        }
        None
    }

    /// Moves the cursor; `select` keeps or starts a selection.
    pub fn move_cursor(&mut self, by: Move, select: bool) {
        if select {
            self.anchor.get_or_insert(self.cursor);
        } else if let Some((from, to)) = self.selection() {
            // A plain arrow ends the selection at its edge.
            match by {
                Move::Left | Move::Up => {
                    self.cursor = from;
                    self.anchor = None;
                    self.wanted_col = from.col;
                    return;
                }
                Move::Right | Move::Down => {
                    self.cursor = to;
                    self.anchor = None;
                    self.wanted_col = to.col;
                    return;
                }
                _ => self.anchor = None,
            }
        } else {
            self.anchor = None;
        }
        self.last = Last::None;
        let p = self.cursor;
        let n = self.lines.len();
        let mut keep_col = false;
        self.cursor = match by {
            Move::Left if p.col > 0 => Pos::new(p.line, p.col - 1),
            Move::Left if p.line > 0 => Pos::new(p.line - 1, len(&self.lines[p.line - 1])),
            Move::Right if p.col < len(&self.lines[p.line]) => Pos::new(p.line, p.col + 1),
            Move::Right if p.line + 1 < n => Pos::new(p.line + 1, 0),
            Move::Up | Move::Down | Move::PageUp(_) | Move::PageDown(_) => {
                keep_col = true;
                let line = match by {
                    Move::Up => p.line.saturating_sub(1),
                    Move::Down => (p.line + 1).min(n - 1),
                    Move::PageUp(rows) => p.line.saturating_sub(rows.max(1)),
                    Move::PageDown(rows) => (p.line + rows.max(1)).min(n - 1),
                    _ => p.line,
                };
                if line == p.line && matches!(by, Move::Up | Move::PageUp(_)) {
                    Pos::new(0, 0)
                } else if line == p.line {
                    Pos::new(line, len(&self.lines[line]))
                } else {
                    Pos::new(line, self.wanted_col.min(len(&self.lines[line])))
                }
            }
            Move::LineStart => {
                let l = &self.lines[p.line];
                let first = l.chars().take_while(|c| *c == ' ' || *c == '\t').count();
                Pos::new(p.line, if p.col == first || first == len(l) { 0 } else { first })
            }
            Move::LineEnd => Pos::new(p.line, len(&self.lines[p.line])),
            Move::WordLeft => self.word_left(p),
            Move::WordRight => self.word_right(p),
            Move::DocStart => Pos::new(0, 0),
            Move::DocEnd => Pos::new(n - 1, len(&self.lines[n - 1])),
            Move::Left | Move::Right => p,
        };
        if !keep_col {
            self.wanted_col = self.cursor.col;
        }
    }

    fn word_left(&self, p: Pos) -> Pos {
        let mut p = p;
        loop {
            if p.col == 0 {
                if p.line == 0 {
                    return p;
                }
                p = Pos::new(p.line - 1, len(&self.lines[p.line - 1]));
                return p;
            }
            let chars: Vec<char> = self.lines[p.line].chars().collect();
            let mut c = p.col;
            while c > 0 && !is_word(chars[c - 1]) {
                c -= 1;
            }
            while c > 0 && is_word(chars[c - 1]) {
                c -= 1;
            }
            return Pos::new(p.line, c);
        }
    }

    fn word_right(&self, p: Pos) -> Pos {
        let chars: Vec<char> = self.lines[p.line].chars().collect();
        if p.col >= chars.len() {
            return if p.line + 1 < self.lines.len() { Pos::new(p.line + 1, 0) } else { p };
        }
        let mut c = p.col;
        while c < chars.len() && is_word(chars[c]) {
            c += 1;
        }
        while c < chars.len() && !is_word(chars[c]) {
            c += 1;
        }
        Pos::new(p.line, c)
    }

    /// Puts the cursor at `pos` (clamped), with or without extending the
    /// selection (a click, or a drag).
    pub fn set_cursor(&mut self, pos: Pos, select: bool) {
        if select {
            self.anchor.get_or_insert(self.cursor);
        } else {
            self.anchor = None;
        }
        self.cursor = self.clamp(pos);
        self.wanted_col = self.cursor.col;
        self.last = Last::None;
    }

    /// Selects everything.
    pub fn select_all(&mut self) {
        self.anchor = Some(Pos::new(0, 0));
        let n = self.lines.len();
        self.cursor = Pos::new(n - 1, len(&self.lines[n - 1]));
        self.last = Last::None;
    }

    /// Selects the word under the cursor (double click).
    pub fn select_word(&mut self) {
        let chars: Vec<char> = self.lines[self.cursor.line].chars().collect();
        let mut a = self.cursor.col.min(chars.len());
        let mut b = a;
        while a > 0 && is_word(chars[a - 1]) {
            a -= 1;
        }
        while b < chars.len() && is_word(chars[b]) {
            b += 1;
        }
        self.anchor = Some(Pos::new(self.cursor.line, a));
        self.cursor = Pos::new(self.cursor.line, b);
    }

    /// Go to a line (counted from 1) and column 0.
    pub fn goto_line(&mut self, line: usize) {
        self.set_cursor(Pos::new(line.saturating_sub(1), 0), false);
    }

    /// Undoes the last step; false when there is nothing to undo.
    pub fn undo(&mut self) -> bool {
        let Some(group) = self.undo.last().map(|e| e.group) else { return false };
        while self.undo.last().is_some_and(|e| e.group == group) {
            let edit = self.undo.pop().expect("checked");
            let end = end_of(edit.at, &edit.inserted);
            self.splice(edit.at, end, &edit.removed);
            self.cursor = edit.before;
            self.redo.push(edit);
        }
        self.wanted_col = self.cursor.col;
        self.anchor = None;
        self.version += 1;
        self.last = Last::None;
        true
    }

    /// Redoes the step that was undone.
    pub fn redo(&mut self) -> bool {
        let Some(group) = self.redo.last().map(|e| e.group) else { return false };
        while self.redo.last().is_some_and(|e| e.group == group) {
            let edit = self.redo.pop().expect("checked");
            let end = end_of(edit.at, &edit.removed);
            self.splice(edit.at, end, &edit.inserted);
            self.cursor = edit.after;
            self.undo.push(edit);
        }
        self.wanted_col = self.cursor.col;
        self.anchor = None;
        self.version += 1;
        self.last = Last::None;
        true
    }

    /// The first match of `needle` at or after `from` (wrapping round the
    /// end), as its start and end.
    pub fn find(&self, needle: &str, from: Pos, forward: bool, case: bool) -> Option<(Pos, Pos)> {
        if needle.is_empty() {
            return None;
        }
        let fold = |s: &str| if case { s.to_owned() } else { s.to_lowercase() };
        let needle = fold(needle);
        let n = self.lines.len();
        let hits = |line: usize| -> Vec<(usize, usize)> {
            let hay = fold(&self.lines[line]);
            let mut out = Vec::new();
            let mut at = 0;
            while let Some(i) = hay[at..].find(&needle) {
                let start = at + i;
                let c0 = hay[..start].chars().count();
                out.push((c0, c0 + len(&needle)));
                at = start + hay[start..].chars().next().map_or(1, char::len_utf8);
            }
            out
        };
        for step in 0..=n {
            let line =
                if forward { (from.line + step) % n } else { (from.line + n - step % n) % n };
            let mut list = hits(line);
            if !forward {
                list.reverse();
            }
            for (a, b) in list {
                let ok = match (step, forward) {
                    (0, true) => a >= from.col,
                    (0, false) => b <= from.col,
                    // After going round, the first line is looked at whole.
                    _ => step < n || (if forward { a < from.col } else { b > from.col }),
                };
                if ok {
                    return Some((Pos::new(line, a), Pos::new(line, b)));
                }
            }
        }
        None
    }

    /// Selects the match found by [`Buffer::find`] from the cursor (after a
    /// selection that is itself a match, from its end), and returns whether
    /// one was found.
    pub fn find_next(&mut self, needle: &str, forward: bool, case: bool) -> bool {
        let from = match (self.selection(), forward) {
            (Some((_, to)), true) => to,
            (Some((from, _)), false) => from,
            (None, _) => self.cursor,
        };
        let Some((a, b)) = self.find(needle, from, forward, case) else { return false };
        self.anchor = Some(a);
        self.cursor = b;
        self.wanted_col = b.col;
        true
    }

    /// Indents the selected lines (or the cursor line) by `unit`, or removes
    /// one level of it.
    pub fn indent(&mut self, unit: &str, outdent: bool) {
        let (first, last) =
            self.selection().map_or((self.cursor.line, self.cursor.line), |(a, b)| {
                (a.line, if b.col == 0 && b.line > a.line { b.line - 1 } else { b.line })
            });
        let before = self.cursor;
        let anchor = self.anchor;
        self.group += 1;
        self.grouping = true;
        for line in first..=last {
            if outdent {
                let l = &self.lines[line];
                let cut = if l.starts_with(unit) {
                    len(unit)
                } else {
                    l.chars().take(len(unit)).take_while(|c| *c == ' ').count()
                };
                if cut > 0 {
                    self.cursor = Pos::new(line, cut);
                    self.anchor = None;
                    self.apply(Pos::new(line, 0), Pos::new(line, cut), "", Last::None);
                }
            } else if !self.lines[line].is_empty() || first == last {
                self.cursor = Pos::new(line, 0);
                self.anchor = None;
                self.apply(Pos::new(line, 0), Pos::new(line, 0), unit, Last::None);
            }
        }
        self.grouping = false;
        self.cursor = self.clamp(before);
        self.anchor = anchor.map(|a| self.clamp(a));
        self.last = Last::None;
    }

    /// Comments or uncomments the selected lines (or the cursor line) with
    /// `prefix` (`//`, `#`).
    pub fn toggle_comment(&mut self, prefix: &str) {
        let (first, last) =
            self.selection().map_or((self.cursor.line, self.cursor.line), |(a, b)| {
                (a.line, if b.col == 0 && b.line > a.line { b.line - 1 } else { b.line })
            });
        let all = (first..=last)
            .filter(|l| !self.lines[*l].trim().is_empty())
            .all(|l| self.lines[l].trim_start().starts_with(prefix));
        let before = self.cursor;
        let anchor = self.anchor;
        self.group += 1;
        self.grouping = true;
        for line in first..=last {
            let l = self.lines[line].clone();
            if l.trim().is_empty() {
                continue;
            }
            let indent = len(&l) - len(l.trim_start());
            self.anchor = None;
            self.cursor = Pos::new(line, indent);
            if all {
                let rest = &l.trim_start()[prefix.len()..];
                let extra = usize::from(rest.starts_with(' '));
                self.apply(
                    Pos::new(line, indent),
                    Pos::new(line, indent + len(prefix) + extra),
                    "",
                    Last::None,
                );
            } else {
                self.apply(
                    Pos::new(line, indent),
                    Pos::new(line, indent),
                    &format!("{prefix} "),
                    Last::None,
                );
            }
        }
        self.grouping = false;
        self.cursor = self.clamp(before);
        self.anchor = anchor.map(|a| self.clamp(a));
        self.last = Last::None;
    }

    /// The whole text with `\n` between lines.
    pub fn text(&self) -> String {
        self.lines.join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn buf(text: &str) -> Buffer {
        Buffer::new(text.split('\n').map(str::to_owned).collect())
    }

    #[test]
    fn typing_a_word_is_one_undo_step_and_undo_restores_the_cursor() {
        let mut b = buf("ab");
        b.move_cursor(Move::DocEnd, false);
        for c in "cde".chars() {
            b.insert(&c.to_string());
        }
        assert_eq!(b.text(), "abcde");
        assert!(b.is_dirty());
        assert!(b.undo());
        assert_eq!(b.text(), "ab");
        assert_eq!(b.cursor(), Pos::new(0, 2));
        assert!(b.redo());
        assert_eq!(b.text(), "abcde");
        assert!(!b.redo());
    }

    #[test]
    fn newlines_split_and_backspace_joins_lines_with_undo() {
        let mut b = buf("hello world");
        b.set_cursor(Pos::new(0, 5), false);
        b.insert("\n");
        assert_eq!(b.lines(), ["hello", " world"]);
        b.backspace();
        assert_eq!(b.text(), "hello world");
        assert!(b.undo());
        assert_eq!(b.lines(), ["hello", " world"]);
        assert!(b.undo());
        assert_eq!(b.text(), "hello world");
    }

    #[test]
    fn a_selection_is_replaced_and_multi_line_edits_undo_exactly() {
        let mut b = buf("one\ntwo\nthree");
        b.set_cursor(Pos::new(0, 2), false);
        b.set_cursor(Pos::new(2, 2), true);
        assert_eq!(b.selected_text().unwrap(), "e\ntwo\nth");
        b.insert("X");
        assert_eq!(b.text(), "onXree");
        assert!(b.undo());
        assert_eq!(b.text(), "one\ntwo\nthree");
        assert!(b.redo());
        assert_eq!(b.text(), "onXree");
    }

    #[test]
    fn pasting_lines_with_any_ending_inserts_them() {
        let mut b = buf("ab");
        b.set_cursor(Pos::new(0, 1), false);
        b.insert("1\r\n2\r3");
        assert_eq!(b.lines(), ["a1", "2", "3b"]);
        assert_eq!(b.cursor(), Pos::new(2, 1));
        assert!(b.undo());
        assert_eq!(b.text(), "ab");
    }

    #[test]
    fn enter_keeps_the_indentation() {
        let mut b = buf("    foo");
        b.move_cursor(Move::LineEnd, false);
        b.newline();
        assert_eq!(b.lines(), ["    foo", "    "]);
        assert_eq!(b.cursor(), Pos::new(1, 4));
    }

    #[test]
    fn moving_up_and_down_keeps_the_wanted_column() {
        let mut b = buf("long line\nx\nanother long");
        b.set_cursor(Pos::new(0, 7), false);
        b.move_cursor(Move::Down, false);
        assert_eq!(b.cursor(), Pos::new(1, 1));
        b.move_cursor(Move::Down, false);
        assert_eq!(b.cursor(), Pos::new(2, 7));
        b.move_cursor(Move::DocStart, false);
        b.move_cursor(Move::Up, false);
        assert_eq!(b.cursor(), Pos::new(0, 0));
    }

    #[test]
    fn words_home_and_end_move_as_expected() {
        let mut b = buf("  foo_bar baz");
        b.move_cursor(Move::LineStart, false);
        assert_eq!(b.cursor().col, 2, "first non-blank");
        b.move_cursor(Move::LineStart, false);
        assert_eq!(b.cursor().col, 0);
        b.move_cursor(Move::WordRight, false);
        assert_eq!(b.cursor().col, 2);
        b.move_cursor(Move::WordRight, false);
        assert_eq!(b.cursor().col, 10);
        b.move_cursor(Move::WordLeft, false);
        assert_eq!(b.cursor().col, 2);
    }

    #[test]
    fn shift_moves_select_and_a_plain_arrow_leaves_at_the_edge() {
        let mut b = buf("abcdef");
        b.move_cursor(Move::Right, true);
        b.move_cursor(Move::Right, true);
        assert_eq!(b.selected_text().unwrap(), "ab");
        b.move_cursor(Move::Left, false);
        assert_eq!(b.cursor(), Pos::new(0, 0));
        assert!(b.selection().is_none());
    }

    #[test]
    fn find_wraps_round_and_goes_both_ways() {
        let mut b = buf("Foo bar\nbar foo\nfoo");
        assert!(b.find_next("foo", true, false));
        assert_eq!(b.selection(), Some((Pos::new(0, 0), Pos::new(0, 3))));
        assert!(b.find_next("foo", true, false));
        assert_eq!(b.selection().unwrap().0, Pos::new(1, 4));
        assert!(b.find_next("foo", true, false));
        assert!(b.find_next("foo", true, false), "wraps to the first");
        assert_eq!(b.selection().unwrap().0, Pos::new(0, 0));
        assert!(b.find_next("foo", false, false));
        assert_eq!(b.selection().unwrap().0, Pos::new(2, 0), "backwards from the first wraps");
        assert!(!b.find_next("zzz", true, false));
        assert!(!b.find_next("FOO", true, true), "case matters when asked");
    }

    #[test]
    fn indent_outdent_and_comment_work_on_the_selected_lines() {
        let mut b = buf("a\nb\nc");
        b.set_cursor(Pos::new(0, 0), false);
        b.set_cursor(Pos::new(2, 1), true);
        b.indent("    ", false);
        assert_eq!(b.lines(), ["    a", "    b", "    c"]);
        b.indent("    ", true);
        assert_eq!(b.lines(), ["a", "b", "c"]);
        b.toggle_comment("//");
        assert_eq!(b.lines(), ["// a", "// b", "// c"]);
        b.toggle_comment("//");
        assert_eq!(b.lines(), ["a", "b", "c"]);
        assert!(b.undo());
        assert_eq!(b.lines(), ["// a", "// b", "// c"], "one undo for all the lines");
    }

    #[test]
    fn saving_clears_the_dirty_mark_until_the_next_change() {
        let mut b = buf("x");
        b.insert("y");
        assert!(b.is_dirty());
        b.mark_saved();
        assert!(!b.is_dirty());
        b.undo();
        assert!(b.is_dirty(), "undoing past the save is a change");
    }

    #[test]
    fn unicode_columns_count_characters() {
        let mut b = buf("é😀x");
        b.move_cursor(Move::DocEnd, false);
        assert_eq!(b.cursor().col, 3);
        b.backspace();
        b.backspace();
        assert_eq!(b.text(), "é");
        b.select_all();
        assert_eq!(b.selected_text().unwrap(), "é");
    }
}
