//! The text window in the app: F4 opens a file for editing, New text file
//! opens an empty one, and saving writes it back safely.

use super::*;
use crate::textcodec;
use crate::textwin::{EDIT_LIMIT, Fingerprint, Outcome, TextWindow};

/// Why a save did not happen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveError {
    /// The file on disk is not what was read.
    Conflict,
    /// Anything else, in words.
    Failed(String),
}

impl App {
    /// F4 on a file of the panel: reads it and opens the text window to edit.
    pub(super) fn edit_in_window(&mut self, path: VfsPath) {
        if path.to_local_path().is_none() || path.scheme() != "file" {
            return self.set_error("Only local files can be edited; use F3 to view");
        }
        self.load_text(path);
    }

    /// Reads `path` (up to the edit limit) for the text window.
    pub(super) fn load_text(&mut self, path: VfsPath) {
        let registry = self.context.registry.clone();
        self.set_status("Reading…");
        self.spawn_task(async move {
            let result = match crate::viewer::load(&registry, &path, EDIT_LIMIT as u64).await {
                Ok((data, truncated)) => {
                    let read_only = read_only_reason(&path, truncated);
                    Ok((data, truncated, read_only))
                }
                Err(e) => Err(e.to_string()),
            };
            AppEvent::TextLoaded { path, result }
        });
    }

    /// New text file: an empty window with the name on top.
    pub(super) fn new_text_window(&mut self) {
        let folder = self.workspace.active().location().clone();
        let tab = self.context.config.viewer.tab_width;
        self.overlay = Some(Overlay::Text(Box::new(TextWindow::new_file(folder, tab))));
    }

    /// A file was read for the window.
    pub(super) fn text_loaded(
        &mut self,
        path: VfsPath,
        result: Result<(Vec<u8>, bool, Option<String>), String>,
    ) {
        let (bytes, _truncated, read_only) = match result {
            Ok(r) => r,
            Err(e) => return self.set_error(format!("{}: {e}", display_location(&path))),
        };
        let decoded = match textcodec::decode(&bytes) {
            Ok(d) => d,
            Err(e) => return self.set_error(format!("{}: {e}", display_location(&path))),
        };
        let fingerprint = Fingerprint::of(&bytes);
        // Reading again a window that is open: its text is replaced.
        if let Some(Overlay::Text(w)) = &mut self.overlay
            && w.path.as_ref() == Some(&path)
        {
            w.reload(decoded, fingerprint);
            return;
        }
        let tab = self.context.config.viewer.tab_width;
        let w = TextWindow::open(path, decoded, fingerprint, true, read_only, tab);
        self.overlay = Some(Overlay::Text(Box::new(w)));
    }

    /// A key in the text window.
    pub(super) fn text_key(&mut self, mut w: Box<TextWindow>, press: KeyPress) -> Option<Overlay> {
        let outcome = w.key(&press);
        match outcome {
            Outcome::Stay => {}
            Outcome::Close => return self.results_back.take().map(Overlay::Choose),
            Outcome::Save { overwrite } => self.start_save(&mut w, None, overwrite),
            Outcome::SaveAs(name) => match self.check_save_as(&w, &name) {
                Ok(()) => self.start_save(&mut w, Some(name), false),
                Err(e) => {
                    w.saving = false;
                    w.say(e, true);
                }
            },
            Outcome::Reload => {
                if let Some(path) = w.path.clone() {
                    self.overlay = Some(Overlay::Text(w));
                    self.load_text(path);
                    return self.overlay.take();
                }
            }
            Outcome::Hex => {
                if let Some(path) = w.path.clone() {
                    let mut viewer = Viewer::new(path.clone(), self.context.config.viewer.wrap);
                    viewer.as_hex = true;
                    self.load_file(path, false);
                    return Some(Overlay::Viewer(viewer));
                }
            }
            Outcome::Help => {
                let mut help = MessageDialog::help("Text window", crate::help::text_window_lines());
                help.back_stash = true;
                self.stash = Some(Overlay::Text(w));
                return Some(Overlay::Message(help));
            }
            Outcome::Copy(text) => self.copy_text(text, "the selection"),
            Outcome::Paste => {}
        }
        Some(Overlay::Text(w))
    }

