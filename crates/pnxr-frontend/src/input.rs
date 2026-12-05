//! Keyboard input: [`KeyPress`] is a key as the application sees it (each
//! front end converts its own key events), and [`TextField`] is the
//! one-line editor used by every dialog.

use pnxr_config::{Key, KeyChord};

/// One key press as the application sees it.
///
/// `chord` is what the key map looks up; `text` is the character to insert
/// when a text field has the focus (`None` for keys that do not type).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyPress {
    /// The normalized chord (`Ctrl+S`, `F5`, `Shift+F6`, ...).
    pub chord: KeyChord,
    /// The typed character, exactly as entered (`A`, `+`, `é`).
    pub text: Option<char>,
}

impl KeyPress {
    /// A key without modifiers (`F5`, `Enter`, ...).
    pub fn key(key: Key) -> Self {
        KeyPress { chord: KeyChord::plain(key), text: None }
    }

    /// A chord described in key-map syntax, e.g. `"Ctrl+S"`.
    ///
    /// # Panics
    /// If `text` is not a valid chord; meant for tests and fixed tables.
    pub fn chord(text: &str) -> Self {
        let chord: KeyChord = text.parse().expect("valid key chord");
        // A plain character key is also that character typed.
        let text = match chord.key {
            Key::Char(c) if !chord.ctrl && !chord.alt => Some(c),
            _ => None,
        };
        KeyPress { chord, text }
    }

    /// A typed character.
    pub fn char(c: char) -> Self {
        let key = if c == ' ' { Key::Space } else { Key::Char(c) };
        let shift = c.is_uppercase();
        KeyPress { chord: KeyChord::normalized(key, false, false, shift), text: Some(c) }
    }

    /// The key without modifiers, if no modifier is held.
    pub fn plain(&self) -> Option<Key> {
        let KeyChord { ctrl, alt, shift, key } = self.chord;
        (!ctrl && !alt && !shift).then_some(key)
    }
}

/// A one-line text editor with a cursor.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TextField {
    text: String,
    /// Cursor position in characters (not bytes).
    cursor: usize,
    /// Where a selection started (the cursor is its other end).
    anchor: Option<usize>,
}

/// Columns a character takes on screen: 2 for the wide ones (CJK, full-width
/// forms, most emoji), 0 for combining marks, 1 for the rest.
pub fn char_cells(c: char) -> usize {
    let n = c as u32;
    match n {
        0x0300..=0x036F | 0x200B..=0x200F | 0xFE00..=0xFE0F => 0,
        0x1100..=0x115F
        | 0x2E80..=0x303E
        | 0x3041..=0x33FF
        | 0x3400..=0x4DBF
        | 0x4E00..=0x9FFF
        | 0xA000..=0xA4CF
        | 0xAC00..=0xD7A3
        | 0xF900..=0xFAFF
        | 0xFE30..=0xFE6F
        | 0xFF00..=0xFF60
        | 0xFFE0..=0xFFE6
        | 0x1F300..=0x1F64F
        | 0x1F900..=0x1F9FF
        | 0x20000..=0x3FFFD => 2,
        _ => 1,
    }
}

