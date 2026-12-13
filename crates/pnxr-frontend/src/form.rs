//! The shared form dialog: several controls visible at once, keyboard
//! first, the same for the terminal and the window.
//!
//! Controls: text field, option (short list), checkbox, password, read-only
//! line, multi-line text. Related controls share a row; a control can show or
//! hide depending on another one; a form can have tabs. The bottom row comes
//! from `hints::form`.
//!
//! Keys: Tab / Shift+Tab move between controls, Space flips a checkbox,
//! Left / Right change an option, Enter runs the default action (a new line in
//! a multi-line field), Esc cancels, F1 asks for help, Ctrl+PgUp / Ctrl+PgDn
//! change tab, and `Ctrl+A/T/O/S` are reported to the caller when the form
//! declares them. No Alt.

use serde::Serialize;

use pnxr_config::Key;

use crate::input::{KeyPress, TextField};

/// What a control holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    /// One line of text.
    Text,
    /// One line, shown as dots.
    Password,
    /// One of a short list of values.
    Option(Vec<String>),
    /// A box to tick.
    Check,
    /// A line of text the user cannot change (a count, a status).
    ReadOnly,
    /// Several lines (a script).
    Multi,
    /// Source code: the text window of View/Edit inside the form.
    Code,
    /// Rows to look at (a preview): Up and Down move, Space leaves a row
    /// out.
    List,
}

/// How a row of a [`Kind::List`] is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Tone {
    /// As usual.
    #[default]
    Normal,
    /// Nothing changes here.
    Dim,
    /// Something is wrong here.
    Bad,
}

/// One row of a [`Kind::List`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListRow {
    /// What it says.
    pub text: String,
    /// How it is drawn.
    pub tone: Tone,
}

/// How many rows of a list are shown at once.
pub const LIST_ROWS: usize = 8;

/// The text window of a code control. Forms compare equal whatever the
/// window holds (the form is compared in tests by what it shows).
#[derive(Debug, Clone)]
pub struct CodeBox {
    /// The window.
    pub window: Box<crate::textwin::TextWindow>,
    /// What it showed at the last frame.
    pub view: Option<crate::textwin::TextView>,
}

impl PartialEq for CodeBox {
    fn eq(&self, other: &Self) -> bool {
        self.window.text() == other.window.text()
    }
}
impl Eq for CodeBox {}

/// One control of a form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Control {
    /// The text window of a [`Kind::Code`] control.
    pub code: Option<CodeBox>,
    /// Name the caller reads it by.
    pub id: &'static str,
    /// Text in front of it (empty for a checkbox whose text is the label).
    pub label: String,
    /// What it holds.
    pub kind: Kind,
    /// The text of a text, password or multi-line control; the line of a
    /// read-only one.
    pub field: TextField,
    /// The chosen value of an option.
    pub index: usize,
    /// The state of a checkbox.
    pub checked: bool,
    /// Controls with the same row number share a line (when it fits).
    pub row: usize,
    /// The tab it is on.
    pub tab: usize,
    /// Shown only while the control with this id has this value (the text
    /// of an option, `true` for a ticked box).
    pub show_if: Option<(&'static str, String)>,
    /// What is wrong with it, shown next to it.
    pub error: Option<String>,
    /// The rows of a list.
    pub rows: Vec<ListRow>,
    /// The row the cursor is on, in a list.
    pub selected: usize,
    /// Columns of a text field that does not stretch (0: it takes the room).
    pub width: usize,
    /// Left out of the form for now (a setting that does not apply).
    pub hidden: bool,
    /// A multi-line text that wraps long lines and where Enter accepts the
    /// form (a request written in words), not a new line.
    pub wrap: bool,
    /// A dim example shown while a text control is empty.
    pub placeholder: String,
    /// The most characters a text control takes (0: no limit).
    pub max_len: usize,
    /// What each row of a list stands for (its place among all the items).
    pub ids: Vec<usize>,
    /// The items of a list the user left out (by place among all the items).
    pub left_out: Vec<bool>,
    /// Whether what is typed is valid: `Some(false)` is drawn red, `Some(true)`
    /// blue, `None` as usual.
    pub validity: Option<bool>,
    /// A read-only line that stands out (the pattern that fits what is typed).
    pub marked: bool,
}

impl Control {
    fn new(id: &'static str, label: &str, kind: Kind) -> Self {
        Control {
            code: None,
            id,
            label: label.to_owned(),
            kind,
            field: TextField::default(),
            index: 0,
            checked: false,
            row: usize::MAX,
            tab: 0,
            show_if: None,
            error: None,
            rows: Vec::new(),
            selected: 0,
            width: 0,
            hidden: false,
            wrap: false,
            placeholder: String::new(),
            max_len: 0,
            ids: Vec::new(),
            left_out: Vec::new(),
            validity: None,
            marked: false,
        }
    }

    /// A text field holding `text`.
    pub fn text(id: &'static str, label: &str, text: &str) -> Self {
        Control { field: TextField::new(text), ..Control::new(id, label, Kind::Text) }
    }

    /// A password field.
    pub fn password(id: &'static str, label: &str) -> Self {
        Control::new(id, label, Kind::Password)
    }

    /// An option with `values`, the one at `index` chosen.
    pub fn option(id: &'static str, label: &str, values: &[&str], index: usize) -> Self {
        let values = values.iter().map(|v| (*v).to_owned()).collect();
        Control { index, ..Control::new(id, label, Kind::Option(values)) }
    }

    /// A checkbox.
    pub fn check(id: &'static str, label: &str, checked: bool) -> Self {
        Control { checked, ..Control::new(id, label, Kind::Check) }
    }

    /// A read-only line.
    pub fn read_only(id: &'static str, label: &str, text: &str) -> Self {
        Control { field: TextField::new(text), ..Control::new(id, label, Kind::ReadOnly) }
    }

    /// A multi-line text.
    pub fn multi(id: &'static str, label: &str, text: &str) -> Self {
        Control { field: TextField::new(text), ..Control::new(id, label, Kind::Multi) }
    }

    /// Source code in `language`, edited in the text window.
    pub fn code(
        id: &'static str,
        text: &str,
        language: Option<pnxr_preview::syntax::Language>,
        tab_width: usize,
    ) -> Self {
        let window = crate::textwin::TextWindow::embedded(text, language, tab_width);
        Control {
            code: Some(CodeBox { window: Box::new(window), view: None }),
            ..Control::new(id, "", Kind::Code)
        }
    }

    /// A text of several lines that wraps at the box's width; Enter accepts
    /// the form (a request written in words).
    pub fn wrapped(id: &'static str, label: &str, text: &str) -> Self {
        Control { wrap: true, ..Control::multi(id, label, text) }
    }

