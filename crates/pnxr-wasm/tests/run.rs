//! The WASM engine on small modules written in WAT: the ABI, the limits, the
//! validation, and the host operations reached through `pnxr.call`.

use std::fs;
use std::sync::{Arc, Mutex};

use pnxr_host::{Permissions, ScriptError, ScriptOptions};
use pnxr_vfs::VfsPath;
use serde_json::json;
use tempfile::TempDir;

/// A module that follows the ABI: a bump allocator, `pnxr_abi` of `abi`, and
/// an entry that runs `body` (WAT instructions, with `$call` and `$req`
/// available; `$req(ptr_of_text, len)` sends the request stored at `at`).
fn module(abi: u32, data: &str, body: &str) -> Vec<u8> {
    let source = format!(
        r#"(module
  (import "pnxr" "call" (func $call (param i32 i32) (result i64)))
  (memory (export "memory") 2 64)
  (global $top (mut i32) (i32.const 4096))
  (data (i32.const 1024) "{data}")
  (func (export "pnxr_alloc") (param $len i32) (result i32)
    (local $p i32)
    (local.set $p (global.get $top))
    (global.set $top (i32.add (global.get $top) (local.get $len)))
    (local.get $p))
  (func (export "pnxr_free") (param i32 i32))
  (func (export "pnxr_abi") (result i32) (i32.const {abi}))
  (func (export "pnxr_entry") (param $ptr i32) (param $len i32) (result i64)
    {body}))"#
    );
    wat::parse_str(source).unwrap()
}

/// WAT text for a string literal in `data`.
fn escape(text: &str) -> String {
    text.replace('\\', "\\\\").replace('"', "\\22")
}

/// An entry that sends the request `request` and returns 0.
fn sending(request: &str) -> Vec<u8> {
    let data = escape(request);
    module(
        2,
        &data,
        &format!(
            "(drop (call $call (i32.const 1024) (i32.const {}))) (i64.const 0)",
            request.len()
        ),
    )
}

struct Run {
    _dir: TempDir,
    root: std::path::PathBuf,
    printed: Arc<Mutex<Vec<String>>>,
}

impl Run {
    fn new() -> Self {
        let dir = TempDir::new().unwrap();
        let root = fs::canonicalize(dir.path()).unwrap();
        Run { _dir: dir, root, printed: Arc::default() }
    }

    fn options(&self, permissions: Permissions) -> ScriptOptions {
        let printed = self.printed.clone();
        ScriptOptions::new(
            Arc::new(pnxr_providers::default_registry()),
            self.root.clone(),
            permissions,
            Arc::new(move |line| printed.lock().unwrap().push(line.to_owned())),
        )
    }

    fn own(&self) -> Permissions {
        let mut p = Permissions::none();
        let f = VfsPath::from_local(&self.root).unwrap();
        p.allow_read(f.clone()).allow_write(f);
        p
    }

    fn printed(&self) -> Vec<String> {
        self.printed.lock().unwrap().clone()
    }
}

/// The engine runs on a thread with a big stack, as `pnxr_wasm::run` does (the
/// interpreter is recursive in debug builds).
fn exec(
    bytes: &[u8],
    entry: &serde_json::Value,
    options: ScriptOptions,
) -> Result<(), ScriptError> {
    let (bytes, entry) = (bytes.to_vec(), entry.clone());
    std::thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(move || pnxr_wasm::run_blocking(&bytes, &entry, options))
        .unwrap()
        .join()
        .unwrap()
}

fn entry() -> serde_json::Value {
    pnxr_wasm::command_entry("go", None)
}

