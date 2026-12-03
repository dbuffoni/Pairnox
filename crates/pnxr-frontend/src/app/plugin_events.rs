//! Plugins that start by themselves (ADR 0068): a handler runs when a folder
//! shown in a panel changes.
//!
//! Local folders are watched (the system tells), remote ones are looked at
//! every 30 seconds at most. A change waits `debounce` for more changes, a
//! handler runs at most `per_minute` times a minute, never twice at once,
//! and the changes a handler makes itself do not start it again (a quiet
//! time after it ends). Only plugins the user allowed, with the `events`
//! permission, are started. What a handler asks (dialogs) waits its turn in
//! the same queue as any plugin's dialogs; what it prints goes to the status
//! line, never in a window of its own.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use pnxr_vfs::VfsPath;

use super::{App, AppEvent};

/// How often remote folders are looked at.
pub const POLL_SECONDS: u64 = 30;

/// What the event system of the application needs to remember.
#[derive(Default)]
pub struct PluginEvents {
    /// The handlers of the installed plugins: loaded on first use and again
    /// when plugins are installed or removed.
    pub(super) handlers: Option<Vec<Handler>>,
    /// The local folders watched now.
    pub(super) watched: Vec<PathBuf>,
    /// The watcher that tells about them (kept alive here).
    pub(super) watcher: Option<Box<dyn std::any::Any + Send>>,
    /// Handlers waiting for changes to stop.
    pending: HashSet<(PathBuf, String)>,
    /// When each handler ran in the last minute.
    runs: HashMap<(PathBuf, String), VecDeque<Instant>>,
    /// Plugins whose handler is running.
    pub(super) running: HashSet<PathBuf>,
    /// Changes before this moment are the handler's own.
    quiet_until: HashMap<PathBuf, Instant>,
    /// What each remote folder looked like at the last look.
    prints: HashMap<String, u64>,
    /// The 30 second timer is running.
    polling: bool,
}

/// One handler of a plugin.
#[derive(Debug, Clone)]
pub(super) struct Handler {
    pub dir: PathBuf,
    pub name: String,
    pub on: String,
    pub command: String,
    pub debounce: Duration,
    pub per_minute: usize,
}

/// What happened, for [`AppEvent::PluginEvent`].
#[derive(Debug)]
pub enum PluginEventKind {
    /// A folder changed.
    FolderChanged(VfsPath),
    /// A handler's wait is over.
    Due {
        /// The plugin's folder.
        dir: PathBuf,
        /// The handler's command.
        command: String,
        /// The folder that changed.
        folder: VfsPath,
    },
    /// Time to look at the remote folders.
    Poll,
    /// What a remote folder looks like now.
    Looked {
        /// The folder.
        folder: VfsPath,
        /// A number that changes when the listing does.
        print: u64,
    },
}

#[cfg(feature = "scripting")]
impl App {
    /// The handlers of the installed plugins that were allowed.
    fn event_handlers(&mut self) -> Vec<Handler> {
        if self.plugin_events.handlers.is_none() {
            let (plugins, _) = pnxr_script::plugin::discover(&self.context.paths.plugins_dir());
            let grants =
                pnxr_script::plugin::Grants::load(&self.context.paths.plugin_grants_file()).ok();
            let mut found = Vec::new();
            for plugin in plugins {
                let allowed = grants.as_ref().is_some_and(|g| g.is_granted(&plugin));
                if !allowed || !plugin.manifest.permissions.events {
                    continue;
                }
                for event in &plugin.manifest.events {
                    found.push(Handler {
                        dir: plugin.dir.clone(),
                        name: plugin.name().to_owned(),
                        on: event.on.clone(),
                        command: event.command.clone(),
                        debounce: Duration::from_millis(event.debounce_ms()),
                        per_minute: event.runs_per_minute() as usize,
                    });
                }
            }
            self.plugin_events.handlers = Some(found);
        }
        self.plugin_events.handlers.clone().unwrap_or_default()
    }

    /// Plugins changed (installed, removed, allowed): look again.
    pub(super) fn forget_event_handlers(&mut self) {
        self.plugin_events.handlers = None;
        self.plugin_events.watched.clear();
        self.plugin_events.watcher = None;
    }

