//! The text window: View (F3), Edit (F4) and New text file in one window.
//!
//! The window owns a [`Buffer`], the facts needed to write the file back
//! exactly as it was read (encoding, line endings, final newline) and what it
//! read from disk (a fingerprint), so that saving never overwrites a change
//! made elsewhere without asking. Keys and drawing are shared by the terminal
//! and the window; this module has no input/output of its own: the app reads
//! and writes the file and calls [`TextWindow::key`] and [`TextWindow::view`].

use pnxr_preview::rich::{Line as Tinted, Span, Style, Tone};
use pnxr_preview::syntax::{self, Language};
use pnxr_vfs::VfsPath;
use serde::Serialize;

use crate::input::KeyPress;
use crate::textcodec::{self, Decoded, Encoding, LineEnding};
use crate::textedit::{Buffer, Move, Pos};
use pnxr_config::Key;

/// The biggest file the editor opens for writing (bytes).
pub const EDIT_LIMIT: usize = 4 * 1024 * 1024;

/// Most lines coloured while editing (colouring runs again after a change).
const TINT_LINES: usize = 20_000;

/// What the file looked like when it was read: its size and a hash of its
/// bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fingerprint {
    /// Size in bytes.
    pub len: u64,
    /// BLAKE3 of the bytes, in hex.
    pub hash: String,
}

impl Fingerprint {
    /// The fingerprint of `bytes`.
    pub fn of(bytes: &[u8]) -> Self {
        let mut hasher = pnxr_hash::Hasher::new(pnxr_vfs::HashAlgorithm::Blake3);
        hasher.update(bytes);
        Fingerprint { len: bytes.len() as u64, hash: hasher.finish_hex() }
    }
}

/// What the window is for right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Reading: the keys move, nothing changes.
    View,
    /// Typing.
    Edit,
}

/// A question on the bottom line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Prompt {
    /// Ctrl+F: the text to find.
    Find(String),
    /// Ctrl+G: the line to go to.
    Goto(String),
    /// Esc with changes: Save / Discard / Cancel.
    Leave,
    /// The file changed on disk since it was read: Overwrite / Reload /
    /// Save as / Cancel.
    Conflict,
    /// Save as: the new name.
    SaveAs(String),
}

/// What the app should do after a key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Nothing more.
    Stay,
    /// Close the window.
    Close,
    /// Write the file (the flag: whatever is on disk may be replaced).
    Save {
        /// The user chose to overwrite a changed file.
        overwrite: bool,
    },
    /// Write the text to a new name in the same folder.
    SaveAs(String),
    /// Read the file again, dropping the changes.
    Reload,
    /// Show the hex dump instead (the old viewer).
    Hex,
    /// Show the help.
    Help,
    /// Put this text on the clipboard.
    Copy(String),
    /// Ask the clipboard for text to paste.
    Paste,
}

/// The list of words offered while typing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Popup {
    /// What is offered: the word and a few words about it.
    pub items: Vec<(String, String)>,
    /// The one chosen.
    pub selected: usize,
    /// How many characters before the cursor the word starts.
    pub prefix: usize,
}

/// One offered word as the window draws it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CompletionRow {
    /// The word.
    pub label: String,
    /// What it is.
    pub detail: String,
    /// The one chosen.
    pub selected: bool,
}

/// The window.
#[derive(Debug, Clone)]
pub struct TextWindow {
    /// The file (`None` while it is a new file that has no name yet).
    pub path: Option<VfsPath>,
    /// The folder a new file goes to.
    pub folder: Option<VfsPath>,
    /// The name typed for a new file.
    pub name: String,
    /// The keyboard is in the name (a new file), not in the text.
    pub in_name: bool,
    /// The text.
    pub buffer: Buffer,
    /// How the bytes were read, and are written.
    pub encoding: Encoding,
    /// The line ending.
    pub ending: LineEnding,
    /// There were several kinds of line endings; they are written as one.
    pub mixed: bool,
    /// Whether the last line ends with a line ending.
    pub final_newline: bool,
    /// Reading or typing.
    pub mode: Mode,
    /// Why the file cannot be edited, when it cannot.
    pub read_only: Option<String>,
    /// The window was opened in Edit (F4, New): Esc closes it instead of
    /// going back to View.
    pub opened_editing: bool,
    /// First visible row.
    pub scroll: usize,
    /// First visible column (screen cells).
    pub hscroll: usize,
    /// Columns per tab stop.
    pub tab_width: usize,
    /// Show line numbers.
    pub numbers: bool,
    /// The language the text is coloured as.
    pub language: Option<Language>,
    /// What was read from disk, to notice changes made meanwhile.
    pub fingerprint: Option<Fingerprint>,
    /// The question on the bottom line.
    pub prompt: Option<Prompt>,
    /// The last text searched for.
    pub needle: String,
    /// A line of news for the footer (saved, not found, an error).
    pub notice: String,
    /// The notice is an error.
    pub notice_error: bool,
    /// The window is a field of a form (a script): no name, no file; the
    /// form handles Esc and saving.
    pub embedded: bool,
    /// What is wrong with the text, found by the language's own check (a
    /// script): shown in the footer while there is no other news.
    pub problem: Option<String>,
    /// A hash of the text that was last checked.
    pub checked: u64,
    /// Words to offer while typing (a name and what it is): the functions of
    /// a script.
    pub vocabulary: Vec<(String, String)>,
    /// Offer words by themselves after two characters.
    pub auto_complete: bool,
    /// The words offered now.
    pub popup: Option<Popup>,
    /// A save is running.
    pub saving: bool,
    /// Close the window when the save that is running succeeds (Esc, then
    /// "save").
    pub leave_after_save: bool,
    /// Rows and columns of the text area, as drawn last.
    pub rows: usize,
    /// Columns of the text area.
    pub cols: usize,
    tint: Option<(u64, Vec<Tinted>)>,
}

