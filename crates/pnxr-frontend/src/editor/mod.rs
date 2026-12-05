//! The editor of the script form's Code tab: a small text editor for one
//! file, drawn by the terminal and by the window from the same state.
//!
//! The text itself stays in the control's [`TextField`] (so that every
//! reader of the form keeps working); this module holds what an editor adds:
//! the scroll position, the selection, undo, completion, the errors found by
//! the syntax check, and the little prompts for find and go to line. Every
//! key is applied here, to a copy of the text, and written back.

use std::sync::Arc;

use pnxr_config::Key;

use crate::functions::{Entry, EntryKind};
use crate::input::{KeyPress, TextField};

/// The width of an indent, in spaces.
pub const INDENT: usize = 4;
/// Most steps of undo kept.
const UNDO_LIMIT: usize = 200;
/// Most rows a completion list shows at once.
pub const POPUP_ROWS: usize = 8;
/// Most completions kept.
const POPUP_MAX: usize = 60;

/// What the editor tells the form after a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeEvent {
    /// The key was not for the editor, or changed nothing visible.
    None,
    /// The text or the view changed.
    Changed,
    /// Esc with nothing to close: leave the form.
    Cancel,
    /// The user asked for the function catalogue.
    Catalog,
}

/// One proposal of the completion list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Completion {
    /// What the list shows.
    pub label: String,
    /// What goes into the text.
    pub insert: String,
    /// The signature or the kind, in the list.
    pub detail: String,
    /// One line about it.
    pub summary: String,
}

/// The completion list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Popup {
    /// The proposals, best first.
    pub items: Vec<Completion>,
    /// The chosen one.
    pub selected: usize,
    /// Where the word being completed starts (a character offset).
    pub from: usize,
}

/// The function being called at the cursor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signature {
    /// The whole signature, `read_text(path: string) -> string`.
    pub text: String,
    /// The part of `text` (characters) of the argument being written.
    pub current: Option<(usize, usize)>,
    /// What the function does.
    pub summary: String,
}

/// What the keys go to now.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Mode {
    Edit,
    Find(TextField),
    Goto(TextField),
}

/// What kind of change the last edit was, to group typing in one undo step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Change {
    Typing,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Snapshot {
    text: String,
    cursor: usize,
}

/// The state of one code editor.
#[derive(Debug, Clone)]
pub struct CodeEditor {
    /// The first line shown.
    pub top: usize,
    /// The first column shown.
    pub left: usize,
    /// The lines and columns the window shows (set by the front end; the
    /// editor keeps the cursor inside).
    pub rows: usize,
    /// See `rows`.
    pub columns: usize,
    /// The completion list, when open.
    pub popup: Option<Popup>,
    /// Errors found by the syntax check: the line (from 0) and the message.
    pub errors: Vec<(usize, String)>,
    /// Open the list while typing (Ctrl+Space always opens it).
    pub auto_complete: bool,
    /// Line numbers in the margin.
    pub line_numbers: bool,
    /// What can be completed.
    pub vocabulary: Arc<Vec<Entry>>,
    /// The text of the last find.
    pub last_find: String,
    /// A line of feedback for the bottom row ("3 matches", "No match").
    pub note: String,
    mode: Mode,
    anchor: Option<usize>,
    goal: Option<usize>,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    last_change: Change,
    clipboard: String,
}

impl Default for CodeEditor {
    fn default() -> Self {
        CodeEditor {
            top: 0,
            left: 0,
            rows: 20,
            columns: 80,
            popup: None,
            errors: Vec::new(),
            auto_complete: true,
            line_numbers: true,
            vocabulary: Arc::new(Vec::new()),
            last_find: String::new(),
            note: String::new(),
            mode: Mode::Edit,
            anchor: None,
            goal: None,
            undo: Vec::new(),
            redo: Vec::new(),
            last_change: Change::Other,
            clipboard: String::new(),
        }
    }
}

// ------------------------------------------------------------ text helpers

/// The text as characters, with the cursor.
struct Buffer {
    chars: Vec<char>,
    cursor: usize,
}

impl Buffer {
    fn of(field: &TextField) -> Self {
        Buffer { chars: field.text().chars().collect(), cursor: field.cursor() }
    }

    fn text(&self) -> String {
        self.chars.iter().collect()
    }

    fn store(&self, field: &mut TextField) {
        *field = TextField::new(&self.text());
        field.set_cursor(self.cursor);
    }

    fn len(&self) -> usize {
        self.chars.len()
    }

    /// The start of the line holding `at`.
    fn line_start(&self, at: usize) -> usize {
        let mut i = at.min(self.len());
        while i > 0 && self.chars[i - 1] != '\n' {
            i -= 1;
        }
        i
    }

    /// The end of the line holding `at` (before its `\n`).
    fn line_end(&self, at: usize) -> usize {
        let mut i = at.min(self.len());
        while i < self.len() && self.chars[i] != '\n' {
            i += 1;
        }
        i
    }

    /// `(line, column)` of `at`, both from 0.
    fn position(&self, at: usize) -> (usize, usize) {
        let at = at.min(self.len());
        let line = self.chars[..at].iter().filter(|c| **c == '\n').count();
        (line, at - self.line_start(at))
    }

    /// The offset of `column` on `line` (clamped to the line).
    fn offset(&self, line: usize, column: usize) -> usize {
        let mut start = 0;
        for _ in 0..line {
            let end = self.line_end(start);
            if end >= self.len() {
                return self.len().min(start + column).max(start);
            }
            start = end + 1;
        }
        start + column.min(self.line_end(start) - start)
    }

    fn line_count(&self) -> usize {
        self.chars.iter().filter(|c| **c == '\n').count() + 1
    }

