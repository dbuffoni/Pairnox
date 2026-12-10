//! Plugins: a folder with a `plugin.json` manifest and a script whose
//! commands appear in the front ends.
//!
//! ```json
//! {
//!   "name": "tidy",
//!   "version": "1.0.0",
//!   "description": "Moves old downloads away",
//!   "main": "main.rhai",
//!   "commands": [{ "id": "tidy", "title": "Tidy this folder", "category": "Files" }],
//!   "permissions": { "read": ["$SELECTION"], "write": ["$PANEL"] },
//!   "limits": { "memory": 256, "timeout": 60 }
//! }
//! ```
//!
//! A plugin may only touch what its manifest asks for, and only once the
//! user granted it ([`Grants`]). Locations in the manifest are absolute
//! paths, URIs or placeholders filled in when a command starts: `$PANEL`
//! and `$OTHER` (the panels' folders), `$SELECTION` (each selected entry)
//! and `$HOME`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use pnxr_vfs::VfsPath;
use serde::{Deserialize, Serialize};

use crate::{Permissions, ScriptError};

/// The manifest's file name in a plugin folder.
pub const MANIFEST: &str = "plugin.json";

/// Limits a plugin gets when its manifest names none.
pub const DEFAULT_MEMORY_MIB: usize = 256;
/// See [`DEFAULT_MEMORY_MIB`].
pub const DEFAULT_TIMEOUT_SECONDS: u64 = 300;

/// Why a plugin cannot be loaded or run.
#[derive(Debug, thiserror::Error)]
pub enum PluginError {
    /// The folder has no readable, valid manifest.
    #[error("{path}: {message}")]
    Manifest {
        /// The manifest file.
        path: PathBuf,
        /// What is wrong with it.
        message: String,
    },
    /// No plugin or command by that name.
    #[error("{0}")]
    NotFound(String),
    /// The user has not granted the permissions the plugin asks for.
    #[error("plugin {0} needs your permission first")]
    NotGranted(String),
    /// A location in the manifest cannot be used.
    #[error("plugin {plugin}: {message}")]
    Location {
        /// The plugin's name.
        plugin: String,
        /// What is wrong.
        message: String,
    },
    /// The script failed.
    #[error("plugin {plugin}: {error}")]
    Script {
        /// The plugin's name.
        plugin: String,
        /// The script's error.
        error: ScriptError,
    },
    /// A plugin could not be fetched from, or updated from, its Git source.
    #[error("{0}")]
    Source(String),
    /// The grants file cannot be read or written.
    #[error("{path}: {message}")]
    Grants {
        /// The grants file.
        path: PathBuf,
        /// What went wrong.
        message: String,
    },
}

/// The version of this program (the one `min_pnxr` is compared with).
pub const PNXR_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Whether version `wanted` (`0.8.10`, with or without a leading `v`) is
/// newer than `have`. Numbers are compared one by one; a text that is not
/// a version is never newer.
pub fn version_newer(wanted: &str, have: &str) -> bool {
    let parts = |text: &str| -> Option<Vec<u64>> {
        text.trim()
            .trim_start_matches('v')
            .split(['-', '+'])
            .next()?
            .split('.')
            .map(|n| n.parse().ok())
            .collect()
    };
    match (parts(wanted), parts(have)) {
        (Some(mut a), Some(mut b)) => {
            let len = a.len().max(b.len());
            a.resize(len, 0);
            b.resize(len, 0);
            a > b
        }
        _ => false,
    }
}

/// The contents of `plugin.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// Lowercase letters, digits and dashes; unique among installed plugins.
    pub name: String,
    /// The plugin's own version.
    pub version: String,
    /// One line shown to the user.
    #[serde(default)]
    pub description: String,
    /// Who wrote it (shown in the catalogue).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    /// Where to read about it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub homepage: Option<String>,
    /// Its licence, as an SPDX name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
    /// The oldest `pnxr` version it works with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_pnxr: Option<String>,
    /// The scripting API version it is written for (default 1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api: Option<u32>,
    /// The script, relative to the plugin folder.
    #[serde(default = "default_main")]
    pub main: String,
    /// The SHA-256 (64 hexadecimal digits) of a compiled `main` (`.wasm`);
    /// obligatory for it, and checked before every run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    /// What starts a command of the plugin by itself (needs the `events`
    /// permission).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub events: Vec<EventSpec>,
    /// The commands the plugin adds.
    #[serde(default)]
    pub commands: Vec<CommandSpec>,
    /// Panel columns the plugin fills (EXIF date, page count...).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub columns: Vec<ColumnSpec>,
    /// Viewers the plugin adds for kinds of files.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub previewers: Vec<PreviewerSpec>,
    /// Functions the plugin provides to scripts and other plugins
    /// (`call_api("namespace.name", [..])`). The function runs as the
    /// command `api:namespace.name`; it reads `context.api.args` and
    /// answers with `reply(value)`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub apis: Vec<pnxr_api::Provided>,
    /// What the plugin may touch.
    #[serde(default)]
    pub permissions: Requested,
    /// Memory and time limits.
    #[serde(default)]
    pub limits: Limits,
}

fn default_main() -> String {
    "main.rhai".into()
}

/// The events a plugin can react to.
pub const EVENTS: [&str; 1] = ["folder-changed"];
/// The shortest wait after a change before the handler starts, in milliseconds.
pub const MIN_DEBOUNCE_MS: u64 = 200;