    /// A list of rows (the rows come with [`Form::set_rows`]).
    pub fn list(id: &'static str, label: &str) -> Self {
        Control::new(id, label, Kind::List)
    }

    /// At most `most` characters can be typed.
    pub fn max_len(mut self, most: usize) -> Self {
        self.max_len = most;
        self
    }

    /// A dim example shown while a text control is empty.
    pub fn placeholder(mut self, example: &str) -> Self {
        self.placeholder = example.to_owned();
        self
    }

    /// A text field of `columns` characters that does not stretch.
    pub fn width(mut self, columns: usize) -> Self {
        self.width = columns;
        self
    }

    /// Shares a line with the controls of the same `row`.
    pub fn on_row(mut self, row: usize) -> Self {
        self.row = row;
        self
    }

    /// Puts it on tab `tab`.
    pub fn on_tab(mut self, tab: usize) -> Self {
        self.tab = tab;
        self
    }

    /// Shows it only while control `id` has `value`.
    pub fn when(mut self, id: &'static str, value: &str) -> Self {
        self.show_if = Some((id, value.to_owned()));
        self
    }

    /// The value of an option, or the text of a text control.
    pub fn value(&self) -> String {
        match &self.kind {
            Kind::Option(values) => values.get(self.index).cloned().unwrap_or_default(),
            Kind::Check => self.checked.to_string(),
            Kind::Code => self.code.as_ref().map(|c| c.window.text()).unwrap_or_default(),
            _ => self.field.text().to_owned(),
        }
    }

    fn focusable(&self) -> bool {
        !matches!(self.kind, Kind::ReadOnly)
    }
}

/// The optional keys a form reports to its caller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormKey {
    /// Ctrl+A: ask the AI.
    Ai,
    /// Ctrl+T: test.
    Test,
    /// Ctrl+O: saved items.
    Saved,
    /// Ctrl+S: save the current content.
    Save,
    /// Ctrl+U after an AI fill: put the previous values back.
    Undo,
}

impl FormKey {
    fn hint(self) -> &'static str {
        match self {
            FormKey::Ai => "Ctrl+A: AI",
            FormKey::Test => "Ctrl+T: test",
            FormKey::Saved => "Ctrl+O: saved",
            FormKey::Save => "Ctrl+S: save",
            FormKey::Undo => "Ctrl+U: undo AI",
        }
    }

    fn chord(self) -> char {
        match self {
            FormKey::Ai => 'a',
            FormKey::Test => 't',
            FormKey::Saved => 'o',
            FormKey::Save => 's',
            FormKey::Undo => 'u',
        }
    }

    const ALL: [FormKey; 5] =
        [FormKey::Ai, FormKey::Test, FormKey::Saved, FormKey::Save, FormKey::Undo];
}

/// What a key did to the form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormEvent {
    /// Nothing the caller needs to know.
    None,
    /// A control changed (the caller may refresh counts and errors).
    Changed,
    /// Enter: run the default action.
    Submit,
    /// Esc.
    Cancel,
    /// F1.
    Help,
    /// One of the declared keys.
    Key(FormKey),
}

/// A form: its controls, the focus and the keys it declares.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Form {
    /// Window title.
    pub title: String,
    /// The verb of Enter (`select`, `search`…).
    pub verb: String,
    /// The controls, in focus order.
    pub controls: Vec<Control>,
    /// Index of the focused control.
    pub focus: usize,
    /// Names of the tabs (empty: no tabs).
    pub tabs: Vec<String>,
    /// The shown tab.
    pub tab: usize,
    /// The keys it reports.
    pub keys: Vec<FormKey>,
    /// How the form was before an AI filled it: Ctrl+U goes back to it.
    pub undo: Option<Box<Form>>,
    /// Text copied in a code control, waiting for the clipboard.
    pub copied: Option<String>,
    /// Hint parts a form adds to the declared keys (`{: insert`).
    pub extra: Vec<&'static str>,
    /// The focus is on the tab bar: Left/Right change tab, Down goes in.
    pub tab_focus: bool,
    /// The form can put the focus on the tab bar (so the bar shows when it
    /// has it and when it has not).
    pub tab_focusable: bool,
    /// Tabs that show only some of the keys: (tab, keys, whether the extra
    /// hint parts show too).
    pub tab_keys: Vec<(usize, Vec<FormKey>, bool)>,
    /// The room (text lines, rows) the form keeps whatever is shown in it, so
    /// that a form whose lines come and go (a connection) keeps its size.
    pub reserve: (usize, usize),
}

impl Form {
    /// A form with `controls`; the focus is on the first one.
    pub fn new(title: &str, verb: &str, controls: Vec<Control>) -> Self {
        let mut form = Form {
            title: title.to_owned(),
            verb: verb.to_owned(),
            controls,
            focus: 0,
            tabs: Vec::new(),
            tab: 0,
            keys: Vec::new(),
            copied: None,
            undo: None,
            extra: Vec::new(),
            tab_focus: false,
            tab_focusable: false,
            tab_keys: Vec::new(),
            reserve: (0, 0),
        };
        form.focus = form.focusable().first().copied().unwrap_or(0);
        form
    }

    /// A copy of the form to go back to with Ctrl+U (after an AI filled it).
    pub fn remember_for_undo(&mut self) {
        let mut before = self.clone();
        before.undo = None;
        self.undo = Some(Box::new(before));
    }

    /// Declares the keys it reports.
    pub fn with_keys(mut self, keys: &[FormKey]) -> Self {
        self.keys = keys.to_vec();
        self
    }

    /// Keeps the room of `lines` text lines in `rows` rows, whatever is shown.
    pub fn with_reserve(mut self, lines: usize, rows: usize) -> Self {
        self.reserve = (lines, rows);
        self
    }

    /// Opens with the focus on the tab bar.
    pub fn with_tab_focus(mut self) -> Self {
        self.tab_focus = self.tabs.len() > 1;
        self.tab_focusable = self.tab_focus;
        self
    }

    /// On `tab` only `keys` show in the bottom row (and the extra parts when
    /// `extra`), those that do not apply there stay out.
    pub fn with_tab_keys(mut self, tab: usize, keys: &[FormKey], extra: bool) -> Self {
        self.tab_keys.push((tab, keys.to_vec(), extra));
        self
    }

    /// The keys shown and working on the shown tab, and whether the extra
    /// hint parts show.
    fn keys_here(&self) -> (Vec<FormKey>, bool) {
        match self.tab_keys.iter().find(|(t, ..)| *t == self.tab) {
            Some((_, keys, extra)) => (keys.clone(), *extra),
            None => (self.keys.clone(), true),
        }
    }