    /// Makes the watchers match the folders the panels show.
    pub(super) fn sync_event_watchers(&mut self) {
        let handlers = self.event_handlers();
        if handlers.is_empty() {
            if self.plugin_events.watcher.is_some() {
                self.plugin_events.watcher = None;
                self.plugin_events.watched.clear();
            }
            return;
        }
        let mut local = Vec::new();
        for folder in self.shown_folders() {
            if folder.scheme() == "file"
                && folder.container().is_none()
                && let Some(path) = folder.to_local_path()
                && !local.contains(&path)
            {
                local.push(path);
            }
        }
        if local != self.plugin_events.watched {
            self.plugin_events.watcher = self.start_watching(&local);
            self.plugin_events.watched = local;
        }
        if !self.plugin_events.polling {
            self.plugin_events.polling = true;
            let events = self.events.clone();
            tokio::spawn(async move {
                loop {
                    tokio::time::sleep(Duration::from_secs(POLL_SECONDS)).await;
                    if events.send(AppEvent::PluginEvent(PluginEventKind::Poll)).is_err() {
                        break;
                    }
                }
            });
        }
    }

    /// The folders of both panels' current tabs.
    fn shown_folders(&self) -> Vec<VfsPath> {
        [pnxr_panel::SideId::Left, pnxr_panel::SideId::Right]
            .iter()
            .map(|&side| self.workspace.side(side).panel().location().clone())
            .collect()
    }

    fn start_watching(&self, folders: &[PathBuf]) -> Option<Box<dyn std::any::Any + Send>> {
        use notify::Watcher;
        let events = self.events.clone();
        // The system may report paths by their real names (macOS: /private/var
        // for /var), so both spellings of each folder are watched for.
        let roots: Vec<(PathBuf, PathBuf)> = folders
            .iter()
            .map(|f| (f.clone(), std::fs::canonicalize(f).unwrap_or_else(|_| f.clone())))
            .collect();
        let mut watcher =
            notify::recommended_watcher(move |result: notify::Result<notify::Event>| {
                let Ok(event) = result else { return };
                if matches!(event.kind, notify::EventKind::Access(_)) {
                    return;
                }
                for path in &event.paths {
                    let Some((folder, _)) = roots
                        .iter()
                        .find(|(shown, real)| path.starts_with(shown) || path.starts_with(real))
                    else {
                        continue;
                    };
                    if let Ok(folder) = VfsPath::from_local(folder) {
                        let _ = events
                            .send(AppEvent::PluginEvent(PluginEventKind::FolderChanged(folder)));
                    }
                }
            })
            .ok()?;
        for folder in folders {
            let _ = watcher.watch(folder, notify::RecursiveMode::NonRecursive);
        }
        Some(Box::new(watcher))
    }

    /// An event for the plugins.
    pub(super) fn plugin_event(&mut self, event: PluginEventKind) {
        match event {
            PluginEventKind::FolderChanged(folder) => self.folder_changed(folder),
            PluginEventKind::Due { dir, command, folder } => self.handler_due(dir, command, folder),
            PluginEventKind::Poll => self.look_at_remote_folders(),
            PluginEventKind::Looked { folder, print } => {
                let key = folder.to_string();
                let before = self.plugin_events.prints.insert(key, print);
                if before.is_some_and(|b| b != print) {
                    self.folder_changed(folder);
                }
            }
        }
    }

    fn folder_changed(&mut self, folder: VfsPath) {
        let now = Instant::now();
        for handler in self.event_handlers() {
            if handler.on != "folder-changed" {
                continue;
            }
            let key = (handler.dir.clone(), handler.command.clone());
            let quiet = self.plugin_events.quiet_until.get(&handler.dir).is_some_and(|t| now < *t);
            if quiet
                || self.plugin_events.running.contains(&handler.dir)
                || !self.plugin_events.pending.insert(key)
            {
                continue;
            }
            let events = self.events.clone();
            let (dir, command, folder) = (handler.dir, handler.command, folder.clone());
            tokio::spawn(async move {
                tokio::time::sleep(handler.debounce).await;
                let _ = events.send(AppEvent::PluginEvent(PluginEventKind::Due {
                    dir,
                    command,
                    folder,
                }));
            });
        }
    }

    fn handler_due(&mut self, dir: PathBuf, command: String, folder: VfsPath) {
        self.plugin_events.pending.remove(&(dir.clone(), command.clone()));
        let Some(handler) =
            self.event_handlers().into_iter().find(|h| h.dir == dir && h.command == command)
        else {
            return;
        };
        if self.plugin_events.running.contains(&dir) {
            return;
        }
        let now = Instant::now();
        let runs = self.plugin_events.runs.entry((dir.clone(), command.clone())).or_default();
        while runs.front().is_some_and(|t| now.duration_since(*t) > Duration::from_secs(60)) {
            runs.pop_front();
        }
        if runs.len() >= handler.per_minute {
            self.set_status(format!(
                "{}: {command} was not started: {} runs a minute is the limit",
                handler.name, handler.per_minute
            ));
            return;
        }
        runs.push_back(now);
        self.plugin_events.running.insert(dir.clone());
        self.run_handler(dir, command, folder);
    }