    /// Whether `name` can be the new name of the window's file.
    fn check_save_as(&self, w: &TextWindow, name: &str) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("Give the file a name".into());
        }
        if name.contains('/') || name.contains('\\') || name == "." || name == ".." {
            return Err("A name has no / in it".into());
        }
        let folder = w.path.as_ref().and_then(VfsPath::parent).or_else(|| w.folder.clone());
        if let Some(folder) = folder
            && self.workspace.active().location() == &folder
            && self.workspace.active().entries().iter().any(|e| e.name == name)
        {
            return Err(format!("{name} is already here"));
        }
        Ok(())
    }

    /// Writes the window's text in the background.
    fn start_save(&mut self, w: &mut TextWindow, as_name: Option<String>, overwrite: bool) {
        let bytes = match w.bytes() {
            Ok(b) => b,
            Err(e) => {
                w.saving = false;
                return w.say(e, true);
            }
        };
        let registry = self.context.registry.clone();
        let folder = w.path.as_ref().and_then(VfsPath::parent).or_else(|| w.folder.clone());
        // A new file takes its typed name; "save as" a typed one.
        let new_name = as_name.or_else(|| w.is_new().then(|| w.name.trim().to_owned()));
        let (target, create) = match (&new_name, &w.path) {
            (Some(name), _) => match folder {
                Some(folder) => (folder.join(name), true),
                None => {
                    w.saving = false;
                    return w.say("No folder to save in", true);
                }
            },
            (None, Some(path)) => (path.clone(), false),
            (None, None) => {
                w.saving = false;
                return w.say("Give the file a name", true);
            }
        };
        if create && w.is_new() {
            if let Err(e) = self.check_new_name(&target) {
                w.in_name = true;
                w.saving = false;
                return w.say(e, true);
            }
        }
        let expected = if overwrite { None } else { w.fingerprint.clone() };
        w.saving = true;
        w.say("Saving…", false);
        self.spawn_task(async move {
            let result = if create {
                super::new_file_form::write_new_file(&registry, &target, &bytes)
                    .await
                    .map(|()| Fingerprint::of(&bytes))
                    .map_err(|e| SaveError::Failed(e.to_string()))
            } else {
                let target = target.clone();
                tokio::task::spawn_blocking(move || save_local(&target, &bytes, expected))
                    .await
                    .unwrap_or_else(|e| Err(SaveError::Failed(e.to_string())))
            };
            // The path reported is the one written.
            AppEvent::TextSaved { path: target, result, created: create }
        });
    }

    /// Why the typed name of a new file cannot be used.
    fn check_new_name(&self, target: &VfsPath) -> Result<(), String> {
        let name = target.file_name().unwrap_or("");
        if name.is_empty() {
            return Err("Give the file a name".into());
        }
        if name.contains('/') || name.contains('\\') || name == "." || name == ".." {
            return Err("A name has no / in it (use New folder for folders)".into());
        }
        let taken = target.parent().is_some_and(|folder| {
            self.workspace.active().location() == &folder
                && self.workspace.active().entries().iter().any(|e| e.name == name)
        });
        if taken {
            return Err(format!("{name} is already here"));
        }
        Ok(())
    }

    /// A save finished.
    pub(super) fn text_saved(
        &mut self,
        path: VfsPath,
        result: Result<Fingerprint, SaveError>,
        created: bool,
    ) {
        let leave;
        match &mut self.overlay {
            Some(Overlay::Text(w)) => match result {
                Ok(fingerprint) => {
                    w.saved(fingerprint, created.then(|| path.clone()));
                    leave = std::mem::take(&mut w.leave_after_save);
                }
                Err(SaveError::Conflict) => {
                    w.saving = false;
                    w.leave_after_save = false;
                    w.prompt = Some(crate::textwin::Prompt::Conflict);
                    return;
                }
                Err(SaveError::Failed(e)) => {
                    w.saving = false;
                    w.leave_after_save = false;
                    w.say(format!("Not saved: {e}"), true);
                    return;
                }
            },
            _ => {
                // The window was closed meanwhile: say how it went.
                match result {
                    Ok(_) => {
                        self.set_status(format!("Saved {}", display_location(&path)));
                        self.reload_panels(path.file_name());
                    }
                    Err(SaveError::Conflict) => self.set_error("Not saved: the file changed"),
                    Err(SaveError::Failed(e)) => self.set_error(format!("Not saved: {e}")),
                }
                return;
            }
        }
        if created {
            // Ctrl+Z in the panel takes the new file away again, as long as
            // the window has not saved over it since (it is the first save).
            self.remember_undo(UndoStep::CreatedFile(path.clone()));
        }
        self.reload_panels(path.file_name());
        if leave {
            self.overlay = self.results_back.take().map(Overlay::Choose);
        }
    }
}

