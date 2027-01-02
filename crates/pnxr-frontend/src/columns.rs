//! What the plugin columns need that does not depend on running a script:
//! the cache of cells, and the order in which the files of a folder are
//! computed (the rows around the cursor first, in batches).
//!
//! A column script must be fast per file. It is called per batch of up to
//! [`BATCH`] files, and again only for a file that changed (its modification
//! time or size), or when the plugin is installed or updated.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::SystemTime;

/// What a cell shows until its script has answered.
pub const PENDING: &str = "…";
/// What a cell shows when its script failed (the message is in the status line).
pub const FAILED: &str = "!";
/// Files per run of a column script.
pub const BATCH: usize = 50;
/// Cells kept for the session.
pub const CACHE_LIMIT: usize = 50_000;

/// What makes a cell the same as before: same plugin (and version), column,
/// file, and the same file contents as far as the listing can tell.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CellKey {
    /// `name@version` of the plugin.
    pub plugin: String,
    /// The column id.
    pub column: String,
    /// The full path of the file.
    pub path: String,
    /// Its modification time, in nanoseconds since the epoch (0: unknown).
    pub modified: u128,
    /// Its size.
    pub size: u64,
}

/// The modification time of an entry as the cache key holds it.
pub fn stamp(modified: Option<SystemTime>) -> u128 {
    modified
        .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos())
}

/// A bounded cache of cell texts; when full, the older tenth goes.
#[derive(Debug, Default)]
pub struct CellCache {
    cells: HashMap<CellKey, (String, u64)>,
    clock: u64,
    limit: usize,
}

impl CellCache {
    /// A cache holding at most `limit` cells.
    pub fn with_limit(limit: usize) -> Self {
        CellCache { limit, ..CellCache::default() }
    }

    /// The text kept for `key`, if any (an empty text is a value too).
    pub fn get(&mut self, key: &CellKey) -> Option<String> {
        self.clock += 1;
        let clock = self.clock;
        self.cells.get_mut(key).map(|(text, used)| {
            *used = clock;
            text.clone()
        })
    }

    /// Keeps `text` for `key`.
    pub fn put(&mut self, key: CellKey, text: String) {
        self.clock += 1;
        if self.cells.len() >= self.limit.max(1) && !self.cells.contains_key(&key) {
            let mut used: Vec<u64> = self.cells.values().map(|(_, u)| *u).collect();
            used.sort_unstable();
            let cut = used[(used.len() / 10).min(used.len() - 1)];
            self.cells.retain(|_, (_, u)| *u > cut);
        }
        self.cells.insert(key, (text, self.clock));
    }

    /// Forgets every cell of the plugin `name` (any version).
    pub fn clear_plugin(&mut self, name: &str) {
        self.cells.retain(|k, _| k.plugin.split('@').next() != Some(name));
    }

    /// How many cells are kept.
    pub fn len(&self) -> usize {
        self.cells.len()
    }

    /// Whether nothing is kept.
    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }
}

/// The cache of the running program.
pub fn cache() -> &'static Mutex<CellCache> {
    static CACHE: OnceLock<Mutex<CellCache>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(CellCache::with_limit(CACHE_LIMIT)))
}

/// Which of the `pending` rows (ascending row numbers) to compute next: the
/// `size` nearest to `focus` (the middle of what the user sees), returned in
/// ascending order so one run gets neighbouring files.
pub fn next_batch(pending: &[usize], focus: usize, size: usize) -> Vec<usize> {
    let mut chosen: Vec<usize> = pending.to_vec();
    chosen.sort_by_key(|row| (row.abs_diff(focus), *row));
    chosen.truncate(size);
    chosen.sort_unstable();
    chosen
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(path: &str, modified: u128, size: u64) -> CellKey {
        CellKey {
            plugin: "lens@1.0.0".into(),
            column: "chars".into(),
            path: path.into(),
            modified,
            size,
        }
    }

    #[test]
    fn a_hit_needs_the_same_file_and_an_empty_text_is_a_value() {
        let mut cache = CellCache::with_limit(10);
        cache.put(key("/a", 1, 5), "5".into());
        cache.put(key("/b", 1, 5), String::new());
        assert_eq!(cache.get(&key("/a", 1, 5)).as_deref(), Some("5"));
        assert_eq!(cache.get(&key("/b", 1, 5)).as_deref(), Some(""));
        assert_eq!(cache.get(&key("/a", 2, 5)), None, "a new modification time is a miss");
        assert_eq!(cache.get(&key("/a", 1, 6)), None, "a new size is a miss");
        assert_eq!(cache.get(&key("/c", 1, 5)), None);
    }

    #[test]
    fn a_plugin_is_forgotten_by_name_and_the_cache_stays_bounded() {
        let mut cache = CellCache::with_limit(100);
        for n in 0..1000 {
            cache.put(key(&format!("/f{n}"), 1, 1), n.to_string());
            assert!(cache.len() <= 100);
        }
        // The newest survive.
        assert_eq!(cache.get(&key("/f999", 1, 1)).as_deref(), Some("999"));
        assert_eq!(cache.get(&key("/f0", 1, 1)), None);
        let mut other = key("/x", 1, 1);
        other.plugin = "other@2.0.0".into();
        cache.put(other.clone(), "x".into());
        cache.clear_plugin("lens");
        assert_eq!(cache.len(), 1);
        assert_eq!(cache.get(&other).as_deref(), Some("x"));
    }

    #[test]
    fn the_rows_near_the_cursor_come_first_and_the_rest_follow_in_batches() {
        let pending: Vec<usize> = (0..200).collect();
        let first = next_batch(&pending, 100, 50);
        assert_eq!(first.len(), 50);
        assert!(first.contains(&100) && first.iter().all(|r| (75..=125).contains(r)), "{first:?}");
        assert!(first.windows(2).all(|w| w[0] < w[1]), "ascending");
        // Near the top: the top rows.
        assert_eq!(next_batch(&pending, 0, 3), vec![0, 1, 2]);
        // Fewer pending than a batch: all of them.
        assert_eq!(next_batch(&[7, 9], 0, 50), vec![7, 9]);
        // Moving the cursor moves the next batch.
        let rest: Vec<usize> = pending.into_iter().filter(|r| !first.contains(r)).collect();
        let next = next_batch(&rest, 190, 50);
        assert!(next.contains(&199) && next.iter().all(|r| *r >= 150), "{next:?}");
    }
}
