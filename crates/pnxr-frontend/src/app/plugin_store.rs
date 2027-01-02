//! The Plugins dialog (Settings > Plugins…, Ctrl+Shift+P). Shared by the
//! terminal and the window.
//!
//! The list shows every plugin of the configured repositories: where it comes
//! from, its name, its catalogue version and a flag (`[installed]`,
//! `[installed, update 1.3.0]`, `requires newer Pairnox`). Typing filters.
//! The keys follow the row: Enter installs or updates, Delete uninstalls
//! (after a question), F3 shows the details, F5 refreshes, F7 opens the list
//! of repositories. Installing and uninstalling happen in the row, with the
//! dialog open. The official repository cannot be removed, only switched off.

use pnxr_config::PluginRepository;

use super::{App, AppEvent};
use crate::dialogs::{
    Accent, ChooseDialog, ChoosePurpose, ConfirmDialog, ConfirmPurpose, InputPurpose,
    MessageDialog, Overlay, RowMark,
};
use crate::input::KeyPress;
use crate::manager::{self, ManagerRow};
use pnxr_config::Key;

/// One row of the plugin list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoreRow {
    /// The plugin's name.
    pub name: String,
    /// What finds it again in the catalogue (`name@official`, or the
    /// repository that lists it).
    pub selector: String,
    /// `Official` or `Unofficial`.
    pub origin: String,
    /// The version the catalogue has.
    pub version: String,
    /// The installed version, if it is installed.
    pub installed: Option<String>,
    /// A newer version is in the catalogue.
    pub update: bool,
    /// It needs a newer Pairnox than this one.
    pub newer: bool,
    /// Why it needs a newer Pairnox, one line each.
    pub newer_because: Vec<String>,
    /// One line about it.
    pub description: String,
    /// The titles of its commands.
    pub commands: Vec<String>,
    /// What it asks to do, in words.
    pub permissions: Vec<String>,
    /// What is going on with it (`installing…`, `failed: …`).
    pub busy: Option<String>,
}

impl StoreRow {
    /// The flag at the end of the row.
    pub fn flag(&self) -> String {
        if let Some(busy) = &self.busy {
            return busy.clone();
        }
        if self.newer {
            return "requires newer Pairnox".into();
        }
        match (&self.installed, self.update) {
            (Some(_), true) => format!("[installed, update {}]", self.version),
            (Some(_), false) => "[installed]".into(),
            (None, _) => String::new(),
        }
    }

    /// What Enter does on this row: nothing when it is done, going on, or
    /// cannot be installed here.
    pub fn enter(&self) -> Option<&'static str> {
        if self.busy.as_ref().is_some_and(|b| !b.starts_with("failed")) || self.newer {
            return None;
        }
        match (&self.installed, self.update) {
            (None, _) => Some("install"),
            (Some(_), true) => Some("update"),
            (Some(_), false) => None,
        }
    }

    /// Whether Delete uninstalls it.
    pub fn can_uninstall(&self) -> bool {
        self.installed.is_some() && self.busy.as_ref().is_none_or(|b| b.starts_with("failed"))
    }

    fn accent(&self) -> Option<Accent> {
        match &self.busy {
            Some(b) if b.starts_with("failed") => Some(Accent::Bad),
            Some(_) => None,
            None if self.newer => Some(Accent::Warn),
            None if self.installed.is_some() => Some(Accent::Info),
            None => None,
        }
    }
}

/// What the plugin dialog shows and works on.
#[derive(Debug, Clone, Default)]
pub struct PluginStoreState {
    /// Every plugin of the repositories.
    pub rows: Vec<StoreRow>,
    /// What went wrong with some repositories.
    pub problems: Vec<String>,
}

/// One row of the list of repositories.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoRow {
    /// `url` or `url#reference`.
    pub label: String,
    /// The built-in official repository.
    pub official: bool,
}

