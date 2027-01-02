//! The mouse: clicking rows, the wheel, and dragging files between the
//! panels or in from other programs. The terminal and the window both call
//! these; what a click means is decided here.

use std::path::PathBuf;

use pnxr_config::Key;
use pnxr_panel::SideId;
use pnxr_vfs::VfsPath;

use super::{App, InputPurpose, KeyPress, Overlay, display_location, side_index};
use crate::form::Kind;

/// The most keys a click on a list row may press to bring the cursor there.
const MOST_STEPS: usize = 5000;

impl App {
    /// A click on visible row `row` (0 is the first row shown) of `side`:
    /// that side gets the focus and the cursor moves to the row.
    pub fn click_row(&mut self, side: SideId, row: usize) {
        if self.overlay.is_some() {
            return;
        }
        self.workspace.set_active(side);
        let offset = self.scroll[side_index(side)];
        let panel = self.workspace.side_mut(side).panel_mut();
        if panel.entries().is_empty() {
            return;
        }
        panel.set_cursor(offset + row);
        self.update_quick_view();
    }

    /// The wheel over `side`: moves the cursor by `lines` rows.
    pub fn scroll_rows(&mut self, side: SideId, lines: isize) {
        if self.overlay.is_some() {
            return;
        }
        // The wheel over the quick view scrolls it; the focus stays put.
        if self.quick_view.is_some() && side != self.workspace.active_side() {
            if let Some(Some(viewer)) = &mut self.quick_view {
                let page = self.page.max(1);
                viewer.scroll_by(lines, page);
            }
            return;
        }
        self.workspace.set_active(side);
        self.workspace.side_mut(side).panel_mut().move_cursor(lines);
        self.update_quick_view();
    }

    /// Row `row` of `from` was dragged onto `to`: asks to copy it (or the
    /// selection, when the row is part of it) into the folder shown there.
    pub fn drag_rows(&mut self, from: SideId, row: usize, to: SideId) {
        if from == to || self.overlay.is_some() {
            return;
        }
        let offset = self.scroll[side_index(from)];
        let panel = self.workspace.side(from).panel();
        let Some(entry) = panel.entries().get(offset + row) else { return };
        let paths = if panel.is_selected(&entry.name) {
            panel.targets()
        } else if entry.name == pnxr_panel::PARENT {
            return;
        } else {
            vec![panel.location().join(&entry.name)]
        };
        self.drop_paths(to, paths);
    }

    /// Files from another program were dropped on `side`.
    pub fn drop_files(&mut self, side: SideId, files: &[PathBuf]) {
        let paths: Vec<VfsPath> =
            files.iter().filter_map(|file| VfsPath::from_local(file.clone()).ok()).collect();
        self.drop_paths(side, paths);
    }

    /// Asks whether to copy `paths` into the folder `side` shows.
    pub fn drop_paths(&mut self, side: SideId, paths: Vec<VfsPath>) {
        if paths.is_empty() || self.overlay.is_some() {
            return;
        }
        let destination = display_location(self.workspace.side(side).panel().location());
        let prompt = format!("Copy {} to:", Self::count_text(&paths));
        self.ask("Copy", &prompt, &destination, InputPurpose::CopyTo(paths));
    }
}

// ------------------------------------------------- the mouse in the windows

impl App {
    /// The cursor of the list of the window on screen that `what` names
    /// (`choose`, `job`, `setting`).
    fn list_cursor(&self, what: &str) -> Option<usize> {
        match (&self.overlay, what) {
            (Some(Overlay::Choose(dialog)), "choose") => Some(dialog.cursor),
            (Some(Overlay::Jobs(view)), "job") => Some(view.cursor),
            (Some(Overlay::Settings(screen)), "setting") => Some(screen.cursor),
            _ => None,
        }
    }

