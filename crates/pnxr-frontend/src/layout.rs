//! How the panels of each side are laid out, kept for the next start: the
//! way the side shows them (tabs or stacked), which one is active and the
//! places of the panels after the first. The first panel of a side starts
//! where the startup settings say (ADR 0071), so a place given on the
//! command line still wins.

use pnxr_panel::{SideMode, Workspace};
use serde::{Deserialize, Serialize};

/// The most panels restored on a side; a damaged file cannot open hundreds.
pub const MAX_RESTORED: usize = 32;

/// One side.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SideLayout {
    /// Panels stacked instead of tabs.
    pub stacked: bool,
    /// Index of the active panel.
    pub active: usize,
    /// The places of all the panels, the first one included (it is not
    /// used: the startup settings decide where the first panel starts).
    pub places: Vec<String>,
}

/// Both sides.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layout {
    /// The left side.
    pub left: SideLayout,
    /// The right side.
    pub right: SideLayout,
}

impl Layout {
    /// What the workspace looks like now.
    pub fn of(workspace: &Workspace) -> Layout {
        let side = |id| {
            let side = workspace.side(id);
            SideLayout {
                stacked: side.mode() == SideMode::Stacked,
                active: side.active_tab(),
                places: side.tabs().iter().map(|panel| panel.location().to_string()).collect(),
            }
        };
        Layout { left: side(pnxr_panel::SideId::Left), right: side(pnxr_panel::SideId::Right) }
    }

    /// The saved layout; none when there is no file or it cannot be read.
    pub fn load(path: &std::path::Path) -> Option<Layout> {
        serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
    }

    /// Keeps the layout for the next start.
    pub fn save(&self, path: &std::path::Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let text = serde_json::to_string(self).map_err(std::io::Error::other)?;
        std::fs::write(path, text + "\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pnxr_index::SortSpec;
    use pnxr_vfs::VfsPath;

    #[test]
    fn a_layout_is_kept_and_read_back() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("layout.json");
        assert_eq!(Layout::load(&file), None);
        let (mut ws, _) = Workspace::new(
            VfsPath::parse("/a").unwrap(),
            VfsPath::parse("/b").unwrap(),
            SortSpec::default(),
            false,
        );
        ws.side_mut(pnxr_panel::SideId::Left).new_tab();
        ws.side_mut(pnxr_panel::SideId::Left).toggle_mode();
        let layout = Layout::of(&ws);
        layout.save(&file).unwrap();
        let back = Layout::load(&file).unwrap();
        assert_eq!(back, layout);
        assert!(back.left.stacked && !back.right.stacked);
        assert_eq!((back.left.active, back.left.places.len()), (1, 2));
        std::fs::write(&file, "not json").unwrap();
        assert_eq!(Layout::load(&file), None);
    }
}
