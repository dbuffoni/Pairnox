//! Two sides, each with a list of panels shown as tabs or stacked.

use pnxr_index::SortSpec;
use pnxr_vfs::VfsPath;

use crate::panel::{Listing, LoadRequest, Panel, Recovered};

/// Left or right half of the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SideId {
    /// Left side.
    Left,
    /// Right side.
    Right,
}

impl SideId {
    /// The other side.
    pub fn other(self) -> SideId {
        match self {
            SideId::Left => SideId::Right,
            SideId::Right => SideId::Left,
        }
    }
}

/// How a side shows its panels. The panels are the same either way (a tab
/// and a stacked panel are one thing), only the view differs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SideMode {
    /// One panel at a time, with a row of tabs when there are several.
    #[default]
    Tabs,
    /// The panels one below the other (a horizontal split), as many as fit.
    Stacked,
}

/// The default and the least number of rows a stacked panel gets (title,
/// border and four entries).
pub const MIN_STACK_ROWS: u16 = 6;

/// Which stacked panels are shown and how tall each one is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StackLayout {
    /// Index of the first panel shown.
    pub first: usize,
    /// Height in rows of each shown panel, from `first` on. Together they
    /// fill the rows given.
    pub heights: Vec<u16>,
    /// How many panels the side has.
    pub total: usize,
}

impl StackLayout {
    /// How many panels are shown.
    pub fn shown(&self) -> usize {
        self.heights.len()
    }

    /// Whether the panel `index` is shown.
    pub fn contains(&self, index: usize) -> bool {
        index >= self.first && index < self.first + self.heights.len()
    }

    /// Whether panels are hidden above (`-1`), below (`1`) or not at all.
    pub fn hidden_above(&self) -> usize {
        self.first
    }

    /// How many panels are hidden below the last one shown.
    pub fn hidden_below(&self) -> usize {
        self.total - self.first - self.heights.len()
    }
}

/// Which stacked panels to show in `rows` rows when none gets fewer than
/// `min_rows`. As many as fit are shown, from the top of the list; the ones
/// that do not fit disappear from the bottom and come back as soon as there
/// is room again. The panel in focus (`active`) is always shown: when it
/// would be hidden the view moves down just far enough. `first` is where the
/// previous view began.
pub fn stack_layout(
    count: usize,
    active: usize,
    first: usize,
    rows: u16,
    min_rows: u16,
) -> StackLayout {
    let min_rows = min_rows.max(1);
    let fit = usize::from((rows / min_rows).max(1)).min(count.max(1));
    let count = count.max(1);
    let active = active.min(count - 1);
    let mut first = first.min(count - fit);
    if active < first {
        first = active;
    } else if active >= first + fit {
        first = active + 1 - fit;
    }
    // The rows left over go to the panels shown, the first ones getting
    // the extra row.
    let rows = rows.max(1);
    let each = rows / fit as u16;
    let extra = usize::from(rows % fit as u16);
    let heights = (0..fit).map(|i| each + u16::from(i < extra)).collect();
    StackLayout { first, heights, total: count }
}

/// The panels of one side; there is always at least one.
#[derive(Debug, Clone)]
pub struct Side {
    tabs: Vec<Panel>,
    active: usize,
    mode: SideMode,
    /// The first panel of the stacked view, kept between drawings.
    first: usize,
}

impl Side {
    /// A side with one panel.
    pub fn new(panel: Panel) -> Self {
        Side { tabs: vec![panel], active: 0, mode: SideMode::Tabs, first: 0 }
    }

    /// How the panels are shown.
    pub fn mode(&self) -> SideMode {
        self.mode
    }

    /// Shows the panels as tabs or stacked.
    pub fn set_mode(&mut self, mode: SideMode) {
        self.mode = mode;
    }

    /// Switches between tabs and stacked panels.
    pub fn toggle_mode(&mut self) -> SideMode {
        self.mode = match self.mode {
            SideMode::Tabs => SideMode::Stacked,
            SideMode::Stacked => SideMode::Tabs,
        };
        self.mode
    }

