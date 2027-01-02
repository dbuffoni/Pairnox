//! Panel columns and viewers added by plugins.
//!
//! A plugin declares `columns` and `previewers` in its manifest. They run
//! the plugin's script as the commands `column:ID` and `preview:ID` (see
//! `pnxr_script::plugin`), and only for plugins the user has already
//! allowed: nothing runs by itself before that.

use std::collections::HashMap;

use pnxr_vfs::VfsPath;

use super::App;
#[cfg(feature = "scripting")]
use super::AppEvent;
use pnxr_panel::SideId;

use crate::app::side_index;

/// A plugin column of a panel: heading and width.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnHead {
    /// The heading.
    pub title: String,
    /// Width in characters.
    pub width: usize,
}

/// What the plugin columns hold for one folder.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ColumnCells {
    /// The run that fills them (older runs' answers are dropped).
    pub job: u64,
    /// The folder they belong to.
    pub folder: Option<VfsPath>,
    /// The columns, left to right.
    pub heads: Vec<ColumnHead>,
    /// The text of each column for each entry name.
    pub rows: HashMap<String, Vec<String>>,
}

/// Cells that a finished batch filled in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CellsPart {
    /// The run they come from.
    pub job: u64,
    /// The folder.
    pub folder: VfsPath,
    /// `(column, entry name, text)`.
    pub cells: Vec<(usize, String, String)>,
    /// Why the script failed for this batch, if it did.
    pub error: Option<String>,
}

/// The background run that fills the plugin columns of one folder.
#[derive(Debug, Clone)]
pub struct ColumnJob {
    /// Tells its answers from an older run's.
    pub id: u64,
    /// Set to end it: the batch that runs is stopped, and no more start.
    pub stop: pnxr_host::StopSignal,
    /// The row the user is looking at: what to compute first.
    pub focus: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

impl App {
    /// The plugin columns to show in `side`'s panel (none while the folder
    /// is not the one they were computed for).
    pub fn plugin_columns(&self, side: SideId) -> &[ColumnHead] {
        let cells = &self.column_cells[side_index(side)];
        if cells.folder.as_ref() == Some(self.workspace.side(side).panel().location()) {
            &cells.heads
        } else {
            &[]
        }
    }

    /// The text of the plugin columns for the entry `name` of `side`.
    pub fn plugin_cells(&self, side: SideId, name: &str) -> Vec<String> {
        let heads = self.plugin_columns(side).len();
        let cells = &self.column_cells[side_index(side)];
        match cells.rows.get(name) {
            Some(texts) if heads > 0 => texts.clone(),
            _ => vec![String::new(); heads],
        }
    }

    /// Esc: ends the plugin columns a command switched on, if any show.
    /// Returns whether it did.
    pub(super) fn end_column_session(&mut self) -> bool {
        let index = side_index(self.workspace.active_side());
        if self.column_session[index].take().is_none() {
            return false;
        }
        let folder = self.column_cells[index].folder.take();
        self.column_cells[index] = ColumnCells::default();
        if let Some(folder) = folder {
            self.cancel_column_job(&folder);
        }
        self.set_status("Plugin columns closed");
        true
    }

    /// A plugin command ended in `folder`: the columns it switches on (the
    /// `on_demand` of a column) start there.
    pub(super) fn columns_switched_on(
        &mut self,
        plugin: Option<&std::path::Path>,
        ran: Option<(String, VfsPath)>,
    ) {
        #[cfg(feature = "scripting")]
        if let (Some(dir), Some((command, folder))) = (plugin, ran) {
            let (plugins, _) = pnxr_script::plugin::discover(&self.context.paths.plugins_dir());
            let switches = plugins.iter().any(|p| {
                p.dir == dir && p.manifest.columns.iter().any(|c| c.on_demand.contains(&command))
            });
            if !switches {
                return;
            }
            for side in [SideId::Left, SideId::Right] {
                if self.workspace.side(side).panel().location() == &folder {
                    self.column_session[side_index(side)] = Some(folder.clone());
                }
            }
            self.start_plugin_columns(&folder);
        }
        #[cfg(not(feature = "scripting"))]
        let _ = (plugin, ran);
    }