/// The text of the rows, the columns lined up, and the colour of each flag.
fn store_lines(rows: &[&StoreRow]) -> (Vec<String>, Vec<Option<RowMark>>) {
    let name = rows.iter().map(|r| r.name.chars().count()).max().unwrap_or(0);
    let version = rows.iter().map(|r| r.version.chars().count()).max().unwrap_or(0);
    let mut lines = Vec::new();
    let mut marks = Vec::new();
    for row in rows {
        let head = format!("{:<10} {:<name$}  {:<version$} ", row.origin, row.name, row.version);
        let flag = row.flag();
        marks.push(
            row.accent()
                .filter(|_| !flag.is_empty())
                .map(|accent| RowMark { from: head.chars().count(), accent }),
        );
        lines.push(format!("{head}{flag}").trim_end().to_owned());
    }
    (lines, marks)
}

/// The key row for the focused row: what Enter does there, and the keys that
/// apply to it.
fn store_footer(row: Option<&StoreRow>, query: &str) -> String {
    let mut extra: Vec<&str> = Vec::new();
    if row.is_some() {
        extra.push("F3: details");
    }
    if row.is_some_and(StoreRow::can_uninstall) {
        extra.push("Delete: uninstall");
    }
    extra.extend(["F5: refresh", "F7: repositories"]);
    extra.push(if query.is_empty() { "Type: filter" } else { "Backspace: erase" });
    let keys = match row.and_then(StoreRow::enter) {
        Some(verb) => crate::hints::manager(verb, &extra),
        None => {
            let mut keys: Vec<String> = extra.iter().map(|k| (*k).to_owned()).collect();
            keys.push("F1: help".into());
            crate::hints::keys(&keys, "close")
        }
    };
    // Why a plugin is flagged, so it can be told apart at once from a real
    // "needs a newer Pairnox".
    let keys = match row.filter(|r| r.newer && !r.newer_because.is_empty()) {
        Some(r) => crate::hints::status(&r.newer_because.join("; "), &keys),
        None => keys,
    };
    if query.is_empty() { keys } else { crate::hints::status(&format!("Filter: {query}_"), &keys) }
}

fn message_dialog(items: Vec<String>) -> ChooseDialog {
    let mut dialog = ChooseDialog::new("Plugins", items, ChoosePurpose::PluginStore(Vec::new()));
    dialog.footer = store_footer(None, "");
    dialog
}

/// A message as rows of the list, short enough to be read whole in a small
/// window (rows are not wrapped); a longer word, such as an address, keeps a
/// row of its own.
fn message_rows(text: &str) -> Vec<String> {
    const WIDTH: usize = 44;
    let mut rows: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match rows.last_mut() {
            Some(row) if row.chars().count() + 1 + word.chars().count() <= WIDTH => {
                row.push(' ');
                row.push_str(word);
            }
            _ => rows.push(word.to_owned()),
        }
    }
    rows
}

#[cfg(feature = "scripting")]
mod live {
    use std::path::PathBuf;

    use pnxr_config::AppPaths;
    use pnxr_script::catalog::{self, Row};
    use pnxr_script::plugin::Grants;
    use pnxr_script::source::Lock;

    use super::*;

    fn specs(config: &pnxr_config::PluginSettings) -> Vec<catalog::RepositorySpec> {
        let extra: Vec<_> = config
            .repositories
            .iter()
            .map(|r| catalog::RepositorySpec::new(r.url.clone(), r.reference.clone()))
            .collect();
        catalog::repositories(config.official, Some(&config.catalog_url), &extra)
    }

    fn to_row(row: &Row) -> StoreRow {
        let selector = if row.entry.official {
            format!("{}@official", row.entry.name)
        } else {
            format!("{}@{}", row.entry.name, row.entry.listed_in)
        };
        StoreRow {
            name: row.entry.name.clone(),
            selector,
            origin: if row.entry.official { "Official" } else { "Unofficial" }.into(),
            version: row.entry.version.clone(),
            installed: row.installed.clone(),
            update: row.update,
            newer: row.entry.needs_newer,
            newer_because: row.entry.newer_because.clone(),
            description: row.entry.description.clone(),
            commands: row.entry.commands.clone(),
            permissions: row.entry.permissions.clone(),
            busy: None,
        }
    }