    /// The stacked panels to draw in `rows` rows (see [`stack_layout`]);
    /// remembers where the view begins so it only moves when it has to.
    pub fn stack(&mut self, rows: u16, min_rows: u16) -> StackLayout {
        let layout = stack_layout(self.tabs.len(), self.active, self.first, rows, min_rows);
        self.first = layout.first;
        layout
    }

    /// Adds a panel at the end of the list (restoring a saved layout).
    pub fn push_panel(&mut self, panel: Panel) {
        self.tabs.push(panel);
    }

    /// The panels, mutably.
    pub fn tabs_mut(&mut self) -> &mut [Panel] {
        &mut self.tabs
    }

    /// The visible panel.
    pub fn panel(&self) -> &Panel {
        &self.tabs[self.active]
    }

    /// The visible panel, mutably.
    pub fn panel_mut(&mut self) -> &mut Panel {
        &mut self.tabs[self.active]
    }

    /// All tabs.
    pub fn tabs(&self) -> &[Panel] {
        &self.tabs
    }

    /// Index of the visible tab.
    pub fn active_tab(&self) -> usize {
        self.active
    }

    /// Opens a new tab on the same location, right after the current one,
    /// and returns the request to fill it.
    pub fn new_tab(&mut self) -> LoadRequest {
        let current = self.panel();
        let mut tab = Panel::new(current.location().clone(), current.sort(), current.show_hidden());
        let request = tab.reload();
        self.active += 1;
        self.tabs.insert(self.active, tab);
        request
    }

    /// Opens a new tab on `location`, right after the current one, and
    /// returns the request to fill it.
    pub fn new_tab_at(&mut self, location: VfsPath) -> LoadRequest {
        let current = self.panel();
        let mut tab = Panel::new(location, current.sort(), current.show_hidden());
        let request = tab.reload();
        self.active += 1;
        self.tabs.insert(self.active, tab);
        request
    }

    /// Closes the visible tab (never the last one). Returns whether it closed.
    pub fn close_tab(&mut self) -> bool {
        if self.tabs.len() == 1 {
            return false;
        }
        self.tabs.remove(self.active);
        self.active = self.active.min(self.tabs.len() - 1);
        true
    }

    /// Switches tab by `delta`, wrapping around.
    pub fn cycle_tab(&mut self, delta: isize) {
        let count = self.tabs.len() as isize;
        self.active = (self.active as isize + delta).rem_euclid(count) as usize;
    }

    /// Moves the visible panel `delta` places along the list (-1 up or left,
    /// 1 down or right); it stays the visible one. Returns whether it moved:
    /// the first panel cannot go up nor the last one down.
    pub fn move_panel(&mut self, delta: isize) -> bool {
        let target = self.active as isize + delta;
        if target < 0 || target >= self.tabs.len() as isize {
            return false;
        }
        self.tabs.swap(self.active, target as usize);
        self.active = target as usize;
        true
    }

    /// Selects a tab by index (ignored if out of range).
    pub fn select_tab(&mut self, index: usize) {
        if index < self.tabs.len() {
            self.active = index;
        }
    }
}

/// Both sides of the window.
#[derive(Debug, Clone)]
pub struct Workspace {
    left: Side,
    right: Side,
    active: SideId,
}

impl Workspace {
    /// A workspace with one tab per side. Returns it together with the two
    /// initial load requests.
    pub fn new(
        left: VfsPath,
        right: VfsPath,
        sort: SortSpec,
        show_hidden: bool,
    ) -> (Self, [(SideId, LoadRequest); 2]) {
        let mut left = Panel::new(left, sort, show_hidden);
        let mut right = Panel::new(right, sort, show_hidden);
        let requests =
            [(SideId::Left, left.first_listing()), (SideId::Right, right.first_listing())];
        (
            Workspace { left: Side::new(left), right: Side::new(right), active: SideId::Left },
            requests,
        )
    }

    /// Which side has the focus.
    pub fn active_side(&self) -> SideId {
        self.active
    }

    /// Gives the focus to `side`.
    pub fn set_active(&mut self, side: SideId) {
        self.active = side;
    }