impl TextWindow {
    /// A window on a file that was read.
    pub fn open(
        path: VfsPath,
        decoded: Decoded,
        fingerprint: Fingerprint,
        edit: bool,
        read_only: Option<String>,
        tab_width: usize,
    ) -> Self {
        let name = path.file_name().unwrap_or("").to_owned();
        let language = Language::of(&name, decoded.lines.first().map_or("", String::as_str));
        let editing = edit && read_only.is_none();
        TextWindow {
            path: Some(path),
            folder: None,
            name,
            in_name: false,
            buffer: Buffer::new(decoded.lines),
            encoding: decoded.encoding,
            ending: decoded.ending,
            mixed: decoded.mixed,
            final_newline: decoded.final_newline,
            mode: if editing { Mode::Edit } else { Mode::View },
            read_only,
            opened_editing: editing,
            scroll: 0,
            hscroll: 0,
            tab_width: tab_width.max(1),
            numbers: true,
            language,
            fingerprint: Some(fingerprint),
            prompt: None,
            needle: String::new(),
            notice: String::new(),
            notice_error: false,
            embedded: false,
            vocabulary: Vec::new(),
            auto_complete: true,
            popup: None,
            problem: None,
            checked: 0,
            saving: false,
            leave_after_save: false,
            rows: 20,
            cols: 80,
            tint: None,
        }
    }

    /// A new text file for `folder`.
    pub fn new_file(folder: VfsPath, tab_width: usize) -> Self {
        let mut w = TextWindow::open(
            folder.clone(),
            Decoded {
                lines: vec![String::new()],
                encoding: Encoding::Utf8,
                ending: if cfg!(windows) { LineEnding::Crlf } else { LineEnding::Lf },
                mixed: false,
                final_newline: true,
            },
            Fingerprint::of(b""),
            true,
            None,
            tab_width,
        );
        w.path = None;
        w.folder = Some(folder);
        w.name = String::new();
        w.in_name = true;
        w.fingerprint = None;
        w.language = None;
        w
    }

    /// A window that is a field of a form: `text` in `language`, edited at
    /// once.
    pub fn embedded(text: &str, language: Option<Language>, tab_width: usize) -> Self {
        let lines: Vec<String> = text.split('\n').map(str::to_owned).collect();
        let mut w = TextWindow::new_file(
            VfsPath::from_local(std::env::temp_dir())
                .unwrap_or_else(|_| unreachable!("a temp folder")),
            tab_width,
        );
        w.buffer = Buffer::new(lines);
        w.embedded = true;
        w.in_name = false;
        w.folder = None;
        w.language = language;
        w
    }

    /// How many lines the text has.
    pub fn line_count(&self) -> usize {
        self.buffer.lines().len()
    }

    /// The text, lines joined with `\n`.
    pub fn text(&self) -> String {
        self.buffer.lines().join("\n")
    }

    /// The window shows a file that does not exist yet.
    pub fn is_new(&self) -> bool {
        self.path.is_none() && !self.embedded
    }

    /// Unsaved changes (a new file with only a name counts when it has text).
    pub fn is_dirty(&self) -> bool {
        self.buffer.is_dirty()
    }

    /// Replaces the file's content with what was read again.
    pub fn reload(&mut self, decoded: Decoded, fingerprint: Fingerprint) {
        let scroll = self.scroll;
        self.buffer = Buffer::new(decoded.lines);
        self.encoding = decoded.encoding;
        self.ending = decoded.ending;
        self.mixed = decoded.mixed;
        self.final_newline = decoded.final_newline;
        self.fingerprint = Some(fingerprint);
        self.prompt = None;
        self.tint = None;
        self.scroll = scroll.min(self.buffer.line_count().saturating_sub(1));
        self.notice = "Reloaded from disk".into();
        self.notice_error = false;
    }

    /// The bytes to write, or why they cannot be written.
    pub fn bytes(&self) -> Result<Vec<u8>, String> {
        // A new file with no text is an empty file, not one empty line.
        if self.is_new()
            && self.buffer.lines().iter().all(String::is_empty)
            && self.buffer.line_count() == 1
        {
            return Ok(Vec::new());
        }
        textcodec::encode(self.buffer.lines(), self.encoding, self.ending, self.final_newline)
            .map_err(|e| e.to_string())
    }

    /// The save finished: the text is what is on disk now.
    pub fn saved(&mut self, fingerprint: Fingerprint, path: Option<VfsPath>) {
        self.saving = false;
        self.buffer.mark_saved();
        self.fingerprint = Some(fingerprint);
        if let Some(path) = path {
            self.name = path.file_name().unwrap_or("").to_owned();
            self.language =
                Language::of(&self.name, self.buffer.lines().first().map_or("", String::as_str));
            self.path = Some(path);
            self.in_name = false;
            self.tint = None;
        }
        self.prompt = None;
        self.notice = "Saved".into();
        self.notice_error = false;
    }

    /// Says something in the footer.
    pub fn say(&mut self, text: impl Into<String>, error: bool) {
        self.notice = text.into();
        self.notice_error = error;
    }

