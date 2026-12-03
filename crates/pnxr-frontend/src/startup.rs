//! What the panels show when the program starts, and where a panel goes when
//! its place cannot be reached (ADR 0071). Both interfaces use it, so they
//! start the same way.

use pnxr_config::{Config, StartupPlace};
use pnxr_vfs::VfsPath;

use crate::{display_location, resolve_location};

/// The places the panels start on, and what is worth telling the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Startup {
    /// The left and the right panel.
    pub places: [VfsPath; 2],
    /// Messages about places that could not be used (a bookmark that is no
    /// longer there), for the status line.
    pub notes: Vec<String>,
}

/// The places a panel goes to, in order, when its place cannot be reached:
/// the fallback location of the settings, the home folder, the folder the
/// program started in.
pub fn fallback_chain(config: &Config, here: &VfsPath) -> Vec<VfsPath> {
    let mut chain: Vec<VfsPath> = Vec::new();
    let fallback = config.startup.fallback.trim();
    if !fallback.is_empty()
        && let Ok(path) = resolve_location(fallback, here)
    {
        chain.push(path);
    }
    if let Ok(home) = resolve_location("~", here) {
        chain.push(home);
    }
    chain.push(here.clone());
    let mut seen = Vec::new();
    chain.retain(|place| {
        let new = !seen.contains(place);
        seen.push(place.clone());
        new
    });
    chain
}

/// The places to start on: what the command line gave, else what the
/// settings say (`last` is the pair kept by the previous run), else `here`,
/// the folder the program started in.
pub fn startup_places(
    config: &Config,
    last: &[Option<String>; 2],
    given: [Option<VfsPath>; 2],
    here: &VfsPath,
) -> Startup {
    let mut notes = Vec::new();
    let settings = [&config.startup.left, &config.startup.right];
    let mut places = [here.clone(), here.clone()];
    for (index, given) in given.into_iter().enumerate() {
        if let Some(path) = given {
            places[index] = path;
            continue;
        }
        let side = ["left", "right"][index];
        match settings[index] {
            StartupPlace::Current => {}
            StartupPlace::Last => {
                if let Some(path) =
                    last[index].as_deref().and_then(|text| VfsPath::parse(text).ok())
                {
                    places[index] = path;
                }
            }
            StartupPlace::Bookmark(name) => {
                let found = config.bookmarks.iter().find(|b| b.name == *name);
                match found.map(|b| resolve_location(&b.path, here)) {
                    Some(Ok(path)) => places[index] = path,
                    _ => {
                        let first = fallback_chain(config, here).into_iter().next();
                        let shown = first.as_ref().map(display_location).unwrap_or_default();
                        let why = if found.is_some() { "cannot be used" } else { "is not there" };
                        notes.push(format!(
                            "Start of the {side} panel: bookmark \"{name}\" {why}, showing {shown}"
                        ));
                        if let Some(first) = first {
                            places[index] = first;
                        }
                    }
                }
            }
        }
    }
    Startup { places, notes }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pnxr_config::Bookmark;

    fn p(path: &str) -> VfsPath {
        VfsPath::parse(&format!("mem://m{path}")).unwrap()
    }

    fn bookmark(name: &str, path: &str) -> Bookmark {
        Bookmark { name: name.into(), path: path.into(), targets: Vec::new() }
    }

    #[test]
    fn the_current_folder_is_the_default() {
        let config = Config::default();
        let start = startup_places(&config, &[None, None], [None, None], &p("/here"));
        assert_eq!(start.places, [p("/here"), p("/here")]);
        assert!(start.notes.is_empty());
    }

    #[test]
    fn the_command_line_wins_over_the_settings() {
        let mut config = Config::default();
        config.startup.left = StartupPlace::Last;
        let last = [Some("mem://m/old".to_owned()), None];
        let start = startup_places(&config, &last, [Some(p("/given")), None], &p("/here"));
        assert_eq!(start.places, [p("/given"), p("/here")]);
    }

    #[test]
    fn last_and_bookmarks_are_used_and_a_missing_last_is_the_current_folder() {
        let mut config = Config::default();
        config.startup.left = StartupPlace::Last;
        config.startup.right = StartupPlace::Bookmark("work".into());
        config.bookmarks.push(bookmark("work", "mem://m/work"));
        let last = [Some("mem://m/old".to_owned()), Some("mem://m/ignored".to_owned())];
        let start = startup_places(&config, &last, [None, None], &p("/here"));
        assert_eq!(start.places, [p("/old"), p("/work")]);
        let start = startup_places(&config, &[None, None], [None, None], &p("/here"));
        assert_eq!(start.places[0], p("/here"));
    }

    #[test]
    fn a_bookmark_that_is_gone_starts_on_the_fallback_and_says_so() {
        let mut config = Config::default();
        config.startup.right = StartupPlace::Bookmark("gone".into());
        config.startup.fallback = "mem://m/safe".into();
        let start = startup_places(&config, &[None, None], [None, None], &p("/here"));
        assert_eq!(start.places, [p("/here"), p("/safe")]);
        assert_eq!(start.notes.len(), 1);
        assert!(start.notes[0].contains("right panel"), "{:?}", start.notes);
        assert!(start.notes[0].contains("\"gone\""), "{:?}", start.notes);
    }

    #[test]
    fn the_fallback_chain_has_no_repeats() {
        let mut config = Config::default();
        config.startup.fallback = "mem://m/here".into();
        let chain = fallback_chain(&config, &p("/here"));
        assert_eq!(chain.iter().filter(|c| **c == p("/here")).count(), 1);
        assert_eq!(chain[0], p("/here"));
        assert!(!chain.is_empty());
    }
}
