//! # pnxr-sdk
//!
//! Write a Pairnox plugin in Rust:
//!
//! ```ignore
//! use pnxr_sdk::{Request, Result, fs, print};
//!
//! pnxr_sdk::entry!(run);
//!
//! fn run(request: Request) -> Result<()> {
//!     let panel = request.context().panel.clone().unwrap_or_default();
//!     for entry in fs::list(&panel)? {
//!         print(&entry.name);
//!     }
//!     Ok(())
//! }
//! ```
//!
//! Build it with `pnxr plugin build` (that is `cargo build --release --target
//! wasm32-unknown-unknown`, then the API check). The plugin talks to the host
//! through one import, `pnxr.call`; each function here sends a request for
//! one operation of `api/pnxr-api.toml`. The name of every operation a plugin
//! can call is written in the module (`pnxr-op/NAME`), so the build and the
//! installer know, without running it, which permissions it needs.
//!
//! The same code runs natively in tests: [`set_backend`] replaces the host.

/// The scripting API this SDK is written for (`"api"` in `plugin.json`).
pub const API: u32 = 2;

mod abi;
pub mod fs;
pub mod ui;

use std::cell::RefCell;

pub use serde_json::{Value, json};

/// An operation failed. `code` is one of the stable codes of the API
/// (`PermissionDenied`, `NotFound`, `Conflict`, `WrongKind`, `Unsupported`,
/// `InvalidArgument`, `Cancelled`, `Failed`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    /// The stable code.
    pub code: String,
    /// What happened, for people.
    pub message: String,
}

impl Error {
    /// An error with `code`.
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Error { code: code.to_owned(), message: message.into() }
    }

    /// A plain failure.
    pub fn failed(message: impl Into<String>) -> Self {
        Error::new("Failed", message)
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for Error {}

impl From<serde_json::Error> for Error {
    fn from(error: serde_json::Error) -> Self {
        Error::failed(error.to_string())
    }
}

/// The result of an operation.
pub type Result<T> = std::result::Result<T, Error>;

/// Where a command was started.
#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct Context {
    /// The id of the command (from `plugin.json`).
    #[serde(default)]
    pub command: String,
    /// The folder of the active panel.
    #[serde(default)]
    pub panel: Option<String>,
    /// The folder of the other panel.
    #[serde(default)]
    pub other: Option<String>,
    /// The selected entries (or the one under the cursor).
    #[serde(default)]
    pub selection: Vec<String>,
    /// Whether a list of results can be shown (`fs::show_results`).
    #[serde(default)]
    pub results: bool,
}

/// What the host asks the plugin to do.
#[derive(Debug, Clone, serde::Deserialize)]
pub struct Request {
    /// `command` (a command of the manifest).
    pub entry: String,
    /// The id of the command.
    #[serde(default)]
    pub id: String,
    /// Where it was started.
    #[serde(default, rename = "ctx")]
    context: Option<Context>,
}

impl Request {
    /// Where the command was started (empty when it was not from a panel).
    pub fn context(&self) -> Context {
        self.context.clone().unwrap_or_default()
    }

    /// A request for command `id` in `context`.
    pub fn command(id: &str, context: Context) -> Self {
        Request { entry: "command".into(), id: id.to_owned(), context: Some(context) }
    }
}

type Backend = Box<dyn Fn(&str, &Value) -> Result<Value>>;

thread_local! {
    static BACKEND: RefCell<Option<Backend>> = const { RefCell::new(None) };
}

/// Replaces the host (for tests of plugin code that run natively): `backend`
/// gets the operation name and its arguments (a JSON list).
pub fn set_backend(backend: impl Fn(&str, &Value) -> Result<Value> + 'static) {
    BACKEND.with(|slot| *slot.borrow_mut() = Some(Box::new(backend)));
}

/// Calls an operation. `op` is `pnxr-op/NAME`: the marker is what the build
/// and the installer look for.
pub(crate) fn call(op: &'static str, args: Value) -> Result<Value> {
    let name = op.strip_prefix("pnxr-op/").unwrap_or(op);
    if let Some(answer) = BACKEND.with(|slot| slot.borrow().as_ref().map(|b| b(name, &args))) {
        return answer;
    }
    abi::host_call(name, args)
}

/// Prints a line (what `pnxr test` and the interface show as the output).
pub fn print(text: &str) {
    let _ = call("pnxr-op/print", json!([text]));
}

/// A path made of `parts` joined with `/`.
pub fn join(parts: &[&str]) -> String {
    let mut out = String::new();
    for part in parts.iter().filter(|p| !p.is_empty()) {
        if out.is_empty() {
            out.push_str(part.trim_end_matches('/'));
            if out.is_empty() {
                out.push('/');
            }
        } else {
            if !out.ends_with('/') {
                out.push('/');
            }
            out.push_str(part.trim_matches('/'));
        }
    }
    out
}

/// The last component of a path.
pub fn basename(path: &str) -> &str {
    path.trim_end_matches('/').rsplit('/').next().unwrap_or("")
}

/// Declares the plugin's entry: exports the functions of the ABI and calls
/// `$handler(request)` when the host runs a command.
#[macro_export]
macro_rules! entry {
    ($handler:path) => {
        #[unsafe(no_mangle)]
        pub extern "C" fn pnxr_abi() -> u32 {
            $crate::ABI
        }

        #[unsafe(no_mangle)]
        pub extern "C" fn pnxr_alloc(len: u32) -> u32 {
            $crate::alloc(len)
        }

        #[unsafe(no_mangle)]
        pub extern "C" fn pnxr_free(ptr: u32, len: u32) {
            $crate::free(ptr, len)
        }

        #[unsafe(no_mangle)]
        pub extern "C" fn pnxr_entry(ptr: u32, len: u32) -> u64 {
            $crate::entry(ptr, len, $handler)
        }
    };
}

#[doc(hidden)]
pub use abi::{ABI, alloc, entry, free};

#[cfg(test)]
mod version_tests {
    /// `pnxr plugin new --rust` writes `pnxr-sdk = "<API>"`: the crate's major
    /// version must be the API it is written for, or that dependency fails.
    #[test]
    fn the_major_version_is_the_api() {
        let major: u32 = env!("CARGO_PKG_VERSION_MAJOR").parse().unwrap();
        assert_eq!(major, super::API);
    }
}
