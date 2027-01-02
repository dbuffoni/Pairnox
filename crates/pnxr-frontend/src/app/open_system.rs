//! "Open with system application": the file under the cursor, or the
//! selection, goes to the operating system's default program. Enter stays
//! the internal viewer. Files that are not on this computer (servers,
//! archives) are copied to a private temporary folder first, under their own
//! name so the extension picks the program; the copy is removed when the
//! program ends.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use pnxr_vfs::VfsPath;
use tokio::io::AsyncWriteExt;

use super::{App, AppEvent};
use crate::dialogs::{ConfirmDialog, ConfirmPurpose, Overlay};

/// More than this many items ask first.
pub const OPEN_MANY: usize = 10;
/// A remote file bigger than this asks before it is copied.
pub const OPEN_REMOTE_LIMIT: u64 = 256 * 1024 * 1024;

/// The temporary copies made for opening; the folder is removed with it.
#[derive(Debug, Default)]
pub struct OpenCopies {
    folders: Arc<Mutex<Vec<PathBuf>>>,
}

impl Drop for OpenCopies {
    fn drop(&mut self) {
        for folder in self.folders.lock().unwrap_or_else(|e| e.into_inner()).drain(..) {
            let _ = std::fs::remove_dir_all(folder);
        }
    }
}

fn is_local(path: &VfsPath) -> bool {
    path.scheme() == "file" && path.container().is_none()
}

impl App {
    /// The command "Open with system application".
    pub(super) fn open_system(&mut self) {
        let paths = self.targets();
        if paths.is_empty() {
            return;
        }
        let panel = self.workspace.active();
        let size_of = |path: &VfsPath| {
            panel
                .entries()
                .iter()
                .find(|e| Some(e.name.as_str()) == path.file_name())
                .map_or(0, |e| e.size)
        };
        let big_remote = paths.iter().filter(|p| !is_local(p)).map(size_of).max().unwrap_or(0);
        let mut lines = Vec::new();
        if paths.len() > OPEN_MANY {
            lines.push(format!("Open {} items, each with its own program?", paths.len()));
        }
        if big_remote > OPEN_REMOTE_LIMIT {
            lines.push(format!(
                "A copy of {} is made first. Open it?",
                pnxr_panel::format::human_size(big_remote)
            ));
        }
        if lines.is_empty() {
            return self.open_system_now(paths);
        }
        self.overlay = Some(Overlay::Confirm(ConfirmDialog {
            title: "Open with system application".into(),
            lines,
            purpose: ConfirmPurpose::OpenSystem(paths),
        }));
    }

    /// Yes (or nothing to ask): opens every item.
    pub(super) fn open_system_now(&mut self, paths: Vec<VfsPath>) {
        let mut copies = Vec::new();
        let mut opened = 0usize;
        for path in paths {
            if is_local(&path) {
                let Some(local) = path.to_local_path() else { continue };
                match self.host.open_path(&local) {
                    Ok(()) => opened += 1,
                    Err(e) => return self.set_error(format!("Open: {e}")),
                }
            } else {
                copies.push(path);
            }
        }
        if opened > 0 {
            self.set_status(match opened {
                1 => "Opened with the system application".to_owned(),
                n => format!("Opened {n} items with the system application"),
            });
        }
        if copies.is_empty() {
            return;
        }
        let registry = self.context.registry.clone();
        let host = self.host.clone();
        let copy_folders = self.open_copies.clone_handle();
        self.set_status("Copying to a temporary folder…");
        self.spawn_task(async move {
            let result: Result<usize, String> = async {
                let mut count = 0usize;
                for path in copies {
                    let name = path.file_name().unwrap_or("file").to_owned();
                    let folder = tempfile::Builder::new()
                        .prefix("pairnox-open-")
                        .tempdir()
                        .map_err(|e| e.to_string())?
                        .keep();
                    copy_folders.lock().unwrap_or_else(|e| e.into_inner()).push(folder.clone());
                    let provider = registry.provider_for(&path).await.map_err(|e| e.to_string())?;
                    let entry = provider.stat(&path).await.map_err(|e| e.to_string())?;
                    if entry.is_dir() {
                        return Err(format!(
                            "{name}: a folder on another system cannot be opened with the \
                             system's file manager"
                        ));
                    }
                    let target = folder.join(&name);
                    let mut reader = provider.read(&path, 0).await.map_err(|e| e.to_string())?;
                    let mut file =
                        tokio::fs::File::create(&target).await.map_err(|e| e.to_string())?;
                    tokio::io::copy(&mut reader, &mut file).await.map_err(|e| e.to_string())?;
                    file.flush().await.map_err(|e| e.to_string())?;
                    host.open_path(&target).map_err(|e| format!("{name}: {e}"))?;
                    count += 1;
                }
                Ok(count)
            }
            .await;
            match result {
                Ok(_) => AppEvent::TaskDone {
                    message: "Opened a temporary copy; changes are not saved back".into(),
                    error: false,
                    reload: false,
                    focus: None,
                },
                Err(message) => {
                    AppEvent::TaskDone { message, error: true, reload: false, focus: None }
                }
            }
        });
    }
}

impl OpenCopies {
    fn clone_handle(&self) -> Arc<Mutex<Vec<PathBuf>>> {
        self.folders.clone()
    }
}
