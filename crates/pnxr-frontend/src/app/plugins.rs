//! Plugin commands and scripts from the panels (Ctrl+X).
//!
//! Ctrl+X lists the commands of the installed plugins, and, when the cursor
//! is on a `.rhai` file, "run this script". A plugin runs with what
//! its manifest asks for once the user allowed it; a script from a panel
//! may change only the folder it is in, after a confirmation each time.
//! Both run on a thread of their own, so a stuck script never blocks the
//! interface; their printed lines are shown when they end.
//!
//! Scripts and plugins run in this process, on the Rhai and WASM engines
//! (ADR 0068): the window, the terminal and `pnxr` all use the same path.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use pnxr_config::AppPaths;
use pnxr_vfs::VfsPath;

use pnxr_config::{Action, Category};

use super::{App, AppEvent};
use crate::commands::{CommandEntry, SCRIPTS, Target, plugin_category};
use crate::dialogs::{ChooseDialog, ChoosePurpose, ConfirmDialog, ConfirmPurpose, Overlay};
use crate::input::KeyPress;
use pnxr_config::Key;

/// What queues the copies, moves and deletes of a script.
#[cfg(feature = "scripting")]
pub(super) type JobsHandle = Option<Arc<dyn pnxr_script::Jobs>>;
/// Without scripting there is nothing to queue for.
#[cfg(not(feature = "scripting"))]
pub(super) type JobsHandle = Option<()>;

/// What shows the dialogs of a script: the interface's own, or none (columns
/// and previews never ask).
#[cfg(feature = "scripting")]
pub(super) type UiHandle = Option<Arc<dyn pnxr_script::Ui>>;
/// Without scripting there is nothing to show dialogs for.
#[cfg(not(feature = "scripting"))]
pub(super) type UiHandle = Option<()>;

/// One row of the Ctrl+X list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PluginChoice {
    /// A command of the plugin in `dir`.
    Command {
        /// The plugin's folder.
        dir: PathBuf,
        /// The command's id.
        command: String,
    },
    /// The script file under the cursor.
    Script(PathBuf),
    /// A script of the user's scripts folder: it runs like a script from a
    /// panel, without the question, since the user put it there.
    UserScript(PathBuf),
    /// "Browse and install plugins…".
    Store,
}

/// Script file name endings.
const SCRIPT_EXTENSIONS: [&str; 1] = [".rhai"];

/// Whether `path` is a script the panels can run.
fn is_script(path: &VfsPath) -> bool {
    let local = path.scheme() == "file" && path.container().is_none();
    let name = path.file_name().unwrap_or("");
    local && SCRIPT_EXTENSIONS.iter().any(|ext| name.ends_with(ext))
}

impl App {
    /// Every command for the command list (F9): the built-in ones, the
    /// commands of the installed plugins, the user's scripts and the script
    /// under the cursor.
    pub fn commands(&self) -> Vec<CommandEntry> {
        let mut entries: Vec<CommandEntry> =
            Action::ALL.iter().map(|&a| CommandEntry::action(a)).collect();
        if !cfg!(feature = "scripting") {
            return entries;
        }
        let (plugins, _) = list_plugins(&self.context.paths.plugins_dir());
        for (dir, name, commands) in plugins {
            for (id, title, category) in commands {
                entries.push(CommandEntry {
                    id: format!("plugin.{name}.{id}"),
                    category: plugin_category(category.as_deref()),
                    label: title,
                    target: Target::Plugin(PluginChoice::Command { dir: dir.clone(), command: id }),
                });
            }
        }
        for script in crate::scripts::list(&self.context.paths.scripts_dir()) {
            // A built-in category of the header places the command there;
            // anything else is a script. The id survives a rename of the file.
            let category = Category::ALL
                .iter()
                .map(|c| c.title())
                .find(|title| title.eq_ignore_ascii_case(script.meta.category.trim()))
                .unwrap_or(SCRIPTS);
            entries.push(CommandEntry {
                id: format!("script.{}", script.id()),
                category: category.to_owned(),
                label: script.title().to_owned(),
                target: Target::Plugin(PluginChoice::UserScript(script.file.clone())),
            });
        }
        if let Some(current) = self.workspace.active().current_path().filter(is_script) {
            entries.push(CommandEntry {
                id: String::new(),
                category: SCRIPTS.to_owned(),
                label: format!("Run {}", current.file_name().unwrap_or("")),
                target: Target::Plugin(PluginChoice::Script(
                    current.to_local_path().unwrap_or_default(),
                )),
            });
        }
        // Plugin commands join the built-in ones of their category.
        let order = |category: &str| {
            Category::ALL.iter().position(|c| c.title() == category).unwrap_or(Category::ALL.len())
        };
        entries.sort_by_key(|e| (order(&e.category), e.category == SCRIPTS));
        entries
    }