/// A handler: a command that starts when something happens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EventSpec {
    /// What happens: `folder-changed` (a folder shown in a panel changed).
    pub on: String,
    /// The command to run (an `id` of `commands`). `context.event` tells why.
    pub command: String,
    /// Wait for changes to stop this many milliseconds before running
    /// (default 1500).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub debounce: Option<u64>,
    /// At most this many runs in a minute (default 6, at most 60).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub per_minute: Option<u32>,
}

impl EventSpec {
    /// The wait, in milliseconds.
    pub fn debounce_ms(&self) -> u64 {
        self.debounce.unwrap_or(1500).max(MIN_DEBOUNCE_MS)
    }

    /// The runs allowed in a minute.
    pub fn runs_per_minute(&self) -> u32 {
        self.per_minute.unwrap_or(6).clamp(1, 60)
    }
}

/// A command of a plugin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommandSpec {
    /// Passed to the script as `pnxr.context.command`.
    pub id: String,
    /// Shown in the command list as `CATEGORY/TITLE`.
    pub title: String,
    /// The command list category: a built-in one (`Files`, `Select`,
    /// `Navigate`, `View`, `Tools`, `Pairnox`); missing or another
    /// name puts the command under `Plugins`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    /// A name of 1 to 8 characters for a function-key button (shown on the
    /// bottom bar and in the command list). Missing: the title's first word.
    /// `label` is another name for the same field. The user's own name for
    /// the button (`[labels]` in the settings) wins.
    #[serde(default, alias = "label", skip_serializing_if = "Option::is_none")]
    pub short: Option<String>,
    /// A default standard shortcut, such as `Ctrl+Alt+D` (a function key
    /// goes in `fkey`). Missing: none. The user's `[keys]` win, and a chord
    /// that a built-in command or another plugin already has is not taken.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shortcut: Option<String>,
    /// A default function key: `F1` to `F10`, with `Shift+` or `Ctrl+`.
    /// Missing: none. The user's `[fkeys]` win, and the same conflict rule
    /// as for `shortcut` applies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fkey: Option<String>,
}

/// The longest short name of a command.
pub const SHORT_MAX: usize = 8;

impl CommandSpec {
    /// The short name: the declared one, or the first word of the title cut
    /// at [`SHORT_MAX`] characters.
    pub fn short_name(&self) -> String {
        match &self.short {
            Some(short) => short.clone(),
            None => self
                .title
                .split_whitespace()
                .next()
                .unwrap_or("")
                .trim_end_matches('…')
                .chars()
                .take(SHORT_MAX)
                .collect(),
        }
    }
}

impl Plugin {
    /// Warnings about the manifest that do not stop it from loading: the
    /// commands that have no short name yet.
    pub fn warnings(&self) -> Vec<String> {
        self.manifest
            .commands
            .iter()
            .filter(|c| c.short.is_none())
            .map(|c| {
                format!(
                    "command {:?} of {} has no \"short\" name (used on the bottom bar); \
                     {:?} is derived from its title",
                    c.id,
                    self.manifest.name,
                    c.short_name()
                )
            })
            .collect()
    }
}

impl Manifest {
    /// The id the settings use for the command `command` of this plugin.
    pub fn command_key(&self, command: &str) -> String {
        format!("plugin.{}.{command}", self.name)
    }
}

/// A panel column a plugin fills.
///
/// The plugin's script runs as the command `column:ID` with
/// `pnxr.context.selection` holding the files of the folder that match
/// `match` (at most [`COLUMN_FILES`] at a time) and prints one line per
/// file, in that order: the text of the column (empty for none).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ColumnSpec {
    /// Passed to the script as `column:ID`; unique among the columns.
    pub id: String,
    /// The column heading.
    pub title: String,
    /// File name masks the column is for (`*.jpg`); `*` for every file.
    #[serde(rename = "match")]
    pub patterns: Vec<String>,
    /// Width in characters (default 12).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u16>,
    /// Commands of the plugin that switch the column on. Without any, the
    /// column is always there; with some, it appears in the folder where one
    /// of them just ran, and goes away with Esc or when the folder is left.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub on_demand: Vec<String>,
}

/// A viewer a plugin adds for some kinds of files.
///
/// The plugin's script runs as the command `preview:ID` with the file in
/// `pnxr.context.selection` and prints Markdown, which the viewer and the
/// quick view show instead of the bytes of the file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreviewerSpec {
    /// Passed to the script as `preview:ID`; unique among the previewers.
    pub id: String,
    /// What the viewer is called.
    pub title: String,
    /// File name masks the previewer is for (`*.csv`).
    #[serde(rename = "match")]
    pub patterns: Vec<String>,
}

/// How many files one run of a column gets.
pub const COLUMN_FILES: usize = 300;

/// Whether `name` fits one of `patterns` (`*.jpg`, `README*`, `*`), ignoring
/// case. Only `*` and `?` are wildcards.
pub fn name_matches(patterns: &[String], name: &str) -> bool {
    fn fits(pattern: &[char], name: &[char]) -> bool {
        match pattern.split_first() {
            None => name.is_empty(),
            Some(('*', rest)) => (0..=name.len()).any(|skip| fits(rest, &name[skip..])),
            Some(('?', rest)) => !name.is_empty() && fits(rest, &name[1..]),
            Some((c, rest)) => name.first() == Some(c) && fits(rest, &name[1..]),
        }
    }
    let name: Vec<char> = name.to_lowercase().chars().collect();
    patterns.iter().any(|p| fits(&p.to_lowercase().chars().collect::<Vec<_>>(), &name))
}