    /// Ends the run that fills the columns of `folder`, if there is one.
    pub(super) fn cancel_column_job(&mut self, folder: &VfsPath) {
        if let Some(job) = self.column_jobs.remove(folder) {
            job.stop.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    }

    /// A listing arrived: the folder's plugin columns are computed again
    /// (what is in the cache is not computed twice), and the runs for
    /// folders no panel shows any more end.
    pub(super) fn refresh_plugin_columns(&mut self, folder: &VfsPath) {
        let shown: Vec<VfsPath> = [SideId::Left, SideId::Right]
            .into_iter()
            .map(|side| self.workspace.side(side).panel().location().clone())
            .collect();
        let gone: Vec<VfsPath> =
            self.column_jobs.keys().filter(|f| !shown.contains(f)).cloned().collect();
        for old in gone {
            self.cancel_column_job(&old);
        }
        for side in [SideId::Left, SideId::Right] {
            if self.workspace.side(side).panel().location() == folder {
                let index = side_index(side);
                // Arriving in another folder than the one the columns were
                // switched on in ends them.
                if self.column_session[index].as_ref() != Some(folder) {
                    self.column_session[index] = None;
                }
                if self.column_cells[index].folder.as_ref() != Some(folder) {
                    self.column_cells[index] = ColumnCells::default();
                }
            }
        }
        #[cfg(feature = "scripting")]
        self.start_plugin_columns(folder);
    }

    /// Whether `job` is still the run for `folder`.
    fn column_job_is_current(&self, folder: &VfsPath, job: u64) -> bool {
        self.column_jobs.get(folder).is_some_and(|j| j.id == job)
    }

    /// The columns of a folder were set up: headings, and a `…` (or the
    /// value from the cache) in every cell.
    pub(super) fn set_plugin_cells(&mut self, cells: ColumnCells) {
        let Some(folder) = cells.folder.clone() else { return };
        if !self.column_job_is_current(&folder, cells.job) {
            return;
        }
        for side in [SideId::Left, SideId::Right] {
            if self.workspace.side(side).panel().location() == &folder {
                self.column_cells[side_index(side)] = cells.clone();
            }
        }
    }

    /// A batch of cells arrived.
    pub(super) fn set_plugin_cells_part(&mut self, part: CellsPart) {
        if !self.column_job_is_current(&part.folder, part.job) {
            return;
        }
        for side in [SideId::Left, SideId::Right] {
            let index = side_index(side);
            let cells = &mut self.column_cells[index];
            if cells.job != part.job || cells.folder.as_ref() != Some(&part.folder) {
                continue;
            }
            for (column, name, text) in &part.cells {
                if let Some(row) = cells.rows.get_mut(name)
                    && let Some(cell) = row.get_mut(*column)
                {
                    cell.clone_from(text);
                }
            }
        }
        if let Some(error) = part.error {
            self.set_error(format!("Plugin column: {error}"));
        }
    }

    /// The run for `folder` ended: nothing more to do.
    pub(super) fn plugin_columns_done(&mut self, folder: &VfsPath, job: u64) {
        if self.column_job_is_current(folder, job) {
            self.column_jobs.remove(folder);
        }
    }

    /// The user moved: what the plugin columns compute next is near the
    /// cursor (the rows of the page and a page around it first).
    pub(super) fn sync_column_focus(&self) {
        if self.column_jobs.is_empty() {
            return;
        }
        for side in [SideId::Left, SideId::Right] {
            let panel = self.workspace.side(side).panel();
            if let Some(job) = self.column_jobs.get(panel.location()) {
                let middle = panel.cursor() + self.page.max(1) / 2;
                job.focus.store(middle, std::sync::atomic::Ordering::Relaxed);
            }
        }
    }
}

#[cfg(feature = "scripting")]
mod run {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};

    use pnxr_script::plugin::{ColumnSpec, Grants, Plugin, discover, name_matches};

    use super::*;
    use crate::app::plugins::{PluginChoice, run_choice_stoppable};
    use crate::columns::{self, BATCH, CellKey, FAILED, PENDING};

    /// The installed plugins the user has allowed.
    fn granted_plugins(paths: &pnxr_config::AppPaths) -> Vec<Plugin> {
        let (plugins, _) = discover(&paths.plugins_dir());
        let Ok(grants) = Grants::load(&paths.plugin_grants_file()) else { return Vec::new() };
        plugins.into_iter().filter(|p| grants.is_granted(p)).collect()
    }

    /// What `command` of `plugin` prints for `selection`.
    async fn print_of(
        plugin: &Plugin,
        command: String,
        folder: &VfsPath,
        selection: Vec<VfsPath>,
        registry: Arc<pnxr_vfs::ProviderRegistry>,
        paths: &pnxr_config::AppPaths,
        stop: pnxr_host::StopSignal,
    ) -> Result<Vec<String>, String> {
        let printed = Arc::new(Mutex::new(Vec::<String>::new()));
        let sink = printed.clone();
        let output: Arc<dyn Fn(&str) + Send + Sync> = Arc::new(move |line| {
            sink.lock().unwrap_or_else(|e| e.into_inner()).push(line.to_owned())
        });
        let choice = PluginChoice::Command { dir: plugin.dir.clone(), command };
        let (_, result) = run_choice_stoppable(
            choice,
            folder.clone(),
            folder.clone(),
            selection,
            registry,
            output,
            paths,
            None,
            None,
            None,
            stop,
        )
        .await;
        result?;
        let lines = printed.lock().unwrap_or_else(|e| e.into_inner()).clone();
        Ok(lines)
    }