    /// A click on row `index` of the list of the window on screen: the
    /// cursor goes there, as if the arrow keys had moved it (so everything a
    /// key does on the way still happens). With `open` (a double click) the
    /// row is then chosen, as Enter does.
    pub fn pick_list(&mut self, what: &str, index: usize, open: bool) {
        let mut turned = None;
        for _ in 0..MOST_STEPS {
            let Some(at) = self.list_cursor(what) else { return };
            if at == index {
                break;
            }
            let down = index > at;
            // Passing the row (a list that wraps round) means it is not
            // reachable.
            if turned.is_some_and(|before| before != down) {
                break;
            }
            turned = Some(down);
            self.handle_key(KeyPress::key(if down { Key::Down } else { Key::Up }));
            if self.list_cursor(what) == Some(at) {
                break;
            }
        }
        if open && self.list_cursor(what) == Some(index) {
            self.handle_key(KeyPress::key(Key::Enter));
        }
    }

    /// The wheel over a window: moves its cursor, or scrolls it, by `lines`
    /// rows, as the Up and Down keys do.
    pub fn scroll_overlay(&mut self, lines: isize) {
        if let Some(Overlay::Text(w)) = &mut self.overlay {
            w.scroll_by(lines);
            return;
        }
        // Some windows close at any key (a help the terminal shows whole, a
        // log): the wheel must not.
        let moves = match &self.overlay {
            None => false,
            Some(Overlay::Help) => self.graphical,
            Some(Overlay::Message(dialog)) => !dialog.is_log(),
            Some(_) => true,
        };
        if !moves {
            return;
        }
        // The wheel over text scrolls it and leaves the selection alone.
        let page = self.page.max(1);
        if let Some(Overlay::Viewer(viewer)) = &mut self.overlay
            && viewer.can_select()
        {
            viewer.scroll_by(lines, page);
            return;
        }
        let key = if lines < 0 { Key::Up } else { Key::Down };
        for _ in 0..lines.unsigned_abs() {
            self.handle_key(KeyPress::key(key));
        }
    }

    /// A click in the one-line field of a question: the cursor goes to the
    /// character `cells` columns after character `skip`.
    pub fn input_click(&mut self, skip: usize, cells: usize) {
        if let Some(Overlay::Input(dialog)) = &mut self.overlay {
            let at = Self::field_position(&dialog.shown(), skip, cells);
            dialog.field.set_cursor(at);
        }
    }

    /// The mouse dragged over the field of a question, button held.
    pub fn input_drag(&mut self, skip: usize, cells: usize) {
        if let Some(Overlay::Input(dialog)) = &mut self.overlay {
            let at = Self::field_position(&dialog.shown(), skip, cells);
            dialog.field.drag_to(at);
        }
    }

    /// A double click in the field of a question: selects the word.
    pub fn input_word(&mut self, skip: usize, cells: usize) {
        if let Some(Overlay::Input(dialog)) = &mut self.overlay {
            let at = Self::field_position(&dialog.shown(), skip, cells);
            dialog.field.select_word_at(at);
        }
    }

    fn field_position(field: &crate::TextField, skip: usize, cells: usize) -> usize {
        let text: Vec<char> = field.text().chars().collect();
        crate::input::char_at_cells(&text, skip, cells)
    }

    /// A click on the control `id` of a form, `line` lines and `cells`
    /// columns (after character `skip` of the line) into its text: the focus
    /// goes there; a box is flipped; a text field puts its cursor there.
    pub fn form_click(&mut self, id: &str, line: usize, skip: usize, cells: usize) {
        let kind = {
            let Some(Overlay::Form(dialog)) = &mut self.overlay else { return };
            if !dialog.form.focus_control(id) {
                return;
            }
            dialog.form.control(id).map(|c| c.kind.clone())
        };
        match kind {
            Some(Kind::Check) => self.handle_key(KeyPress::key(Key::Space)),
            Some(Kind::Text | Kind::Password | Kind::Multi) => {
                if let Some(Overlay::Form(dialog)) = &mut self.overlay {
                    dialog.form.click_text(line, skip, cells);
                }
            }
            _ => {}
        }
    }

    /// The mouse dragged over the text control `id` of a form, button held:
    /// the text from where the press was to here is selected.
    pub fn form_drag(&mut self, id: &str, line: usize, skip: usize, cells: usize) {
        if let Some(Overlay::Form(dialog)) = &mut self.overlay
            && dialog.form.focused_id() == Some(id)
        {
            dialog.form.drag_text(line, skip, cells);
        }
    }

