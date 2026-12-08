//! The quick filter bar: a row above the active panel with a text field and
//! a few options. The listing narrows while the user types, and stays in
//! sight (a dialog would cover the very files being filtered).

use pnxr_config::Key;
use pnxr_panel::{FilterKinds, SideId};
use serde::Serialize;

use crate::app::App;
use crate::input::{KeyPress, TextField};

/// The state of the bar while it is open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilterBar {
    /// What is typed.
    pub field: TextField,
    /// The text is a regular expression.
    pub regex: bool,
    /// Files and folders, files only, or folders only.
    pub kinds: FilterKinds,
    /// The panel the bar filters: its side and place in the side.
    pub target: (SideId, usize),
}

/// What a front end draws for the bar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FilterBarView {
    /// What is typed.
    pub text: String,
    /// Cursor position in characters.
    pub cursor: usize,
    /// The regular expression option is on.
    pub regex: bool,
    /// `all`, `files` or `folders`.
    pub kinds: String,
    /// Why the text is not a valid regular expression, else empty.
    pub error: String,
    /// The shortcut of the regular expression option.
    pub regex_key: String,
    /// The shortcut of the type option.
    pub kinds_key: String,
}

/// The option that a click on the bar flips.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterOption {
    /// Regular expression on or off.
    Regex,
    /// Next choice of all / files / folders.
    Kinds,
}

impl FilterBar {
    /// The error of the text as a regular expression, if it is one.
    pub fn error(&self) -> Option<String> {
        if !self.regex || self.field.text().trim().is_empty() {
            return None;
        }
        pnxr_index::Mask::parse(&format!("re:{}", self.field.text().trim())).err().map(|e| e.reason)
    }

    /// What a front end draws.
    pub fn view(&self) -> FilterBarView {
        FilterBarView {
            text: self.field.text().to_owned(),
            cursor: self.field.cursor(),
            regex: self.regex,
            kinds: self.kinds.label().to_owned(),
            error: self.error().unwrap_or_default(),
            regex_key: REGEX_KEY.to_owned(),
            kinds_key: KINDS_KEY.to_owned(),
        }
    }
}

/// Shortcut of the regular expression option, while the bar is open.
pub const REGEX_KEY: &str = "Ctrl+R";
/// Shortcut of the type option, while the bar is open.
pub const KINDS_KEY: &str = "Ctrl+T";

impl App {
    /// Opens the bar on the active panel, holding the filter it has.
    pub(crate) fn open_filter_bar(&mut self) {
        let side = self.workspace.active_side();
        let tab = self.workspace.side(side).active_tab();
        let panel = self.workspace.active();
        self.filter_bar = Some(FilterBar {
            field: TextField::new(panel.filter()),
            regex: panel.filter_regex(),
            kinds: panel.filter_kinds(),
            target: (side, tab),
        });
    }

    /// The bar, when it is open on the panel that has the focus.
    pub fn filter_bar(&self) -> Option<&FilterBar> {
        let bar = self.filter_bar.as_ref()?;
        let (side, tab) = bar.target;
        (self.workspace.active_side() == side && self.workspace.side(side).active_tab() == tab)
            .then_some(bar)
    }

    /// The key row shown while the bar is open.
    pub fn filter_bar_hint(&self) -> Option<String> {
        self.filter_bar().map(|_| crate::hints::filter_bar())
    }

    /// Applies the bar's text and options to its panel.
    fn apply_filter_bar(&mut self) {
        let Some(bar) = &self.filter_bar else { return };
        let (text, regex, kinds) = (bar.field.text().to_owned(), bar.regex, bar.kinds);
        // A regular expression that does not compile filters nothing, and
        // the bar says why.
        let valid = bar.error().is_none();
        let (side, tab) = bar.target;
        let panel = &mut self.workspace.side_mut(side).tabs_mut()[tab];
        panel.set_filter_with(if valid { &text } else { "" }, regex && valid, kinds);
        self.update_quick_view();
    }

    /// Closes the bar. With `keep` the filter stays on the panel (and shows
    /// in its footer); without it, the panel shows everything again.
    pub(crate) fn close_filter_bar(&mut self, keep: bool) {
        if !keep && let Some(bar) = &self.filter_bar {
            let (side, tab) = bar.target;
            self.workspace.side_mut(side).tabs_mut()[tab].clear_filter();
        }
        if keep && self.filter_bar.as_ref().is_some_and(|b| b.error().is_some()) {
            // A broken expression is not kept: it filtered nothing.
            if let Some(bar) = &self.filter_bar {
                let (side, tab) = bar.target;
                self.workspace.side_mut(side).tabs_mut()[tab].clear_filter();
            }
        }
        self.filter_bar = None;
        self.update_quick_view();
    }