    fn indent_of(&self, at: usize) -> usize {
        let start = self.line_start(at);
        self.chars[start..].iter().take_while(|c| **c == ' ').count()
    }

    fn insert(&mut self, at: usize, text: &str) {
        let new: Vec<char> = text.chars().collect();
        let n = new.len();
        self.chars.splice(at..at, new);
        if self.cursor >= at {
            self.cursor += n;
        }
    }

    fn remove(&mut self, from: usize, to: usize) {
        self.chars.drain(from..to);
        if self.cursor > to {
            self.cursor -= to - from;
        } else if self.cursor > from {
            self.cursor = from;
        }
    }

    fn slice(&self, from: usize, to: usize) -> String {
        self.chars[from..to].iter().collect()
    }
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn closer(open: char) -> Option<char> {
    match open {
        '(' => Some(')'),
        '[' => Some(']'),
        '{' => Some('}'),
        '"' => Some('"'),
        '`' => Some('`'),
        _ => None,
    }
}

impl CodeEditor {
    /// An editor that completes from `vocabulary`.
    pub fn with_vocabulary(vocabulary: Arc<Vec<Entry>>) -> Self {
        CodeEditor { vocabulary, ..CodeEditor::default() }
    }

    /// Whether a find or go to line prompt is open.
    pub fn prompting(&self) -> bool {
        !matches!(self.mode, Mode::Edit)
    }

    /// The prompt on the bottom row: `Find: text_`, `Go to line: 12_`.
    pub fn prompt(&self) -> Option<String> {
        match &self.mode {
            Mode::Edit => None,
            Mode::Find(f) => Some(format!("Find: {}_", f.text())),
            Mode::Goto(f) => Some(format!("Go to line: {}_", f.text())),
        }
    }

    /// The selection as (from, to) character offsets, when there is one.
    pub fn selection(&self, field: &TextField) -> Option<(usize, usize)> {
        let anchor = self.anchor?;
        let at = field.cursor();
        (anchor != at).then_some((anchor.min(at), anchor.max(at)))
    }

    /// Forgets undo, selection and the popup (the text was replaced).
    pub fn reset(&mut self) {
        self.undo.clear();
        self.redo.clear();
        self.anchor = None;
        self.popup = None;
        self.mode = Mode::Edit;
        self.errors.clear();
    }

    /// Moves the view so that the cursor shows.
    pub fn follow(&mut self, field: &TextField) {
        let buf = Buffer::of(field);
        let (line, column) = buf.position(buf.cursor);
        let rows = self.rows.max(1);
        if line < self.top {
            self.top = line;
        } else if line >= self.top + rows {
            self.top = line + 1 - rows;
        }
        let width = self.columns.max(2);
        if column < self.left {
            self.left = column;
        } else if column >= self.left + width - 1 {
            self.left = column + 2 - width;
        }
        self.top = self.top.min(buf.line_count().saturating_sub(1));
    }

    /// Scrolls by `lines` (the wheel), keeping the cursor where it is.
    pub fn scroll(&mut self, field: &TextField, lines: isize) {
        let total = Buffer::of(field).line_count();
        let top = self.top as isize + lines;
        self.top = top.clamp(0, total.saturating_sub(1) as isize) as usize;
    }

    /// Puts the cursor at `line`, `column` (from 0), as a click does.
    pub fn click(&mut self, field: &mut TextField, line: usize, column: usize, extend: bool) {
        let mut buf = Buffer::of(field);
        if extend {
            self.anchor.get_or_insert(buf.cursor);
        } else {
            self.anchor = None;
        }
        buf.cursor = buf.offset(line, column);
        buf.store(field);
        self.popup = None;
        self.goal = None;
        self.follow(field);
    }

    fn snapshot(&mut self, buf: &Buffer, change: Change) {
        let group = change == Change::Typing && self.last_change == Change::Typing;
        if !group {
            self.undo.push(Snapshot { text: buf.text(), cursor: buf.cursor });
            if self.undo.len() > UNDO_LIMIT {
                self.undo.remove(0);
            }
        }
        self.redo.clear();
        self.last_change = change;
    }

    // ------------------------------------------------------------------ keys

    /// Applies a key to the text in `field`.
    pub fn key(&mut self, field: &mut TextField, press: &KeyPress) -> CodeEvent {
        let event = match &self.mode {
            Mode::Edit => self.edit_key(field, press),
            Mode::Find(_) | Mode::Goto(_) => self.prompt_key(field, press),
        };
        if event != CodeEvent::None {
            self.follow(field);
        }
        event
    }

    fn prompt_key(&mut self, field: &mut TextField, press: &KeyPress) -> CodeEvent {
        let mode = std::mem::replace(&mut self.mode, Mode::Edit);
        let (mut input, find) = match mode {
            Mode::Find(f) => (f, true),
            Mode::Goto(f) => (f, false),
            Mode::Edit => return CodeEvent::None,
        };
        let key = press.plain();
        let shift_enter = press.chord.shift && press.chord.key == Key::Enter;
        if key == Some(Key::Esc) {
            self.note.clear();
            return CodeEvent::Changed;
        }
        if key == Some(Key::Enter) || shift_enter {
            if find {
                self.last_find = input.text().to_owned();
                self.find(field, !shift_enter);
                // Enter keeps asking: the next Enter goes to the next match.
                self.mode = Mode::Find(input);
            } else {
                let wanted: usize = input.text().trim().parse().unwrap_or(0);
                if wanted > 0 {
                    let mut buf = Buffer::of(field);
                    buf.cursor = buf.offset(wanted - 1, 0);
                    let at = buf.cursor + buf.indent_of(buf.cursor);
                    buf.cursor = at;
                    buf.store(field);
                    self.anchor = None;
                }
            }
            return CodeEvent::Changed;
        }
        let accepted = if find {
            true
        } else {
            press.text.is_none_or(|c| c.is_ascii_digit())
        };
        if accepted {
            input.handle(press);
        }
        self.mode = if find { Mode::Find(input) } else { Mode::Goto(input) };
        CodeEvent::Changed
    }