/// Permissions a manifest asks for. Network and process access do not
/// exist yet: a manifest asking for them is refused rather than ignored.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Requested {
    /// Locations to read.
    #[serde(default)]
    pub read: Vec<String>,
    /// Locations to read and write.
    #[serde(default)]
    pub write: Vec<String>,
    /// Everything the user can reach.
    #[serde(default)]
    pub all: bool,
    /// Programs the plugin may start from the PATH, by bare name
    /// (`pnxr.run`); never through a shell.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub run: Vec<String>,
    /// Hosts the plugin may fetch from (`fetch`): names, or `*.domain`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub network: Vec<String>,
    /// The plugin reacts to events (`events` of the manifest).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub events: bool,
    /// Functions of other plugins it may call: `namespace.name`, or
    /// `namespace.*`. The provider answers with its own permissions, narrowed
    /// to what this plugin may touch too.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub apis: Vec<String>,
}

impl Requested {
    /// The request in words, one line per grant, for confirmation dialogs.
    pub fn describe(&self) -> Vec<String> {
        let mut lines = self.describe_files();
        if !self.run.is_empty() {
            lines.push(format!("may run: {}", self.run.join(", ")));
        }
        if !self.network.is_empty() {
            lines.push(format!("may reach the internet at: {}", self.network.join(", ")));
        }
        if self.events {
            lines.push("starts by itself when the folders you look at change".into());
        }
        if !self.apis.is_empty() {
            lines.push(format!("may call functions of other plugins: {}", self.apis.join(", ")));
        }
        lines
    }

    fn describe_files(&self) -> Vec<String> {
        if self.all {
            return vec!["read and change every file you can".into()];
        }
        let words = |location: &str| match location {
            "$PANEL" => "the folder in the active panel".to_owned(),
            "$OTHER" => "the folder in the other panel".to_owned(),
            "$SELECTION" => "the selected files and folders".to_owned(),
            "$HOME" => "your home folder".to_owned(),
            other => other.to_owned(),
        };
        let mut lines: Vec<String> =
            self.read.iter().map(|l| format!("read {}", words(l))).collect();
        lines.extend(self.write.iter().map(|l| format!("read and change {}", words(l))));
        if lines.is_empty()
            && self.run.is_empty()
            && self.network.is_empty()
            && !self.events
            && self.apis.is_empty()
        {
            lines.push("no access to files".into());
        }
        lines
    }
}

/// A plugin's limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Limits {
    /// Heap limit in MiB.
    #[serde(default = "default_memory")]
    pub memory: usize,
    /// Seconds a command may run.
    #[serde(default = "default_timeout")]
    pub timeout: u64,
}

fn default_memory() -> usize {
    DEFAULT_MEMORY_MIB
}

fn default_timeout() -> u64 {
    DEFAULT_TIMEOUT_SECONDS
}

impl Default for Limits {
    fn default() -> Self {
        Limits { memory: DEFAULT_MEMORY_MIB, timeout: DEFAULT_TIMEOUT_SECONDS }
    }
}

/// An installed plugin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plugin {
    /// Its folder.
    pub dir: PathBuf,
    /// Its manifest.
    pub manifest: Manifest,
}

impl Plugin {
    /// Loads and checks the plugin in `dir`.
    pub fn load(dir: &Path) -> Result<Self, PluginError> {
        let path = dir.join(MANIFEST);
        let invalid = |message: String| PluginError::Manifest { path: path.clone(), message };
        let text = fs::read_to_string(&path).map_err(|e| invalid(e.to_string()))?;
        let manifest: Manifest = serde_json::from_str(&text).map_err(|e| invalid(e.to_string()))?;
        validate(&manifest).map_err(invalid)?;
        Ok(Plugin { dir: dir.to_path_buf(), manifest })
    }

    /// Checks the plugin against the API spec (`api/pnxr-api.toml`): the
    /// manifest's `api` and `main`, and every `pnxr.*()` call of the main
    /// file (it exists, it is in the declared version, the plugin asked for
    /// the permission it needs). One line per problem; empty when it passes.
    pub fn check_api(&self) -> Result<Vec<String>, PluginError> {
        let manifest = &self.manifest;
        let mut problems = Vec::new();
        let api = manifest.api.unwrap_or(crate::API_VERSION);
        // A plugin for a later API is checked against the API this program has.
        let spec = pnxr_api::spec_for(api).unwrap_or_else(|| pnxr_api::spec().clone());
        let spec = &spec;
        if let Err(message) = pnxr_api::check_manifest(spec, manifest.api, &manifest.main) {
            problems.push(message);
        }
        let path = self.dir.join(&manifest.main);
        let unreadable = |e: std::io::Error| PluginError::Manifest {
            path: path.clone(),
            message: e.to_string(),
        };
        let wanted = &manifest.permissions;
        let asked = pnxr_api::Asked {
            read: !wanted.read.is_empty(),
            write: !wanted.write.is_empty(),
            run: !wanted.run.is_empty(),
            network: !wanted.network.is_empty(),
            all: wanted.all,
            apis: !wanted.apis.is_empty(),
        };
        problems.extend(pnxr_api::check_provided(spec, manifest.api, &manifest.apis));
        if path.extension().is_some_and(|e| e == "wasm") {
            if let Err(error) = self.verify() {
                problems.push(error.to_string());
            }
            let bytes = fs::read(&path).map_err(unreadable)?;
            match pnxr_wasm::validate(&bytes) {
                Ok(info) => {
                    if info.abi != crate::API_VERSION {
                        problems.push(format!(
                            "the module was built for API {}, this program is API {}",
                            info.abi,
                            crate::API_VERSION
                        ));
                    }
                    problems.extend(pnxr_api::check_ops(spec, manifest.api, asked, info.ops));
                    problems.extend(self.needs_newer()?);
                }
                Err(message) => problems.push(message),
            }
        } else {
            let source = fs::read_to_string(&path).map_err(unreadable)?;
            problems.extend(pnxr_api::check_source_rhai(spec, manifest.api, asked, &source));
            problems.extend(pnxr_api::check_api_calls(
                spec,
                manifest.api,
                &wanted.apis,
                &pnxr_api::api_calls_in_rhai(&source),
            ));
        }
        Ok(problems)
    }