    /// The catalogue rows with their lines, and what went wrong.
    pub(super) fn load(
        config: &pnxr_config::PluginSettings,
        paths: &AppPaths,
        refresh: bool,
    ) -> (Vec<StoreRow>, Vec<String>) {
        let (entries, problems) =
            catalog::available(&paths.plugin_catalog_dir(), &specs(config), refresh);
        let rows = catalog::rows(&entries, "", &paths.plugins_dir());
        (rows.iter().map(to_row).collect(), problems)
    }

    pub(super) fn install(
        config: &pnxr_config::PluginSettings,
        paths: &AppPaths,
        selector: &str,
    ) -> Result<String, String> {
        let (entries, _) = catalog::available(&paths.plugin_catalog_dir(), &specs(config), false);
        let entry = catalog::find(&entries, selector).map_err(|e| e.to_string())?;
        let mut lock = Lock::load(&paths.plugin_lock_file()).map_err(|e| e.to_string())?;
        let plugin = catalog::install(
            entry,
            &paths.plugins_dir(),
            &mut lock,
            catalog::InstallOptions::default(),
        )
        .map_err(|e| e.to_string())?;
        // The functions of other plugins it calls: proposed, not installed.
        let needs: Vec<String> =
            catalog::missing_providers(&entry.requires, &entries, &paths.plugins_dir())
                .iter()
                .map(|m| match m.providers.first() {
                    Some(provider) => format!("{} (install {provider})", m.required),
                    None => format!("{} (no plugin in the catalogue provides it)", m.required),
                })
                .collect();
        let needs = if needs.is_empty() {
            String::new()
        } else {
            format!(". It also calls {}", needs.join(", "))
        };
        Ok(format!(
            "Installed {} {}. It asks to {}; you are asked at its first use{needs}",
            plugin.name(),
            plugin.manifest.version,
            plugin.manifest.permissions.describe().join(", ")
        ))
    }

    pub(super) fn uninstall(paths: &AppPaths, name: &str) -> Result<(), String> {
        let dir: PathBuf = paths.plugins_dir().join(name);
        std::fs::remove_dir_all(&dir).map_err(|e| format!("{name}: {e}"))?;
        Grants::load(&paths.plugin_grants_file())
            .and_then(|mut g| g.revoke(name))
            .map_err(|e| e.to_string())?;
        Lock::load(&paths.plugin_lock_file())
            .and_then(|mut l| l.forget(name))
            .map_err(|e| e.to_string())
    }

    /// How many plugins the repository lists (it must have some).
    pub(super) fn check(paths: &AppPaths, repository: &PluginRepository) -> Result<usize, String> {
        let spec =
            catalog::RepositorySpec::new(repository.url.clone(), repository.reference.clone());
        let (entries, problems) =
            catalog::refresh(&paths.plugin_catalog_dir(), &spec).map_err(|e| e.to_string())?;
        if entries.is_empty() {
            return Err(format!(
                "{} has no catalog/ or plugins/ folder with plugins{}",
                spec.url,
                problems.first().map(|p| format!(" ({p})")).unwrap_or_default()
            ));
        }
        Ok(entries.len())
    }

    pub(super) fn parse(text: &str) -> Option<PluginRepository> {
        catalog::RepositorySpec::parse(text)
            .map(|s| PluginRepository { url: s.url, reference: s.reference })
    }
}

#[cfg(not(feature = "scripting"))]
mod live {
    use pnxr_config::AppPaths;

    use super::*;

    const OFF: &str = "Plugins are not part of this build";