    fn edit_key(&mut self, field: &mut TextField, press: &KeyPress) -> CodeEvent {
        let chord = press.chord;
        let ctrl = chord.ctrl && !chord.alt;
        let key = chord.key;
        // The list, when open, takes a few keys first.
        if let Some(popup) = &mut self.popup {
            let plain = press.plain();
            match plain {
                Some(Key::Up) => {
                    popup.selected = popup.selected.checked_sub(1).unwrap_or(popup.items.len() - 1);
                    return CodeEvent::Changed;
                }
                Some(Key::Down) => {
                    popup.selected = (popup.selected + 1) % popup.items.len();
                    return CodeEvent::Changed;
                }
                Some(Key::PageUp) => {
                    popup.selected = popup.selected.saturating_sub(POPUP_ROWS);
                    return CodeEvent::Changed;
                }
                Some(Key::PageDown) => {
                    popup.selected = (popup.selected + POPUP_ROWS).min(popup.items.len() - 1);
                    return CodeEvent::Changed;
                }
                Some(Key::Enter | Key::Tab) => {
                    self.accept(field);
                    return CodeEvent::Changed;
                }
                Some(Key::Esc) => {
                    self.popup = None;
                    return CodeEvent::Changed;
                }
                _ => {}
            }
        }
        if ctrl {
            match key {
                Key::Space => {
                    let buf = Buffer::of(field);
                    self.popup = self.complete(&buf, true);
                    if self.popup.is_none() {
                        self.note = "Nothing to complete here".into();
                    }
                    return CodeEvent::Changed;
                }
                Key::Char('l') => return CodeEvent::Catalog,
                Key::Char('f') => {
                    let start = TextField::new(&self.last_find);
                    self.mode = Mode::Find(start);
                    self.popup = None;
                    self.note.clear();
                    return CodeEvent::Changed;
                }
                Key::Char('g') => {
                    self.mode = Mode::Goto(TextField::new(""));
                    self.popup = None;
                    return CodeEvent::Changed;
                }
                Key::Char('z') if !chord.shift => return self.step_undo(field, true),
                Key::Char('y') => return self.step_undo(field, false),
                Key::Char('z') => return self.step_undo(field, false),
                Key::Char('c') => {
                    self.copy(field);
                    return CodeEvent::Changed;
                }
                Key::Char('x') => {
                    self.copy(field);
                    return self.edit(field, Change::Other, |this, buf| {
                        this.delete_selection(buf);
                    });
                }
                Key::Char('v') => {
                    let text = self.clipboard.clone();
                    return self.insert_text(field, &text);
                }
                Key::Char('/') => {
                    return self.edit(field, Change::Other, |this, buf| this.toggle_comment(buf));
                }
                Key::Char('k') => {
                    return self.edit(field, Change::Other, |this, buf| this.delete_line(buf));
                }
                Key::Char('d') => {
                    return self.edit(field, Change::Other, |this, buf| this.duplicate_line(buf));
                }
                Key::Home | Key::End | Key::Left | Key::Right => {}
                _ => return CodeEvent::None,
            }
        }
        match (press.plain(), key) {
            (Some(Key::Esc), _) => {
                if self.anchor.take().is_some() || !self.note.is_empty() {
                    self.note.clear();
                    return CodeEvent::Changed;
                }
                return CodeEvent::Cancel;
            }
            (_, Key::F(8)) => {
                self.next_error(field, !chord.shift);
                return CodeEvent::Changed;
            }
            _ => {}
        }
        let moves = matches!(
            key,
            Key::Left
                | Key::Right
                | Key::Up
                | Key::Down
                | Key::Home
                | Key::End
                | Key::PageUp
                | Key::PageDown
        );
        if moves && !chord.alt {
            self.popup = None;
            self.note.clear();
            self.move_cursor(field, key, ctrl, chord.shift);
            return CodeEvent::Changed;
        }
        match (press.plain(), key) {
            (Some(Key::Enter), _) => self.edit(field, Change::Other, |this, buf| this.newline(buf)),
            (_, Key::Tab) if chord.shift => {
                self.edit(field, Change::Other, |this, buf| this.unindent(buf))
            }
            (Some(Key::Tab), _) => self.edit(field, Change::Other, |this, buf| this.tab(buf)),
            (Some(Key::Backspace), _) => {
                let event = self.edit(field, Change::Typing, |this, buf| this.backspace(buf));
                self.refresh_popup(field, false);
                event
            }
            (Some(Key::Delete), _) => {
                self.edit(field, Change::Typing, |this, buf| this.delete_forward(buf))
            }
            _ => match press.text {
                Some(c) if !ctrl && !chord.alt && !c.is_control() => {
                    let event = self.edit(field, Change::Typing, |this, buf| this.type_char(buf, c));
                    self.refresh_popup(field, true);
                    event
                }
                _ => CodeEvent::None,
            },
        }
    }

    /// Runs an edit on a copy of the text, with an undo step before it.
    fn edit(
        &mut self,
        field: &mut TextField,
        change: Change,
        action: impl FnOnce(&mut CodeEditor, &mut Buffer),
    ) -> CodeEvent {
        let mut buf = Buffer::of(field);
        let before = (buf.text(), buf.cursor);
        let mut working = Buffer { chars: buf.chars.clone(), cursor: buf.cursor };
        action(self, &mut working);
        if working.chars == buf.chars && working.cursor == buf.cursor {
            return CodeEvent::None;
        }
        if working.chars != buf.chars {
            buf.cursor = before.1;
            self.snapshot(&buf, change);
        }
        working.store(field);
        self.goal = None;
        self.note.clear();
        if change != Change::Typing {
            self.popup = None;
        }
        CodeEvent::Changed
    }

