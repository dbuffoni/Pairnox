//! # pnxr-host
//!
//! The Pairnox scripting API, written once (ADR 0068). A [`Host`] holds what
//! a running script or plugin may use: the providers, the folder relative
//! paths start from, the [`Permissions`], the arguments, where output goes
//! and how to talk to the user ([`Ui`]). Its methods are the operations of
//! `api/pnxr-api.toml`; each checks the permissions, uses the same providers
//! and copy engine as the panels and fails with a [`HostError`] that carries
//! one of the stable error codes of the spec.
//!
//! The engines (`pnxr-rhai`, `pnxr-wasm`) only translate: their calls
//! become calls of the host, and its answers become their values. Nothing
//! here knows Rhai or WASM, so both behave the same.

pub mod dispatch;
mod hashcache;
mod host;
mod imagehash;
pub mod permissions;
pub mod ui;

use std::time::Duration;

pub use host::{
    ApiCall, Apis, CopyReport, EntryInfo, Host, HostError, HostOptions, ImageInfo, Invocation,
    JobKind, JobReport, JobRequest, Jobs, Output, READ_TEXT_LIMIT, ReplySlot, RunReport,
    StopSignal, basename, conflict_policy, dirname, display, error_code, join,
};
pub use permissions::{Access, Permissions};
pub use ui::{Scripted, Ui, UiRequest};

/// Why a script did not complete.
#[derive(Debug, thiserror::Error)]
pub enum ScriptError {
    /// The source is not valid.
    #[error("{0}")]
    Syntax(String),
    /// The script failed (an error it did not handle).
    #[error("{0}")]
    Failed(String),
    /// The script used more memory than allowed and was stopped.
    #[error("the script used more than {} MiB of memory and was stopped", .0 / (1024 * 1024))]
    OutOfMemory(usize),
    /// The script ran longer than allowed and was stopped.
    #[error("the script ran longer than {} s and was stopped", .0.as_secs_f64())]
    TimedOut(Duration),
    /// The user stopped the script.
    #[error("the script was stopped")]
    Cancelled,
}

/// Default limit of the memory a script may use (strings, lists and maps are
/// counted by size; WASM modules have an exact limit).
pub const DEFAULT_HEAP_LIMIT: usize = 512 * 1024 * 1024;

/// The version of the API this host implements (`api` in `plugin.json`).
pub fn api_version() -> u32 {
    pnxr_api::version()
}

/// How to run a script (the engines share it).
pub struct ScriptOptions {
    /// Providers for every location the script names.
    pub registry: std::sync::Arc<pnxr_vfs::ProviderRegistry>,
    /// The folder relative paths start from.
    pub base: std::path::PathBuf,
    /// What the script may touch.
    pub permissions: Permissions,
    /// `args`.
    pub args: Vec<String>,
    /// Receives `print` output, one call per print.
    pub output: Output,
    /// Memory the script may use (sizes of its strings, lists and maps).
    pub heap_limit: usize,
    /// How long the script may run; `None` for no limit.
    pub time_limit: Option<Duration>,
    /// For a plugin command: where it was started (`context`).
    pub invocation: Option<Invocation>,
    /// Shows dialogs; `None` fails them with `Unsupported`.
    pub ui: Option<std::sync::Arc<dyn Ui>>,
    /// Runs copy, move and delete as jobs of the program's queue.
    pub jobs: Option<std::sync::Arc<dyn Jobs>>,
    /// The file of the plugin's own store (`store_get`, `store_set`).
    pub store: Option<std::path::PathBuf>,
    /// Stops the script when set.
    pub stop: StopSignal,
    /// Answers calls of functions other plugins provide.
    pub apis: Option<std::sync::Arc<dyn Apis>>,
    /// Where `reply` puts the answer of a function this script provides.
    pub reply: ReplySlot,
}

impl ScriptOptions {
    /// Options with the usual limits, no dialogs and no stop signal.
    pub fn new(
        registry: std::sync::Arc<pnxr_vfs::ProviderRegistry>,
        base: std::path::PathBuf,
        permissions: Permissions,
        output: Output,
    ) -> Self {
        ScriptOptions {
            registry,
            base,
            permissions,
            args: Vec::new(),
            output,
            heap_limit: DEFAULT_HEAP_LIMIT,
            time_limit: None,
            invocation: None,
            ui: None,
            jobs: None,
            store: None,
            stop: StopSignal::default(),
            apis: None,
            reply: ReplySlot::default(),
        }
    }

    /// The host for this run.
    pub fn into_host(self) -> (Host, usize, Option<Duration>) {
        let host = Host::new(HostOptions {
            registry: self.registry,
            base: self.base,
            permissions: self.permissions,
            args: self.args,
            output: self.output,
            invocation: self.invocation,
            ui: self.ui,
            jobs: self.jobs,
            store: self.store,
            stop: self.stop,
            apis: self.apis,
            reply: self.reply,
        });
        (host, self.heap_limit, self.time_limit)
    }
}

/// A registry without providers: for hosts that must not reach anything.
pub fn empty_registry() -> pnxr_vfs::ProviderRegistry {
    pnxr_vfs::ProviderRegistry::new()
}