    pub(super) fn load(
        _: &pnxr_config::PluginSettings,
        _: &AppPaths,
        _: bool,
    ) -> (Vec<StoreRow>, Vec<String>) {
        (Vec::new(), vec![OFF.into()])
    }
    pub(super) fn install(
        _: &pnxr_config::PluginSettings,
        _: &AppPaths,
        _: &str,
    ) -> Result<String, String> {
        Err(OFF.into())
    }
    pub(super) fn uninstall(_: &AppPaths, _: &str) -> Result<(), String> {
        Err(OFF.into())
    }
    pub(super) fn check(_: &AppPaths, _: &PluginRepository) -> Result<usize, String> {
        Err(OFF.into())
    }
    pub(super) fn parse(_: &str) -> Option<PluginRepository> {
        None
    }
}

impl App {
    /// Opens the plugin dialog, which says it is loading, and loads the list
    /// (from the cache unless `refresh`) in the background.
    pub(super) fn open_plugin_store(&mut self, refresh: bool) {
        let loading = vec!["Loading the plugin list…".to_owned()];
        self.overlay = Some(Overlay::Choose(message_dialog(loading)));
        let config = self.context.config.plugins.clone();
        let paths = self.context.paths.clone();
        self.spawn_task(async move {
            let (rows, problems) =
                tokio::task::spawn_blocking(move || live::load(&config, &paths, refresh))
                    .await
                    .unwrap_or_else(|e| (Vec::new(), vec![e.to_string()]));
            AppEvent::PluginStore { rows, problems }
        });
    }

    /// The list arrived; it is dropped when the user has left the window.
    pub(super) fn show_plugin_store(&mut self, rows: Vec<StoreRow>, problems: Vec<String>) {
        if !self.plugin_dialog_open() {
            return;
        }
        self.plugin_store = PluginStoreState { rows, problems };
        self.overlay = Some(Overlay::Choose(self.store_dialog("", None, 0)));
    }

    fn plugin_dialog_open(&self) -> bool {
        matches!(&self.overlay, Some(Overlay::Choose(d))
            if matches!(d.purpose, ChoosePurpose::PluginStore(_)))
    }

    /// The dialog for what is in `plugin_store`, filtered by `query`, the
    /// cursor on the plugin `keep` (else on row `cursor`).
    fn store_dialog(&self, query: &str, keep: Option<&str>, cursor: usize) -> ChooseDialog {
        let state = &self.plugin_store;
        let table: Vec<ManagerRow> = state
            .rows
            .iter()
            .map(|r| ManagerRow {
                name: r.name.clone(),
                detail: format!("{} {}", r.origin, r.description),
                fixed: false,
            })
            .collect();
        let shown = manager::filter(&table, query);
        let rows: Vec<&StoreRow> = shown.iter().map(|&i| &state.rows[i]).collect();
        let (mut items, marks) = store_lines(&rows);
        if items.is_empty() {
            if state.rows.is_empty() && state.problems.is_empty() {
                items.push("No plugin found".to_owned());
            } else if !state.rows.is_empty() {
                items.push("No plugin matches".to_owned());
            }
            for problem in &state.problems {
                items.extend(message_rows(&format!("! {problem}")));
            }
            if state.rows.is_empty() {
                items.extend(message_rows("F7 shows the repositories, F5 tries again"));
            }
        }
        let cursor = keep
            .and_then(|name| rows.iter().position(|r| r.name == name))
            .unwrap_or(cursor)
            .min(rows.len().saturating_sub(1));
        let footer = store_footer(rows.get(cursor).copied(), query);
        let mut dialog = ChooseDialog::new(
            "Plugins",
            items,
            ChoosePurpose::PluginStore(rows.iter().map(|r| (*r).clone()).collect()),
        );
        dialog.footer = footer;
        dialog.cursor = cursor;
        dialog.query = Some(query.to_owned());
        if !rows.is_empty() {
            dialog.marks = marks;
        }
        dialog
    }

    /// Draws the dialog again from `plugin_store`, when it is the open one.
    fn refresh_plugin_dialog(&mut self, keep: &str) {
        let query = match &self.overlay {
            Some(Overlay::Choose(d)) if matches!(d.purpose, ChoosePurpose::PluginStore(_)) => {
                d.query.clone().unwrap_or_default()
            }
            _ => return,
        };
        self.overlay = Some(Overlay::Choose(self.store_dialog(&query, Some(keep), 0)));
    }