    fn insert_text(&mut self, field: &mut TextField, text: &str) -> CodeEvent {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        if text.is_empty() {
            return CodeEvent::None;
        }
        self.edit(field, Change::Other, |this, buf| {
            this.delete_selection(buf);
            let at = buf.cursor;
            buf.insert(at, &text);
        })
    }

    fn step_undo(&mut self, field: &mut TextField, undo: bool) -> CodeEvent {
        let current = Snapshot { text: field.text().to_owned(), cursor: field.cursor() };
        let step = if undo { self.undo.pop() } else { self.redo.pop() };
        let Some(step) = step else {
            self.note = if undo { "Nothing to undo".into() } else { "Nothing to redo".into() };
            return CodeEvent::Changed;
        };
        if undo {
            self.redo.push(current);
        } else {
            self.undo.push(current);
        }
        *field = TextField::new(&step.text);
        field.set_cursor(step.cursor);
        self.anchor = None;
        self.popup = None;
        self.last_change = Change::Other;
        self.note.clear();
        CodeEvent::Changed
    }

    // ------------------------------------------------------------- movement

    fn move_cursor(&mut self, field: &mut TextField, key: Key, ctrl: bool, shift: bool) {
        let mut buf = Buffer::of(field);
        if shift {
            self.anchor.get_or_insert(buf.cursor);
        } else if let Some(anchor) = self.anchor.take() {
            // An arrow with a selection goes to its edge.
            let (from, to) = (anchor.min(buf.cursor), anchor.max(buf.cursor));
            match key {
                Key::Left | Key::Up => buf.cursor = from,
                Key::Right | Key::Down => buf.cursor = to,
                _ => {}
            }
            if matches!(key, Key::Left | Key::Right) {
                buf.store(field);
                self.goal = None;
                return;
            }
        }
        let (line, column) = buf.position(buf.cursor);
        let keep_goal = matches!(key, Key::Up | Key::Down | Key::PageUp | Key::PageDown);
        let goal = if keep_goal { self.goal.unwrap_or(column) } else { column };
        let page = self.rows.saturating_sub(1).max(1);
        match key {
            Key::Left if ctrl => buf.cursor = word_left(&buf),
            Key::Right if ctrl => buf.cursor = word_right(&buf),
            Key::Left => buf.cursor = buf.cursor.saturating_sub(1),
            Key::Right => buf.cursor = (buf.cursor + 1).min(buf.len()),
            Key::Up => {
                buf.cursor = if line == 0 { 0 } else { buf.offset(line - 1, goal) };
            }
            Key::Down => {
                buf.cursor = if line + 1 >= buf.line_count() {
                    buf.len()
                } else {
                    buf.offset(line + 1, goal)
                };
            }
            Key::PageUp => buf.cursor = buf.offset(line.saturating_sub(page), goal),
            Key::PageDown => {
                buf.cursor = buf.offset((line + page).min(buf.line_count() - 1), goal)
            }
            Key::Home if ctrl => buf.cursor = 0,
            Key::End if ctrl => buf.cursor = buf.len(),
            Key::Home => {
                let start = buf.line_start(buf.cursor);
                let first = start + buf.indent_of(buf.cursor);
                buf.cursor = if buf.cursor == first { start } else { first };
            }
            Key::End => buf.cursor = buf.line_end(buf.cursor),
            _ => {}
        }
        self.goal = keep_goal.then_some(goal);
        buf.store(field);
    }

    // -------------------------------------------------------------- editing

    fn delete_selection(&mut self, buf: &mut Buffer) -> bool {
        let Some(anchor) = self.anchor.take() else { return false };
        let (from, to) = (anchor.min(buf.cursor), anchor.max(buf.cursor));
        if from == to {
            return false;
        }
        buf.remove(from, to);
        buf.cursor = from;
        true
    }

    fn copy(&mut self, field: &TextField) {
        if let Some((from, to)) = self.selection(field) {
            let buf = Buffer::of(field);
            self.clipboard = buf.slice(from, to);
            self.note = "Copied".into();
        } else {
            // No selection: the whole line, as editors do.
            let buf = Buffer::of(field);
            let (start, end) = (buf.line_start(buf.cursor), buf.line_end(buf.cursor));
            self.clipboard = format!("{}\n", buf.slice(start, end));
            self.note = "Copied the line".into();
        }
    }

    /// The text copied in the editor (the window also puts it on the system
    /// clipboard).
    pub fn clipboard(&self) -> &str {
        &self.clipboard
    }

    /// Sets what Ctrl+V pastes (the system clipboard's text).
    pub fn set_clipboard(&mut self, text: &str) {
        self.clipboard = text.to_owned();
    }

    /// Pastes `text` at the cursor (a terminal's paste, or the system
    /// clipboard).
    pub fn paste(&mut self, field: &mut TextField, text: &str) -> CodeEvent {
        let event = self.insert_text(field, text);
        if event != CodeEvent::None {
            self.follow(field);
        }
        event
    }