    /// One file of the folder a column may fill.
    struct Row {
        /// Its place in the panel list (the cursor's unit).
        position: usize,
        name: String,
        key: CellKey,
    }

    /// One column: its plugin, and the files it still has to compute.
    struct Plan {
        plugin: Plugin,
        spec: ColumnSpec,
        rows: Vec<Row>,
        /// Indices into `rows` not computed yet.
        pending: Vec<usize>,
        failed: bool,
    }

    impl App {
        pub(super) fn start_plugin_columns(&mut self, folder: &VfsPath) {
            let Some(panel) = [SideId::Left, SideId::Right]
                .into_iter()
                .map(|side| self.workspace.side(side).panel())
                .find(|panel| panel.location() == folder)
            else {
                return;
            };
            // A new listing replaces the run that was going on for the folder.
            let files: Vec<(usize, String, u128, u64)> = panel
                .entries()
                .iter()
                .enumerate()
                .filter(|(_, e)| !e.is_dir() && e.name != pnxr_panel::PARENT)
                .map(|(i, e)| (i, e.name.clone(), columns::stamp(e.modified), e.size))
                .collect();
            let cursor = panel.cursor() + self.page.max(1) / 2;
            self.cancel_column_job(folder);
            if files.is_empty() || folder.container().is_some() {
                return;
            }
            self.next_column_job += 1;
            let job = ColumnJob {
                id: self.next_column_job,
                stop: Arc::new(std::sync::atomic::AtomicBool::new(false)),
                focus: Arc::new(AtomicUsize::new(cursor)),
            };
            self.column_jobs.insert(folder.clone(), job.clone());
            let paths = self.context.paths.clone();
            let registry = self.context.registry.clone();
            let folder = folder.clone();
            let events = self.events.clone();
            let session = [SideId::Left, SideId::Right]
                .into_iter()
                .any(|s| self.column_session[side_index(s)].as_ref() == Some(&folder));
            self.spawn_task(async move {
                fill_columns(&job, &folder, files, session, registry, &paths, &events).await;
                AppEvent::PluginColumnsDone(folder, job.id)
            });
        }
    }