    /// Gives it tabs.
    pub fn with_tabs(mut self, tabs: &[&str]) -> Self {
        self.tabs = tabs.iter().map(|t| (*t).to_owned()).collect();
        // Every form with tabs can put the focus on the tab bar (Up from the top).
        self.tab_focusable = self.tabs.len() > 1;
        self
    }

    /// The cursor is at the very top of the first control of the shown tab, so
    /// that Up has nowhere to go inside the tab: it goes to the tab bar.
    fn at_top(&self) -> bool {
        if self.tabs.len() < 2 || !self.tab_focusable || self.tab_focus {
            return false;
        }
        if self.focusable().first() != Some(&self.focus) {
            return false;
        }
        let Some(c) = self.controls.get(self.focus) else { return false };
        match &c.kind {
            Kind::Code => c.code.as_ref().is_some_and(|code| {
                code.window.prompt.is_none()
                    && code.window.popup.is_none()
                    && code.window.buffer.cursor().line == 0
            }),
            Kind::Multi => {
                let text: Vec<char> = c.field.text().chars().collect();
                !text[..c.field.cursor().min(text.len())].contains(&'\n')
            }
            Kind::List => c.selected == 0,
            _ => true,
        }
    }

    /// The control named `id`.
    pub fn control(&self, id: &str) -> Option<&Control> {
        self.controls.iter().find(|c| c.id == id)
    }

    /// The control named `id`, to change.
    pub fn control_mut(&mut self, id: &str) -> Option<&mut Control> {
        self.controls.iter_mut().find(|c| c.id == id)
    }

    /// The text (or option value) of `id`; empty when there is no such control.
    pub fn value(&self, id: &str) -> String {
        self.control(id).map(Control::value).unwrap_or_default()
    }

    /// Whether the box `id` is ticked.
    pub fn checked(&self, id: &str) -> bool {
        self.control(id).is_some_and(|c| c.checked)
    }

    /// Replaces the text of `id` (the cursor goes to its end).
    pub fn set_text(&mut self, id: &str, text: &str) {
        if let Some(c) = self.control_mut(id) {
            if let Some(code) = &mut c.code {
                let (language, tab) = (code.window.language, code.window.tab_width);
                *code.window = crate::textwin::TextWindow::embedded(text, language, tab);
            } else if c.max_len > 0 {
                c.field = TextField::new(&text.chars().take(c.max_len).collect::<String>());
            } else {
                c.field = TextField::new(text);
            }
        }
    }

    /// Chooses the option value `value` of `id`.
    pub fn set_option(&mut self, id: &str, value: &str) {
        if let Some(c) = self.control_mut(id)
            && let Kind::Option(values) = &c.kind
            && let Some(at) = values.iter().position(|v| v == value)
        {
            c.index = at;
        }
    }

    /// Ticks or clears the box `id`.
    pub fn set_checked(&mut self, id: &str, checked: bool) {
        if let Some(c) = self.control_mut(id) {
            c.checked = checked;
        }
    }

    /// Leaves the control `id` out of the form (or brings it back).
    pub fn set_hidden(&mut self, id: &str, hidden: bool) {
        if let Some(c) = self.control_mut(id) {
            c.hidden = hidden;
        }
        self.settle();
    }

    /// Shows or hides what a password is made of: dots, or the text.
    pub fn show_secret(&mut self, ids: &[&str], shown: bool) {
        for id in ids {
            if let Some(c) = self.control_mut(id) {
                c.kind = if shown { Kind::Text } else { Kind::Password };
            }
        }
    }

    /// Shows `error` next to `id` (`None` clears it).
    pub fn set_error(&mut self, id: &str, error: Option<String>) {
        if let Some(c) = self.control_mut(id) {
            c.error = error;
        }
    }

    /// Colours the text of `id` by whether it is valid (`None`: not coloured).
    pub fn set_validity(&mut self, id: &str, validity: Option<bool>) {
        if let Some(c) = self.control_mut(id) {
            c.validity = validity;
        }
    }

    /// Makes the read-only line `id` stand out, or not.
    pub fn set_marked(&mut self, id: &str, marked: bool) {
        if let Some(c) = self.control_mut(id) {
            c.marked = marked;
        }
    }

    /// Sets the line of a read-only control.
    pub fn set_line(&mut self, id: &str, line: &str) {
        self.set_text(id, line);
    }

    /// Whether control `i` is shown: on the shown tab and its condition holds.
    pub fn visible(&self, i: usize) -> bool {
        self.visible_on(i, self.tab)
    }

    /// Whether control `i` would be shown on `tab`.
    fn visible_on(&self, i: usize, tab: usize) -> bool {
        let c = &self.controls[i];
        if c.tab != tab || c.hidden {
            return false;
        }
        match &c.show_if {
            None => true,
            Some((id, value)) => self.control(id).is_some_and(|d| d.value() == *value),
        }
    }

    fn focusable(&self) -> Vec<usize> {
        (0..self.controls.len())
            .filter(|&i| self.visible(i) && self.controls[i].focusable())
            .collect()
    }

    /// Keeps the focus on a control that is shown.
    fn settle(&mut self) {
        let shown = self.focusable();
        if !shown.contains(&self.focus)
            && let Some(first) = shown.first()
        {
            self.focus = *first;
        }
    }

    /// Moves the focus by `step` among the controls that are shown.
    pub fn move_focus(&mut self, step: isize) {
        let shown = self.focusable();
        if shown.is_empty() {
            return;
        }
        let at = shown.iter().position(|&i| i == self.focus).unwrap_or(0) as isize;
        let next = (at + step).rem_euclid(shown.len() as isize) as usize;
        self.focus = shown[next];
    }

    /// The mouse: gives the focus to the control `id`, when it is shown and
    /// can have it. Returns whether the focus is there now.
    pub fn focus_control(&mut self, id: &str) -> bool {
        let Some(i) = self.controls.iter().position(|c| c.id == id) else { return false };
        if self.visible(i) && self.controls[i].focusable() {
            self.focus = i;
            self.tab_focus = false;
            true
        } else {
            false
        }
    }

    /// The name of the control that has the focus.
    pub fn focused_id(&self) -> Option<&str> {
        self.controls.get(self.focus).map(|c| c.id)
    }

    /// The character of the focused text control that a click at `line`
    /// (counted from its first line) and `cells` columns after character
    /// `skip` of that line lands on; both are cut to the text, and a wide
    /// character takes two columns.
    fn text_position(&self, line: usize, skip: usize, cells: usize) -> Option<usize> {
        let c = self.controls.get(self.focus)?;
        if !matches!(c.kind, Kind::Text | Kind::Password | Kind::Multi) {
            return None;
        }
        let text: Vec<char> = c.field.text().chars().collect();
        let mut start = 0;
        for _ in 0..line {
            match text[start..].iter().position(|ch| *ch == '\n') {
                Some(p) => start += p + 1,
                None => break,
            }
        }
        let end = text[start..].iter().position(|ch| *ch == '\n').map_or(text.len(), |p| start + p);
        // A password is drawn as dots, one column each.
        let cells_text: Vec<char> =
            if c.kind == Kind::Password { vec!['•'; text.len()] } else { text.clone() };
        let at = crate::input::char_at_cells(&cells_text[..end], start + skip, cells);
        Some(at.min(end))
    }