/// Why a file cannot be written, if it cannot.
fn read_only_reason(path: &VfsPath, truncated: bool) -> Option<String> {
    if truncated {
        return Some(format!("the file is larger than {} MiB", EDIT_LIMIT / (1024 * 1024)));
    }
    let local = path.to_local_path()?;
    match std::fs::metadata(&local) {
        Ok(m) if m.permissions().readonly() => Some("the file is read-only".into()),
        Ok(_) => None,
        Err(e) => Some(e.to_string()),
    }
}

/// Writes `bytes` over the local file `path`: to a temporary file next to
/// it, then renamed, so a failure leaves the old file whole. When `expected`
/// is given and the file on disk is not that, nothing is written.
fn save_local(
    path: &VfsPath,
    bytes: &[u8],
    expected: Option<Fingerprint>,
) -> Result<Fingerprint, SaveError> {
    let local = path.to_local_path().ok_or_else(|| SaveError::Failed("not a local file".into()))?;
    let fail = |e: std::io::Error| SaveError::Failed(e.to_string());
    if let Some(expected) = expected {
        match std::fs::read(&local) {
            Ok(now) if Fingerprint::of(&now) != expected => return Err(SaveError::Conflict),
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(SaveError::Conflict),
            Err(e) => return Err(fail(e)),
        }
    }
    let dir = local.parent().map(Path::to_path_buf).unwrap_or_default();
    let name = local.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let temp = dir.join(format!(".{name}.pnxr-save"));
    let write = || -> std::io::Result<()> {
        std::fs::write(&temp, bytes)?;
        if let Ok(meta) = std::fs::metadata(&local) {
            let _ = std::fs::set_permissions(&temp, meta.permissions());
        }
        std::fs::rename(&temp, &local)
    };
    if let Err(e) = write() {
        let _ = std::fs::remove_file(&temp);
        return Err(fail(e));
    }
    Ok(Fingerprint::of(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_replaces_and_notices_changes() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.txt");
        std::fs::write(&file, b"one").unwrap();
        let path = VfsPath::from_local(&file).unwrap();
        let first = Fingerprint::of(b"one");
        let saved = save_local(&path, b"two", Some(first.clone())).unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"two");
        assert_eq!(saved, Fingerprint::of(b"two"));
        // The disk is no longer what the window read.
        assert_eq!(save_local(&path, b"three", Some(first)), Err(SaveError::Conflict));
        assert_eq!(std::fs::read(&file).unwrap(), b"two");
        // Overwrite on purpose.
        save_local(&path, b"three", None).unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"three");
        assert!(std::fs::read_dir(dir.path()).unwrap().count() == 1, "no temp file left");
    }
}