    /// The comment marker of the language, for Ctrl+/.
    fn comment_prefix(&self) -> &'static str {
        match self.language {
            Some(Language::Bash | Language::Python | Language::Yaml) => "#",
            Some(Language::Sql) => "--",
            Some(Language::Xml | Language::Html | Language::Json) => "",
            Some(Language::Rust | Language::TypeScript | Language::Rhai) | None => "//",
        }
    }

    /// Switches to Edit when the file allows it.
    fn start_editing(&mut self) {
        match &self.read_only {
            Some(why) => {
                let text = format!("Cannot edit: {why}");
                self.say(text, true);
            }
            None => {
                self.mode = Mode::Edit;
                self.notice.clear();
            }
        }
    }

    /// Keeps the cursor on screen.
    fn follow_cursor(&mut self) {
        let rows = self.rows.max(1);
        let c = self.buffer.cursor();
        if c.line < self.scroll {
            self.scroll = c.line;
        } else if c.line >= self.scroll + rows {
            self.scroll = c.line + 1 - rows;
        }
        let x = self.display_col(c.line, c.col);
        let width = self.cols.max(4);
        if x < self.hscroll {
            self.hscroll = x;
        } else if x + 1 > self.hscroll + width {
            self.hscroll = x + 1 - width;
        }
    }

    /// The screen column of character `col` of `line` (tabs expanded).
    pub fn display_col(&self, line: usize, col: usize) -> usize {
        let mut x = 0;
        for c in self.buffer.lines()[line].chars().take(col) {
            x += if c == '\t' { self.tab_width - x % self.tab_width } else { cells(c) };
        }
        x
    }

    /// The character of `line` at screen column `x`.
    pub fn col_at(&self, line: usize, x: usize) -> usize {
        let mut at = 0;
        let mut col = 0;
        for c in self.buffer.lines()[line].chars() {
            let w = if c == '\t' { self.tab_width - at % self.tab_width } else { cells(c) };
            if x < at + w.max(1) && x >= at + w / 2 + w % 2 {
                return col + 1;
            }
            if x < at + w.max(1) {
                return col;
            }
            at += w;
            col += 1;
        }
        col
    }

    /// A click (row and column on screen) puts the cursor there.
    pub fn click(&mut self, row: usize, x: usize, select: bool) {
        let line = (self.scroll + row).min(self.buffer.line_count() - 1);
        let col = self.col_at(line, x + self.hscroll);
        self.buffer.set_cursor(Pos::new(line, col), select);
    }

    /// The wheel or a scroll bar moves the text.
    pub fn scroll_by(&mut self, rows: isize) {
        let last = self.buffer.line_count().saturating_sub(1);
        self.scroll = self.scroll.saturating_add_signed(rows).min(last);
    }

    /// Text pasted from the clipboard.
    pub fn paste(&mut self, text: &str) {
        if self.mode == Mode::Edit && !self.in_name {
            self.buffer.insert(text);
            self.follow_cursor();
        } else if self.in_name {
            self.name.push_str(text.lines().next().unwrap_or(""));
        }
    }

    /// One key.
    pub fn key(&mut self, press: &KeyPress) -> Outcome {
        self.notice.clear();
        if self.prompt.is_some() {
            return self.prompt_key(press);
        }
        let chord = press.chord;
        let (ctrl, shift) = (chord.ctrl, chord.shift);
        if chord.alt {
            return Outcome::Stay;
        }
        if chord.key == Key::F(1) {
            return Outcome::Help;
        }
        // The name of a new file.
        if self.in_name {
            return self.name_key(press);
        }
        match (chord.key, ctrl, shift) {
            (Key::Char('f'), true, false) => {
                self.prompt = Some(Prompt::Find(self.needle.clone()));
                return Outcome::Stay;
            }
            (Key::Char('g'), true, false) => {
                self.prompt = Some(Prompt::Goto(String::new()));
                return Outcome::Stay;
            }
            (Key::F(3), false, false) if self.mode == Mode::View => return Outcome::Close,
            (Key::F(3), false, false) => {
                if !self.needle.is_empty() {
                    self.find(true);
                }
                return Outcome::Stay;
            }
            (Key::F(3), false, true) => {
                if !self.needle.is_empty() {
                    self.find(false);
                }
                return Outcome::Stay;
            }
            (Key::F(2), false, false) => {
                self.numbers = !self.numbers;
                return Outcome::Stay;
            }
            (Key::Char('c'), true, _) => {
                return self.buffer.selected_text().map_or(Outcome::Stay, Outcome::Copy);
            }
            _ => {}
        }
        if self.mode == Mode::Edit && self.popup.is_some() && self.popup_key(press) {
            self.follow_cursor();
            return Outcome::Stay;
        }
        let out = if self.mode == Mode::View { self.view_key(press) } else { self.edit_key(press) };
        if self.mode == Mode::Edit && !self.vocabulary.is_empty() {
            self.refresh_popup(press);
        }
        self.follow_cursor();
        out
    }

    /// Writes `text` at the cursor (a name chosen from a list).
    pub fn insert_text(&mut self, text: &str) {
        self.buffer.insert(text);
        self.popup = None;
        self.follow_cursor();
    }

    /// A key while words are offered: Up and Down choose, Tab and Enter
    /// take the word, Esc puts the list away. `true` when it was one of them.
    fn popup_key(&mut self, press: &KeyPress) -> bool {
        let Some(popup) = self.popup.as_mut() else { return false };
        match press.plain() {
            Some(Key::Up) => popup.selected = popup.selected.saturating_sub(1),
            Some(Key::Down) => popup.selected = (popup.selected + 1).min(popup.items.len() - 1),
            Some(Key::Tab | Key::Enter) => {
                if let Some(popup) = self.popup.take()
                    && let Some((word, _)) = popup.items.get(popup.selected)
                {
                    for _ in 0..popup.prefix {
                        self.buffer.backspace();
                    }
                    self.buffer.insert(word);
                }
            }
            Some(Key::Esc) => self.popup = None,
            _ => return false,
        }
        true
    }

    /// The word being typed: what to offer for it, after the key.
    fn refresh_popup(&mut self, press: &KeyPress) {
        let c = press.chord;
        let forced = c.ctrl && c.key == Key::Space;
        let typed = press.text.is_some_and(|t| is_word_char(t) && !c.ctrl);
        if !(forced
            || (self.auto_complete && typed)
            || (self.popup.is_some() && c.key == Key::Backspace))
        {
            self.popup = None;
            return;
        }
        let at = self.buffer.cursor();
        let line = self.buffer.lines().get(at.line).cloned().unwrap_or_default();
        let before: Vec<char> = line.chars().take(at.col).collect();
        let prefix: String = before
            .iter()
            .rev()
            .take_while(|c| is_word_char(**c))
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        if prefix.chars().count() < if forced { 1 } else { 2 } {
            self.popup = None;
            return;
        }
        let lower = prefix.to_lowercase();
        let mut items: Vec<(String, String)> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        // The words of the language and its functions, then those of the text.
        let own = self.own_words();
        for (word, detail) in self.vocabulary.iter().chain(own.iter()) {
            if word.to_lowercase().starts_with(&lower)
                && *word != prefix
                && seen.insert(word.clone())
            {
                items.push((word.clone(), detail.clone()));
            }
        }
        items.truncate(6);
        self.popup = (!items.is_empty()).then(|| Popup {
            items,
            selected: 0,
            prefix: prefix.chars().count(),
        });
    }

    /// The names the text defines itself (variables and functions).
    fn own_words(&self) -> Vec<(String, String)> {
        let mut words: Vec<String> = Vec::new();
        for line in self.buffer.lines() {
            let mut rest = line.trim_start();
            for key in ["let ", "const ", "fn "] {
                if let Some(after) = rest.strip_prefix(key) {
                    rest = after;
                    let name: String = rest.chars().take_while(|c| is_word_char(*c)).collect();
                    if name.chars().count() >= 3 && !words.contains(&name) {
                        words.push(name);
                    }
                    break;
                }
            }
        }
        words.into_iter().map(|w| (w, "in this script".to_owned())).collect()
    }

    fn view_key(&mut self, press: &KeyPress) -> Outcome {
        let c = press.chord;
        let page = self.rows.max(1);
        let ipage = page as isize;
        match (c.key, c.ctrl, c.shift, press.text) {
            (Key::Esc | Key::F(10), ..) | (_, _, _, Some('q')) if !c.ctrl => return Outcome::Close,
            (Key::F(4), false, false, _) | (_, _, _, Some('e')) if !c.ctrl => self.start_editing(),
            (_, _, _, Some('h')) if !c.ctrl => return Outcome::Hex,
            (_, _, _, Some('n')) if !c.ctrl && !self.needle.is_empty() => self.find(true),
            (_, _, _, Some('N')) if !c.ctrl && !self.needle.is_empty() => self.find(false),
            (Key::Up, false, false, _) => self.scroll_by(-1),
            (Key::Down, false, false, _) => self.scroll_by(1),
            (Key::PageUp, false, false, _) => self.scroll_by(-ipage),
            (Key::PageDown | Key::Space, false, false, _) => self.scroll_by(ipage),
            (Key::Left, false, false, _) => self.hscroll = self.hscroll.saturating_sub(4),
            (Key::Right, false, false, _) => self.hscroll += 4,
            (Key::Home, false, false, _) => {
                self.scroll = 0;
                self.hscroll = 0;
            }
            (Key::End, false, false, _) => {
                self.scroll = self.buffer.line_count().saturating_sub(page)
            }
            _ => {}
        }
        // The cursor follows the first visible row, so that F4 edits there.
        let line = self.scroll.min(self.buffer.line_count() - 1);
        self.buffer.set_cursor(Pos::new(line, 0), false);
        Outcome::Stay
    }

    fn edit_key(&mut self, press: &KeyPress) -> Outcome {
        let c = press.chord;
        let (ctrl, shift) = (c.ctrl, c.shift);
        let page = self.rows.max(1);
        let typed = press.text.filter(|t| !ctrl && !t.is_control());
        if let Some(t) = typed {
            self.buffer.insert(&t.to_string());
            return Outcome::Stay;
        }
        match (c.key, ctrl) {
            (Key::Esc, _) => {
                if self.is_dirty() {
                    self.prompt = Some(Prompt::Leave);
                } else if self.opened_editing {
                    return Outcome::Close;
                } else {
                    self.mode = Mode::View;
                }
            }
            (Key::Char('s'), true) => return self.save_request(false),
            (Key::Char('z'), true) if shift => {
                self.buffer.redo();
            }
            (Key::Char('z'), true) => {
                self.buffer.undo();
            }
            (Key::Char('y'), true) => {
                self.buffer.redo();
            }
            (Key::Char('x'), true) => {
                return self.buffer.cut().map_or(Outcome::Stay, Outcome::Copy);
            }
            (Key::Char('v'), true) => return Outcome::Paste,
            (Key::Char('a'), true) => self.buffer.select_all(),
            (Key::Char('/'), true) => {
                let prefix = self.comment_prefix();
                if !prefix.is_empty() {
                    self.buffer.toggle_comment(prefix);
                }
            }
            (Key::Enter, false) => self.buffer.newline(),
            (Key::Tab, false) if shift => self.buffer.indent("    ", true),
            (Key::Tab, false) => {
                if self.buffer.selection().is_some_and(|(a, b)| a.line != b.line) {
                    self.buffer.indent("    ", false);
                } else {
                    self.buffer.insert("    ");
                }
            }
            (Key::Backspace, _) => self.buffer.backspace(),
            (Key::Delete, _) => self.buffer.delete(),
            (Key::Left, true) => self.buffer.move_cursor(Move::WordLeft, shift),
            (Key::Right, true) => self.buffer.move_cursor(Move::WordRight, shift),
            (Key::Left, _) => self.buffer.move_cursor(Move::Left, shift),
            (Key::Right, _) => self.buffer.move_cursor(Move::Right, shift),
            (Key::Up, _) => self.buffer.move_cursor(Move::Up, shift),
            (Key::Down, _) => self.buffer.move_cursor(Move::Down, shift),
            (Key::Home, true) => self.buffer.move_cursor(Move::DocStart, shift),
            (Key::End, true) => self.buffer.move_cursor(Move::DocEnd, shift),
            (Key::Home, _) => self.buffer.move_cursor(Move::LineStart, shift),
            (Key::End, _) => self.buffer.move_cursor(Move::LineEnd, shift),
            (Key::PageUp, _) => self.buffer.move_cursor(Move::PageUp(page), shift),
            (Key::PageDown, _) => self.buffer.move_cursor(Move::PageDown(page), shift),
            (Key::Space, false) => self.buffer.insert(" "),
            _ => {}
        }
        Outcome::Stay
    }

    fn name_key(&mut self, press: &KeyPress) -> Outcome {
        let c = press.chord;
        match (c.key, c.ctrl) {
            (Key::Esc, _) => {
                return if self.is_dirty() || !self.name.is_empty() {
                    self.prompt = Some(Prompt::Leave);
                    Outcome::Stay
                } else {
                    Outcome::Close
                };
            }
            (Key::Tab | Key::Enter | Key::Down, false) => self.in_name = false,
            (Key::Char('s'), true) => return self.save_request(false),
            (Key::Backspace, _) => {
                self.name.pop();
            }
            _ => {
                if let Some(t) = press.text.filter(|t| !c.ctrl && !t.is_control()) {
                    self.name.push(t);
                }
            }
        }
        Outcome::Stay
    }

    fn save_request(&mut self, overwrite: bool) -> Outcome {
        if self.saving {
            return Outcome::Stay;
        }
        if self.is_new() {
            let name = self.name.trim();
            if name.is_empty() {
                self.in_name = true;
                self.say("Give the file a name", true);
                return Outcome::Stay;
            }
            if name.contains(['/', '\\']) || name == "." || name == ".." {
                self.in_name = true;
                self.say("A name has no / in it", true);
                return Outcome::Stay;
            }
        }
        if let Err(e) = self.bytes() {
            self.say(e, true);
            return Outcome::Stay;
        }
        self.saving = true;
        Outcome::Save { overwrite }
    }

    fn prompt_key(&mut self, press: &KeyPress) -> Outcome {
        let c = press.chord;
        let Some(prompt) = self.prompt.take() else { return Outcome::Stay };
        match prompt {
            Prompt::Find(mut text) => match (c.key, c.ctrl) {
                (Key::Esc, _) => {}
                (Key::Enter, _) => {
                    self.needle = text;
                    // A search starts from the line shown in View.
                    self.find(!c.shift);
                }
                (Key::Backspace, _) => {
                    text.pop();
                    self.prompt = Some(Prompt::Find(text));
                }
                (Key::Char('u'), true) => self.prompt = Some(Prompt::Find(String::new())),
                _ => {
                    if let Some(t) = press.text.filter(|t| !c.ctrl && !t.is_control()) {
                        text.push(t);
                    }
                    self.prompt = Some(Prompt::Find(text));
                }
            },
            Prompt::Goto(mut text) => match (c.key, c.ctrl) {
                (Key::Esc, _) => {}
                (Key::Enter, _) => {
                    if let Ok(n) = text.trim().parse::<usize>() {
                        self.buffer.goto_line(n.max(1));
                        self.follow_cursor();
                        if self.mode == Mode::View {
                            self.scroll = self.buffer.cursor().line;
                        }
                    } else {
                        self.say("Type a line number", true);
                    }
                }
                (Key::Backspace, _) => {
                    text.pop();
                    self.prompt = Some(Prompt::Goto(text));
                }
                _ => {
                    if let Some(t) = press.text.filter(|t| t.is_ascii_digit()) {
                        text.push(t);
                    }
                    self.prompt = Some(Prompt::Goto(text));
                }
            },
            Prompt::Leave => match (press.text, c.key) {
                (Some('s' | 'S'), _) => {
                    self.leave_after_save = true;
                    return self.save_request(false);
                }
                (Some('d' | 'D'), _) => return Outcome::Close,
                (_, Key::Esc) | (Some('c' | 'C'), _) => {}
                _ => self.prompt = Some(Prompt::Leave),
            },
            Prompt::Conflict => match (press.text, c.key) {
                (Some('o' | 'O'), _) => return self.save_request(true),
                (Some('r' | 'R'), _) => return Outcome::Reload,
                (Some('a' | 'A'), _) => {
                    let name = self.name.clone();
                    self.prompt = Some(Prompt::SaveAs(name));
                }
                (_, Key::Esc) | (Some('c' | 'C'), _) => {}
                _ => self.prompt = Some(Prompt::Conflict),
            },
            Prompt::SaveAs(mut text) => match (c.key, c.ctrl) {
                (Key::Esc, _) => {}
                (Key::Enter, _) if !text.trim().is_empty() && !text.contains(['/', '\\']) => {
                    self.saving = true;
                    return Outcome::SaveAs(text.trim().to_owned());
                }
                (Key::Enter, _) => {
                    self.say("Give a plain file name", true);
                    self.prompt = Some(Prompt::SaveAs(text));
                }
                (Key::Backspace, _) => {
                    text.pop();
                    self.prompt = Some(Prompt::SaveAs(text));
                }
                _ => {
                    if let Some(t) = press.text.filter(|t| !c.ctrl && !t.is_control()) {
                        text.push(t);
                    }
                    self.prompt = Some(Prompt::SaveAs(text));
                }
            },
        }
        self.follow_cursor();
        Outcome::Stay
    }

    fn find(&mut self, forward: bool) {
        // In View the search starts at the first visible row.
        if self.mode == Mode::View && self.buffer.selection().is_none() {
            let line = self.scroll.min(self.buffer.line_count() - 1);
            self.buffer.set_cursor(Pos::new(line, 0), false);
        }
        let needle = self.needle.clone();
        if self.buffer.find_next(&needle, forward, false) {
            let line = self.buffer.cursor().line;
            let rows = self.rows.max(1);
            if self.mode == Mode::View && (line < self.scroll || line >= self.scroll + rows) {
                self.scroll = line.saturating_sub(rows / 3);
            }
        } else {
            let text = format!("Not found: {needle}");
            self.say(text, true);
        }
    }

    /// The footer text: position, encoding and what just happened.
    pub fn status(&self) -> String {
        let c = self.buffer.cursor();
        let mut parts = Vec::new();
        if self.mode == Mode::Edit {
            parts.push(format!("Ln {}, Col {}", c.line + 1, c.col + 1));
        } else {
            let total = self.buffer.line_count();
            parts.push(format!("Line {} of {total}", (self.scroll + 1).min(total)));
        }
        parts.push(self.encoding.name().to_owned());
        parts.push(self.ending.name().to_owned());
        if self.mixed {
            parts.push("mixed endings are saved as one".into());
        }
        if !self.final_newline {
            parts.push("no final newline".into());
        }
        if let Some(why) = &self.read_only {
            parts.push(format!("view only: {why}"));
        }
        if self.is_dirty() {
            parts.push("modified".into());
        }
        parts.join("  ·  ")
    }

    /// The title of the window.
    pub fn title(&self) -> String {
        let name = match (&self.path, self.name.is_empty()) {
            (Some(p), _) => crate::display_location(p),
            (None, true) => "New text file".to_owned(),
            (None, false) => format!("New text file {}", self.name),
        };
        let mode = if self.mode == Mode::Edit { "edit" } else { "view" };
        format!("{name} [{mode}]{}", if self.is_dirty() { " *" } else { "" })
    }

    fn tinted(&mut self) -> Option<&[Tinted]> {
        let language = self.language?;
        if self.buffer.line_count() > TINT_LINES * 2 {
            return None;
        }
        let version = self.buffer.version();
        if self.tint.as_ref().is_none_or(|(v, _)| *v != version) {
            self.tint = Some((version, syntax::highlight(language, self.buffer.lines())));
        }
        self.tint.as_ref().map(|(_, lines)| lines.as_slice())
    }

    /// What to draw, for a text area of `rows` by `cols` cells.
    pub fn view(&mut self, rows: usize, cols: usize) -> TextView {
        self.rows = rows.max(1);
        let gutter =
            if self.numbers { self.buffer.line_count().to_string().len().max(3) + 1 } else { 0 };
        self.cols = cols.saturating_sub(gutter).max(4);
        if self.mode == Mode::Edit {
            self.follow_cursor();
        }
        let last = self.buffer.line_count().saturating_sub(1);
        self.scroll = self.scroll.min(last);
        let first = self.scroll;
        let end = (first + self.rows).min(self.buffer.line_count());
        let hscroll = self.hscroll;
        let width = self.cols;
        let tab = self.tab_width;
        let selection = self.buffer.selection();
        let editing = self.mode == Mode::Edit;
        let cursor = self.buffer.cursor();
        let tinted: Vec<Tinted> = match self.tinted() {
            Some(all) => all[first..end.min(all.len())].to_vec(),
            None => Vec::new(),
        };
        let mut lines = Vec::new();
        let mut spans = Vec::new();
        let mut numbers = Vec::new();
        let mut selections = Vec::new();
        for (i, line) in (first..end).enumerate() {
            let text = &self.buffer.lines()[line];
            let source: Tinted =
                tinted.get(i).cloned().unwrap_or_else(|| vec![Span::plain(text.clone())]);
            let shown = slice_line(&source, tab, hscroll, width);
            lines.push(shown.iter().map(|s| s.text.as_str()).collect::<String>());
            spans.push(shown);
            numbers.push(format!("{:>w$} ", line + 1, w = gutter.saturating_sub(1)));
            // Selected cells of this row, in visible columns.
            selections.push(selection.and_then(|(a, b)| {
                if line < a.line || line > b.line {
                    return None;
                }
                let from = if line == a.line { self.display_col(line, a.col) } else { 0 };
                let to = if line == b.line {
                    self.display_col(line, b.col)
                } else {
                    self.display_col(line, text.chars().count()) + 1
                };
                let (from, to) = (from.saturating_sub(hscroll), to.saturating_sub(hscroll));
                (to > from).then_some([from, to.min(width)])
            }));
        }
        let caret = (editing && !self.in_name && cursor.line >= first && cursor.line < end)
            .then(|| {
                let x = self.display_col(cursor.line, cursor.col);
                (x >= hscroll && x < hscroll + width).then_some([cursor.line - first, x - hscroll])
            })
            .flatten();
        let total = self.buffer.line_count();
        TextView {
            title: self.title(),
            lines,
            spans,
            numbers: if self.numbers { numbers } else { Vec::new() },
            gutter,
            selections,
            caret,
            editing,
            name: self.is_new().then(|| self.name.clone()),
            in_name: self.in_name,
            prompt: self.prompt_text(),
            status: self.status(),
            notice: if self.notice.is_empty() {
                self.problem.clone().unwrap_or_default()
            } else {
                self.notice.clone()
            },
            notice_error: self.notice_error || (self.notice.is_empty() && self.problem.is_some()),
            percent: if total <= self.rows {
                100
            } else {
                ((first + self.rows) * 100 / total).min(100)
            },
            keys: crate::hints::text_window(editing, self.prompt.is_some(), self.is_new()),
            completion: self
                .popup
                .as_ref()
                .map(|p| {
                    p.items
                        .iter()
                        .enumerate()
                        .map(|(n, (label, detail))| CompletionRow {
                            label: label.clone(),
                            detail: detail.clone(),
                            selected: n == p.selected,
                        })
                        .collect()
                })
                .unwrap_or_default(),
        }
    }

    fn prompt_text(&self) -> String {
        match &self.prompt {
            None => String::new(),
            Some(Prompt::Find(t)) => format!("Find: {t}_   (Enter: find, Esc: cancel)"),
            Some(Prompt::Goto(t)) => format!("Go to line: {t}_   (Enter: go, Esc: cancel)"),
            Some(Prompt::Leave) => {
                "Unsaved changes:  s: save   d: discard   Esc: keep editing".into()
            }
            Some(Prompt::Conflict) => {
                "The file changed on disk:  o: overwrite   r: reload   a: save as   Esc: cancel"
                    .into()
            }
            Some(Prompt::SaveAs(t)) => format!("Save as: {t}_   (Enter: save, Esc: cancel)"),
        }
    }
}