    /// The mouse: puts the cursor of the focused text control at `line` and
    /// `cells` columns after character `skip` of it (the first line and
    /// column are 0; both are cut to the text).
    pub fn click_text(&mut self, line: usize, skip: usize, cells: usize) {
        if let Some(at) = self.text_position(line, skip, cells) {
            self.controls[self.focus].field.set_cursor(at);
        }
    }

    /// The mouse, button held: selects from where the press was to here.
    pub fn drag_text(&mut self, line: usize, skip: usize, cells: usize) {
        if let Some(at) = self.text_position(line, skip, cells) {
            self.controls[self.focus].field.drag_to(at);
        }
    }

    /// The mouse, double click: selects the word there.
    pub fn word_text(&mut self, line: usize, skip: usize, cells: usize) {
        if let Some(at) = self.text_position(line, skip, cells) {
            self.controls[self.focus].field.select_word_at(at);
        }
    }

    /// The mouse: puts the cursor of the focused list on row `row` (counted
    /// from its first row, not from the first one shown).
    pub fn click_list(&mut self, row: usize) {
        if let Some(c) = self.controls.get_mut(self.focus)
            && c.kind == Kind::List
        {
            c.selected = row.min(c.rows.len().saturating_sub(1));
        }
    }

    /// The tab shown, and how many there are.
    pub fn tab_state(&self) -> (usize, usize) {
        (self.tab, self.tabs.len())
    }

    /// Adds hint parts (`{: insert`) for keys the caller handles itself.
    pub fn with_extra(mut self, parts: &[&'static str]) -> Self {
        self.extra = parts.to_vec();
        self
    }

    /// Changes tab by `step` (a form with tabs only).
    pub fn move_tab(&mut self, step: isize) {
        if self.tabs.len() > 1 {
            self.tab = (self.tab as isize + step).rem_euclid(self.tabs.len() as isize) as usize;
            self.settle();
        }
    }

    /// The controls shown, grouped in rows: those that share a row number
    /// and follow each other form one row.
    pub fn rows(&self) -> Vec<Vec<usize>> {
        self.rows_on(self.tab)
    }

    /// The text lines the controls of `tab` need, about: the tabs of a form
    /// all get the height of the tallest, so the window keeps its size.
    fn lines_on(&self, tab: usize) -> usize {
        self.rows_on(tab)
            .iter()
            .map(|row| {
                row.iter()
                    .map(|&i| {
                        let c = &self.controls[i];
                        match &c.kind {
                            Kind::Multi if c.wrap => 3,
                            Kind::Multi => 6,
                            Kind::Code => {
                                c.code.as_ref().map_or(4, |code| code.window.line_count().max(4))
                                    + 2
                            }
                            Kind::List => LIST_ROWS + 1,
                            _ => 1,
                        }
                    })
                    .max()
                    .unwrap_or(1)
            })
            .sum()
    }

    /// The lines of the tallest tab, 0 for a form without tabs.
    pub fn tab_lines(&self) -> usize {
        let tallest = if self.tabs.len() < 2 {
            0
        } else {
            (0..self.tabs.len()).map(|t| self.lines_on(t)).max().unwrap_or(0)
        };
        tallest.max(self.reserve.0)
    }

    /// The most rows any tab has (0 for a form without tabs): a window
    /// adds its spacing for each, so every tab gets the same height.
    pub fn tab_rows(&self) -> usize {
        let most = if self.tabs.len() < 2 {
            0
        } else {
            (0..self.tabs.len()).map(|t| self.rows_on(t).len()).max().unwrap_or(0)
        };
        most.max(self.reserve.1)
    }

    fn rows_on(&self, tab: usize) -> Vec<Vec<usize>> {
        let mut rows: Vec<Vec<usize>> = Vec::new();
        let mut last = usize::MAX - 1;
        for i in (0..self.controls.len()).filter(|&i| self.visible_on(i, tab)) {
            let row = self.controls[i].row;
            if row == last && row != usize::MAX {
                if let Some(current) = rows.last_mut() {
                    current.push(i);
                }
            } else {
                rows.push(vec![i]);
            }
            last = row;
        }
        rows
    }

    /// The hint of the focused control for the bottom row.
    pub fn control_hint(&self) -> Option<&'static str> {
        Some(match self.controls.get(self.focus)?.kind {
            Kind::Check => "Space: flip",
            Kind::Option(_) => "←/→: option",
            Kind::Multi => "Up/Down: line",
            // Rows that stand for items can be left out; a report cannot.
            Kind::List if self.controls[self.focus].ids.is_empty() => "Up/Down: scroll",
            Kind::List => "Space: leave out",
            _ => return None,
        })
    }

    /// The bottom row: `hints::form` with the declared keys.
    pub fn hint(&self) -> String {
        self.hint_with(self.at_top())
    }

    /// Every bottom row this form can show (on each tab, with the focus on the
    /// bar or on a control, with or without `Up: tab bar`), so that a window
    /// can keep the room of the longest and not change size with the tab.
    /// Empty for a form without tabs.
    pub fn hint_variants(&self) -> Vec<String> {
        if self.tabs.len() < 2 {
            return Vec::new();
        }
        let mut probe = self.clone();
        // The code boxes and lists weigh nothing here, only the keys do.
        for c in &mut probe.controls {
            c.code = None;
        }
        let mut all: Vec<String> = Vec::new();
        for tab in 0..self.tabs.len() {
            probe.tab = tab;
            probe.tab_focus = true;
            all.push(probe.hint_with(false));
            probe.tab_focus = false;
            for i in probe.focusable() {
                probe.focus = i;
                all.push(probe.hint_with(false));
                all.push(probe.hint_with(true));
            }
        }
        all.sort();
        all.dedup();
        all
    }