    /// The operations a compiled plugin uses (the `pnxr-op/NAME` markers of
    /// its module), sorted, without repeats. Empty for a script.
    pub fn used_operations(&self) -> Vec<String> {
        if !self.manifest.main.ends_with(".wasm") {
            return Vec::new();
        }
        let Ok(bytes) = fs::read(self.dir.join(&self.manifest.main)) else { return Vec::new() };
        let mut ops = pnxr_wasm::used_ops(&bytes);
        ops.sort();
        ops.dedup();
        ops
    }

    /// Why this Pairnox is too old for the plugin, one line each; empty when it
    /// can run. The `api` number is not a gate: a compiled plugin
    /// runs when every operation it uses (the `pnxr-op/NAME` markers of its
    /// module) is here and unchanged, and `min_pnxr`, when given, is not
    /// newer than this program. Scripts (Rhai) call functions by name at run
    /// time; only `min_pnxr` applies to them.
    pub fn needs_newer(&self) -> Result<Vec<String>, PluginError> {
        let mut reasons = Vec::new();
        if let Some(wanted) = &self.manifest.min_pnxr
            && version_newer(wanted, PNXR_VERSION)
        {
            reasons.push(format!("it needs Pairnox {wanted} or later (this is {PNXR_VERSION})"));
        }
        if self.manifest.main.ends_with(".wasm") {
            let path = self.dir.join(&self.manifest.main);
            let bytes = fs::read(&path).map_err(|e| PluginError::Manifest {
                path: path.clone(),
                message: e.to_string(),
            })?;
            // A module that cannot be read is reported by `check_api`.
            if let Ok(info) = pnxr_wasm::validate(&bytes) {
                reasons.extend(
                    pnxr_api::unavailable_ops(self.manifest.api, info.ops)
                        .into_iter()
                        .map(|why| format!("it uses {why}")),
                );
            }
        }
        Ok(reasons)
    }

    /// For a compiled plugin: whether its main file is the one the manifest
    /// names by `sha256`. Always fine for a script.
    pub fn verify(&self) -> Result<(), PluginError> {
        let Some(expected) = &self.manifest.sha256 else { return Ok(()) };
        let path = self.dir.join(&self.manifest.main);
        let actual = pnxr_hash::hash_local_file(&path, pnxr_vfs::HashAlgorithm::Sha256)
            .map_err(|e| PluginError::Manifest { path: path.clone(), message: e.to_string() })?;
        if actual.eq_ignore_ascii_case(expected) {
            Ok(())
        } else {
            Err(PluginError::Manifest {
                path,
                message: format!(
                    "the file does not match \"sha256\" of plugin.json (expected {expected}, found {actual}); \
                     it was changed or built again: run `pnxr plugin build`, or install the plugin again"
                ),
            })
        }
    }

    /// The plugin's name.
    pub fn name(&self) -> &str {
        &self.manifest.name
    }

    /// The command `id`, if the plugin has it.
    pub fn command(&self, id: &str) -> Option<&CommandSpec> {
        self.manifest.commands.iter().find(|command| command.id == id)
    }

    /// The column `id`, if the plugin has it.
    pub fn column(&self, id: &str) -> Option<&ColumnSpec> {
        self.manifest.columns.iter().find(|column| column.id == id)
    }

    /// The function `namespace.name`, if the plugin provides it.
    pub fn provided(&self, name: &str) -> Option<&pnxr_api::Provided> {
        self.manifest.apis.iter().find(|api| api.name == name)
    }

    /// The previewer `id`, if the plugin has it.
    pub fn previewer(&self, id: &str) -> Option<&PreviewerSpec> {
        self.manifest.previewers.iter().find(|previewer| previewer.id == id)
    }

    /// Whether the plugin can run `command`: one of its commands, or
    /// `column:ID` / `preview:ID` of a column or previewer it declares.
    pub fn provides(&self, command: &str) -> bool {
        if let Some(id) = command.strip_prefix("column:") {
            return self.column(id).is_some();
        }
        if let Some(id) = command.strip_prefix("preview:") {
            return self.previewer(id).is_some();
        }
        if let Some(name) = command.strip_prefix("api:") {
            return self.provided(name).is_some();
        }
        self.command(command).is_some()
    }

    /// The permissions of one run: placeholders filled in from `context`.
    /// A placeholder with nothing to fill in (no selection, say) grants
    /// nothing.
    pub fn permissions(&self, context: &Context) -> Result<Permissions, PluginError> {
        let requested = &self.manifest.permissions;
        let mut permissions = if requested.all { Permissions::all() } else { Permissions::none() };
        for program in &requested.run {
            permissions.allow_run(program);
        }
        for host in &requested.network {
            permissions.allow_network(host);
        }
        if requested.events {
            permissions.allow_events();
        }
        for name in &requested.apis {
            permissions.allow_api(name);
        }
        if requested.all {
            return Ok(permissions);
        }
        for location in &requested.read {
            for path in self.expand(location, context)? {
                permissions.allow_read(path);
            }
        }
        for location in &requested.write {
            for path in self.expand(location, context)? {
                permissions.allow_write(path);
            }
        }
        Ok(permissions)
    }

