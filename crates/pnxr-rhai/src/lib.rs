//! # pnxr-rhai
//!
//! Pairnox scripts are written in [Rhai](https://rhai.rs) (ADR 0068): a small
//! scripting language that runs inside the program, with no runtime to
//! install and about 2 MB in the binary. A script sees:
//!
//! - the operations of the API as functions (`list(path)`, `read_text(path)`,
//!   `copy(sources, destination)`, ... one for each operation of
//!   `api/pnxr-api.toml`, named in snake case);
//! - `file(path)` and `dir(path)` objects (`f.name`, `f.ext`, `f.copy_to(d)`)
//!   and the constants `args`, `context`, `panel`, `other` and `selection`;
//! - helpers that run natively (`sort_by`, `group_by`, `unique`, `slug`,
//!   `pad`, `today`, `format_date`);
//! - dialogs (`alert`, `confirm`, `prompt`, `pick`, `form`, `progress`).
//!
//! Every call goes through [`pnxr_host::Host`], which checks the permissions
//! and gives errors a stable `code`: a script catches them with
//! `try { ... } catch (e) { e.code }`. A script cannot import modules, use
//! `eval`, or run forever: sizes, depth and time are limited, and the user
//! can stop it.

mod api;
mod library;

use std::panic::AssertUnwindSafe;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use pnxr_host::{Host, ScriptError, ScriptOptions};
use rhai::{Dynamic, Engine, EvalAltResult, ParseErrorType, Scope};

/// The version of the API this engine implements.
pub fn api_version() -> u32 {
    pnxr_host::api_version()
}

/// What stops a script from inside the engine.
const STOPPED: &str = "stopped";
const TIMED_OUT: &str = "timed out";

/// Largest sizes a script's values may have.
struct Limits {
    string: usize,
    array: usize,
    map: usize,
}

impl Limits {
    fn of(heap: usize) -> Self {
        // Strings count bytes; lists and maps count entries (a few dozen
        // bytes each, plus what they hold).
        Limits {
            string: heap.clamp(1024 * 1024, 256 * 1024 * 1024),
            array: (heap / 64).clamp(10_000, 4_000_000),
            map: (heap / 128).clamp(10_000, 2_000_000),
        }
    }
}

fn engine_for(host: &Arc<Host>, limits: &Limits, deadline: Option<Instant>) -> Engine {
    let mut engine = Engine::new();
    engine.set_max_string_size(limits.string);
    engine.set_max_array_size(limits.array);
    engine.set_max_map_size(limits.map);
    // Rhai checks sizes when an expression makes a list, not when `push`
    // adds to one: the operations limit stops that growth, and `push` and
    // `insert` below check the size themselves.
    engine.set_max_operations(100_000_000);
    engine.set_max_call_levels(64);
    engine.set_max_expr_depths(64, 32);
    engine.set_max_variables(1000);
    engine.set_strict_variables(true);
    engine.disable_symbol("eval");
    let printer = host.clone();
    engine.on_print(move |text| printer.print(text));
    let debugger = host.clone();
    engine.on_debug(move |text, _source, position| {
        if position.is_none() {
            debugger.print(text);
        } else {
            debugger.print(&format!("{text} (line {})", position.line().unwrap_or(0)));
        }
    });
    let stop = host.stop_signal().clone();
    engine.on_progress(move |_operations| {
        if stop.load(Ordering::Relaxed) {
            return Some(Dynamic::from(STOPPED));
        }
        if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
            return Some(Dynamic::from(TIMED_OUT));
        }
        None
    });
    api::register(&mut engine, host);
    library::register(&mut engine, host);
    engine
}

/// The constants a script starts with.
fn scope_for(host: &Arc<Host>) -> Scope<'static> {
    let mut scope = Scope::new();
    api::constants(&mut scope, host);
    scope
}

/// The error a script ended with, as the caller wants it.
fn failure(error: Box<EvalAltResult>, time: Option<Duration>, limits: &Limits) -> ScriptError {
    let position = error.position();
    let at = position.line().map(|line| format!(" (line {line})")).unwrap_or_default();
    match *error {
        EvalAltResult::ErrorTerminated(token, _) => {
            if token.clone().into_string().is_ok_and(|text| text == TIMED_OUT) {
                ScriptError::TimedOut(time.unwrap_or_default())
            } else {
                ScriptError::Cancelled
            }
        }
        EvalAltResult::ErrorDataTooLarge(..) => ScriptError::OutOfMemory(limits.string),
        EvalAltResult::ErrorRuntime(value, _) => {
            let message = match value.clone().try_cast::<rhai::Map>() {
                Some(map) if map.contains_key("message") => {
                    let code = map.get("code").map(ToString::to_string).unwrap_or_default();
                    let message = map["message"].to_string();
                    if code.is_empty() || code == "Failed" {
                        message
                    } else {
                        format!("{code}: {message}")
                    }
                }
                _ => value.to_string(),
            };
            ScriptError::Failed(format!("{message}{at}"))
        }
        other => ScriptError::Failed(other.to_string()),
    }
}