    fn type_char(&mut self, buf: &mut Buffer, c: char) {
        let selected = self.anchor.is_some_and(|a| a != buf.cursor);
        if selected {
            // A bracket or quote around a selection wraps it.
            if let Some(close) = closer(c) {
                let anchor = self.anchor.take().unwrap_or(buf.cursor);
                let (from, to) = (anchor.min(buf.cursor), anchor.max(buf.cursor));
                buf.insert(to, &close.to_string());
                buf.insert(from, &c.to_string());
                buf.cursor = to + 1;
                self.anchor = Some(from + 1);
                return;
            }
            self.delete_selection(buf);
        }
        self.anchor = None;
        let next = buf.chars.get(buf.cursor).copied();
        let prev = buf.cursor.checked_sub(1).and_then(|i| buf.chars.get(i)).copied();
        // Typing the closer that is already there steps over it.
        if matches!(c, ')' | ']' | '}' | '"' | '`') && next == Some(c) {
            buf.cursor += 1;
            return;
        }
        if let Some(close) = closer(c) {
            let quote = c == '"' || c == '`';
            let word_next = next.is_some_and(is_word);
            let word_prev = prev.is_some_and(is_word);
            if !word_next && !(quote && word_prev) && !(quote && inside_string(buf, c)) {
                let at = buf.cursor;
                buf.insert(at, &format!("{c}{close}"));
                buf.cursor = at + 1;
                return;
            }
        }
        let at = buf.cursor;
        buf.insert(at, &c.to_string());
    }

    fn newline(&mut self, buf: &mut Buffer) {
        self.delete_selection(buf);
        let indent = buf.indent_of(buf.cursor).min(buf.cursor - buf.line_start(buf.cursor));
        let before = buf.cursor.checked_sub(1).and_then(|i| buf.chars.get(i)).copied();
        let after = buf.chars.get(buf.cursor).copied();
        let opens = matches!(before, Some('{' | '(' | '['));
        let pad = " ".repeat(indent);
        let at = buf.cursor;
        if opens && matches!((before, after), (Some('{'), Some('}')) | (Some('('), Some(')')) | (Some('['), Some(']')))
        {
            let inner = " ".repeat(indent + INDENT);
            buf.insert(at, &format!("\n{inner}\n{pad}"));
            buf.cursor = at + 1 + inner.len();
            // `insert` moved the cursor to the end; put it on the middle line.
        } else if opens {
            buf.insert(at, &format!("\n{}", " ".repeat(indent + INDENT)));
        } else {
            buf.insert(at, &format!("\n{pad}"));
        }
    }

    fn tab(&mut self, buf: &mut Buffer) {
        if let Some(anchor) = self.anchor
            && buf.position(anchor).0 != buf.position(buf.cursor).0
        {
            self.shift_lines(buf, true);
            return;
        }
        self.delete_selection(buf);
        let column = buf.cursor - buf.line_start(buf.cursor);
        let spaces = INDENT - column % INDENT;
        let at = buf.cursor;
        buf.insert(at, &" ".repeat(spaces));
    }

    fn unindent(&mut self, buf: &mut Buffer) {
        self.shift_lines(buf, false);
    }

    /// The lines the selection (or the cursor) touches, as (first, last).
    fn touched_lines(&self, buf: &Buffer) -> (usize, usize) {
        let a = self.anchor.unwrap_or(buf.cursor);
        let (from, to) = (a.min(buf.cursor), a.max(buf.cursor));
        let (first, _) = buf.position(from);
        let (mut last, column) = buf.position(to);
        // A selection that ends at the start of a line does not touch it.
        if to > from && column == 0 && last > first {
            last -= 1;
        }
        (first, last)
    }

    fn shift_lines(&mut self, buf: &mut Buffer, right: bool) {
        let (first, last) = self.touched_lines(buf);
        let anchor_line = self.anchor.map(|a| buf.position(a));
        let cursor_line = buf.position(buf.cursor);
        let mut deltas = vec![0isize; last - first + 1];
        for line in first..=last {
            let start = buf.offset(line, 0);
            if right {
                if buf.chars.get(start).is_some_and(|c| *c != '\n') {
                    buf.chars.splice(start..start, std::iter::repeat_n(' ', INDENT));
                    deltas[line - first] = INDENT as isize;
                }
            } else {
                let spaces =
                    buf.chars[start..].iter().take(INDENT).take_while(|c| **c == ' ').count();
                if spaces > 0 {
                    buf.chars.drain(start..start + spaces);
                    deltas[line - first] = -(spaces as isize);
                }
            }
        }
        let fix = |(line, column): (usize, usize)| {
            let delta = if (first..=last).contains(&line) { deltas[line - first] } else { 0 };
            (line, (column as isize + delta).max(0) as usize)
        };
        let (cl, cc) = fix(cursor_line);
        buf.cursor = buf.offset(cl, cc);
        if let Some(pos) = anchor_line {
            let (al, ac) = fix(pos);
            self.anchor = Some(buf.offset(al, ac));
        }
    }

    fn backspace(&mut self, buf: &mut Buffer) {
        if self.delete_selection(buf) {
            return;
        }
        let at = buf.cursor;
        if at == 0 {
            return;
        }
        let prev = buf.chars[at - 1];
        let next = buf.chars.get(at).copied();
        if closer(prev).is_some() && closer(prev) == next {
            buf.remove(at - 1, at + 1);
            return;
        }
        // Only spaces before the cursor: back to the previous tab stop.
        let start = buf.line_start(at);
        if prev == ' ' && buf.chars[start..at].iter().all(|c| *c == ' ') {
            let column = at - start;
            let back = match column % INDENT {
                0 => INDENT,
                r => r,
            };
            buf.remove(at - back, at);
            return;
        }
        buf.remove(at - 1, at);
    }

    fn delete_forward(&mut self, buf: &mut Buffer) {
        if self.delete_selection(buf) {
            return;
        }
        let at = buf.cursor;
        if at < buf.len() {
            buf.remove(at, at + 1);
        }
    }