    /// Moves the focus to the other side.
    pub fn switch_side(&mut self) {
        self.active = self.active.other();
    }

    /// A side.
    pub fn side(&self, id: SideId) -> &Side {
        match id {
            SideId::Left => &self.left,
            SideId::Right => &self.right,
        }
    }

    /// A side, mutably.
    pub fn side_mut(&mut self, id: SideId) -> &mut Side {
        match id {
            SideId::Left => &mut self.left,
            SideId::Right => &mut self.right,
        }
    }

    /// The focused panel.
    pub fn active(&self) -> &Panel {
        self.side(self.active).panel()
    }

    /// The focused panel, mutably.
    pub fn active_mut(&mut self) -> &mut Panel {
        let id = self.active;
        self.side_mut(id).panel_mut()
    }

    /// The panel on the other side (the usual copy/move destination).
    pub fn inactive(&self) -> &Panel {
        self.side(self.active.other()).panel()
    }

    /// Which panel of the other side is in front.
    pub fn inactive_tab(&self) -> usize {
        self.side(self.active.other()).active
    }

    /// The panel on the other side, mutably.
    pub fn inactive_mut(&mut self) -> &mut Panel {
        let id = self.active.other();
        self.side_mut(id).panel_mut()
    }

    /// Exchanges the two active panels: each takes the other's place in the
    /// list of its side. The other panels and the way each side shows its
    /// panels stay as they are; the focus stays on the same side.
    pub fn swap_active(&mut self) {
        let (left, right) = (self.left.active, self.right.active);
        std::mem::swap(&mut self.left.tabs[left], &mut self.right.tabs[right]);
    }

    /// Every panel but the focused one, in the order a person sees them:
    /// the other side first, then the rest of this side. Used to pick a
    /// destination other than the default one.
    pub fn other_panels(&self) -> Vec<(SideId, usize)> {
        let mut list = Vec::new();
        let other = self.active.other();
        for index in 0..self.side(other).tabs.len() {
            list.push((other, index));
        }
        let mine = self.side(self.active);
        for index in 0..mine.tabs.len() {
            if index != mine.active {
                list.push((self.active, index));
            }
        }
        list
    }

    /// The panel `index` of `side`.
    pub fn panel_at(&self, side: SideId, index: usize) -> Option<&Panel> {
        self.side(side).tabs.get(index)
    }

    /// The panels (any side, any tab) whose last listing failed in a way
    /// that moves them: for each, the request for the place to try next
    /// (see [`Panel::take_recovery`]).
    pub fn recover(&mut self, fallbacks: &[VfsPath]) -> Vec<(LoadRequest, Recovered)> {
        self.left
            .tabs
            .iter_mut()
            .chain(self.right.tabs.iter_mut())
            .filter_map(|panel| panel.take_recovery(fallbacks))
            .collect()
    }

    /// Hands a listing to whichever panel (any side, any tab) asked for it.
    /// Returns `false` when no panel is waiting for it any more.
    pub fn apply(&mut self, listing: Listing) -> bool {
        let wanted = |panel: &Panel| panel.pending_request() == Some(listing.id);
        let panel =
            self.left.tabs.iter_mut().chain(self.right.tabs.iter_mut()).find(|panel| wanted(panel));
        match panel {
            Some(panel) => panel.apply(listing),
            None => false,
        }
    }

    /// Shows in `target` the folder under the cursor of the focused panel
    /// (an archive opens at its root), or the focused panel's own folder
    /// when the cursor is on a file or on `..`.
    pub fn open_cursor_in(&mut self, target: SideId) -> LoadRequest {
        let path = self.cursor_folder();
        self.side_mut(target).panel_mut().navigate(path)
    }

    /// Like [`Workspace::open_cursor_in`], but in a new panel (tab) of
    /// `target`, which becomes that side's visible one.
    pub fn open_cursor_in_new_tab(&mut self, target: SideId) -> LoadRequest {
        let path = self.cursor_folder();
        self.side_mut(target).new_tab_at(path)
    }