    /// Fills the columns of `folder`: the set-up first (headings, cached
    /// values, `…` elsewhere), then batches, the rows near the cursor first.
    async fn fill_columns(
        job: &ColumnJob,
        folder: &VfsPath,
        files: Vec<(usize, String, u128, u64)>,
        session: bool,
        registry: Arc<pnxr_vfs::ProviderRegistry>,
        paths: &pnxr_config::AppPaths,
        events: &tokio::sync::mpsc::UnboundedSender<AppEvent>,
    ) {
        let stopped = || job.stop.load(Ordering::Relaxed);
        let mut plans: Vec<Plan> = Vec::new();
        for plugin in granted_plugins(paths) {
            for column in &plugin.manifest.columns {
                if !column.on_demand.is_empty() && !session {
                    continue;
                }
                let version = format!("{}@{}", plugin.manifest.name, plugin.manifest.version);
                let rows: Vec<Row> = files
                    .iter()
                    .filter(|(_, name, _, _)| name_matches(&column.patterns, name))
                    .map(|(position, name, modified, size)| Row {
                        position: *position,
                        name: name.clone(),
                        key: CellKey {
                            plugin: version.clone(),
                            column: column.id.clone(),
                            path: folder.join(name).to_string(),
                            modified: *modified,
                            size: *size,
                        },
                    })
                    .collect();
                if rows.is_empty() {
                    continue;
                }
                plans.push(Plan {
                    plugin: plugin.clone(),
                    spec: column.clone(),
                    rows,
                    pending: Vec::new(),
                    failed: false,
                });
            }
        }
        if plans.is_empty() {
            return;
        }
        // The set-up: what the cache knows is shown now.
        let mut cells = ColumnCells { job: job.id, folder: Some(folder.clone()), ..Default::default() };
        {
            let mut cache = columns::cache().lock().unwrap_or_else(|e| e.into_inner());
            for (index, plan) in plans.iter_mut().enumerate() {
                cells.heads.push(ColumnHead {
                    title: plan.spec.title.clone(),
                    width: usize::from(plan.spec.width.unwrap_or(12)).clamp(3, 40),
                });
                for row in cells.rows.values_mut() {
                    row.resize(index + 1, String::new());
                }
                for (at, row) in plan.rows.iter().enumerate() {
                    let text = match cache.get(&row.key) {
                        Some(text) => text,
                        None => {
                            plan.pending.push(at);
                            PENDING.to_owned()
                        }
                    };
                    let cell = cells
                        .rows
                        .entry(row.name.clone())
                        .or_insert_with(|| vec![String::new(); index + 1]);
                    cell.resize(index + 1, String::new());
                    cell[index] = text;
                }
            }
        }
        for row in cells.rows.values_mut() {
            row.resize(plans.len(), String::new());
        }
        if stopped() || events.send(AppEvent::PluginCells(Box::new(cells))).is_err() {
            return;
        }
        // The batches.
        while !stopped() {
            let focus = job.focus.load(Ordering::Relaxed);
            // The column whose nearest pending row is closest to the focus.
            let Some(column) = (0..plans.len())
                .filter(|c| !plans[*c].pending.is_empty())
                .min_by_key(|c| {
                    plans[*c]
                        .pending
                        .iter()
                        .map(|at| plans[*c].rows[*at].position.abs_diff(focus))
                        .min()
                        .unwrap_or(usize::MAX)
                })
            else {
                break;
            };
            let plan = &mut plans[column];
            let positions: Vec<usize> =
                plan.pending.iter().map(|at| plan.rows[*at].position).collect();
            let chosen = columns::next_batch(&positions, focus, BATCH);
            let batch: Vec<usize> = plan
                .pending
                .iter()
                .copied()
                .filter(|at| chosen.binary_search(&plan.rows[*at].position).is_ok())
                .collect();
            plan.pending.retain(|at| !batch.contains(at));
            let selection: Vec<VfsPath> =
                batch.iter().map(|at| folder.join(&plan.rows[*at].name)).collect();
            let result = print_of(
                &plan.plugin,
                format!("column:{}", plan.spec.id),
                folder,
                selection,
                registry.clone(),
                paths,
                job.stop.clone(),
            )
            .await;
            if stopped() {
                return;
            }
            let mut part = CellsPart {
                job: job.id,
                folder: folder.clone(),
                cells: Vec::new(),
                error: None,
            };
            match result {
                Ok(lines) => {
                    let mut cache = columns::cache().lock().unwrap_or_else(|e| e.into_inner());
                    for (place, at) in batch.iter().enumerate() {
                        let row = &plan.rows[*at];
                        let text = lines.get(place).cloned().unwrap_or_default();
                        cache.put(row.key.clone(), text.clone());
                        part.cells.push((column, row.name.clone(), text));
                    }
                }
                Err(error) => {
                    for at in &batch {
                        part.cells.push((column, plan.rows[*at].name.clone(), FAILED.to_owned()));
                    }
                    if !plan.failed {
                        plan.failed = true;
                        part.error = Some(format!("{}: {error}", plan.spec.title));
                    }
                }
            }
            if events.send(AppEvent::PluginCellsPart(Box::new(part))).is_err() {
                return;
            }
        }
    }

    /// The text a previewer plugin makes for `path`: `Some(markdown)` when
    /// an allowed plugin has a previewer for its name.
    pub(crate) async fn preview_text(
        registry: Arc<pnxr_vfs::ProviderRegistry>,
        paths: &pnxr_config::AppPaths,
        path: &VfsPath,
    ) -> Option<Result<String, String>> {
        let name = path.file_name()?.to_owned();
        let folder = path.parent()?;
        for plugin in granted_plugins(paths) {
            for previewer in &plugin.manifest.previewers {
                if !name_matches(&previewer.patterns, &name) {
                    continue;
                }
                let command = format!("preview:{}", previewer.id);
                let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
                let result =
                    print_of(&plugin, command, &folder, vec![path.clone()], registry, paths, stop)
                        .await;
                return Some(result.map(|lines| lines.join("\n")));
            }
        }
        None
    }
}

#[cfg(feature = "scripting")]
pub(crate) use run::preview_text;

/// Without scripting there are no previewers.
#[cfg(not(feature = "scripting"))]
pub(crate) async fn preview_text(
    _registry: std::sync::Arc<pnxr_vfs::ProviderRegistry>,
    _paths: &pnxr_config::AppPaths,
    _path: &VfsPath,
) -> Option<Result<String, String>> {
    None
}