    fn toggle_comment(&mut self, buf: &mut Buffer) {
        let (first, last) = self.touched_lines(buf);
        let comment = |buf: &Buffer, line: usize| -> (usize, bool) {
            let start = buf.offset(line, 0);
            let at = start + buf.indent_of(start);
            let is = buf.chars[at..].starts_with(&['/', '/']);
            (at, is)
        };
        let blank = |buf: &Buffer, line: usize| {
            let start = buf.offset(line, 0);
            buf.line_end(start) == start + buf.indent_of(start)
        };
        let all_commented = (first..=last)
            .filter(|l| !blank(buf, *l))
            .all(|l| comment(buf, l).1);
        let cursor_pos = buf.position(buf.cursor);
        let mut shift = 0isize;
        for line in first..=last {
            if blank(buf, line) {
                continue;
            }
            let (at, is) = comment(buf, line);
            let changed = if all_commented && is {
                let n = if buf.chars.get(at + 2) == Some(&' ') { 3 } else { 2 };
                buf.chars.drain(at..at + n);
                -(n as isize)
            } else if !all_commented {
                buf.chars.splice(at..at, "// ".chars());
                3
            } else {
                0
            };
            if line == cursor_pos.0 {
                shift = changed;
            }
        }
        buf.cursor = buf.offset(cursor_pos.0, (cursor_pos.1 as isize + shift).max(0) as usize);
        self.anchor = None;
    }

    fn delete_line(&mut self, buf: &mut Buffer) {
        let (first, last) = self.touched_lines(buf);
        let from = buf.offset(first, 0);
        let mut to = buf.line_end(buf.offset(last, 0));
        if to < buf.len() {
            to += 1;
        }
        let column = buf.position(buf.cursor).1;
        buf.remove(from, to);
        buf.cursor = buf.offset(first, column);
        self.anchor = None;
    }

    fn duplicate_line(&mut self, buf: &mut Buffer) {
        let (first, last) = self.touched_lines(buf);
        let from = buf.offset(first, 0);
        let to = buf.line_end(buf.offset(last, 0));
        let text = buf.slice(from, to);
        let column = buf.position(buf.cursor).1;
        let line = buf.position(buf.cursor).0;
        buf.chars.splice(to..to, format!("\n{text}").chars());
        let moved = last - first + 1;
        buf.cursor = buf.offset(line + moved, column);
        self.anchor = None;
    }

    // ---------------------------------------------------------------- find

    /// Finds `last_find` after the cursor (or before it).
    fn find(&mut self, field: &mut TextField, forward: bool) {
        let needle: Vec<char> = self.last_find.chars().flat_map(char::to_lowercase).collect();
        if needle.is_empty() {
            self.note.clear();
            return;
        }
        let buf = Buffer::of(field);
        let hay: Vec<char> = buf.chars.iter().flat_map(|c| c.to_lowercase()).collect();
        if hay.len() != buf.chars.len() {
            // Case folding changed the length (rare): search as typed.
            self.note = "No match".into();
            return;
        }
        let at = |i: usize| hay[i..].starts_with(&needle);
        let last = hay.len().saturating_sub(needle.len());
        let all: Vec<usize> = (0..=last).filter(|i| hay.len() >= needle.len() && at(*i)).collect();
        if all.is_empty() {
            self.note = "No match".into();
            return;
        }
        let from = self.selection(field).map_or(buf.cursor, |(a, b)| if forward { b } else { a });
        let found = if forward {
            all.iter().find(|i| **i >= from).or(all.first())
        } else {
            all.iter().rev().find(|i| **i + needle.len() <= from).or(all.last())
        };
        if let Some(&start) = found {
            self.anchor = Some(start);
            let mut moved = buf;
            moved.cursor = start + needle.len();
            moved.store(field);
            let index = all.iter().position(|i| *i == start).unwrap_or(0) + 1;
            self.note = format!("Match {index} of {}", all.len());
        }
    }

    /// F8 / Shift+F8: the next or the previous error.
    fn next_error(&mut self, field: &mut TextField, forward: bool) {
        if self.errors.is_empty() {
            self.note = "No errors".into();
            return;
        }
        let mut buf = Buffer::of(field);
        let line = buf.position(buf.cursor).0;
        let mut lines: Vec<usize> = self.errors.iter().map(|(l, _)| *l).collect();
        lines.sort_unstable();
        lines.dedup();
        let target = if forward {
            lines.iter().find(|l| **l > line).or(lines.first())
        } else {
            lines.iter().rev().find(|l| **l < line).or(lines.last())
        };
        if let Some(&l) = target {
            buf.cursor = buf.offset(l, 0) + buf.indent_of(buf.offset(l, 0));
            buf.store(field);
            self.anchor = None;
            self.popup = None;
            if let Some((_, message)) = self.errors.iter().find(|(el, _)| *el == l) {
                self.note = format!("Line {}: {message}", l + 1);
            }
        }
    }

    /// The error on the cursor's line, for the bottom row.
    pub fn error_here(&self, field: &TextField) -> Option<&str> {
        let line = Buffer::of(field).position(field.cursor()).0;
        self.errors.iter().find(|(l, _)| *l == line).map(|(_, m)| m.as_str())
    }

    // ----------------------------------------------------------- completion

    fn refresh_popup(&mut self, field: &TextField, typing: bool) {
        let buf = Buffer::of(field);
        let before = buf.cursor.checked_sub(1).and_then(|i| buf.chars.get(i)).copied();
        let open = self.popup.is_some();
        if !self.auto_complete && !open {
            return;
        }
        let word_char = before.is_some_and(|c| is_word(c) || c == '.');
        if !word_char {
            self.popup = None;
            return;
        }
        // A list opens by itself after two characters, or after a dot.
        let start = word_start(&buf, buf.cursor);
        let prefix_len = buf.cursor - start;
        let after_dot = start > 0 && buf.chars[start - 1] == '.' || before == Some('.');
        if !open && typing && prefix_len < 2 && !after_dot {
            return;
        }
        self.popup = self.complete(&buf, false);
    }