    /// A double click on the text control `id` of a form: selects the word.
    pub fn form_word(&mut self, id: &str, line: usize, skip: usize, cells: usize) {
        if let Some(Overlay::Form(dialog)) = &mut self.overlay
            && dialog.form.focus_control(id)
        {
            dialog.form.word_text(line, skip, cells);
        }
    }

    /// A click on an option of a form: the focus goes there and the next
    /// value (the one before, with `back`) is chosen.
    pub fn form_step(&mut self, id: &str, back: bool) {
        {
            let Some(Overlay::Form(dialog)) = &mut self.overlay else { return };
            if !dialog.form.focus_control(id) {
                return;
            }
        }
        self.handle_key(KeyPress::key(if back { Key::Left } else { Key::Right }));
    }

    /// A click on row `row` (counted from the first of the list, not of
    /// those shown) of the list `id` of a form; with `toggle` (a double
    /// click) the row is left out of, or put back into, what the form does.
    pub fn form_row(&mut self, id: &str, row: usize, toggle: bool) {
        {
            let Some(Overlay::Form(dialog)) = &mut self.overlay else { return };
            if !dialog.form.focus_control(id) {
                return;
            }
            dialog.form.click_list(row);
        }
        if toggle {
            self.handle_key(KeyPress::key(Key::Space));
        }
    }

    /// A click on tab `tab` of a form, as Ctrl+PgUp and Ctrl+PgDn change it.
    pub fn form_tab(&mut self, tab: usize) {
        for _ in 0..16 {
            let Some(Overlay::Form(dialog)) = &self.overlay else { return };
            let (now, count) = dialog.form.tab_state();
            if now == tab || tab >= count {
                return;
            }
            let key = if tab > now { Key::PageDown } else { Key::PageUp };
            let mut press = KeyPress::key(key);
            press.chord.ctrl = true;
            self.handle_key(press);
        }
    }
}

// ------------------------------------------------------------- hit areas

/// A place of the screen the mouse can click, in cells (the terminal
/// draws these while it draws a window; the window of the desktop has its own
/// way and calls the methods above).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    /// Left column.
    pub x: u16,
    /// Top row.
    pub y: u16,
    /// Columns.
    pub width: u16,
    /// Rows.
    pub height: u16,
    /// What a click there means.
    pub target: Target,
}

/// What a click on a [`Hit`] does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// A text field of a form: the cursor goes to the clicked character.
    /// `skip` characters (and `top` lines) are scrolled out of sight.
    Text {
        /// The control.
        id: String,
        /// Characters hidden at the start of the lines.
        skip: usize,
        /// Lines hidden above.
        top: usize,
    },
    /// A box of a form.
    Check(String),
    /// An option of a form; the first two columns go back.
    Option(String),
    /// A tab of a form.
    Tab(usize),
    /// The rows of a list of a form; `first` is the place of the first row.
    FormRows {
        /// The control.
        id: String,
        /// The place of the first row drawn.
        first: usize,
    },
    /// The field of the quick filter bar.
    BarField {
        /// Characters hidden at the start.
        skip: usize,
    },
    /// An option of the quick filter bar.
    BarOption(crate::filter_bar::FilterOption),
    /// The field of a question.
    Input {
        /// Characters hidden at the start.
        skip: usize,
    },
    /// Rows of the list of a window (`choose`, `job`, `setting`), `per` cells
    /// tall each, the first one being item `first`.
    List {
        /// Which list.
        what: &'static str,
        /// The place of the first item drawn.
        first: usize,
        /// Cells each item takes (at least 1).
        per: u16,
    },
    /// The text of the viewer: a press selects, a drag extends the selection.
    ViewerText {
        /// The quick view beside the panel, not the window.
        quick: bool,
    },
    /// A button or row of the command list (`category`, `command`).
    Pick {
        /// Which kind.
        what: &'static str,
        /// Its place.
        index: usize,
    },
}

impl Hit {
    /// A hit area.
    pub fn new(x: u16, y: u16, width: u16, height: u16, target: Target) -> Self {
        Hit { x, y, width, height, target }
    }

    fn contains(&self, x: u16, y: u16) -> bool {
        x >= self.x
            && x < self.x.saturating_add(self.width)
            && y >= self.y
            && y < self.y.saturating_add(self.height)
    }
}