/// What the window draws (the same for the terminal and the desktop).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TextView {
    /// Title with the mode.
    pub title: String,
    /// The visible rows as plain text (tabs expanded, cut to the window).
    pub lines: Vec<String>,
    /// The same rows as coloured pieces.
    #[serde(skip)]
    pub spans: Vec<Tinted>,
    /// Line numbers of the visible rows, with their padding; empty when off.
    pub numbers: Vec<String>,
    /// Width of the number column in cells.
    pub gutter: usize,
    /// Selected columns `[from, to)` of each visible row.
    pub selections: Vec<Option<[usize; 2]>>,
    /// The cursor as `[row, column]` on screen, when it is visible.
    pub caret: Option<[usize; 2]>,
    /// In Edit mode.
    pub editing: bool,
    /// The name being typed (a new file).
    pub name: Option<String>,
    /// The keyboard is in the name.
    pub in_name: bool,
    /// The question on the bottom line, empty when there is none.
    pub prompt: String,
    /// Position and encoding.
    pub status: String,
    /// News (saved, not found).
    pub notice: String,
    /// The news is an error.
    pub notice_error: bool,
    /// Scroll position.
    pub percent: usize,
    /// The keys of this mode.
    pub keys: String,
    /// The words offered while typing.
    pub completion: Vec<CompletionRow>,
}