/// Checks the syntax of `source` without running it; the message names the
/// line.
pub fn check(name: &str, source: &str) -> Result<(), ScriptError> {
    let (host, _, _) = idle_host().into_host();
    let host = Arc::new(host);
    let limits = Limits::of(pnxr_host::DEFAULT_HEAP_LIMIT);
    let engine = engine_for(&host, &limits, None);
    let scope = scope_for(&host);
    match engine.compile_with_scope(&scope, source) {
        Ok(_) => Ok(()),
        Err(error) => Err(syntax_error(name, &error)),
    }
}

fn syntax_error(name: &str, error: &rhai::ParseError) -> ScriptError {
    let line = error.position().line().unwrap_or(0);
    let hint = match &*error.0 {
        ParseErrorType::VariableUndefined(variable) => {
            format!("{variable} is not defined (check the spelling, or `let {variable} = ...;`)")
        }
        _ => error.to_string(),
    };
    ScriptError::Syntax(format!("{name}: {hint} (line {line})"))
}

/// A host that cannot reach anything: for checks and definitions.
fn idle_host() -> ScriptOptions {
    ScriptOptions::new(
        Arc::new(pnxr_host::empty_registry()),
        std::path::PathBuf::from("."),
        pnxr_host::Permissions::none(),
        Arc::new(|_| {}),
    )
}

/// Runs `source` to the end, on the calling thread.
pub fn run_blocking(name: &str, source: &str, options: ScriptOptions) -> Result<(), ScriptError> {
    let (host, heap, time) = options.into_host();
    let host = Arc::new(host);
    let limits = Limits::of(heap);
    let deadline = time.map(|time| Instant::now() + time);
    let engine = engine_for(&host, &limits, deadline);
    let mut scope = scope_for(&host);
    let ast =
        engine.compile_with_scope(&scope, source).map_err(|error| syntax_error(name, &error))?;
    // A panic of the engine or of an operation ends the script, not the program.
    let outcome =
        std::panic::catch_unwind(AssertUnwindSafe(|| engine.run_ast_with_scope(&mut scope, &ast)));
    match outcome {
        Ok(Ok(())) => Ok(()),
        Ok(Err(error)) => Err(failure(error, time, &limits)),
        Err(_) => Err(ScriptError::Failed("the script engine failed unexpectedly".into())),
    }
}

/// Runs `source` on a thread of its own and waits for it.
pub async fn run(name: &str, source: &str, options: ScriptOptions) -> Result<(), ScriptError> {
    let (name, source) = (name.to_owned(), source.to_owned());
    let (done, result) = tokio::sync::oneshot::channel();
    std::thread::Builder::new()
        .name("pnxr-script".into())
        .stack_size(16 * 1024 * 1024)
        .spawn(move || {
            let _ = done.send(run_blocking(&name, &source, options));
        })
        .map_err(|e| ScriptError::Failed(format!("cannot start the script: {e}")))?;
    result.await.map_err(|_| ScriptError::Failed("the script thread ended unexpectedly".into()))?
}

/// How to write scripts and plugins, for people and AI assistants.
pub const GUIDE: &str = include_str!("../GUIDE.md");

/// The names of the functions a script can call (for the API check and the
/// coverage tests).
pub fn function_names() -> Vec<String> {
    let (host, _, _) = idle_host().into_host();
    let host = Arc::new(host);
    let limits = Limits::of(pnxr_host::DEFAULT_HEAP_LIMIT);
    let engine = engine_for(&host, &limits, None);
    let mut names: Vec<String> = engine
        .gen_fn_signatures(false)
        .iter()
        .filter_map(|signature| signature.split('(').next().map(|name| name.trim().to_owned()))
        .collect();
    names.sort();
    names.dedup();
    names
}

/// The signatures of the functions this program adds to Rhai, one per line.
pub fn signatures() -> Vec<String> {
    let (host, _, _) = idle_host().into_host();
    let host = Arc::new(host);
    let limits = Limits::of(pnxr_host::DEFAULT_HEAP_LIMIT);
    let engine = engine_for(&host, &limits, None);
    let mut lines = engine.gen_fn_signatures(false);
    lines.sort();
    lines
}

/// The reference of the API (`pnxr run --types`): the operations of the spec
/// in Rhai's names, then the objects and helpers.
pub fn reference() -> String {
    let spec = pnxr_api::spec();
    let mut text = format!(
        "// Pairnox scripting API {} for Rhai. Every function below is available without an import.\n\n// ---- operations (api/pnxr-api.toml)\n",
        spec.api.version
    );
    for op in &spec.operations {
        let args: Vec<String> = op
            .args
            .iter()
            .map(|a| format!("{}{}: {}", a.name, if a.optional { "?" } else { "" }, a.kind))
            .collect();
        text.push_str(&format!(
            "// {}\n{}({}) -> {}   // needs: {}\n",
            op.summary,
            pnxr_api::snake_case(&op.name),
            args.join(", "),
            op.returns,
            op.access
        ));
    }
    text.push('\n');
    text.push_str(include_str!("../REFERENCE.txt"));
    text
}