/// Where one panel was drawn: its cells, borders included.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PaneArea {
    /// The side.
    pub side: SideId,
    /// The place of the panel in the list of its side.
    pub index: usize,
    /// Column of the left border.
    pub x: u16,
    /// Row of the top border.
    pub y: u16,
    /// Width in cells.
    pub width: u16,
    /// Height in cells.
    pub height: u16,
}

impl PaneArea {
    /// Whether the cell is inside.
    pub fn contains(&self, x: u16, y: u16) -> bool {
        x >= self.x && x < self.x + self.width && y >= self.y && y < self.y + self.height
    }
}

impl App {
    /// Forgets the hit areas (the terminal draws them again).
    pub fn clear_hits(&mut self) {
        self.hits.clear();
        self.pane_areas.clear();
    }

    /// Notes where a panel is on screen.
    pub fn add_pane_area(&mut self, area: PaneArea) {
        self.pane_areas.push(area);
    }

    /// The panel drawn at the cell, if any.
    pub fn pane_at(&self, x: u16, y: u16) -> Option<PaneArea> {
        self.pane_areas.iter().copied().find(|area| area.contains(x, y))
    }

    /// The window measured the stacked panels of `side`: `fit` of them fit
    /// and each shows `rows` rows of entries.
    pub fn set_stack_geometry(&mut self, side: SideId, fit: usize, rows: usize) {
        self.stack_geometry[side_index(side)] = Some((fit.max(1), rows.max(1)));
    }

    /// Gives the focus to the panel `index` of `side` (a click on a stacked
    /// panel that was not the one in focus).
    pub fn focus_panel(&mut self, side: SideId, index: usize) {
        if self.overlay.is_some() {
            return;
        }
        self.workspace.set_active(side);
        self.workspace.side_mut(side).select_tab(index);
        self.update_quick_view();
    }

    /// Notes a place the mouse can click in the window being drawn.
    pub fn add_hit(&mut self, hit: Hit) {
        self.hits.push(hit);
    }

    /// The mouse moved to the cell `(x, y)` with the button still held after
    /// a press in a text field: extends the selection there (outside the
    /// field too: above or left of it counts as its start).
    pub fn drag_at(&mut self, x: u16, y: u16) {
        let Some(mut hit) = self.drag_from.clone() else { return };
        if let Target::ViewerText { quick } = hit.target {
            let page = usize::from(hit.height).max(1);
            if let Some(viewer) = self.pointer_viewer(quick) {
                if y < hit.y {
                    viewer.scroll_by(-1, page);
                    let top = viewer.scroll;
                    viewer.select_to((top, 0));
                } else if y >= hit.y.saturating_add(hit.height) {
                    viewer.scroll_by(1, page);
                    let bottom = viewer.scroll + page - 1;
                    viewer.select_to((bottom, usize::MAX));
                } else if let Some(spot) = viewer.locate(
                    usize::from(hit.width),
                    usize::from(x.saturating_sub(hit.x)),
                    usize::from(y - hit.y),
                ) {
                    viewer.select_to(spot);
                }
            }
            return;
        }
        // The rows of a multi-line field are hit areas of their own: the one
        // nearest to the pointer (in the same field) is the line.
        if let Target::Text { id, .. } = &hit.target {
            let same =
                |h: &&Hit| matches!(&h.target, Target::Text { id: other, .. } if other == id);
            let rows = self.hits.iter().filter(same);
            if let Some(row) = rows.min_by_key(|h| {
                if y < h.y {
                    h.y - y
                } else if y >= h.y + h.height {
                    y - (h.y + h.height - 1)
                } else {
                    0
                }
            }) {
                hit = row.clone();
            }
        }
        let dx = usize::from(x.saturating_sub(hit.x));
        let dy =
            usize::from(y.saturating_sub(hit.y)).min(usize::from(hit.height.saturating_sub(1)));
        // Past the right edge is the end of what is shown.
        let dx =
            if x >= hit.x.saturating_add(hit.width) { usize::from(hit.width) + 1000 } else { dx };
        match hit.target {
            Target::Text { id, skip, top } => self.form_drag(&id, top + dy, skip, dx),
            Target::Input { skip } => self.input_drag(skip, dx),
            Target::BarField { skip } => self.filter_drag(skip, dx),
            _ => {}
        }
    }