    fn hint_with(&self, up_to_tabs: bool) -> String {
        let (keys, with_extra) = self.keys_here();
        let quiet = self.tab_keys.iter().any(|(t, ..)| *t == self.tab);
        let mut extra: Vec<&str> = FormKey::ALL
            .iter()
            .copied()
            .filter(|k| keys.contains(k) || (*k == FormKey::Undo && self.undo.is_some() && !quiet))
            .map(FormKey::hint)
            .collect();
        if with_extra {
            extra.extend(self.extra.iter().copied());
        }
        if self.tab_focus {
            return crate::hints::form("open", &extra, Some("←/→: tab"));
        }
        if self.tabs.len() > 1 {
            extra.push("Ctrl+PgUp/PgDn: tab");
            if up_to_tabs {
                extra.push("Up: tab bar");
            }
        }
        let multi = self
            .controls
            .get(self.focus)
            .is_some_and(|c| (c.kind == Kind::Multi && !c.wrap) || c.kind == Kind::Code);
        let verb = if multi { "new line" } else { self.verb.as_str() };
        let hint = crate::hints::form(verb, &extra, self.control_hint());
        // With one control to fill in there is nothing for Tab to go to.
        if self.focusable().len() <= 1 {
            return hint.replace(&format!("{}Tab: next", crate::hints::SEP), "");
        }
        hint
    }

    /// Applies a key.
    pub fn key(&mut self, press: &KeyPress) -> FormEvent {
        let chord = press.chord;
        if chord.ctrl && !chord.alt {
            if let Key::Char(c) = chord.key
                && let Some(k) = FormKey::ALL.iter().find(|k| k.chord() == c)
                && (self.keys_here().0.contains(k)
                    || (*k == FormKey::Undo
                        && self.undo.is_some()
                        && !self.tab_keys.iter().any(|(t, ..)| *t == self.tab)))
                && (*k != FormKey::Undo || self.undo.is_some())
            {
                return FormEvent::Key(*k);
            }
            match chord.key {
                Key::PageUp => {
                    self.move_tab(-1);
                    return FormEvent::Changed;
                }
                Key::PageDown => {
                    self.move_tab(1);
                    return FormEvent::Changed;
                }
                _ => {}
            }
        }
        if self.tab_focus {
            return match press.plain() {
                Some(Key::Left) => {
                    self.move_tab(-1);
                    FormEvent::Changed
                }
                Some(Key::Right) => {
                    self.move_tab(1);
                    FormEvent::Changed
                }
                Some(Key::Down | Key::Enter | Key::Tab) => {
                    self.tab_focus = false;
                    FormEvent::Changed
                }
                Some(Key::Esc) => FormEvent::Cancel,
                Some(Key::F(1)) => FormEvent::Help,
                // Typing goes into the tab: the focus leaves the bar and the key counts.
                _ if press.text.is_some() && !chord.ctrl && !chord.alt => {
                    self.tab_focus = false;
                    return self.key(press);
                }
                _ => FormEvent::None,
            };
        }
        let wrap = self.controls.get(self.focus).is_some_and(|c| c.wrap);
        let Some(kind) = self.controls.get(self.focus).map(|c| c.kind.clone()) else {
            return match press.plain() {
                Some(Key::Esc) => FormEvent::Cancel,
                Some(Key::Enter) => FormEvent::Submit,
                _ => FormEvent::None,
            };
        };
        // Up at the top of the first control goes back to the tab bar.
        if press.plain() == Some(Key::Up) && self.at_top() {
            self.tab_focus = true;
            return FormEvent::Changed;
        }
        if kind == Kind::Code {
            return self.code_key(press);
        }
        if chord.shift && !chord.ctrl && chord.key == Key::Tab {
            // From the first control back to the tab bar.
            if self.tabs.len() > 1
                && self.tab_focusable
                && self.focusable().first() == Some(&self.focus)
            {
                self.tab_focus = true;
            } else {
                self.move_focus(-1);
            }
            return FormEvent::Changed;
        }
        match press.plain() {
            Some(Key::Esc) => return FormEvent::Cancel,
            Some(Key::F(1)) => return FormEvent::Help,
            Some(Key::Tab) => {
                self.move_focus(1);
                return FormEvent::Changed;
            }
            Some(Key::Enter) if kind == Kind::Multi && !wrap => {
                return self.edit(&KeyPress::char('\n'));
            }
            Some(Key::Enter) => return FormEvent::Submit,
            _ => {}
        }
        match kind {
            Kind::Check if press.plain() == Some(Key::Space) || press.text == Some(' ') => {
                let c = &mut self.controls[self.focus];
                c.checked = !c.checked;
                self.settle();
                FormEvent::Changed
            }
            Kind::Option(values) if !values.is_empty() => {
                let step = match press.plain() {
                    Some(Key::Left) => -1,
                    Some(Key::Right) => 1,
                    Some(Key::Space) => 1,
                    _ => return FormEvent::None,
                };
                let c = &mut self.controls[self.focus];
                c.index = (c.index as isize + step).rem_euclid(values.len() as isize) as usize;
                self.settle();
                FormEvent::Changed
            }
            Kind::Text | Kind::Password | Kind::Multi => self.edit(press),
            Kind::List => self.list_key(press),
            _ => FormEvent::None,
        }
    }

    /// A key in the code control: the text window's keys; Esc (when nothing
    /// is asked) and F1 are the form's.
    fn code_key(&mut self, press: &KeyPress) -> FormEvent {
        let Some(code) = self.controls[self.focus].code.as_mut() else { return FormEvent::None };
        if code.window.prompt.is_none() && code.window.popup.is_none() {
            match press.plain() {
                Some(Key::Esc) => return FormEvent::Cancel,
                Some(Key::F(1)) => return FormEvent::Help,
                _ => {}
            }
        }
        if let crate::textwin::Outcome::Copy(text) = code.window.key(press) {
            self.copied = Some(text);
        }
        self.controls[self.focus].error = None;
        FormEvent::Changed
    }

    /// The text window of the code control `id`.
    pub fn code_window(&mut self, id: &str) -> Option<&mut crate::textwin::TextWindow> {
        self.control_mut(id).and_then(|c| c.code.as_mut()).map(|code| &mut *code.window)
    }

    /// Text from the clipboard, for the code control when it has the focus.
    /// `true` when it took it.
    pub fn paste_code(&mut self, text: &str) -> bool {
        match self.controls.get_mut(self.focus).and_then(|c| c.code.as_mut()) {
            Some(code) => {
                code.window.paste(text);
                true
            }
            None => false,
        }
    }

    /// Text to put on the clipboard (a copy in the code control), once.
    pub fn take_copied(&mut self) -> Option<String> {
        self.copied.take()
    }

    /// Tells the code controls how much room they have, and draws them once
    /// (the text view is read by `view`).
    pub fn set_code_size(&mut self, rows: usize, cols: usize) {
        for c in &mut self.controls {
            if let Some(code) = &mut c.code {
                code.view = Some(code.window.view(rows, cols));
            }
        }
    }