    /// Shows the focused panel's location in a new panel of the other side.
    pub fn same_location_in_new_tab(&mut self) -> LoadRequest {
        let location = self.active().location().clone();
        let other = self.active_side().other();
        self.side_mut(other).new_tab_at(location)
    }

    /// The folder under the cursor (an archive at its root), or the panel's
    /// own folder when the cursor is on a file or on `..`.
    fn cursor_folder(&self) -> VfsPath {
        let panel = self.active();
        panel
            .current_entry()
            .filter(|e| e.name != "..")
            .and_then(|e| {
                let path = panel.location().join(&e.name);
                if e.is_dir() { Some(path) } else { pnxr_archive::archive_root(&path) }
            })
            .unwrap_or_else(|| panel.location().clone())
    }

    /// Shows the focused panel's location in the other panel too.
    pub fn same_location_in_other(&mut self) -> LoadRequest {
        let location = self.active().location().clone();
        self.inactive_mut().navigate(location)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(path: &str) -> VfsPath {
        VfsPath::parse(path).unwrap()
    }

    #[test]
    fn listings_reach_the_panel_that_asked() {
        let (mut ws, requests) = Workspace::new(p("/a"), p("/b"), SortSpec::default(), false);
        let tab = ws.side_mut(SideId::Right).new_tab();
        assert_ne!(requests[1].1.id, tab.id);
        let listing = |request: &LoadRequest| Listing {
            id: request.id,
            path: request.path.clone(),
            branch: false,
            truncated: false,
            result: Ok(vec![pnxr_vfs::Entry::new("x", pnxr_vfs::EntryKind::File)]),
        };
        assert!(ws.apply(listing(&tab)));
        assert!(!ws.apply(listing(&tab)), "a listing is applied once");
        assert!(ws.apply(listing(&requests[0].1)));
        assert_eq!(ws.side(SideId::Left).panel().entries().len(), 2, "`..` and x");
        assert!(ws.side(SideId::Right).tabs()[0].is_loading());
    }

    #[test]
    fn sides_and_focus() {
        let (mut ws, requests) = Workspace::new(p("/a"), p("/b"), SortSpec::default(), false);
        assert_eq!(requests[0].1.path, p("/a"));
        assert_eq!(ws.active().location(), &p("/a"));
        ws.switch_side();
        assert_eq!(ws.active_side(), SideId::Right);
        assert_eq!(ws.inactive().location(), &p("/a"));
        ws.swap_active();
        assert_eq!(
            ws.active().location(),
            &p("/a"),
            "focus stays on the right, which now shows /a"
        );
        let request = ws.same_location_in_other();
        assert_eq!(request.path, p("/a"));
    }

    #[test]
    fn tabs() {
        let (mut ws, _) = Workspace::new(p("/a"), p("/b"), SortSpec::default(), false);
        let side = ws.side_mut(SideId::Left);
        assert!(!side.close_tab(), "the last tab stays");
        let request = side.new_tab();
        assert_eq!(request.path, p("/a"));
        assert_eq!(side.tabs().len(), 2);
        assert_eq!(side.active_tab(), 1);
        side.cycle_tab(1);
        assert_eq!(side.active_tab(), 0);
        side.cycle_tab(-1);
        assert_eq!(side.active_tab(), 1);
        assert!(side.close_tab());
        assert_eq!(side.active_tab(), 0);
        side.select_tab(5);
        assert_eq!(side.active_tab(), 0);
    }

    #[test]
    fn a_panel_moves_along_the_list_and_stops_at_the_ends() {
        let (mut ws, _) = Workspace::new(p("/a"), p("/b"), SortSpec::default(), false);
        let side = ws.side_mut(SideId::Left);
        side.push_panel(Panel::new(p("/c"), SortSpec::default(), false));
        side.select_tab(1);
        assert!(!side.move_panel(1), "the last panel cannot go down");
        assert!(side.move_panel(-1));
        assert_eq!(side.active_tab(), 0);
        assert_eq!(side.tabs()[0].location(), &p("/c"));
        assert!(!side.move_panel(-1), "the first panel cannot go up");
    }

    #[test]
    fn swapping_moves_only_the_active_panels() {
        let (mut ws, _) = Workspace::new(p("/a"), p("/b"), SortSpec::default(), false);
        ws.side_mut(SideId::Left).new_tab();
        ws.side_mut(SideId::Left).set_mode(SideMode::Stacked);
        ws.swap_active();
        let left = ws.side(SideId::Left);
        assert_eq!(left.tabs()[0].location(), &p("/a"), "the other tab did not move");
        assert_eq!(left.tabs()[1].location(), &p("/b"));
        assert_eq!(ws.side(SideId::Right).panel().location(), &p("/a"));
        assert_eq!(ws.side(SideId::Right).tabs().len(), 1);
        assert_eq!(left.mode(), SideMode::Stacked);
        assert_eq!(ws.side(SideId::Right).mode(), SideMode::Tabs);
    }

    #[test]
    fn the_destination_candidates_follow_what_a_person_sees() {
        let (mut ws, _) = Workspace::new(p("/a"), p("/b"), SortSpec::default(), false);
        ws.side_mut(SideId::Right).new_tab();
        ws.side_mut(SideId::Left).new_tab();
        assert_eq!(
            ws.other_panels(),
            vec![(SideId::Right, 0), (SideId::Right, 1), (SideId::Left, 0)]
        );
        assert_eq!(ws.panel_at(SideId::Right, 1).unwrap().location(), &p("/b"));
        assert!(ws.panel_at(SideId::Right, 5).is_none());
    }

    #[test]
    fn stacked_panels_that_do_not_fit_disappear_from_the_bottom() {
        // 20 rows, 6 each: three fit.
        let layout = stack_layout(5, 0, 0, 20, 6);
        assert_eq!((layout.first, layout.shown()), (0, 3));
        assert_eq!(layout.heights.iter().sum::<u16>(), 20, "the rows are all used");
        assert_eq!(layout.heights, vec![7, 7, 6]);
        assert_eq!((layout.hidden_above(), layout.hidden_below()), (0, 2));
        // Less room: two fit, then one.
        assert_eq!(stack_layout(5, 0, 0, 17, 6).shown(), 2);
        assert_eq!(stack_layout(5, 0, 0, 5, 6).shown(), 1, "never fewer than one");
        // More room: they come back.
        assert_eq!(stack_layout(5, 0, 0, 40, 6).shown(), 5);
        assert_eq!(stack_layout(2, 0, 0, 100, 6).shown(), 2, "no more than there are");
    }

    #[test]
    fn the_focused_stacked_panel_is_never_hidden() {
        // Focus on the fifth of five with room for three: the view moves.
        let layout = stack_layout(5, 4, 0, 20, 6);
        assert!(layout.contains(4));
        assert_eq!(layout.first, 2);
        // Going back up moves the view only when the focus leaves it.
        let layout = stack_layout(5, 3, layout.first, 20, 6);
        assert_eq!(layout.first, 2);
        let layout = stack_layout(5, 1, layout.first, 20, 6);
        assert_eq!(layout.first, 1);
        // More room after the view moved down: it fills up instead of
        // leaving empty space below.
        let layout = stack_layout(5, 4, 3, 40, 6);
        assert_eq!((layout.first, layout.shown()), (0, 5));
    }

    #[test]
    fn a_side_keeps_where_its_stacked_view_begins() {
        let (mut ws, _) = Workspace::new(p("/a"), p("/b"), SortSpec::default(), false);
        let side = ws.side_mut(SideId::Left);
        for _ in 0..4 {
            side.new_tab();
        }
        assert_eq!(side.toggle_mode(), SideMode::Stacked);
        assert_eq!(side.stack(20, 6).first, 2, "the focus is on the last of five");
        side.select_tab(3);
        assert_eq!(side.stack(20, 6).first, 2);
        side.select_tab(0);
        assert_eq!(side.stack(20, 6).first, 0);
        assert_eq!(side.toggle_mode(), SideMode::Tabs);
    }
}