    fn accept(&mut self, field: &mut TextField) {
        let Some(popup) = self.popup.take() else { return };
        let Some(item) = popup.items.get(popup.selected) else { return };
        let mut buf = Buffer::of(field);
        let snapshot_buf = Buffer { chars: buf.chars.clone(), cursor: buf.cursor };
        self.snapshot(&snapshot_buf, Change::Other);
        let end = word_end(&buf, buf.cursor).max(buf.cursor);
        let from = popup.from.min(buf.cursor);
        buf.chars.drain(from..end);
        buf.cursor = from;
        let in_string = inside_string_at(&buf, from);
        let call = item.insert.ends_with("()");
        let next_is_paren = buf.chars.get(from) == Some(&'(');
        if call && !in_string && !next_is_paren {
            // `name()` with the cursor between the parentheses, or after
            // them for a function without arguments.
            let has_args = item.detail.contains('(') && !item.detail.contains("()");
            let name: String = item.insert.trim_end_matches("()").to_owned();
            buf.insert(from, &format!("{name}()"));
            buf.cursor = from + name.chars().count() + if has_args { 1 } else { 2 };
        } else {
            let name: String = item.insert.trim_end_matches("()").to_owned();
            buf.insert(from, &name);
            buf.cursor = from + name.chars().count();
        }
        buf.store(field);
        self.anchor = None;
        self.note.clear();
        self.last_change = Change::Other;
    }

    /// The proposals for the word at the cursor (`None`: nothing fits).
    fn complete(&self, buf: &Buffer, forced: bool) -> Option<Popup> {
        let start = word_start(buf, buf.cursor);
        let prefix: String = buf.slice(start, buf.cursor);
        let after_dot = start > 0 && buf.chars[start - 1] == '.';
        let in_string = inside_string_at(buf, start);
        let mut items: Vec<(u8, Completion)> = Vec::new();
        let low = prefix.to_lowercase();
        let rank = |name: &str| -> Option<u8> {
            let lower = name.to_lowercase();
            if low.is_empty() {
                Some(2)
            } else if lower == low {
                Some(0)
            } else if lower.starts_with(&low) {
                Some(1)
            } else if subsequence(&lower, &low) {
                Some(3)
            } else {
                None
            }
        };
        if in_string {
            // Inside "..." only the name of a function of a plugin, after
            // call_api(.
            let line_start = buf.line_start(start);
            let before = buf.slice(line_start, start);
            if before.trim_end_matches(['"', '\'']).trim_end().ends_with("call_api(") {
                let name_start = start.saturating_sub(0);
                for entry in self.vocabulary.iter().filter(|e| e.kind == EntryKind::PluginFunction)
                {
                    if let Some(r) = rank(&entry.name) {
                        items.push((r, completion_of(entry, true)));
                    }
                }
                let _ = name_start;
            }
        } else if after_dot {
            for entry in self.vocabulary.iter().filter(|e| e.kind == EntryKind::Method) {
                if let Some(r) = rank(&entry.name) {
                    items.push((r, completion_of(entry, false)));
                }
            }
        } else {
            if prefix.is_empty() && !forced {
                return None;
            }
            for entry in self.vocabulary.iter().filter(|e| {
                matches!(
                    e.kind,
                    EntryKind::Function | EntryKind::Keyword | EntryKind::Constant | EntryKind::Object
                )
            }) {
                if let Some(r) = rank(&entry.name) {
                    items.push((r, completion_of(entry, false)));
                }
            }
            for name in script_names(buf, start) {
                if name != prefix
                    && let Some(r) = rank(&name)
                {
                    items.push((
                        r,
                        Completion {
                            label: name.clone(),
                            insert: name,
                            detail: "in this script".into(),
                            summary: String::new(),
                        },
                    ));
                }
            }
        }
        items.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.label.len().cmp(&b.1.label.len())).then(a.1.label.cmp(&b.1.label)));
        items.dedup_by(|a, b| a.1.label == b.1.label);
        // Only the word itself: nothing left to offer.
        if items.len() == 1 && items[0].1.label == prefix && !forced {
            return None;
        }
        items.truncate(POPUP_MAX);
        if items.is_empty() {
            return None;
        }
        Some(Popup { items: items.into_iter().map(|(_, c)| c).collect(), selected: 0, from: start })
    }

    /// The function being called at the cursor, with the argument that is
    /// being written.
    pub fn signature(&self, field: &TextField) -> Option<Signature> {
        let buf = Buffer::of(field);
        let (name, argument) = call_at(&buf)?;
        let entry = self
            .vocabulary
            .iter()
            .filter(|e| matches!(e.kind, EntryKind::Function | EntryKind::Method | EntryKind::PluginFunction))
            .find(|e| e.name == name || e.name.rsplit('.').next() == Some(name.as_str()) && e.kind == EntryKind::Method)?;
        let text = entry.signature.clone();
        let current = parameter_range(&text, argument);
        Some(Signature { text, current, summary: entry.summary.clone() })
    }
}

fn completion_of(entry: &Entry, plugin_name: bool) -> Completion {
    let call = matches!(entry.kind, EntryKind::Function | EntryKind::Method);
    Completion {
        label: entry.name.clone(),
        insert: if call && !plugin_name { format!("{}()", entry.name) } else { entry.name.clone() },
        detail: if entry.signature.is_empty() {
            entry.kind.word().to_owned()
        } else {
            entry.signature.clone()
        },
        summary: entry.summary.clone(),
    }
}