    fn store_row_mut(&mut self, name: &str) -> Option<&mut StoreRow> {
        self.plugin_store.rows.iter_mut().find(|r| r.name == name)
    }

    /// Enter on a row: installs or updates it, in the row, without closing
    /// the dialog.
    fn plugin_install(&mut self, row: &StoreRow) {
        let Some(verb) = row.enter() else { return };
        let (name, selector) = (row.name.clone(), row.selector.clone());
        if let Some(r) = self.store_row_mut(&name) {
            r.busy = Some(if verb == "update" { "updating…" } else { "installing…" }.into());
        }
        let config = self.context.config.plugins.clone();
        let paths = self.context.paths.clone();
        self.spawn_task(async move {
            let result =
                tokio::task::spawn_blocking(move || live::install(&config, &paths, &selector))
                    .await
                    .unwrap_or_else(|e| Err(e.to_string()));
            AppEvent::PluginInstalled { name, result }
        });
    }

    /// An install or update ended: the row shows the new state, or why not.
    pub(super) fn plugin_installed(&mut self, name: String, result: Result<String, String>) {
        match result {
            Ok(message) => {
                // A new copy of the plugin may compute its columns differently.
                crate::columns::cache()
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .clear_plugin(&name);
                if let Some(r) = self.store_row_mut(&name) {
                    r.installed = Some(r.version.clone());
                    r.update = false;
                    r.busy = None;
                }
                self.set_status(message);
            }
            Err(error) => {
                if let Some(r) = self.store_row_mut(&name) {
                    r.busy = Some(format!("failed: {error}"));
                }
                self.set_error(format!("{name}: {error}"));
            }
        }
        self.refresh_plugin_dialog(&name);
    }

    /// An uninstall ended.
    pub(super) fn plugin_uninstalled(&mut self, name: String, result: Result<(), String>) {
        match result {
            Ok(()) => {
                if let Some(r) = self.store_row_mut(&name) {
                    r.installed = None;
                    r.update = false;
                    r.busy = None;
                }
                self.apply_key_overrides();
                self.set_status(format!("Uninstalled {name}"));
            }
            Err(error) => {
                if let Some(r) = self.store_row_mut(&name) {
                    r.busy = Some(format!("failed: {error}"));
                }
                self.set_error(error);
            }
        }
        self.refresh_plugin_dialog(&name);
    }

    /// F3: what the plugin is and what it asks for.
    fn plugin_details(&mut self, row: &StoreRow) -> MessageDialog {
        let mut lines = vec![
            format!("{} {}", row.name, row.version),
            row.description.clone(),
            String::new(),
            format!("From: {}", row.origin),
        ];
        if let Some(version) = &row.installed {
            lines.push(format!("Installed: {version}"));
        }
        lines.push(String::new());
        if row.commands.is_empty() && row.permissions.is_empty() {
            lines.push(
                "The catalogue has no list of its commands and permissions yet: F5 reads it again."
                    .into(),
            );
        } else {
            lines.push("Commands:".into());
            lines.extend(row.commands.iter().map(|c| format!("  {c}")));
            lines.push(String::new());
            lines.push("It asks to:".into());
            lines.extend(row.permissions.iter().map(|p| format!("  {p}")));
            lines.push("You are asked again at its first use.".into());
        }
        let mut dialog = MessageDialog::new(&format!("Plugin {}", row.name), lines);
        dialog.back_stash = true;
        dialog
    }