    /// The remote folders of the panels, looked at (30 seconds apart).
    fn look_at_remote_folders(&mut self) {
        if self.event_handlers().is_empty() {
            return;
        }
        for folder in self.shown_folders() {
            if folder.scheme() == "file" && folder.container().is_none() {
                continue;
            }
            let registry = self.context.registry.clone();
            let events = self.events.clone();
            tokio::spawn(async move {
                let Ok(provider) = registry.provider_for(&folder).await else { return };
                let Ok(entries) = pnxr_vfs::collect_listing(provider.as_ref(), &folder).await
                else {
                    return;
                };
                let mut print = entries.len() as u64;
                for entry in &entries {
                    print = print.wrapping_mul(1_000_003).wrapping_add(entry.size);
                    if let Some(modified) = entry.modified
                        && let Ok(age) = modified.duration_since(std::time::UNIX_EPOCH)
                    {
                        print = print.wrapping_mul(31).wrapping_add(age.as_secs());
                    }
                }
                let _ =
                    events.send(AppEvent::PluginEvent(PluginEventKind::Looked { folder, print }));
            });
        }
    }

    /// A handler ended: the changes it made are its own for a while.
    pub(super) fn handler_ended(&mut self, dir: &PathBuf) {
        if self.plugin_events.running.remove(dir) {
            let quiet = self
                .event_handlers()
                .iter()
                .filter(|h| &h.dir == dir)
                .map(|h| h.debounce * 2)
                .max()
                .unwrap_or(Duration::from_secs(3));
            self.plugin_events.quiet_until.insert(dir.clone(), Instant::now() + quiet);
        }
    }

    /// Runs a handler's command: no selection, no window, `context.event`
    /// says why.
    fn run_handler(&mut self, dir: PathBuf, command: String, folder: VfsPath) {
        use super::plugins::{PluginChoice, run_choice};
        let registry = self.context.registry.clone();
        let paths = self.context.paths.clone();
        let ui: super::plugins::UiHandle = Some(std::sync::Arc::new(super::AppUi::new(
            self.events.clone(),
            &dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        )));
        let jobs: super::plugins::JobsHandle =
            Some(std::sync::Arc::new(super::AppJobs::new(self.events.clone())));
        let event = serde_json::json!({"on": "folder-changed", "path": folder.to_string()});
        self.spawn_task(async move {
            let printed = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
            let sink = printed.clone();
            let output: std::sync::Arc<dyn Fn(&str) + Send + Sync> =
                std::sync::Arc::new(move |line| {
                    sink.lock().unwrap_or_else(|e| e.into_inner()).push(line.to_owned())
                });
            let choice = PluginChoice::Command { dir: dir.clone(), command };
            let (title, result) = run_choice(
                choice,
                folder.clone(),
                folder,
                Vec::new(),
                registry,
                output,
                &paths,
                ui,
                jobs,
                Some(event),
            )
            .await;
            let lines = printed.lock().unwrap_or_else(|e| e.into_inner()).clone();
            AppEvent::PluginHandlerDone { dir, title, lines, error: result.err() }
        });
    }

    /// A handler ended: what it printed goes to the status line.
    pub(super) fn plugin_handler_done(
        &mut self,
        dir: PathBuf,
        title: String,
        lines: Vec<String>,
        error: Option<String>,
    ) {
        self.handler_ended(&dir);
        match (error, lines.last()) {
            (Some(error), _) => self.set_error(format!("{title}: {error}")),
            (None, Some(line)) => self.set_status(format!("{title}: {line}")),
            (None, None) => {}
        }
        self.reload_panels(None);
    }
}

#[cfg(not(feature = "scripting"))]
impl App {
    pub(super) fn plugin_event(&mut self, _event: PluginEventKind) {}
    pub(super) fn plugin_handler_done(
        &mut self,
        _dir: PathBuf,
        _title: String,
        _lines: Vec<String>,
        _error: Option<String>,
    ) {
    }
    pub(super) fn sync_event_watchers(&mut self) {}
    pub(super) fn forget_event_handlers(&mut self) {}
}