    /// The name of command `id` for messages (`Files/Copy`).
    pub fn command_label(&self, id: &str) -> String {
        if let Some(action) = Action::from_id(id) {
            return CommandEntry::action(action).name();
        }
        self.commands().into_iter().find(|e| e.id == id).map(|e| e.name()).unwrap_or(id.to_owned())
    }

    /// Runs the command `id` (built-in, plugin or script); `false` when
    /// there is no such command.
    pub fn run_command(&mut self, id: &str) -> bool {
        if let Some(action) = Action::from_id(id) {
            self.perform(action);
            return true;
        }
        match self.commands().into_iter().find(|e| e.id == id) {
            Some(entry) => {
                self.run_entry(entry.target);
                true
            }
            None => false,
        }
    }

    /// Runs a row of the command list.
    pub(super) fn run_entry(&mut self, target: Target) {
        match target {
            Target::Action(action) => self.perform(action),
            Target::Plugin(choice) => self.plugin_chosen(choice),
        }
    }

    /// Ctrl+X: choose a plugin command (or the script under the cursor).
    pub(super) fn choose_plugin_command(&mut self) {
        if !cfg!(feature = "scripting") {
            self.set_error("Plugins and scripts are not part of this build");
            return;
        }
        let mut items = Vec::new();
        let mut choices = Vec::new();
        if let Some(current) = self.workspace.active().current_path().filter(is_script) {
            items.push(format!("Run script {}", current.file_name().unwrap_or("")));
            choices.push(PluginChoice::Script(current.to_local_path().unwrap_or_default()));
        }
        let (plugins, problems) = list_plugins(&self.context.paths.plugins_dir());
        for (dir, name, commands) in plugins {
            for (id, title, _) in commands {
                items.push(format!("{name}: {title}"));
                choices.push(PluginChoice::Command { dir: dir.clone(), command: id });
            }
        }
        if let Some(problem) = problems.first() {
            self.set_error(problem.clone());
        }
        items.push("Browse and install plugins…".to_owned());
        choices.push(PluginChoice::Store);
        let dialog =
            ChooseDialog::new("Plugins and scripts", items, ChoosePurpose::Plugin(choices));
        let mut dialog = dialog;
        dialog.footer = crate::hints::pick(false, "close");
        self.overlay = Some(Overlay::Choose(dialog));
    }

    /// A row of the Ctrl+X list was chosen.
    pub(super) fn plugin_chosen(&mut self, choice: PluginChoice) {
        let folder = self.workspace.active().location().clone();
        let (title, lines) = match &choice {
            PluginChoice::UserScript(_)
                if folder.scheme() != "file" || folder.container().is_some() =>
            {
                return self.set_error("Scripts run from local folders only");
            }
            PluginChoice::UserScript(_) => return self.run_plugin_choice(choice),
            PluginChoice::Store => return self.open_plugin_store(false),
            PluginChoice::Script(script) => {
                if folder.scheme() != "file" || folder.container().is_some() {
                    self.set_error("Scripts run from local folders only");
                    return;
                }
                let name = script.file_name().unwrap_or_default().to_string_lossy().into_owned();
                (
                    "Run script".to_owned(),
                    vec![
                        format!("Run {name}?"),
                        format!("It may read and change {}", super::display_location(&folder)),
                        "and read the other panel's folder.".to_owned(),
                    ],
                )
            }
            PluginChoice::Command { dir, .. } => {
                match permission_question(dir, &self.context.paths.plugin_grants_file()) {
                    Ok(None) => return self.run_plugin_choice(choice),
                    Ok(Some(lines)) => ("Allow plugin".to_owned(), lines),
                    Err(error) => return self.set_error(error),
                }
            }
        };
        self.overlay = Some(Overlay::Confirm(ConfirmDialog {
            title,
            lines,
            purpose: ConfirmPurpose::RunPlugin(choice),
        }));
    }