/// A letter, digit or underscore: what a name is made of.
fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Screen cells of a character.
pub fn cells(c: char) -> usize {
    crate::input::char_cells(c)
}

/// The part of `line` from screen column `skip`, `width` cells wide, with
/// tabs turned into spaces.
fn slice_line(line: &Tinted, tab: usize, skip: usize, width: usize) -> Tinted {
    let mut out: Tinted = Vec::new();
    let mut x = 0;
    for span in line {
        let mut text = String::new();
        for c in span.text.chars() {
            let w = if c == '\t' { tab - x % tab } else { cells(c) };
            let (from, to) = (x, x + w);
            x = to;
            if from >= skip + width {
                break;
            }
            if from < skip {
                // A wide character cut by the left edge shows as spaces.
                if to > skip {
                    text.push_str(&" ".repeat(to - skip));
                }
                continue;
            }
            if c == '\t' {
                text.push_str(&" ".repeat(w));
            } else {
                text.push(c);
            }
        }
        if !text.is_empty() {
            out.push(Span { text, style: span.style });
        }
    }
    out
}

/// The style of a plain span, for callers that build lines.
pub fn plain_style() -> Style {
    Style { tone: Tone::Plain, ..Style::default() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(text: &str, edit: bool) -> TextWindow {
        let decoded = textcodec::decode(text.as_bytes()).unwrap();
        let fingerprint = Fingerprint::of(text.as_bytes());
        TextWindow::open(
            VfsPath::from_local("/tmp/a.txt").unwrap(),
            decoded,
            fingerprint,
            edit,
            None,
            4,
        )
    }

    fn press(w: &mut TextWindow, keys: &[&str]) -> Outcome {
        let mut out = Outcome::Stay;
        for k in keys {
            let p = if k.chars().count() == 1 {
                KeyPress::char(k.chars().next().unwrap())
            } else {
                KeyPress::chord(k)
            };
            out = w.key(&p);
        }
        out
    }

    #[test]
    fn view_reads_without_changing_and_f4_starts_editing() {
        let mut w = window("one\ntwo\nthree", false);
        assert_eq!(w.mode, Mode::View);
        press(&mut w, &["Down", "x"]);
        assert!(!w.is_dirty(), "x in View is not typed");
        press(&mut w, &["F4"]);
        assert_eq!(w.mode, Mode::Edit);
        assert_eq!(w.buffer.cursor().line, 1, "the cursor starts at the row on top");
        press(&mut w, &["X"]);
        assert!(w.is_dirty());
        assert_eq!(w.buffer.lines()[1], "Xtwo");
    }

    #[test]
    fn esc_in_edit_asks_before_dropping_changes_and_goes_back_to_view() {
        let mut w = window("a", false);
        press(&mut w, &["F4", "b"]);
        assert_eq!(press(&mut w, &["Esc"]), Outcome::Stay);
        assert_eq!(w.prompt, Some(Prompt::Leave));
        press(&mut w, &["Esc"]);
        assert!(w.prompt.is_none() && w.mode == Mode::Edit, "Esc keeps editing");
        press(&mut w, &["Esc"]);
        assert_eq!(press(&mut w, &["d"]), Outcome::Close);
        let mut clean = window("a", false);
        press(&mut clean, &["F4", "Esc"]);
        assert_eq!(clean.mode, Mode::View, "back to View, not closed");
        let mut direct = window("a", true);
        assert_eq!(press(&mut direct, &["Esc"]), Outcome::Close, "opened with F4: Esc closes");
    }

    #[test]
    fn find_and_go_to_line_work_in_view() {
        let mut w = window("alpha\nbeta\ngamma\ndelta", false);
        w.rows = 2;
        press(&mut w, &["Ctrl+F", "g", "a", "m", "Enter"]);
        assert_eq!(w.buffer.selection().map(|(a, _)| a.line), Some(2));
        assert!(w.scroll <= 2);
        press(&mut w, &["Ctrl+G", "4", "Enter"]);
        assert_eq!(w.scroll, 3);
        press(&mut w, &["Ctrl+F", "z", "Enter"]);
        assert!(w.notice.starts_with("Not found"));
    }

    #[test]
    fn saving_asks_the_app_and_a_wrong_encoding_is_refused_first() {
        let mut w = window("abc", true);
        press(&mut w, &["d"]);
        assert_eq!(press(&mut w, &["Ctrl+S"]), Outcome::Save { overwrite: false });
        w.saved(Fingerprint::of(b"dabc"), None);
        assert!(!w.is_dirty());
        let decoded = textcodec::decode(b"caf\xE9").unwrap();
        let mut l = TextWindow::open(
            VfsPath::from_local("/tmp/l.txt").unwrap(),
            decoded,
            Fingerprint::of(b""),
            true,
            None,
            4,
        );
        l.buffer.insert("\u{20AC}");
        assert_eq!(press(&mut l, &["Ctrl+S"]), Outcome::Stay);
        assert!(l.notice.contains("Latin-1"), "{}", l.notice);
    }

    #[test]
    fn a_new_file_needs_a_name_and_keeps_the_text_meanwhile() {
        let mut w = TextWindow::new_file(VfsPath::from_local("/tmp").unwrap(), 4);
        assert!(w.in_name);
        press(&mut w, &["n", ".", "t", "Tab", "h", "i"]);
        assert_eq!(w.name, "n.t");
        assert_eq!(w.buffer.lines()[0], "hi");
        assert_eq!(press(&mut w, &["Ctrl+S"]), Outcome::Save { overwrite: false });
        let mut empty = TextWindow::new_file(VfsPath::from_local("/tmp").unwrap(), 4);
        assert_eq!(press(&mut empty, &["Ctrl+S"]), Outcome::Stay);
        assert!(empty.in_name && empty.notice.contains("name"));
    }

    #[test]
    fn tabs_are_drawn_as_spaces_and_the_caret_follows_them() {
        let mut w = window("\tx", true);
        press(&mut w, &["End"]);
        let v = w.view(5, 40);
        assert_eq!(v.lines[0], "    x");
        assert_eq!(v.caret, Some([0, 5]));
        assert_eq!(w.col_at(0, 4), 1, "a click after the tab is after it");
    }

    #[test]
    fn selection_and_scroll_are_in_the_view() {
        let mut w = window("abcdef\nxyz", true);
        press(&mut w, &["Shift+Right", "Shift+Right"]);
        let v = w.view(5, 40);
        assert_eq!(v.selections[0], Some([0, 2]));
        assert_eq!(v.numbers[0].trim(), "1");
    }
}