fn subsequence(haystack: &str, needle: &str) -> bool {
    let mut it = haystack.chars();
    needle.chars().all(|n| it.any(|h| h == n))
}

fn word_start(buf: &Buffer, at: usize) -> usize {
    let mut i = at.min(buf.len());
    while i > 0 && is_word(buf.chars[i - 1]) {
        i -= 1;
    }
    i
}

fn word_end(buf: &Buffer, at: usize) -> usize {
    let mut i = at.min(buf.len());
    while i < buf.len() && is_word(buf.chars[i]) {
        i += 1;
    }
    i
}

fn word_left(buf: &Buffer) -> usize {
    let mut i = buf.cursor;
    while i > 0 && !is_word(buf.chars[i - 1]) {
        i -= 1;
    }
    while i > 0 && is_word(buf.chars[i - 1]) {
        i -= 1;
    }
    i
}

fn word_right(buf: &Buffer) -> usize {
    let mut i = buf.cursor;
    while i < buf.len() && !is_word(buf.chars[i]) {
        i += 1;
    }
    while i < buf.len() && is_word(buf.chars[i]) {
        i += 1;
    }
    i
}

/// Whether the cursor is inside a string started on its line with `quote`.
fn inside_string(buf: &Buffer, quote: char) -> bool {
    let start = buf.line_start(buf.cursor);
    buf.chars[start..buf.cursor].iter().filter(|c| **c == quote).count() % 2 == 1
}

/// Whether `at` is inside a "..." on its line.
fn inside_string_at(buf: &Buffer, at: usize) -> bool {
    let start = buf.line_start(at);
    let mut open = false;
    let mut i = start;
    while i < at.min(buf.len()) {
        match buf.chars[i] {
            '\\' => i += 1,
            '"' => open = !open,
            _ => {}
        }
        i += 1;
    }
    open
}

/// The names the script defines before `at`: `let x`, `const X`, `fn name`,
/// the parameters of a `fn`, the variable of a `for`, `catch (e)`.
fn script_names(buf: &Buffer, at: usize) -> Vec<String> {
    let text: String = buf.chars[..at.min(buf.len())].iter().collect();
    let mut names: Vec<String> = Vec::new();
    let mut add = |name: &str| {
        if !name.is_empty()
            && !name.chars().next().is_some_and(|c| c.is_ascii_digit())
            && !names.iter().any(|n| n == name)
        {
            names.push(name.to_owned());
        }
    };
    for line in text.lines() {
        let line = line.split("//").next().unwrap_or("");
        let words: Vec<&str> =
            line.split(|c: char| !is_word(c)).filter(|w| !w.is_empty()).collect();
        for (i, word) in words.iter().enumerate() {
            match *word {
                "let" | "const" | "fn" | "for" | "catch" => {
                    if let Some(next) = words.get(i + 1) {
                        add(next);
                    }
                    if *word == "for"
                        && let Some(&"in") = words.get(i + 2)
                    {
                        continue;
                    }
                    if *word == "for"
                        && let Some(second) = words.get(i + 2)
                        && *second != "in"
                    {
                        add(second);
                    }
                    if *word == "fn" {
                        for param in words.iter().skip(i + 2) {
                            add(param);
                        }
                    }
                }
                _ => {}
            }
        }
    }
    names
}

/// The function called at the cursor and which argument (from 0) is being
/// written: scans back to the unmatched `(`.
fn call_at(buf: &Buffer) -> Option<(String, usize)> {
    let mut depth = 0usize;
    let mut commas = 0usize;
    let mut i = buf.cursor;
    let line_floor = {
        // Calls may span lines, but stop at a blank line.
        let mut j = buf.cursor;
        let mut lines = 0;
        while j > 0 && lines < 12 {
            j -= 1;
            if buf.chars[j] == '\n' {
                lines += 1;
            }
        }
        j
    };
    while i > line_floor {
        i -= 1;
        match buf.chars[i] {
            ')' | ']' | '}' => depth += 1,
            '[' | '{' if depth == 0 => return None,
            '[' | '{' => depth -= 1,
            '(' if depth > 0 => depth -= 1,
            '(' => {
                let end = i;
                let start = word_start(buf, end);
                if start == end {
                    return None;
                }
                return Some((buf.slice(start, end), commas));
            }
            ',' if depth == 0 => commas += 1,
            _ => {}
        }
    }
    None
}

/// The characters of the `index`th parameter in a signature like
/// `name(a: T, b?: U) -> R`.
fn parameter_range(signature: &str, index: usize) -> Option<(usize, usize)> {
    let chars: Vec<char> = signature.chars().collect();
    let open = chars.iter().position(|c| *c == '(')?;
    let mut depth = 0usize;
    let mut start = open + 1;
    let mut n = 0;
    for (i, c) in chars.iter().enumerate().skip(open + 1) {
        match c {
            '(' | '[' | '{' | '<' => depth += 1,
            ')' if depth == 0 => {
                return (n == index).then_some((trim_start(&chars, start), trim_end(&chars, start, i)))
                    .filter(|(a, b)| a < b);
            }
            ')' | ']' | '}' | '>' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                if n == index {
                    return Some((trim_start(&chars, start), trim_end(&chars, start, i)))
                        .filter(|(a, b)| a < b);
                }
                n += 1;
                start = i + 1;
            }
            _ => {}
        }
    }
    None
}

fn trim_start(chars: &[char], from: usize) -> usize {
    let mut i = from;
    while i < chars.len() && chars[i] == ' ' {
        i += 1;
    }
    i
}

fn trim_end(chars: &[char], from: usize, to: usize) -> usize {
    let mut i = to;
    while i > from && chars[i - 1] == ' ' {
        i -= 1;
    }
    i
}

#[cfg(test)]
mod tests;