    fn list_key(&mut self, press: &KeyPress) -> FormEvent {
        let c = &mut self.controls[self.focus];
        let last = c.rows.len().saturating_sub(1);
        match press.plain() {
            Some(Key::Up) => c.selected = c.selected.saturating_sub(1),
            Some(Key::Down) => c.selected = (c.selected + 1).min(last),
            Some(Key::PageUp) => c.selected = c.selected.saturating_sub(LIST_ROWS),
            Some(Key::PageDown) => c.selected = (c.selected + LIST_ROWS).min(last),
            Some(Key::Home) => c.selected = 0,
            Some(Key::End) => c.selected = last,
            Some(Key::Space) => {
                if let Some(&item) = c.ids.get(c.selected)
                    && item < c.left_out.len()
                {
                    c.left_out[item] = !c.left_out[item];
                    return FormEvent::Changed;
                }
            }
            _ => {}
        }
        FormEvent::None
    }

    /// Gives the list `id` its rows, `ids` saying which of the `total` items
    /// each one is (what the user left out stays left out).
    pub fn set_rows(&mut self, id: &str, rows: Vec<ListRow>, ids: Vec<usize>, total: usize) {
        if let Some(c) = self.control_mut(id) {
            c.left_out.resize(total, false);
            c.ids = ids;
            c.selected = c.selected.min(rows.len().saturating_sub(1));
            c.rows = rows;
        }
    }

    /// The positions of the rows of the list `id` that were left out.
    pub fn left_out(&self, id: &str) -> Vec<bool> {
        self.control(id).map(|c| c.left_out.clone()).unwrap_or_default()
    }

    fn edit(&mut self, press: &KeyPress) -> FormEvent {
        let multi =
            self.controls[self.focus].kind == Kind::Multi && !self.controls[self.focus].wrap;
        let field = &mut self.controls[self.focus].field;
        if multi && matches!(press.plain(), Some(Key::Up | Key::Down)) {
            move_line(field, press.plain() == Some(Key::Down));
            return FormEvent::None;
        }
        if field.handle(press) {
            let max = self.controls[self.focus].max_len;
            if max > 0 && self.controls[self.focus].field.text().chars().count() > max {
                let kept: String =
                    self.controls[self.focus].field.text().chars().take(max).collect();
                self.controls[self.focus].field = TextField::new(&kept);
            }
            self.controls[self.focus].error = None;
            FormEvent::Changed
        } else {
            FormEvent::None
        }
    }

    /// What a window or the terminal draws.
    pub fn view(&self) -> FormView {
        let rows = self
            .rows()
            .into_iter()
            .map(|row| row.into_iter().map(|i| self.control_view(i)).collect())
            .collect();
        FormView {
            title: self.title.clone(),
            tabs: self.tabs.clone(),
            tab: self.tab,
            tab_focus: self.tab_focus,
            tab_dim: self.tab_focusable && !self.tab_focus,
            tab_lines: self.tab_lines(),
            tab_rows: self.tab_rows(),
            hint_variants: self.hint_variants(),
            rows,
            hint: self.hint(),
        }
    }

    fn control_view(&self, i: usize) -> ControlView {
        let c = &self.controls[i];
        let (kind, text, options) = match &c.kind {
            Kind::Text => ("text", c.field.text().to_owned(), Vec::new()),
            Kind::Password => ("password", "•".repeat(c.field.text().chars().count()), Vec::new()),
            Kind::Option(values) => ("option", c.value(), values.clone()),
            Kind::Check => ("check", String::new(), Vec::new()),
            Kind::ReadOnly => ("readonly", c.field.text().to_owned(), Vec::new()),
            Kind::Multi => ("multi", c.field.text().to_owned(), Vec::new()),
            Kind::Code => ("code", String::new(), Vec::new()),
            Kind::List => ("list", String::new(), Vec::new()),
        };
        let top = c.selected.saturating_sub(LIST_ROWS - 1);
        let lines = if c.kind == Kind::List {
            c.rows
                .iter()
                .enumerate()
                .skip(top)
                .take(LIST_ROWS)
                .map(|(n, row)| LineView {
                    text: row.text.clone(),
                    tone: if c.ids.get(n).is_some_and(|&item| c.left_out.get(item) == Some(&true)) {
                        Tone::Dim
                    } else {
                        row.tone
                    },
                    selected: n == c.selected && i == self.focus && !self.tab_focus,
                })
                .collect()
        } else {
            Vec::new()
        };
        ControlView {
            id: c.id.to_owned(),
            label: c.label.clone(),
            kind: kind.to_owned(),
            text,
            cursor: c.field.cursor(),
            selection: c.field.selection().unwrap_or((0, 0)),
            checked: c.checked,
            options,
            focused: i == self.focus && !self.tab_focus,
            error: c.error.clone().unwrap_or_default(),
            validity: c.validity,
            marked: c.marked,
            width: c.width,
            wrap: c.wrap,
            placeholder: c.placeholder.clone(),
            code: c
                .code
                .as_ref()
                .and_then(|code| code.view.clone())
                .map(|view| Box::new(crate::view::TextWindowView::of(view))),
            lines,
            more_above: top,
            more_below: if c.kind == Kind::List {
                c.rows.len().saturating_sub(top + LIST_ROWS)
            } else {
                0
            },
        }
    }
}

/// Moves the cursor of a multi-line field one line up or down, keeping the
/// column where it can.
fn move_line(field: &mut TextField, down: bool) {
    let text: Vec<char> = field.text().chars().collect();
    let cursor = field.cursor().min(text.len());
    let start = text[..cursor].iter().rposition(|c| *c == '\n').map_or(0, |p| p + 1);
    let column = cursor - start;
    if down {
        let Some(end) = text[cursor..].iter().position(|c| *c == '\n').map(|p| cursor + p) else {
            return;
        };
        let next_start = end + 1;
        let next_end = text[next_start..]
            .iter()
            .position(|c| *c == '\n')
            .map_or(text.len(), |p| next_start + p);
        field.set_cursor((next_start + column).min(next_end));
    } else {
        if start == 0 {
            return;
        }
        let prev_end = start - 1;
        let prev_start = text[..prev_end].iter().rposition(|c| *c == '\n').map_or(0, |p| p + 1);
        field.set_cursor((prev_start + column).min(prev_end));
    }
}