    /// Runs the choice (permission given).
    pub(super) fn run_plugin_choice(&mut self, choice: PluginChoice) {
        let panel = self.workspace.active().location().clone();
        let other = self.workspace.inactive().location().clone();
        let selection = self.targets();
        let registry = self.context.registry.clone();
        let paths = self.context.paths.clone();
        let plugin = match &choice {
            PluginChoice::Command { dir, .. } => Some(dir.clone()),
            _ => None,
        };
        #[cfg(feature = "scripting")]
        let who = match &choice {
            PluginChoice::Command { dir, .. } => dir.file_name(),
            PluginChoice::Script(script) | PluginChoice::UserScript(script) => script.file_name(),
            PluginChoice::Store => None,
        }
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
        #[cfg(feature = "scripting")]
        let ui: UiHandle = Some(Arc::new(super::AppUi::new(self.events.clone(), &who)));
        #[cfg(not(feature = "scripting"))]
        let ui: UiHandle = None;
        #[cfg(feature = "scripting")]
        let jobs: JobsHandle = Some(Arc::new(super::AppJobs::new(self.events.clone())));
        #[cfg(not(feature = "scripting"))]
        let jobs: JobsHandle = None;
        self.spawn_task(async move {
            let printed = Arc::new(Mutex::new(Vec::<String>::new()));
            let sink = printed.clone();
            let output: Arc<dyn Fn(&str) + Send + Sync> = Arc::new(move |line| {
                sink.lock().unwrap_or_else(|e| e.into_inner()).push(line.to_owned())
            });
            let (title, result) = run_choice(
                choice, panel, other, selection, registry, output, &paths, ui, jobs, None,
            )
            .await;
            let lines = printed.lock().unwrap_or_else(|e| e.into_inner()).clone();
            AppEvent::ScriptDone { title, lines, error: result.err(), plugin }
        });
    }
}

/// What is left of the TypeScript era in the data folder: plugins whose
/// `main` is `.ts` or `.js`, and scripts of those kinds.
fn old_scripts(paths: &AppPaths) -> Vec<String> {
    let mut found = Vec::new();
    if let Ok(read) = std::fs::read_dir(paths.plugins_dir()) {
        for entry in read.flatten() {
            let manifest = entry.path().join("plugin.json");
            let Ok(text) = std::fs::read_to_string(&manifest) else { continue };
            let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else { continue };
            let main = value.get("main").and_then(|v| v.as_str()).unwrap_or("main.rhai");
            if main.ends_with(".ts") || main.ends_with(".js") {
                found.push(format!("plugin {}", entry.file_name().to_string_lossy()));
            }
        }
    }
    if let Ok(read) = std::fs::read_dir(paths.scripts_dir()) {
        for entry in read.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.ends_with(".ts") || name.ends_with(".js") {
                found.push(format!("script {name}"));
            }
        }
    }
    found.sort();
    found
}

impl App {
    /// Says once that TypeScript scripts and plugins are not run any more
    /// (API 1 ended with the move to Rhai and WASM, ADR 0068).
    pub(super) fn note_old_scripts(&mut self) {
        let marker = self.context.paths.data_dir.join("old-scripts-noted");
        if marker.exists() {
            return;
        }
        let found = old_scripts(&self.context.paths);
        if found.is_empty() {
            return;
        }
        let _ = std::fs::write(&marker, found.join("\n"));
        let mut lines = vec![
            "Scripts and plugins in TypeScript or JavaScript do not run any more:".to_owned(),
            "Pairnox now runs Rhai scripts and WASM plugins (API 2).".to_owned(),
            String::new(),
        ];
        lines.extend(found.iter().take(8).map(|f| format!("  {f}")));
        if found.len() > 8 {
            lines.push(format!("  and {} more", found.len() - 8));
        }
        lines.push(String::new());
        lines.push(
            "They were left in place. docs/scripting.md says how to rewrite them.".to_owned(),
        );
        self.overlay = Some(Overlay::Message(crate::MessageDialog {
            title: "Old scripts".to_owned(),
            lines,
            then: None,
            then_choose: None,
            back: false,
            back_to_settings: None,
            back_stash: false,
            logo: false,
            busy: false,
            fixed: false,
            reply: None,
        }));
    }

