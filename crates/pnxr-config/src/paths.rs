//! Where Pairnox keeps its files.

use std::path::{Path, PathBuf};

/// Smallest window size that is remembered, and the largest side.
const MIN_WINDOW: (i32, i32) = (320, 200);
const MAX_WINDOW: i32 = 20_000;

/// Locations of configuration and data files.
///
/// By default these follow each platform's conventions (XDG on Linux,
/// `~/Library/Application Support` on macOS, `%APPDATA%` on Windows). The
/// `PNXR_CONFIG_DIR` and `PNXR_DATA_DIR` environment variables override them,
/// which is handy for portable installs and tests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPaths {
    /// Directory of `config.toml`.
    pub config_dir: PathBuf,
    /// Directory of the transfer journal and caches.
    pub data_dir: PathBuf,
}

impl AppPaths {
    /// The platform default locations (or the environment overrides).
    pub fn detect() -> Self {
        let dirs = directories::ProjectDirs::from("org", "Pairnox", "pairnox");
        let fallback = || std::env::temp_dir().join("pairnox");
        let config_dir = std::env::var_os("PNXR_CONFIG_DIR")
            .map(PathBuf::from)
            .or_else(|| dirs.as_ref().map(|d| d.config_dir().to_path_buf()))
            .unwrap_or_else(fallback);
        let data_dir = std::env::var_os("PNXR_DATA_DIR")
            .map(PathBuf::from)
            .or_else(|| dirs.as_ref().map(|d| d.data_dir().to_path_buf()))
            .unwrap_or_else(fallback);
        AppPaths { config_dir, data_dir }
    }

    /// Everything inside one directory (portable mode, tests).
    pub fn in_dir(dir: impl AsRef<Path>) -> Self {
        let dir = dir.as_ref();
        AppPaths { config_dir: dir.join("config"), data_dir: dir.join("data") }
    }

    /// `config.toml`.
    pub fn config_file(&self) -> PathBuf {
        self.config_dir.join("config.toml")
    }

    /// The controller's certificates for `pnxr serve` (`pnxr tls init`).
    pub fn tls_dir(&self) -> PathBuf {
        self.config_dir.join("tls")
    }

    /// Installed plugins, one folder each.
    pub fn plugins_dir(&self) -> PathBuf {
        self.data_dir.join("plugins")
    }

    /// Where each plugin installed from Git came from (kept next to the
    /// plugins: settings sharing does not carry it to a machine without them).
    pub fn plugin_lock_file(&self) -> PathBuf {
        self.data_dir.join("plugin-lock.json")
    }

    /// Catalogues of the plugin repositories, kept so browsing works offline.
    pub fn plugin_catalog_dir(&self) -> PathBuf {
        self.data_dir.join("plugin-catalog")
    }

    /// The user's own scripts (`.rhai`, `.js`), listed in the command list.
    pub fn scripts_dir(&self) -> PathBuf {
        self.data_dir.join("scripts")
    }

    /// The permissions the user granted to plugins.
    pub fn plugin_grants_file(&self) -> PathBuf {
        self.config_dir.join("plugin-grants.json")
    }

    /// The size the window had when it was last closed (`WIDTHxHEIGHT`). It
    /// is per machine, so it lives with the data and is not shared.
    pub fn window_file(&self) -> PathBuf {
        self.data_dir.join("window-size")
    }

    /// The remembered window size, if the file holds a sensible one.
    pub fn load_window_size(&self) -> Option<(i32, i32)> {
        let text = std::fs::read_to_string(self.window_file()).ok()?;
        let (width, height) = text.trim().split_once('x')?;
        let (width, height): (i32, i32) = (width.parse().ok()?, height.parse().ok()?);
        let sensible = (MIN_WINDOW.0..=MAX_WINDOW).contains(&width)
            && (MIN_WINDOW.1..=MAX_WINDOW).contains(&height);
        sensible.then_some((width, height))
    }

    /// Remembers the window size for the next start; sizes that cannot be
    /// right (a minimized window) are ignored.
    pub fn save_window_size(&self, width: i32, height: i32) -> std::io::Result<()> {
        if !(MIN_WINDOW.0..=MAX_WINDOW).contains(&width)
            || !(MIN_WINDOW.1..=MAX_WINDOW).contains(&height)
        {
            return Ok(());
        }
        std::fs::create_dir_all(&self.data_dir)?;
        std::fs::write(self.window_file(), format!("{width}x{height}\n"))
    }

    /// Where the panels were when the program was last used: the left
    /// folder on the first line, the right one on the second (URIs).
    pub fn last_locations_file(&self) -> PathBuf {
        self.data_dir.join("last-locations")
    }

    /// The remembered folders of the left and the right panel.
    pub fn load_last_locations(&self) -> [Option<String>; 2] {
        let text = std::fs::read_to_string(self.last_locations_file()).unwrap_or_default();
        let mut lines = text.lines().map(|l| Some(l.trim().to_owned()).filter(|l| !l.is_empty()));
        [lines.next().flatten(), lines.next().flatten()]
    }

    /// Remembers the folders of the left and the right panel for the next
    /// start. A line with a line break in it cannot be kept and is dropped.
    pub fn save_last_locations(&self, left: &str, right: &str) -> std::io::Result<()> {
        let clean =
            |text: &str| if text.contains(['\n', '\r']) { String::new() } else { text.to_owned() };
        std::fs::create_dir_all(&self.data_dir)?;
        std::fs::write(self.last_locations_file(), format!("{}\n{}\n", clean(left), clean(right)))
    }

    /// What worked on each server (level and limit of files at once).
    pub fn stats_file(&self) -> PathBuf {
        self.data_dir.join("connection-stats.json")
    }

    /// The SQLite transfer journal.
    pub fn journal_file(&self) -> PathBuf {
        self.data_dir.join("transfers.db")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_locations_are_remembered() {
        let dir = tempfile::tempdir().unwrap();
        let paths = AppPaths::in_dir(dir.path());
        assert_eq!(paths.load_last_locations(), [None, None]);
        paths.save_last_locations("file:///a", "sftp://host/b").unwrap();
        assert_eq!(
            paths.load_last_locations(),
            [Some("file:///a".to_owned()), Some("sftp://host/b".to_owned())]
        );
        // A side that cannot be kept stays empty; the other one is not lost.
        paths.save_last_locations("bad\nline", "file:///c").unwrap();
        assert_eq!(paths.load_last_locations(), [None, Some("file:///c".to_owned())]);
    }

    #[test]
    fn the_window_size_is_remembered() {
        let dir = tempfile::tempdir().unwrap();
        let paths = AppPaths::in_dir(dir.path());
        assert_eq!(paths.load_window_size(), None);
        paths.save_window_size(1500, 900).unwrap();
        assert_eq!(paths.load_window_size(), Some((1500, 900)));
        // Nonsense sizes are neither saved nor read.
        paths.save_window_size(10, 10).unwrap();
        assert_eq!(paths.load_window_size(), Some((1500, 900)));
        std::fs::write(paths.window_file(), "huge").unwrap();
        assert_eq!(paths.load_window_size(), None);
    }
}