    /// Keys of the plugin list and the repository list; `None` when the key
    /// is not theirs.
    pub(super) fn plugin_store_key(
        &mut self,
        dialog: &mut ChooseDialog,
        press: &KeyPress,
    ) -> Option<bool> {
        let key = press.plain();
        match &dialog.purpose {
            ChoosePurpose::PluginStore(rows) => {
                let rows = rows.clone();
                let row = rows.get(dialog.cursor).cloned();
                let mut query = dialog.query.clone().unwrap_or_default();
                match (key, press.text) {
                    (Some(Key::Enter), _) => {
                        if let Some(row) = row {
                            self.plugin_install(&row);
                            // The row says what is going on.
                            *dialog = self.store_dialog(&query, Some(&row.name), 0);
                        }
                        return Some(true);
                    }
                    (Some(Key::F(5)), _) => {
                        self.open_plugin_store(true);
                        return Some(false);
                    }
                    (Some(Key::F(7)), _) => {
                        self.open_plugin_repos();
                        return Some(false);
                    }
                    (Some(Key::F(3)), _) => {
                        let Some(row) = row else { return Some(true) };
                        let details = self.plugin_details(&row);
                        self.stash = Some(Overlay::Choose(dialog.clone()));
                        self.overlay = Some(Overlay::Message(details));
                        return Some(false);
                    }
                    (Some(Key::Delete), _) => {
                        if let Some(row) = row.filter(StoreRow::can_uninstall) {
                            self.stash = Some(Overlay::Choose(dialog.clone()));
                            self.overlay = Some(Overlay::Confirm(ConfirmDialog {
                                title: "Uninstall plugin".into(),
                                lines: vec![
                                    format!("Uninstall {}?", row.name),
                                    "Its permissions are forgotten.".into(),
                                ],
                                purpose: ConfirmPurpose::UninstallPlugin(row.name),
                            }));
                            return Some(false);
                        }
                        return Some(true);
                    }
                    (Some(movement @ (Key::Up | Key::Down | Key::PageUp | Key::PageDown)), _) => {
                        let page = self.page.max(1) as isize;
                        dialog.move_cursor(match movement {
                            Key::Up => -1,
                            Key::Down => 1,
                            Key::PageUp => -page,
                            _ => page,
                        });
                        // The key row follows the row under the cursor.
                        *dialog = self.store_dialog(&query, None, dialog.cursor);
                        return Some(true);
                    }
                    (Some(Key::Home), _) => {
                        *dialog = self.store_dialog(&query, None, 0);
                        return Some(true);
                    }
                    (Some(Key::End), _) => {
                        *dialog = self.store_dialog(&query, None, usize::MAX);
                        return Some(true);
                    }
                    (Some(Key::Backspace), _) => {
                        query.pop();
                    }
                    (_, Some(c)) if !press.chord.ctrl && !press.chord.alt && !c.is_control() => {
                        query.push(c);
                    }
                    _ => return None,
                }
                *dialog = self.store_dialog(&query, None, 0);
                Some(true)
            }
            ChoosePurpose::PluginRepos(rows) => match key {
                Some(Key::F(7) | Key::Insert) => {
                    self.ask(
                        "Add plugin repository",
                        "Git address (github:owner/repo, a URL; #branch-or-tag at the end):",
                        "",
                        InputPurpose::AddPluginRepo,
                    );
                    Some(false)
                }
                Some(Key::F(4)) if rows.get(dialog.cursor).is_some_and(|r| r.official) => {
                    self.ask(
                        "Address of the official catalogue",
                        "Git address (github:owner/repo, a URL; #branch-or-tag at the end); \
                         empty brings back the built-in one:",
                        &self.context.config.plugins.catalog_url.clone(),
                        InputPurpose::OfficialCatalogUrl,
                    );
                    Some(false)
                }
                Some(Key::Delete) => {
                    match rows.get(dialog.cursor).cloned() {
                        Some(row) if row.official => {
                            self.set_error(
                                "The official repository cannot be removed (Enter switches it off)",
                            );
                        }
                        Some(row) => {
                            self.context.config.plugins.remove(&row.label);
                            self.save_settings();
                            self.refresh_plugin_repos(dialog);
                        }
                        None => {}
                    }
                    Some(true)
                }
                _ => None,
            },
            _ => None,
        }
    }