    fn expand(&self, location: &str, context: &Context) -> Result<Vec<VfsPath>, PluginError> {
        let found = match location {
            "$PANEL" => context.panel.iter().cloned().collect(),
            "$OTHER" => context.other.iter().cloned().collect(),
            "$SELECTION" => context.selection.clone(),
            "$HOME" => context.home.iter().filter_map(|h| VfsPath::from_local(h).ok()).collect(),
            text => {
                let parsed = if text.contains("://") {
                    VfsPath::parse(text)
                } else if Path::new(text).is_absolute() {
                    VfsPath::from_local(text)
                } else {
                    return Err(PluginError::Location {
                        plugin: self.name().to_owned(),
                        message: format!("{text:?} is neither absolute nor a placeholder"),
                    });
                };
                vec![parsed.map_err(|e| PluginError::Location {
                    plugin: self.name().to_owned(),
                    message: e.to_string(),
                })?]
            }
        };
        Ok(found)
    }

    /// Runs `command` with `context`. The caller checks the grant first
    /// ([`Grants::is_granted`]); `output` receives what the plugin prints.
    pub async fn run(
        &self,
        command: &str,
        context: &Context,
        registry: std::sync::Arc<pnxr_vfs::ProviderRegistry>,
        output: crate::Output,
    ) -> Result<(), PluginError> {
        let failed = |error| PluginError::Script { plugin: self.name().to_owned(), error };
        if !self.provides(command) {
            return Err(PluginError::NotFound(format!(
                "plugin {} has no command {command:?}",
                self.name()
            )));
        }
        self.verify()?;
        let newer = self.needs_newer()?;
        if !newer.is_empty() {
            return Err(PluginError::Manifest {
                path: self.dir.join(MANIFEST),
                message: format!("requires a newer Pairnox: {}", newer.join("; ")),
            });
        }
        let main = self.dir.join(&self.manifest.main);
        let base = context
            .panel
            .as_ref()
            .filter(|panel| panel.scheme() == "file" && panel.container().is_none())
            .and_then(VfsPath::to_local_path)
            .or_else(|| context.home.clone())
            .unwrap_or_else(|| self.dir.clone());
        let limits = self.manifest.limits;
        let mut options =
            crate::ScriptOptions::new(registry, base, self.permissions(context)?, output);
        options.heap_limit = limits.memory.max(16) * 1024 * 1024;
        options.time_limit = Some(std::time::Duration::from_secs(limits.timeout.max(1)));
        options.ui = context.ui.clone();
        options.jobs = context.jobs.clone();
        options.store = context
            .data_dir
            .as_ref()
            .map(|dir| dir.join("plugin-data").join(format!("{}.json", self.name())));
        options.stop = context.stop.clone();
        if let Some(limit) = &context.limit {
            options.permissions = std::mem::take(&mut options.permissions).limited_by(limit);
        }
        if let Some(setup) = &context.apis {
            options.apis = Some(std::sync::Arc::new(crate::apis::PluginApis::new(
                setup.clone(),
                context,
                options.registry.clone(),
                options.output.clone(),
            )));
        }
        if let Some(reply) = &context.reply {
            options.reply = reply.clone();
        }
        options.invocation = Some({
            let mut invocation = crate::Invocation::new(
                command,
                context.panel.as_ref(),
                context.other.as_ref(),
                &context.selection,
            );
            invocation.results |= context.results;
            invocation.event = context.event.clone();
            invocation.api = context.api_call.clone();
            invocation
        });
        crate::run_main(&main, options).await.map_err(failed)
    }
}

/// Where a command starts: the front end fills this in.
#[derive(Clone, Default)]
pub struct Context {
    /// Shows the dialogs of the plugin; `None`: they fail as unsupported.
    pub ui: Option<std::sync::Arc<dyn crate::Ui>>,
    /// Runs the plugin's copies, moves and deletes as jobs of the queue.
    pub jobs: Option<std::sync::Arc<dyn crate::Jobs>>,
    /// For a handler: what started it (`context.event`).
    pub event: Option<serde_json::Value>,
    /// Where the program keeps its data: the plugin's store goes below it.
    pub data_dir: Option<std::path::PathBuf>,
    /// Set to stop the command.
    pub stop: pnxr_host::StopSignal,
    /// The active panel's folder.
    pub panel: Option<VfsPath>,
    /// The other panel's folder.
    pub other: Option<VfsPath>,
    /// The selected entries, or the one under the cursor.
    pub selection: Vec<VfsPath>,
    /// The user's home folder.
    pub home: Option<PathBuf>,
    /// The front end can show a list of results (`show_results`).
    pub results: bool,
    /// Where the other plugins are, so that a plugin may call their
    /// functions (`call_api`). `None`: it cannot.
    pub apis: Option<crate::apis::ApiSetup>,
    /// Set when the command is a function answering a call (`api:NAME`).
    pub api_call: Option<crate::ApiCall>,
    /// Where the answer of that function goes.
    pub reply: Option<crate::ReplySlot>,
    /// What the caller may touch: the function may touch only that too.
    pub limit: Option<Permissions>,
}

