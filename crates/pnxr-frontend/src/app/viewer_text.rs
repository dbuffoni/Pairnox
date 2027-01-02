//! Selecting and copying text in the viewer: the keys, and what the mouse
//! of each front end calls (see `viewer_select` for the model).

use pnxr_config::Key;

use super::{App, Overlay};
use crate::input::KeyPress;
use crate::viewer::Viewer;
use crate::viewer_select::{COPY_LIMIT, Reach};

impl App {
    /// A key in the viewer that has to do with the selection. `Some` when the
    /// key was used. Shift+arrows, Shift+PageUp/PageDown, Shift+Home/End and
    /// Ctrl+Shift+Home/End select, Ctrl+A selects all, Ctrl+C copies; the plain
    /// keys that move the text end the selection; Esc ends it before it
    /// closes the window.
    pub(super) fn viewer_select_key(
        &mut self,
        viewer: &mut Viewer,
        press: &KeyPress,
        page: usize,
    ) -> Option<()> {
        if !viewer.can_select() {
            return None;
        }
        let chord = press.chord;
        let reach = match (chord.key, chord.shift, chord.ctrl) {
            (Key::Up, true, false) => Some(Reach::Up),
            (Key::Down, true, false) => Some(Reach::Down),
            (Key::Left, true, false) => Some(Reach::Left),
            (Key::Right, true, false) => Some(Reach::Right),
            (Key::PageUp, true, false) => Some(Reach::PageUp),
            (Key::PageDown, true, false) => Some(Reach::PageDown),
            (Key::Home, true, false) => Some(Reach::LineStart),
            (Key::End, true, false) => Some(Reach::LineEnd),
            (Key::Home, true, true) => Some(Reach::FileStart),
            (Key::End, true, true) => Some(Reach::FileEnd),
            _ => None,
        };
        if chord.alt {
            return None;
        }
        if let Some(reach) = reach {
            viewer.extend_selection(reach, page);
            return Some(());
        }
        if chord.ctrl && !chord.shift && chord.key == Key::Char('a') {
            viewer.select_all();
            return Some(());
        }
        if chord.ctrl && !chord.shift && chord.key == Key::Char('c') {
            self.copy_viewer_selection(viewer);
            return Some(());
        }
        if press.plain() == Some(Key::Esc) && viewer.has_selection() {
            viewer.clear_selection();
            return Some(());
        }
        // Plain keys that move the text end the selection (and then act).
        if matches!(
            press.plain(),
            Some(
                Key::Up
                    | Key::Down
                    | Key::PageUp
                    | Key::PageDown
                    | Key::Home
                    | Key::End
                    | Key::Space
            )
        ) {
            viewer.clear_selection();
        }
        None
    }

    /// Ctrl+C: the selected text goes to the clipboard.
    pub(super) fn copy_viewer_selection(&mut self, viewer: &Viewer) {
        let Some(text) = viewer.selected_text() else { return };
        if text.len() > COPY_LIMIT {
            return self.set_error(format!(
                "The selection is over {} MiB: select less to copy it",
                COPY_LIMIT >> 20
            ));
        }
        let characters = text.chars().count();
        self.clipboard = Some(text);
        self.set_status(format!("Copied {characters} characters"));
    }

    /// The viewer the mouse works on: the open window's, or the quick view's.
    pub(super) fn pointer_viewer(&mut self, quick: bool) -> Option<&mut Viewer> {
        if quick {
            return match &mut self.quick_view {
                Some(Some(viewer)) => Some(viewer),
                _ => None,
            };
        }
        match &mut self.overlay {
            Some(Overlay::Viewer(viewer)) => Some(viewer),
            _ => None,
        }
    }

    /// A press at `(row, column)` of the text on show (`row` counts from the
    /// first visible line; `count` is 1, 2 (a word) or 3 (a line)).
    pub fn viewer_press(&mut self, quick: bool, row: usize, column: usize, count: u8) {
        let Some(viewer) = self.pointer_viewer(quick) else { return };
        let line = viewer.scroll + row;
        match count {
            0 | 1 => viewer.select_from((line, column)),
            2 => viewer.select_word((line, column)),
            _ => viewer.select_line(line),
        }
    }

    /// The pointer moved with the button held. A `row` above the text
    /// (`None`) or below it (`Some(rows)` of or past the visible ones) scrolls
    /// by a line and takes the edge.
    pub fn viewer_drag(&mut self, quick: bool, row: i64, column: usize, visible: usize) {
        let Some(viewer) = self.pointer_viewer(quick) else { return };
        if viewer.selection.is_none() {
            return;
        }
        if row < 0 {
            viewer.scroll_by(-1, visible.max(1));
            let line = viewer.scroll;
            viewer.select_to((line, 0));
        } else if row as usize >= visible.max(1) {
            viewer.scroll_by(1, visible.max(1));
            let line = viewer.scroll + visible.saturating_sub(1);
            viewer.select_to((line, usize::MAX));
        } else {
            let line = viewer.scroll + row as usize;
            viewer.select_to((line, column));
        }
    }

    /// The button was let go: a click that moved nowhere selects nothing.
    pub fn viewer_release(&mut self, quick: bool) {
        if let Some(viewer) = self.pointer_viewer(quick)
            && viewer.selection.is_some_and(|s| s.is_empty())
        {
            viewer.clear_selection();
        }
    }

    /// Copies what the quick view has selected (the window's own viewer takes
    /// Ctrl+C itself).
    pub fn copy_quick_view_selection(&mut self) {
        if let Some(Some(viewer)) = self.quick_view.take() {
            self.copy_viewer_selection(&viewer);
            self.quick_view = Some(Some(viewer));
        }
    }
}