/// One control as a window or the terminal draws it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ControlView {
    /// Its name.
    pub id: String,
    /// Text in front of it.
    pub label: String,
    /// `text`, `password`, `option`, `check`, `readonly`, `multi` or `list`.
    pub kind: String,
    /// What it shows (dots for a password).
    pub text: String,
    /// Cursor position in characters, in a text control.
    pub cursor: usize,
    /// The selected characters (start, end) in a text control; equal when
    /// nothing is selected.
    pub selection: (usize, usize),
    /// A checkbox is ticked.
    pub checked: bool,
    /// All the values of an option.
    pub options: Vec<String>,
    /// The focus is here.
    pub focused: bool,
    /// What is wrong with it, empty when nothing.
    pub error: String,
    /// Whether what is typed is valid (`null`: not coloured).
    pub validity: Option<bool>,
    /// A read-only line that stands out.
    pub marked: bool,
    /// Columns of a text field that does not stretch (0: it stretches).
    pub width: usize,
    /// A multi-line text that wraps long lines.
    pub wrap: bool,
    /// A dim example shown while the text is empty.
    pub placeholder: String,
    /// The text window of a `code` control.
    pub code: Option<Box<crate::view::TextWindowView>>,
    /// The rows of a list that show now.
    pub lines: Vec<LineView>,
    /// Rows of the list above and below the ones shown.
    pub more_above: usize,
    /// See `more_above`.
    pub more_below: usize,
}

/// One row of a list as a window or the terminal draws it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LineView {
    /// The text.
    pub text: String,
    /// `normal`, `dim` or `bad`.
    pub tone: Tone,
    /// The cursor is on this row.
    pub selected: bool,
}