fn validate(manifest: &Manifest) -> Result<(), String> {
    let name_ok = !manifest.name.is_empty()
        && manifest.name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    match manifest.api {
        Some(0) => return Err("api must be 2 or more".into()),
        Some(1) => {
            return Err(
                "api 1 was the TypeScript API, removed in Pairnox 0.8.5: rewrite the plugin \
                        for API 2 (Rhai, or Rust compiled to WASM; `pnxr run --guide`)"
                    .into(),
            );
        }
        // A later API number is not refused here: what counts is whether the
        // operations the plugin uses are in this Pairnox (`Plugin::needs_newer`).
        _ => {}
    }
    if !name_ok {
        return Err(format!("name {:?}: use lowercase letters, digits and dashes", manifest.name));
    }
    let mut seen = std::collections::BTreeSet::new();
    for api in &manifest.apis {
        if !pnxr_api::valid_function_name(&api.name) {
            return Err(format!(
                "apis: {:?} is not namespace.name (lowercase letters, digits and _)",
                api.name
            ));
        }
        if !seen.insert(&api.name) {
            return Err(format!("apis: {} is declared twice", api.name));
        }
    }
    for allowed in &manifest.permissions.apis {
        let name = allowed.strip_suffix(".*").map_or(allowed.clone(), |ns| format!("{ns}.x"));
        if !pnxr_api::valid_function_name(&name) {
            return Err(format!(
                "permissions.apis: {allowed:?} is neither namespace.name nor namespace.*"
            ));
        }
    }
    let main = Path::new(&manifest.main);
    if main.extension().is_some_and(|e| e == "wasm") {
        match &manifest.sha256 {
            Some(hash) if hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit()) => {}
            _ => {
                return Err(
                    "a compiled plugin needs \"sha256\": the 64 hexadecimal digits of its main \
                     file (`pnxr plugin build` writes it)"
                        .into(),
                );
            }
        }
    } else if manifest.sha256.is_some() {
        return Err("\"sha256\" is for compiled plugins (main: *.wasm)".into());
    }
    if main.is_absolute() || main.components().any(|c| c == std::path::Component::ParentDir) {
        return Err(format!("main {:?} must be inside the plugin folder", manifest.main));
    }
    if manifest.commands.is_empty()
        && manifest.columns.is_empty()
        && manifest.previewers.is_empty()
        && manifest.apis.is_empty()
    {
        return Err("a plugin needs at least one command, column, previewer or function".into());
    }
    for (kind, ids) in [
        ("column", manifest.columns.iter().map(|c| (&c.id, &c.patterns)).collect::<Vec<_>>()),
        ("previewer", manifest.previewers.iter().map(|p| (&p.id, &p.patterns)).collect()),
    ] {
        let mut seen: Vec<&String> = Vec::new();
        for (id, patterns) in ids {
            if id.is_empty() {
                return Err(format!("a {kind} needs an id"));
            }
            if seen.contains(&id) {
                return Err(format!("{kind} {id:?} appears twice"));
            }
            seen.push(id);
            if patterns.is_empty() {
                return Err(format!("{kind} {id:?} needs \"match\" masks such as [\"*.jpg\"]"));
            }
        }
    }
    for event in &manifest.events {
        if !EVENTS.contains(&event.on.as_str()) {
            return Err(format!("event {:?} is not one of: {}", event.on, EVENTS.join(", ")));
        }
        if !manifest.commands.iter().any(|c| c.id == event.command) {
            return Err(format!("event {:?}: no command {:?}", event.on, event.command));
        }
    }
    if !manifest.events.is_empty() && !manifest.permissions.events {
        return Err(
            "a plugin that reacts to events asks for \"events\": true in permissions".into()
        );
    }
    let mut ids: Vec<&str> = manifest.commands.iter().map(|c| c.id.as_str()).collect();
    ids.sort_unstable();
    if let Some(pair) = ids.windows(2).find(|pair| pair[0] == pair[1]) {
        return Err(format!("command {:?} appears twice", pair[0]));
    }
    if ids.iter().any(|id| id.is_empty()) {
        return Err("a command needs an id".into());
    }
    for command in &manifest.commands {
        if let Some(short) = &command.short {
            let length = short.chars().count();
            if length == 0 || length > SHORT_MAX || short.chars().any(char::is_control) {
                return Err(format!(
                    "command {:?}: \"short\" {short:?} must be 1 to {SHORT_MAX} characters \
                     without control characters",
                    command.id
                ));
            }
        }
    }
    Ok(())
}

/// The plugins installed in `dir` (one folder each), sorted by name, and a
/// message for each folder that is not a valid plugin.
pub fn discover(dir: &Path) -> (Vec<Plugin>, Vec<String>) {
    let mut plugins: Vec<Plugin> = Vec::new();
    let mut problems = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return (plugins, problems);
    };
    for entry in entries.flatten() {
        // A folder starting with a dot is an installation in progress.
        if !entry.path().is_dir() || entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        match Plugin::load(&entry.path()) {
            Ok(plugin) if plugins.iter().any(|p| p.name() == plugin.name()) => {
                problems.push(format!(
                    "{}: plugin {} is installed twice",
                    entry.path().display(),
                    plugin.name()
                ));
            }
            Ok(plugin) => plugins.push(plugin),
            Err(error) => problems.push(error.to_string()),
        }
    }
    plugins.sort_by(|a, b| a.name().cmp(b.name()));
    (plugins, problems)
}