    /// Shows what a plugin command found as a list to sort and mark.
    pub(super) fn show_results(
        &mut self,
        results: crate::results::Results,
        plugin: Option<PathBuf>,
    ) {
        let dialog = Self::results_dialog(results, plugin, 0);
        self.overlay = Some(Overlay::Choose(dialog));
    }

    /// The list for `results`, the cursor on row `cursor`.
    pub(super) fn results_dialog(
        results: crate::results::Results,
        plugin: Option<PathBuf>,
        cursor: usize,
    ) -> ChooseDialog {
        let mut dialog = ChooseDialog::new(
            &results.heading(),
            results.lines(),
            ChoosePurpose::PluginResults { results: Box::new(results), plugin },
        );
        if let ChoosePurpose::PluginResults { results, .. } = &dialog.purpose {
            dialog.footer = results.hint();
        }
        dialog.cursor = cursor.min(dialog.items.len().saturating_sub(1));
        dialog
    }

    /// Keys of a plugin's results list: marks, sort, trash and the plugin's
    /// own actions. `None` when the key is not one of them.
    pub(super) fn results_key(
        &mut self,
        dialog: &mut ChooseDialog,
        press: &KeyPress,
    ) -> Option<bool> {
        let ChoosePurpose::PluginResults { results, plugin } = &mut dialog.purpose else {
            return None;
        };
        let key = press.plain();
        let delete = key == Some(Key::Delete)
            || self.context.keymap.action_for(&press.chord) == Some(Action::Delete);
        let cursor = dialog.cursor;
        let current = results.rows.get(cursor).map(|r| r.path.clone());
        let mut changed = true;
        match key {
            Some(Key::Space) => {
                if let Some(row) = results.rows.get_mut(cursor) {
                    row.marked = !row.marked;
                }
                dialog.cursor = (cursor + 1).min(results.rows.len().saturating_sub(1));
            }
            Some(Key::Char('a')) => results.toggle_all_but_best(),
            Some(Key::Char('u')) => results.unmark_all(),
            Some(Key::Char('s')) => results.next_sort(),
            Some(Key::Char('r')) => results.reverse(),
            _ if delete => {
                let marked = results.marked();
                if marked.is_empty() {
                    self.set_error("Nothing is marked: Space marks a file, a marks the extras");
                    return Some(true);
                }
                // The same question and trash as in a panel, for the marked files.
                self.target_override = Some(marked);
                self.perform(Action::Delete);
                self.target_override = None;
                return Some(false);
            }
            Some(Key::Char(c)) if results.action_for(c).is_some() => {
                let marked = results.marked();
                let command = results.action_for(c).map(|a| a.command.clone()).unwrap_or_default();
                let (Some(dir), false) = (plugin.clone(), marked.is_empty()) else {
                    self.set_error("Nothing is marked: Space marks a file, a marks the extras");
                    return Some(true);
                };
                self.target_override = Some(marked);
                self.plugin_chosen(PluginChoice::Command { dir, command });
                self.target_override = None;
                return Some(false);
            }
            _ => changed = false,
        }
        if !changed {
            return None;
        }
        // Rebuild the rows, the cursor staying on the same file after a sort.
        let keep_cursor = if matches!(key, Some(Key::Char('s' | 'r'))) {
            current.and_then(|p| results.rows.iter().position(|r| r.path == p)).unwrap_or(0)
        } else {
            dialog.cursor
        };
        let (results, plugin) = (results.clone(), plugin.clone());
        *dialog = Self::results_dialog(*results, plugin, keep_cursor);
        Some(true)
    }
}

/// The short name of a plugin command, for the bottom bar and the command
/// list (derived from its title when the manifest has none).
#[cfg(feature = "scripting")]
pub fn plugin_short_name(dir: &Path, command: &str) -> String {
    pnxr_script::plugin::Plugin::load(dir)
        .ok()
        .and_then(|p| p.command(command).map(|c| c.short_name()))
        .unwrap_or_default()
}