    /// Enter on a repository: the official one is switched on or off.
    pub(super) fn plugin_repo_chosen(&mut self, rows: &[RepoRow], cursor: usize) {
        if rows.get(cursor).is_some_and(|r| r.official) {
            let on = !self.context.config.plugins.official;
            self.context.config.plugins.official = on;
            self.save_settings();
            self.set_status(if on {
                "The official repository is on"
            } else {
                "The official repository is off"
            });
        }
        self.open_plugin_repos();
    }

    fn repo_lines(&self) -> (Vec<String>, Vec<RepoRow>) {
        let settings = &self.context.config.plugins;
        let address = match settings.catalog_url.trim() {
            "" => "(built in)".to_owned(),
            url => url.to_owned(),
        };
        let mut items = vec![format!(
            "Official {} {address}",
            if settings.official { "[on]" } else { "[off]" },
        )];
        let mut rows = vec![RepoRow { label: "official".into(), official: true }];
        for repository in &settings.repositories {
            items.push(repository.label());
            rows.push(RepoRow { label: repository.label(), official: false });
        }
        (items, rows)
    }

    fn refresh_plugin_repos(&mut self, dialog: &mut ChooseDialog) {
        let (items, rows) = self.repo_lines();
        dialog.items = items;
        dialog.purpose = ChoosePurpose::PluginRepos(rows);
        dialog.move_cursor(0);
    }

    /// The list of plugin repositories.
    pub(super) fn open_plugin_repos(&mut self) {
        let (items, rows) = self.repo_lines();
        let mut dialog =
            ChooseDialog::new("Plugin repositories", items, ChoosePurpose::PluginRepos(rows));
        dialog.footer = crate::hints::manager(
            "switch the official one",
            &["F4: official address", "F7: add", "Delete: remove"],
        );
        self.overlay = Some(Overlay::Choose(dialog));
    }

    /// The typed address of the official catalogue: empty brings back the
    /// built-in one.
    pub(super) fn official_catalog_typed(&mut self, text: &str) {
        let text = text.trim();
        if !text.is_empty() && live::parse(text).is_none() {
            self.set_error(format!("{text:?} is not a Git repository address"));
            return;
        }
        self.context.config.plugins.catalog_url = text.to_owned();
        self.save_settings();
        self.set_status(if text.is_empty() {
            "The official catalogue is the built-in one".to_owned()
        } else {
            format!("The official catalogue is read from {text}")
        });
        self.open_plugin_repos();
    }

    /// The typed address of a repository to add: ask first.
    pub(super) fn plugin_repo_typed(&mut self, text: &str) {
        match live::parse(text.trim()) {
            Some(repository) => {
                self.overlay = Some(Overlay::Confirm(ConfirmDialog {
                    title: "Add plugin repository".into(),
                    lines: vec![
                        format!("Add {}?", repository.label()),
                        "Its plugins run code on your files once you allow them.".into(),
                    ],
                    purpose: ConfirmPurpose::AddPluginRepo(repository),
                }));
            }
            None => self.set_error(format!("{text:?} is not a Git repository address")),
        }
    }

    /// The question about a new repository was answered yes: check that it
    /// has plugins, then add it.
    pub(super) fn add_plugin_repo(&mut self, repository: PluginRepository) {
        let paths = self.context.paths.clone();
        self.set_status(format!("Checking {}…", repository.url));
        self.spawn_task(async move {
            let again = repository.clone();
            let result = tokio::task::spawn_blocking(move || live::check(&paths, &again))
                .await
                .unwrap_or_else(|e| Err(e.to_string()));
            AppEvent::PluginRepoChecked { repository, result }
        });
    }

    /// The repository was checked.
    pub(super) fn plugin_repo_checked(
        &mut self,
        repository: PluginRepository,
        result: Result<usize, String>,
    ) {
        match result {
            Ok(count) => {
                let label = repository.label();
                if self.context.config.plugins.add(repository) && self.save_settings() {
                    self.set_status(format!("Added {label}: {count} plugins"));
                }
                self.open_plugin_repos();
            }
            Err(error) => self.set_error(format!("Not added: {error}")),
        }
    }