    /// A click on an option of the bar.
    pub fn filter_option(&mut self, option: FilterOption) {
        if self.filter_bar().is_none() {
            return;
        }
        if let Some(bar) = &mut self.filter_bar {
            match option {
                FilterOption::Regex => bar.regex = !bar.regex,
                FilterOption::Kinds => bar.kinds = bar.kinds.next(),
            }
        }
        self.apply_filter_bar();
    }

    /// A click in the field of the bar: the cursor goes to the character
    /// `cells` columns after character `skip`.
    pub fn filter_click(&mut self, skip: usize, cells: usize) {
        if self.filter_bar().is_none() {
            return;
        }
        if let Some(bar) = &mut self.filter_bar {
            let at = Self::bar_position(&bar.field, skip, cells);
            bar.field.set_cursor(at);
        }
    }

    /// The mouse dragged over the field of the bar, button held: selects.
    pub fn filter_drag(&mut self, skip: usize, cells: usize) {
        if let Some(bar) = &mut self.filter_bar {
            let at = Self::bar_position(&bar.field, skip, cells);
            bar.field.drag_to(at);
        }
    }

    /// A double click in the field of the bar: selects the word.
    pub fn filter_word(&mut self, skip: usize, cells: usize) {
        if let Some(bar) = &mut self.filter_bar {
            let at = Self::bar_position(&bar.field, skip, cells);
            bar.field.select_word_at(at);
        }
    }

    fn bar_position(field: &crate::TextField, skip: usize, cells: usize) -> usize {
        let text: Vec<char> = field.text().chars().collect();
        crate::input::char_at_cells(&text, skip, cells)
    }

    /// A key while the bar is open. Returns whether the bar took it.
    pub(crate) fn filter_bar_key(&mut self, press: &KeyPress) -> bool {
        if self.filter_bar.is_some() && self.filter_bar().is_none() {
            // The focus moved to another panel: the filter stays where it
            // is and the bar is gone.
            self.close_filter_bar(true);
            return false;
        }
        if self.filter_bar.is_none() {
            return false;
        }
        let chord = press.chord;
        match press.plain() {
            Some(Key::Esc) => return self.close_bar_and_clear(),
            Some(Key::Enter) => return self.close_bar_and_keep(),
            Some(Key::F(1)) => {
                let help = crate::dialogs::MessageDialog::help(
                    "Quick filter",
                    crate::help::filter_bar_lines(
                        &self.context.keymap.shortcut_text(pnxr_config::Action::QuickFilter),
                    ),
                );
                self.overlay = Some(crate::dialogs::Overlay::Message(help));
                return true;
            }
            // The list moves while the filter is typed.
            Some(Key::Up) => return self.move_under_bar(-1),
            Some(Key::Down) => return self.move_under_bar(1),
            Some(Key::PageUp) => return self.move_under_bar(-(self.page.max(1) as isize)),
            Some(Key::PageDown) => return self.move_under_bar(self.page.max(1) as isize),
            _ => {}
        }
        if chord.ctrl && !chord.alt && !chord.shift {
            match chord.key {
                Key::Char('r') => {
                    self.filter_option(FilterOption::Regex);
                    return true;
                }
                Key::Char('t') => {
                    self.filter_option(FilterOption::Kinds);
                    return true;
                }
                _ => {}
            }
        }
        // The key that opened the bar closes it, keeping the filter.
        if self.context.keymap.action_for(&chord) == Some(pnxr_config::Action::QuickFilter) {
            return self.close_bar_and_keep();
        }
        let changed = self.filter_bar.as_mut().is_some_and(|bar| bar.field.handle(press));
        if changed {
            self.apply_filter_bar();
        }
        true
    }

    fn close_bar_and_clear(&mut self) -> bool {
        self.close_filter_bar(false);
        true
    }

    fn close_bar_and_keep(&mut self) -> bool {
        self.close_filter_bar(true);
        true
    }

    fn move_under_bar(&mut self, lines: isize) -> bool {
        self.workspace.active_mut().move_cursor(lines);
        true
    }
}