/// The shortcut, function key and button name every installed plugin
/// declares for its commands (the button name falls back to the short name
/// derived from the title).
#[cfg(feature = "scripting")]
pub fn plugin_key_defaults(dir: &Path) -> Vec<pnxr_config::PluginKeyDefault> {
    let (plugins, _) = pnxr_script::plugin::discover(dir);
    plugins
        .iter()
        .flat_map(|plugin| {
            plugin.manifest.commands.iter().map(|c| pnxr_config::PluginKeyDefault {
                id: plugin.manifest.command_key(&c.id),
                shortcut: c.shortcut.clone(),
                fkey: c.fkey.clone(),
                label: Some(c.short_name()),
            })
        })
        .collect()
}

/// Without the plugin engine there are no plugin commands.
#[cfg(not(feature = "scripting"))]
pub fn plugin_key_defaults(_dir: &Path) -> Vec<pnxr_config::PluginKeyDefault> {
    Vec::new()
}

/// Without the plugin engine there are no plugin commands.
#[cfg(not(feature = "scripting"))]
pub fn plugin_short_name(_dir: &Path, _command: &str) -> String {
    String::new()
}

/// A plugin's folder, name and commands (id, title, category).
type PluginRow = (PathBuf, String, Vec<(String, String, Option<String>)>);

/// Installed plugins as (folder, name, [(command id, title, category)]),
/// and problems.
#[cfg(feature = "scripting")]
fn list_plugins(dir: &Path) -> (Vec<PluginRow>, Vec<String>) {
    let (plugins, problems) = pnxr_script::plugin::discover(dir);
    let rows = plugins
        .into_iter()
        .map(|plugin| {
            let commands = plugin
                .manifest
                .commands
                .iter()
                .map(|c| (c.id.clone(), c.title.clone(), c.category.clone()))
                .collect();
            (plugin.dir.clone(), plugin.manifest.name.clone(), commands)
        })
        .collect();
    (rows, problems)
}

#[cfg(not(feature = "scripting"))]
fn list_plugins(_dir: &Path) -> (Vec<PluginRow>, Vec<String>) {
    (Vec::new(), Vec::new())
}

/// `None` when the plugin in `dir` is allowed already, otherwise the
/// question to ask.
#[cfg(feature = "scripting")]
fn permission_question(dir: &Path, grants: &Path) -> Result<Option<Vec<String>>, String> {
    use pnxr_script::plugin::{Grants, Plugin};
    let plugin = Plugin::load(dir).map_err(|e| e.to_string())?;
    let grants = Grants::load(grants).map_err(|e| e.to_string())?;
    if grants.is_granted(&plugin) {
        return Ok(None);
    }
    let mut lines = vec![format!("Allow plugin {} {} to:", plugin.name(), plugin.manifest.version)];
    lines
        .extend(plugin.manifest.permissions.describe().into_iter().map(|line| format!("  {line}")));
    lines.push("You are asked again if an update wants more.".into());
    Ok(Some(lines))
}

#[cfg(not(feature = "scripting"))]
fn permission_question(_dir: &Path, _grants: &Path) -> Result<Option<Vec<String>>, String> {
    Err("Plugins are not part of this build".into())
}

/// Where the functions that plugins provide are found.
#[cfg(feature = "scripting")]
fn api_setup(paths: &AppPaths) -> pnxr_script::apis::ApiSetup {
    pnxr_script::apis::ApiSetup {
        plugins_dir: paths.plugins_dir(),
        grants_file: paths.plugin_grants_file(),
    }
}