    /// Whether a button is held after a press in a text field.
    pub fn is_dragging(&self) -> bool {
        self.drag_from.is_some()
    }

    /// The button was let go: a drag in a field is over.
    pub fn drag_end(&mut self) {
        if let Some(Target::ViewerText { quick }) = self.drag_from.as_ref().map(|h| h.target.clone()) {
            self.viewer_release(quick);
        }
        self.drag_from = None;
    }

    /// A click at the cell `(x, y)` on the quick filter bar (drawn without
    /// any window open). Returns whether the bar took it.
    pub fn bar_click_at(&mut self, x: u16, y: u16, double: bool) -> bool {
        let Some(hit) = self.hits.iter().find(|h| h.contains(x, y)).cloned() else {
            return false;
        };
        let dx = usize::from(x - hit.x);
        match hit.target {
            Target::BarField { skip } => {
                // A button held and moved goes on selecting in the field.
                self.drag_from = Some(hit.clone());
                if double {
                    self.filter_word(skip, dx);
                } else {
                    self.filter_click(skip, dx);
                }
            }
            Target::BarOption(option) => self.filter_option(option),
            _ => return false,
        }
        true
    }

    /// A click at the cell `(x, y)` while a window is open; `double` when it
    /// is the second of a double click. Returns whether anything was there.
    pub fn click_at(&mut self, x: u16, y: u16, double: bool) -> bool {
        self.click_at_n(x, y, if double { 2 } else { 1 })
    }

    /// A press at `(x, y)` on the text of the quick view (no window open).
    /// Returns whether it was there.
    pub fn click_quick_text(&mut self, x: u16, y: u16, count: u8) -> bool {
        let there = self
            .hits
            .iter()
            .any(|h| h.target == (Target::ViewerText { quick: true }) && h.contains(x, y));
        there && self.click_at_n(x, y, count)
    }

    /// [`Self::click_at`] for the `count`th click in a row at the same place
    /// (1, 2 or 3: text in the viewer selects a word on the second and a
    /// line on the third).
    pub fn click_at_n(&mut self, x: u16, y: u16, count: u8) -> bool {
        let double = count >= 2;
        let Some(hit) = self.hits.iter().rev().find(|hit| hit.contains(x, y)).cloned() else {
            return false;
        };
        let (dx, dy) = (usize::from(x - hit.x), usize::from(y - hit.y));
        // A button held and moved goes on selecting in the field it began in.
        self.drag_from =
            matches!(
                hit.target,
                Target::Text { .. } | Target::Input { .. } | Target::ViewerText { .. }
            )
                .then(|| hit.clone());
        match hit.target {
            Target::Text { id, skip, top } => {
                if double {
                    self.form_word(&id, top + dy, skip, dx);
                } else {
                    self.form_click(&id, top + dy, skip, dx);
                }
            }
            Target::Check(id) => self.form_click(&id, 0, 0, 0),
            Target::Option(id) => self.form_step(&id, dx < 2),
            Target::Tab(tab) => self.form_tab(tab),
            Target::FormRows { id, first } => self.form_row(&id, first + dy, double),
            Target::Input { skip } => {
                if double {
                    self.input_word(skip, dx);
                } else {
                    self.input_click(skip, dx);
                }
            }
            Target::BarField { skip } => self.filter_click(skip, dx),
            Target::BarOption(option) => self.filter_option(option),
            Target::List { what, first, per } => {
                self.pick_list(what, first + dy / usize::from(per.max(1)), double);
            }
            Target::Pick { what, index } => self.pick(what, index),
            Target::ViewerText { quick } => {
                if let Some(viewer) = self.pointer_viewer(quick)
                    && let Some(spot) = viewer.locate(usize::from(hit.width), dx, dy)
                {
                    match count {
                        0 | 1 => viewer.select_from(spot),
                        2 => viewer.select_word(spot),
                        _ => viewer.select_line(spot.0),
                    }
                }
            }
        }
        true
    }
}