#[test]
fn a_module_prints_through_the_one_import() {
    let run = Run::new();
    let bytes = sending(r#"{"op":"print","args":["hello from wasm", 7]}"#);
    exec(&bytes, &entry(), run.options(Permissions::none())).unwrap();
    assert_eq!(run.printed(), ["hello from wasm 7"]);
}

#[test]
fn operations_reach_the_host_with_its_permissions() {
    let run = Run::new();
    let bytes = sending(r#"{"op":"write_text","args":["made.txt","from wasm"]}"#);
    exec(&bytes, &entry(), run.options(run.own())).unwrap();
    assert_eq!(fs::read_to_string(run.root.join("made.txt")).unwrap(), "from wasm");
    // Without permission the host refuses, and the module is only told so.
    let other = Run::new();
    exec(&bytes, &entry(), other.options(Permissions::none())).unwrap();
    assert!(!other.root.join("made.txt").exists());
}

#[test]
fn the_answer_of_an_operation_is_json_with_a_code_on_failure() {
    let run = Run::new();
    // The module copies the answer into the entry's result: an error object.
    let request = r#"{"op":"read_text","args":["missing.txt"]}"#;
    let data = escape(request);
    let bytes =
        module(2, &data, &format!("(call $call (i32.const 1024) (i32.const {}))", request.len()));
    let error = exec(&bytes, &entry(), run.options(run.own())).unwrap_err();
    // The entry returned the host's answer as its own result: {"error":{"code":"NotFound",..}}.
    assert!(error.to_string().starts_with("NotFound:"), "{error}");
}

#[test]
fn an_unknown_operation_is_an_error_not_a_crash() {
    let run = Run::new();
    let request = r#"{"op":"fly","args":[]}"#;
    let bytes = module(
        2,
        &escape(request),
        &format!("(call $call (i32.const 1024) (i32.const {}))", request.len()),
    );
    let error = exec(&bytes, &entry(), run.options(run.own())).unwrap_err();
    assert!(
        error.to_string().contains("InvalidArgument") && error.to_string().contains("fly"),
        "{error}"
    );
}

#[test]
fn a_module_that_never_ends_is_stopped_by_time_and_by_the_user() {
    let bytes = module(2, "", "(loop $forever (br $forever)) (i64.const 0)");
    let run = Run::new();
    let mut options = run.options(Permissions::none());
    options.time_limit = Some(std::time::Duration::from_millis(150));
    let error = exec(&bytes, &entry(), options).unwrap_err();
    assert!(matches!(error, ScriptError::TimedOut(_)), "{error:?}");

    let run = Run::new();
    let options = run.options(Permissions::none());
    options.stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let error = exec(&bytes, &entry(), options).unwrap_err();
    assert!(matches!(error, ScriptError::Cancelled), "{error:?}");
}

#[test]
fn memory_has_an_exact_limit() {
    // Tries to grow by 40 pages (2.5 MiB) with a limit of 1 MiB.
    let bytes = module(2, "", "(drop (memory.grow (i32.const 40))) (i64.const 0)");
    let run = Run::new();
    let mut options = run.options(Permissions::none());
    options.heap_limit = 1024 * 1024;
    // The module starts with 2 pages (128 KiB): growing past the limit stops it.
    let error = exec(&bytes, &entry(), options).unwrap_err();
    assert!(matches!(error, ScriptError::OutOfMemory(_)), "{error:?}");
    let growing_ok = module(2, "", "(drop (memory.grow (i32.const 2))) (i64.const 0)");
    let mut options = run.options(Permissions::none());
    options.heap_limit = 1024 * 1024;
    exec(&growing_ok, &entry(), options).unwrap();
}

#[test]
fn modules_are_validated_before_they_run() {
    let good = sending(r#"{"op":"print","args":["x"]}"#);
    let info = pnxr_wasm::validate(&good).unwrap();
    assert_eq!(info.abi, 2);
    assert!(info.size > 0);

    // Not a module.
    assert!(pnxr_wasm::validate(b"hello").unwrap_err().contains("not a valid module"));
    // An import other than pnxr.call.
    let wasi = wat::parse_str(
        r#"(module (import "wasi_snapshot_preview1" "fd_write" (func (param i32 i32 i32 i32) (result i32))))"#,
    )
    .unwrap();
    assert!(pnxr_wasm::validate(&wasi).unwrap_err().contains("only pnxr.call"));
    // A missing export.
    let bare = wat::parse_str(r#"(module (import "pnxr" "call" (func (param i32 i32) (result i64))) (memory (export "memory") 1))"#).unwrap();
    assert!(pnxr_wasm::validate(&bare).unwrap_err().contains("pnxr_alloc"));
    // An API newer than this program.
    let future = module(99, "", "(i64.const 0)");
    assert!(pnxr_wasm::validate(&future).unwrap_err().contains("API 99"));
}

#[test]
fn the_operations_a_module_can_call_are_found_in_its_data() {
    let data = "pnxr-op/list\\00pnxr-op/read_text\\00junk pnxr-op/list \\00pnxr-op/";
    let bytes = module(2, data, "(i64.const 0)");
    let info = pnxr_wasm::validate(&bytes).unwrap();
    assert_eq!(info.ops, ["list", "read_text"]);
    assert_eq!(pnxr_wasm::used_ops(b"no markers"), Vec::<String>::new());
    // Strings run together in a module's data: the letters of the next string
    // after a name are not part of it.
    assert_eq!(
        pnxr_wasm::used_ops(b"pnxr-op/listg pnxr-op/read_bytespnxr-op/renameerror"),
        vec!["list", "read_bytes", "rename"]
    );
    // An operation this program does not have is kept, so it is reported.
    assert_eq!(pnxr_wasm::used_ops(b"pnxr-op/zzz_future"), vec!["zzz_future"]);
}

#[test]
fn a_module_that_traps_ends_with_a_message() {
    let bytes = module(2, "", "unreachable");
    let run = Run::new();
    let error = exec(&bytes, &entry(), run.options(Permissions::none())).unwrap_err();
    assert!(matches!(error, ScriptError::Failed(_)));
    assert!(error.to_string().contains("stopped"), "{error}");
}

#[tokio::test]
async fn it_runs_on_a_thread_of_its_own() {
    let run = Run::new();
    let bytes = sending(r#"{"op":"print","args":["async"]}"#);
    pnxr_wasm::run(
        bytes,
        json!({ "entry": "command", "id": "x" }),
        run.options(Permissions::none()),
    )
    .await
    .unwrap();
    assert_eq!(run.printed(), ["async"]);
}

/// The numbers of the spike (docs/spikes/wasm-engine.md): host calls a second
/// and how fast a stop is noticed. Run with
/// `cargo test --release -p pnxr-wasm --test run measure -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement, not a test"]
fn measure_host_calls_and_stops() {
    use std::time::{Duration, Instant};
    for (op, request) in [
        ("join", r#"{"op":"join","args":["a","b"]}"#),
        ("exists", r#"{"op":"exists","args":["x"]}"#),
    ] {
        let data = escape(request);
        let calls = 100_000;
        let body = format!(
            "(local $i i32)
         (loop $again
           (drop (call $call (i32.const 1024) (i32.const {len})))
           (local.set $i (i32.add (local.get $i) (i32.const 1)))
           (br_if $again (i32.lt_u (local.get $i) (i32.const {calls}))))
         (i64.const 0)",
            len = request.len()
        );
        let bytes = module(2, &data, &body);
        let run = Run::new();
        let started = Instant::now();
        exec(&bytes, &entry(), run.options(run.own())).unwrap();
        let took = started.elapsed();
        println!(
            "{calls} host calls ({op}) in {took:?}: {:.0} calls/s",
            calls as f64 / took.as_secs_f64()
        );
    }

    // A module that never ends: the time limit and the stop signal.
    let forever = module(2, "", "(loop $f (br $f)) (i64.const 0)");
    let run = Run::new();
    let mut options = run.options(Permissions::none());
    options.time_limit = Some(Duration::from_millis(200));
    let started = Instant::now();
    let _ = exec(&forever, &entry(), options);
    println!("time limit 200 ms: stopped after {:?}", started.elapsed());

    let run = Run::new();
    let options = run.options(Permissions::none());
    let stop = options.stop.clone();
    let flag = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(200));
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        Instant::now()
    });
    let result = exec(&forever, &entry(), options);
    let ended = Instant::now();
    let flagged = flag.join().unwrap();
    println!(
        "stop signal: {result:?}, noticed {:?} after it was set",
        ended.duration_since(flagged)
    );
}
