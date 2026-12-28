//! # pnxr-script
//!
//! Plugins for Pairnox: the manifest (`plugin.json`), what a plugin
//! may touch ([`Permissions`], granted by the user), the catalogue and the
//! sources they come from, and running a plugin command on its engine: Rhai
//! for `main.rhai`, WASM for a compiled plugin. The engines themselves are
//! `pnxr-rhai` and `pnxr-wasm`; the operations they offer are `pnxr-host`.

pub mod apis;
pub mod catalog;
pub mod functions;
pub mod plugin;
pub mod release;
pub mod source;

pub use pnxr_host::permissions;
pub use pnxr_host::privileges;
pub use pnxr_host::{
    Access, ApiCall, Apis, CopyReport, DEFAULT_HEAP_LIMIT, HostError, Invocation, JobKind,
    JobReport, JobRequest, Jobs, Output, Permissions, READ_TEXT_LIMIT, ReplySlot, ScriptError,
    ScriptOptions, Scripted, Ui, UiRequest,
};

/// How to write and test scripts and plugins, for people and AI
/// assistants (`pnxr run --guide`).
pub const GUIDE: &str = pnxr_rhai::GUIDE;

/// Checks the syntax of a script without running it; the message names the
/// line.
pub fn check(name: &str, source: &str) -> Result<(), ScriptError> {
    pnxr_rhai::check(name, source)
}

/// The functions a script can call, each with its signature, for the
/// editor to offer (built once).
pub fn vocabulary() -> &'static [(String, String)] {
    static WORDS: std::sync::OnceLock<Vec<(String, String)>> = std::sync::OnceLock::new();
    WORDS.get_or_init(|| {
        let mut words: Vec<(String, String)> = Vec::new();
        for signature in pnxr_rhai::signatures() {
            let name = signature.split('(').next().unwrap_or("").trim().to_owned();
            if name.is_empty() || name.starts_with("op_") || name.contains(' ') {
                continue;
            }
            if !words.iter().any(|(n, _)| *n == name) {
                words.push((name, signature));
            }
        }
        words
    })
}

/// The version of the scripting API (`"api"` in `plugin.json`).
pub const API_VERSION: u32 = 2;

/// Runs a script (Rhai) to the end on a thread of its own.
pub async fn run(name: &str, source: &str, options: ScriptOptions) -> Result<(), ScriptError> {
    pnxr_rhai::run(name, source, options).await
}

/// Runs the main file of a script or plugin, by its kind: `.rhai` on the
/// Rhai engine.
pub async fn run_main(path: &std::path::Path, options: ScriptOptions) -> Result<(), ScriptError> {
    let name = path.display().to_string();
    match path.extension().and_then(|e| e.to_str()) {
        Some("rhai") => {
            let source = std::fs::read_to_string(path)
                .map_err(|e| ScriptError::Failed(format!("{name}: {e}")))?;
            run(&name, &source, options).await
        }
        Some("wasm") => {
            let bytes =
                std::fs::read(path).map_err(|e| ScriptError::Failed(format!("{name}: {e}")))?;
            let id = options.invocation.as_ref().map(|i| i.command.clone()).unwrap_or_default();
            let entry = pnxr_wasm::command_entry(&id, options.invocation.as_ref());
            pnxr_wasm::run(bytes, entry, options).await
        }
        _ => Err(ScriptError::Failed(format!(
            "{name}: scripts are Rhai (.rhai) files; TypeScript was removed in API 2"
        ))),
    }
}