    /// The uninstall question was answered yes: the dialog is back with the
    /// row saying `uninstalling…`.
    pub(super) fn uninstall_plugin(&mut self, name: &str) {
        if let Some(r) = self.store_row_mut(name) {
            r.busy = Some("uninstalling…".into());
        }
        let query = match self.stash.take() {
            Some(Overlay::Choose(d)) => d.query.unwrap_or_default(),
            _ => String::new(),
        };
        self.overlay = Some(Overlay::Choose(self.store_dialog(&query, Some(name), 0)));
        let paths = self.context.paths.clone();
        let name = name.to_owned();
        self.spawn_task(async move {
            let again = name.clone();
            let result = tokio::task::spawn_blocking(move || live::uninstall(&paths, &again))
                .await
                .unwrap_or_else(|e| Err(e.to_string()));
            AppEvent::PluginUninstalled { name, result }
        });
    }

    /// The uninstall question was answered no: back to the list.
    pub(super) fn plugin_uninstall_declined(&mut self) {
        if let Some(back) = self.stash.take() {
            self.overlay = Some(back);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(installed: Option<&str>, update: bool, newer: bool) -> StoreRow {
        StoreRow {
            name: "tidy".into(),
            selector: "tidy@official".into(),
            origin: "Official".into(),
            version: "1.3.0".into(),
            installed: installed.map(str::to_owned),
            update,
            newer,
            newer_because: Vec::new(),
            description: String::new(),
            commands: Vec::new(),
            permissions: Vec::new(),
            busy: None,
        }
    }

    #[test]
    fn the_flag_has_no_version_unless_there_is_an_update() {
        assert_eq!(row(None, false, false).flag(), "");
        assert_eq!(row(Some("1.3.0"), false, false).flag(), "[installed]");
        assert_eq!(row(Some("1.0.0"), true, false).flag(), "[installed, update 1.3.0]");
        assert_eq!(row(None, false, true).flag(), "requires newer Pairnox");
    }

    #[test]
    fn the_actions_follow_the_row() {
        let free = row(None, false, false);
        assert_eq!((free.enter(), free.can_uninstall()), (Some("install"), false));
        let done = row(Some("1.3.0"), false, false);
        assert_eq!((done.enter(), done.can_uninstall()), (None, true));
        let old = row(Some("1.0.0"), true, false);
        assert_eq!((old.enter(), old.can_uninstall()), (Some("update"), true));
        let newer = row(None, false, true);
        assert_eq!((newer.enter(), newer.can_uninstall()), (None, false));
        let mut busy = row(Some("1.0.0"), true, false);
        busy.busy = Some("updating…".into());
        assert_eq!((busy.enter(), busy.can_uninstall()), (None, false));
        busy.busy = Some("failed: no network".into());
        assert_eq!((busy.enter(), busy.can_uninstall()), (Some("update"), true), "try again");
    }

    #[test]
    fn the_key_row_follows_the_focused_row() {
        let old = row(Some("1.0.0"), true, false);
        let footer = store_footer(Some(&old), "");
        assert!(footer.contains("Enter: update") && footer.contains("Delete: uninstall"));
        let free = row(None, false, false);
        let footer = store_footer(Some(&free), "");
        assert!(footer.contains("Enter: install") && !footer.contains("Delete"), "{footer}");
        let newer = row(None, false, true);
        let footer = store_footer(Some(&newer), "ti");
        assert!(!footer.contains("Enter:") && footer.starts_with("Filter: ti_"), "{footer}");
    }

    #[test]
    fn the_flag_is_coloured_from_where_it_starts() {
        let rows = [row(Some("1.3.0"), false, false), row(None, false, false)];
        let refs: Vec<&StoreRow> = rows.iter().collect();
        let (lines, marks) = store_lines(&refs);
        let mark = marks[0].unwrap();
        assert_eq!(&lines[0][mark.from..], "[installed]");
        assert_eq!(mark.accent, Accent::Info);
        assert!(marks[1].is_none());
    }
}