/// Runs a choice to its end: its title for messages, and its result.
#[cfg(feature = "scripting")]
#[allow(clippy::too_many_arguments)]
pub(super) async fn run_choice(
    choice: PluginChoice,
    panel: VfsPath,
    other: VfsPath,
    selection: Vec<VfsPath>,
    registry: Arc<pnxr_vfs::ProviderRegistry>,
    output: pnxr_script::Output,
    paths: &AppPaths,
    ui: UiHandle,
    jobs: JobsHandle,
    event: Option<serde_json::Value>,
) -> (String, Result<(), String>) {
    use pnxr_script::plugin::{Context, Grants, Plugin};
    use pnxr_script::{Invocation, Permissions, ScriptOptions};

    match choice {
        PluginChoice::Command { dir, command } => {
            let plugin = match Plugin::load(&dir) {
                Ok(plugin) => plugin,
                Err(e) => return (dir.display().to_string(), Err(e.to_string())),
            };
            let title =
                plugin.command(&command).map(|c| c.title.clone()).unwrap_or(command.clone());
            let granted = Grants::load(&paths.plugin_grants_file()).and_then(|mut grants| {
                if !grants.is_granted(&plugin) {
                    grants.grant(&plugin)?;
                }
                Ok(())
            });
            if let Err(e) = granted {
                return (title, Err(e.to_string()));
            }
            let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"));
            let context = Context {
                panel: Some(panel),
                other: Some(other),
                selection,
                home: home.map(PathBuf::from),
                results: true,
                ui,
                jobs,
                event,
                data_dir: Some(paths.data_dir.clone()),
                apis: Some(api_setup(paths)),
                ..Context::default()
            };
            let result = plugin.run(&command, &context, registry, output).await;
            (title, result.map_err(|e| e.to_string()))
        }
        PluginChoice::Script(script) | PluginChoice::UserScript(script) => {
            let name = script.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let source = match std::fs::read_to_string(&script) {
                Ok(source) => source,
                Err(e) => return (name, Err(format!("{}: {e}", script.display()))),
            };
            let mut permissions = Permissions::none();
            permissions.allow_write(panel.clone()).allow_read(other.clone());
            // The user's own scripts may call any function of an allowed plugin.
            permissions.allow_api("*");
            let caller = Context {
                panel: Some(panel.clone()),
                other: Some(other.clone()),
                selection: selection.clone(),
                ui: ui.clone(),
                jobs: jobs.clone(),
                ..Context::default()
            };
            let apis = Arc::new(pnxr_script::apis::PluginApis::new(
                api_setup(paths),
                &caller,
                registry.clone(),
                output.clone(),
            ));
            let mut options = ScriptOptions::new(
                registry,
                panel.to_local_path().unwrap_or_default(),
                permissions,
                output,
            );
            options.invocation =
                Some(Invocation::new("run", Some(&panel), Some(&other), &selection));
            options.ui = ui;
            options.jobs = jobs;
            options.apis = Some(apis);
            let result = pnxr_script::run(&script.display().to_string(), &source, options).await;
            (name, result.map_err(|e| e.to_string()))
        }
        PluginChoice::Store => ("Plugins".into(), Ok(())),
    }
}