/// The character of `line` that a click `cells` columns after its character
/// `skip` lands on: a wide character is hit on either of its two cells and
/// a click past the end lands after the last one.
pub fn char_at_cells(line: &[char], skip: usize, cells: usize) -> usize {
    let mut used = 0;
    let mut at = skip.min(line.len());
    while at < line.len() {
        let w = char_cells(line[at]);
        if cells < used + w.max(1) {
            // The right half of a character puts the cursor after it only
            // when the character is a single cell.
            return at;
        }
        used += w;
        at += 1;
    }
    at
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

impl TextField {
    /// A field holding `text`, with the cursor at the end.
    pub fn new(text: &str) -> Self {
        TextField { text: text.to_owned(), cursor: text.chars().count(), anchor: None }
    }

    /// The current text.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Cursor position in characters.
    pub fn cursor(&self) -> usize {
        self.cursor
    }

    /// Puts the cursor at character `position` (clamped); no selection is
    /// left.
    pub fn set_cursor(&mut self, position: usize) {
        self.cursor = position.min(self.text.chars().count());
        self.anchor = None;
    }

    /// The selected characters as `(start, end)`, if any.
    pub fn selection(&self) -> Option<(usize, usize)> {
        let anchor = self.anchor?;
        (anchor != self.cursor).then(|| (anchor.min(self.cursor), anchor.max(self.cursor)))
    }

    /// The selected text.
    pub fn selected_text(&self) -> Option<String> {
        let (a, b) = self.selection()?;
        Some(self.text.chars().skip(a).take(b - a).collect())
    }

    /// Selects from `from` to `to` (the cursor ends at `to`).
    pub fn select(&mut self, from: usize, to: usize) {
        let count = self.text.chars().count();
        self.anchor = Some(from.min(count));
        self.cursor = to.min(count);
    }

    /// The mouse dragged to character `position`: the selection grows from
    /// where the press was (the cursor, when nothing is selected yet).
    pub fn drag_to(&mut self, position: usize) {
        let anchor = self.anchor.unwrap_or(self.cursor);
        self.select(anchor, position);
    }

    /// Selects the word around character `position` (or the run of spaces
    /// or symbols, when it is on one).
    pub fn select_word_at(&mut self, position: usize) {
        let chars: Vec<char> = self.text.chars().collect();
        if chars.is_empty() {
            return;
        }
        let at = position.min(chars.len() - 1);
        let class = |c: char| (is_word(c), c.is_whitespace());
        let kind = class(chars[at]);
        let mut start = at;
        while start > 0 && class(chars[start - 1]) == kind {
            start -= 1;
        }
        let mut end = at + 1;
        while end < chars.len() && class(chars[end]) == kind {
            end += 1;
        }
        self.select(start, end);
    }

    /// Removes the selection; returns whether there was one.
    fn delete_selection(&mut self) -> bool {
        let Some((a, b)) = self.selection() else {
            self.anchor = None;
            return false;
        };
        let (from, to) = (self.byte_index(a), self.byte_index(b));
        self.text.replace_range(from..to, "");
        self.cursor = a;
        self.anchor = None;
        true
    }

    fn byte_index(&self, chars: usize) -> usize {
        self.text.char_indices().nth(chars).map_or(self.text.len(), |(i, _)| i)
    }

    /// Applies an editing key. Returns `true` if the text changed.
    pub fn handle(&mut self, press: &KeyPress) -> bool {
        if let Some(c) = press.text {
            self.delete_selection();
            let at = self.byte_index(self.cursor);
            self.text.insert(at, c);
            self.cursor += 1;
            return true;
        }
        let chord = press.chord;
        if chord.ctrl && chord.key == Key::Char('u') {
            let changed = !self.text.is_empty();
            self.text.clear();
            self.cursor = 0;
            self.anchor = None;
            return changed;
        }
        if matches!(chord.key, Key::Backspace | Key::Delete) && self.delete_selection() {
            return true;
        }
        self.anchor = None;
        match chord.key {
            Key::Backspace if self.cursor > 0 => {
                let at = self.byte_index(self.cursor - 1);
                self.text.remove(at);
                self.cursor -= 1;
                true
            }
            Key::Delete if self.cursor < self.text.chars().count() => {
                let at = self.byte_index(self.cursor);
                self.text.remove(at);
                true
            }
            Key::Left => {
                self.cursor = self.cursor.saturating_sub(1);
                false
            }
            Key::Right => {
                self.set_cursor(self.cursor + 1);
                false
            }
            Key::Home => {
                self.cursor = 0;
                false
            }
            Key::End => {
                self.cursor = self.text.chars().count();
                false
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helpers_build_chords() {
        assert_eq!(KeyPress::chord("Ctrl+S").chord.to_string(), "Ctrl+S");
        assert_eq!(KeyPress::char(' ').chord.key, Key::Space);
        assert_eq!(KeyPress::char('A').chord.to_string(), "Shift+A");
    }

    #[test]
    fn selection_by_mouse_and_typing() {
        let mut field = TextField::new("hello big world");
        field.select_word_at(7);
        assert_eq!(field.selected_text().as_deref(), Some("big"));
        field.set_cursor(2);
        field.drag_to(5);
        assert_eq!(field.selection(), Some((2, 5)));
        field.drag_to(0);
        assert_eq!(field.selection(), Some((0, 2)));
        assert!(field.handle(&KeyPress::char('X')));
        assert_eq!(field.text(), "Xllo big world");
        field.select(0, 5);
        assert!(field.handle(&KeyPress::key(Key::Backspace)));
        assert_eq!(field.text(), "big world");
        assert_eq!(field.cursor(), 0);
        field.select_word_at(3);
        assert_eq!(field.selected_text().as_deref(), Some(" "));
    }

    #[test]
    fn clicks_count_wide_characters() {
        let line: Vec<char> = "a日本b".chars().collect();
        assert_eq!(char_at_cells(&line, 0, 0), 0);
        assert_eq!(char_at_cells(&line, 0, 1), 1);
        assert_eq!(char_at_cells(&line, 0, 2), 1);
        assert_eq!(char_at_cells(&line, 0, 3), 2);
        assert_eq!(char_at_cells(&line, 0, 5), 3);
        assert_eq!(char_at_cells(&line, 0, 9), 4);
        assert_eq!(char_at_cells(&line, 2, 0), 2);
    }

    #[test]
    fn text_field_edits_by_character() {
        let mut field = TextField::new("héllo");
        assert_eq!(field.cursor(), 5);
        field.handle(&KeyPress::key(Key::Backspace));
        assert_eq!(field.text(), "héll");
        field.handle(&KeyPress::key(Key::Home));
        field.handle(&KeyPress::key(Key::Right));
        field.handle(&KeyPress::key(Key::Delete));
        assert_eq!(field.text(), "hll");
        field.handle(&KeyPress::char('E'));
        assert_eq!(field.text(), "hEll");
        assert!(field.handle(&KeyPress::chord("Ctrl+U")));
        assert_eq!(field.text(), "");
        assert!(!field.handle(&KeyPress::key(Key::Backspace)));
    }
}