/// A form as a window or the terminal draws it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FormView {
    /// Window title.
    pub title: String,
    /// Tab names, empty without tabs.
    pub tabs: Vec<String>,
    /// The shown tab.
    pub tab: usize,
    /// The tab bar has the focus.
    pub tab_focus: bool,
    /// The shown tab is drawn quiet: the form can focus its tab bar and it
    /// does not have the focus now.
    pub tab_dim: bool,
    /// The text lines of the tallest tab (0: no tabs): every tab is given
    /// that room, so the window does not change size with the tab.
    pub tab_lines: usize,
    /// The most rows a tab has (0: no tabs), for the spacing between them.
    pub tab_rows: usize,
    /// The controls shown, by row.
    pub rows: Vec<Vec<ControlView>>,
    /// The bottom row.
    pub hint: String,
    /// Every bottom row the form can show (empty without tabs).
    pub hint_variants: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_moves_with_the_arrows_and_leaves_rows_out_with_space() {
        let mut f = Form::new("t", "go", vec![Control::list("l", "")]);
        let rows =
            (0..20).map(|i| ListRow { text: format!("row {i}"), tone: Tone::Normal }).collect();
        f.set_rows("l", rows, (0..20).collect(), 20);
        let view = f.view();
        let list = &view.rows[0][0];
        assert_eq!((list.lines.len(), list.more_below), (LIST_ROWS, 20 - LIST_ROWS));
        assert!(list.lines[0].selected);
        f.key(&KeyPress::key(Key::Down));
        assert_eq!(f.key(&KeyPress::key(Key::Space)), FormEvent::Changed);
        assert!(f.left_out("l")[1] && !f.left_out("l")[0]);
        assert_eq!(f.view().rows[0][0].lines[1].tone, Tone::Dim);
        // The window follows the cursor.
        f.key(&KeyPress::key(Key::End));
        let view = f.view();
        let list = &view.rows[0][0];
        assert_eq!(list.lines.last().map(|l| l.text.as_str()), Some("row 19"));
        assert_eq!(list.more_above, 20 - LIST_ROWS);
        // New rows keep what was left out.
        f.set_rows(
            "l",
            vec![ListRow { text: "x".into(), tone: Tone::Normal }; 20].clone(),
            (0..20).collect(),
            20,
        );
        assert!(f.left_out("l")[1]);
        assert_eq!(f.control("l").unwrap().selected, 19);
    }

    fn mask_form() -> Form {
        Form::new(
            "Select",
            "select",
            vec![
                Control::option("action", "Action", &["Select", "Unselect", "Keep only"], 0),
                Control::text("mask", "Mask", "*.jpg").on_row(1),
                Control::check("regex", "Regex", false).on_row(1),
                Control::check("case", "Case", false).on_row(2),
                Control::check("files", "Files", true).on_row(2),
                Control::read_only("count", "", "3 of 10 match"),
                Control::text("keys", "S3 keys", "").when("regex", "true"),
            ],
        )
        .with_keys(&[FormKey::Ai, FormKey::Saved])
    }

    #[test]
    fn tab_moves_among_the_controls_that_are_shown() {
        let mut f = mask_form();
        assert_eq!(f.controls[f.focus].id, "action");
        f.key(&KeyPress::key(Key::Tab));
        assert_eq!(f.controls[f.focus].id, "mask");
        f.key(&KeyPress::key(Key::Tab));
        assert_eq!(f.controls[f.focus].id, "regex");
        for _ in 0..3 {
            f.key(&KeyPress::key(Key::Tab));
        }
        // The read-only line is skipped, the hidden field is not there.
        assert_eq!(f.controls[f.focus].id, "action");
        f.key(&KeyPress::chord("Shift+Tab"));
        assert_eq!(f.controls[f.focus].id, "files");
    }

    #[test]
    fn space_flips_a_checkbox_and_a_conditional_field_appears() {
        let mut f = mask_form();
        f.move_focus(2);
        assert!(f.visible(5) && !f.visible(6));
        assert_eq!(f.key(&KeyPress::char(' ')), FormEvent::Changed);
        assert!(f.checked("regex") && f.visible(6));
        f.move_focus(1);
        f.move_focus(1);
        f.move_focus(1);
        assert_eq!(f.controls[f.focus].id, "keys");
        f.key(&KeyPress::char('x'));
        assert_eq!(f.value("keys"), "x");
        // Ticking it off hides the field and moves the focus out of it.
        f.focus = 2;
        f.key(&KeyPress::char(' '));
        assert!(!f.visible(6));
    }

    #[test]
    fn arrows_change_an_option_and_typing_edits_text() {
        let mut f = mask_form();
        f.key(&KeyPress::key(Key::Right));
        assert_eq!(f.value("action"), "Unselect");
        f.key(&KeyPress::key(Key::Left));
        f.key(&KeyPress::key(Key::Left));
        assert_eq!(f.value("action"), "Keep only");
        f.key(&KeyPress::key(Key::Tab));
        f.key(&KeyPress::char('x'));
        assert_eq!(f.value("mask"), "*.jpgx");
        f.key(&KeyPress::chord("Ctrl+U"));
        assert_eq!(f.value("mask"), "");
    }

    #[test]
    fn enter_submits_esc_cancels_and_declared_keys_are_reported() {
        let mut f = mask_form();
        assert_eq!(f.key(&KeyPress::key(Key::Enter)), FormEvent::Submit);
        assert_eq!(f.key(&KeyPress::key(Key::Esc)), FormEvent::Cancel);
        assert_eq!(f.key(&KeyPress::key(Key::F(1))), FormEvent::Help);
        assert_eq!(f.key(&KeyPress::chord("Ctrl+A")), FormEvent::Key(FormKey::Ai));
        assert_eq!(f.key(&KeyPress::chord("Ctrl+O")), FormEvent::Key(FormKey::Saved));
        // Not declared: Ctrl+T does nothing.
        assert_eq!(f.key(&KeyPress::chord("Ctrl+T")), FormEvent::None);
    }

    #[test]
    fn controls_with_one_row_number_share_a_line() {
        let f = mask_form();
        let rows = f.rows();
        assert_eq!(rows[0], vec![0]);
        assert_eq!(rows[1], vec![1, 2]);
        assert_eq!(rows[2], vec![3, 4]);
        assert_eq!(rows[3], vec![5]);
        assert_eq!(f.view().rows[1].len(), 2);
    }

    #[test]
    fn the_bottom_row_follows_the_focused_control() {
        let mut f = mask_form();
        let hint = f.hint();
        crate::hints::check(&hint).unwrap();
        assert!(hint.starts_with("Enter: select    Ctrl+A: AI    Ctrl+O: saved    ←/→: option"));
        f.move_focus(2);
        assert!(f.hint().contains("Space: flip"));
    }

    #[test]
    fn ctrl_u_undoes_an_ai_fill_only_when_there_is_one() {
        let mut f = mask_form();
        // Without an AI fill Ctrl+U clears the focused text, as always.
        f.focus = 1;
        assert_eq!(f.key(&KeyPress::chord("Ctrl+U")), FormEvent::Changed);
        assert_eq!(f.value("mask"), "");
        let mut f = mask_form();
        f.remember_for_undo();
        f.set_text("mask", "*.png");
        assert!(f.hint().contains("Ctrl+U: undo AI"), "{}", f.hint());
        crate::hints::check(&f.hint()).unwrap();
        assert_eq!(f.key(&KeyPress::chord("Ctrl+U")), FormEvent::Key(FormKey::Undo));
        let back = *f.undo.clone().unwrap();
        assert_eq!(back.value("mask"), "*.jpg");
    }

    #[test]
    fn tabs_show_their_own_controls() {
        let mut f = Form::new(
            "Edit script",
            "save",
            vec![
                Control::multi("code", "", "a\nb").on_tab(0),
                Control::text("title", "Title", "t").on_tab(1),
                Control::read_only("result", "", "ok").on_tab(2),
            ],
        )
        .with_tabs(&["Code", "Metadata", "Sandbox test"]);
        assert!(f.visible(0) && !f.visible(1));
        f.key(&KeyPress::chord("Ctrl+PageDown"));
        assert!(!f.visible(0) && f.visible(1));
        assert_eq!(f.controls[f.focus].id, "title");
        f.key(&KeyPress::chord("Ctrl+PageUp"));
        f.key(&KeyPress::chord("Ctrl+PageUp"));
        assert_eq!(f.tab, 2);
        crate::hints::check(&f.hint()).unwrap();
    }

    #[test]
    fn up_at_the_top_goes_back_to_the_tab_bar() {
        let mut f = Form::new(
            "Edit script",
            "save",
            vec![
                Control::multi("code", "", "a\nb").on_tab(0),
                Control::text("title", "Title", "t").on_tab(1),
                Control::text("short", "Short", "s").on_tab(1),
            ],
        )
        .with_tabs(&["Code", "Metadata"]);
        // On the second line Up moves in the text; on the first it leaves it.
        f.key(&KeyPress::key(Key::Down));
        f.key(&KeyPress::key(Key::Up));
        assert!(!f.tab_focus);
        crate::hints::check(&f.hint()).unwrap();
        assert!(f.hint().contains("Up: tab bar"), "{}", f.hint());
        f.key(&KeyPress::key(Key::Up));
        assert!(f.tab_focus);
        f.key(&KeyPress::key(Key::Right));
        assert_eq!(f.tab, 1);
        f.key(&KeyPress::key(Key::Down));
        assert!(!f.tab_focus);
        // The first control of the Metadata tab: Up goes to the bar again.
        f.key(&KeyPress::key(Key::Up));
        assert!(f.tab_focus);
        // The second control is not at the top: Up stays.
        f.key(&KeyPress::key(Key::Down));
        f.key(&KeyPress::key(Key::Tab));
        f.key(&KeyPress::key(Key::Up));
        assert!(!f.tab_focus);
    }

    #[test]
    fn a_multi_line_field_takes_enter_and_moves_by_line() {
        let mut f = Form::new("Code", "save", vec![Control::multi("code", "", "ab\ncd")]);
        f.key(&KeyPress::key(Key::Enter));
        assert_eq!(f.value("code"), "ab\ncd\n");
        f.key(&KeyPress::char('e'));
        f.key(&KeyPress::key(Key::Up));
        f.key(&KeyPress::char('X'));
        assert_eq!(f.value("code"), "ab\ncXd\ne");
        crate::hints::check(&f.hint()).unwrap();
    }

    #[test]
    fn a_code_control_edits_like_the_text_window_and_leaves_with_esc() {
        let rhai = Some(pnxr_preview::syntax::Language::Rhai);
        let mut f = Form::new("Script", "save", vec![Control::code("code", "let a = 1;", rhai, 4)]);
        f.set_code_size(10, 60);
        // Typing, Enter and Tab are the editor's, not the form's.
        f.key(&KeyPress::chord("Ctrl+End"));
        f.key(&KeyPress::key(Key::Enter));
        f.key(&KeyPress::key(Key::Tab));
        f.key(&KeyPress::char('x'));
        assert_eq!(f.value("code"), "let a = 1;\n    x");
        f.key(&KeyPress::chord("Ctrl+Z"));
        f.key(&KeyPress::chord("Ctrl+Z"));
        f.key(&KeyPress::chord("Ctrl+Z"));
        assert_eq!(f.value("code"), "let a = 1;");
        // The view carries the rows with colours and the cursor.
        f.set_code_size(10, 60);
        let view = f.view();
        let code = view.rows[0][0].code.as_ref().expect("a code view");
        assert_eq!(code.view.lines[0], "let a = 1;");
        assert!(!code.tinted.is_empty());
        assert!(code.view.caret.is_some());
        assert_eq!(f.key(&KeyPress::key(Key::Esc)), FormEvent::Cancel);
        assert_eq!(f.key(&KeyPress::key(Key::F(1))), FormEvent::Help);
    }

    #[test]
    fn a_password_is_drawn_as_dots() {
        let mut f = Form::new("Pack", "pack", vec![Control::password("pw", "Password")]);
        f.key(&KeyPress::char('a'));
        f.key(&KeyPress::char('b'));
        assert_eq!(f.view().rows[0][0].text, "••");
        assert_eq!(f.value("pw"), "ab");
    }
}