/// Copies the plugin in `source` into `plugins_dir` (replacing an older
/// copy) and returns it as installed.
pub fn install(source: &Path, plugins_dir: &Path) -> Result<Plugin, PluginError> {
    let plugin = Plugin::load(source)?;
    let io = |path: &Path, e: std::io::Error| PluginError::Manifest {
        path: path.to_path_buf(),
        message: e.to_string(),
    };
    let target = plugins_dir.join(plugin.name());
    if target.exists() {
        fs::remove_dir_all(&target).map_err(|e| io(&target, e))?;
    }
    copy_tree(source, &target).map_err(|e| io(&target, e))?;
    Plugin::load(&target)
}

fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let target = to.join(entry.file_name());
        // The repository a plugin came from is not part of the plugin.
        if entry.file_name() == ".git" {
            continue;
        }
        if kind.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else if kind.is_file() {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// The permissions the user granted, by plugin. A grant holds the exact
/// request it answered: when an update asks for more, it must be granted
/// again.
#[derive(Debug, Clone, Default)]
pub struct Grants {
    path: PathBuf,
    granted: BTreeMap<String, Requested>,
}

impl Grants {
    /// The grants stored in `path` (none when the file does not exist).
    pub fn load(path: &Path) -> Result<Self, PluginError> {
        let failed = |message: String| PluginError::Grants { path: path.to_path_buf(), message };
        let granted = match fs::read_to_string(path) {
            Ok(text) => serde_json::from_str(&text).map_err(|e| failed(e.to_string()))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => BTreeMap::new(),
            Err(e) => return Err(failed(e.to_string())),
        };
        Ok(Grants { path: path.to_path_buf(), granted })
    }

    /// Whether `plugin` may run with what its manifest asks for now.
    pub fn is_granted(&self, plugin: &Plugin) -> bool {
        self.granted.get(plugin.name()) == Some(&plugin.manifest.permissions)
    }

    /// Grants `plugin` what its manifest asks for, and saves.
    pub fn grant(&mut self, plugin: &Plugin) -> Result<(), PluginError> {
        self.granted.insert(plugin.name().to_owned(), plugin.manifest.permissions.clone());
        self.save()
    }

    /// Withdraws the grant of the plugin `name`, and saves.
    pub fn revoke(&mut self, name: &str) -> Result<(), PluginError> {
        self.granted.remove(name);
        self.save()
    }

    fn save(&self) -> Result<(), PluginError> {
        let failed = |message: String| PluginError::Grants { path: self.path.clone(), message };
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|e| failed(e.to_string()))?;
        }
        let text =
            serde_json::to_string_pretty(&self.granted).map_err(|e| failed(e.to_string()))?;
        fs::write(&self.path, text).map_err(|e| failed(e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(json: &str) -> Result<Manifest, String> {
        let manifest: Manifest = serde_json::from_str(json).map_err(|e| e.to_string())?;
        validate(&manifest)?;
        Ok(manifest)
    }

    #[test]
    fn the_question_names_the_functions_a_plugin_calls() {
        let m = manifest(
            r#"{"name":"x","version":"1","commands":[{"id":"a","title":"A","short":"A"}],
                "permissions":{"apis":["text.stats","mine.*"]}}"#,
        )
        .unwrap();
        let lines = m.permissions.describe();
        assert_eq!(lines, ["may call functions of other plugins: text.stats, mine.*"]);
        assert!(manifest(r#"{"name":"x","version":"1","commands":[{"id":"a","title":"A"}],"permissions":{"apis":["nodot"]}}"#).is_err());
    }

    #[test]
    fn a_command_may_name_its_button() {
        let ok = manifest(
            r#"{"name":"x","version":"1","commands":[
                {"id":"a","title":"Create a file with random content","short":"NewRnd"},
                {"id":"b","title":"Tidy up this folder now"}]}"#,
        )
        .unwrap();
        assert_eq!(ok.commands[0].short_name(), "NewRnd");
        assert_eq!(ok.commands[1].short_name(), "Tidy", "derived from the title");
        let plugin = Plugin { dir: PathBuf::from("/p/x"), manifest: ok };
        let warnings = plugin.warnings();
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("\"b\"") && warnings[0].contains("no \"short\""));
        let long = manifest(
            r#"{"name":"x","version":"1","commands":[{"id":"a","title":"A","short":"TooLong99"}]}"#,
        )
        .unwrap_err();
        assert!(long.contains("1 to 8 characters"), "{long}");
        assert!(
            manifest(
                r#"{"name":"x","version":"1","commands":[{"id":"a","title":"A","short":""}]}"#
            )
            .is_err()
        );
    }

    #[test]
    fn the_api_version_is_checked() {
        let with = |api: &str| {
            manifest(&format!(
                r#"{{"name":"x","version":"1","api":{api},"commands":[{{"id":"a","title":"A"}}]}}"#
            ))
        };
        assert_eq!(with("2").unwrap().api, Some(2));
        assert_eq!(with("3").unwrap().api, Some(3), "the number is not a gate");
        let old = with("1").unwrap_err();
        assert!(old.contains("TypeScript"), "{old}");
        assert!(with("0").is_err());
        let none =
            manifest(r#"{"name":"x","version":"1","commands":[{"id":"a","title":"A"}]}"#).unwrap();
        assert_eq!(none.api, None, "no api means the current one");
    }

    #[test]
    fn a_minimal_manifest_gets_defaults() {
        let m =
            manifest(r#"{"name":"x","version":"1","commands":[{"id":"a","title":"A"}]}"#).unwrap();
        assert_eq!(m.main, "main.rhai");
        assert_eq!(m.limits, Limits::default());
        assert_eq!(m.permissions.describe(), ["no access to files"]);
    }

    #[test]
    fn bad_manifests_are_refused_with_a_reason() {
        let cases = [
            (r#"{"name":"Bad Name","version":"1","commands":[{"id":"a","title":"A"}]}"#, "name"),
            (r#"{"name":"x","version":"1","commands":[]}"#, "at least one"),
            (
                r#"{"name":"x","version":"1","main":"../evil.rhai","commands":[{"id":"a","title":"A"}]}"#,
                "inside",
            ),
            (
                r#"{"name":"x","version":"1","commands":[{"id":"a","title":"A"},{"id":"a","title":"B"}]}"#,
                "twice",
            ),
            (
                r#"{"name":"x","version":"1","commands":[{"id":"a","title":"A"}],"permissions":{"net":["*"]}}"#,
                "net",
            ),
        ];
        for (json, expected) in cases {
            let error = manifest(json).unwrap_err();
            assert!(error.contains(expected), "{json}: {error}");
        }
    }

    #[test]
    fn placeholders_follow_the_panels() {
        // An absolute path on this system (Windows paths need a drive).
        let abs = |p: &str| if cfg!(windows) { format!("C:{p}") } else { p.to_owned() };
        let manifest_text = r#"{"name":"x","version":"1","commands":[{"id":"a","title":"A"}],
                    "permissions":{"read":["$SELECTION","HOSTS"],"write":["$OTHER"]}}"#
            .replace("HOSTS", &abs("/etc/hosts"));
        let plugin = Plugin {
            dir: PathBuf::from("/plugins/x"),
            manifest: manifest(&manifest_text).unwrap(),
        };
        let path = |p: &str| VfsPath::from_local(abs(p)).unwrap();
        let context = Context {
            panel: Some(path("/home/me")),
            other: Some(path("/backup")),
            selection: vec![path("/home/me/a.txt")],
            home: None,
            results: false,
            ..Context::default()
        };
        let permissions = plugin.permissions(&context).unwrap();
        use crate::Access::{Read, Write};
        assert!(permissions.check(&path("/home/me/a.txt"), Read).is_ok());
        assert!(permissions.check(&path("/home/me/b.txt"), Read).is_err());
        assert!(permissions.check(&path("/etc/hosts"), Read).is_ok());
        assert!(permissions.check(&path("/backup/new"), Write).is_ok());
        assert!(permissions.check(&path("/home/me/a.txt"), Write).is_err());
        assert_eq!(
            plugin.manifest.permissions.describe(),
            [
                "read the selected files and folders",
                format!("read {}", abs("/etc/hosts")).as_str(),
                "read and change the folder in the other panel"
            ]
        );

        let relative = Plugin {
            manifest: Manifest {
                permissions: Requested { read: vec!["docs".into()], ..Requested::default() },
                ..plugin.manifest.clone()
            },
            ..plugin
        };
        assert!(relative.permissions(&context).is_err());
    }

    #[test]
    fn a_column_can_be_switched_on_by_a_command() {
        let m = manifest(
            r#"{"name":"x","version":"1",
                "columns":[{"id":"a","title":"A","match":["*"],"on_demand":["find"]},
                           {"id":"b","title":"B","match":["*"]}]}"#,
        )
        .unwrap();
        assert_eq!(m.columns[0].on_demand, ["find"]);
        assert!(m.columns[1].on_demand.is_empty(), "always shown without it");
    }

    #[test]
    fn columns_and_previewers_are_declared_in_the_manifest() {
        let m = manifest(
            r#"{"name":"x","version":"1",
                "columns":[{"id":"pages","title":"Pages","match":["*.pdf"],"width":6}],
                "previewers":[{"id":"csv","title":"CSV table","match":["*.csv","*.tsv"]}]}"#,
        )
        .unwrap();
        assert!(m.commands.is_empty(), "a plugin may only add columns and previewers");
        let plugin = Plugin { dir: PathBuf::from("/plugins/x"), manifest: m };
        assert!(plugin.provides("column:pages") && plugin.provides("preview:csv"));
        assert!(!plugin.provides("column:csv") && !plugin.provides("pages"));
        assert_eq!(plugin.column("pages").unwrap().width, Some(6));
        for (json, expected) in [
            (
                r#"{"name":"x","version":"1","columns":[{"id":"a","title":"A","match":[]}]}"#,
                "match",
            ),
            (
                r#"{"name":"x","version":"1","columns":[{"id":"a","title":"A","match":["*"]},{"id":"a","title":"B","match":["*"]}]}"#,
                "twice",
            ),
            (
                r#"{"name":"x","version":"1","previewers":[{"id":"","title":"A","match":["*"]}]}"#,
                "id",
            ),
        ] {
            let error = manifest(json).unwrap_err();
            assert!(error.contains(expected), "{json}: {error}");
        }
    }

    #[test]
    fn names_are_matched_by_mask_ignoring_case() {
        let masks = |m: &[&str]| m.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        assert!(name_matches(&masks(&["*.jpg", "*.png"]), "Holiday.JPG"));
        assert!(name_matches(&masks(&["README*"]), "readme.md"));
        assert!(name_matches(&masks(&["*"]), "anything"));
        assert!(name_matches(&masks(&["a?c"]), "abc"));
        assert!(!name_matches(&masks(&["*.jpg"]), "jpg"));
        assert!(!name_matches(&masks(&["a?c"]), "ac"));
    }
}