/// Runs the `pnxr` program with `args` (in `folder`, if given), with this
/// program's settings folders: what it prints goes to `output`, what it
/// reports on failure is the error.
#[cfg(feature = "scripting")]
pub(super) async fn run_pnxr(
    args: Vec<String>,
    paths: &AppPaths,
    folder: Option<PathBuf>,
    output: Arc<dyn Fn(&str) + Send + Sync>,
) -> Result<(), String> {
    let program = pnxr_program();
    let mut command = std::process::Command::new(&program);
    pnxr_vfs::proc::hide_console(&mut command);
    command
        .args(args)
        .env("PNXR_CONFIG_DIR", &paths.config_dir)
        .env("PNXR_DATA_DIR", &paths.data_dir)
        // This front end can show a list of results (`pnxr.showResults`).
        .env("PNXR_RESULTS", "1")
        .stdin(std::process::Stdio::null());
    if let Some(folder) = folder {
        command.current_dir(folder);
    }
    match tokio::task::spawn_blocking(move || command.output()).await {
        Ok(Ok(finished)) => {
            for line in String::from_utf8_lossy(&finished.stdout).lines() {
                output(line);
            }
            if finished.status.success() {
                Ok(())
            } else {
                let error = String::from_utf8_lossy(&finished.stderr);
                let error = error.trim().trim_start_matches("pnxr: ");
                Err(if error.is_empty() {
                    format!("pnxr ended with {}", finished.status)
                } else {
                    error.to_owned()
                })
            }
        }
        Ok(Err(e)) => Err(format!("cannot start {}: {e}", program.display())),
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(not(feature = "scripting"))]
pub(super) async fn run_pnxr(
    _args: Vec<String>,
    _paths: &AppPaths,
    _folder: Option<PathBuf>,
    _output: Arc<dyn Fn(&str) + Send + Sync>,
) -> Result<(), String> {
    Err("Plugins and scripts are not part of this build".into())
}

/// The `pnxr` program: `PNXR_PROGRAM` if set, else this program when it is
/// `pnxr` (the terminal UI), else the one next to it, else the one on the
/// `PATH`.
#[cfg(feature = "scripting")]
fn pnxr_program() -> PathBuf {
    if let Some(program) = std::env::var_os("PNXR_PROGRAM") {
        return program.into();
    }
    let name = format!("pnxr{}", std::env::consts::EXE_SUFFIX);
    let exe = std::env::current_exe().ok();
    if let Some(exe) = exe.as_ref().filter(|exe| exe.file_name() == Some(name.as_ref())) {
        return exe.clone();
    }
    exe.and_then(|exe| exe.parent().map(|dir| dir.join(&name)))
        .filter(|sibling| sibling.is_file())
        .unwrap_or_else(|| name.into())
}

#[cfg(not(feature = "scripting"))]
#[allow(clippy::too_many_arguments)]
pub(super) async fn run_choice(
    _choice: PluginChoice,
    _panel: VfsPath,
    _other: VfsPath,
    _selection: Vec<VfsPath>,
    _registry: Arc<pnxr_vfs::ProviderRegistry>,
    _output: Arc<dyn Fn(&str) + Send + Sync>,
    _paths: &AppPaths,
    _ui: UiHandle,
    _jobs: JobsHandle,
    _event: Option<serde_json::Value>,
) -> (String, Result<(), String>) {
    ("Plugins".into(), Err("Plugins are not part of this build".into()))
}

#[cfg(all(test, feature = "scripting"))]
mod default_key_tests {
    use super::*;

    /// The keys a plugin declares in its manifest become defaults that fit
    /// with the built-in ones.
    #[test]
    fn the_default_keys_a_plugin_declares_are_conflict_free() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("lens");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("plugin.json"),
            r#"{ "name": "lens", "version": "1.0.0", "api": 2,
                 "commands": [{ "id": "find", "title": "Find", "short": "Lens",
                                "fkey": "Shift+F9", "shortcut": "Ctrl+Shift+I" }] }"#,
        )
        .unwrap();
        std::fs::write(dir.join("main.rhai"), "log(\"x\");").unwrap();
        let config = pnxr_config::Config {
            plugin_defaults: plugin_key_defaults(root.path()),
            ..Default::default()
        };
        let found = config
            .plugin_defaults
            .iter()
            .find(|d| d.id == "plugin.lens.find")
            .expect("the plugin declares its keys");
        assert_eq!(found.fkey.as_deref(), Some("Shift+F9"));
        let (keymap, warnings) = pnxr_config::Keymap::from_config(&config);
        assert!(warnings.is_empty(), "{warnings:?}");
        let key: pnxr_config::KeyChord = "Shift+F9".parse().unwrap();
        assert_eq!(keymap.extra_for(&key), Some("plugin.lens.find"));
        assert_eq!(keymap.bar_label(&key).as_deref(), Some("Lens"));
    }
}

#[cfg(test)]
mod old_script_tests {
    use super::*;

    #[test]
    fn typescript_plugins_and_scripts_are_found() {
        let dir = tempfile::tempdir().unwrap();
        let paths = AppPaths { config_dir: dir.path().join("c"), data_dir: dir.path().join("d") };
        let plugin = paths.plugins_dir().join("old");
        let fresh = paths.plugins_dir().join("fresh");
        std::fs::create_dir_all(&plugin).unwrap();
        std::fs::create_dir_all(&fresh).unwrap();
        std::fs::create_dir_all(paths.scripts_dir()).unwrap();
        std::fs::write(plugin.join("plugin.json"), r#"{"name":"old","main":"main.ts"}"#).unwrap();
        std::fs::write(fresh.join("plugin.json"), r#"{"name":"fresh","main":"main.rhai"}"#)
            .unwrap();
        std::fs::write(paths.scripts_dir().join("tidy.ts"), "").unwrap();
        std::fs::write(paths.scripts_dir().join("keep.rhai"), "").unwrap();
        assert_eq!(old_scripts(&paths), ["plugin old", "script tidy.ts"]);
    }
}
