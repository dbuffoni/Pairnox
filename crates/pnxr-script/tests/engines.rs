//! One set of cases for every engine: each case is written twice,
//! as a Rhai script and as the requests a WASM module sends, and both are run
//! on the same fixture folder. They must end with the same files, the same
//! printed lines, the same dialogs asked and the same error code.
//!
//! The coverage test fails when an operation or an error code of
//! `api/pnxr-api.toml` is not exercised by a case, so a new operation cannot
//! be added to the spec without a case that runs on both engines.
#![cfg(unix)]

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};

use pnxr_script::{
    HostError, Invocation, JobReport, JobRequest, Jobs, Permissions, ScriptError, ScriptOptions,
    Scripted, Ui, UiRequest,
};
use pnxr_vfs::VfsPath;
use serde_json::{Value, json};

/// What a case needs besides the sandbox folder.
#[derive(Clone, Copy, PartialEq)]
enum Setup {
    Plain,
    Run,
    Network,
    NoDialogs,
    DialogsCancel,
    JobsFail,
    Results,
    Apis,
}

struct Case {
    name: &'static str,
    /// What the WASM module sends, in order.
    ops: Vec<(&'static str, Value)>,
    /// The same, as a Rhai script.
    rhai: &'static str,
    /// The code the last operation fails with.
    error: Option<&'static str>,
    answers: Vec<Value>,
    setup: Setup,
}

fn case(name: &'static str, ops: Vec<(&'static str, Value)>, rhai: &'static str) -> Case {
    Case { name, ops, rhai, error: None, answers: Vec::new(), setup: Setup::Plain }
}

fn failing(mut c: Case, code: &'static str) -> Case {
    c.error = Some(code);
    c
}

fn with(mut c: Case, setup: Setup) -> Case {
    c.setup = setup;
    c
}

fn answering(mut c: Case, answers: Vec<Value>) -> Case {
    c.answers = answers;
    c
}

fn cases() -> Vec<Case> {
    vec![
        case("print", vec![("print", json!(["hello"]))], r#"log("hello");"#),
        case(
            "read operations",
            vec![
                ("list", json!(["d"])),
                ("stat", json!(["a.txt"])),
                ("exists", json!(["a.txt"])),
                ("read_text", json!(["a.txt"])),
                ("read_bytes", json!(["a.txt"])),
                ("read_bytes", json!(["a.txt", 1])),
                ("read_bytes", json!(["a.txt", 1, 2])),
                ("hash", json!(["a.txt"])),
                ("hash", json!(["a.txt", "sha256"])),
                ("hash", json!(["a.txt", "sha256", 1, 2])),
                ("join", json!([["a", "b"]])),
                ("basename", json!(["a/b.txt"])),
                ("dirname", json!(["a/b.txt"])),
            ],
            r#"list("d"); stat("a.txt"); exists("a.txt"); read_text("a.txt"); read_bytes("a.txt");
               read_bytes("a.txt", 1); read_bytes("a.txt", 1, 2); hash("a.txt");
               hash("a.txt", "sha256"); hash("a.txt", "sha256", 1, 2); join(["a", "b"]); basename("a/b.txt"); dirname("a/b.txt");"#,
        ),
        case(
            "write operations",
            vec![
                ("write_text", json!(["n.txt", "new"])),
                ("write_bytes", json!(["b.bin", "AQEB"])),
                ("mkdir", json!(["made"])),
                ("rename", json!(["made", "renamed"])),
                ("mkdir", json!(["gone"])),
                ("remove", json!(["gone"])),
            ],
            r#"write_text("n.txt", "new"); write_bytes("b.bin", blob(3, 1)); mkdir("made");
               rename("made", "renamed"); mkdir("gone"); remove("gone");"#,
        ),
        case(
            "jobs: copy, move, delete",
            vec![
                ("copy", json!([["a.txt"], "d"])),
                ("move", json!([["d/a.txt"], "m"])),
                ("delete", json!([["d/x.txt"]])),
                ("copy", json!([["a.txt"], "d", { "conflict": "skip" }])),
            ],
            r#"copy(["a.txt"], "d"); move(["d/a.txt"], "m"); delete(["d/x.txt"]);
               copy(["a.txt"], "d", #{ conflict: "skip" });"#,
        ),
        case(
            "jobs: pack and unpack",
            vec![
                ("job", json!(["pack", { "sources": ["d"], "destination": "out.zip" }])),
                ("job", json!(["unpack", { "sources": ["out.zip"], "destination": "m" }])),
                (
                    "job",
                    json!(["copy", { "sources": ["a.txt"], "destination": "d", "conflict": "skip" }]),
                ),
                ("job", json!(["delete", { "sources": ["m/d/x.txt"], "trash": false }])),
            ],
            r##"job("pack", #{ sources: ["d"], destination: "out.zip" });
               job("unpack", #{ sources: ["out.zip"], destination: "m" });
               job("copy", #{ sources: ["a.txt"], destination: "d", conflict: "skip" });
               job("delete", #{ sources: ["m/d/x.txt"], trash: false });"##,
        ),
        case(
            "archives: pack, unpack and the path inside",
            vec![
                ("pack", json!([["d"], "p.zip"])),
                ("pack", json!([["d"], "q.zip", { "level": 1 }])),
                ("unpack", json!(["p.zip", "m"])),
                ("unpack", json!(["q.zip", "m", { "conflict": "skip" }])),
                ("archive_path", json!(["p.zip"])),
                ("archive_path", json!(["p.zip", "d"])),
            ],
            r##"pack(["d"], "p.zip"); pack(["d"], "q.zip", #{ level: 1 });
               unpack("p.zip", "m"); unpack("q.zip", "m", #{ conflict: "skip" });
               archive_path("p.zip"); archive_path("p.zip", "d");"##,
        ),
        failing(
            case(
                "an unknown kind of job",
                vec![("job", json!(["shred", { "sources": ["a.txt"] }]))],
                r##"job("shred", #{ sources: ["a.txt"] });"##,
            ),
            "InvalidArgument",
        ),
        failing(
            case(
                "an unknown argument of a job",
                vec![(
                    "job",
                    json!(["copy", { "sources": ["a.txt"], "destination": "d", "speed": 3 }]),
                )],
                r##"job("copy", #{ sources: ["a.txt"], destination: "d", speed: 3 });"##,
            ),
            "InvalidArgument",
        ),
        failing(
            case(
                "a pack needs to know its format",
                vec![("job", json!(["pack", { "sources": ["d"], "destination": "out.unknown" }]))],
                r##"job("pack", #{ sources: ["d"], destination: "out.unknown" });"##,
            ),
            "InvalidArgument",
        ),
        case(
            "the store",
            vec![
                ("store_set", json!(["k", "v"])),
                ("store_get", json!(["k"])),
                ("store_remove", json!(["k"])),
            ],
            r#"store_set("k", "v"); store_get("k"); store_remove("k");"#,
        ),
        with(
            case("run a program", vec![("run", json!(["true", []]))], r#"run("true", []);"#),
            Setup::Run,
        ),
        with(
            failing(
                case(
                    "fetch needs a host in the permissions",
                    vec![("fetch", json!(["https://example.org/"]))],
                    r#"fetch("https://example.org/");"#,
                ),
                "PermissionDenied",
            ),
            Setup::Plain,
        ),
        with(
            failing(
                case(
                    "fetch never reaches local addresses",
                    vec![("fetch", json!(["http://127.0.0.1:9/"]))],
                    r#"fetch("http://127.0.0.1:9/");"#,
                ),
                "PermissionDenied",
            ),
            Setup::Network,
        ),
        answering(
            case(
                "dialogs",
                vec![
                    ("alert", json!(["hi"])),
                    ("confirm", json!(["sure?"])),
                    ("prompt", json!(["name?", { "initial": "x" }])),
                    ("pick", json!(["kind", ["a", "b"]])),
                    (
                        "form",
                        json!([{ "title": "T", "fields": [{ "name": "n", "type": "text", "label": "N", "value": "1" }] }]),
                    ),
                    ("progress", json!([1, 2, "half"])),
                    ("status", json!(["working"])),
                    ("set_clipboard", json!(["copied"])),
                    ("navigate", json!(["d"])),
                    ("select", json!([["a.txt"]])),
                ],
                r#"alert("hi"); confirm("sure?"); prompt("name?", #{ initial: "x" });
                   pick("kind", ["a", "b"]);
                   form(#{ title: "T", fields: [#{ name: "n", type: "text", label: "N", value: "1" }] });
                   progress(1, 2, "half"); status("working"); set_clipboard("copied");
                   navigate("d"); select(["a.txt"]);"#,
            ),
            vec![json!(true), json!("typed"), json!("b"), json!({ "n": "2" })],
        ),
        with(
            case(
                "show results",
                vec![("show_results", json!([{ "title": "Found", "columns": [], "rows": [] }]))],
                r#"show_results(#{ title: "Found", columns: [], rows: [] });"#,
            ),
            Setup::Results,
        ),
        // The error codes: the same code from both engines.
        failing(
            case(
                "NotFound",
                vec![("read_text", json!(["missing.txt"]))],
                r#"read_text("missing.txt");"#,
            ),
            "NotFound",
        ),
        failing(
            case(
                "PermissionDenied",
                vec![("read_text", json!(["/etc/hostname"]))],
                r#"read_text("/etc/hostname");"#,
            ),
            "PermissionDenied",
        ),
        failing(case("Conflict", vec![("mkdir", json!(["d"]))], r#"mkdir("d");"#), "Conflict"),
        failing(
            case("WrongKind", vec![("list", json!(["a.txt"]))], r#"list("a.txt");"#),
            "WrongKind",
        ),
        with(
            failing(
                case("Unsupported", vec![("confirm", json!(["?"]))], r#"confirm("?");"#),
                "Unsupported",
            ),
            Setup::NoDialogs,
        ),
        failing(
            case(
                "InvalidArgument",
                vec![("copy", json!([["a.txt"], "d", { "conflict": "bogus" }]))],
                r##"copy(["a.txt"], "d", #{ conflict: "bogus" });"##,
            ),
            "InvalidArgument",
        ),
        with(
            failing(
                case("Cancelled", vec![("confirm", json!(["?"]))], r#"confirm("?");"#),
                "Cancelled",
            ),
            Setup::DialogsCancel,
        ),
        with(
            failing(
                case("Failed", vec![("delete", json!([["a.txt"]]))], r#"delete(["a.txt"]);"#),
                "Failed",
            ),
            Setup::JobsFail,
        ),
        with(
            case(
                "functions of plugins",
                vec![
                    ("call_api", json!(["text.echo", [1, "b"]])),
                    ("call_api", json!(["text.echo"])),
                    ("call_api", json!(["text.echo@2", []])),
                ],
                r#"call_api("text.echo", [1, "b"]); call_api("text.echo"); call_api("text.echo@2", []);"#,
            ),
            Setup::Apis,
        ),
        with(
            case(
                "the answer of a function",
                vec![("reply", json!([{ "n": 7, "list": [true, null] }]))],
                "reply(#{ n: 7, list: [true, ()] });",
            ),
            Setup::Apis,
        ),
        failing(
            case(
                "a function needs permission",
                vec![("call_api", json!(["text.echo", []]))],
                r#"call_api("text.echo", []);"#,
            ),
            "PermissionDenied",
        ),
        failing(
            with(
                case(
                    "a function is named namespace.name",
                    vec![("call_api", json!(["echo", []]))],
                    r#"call_api("echo", []);"#,
                ),
                Setup::Apis,
            ),
            "InvalidArgument",
        ),
    ]
}

/// Answers every dialog with a cancellation.
struct Cancelling;
impl Ui for Cancelling {
    fn ask(&self, _: UiRequest) -> Result<Value, HostError> {
        Err(HostError::new("Cancelled", "the user closed it"))
    }
}

/// Fails every job.
struct FailingJobs;
impl Jobs for FailingJobs {
    fn run(&self, _: JobRequest) -> Result<JobReport, HostError> {
        Err(HostError::new("Failed", "the job failed on purpose"))
    }
}

/// Answers every function call with what it was asked, and keeps the calls.
#[derive(Default)]
struct EchoApis {
    calls: Mutex<Vec<Value>>,
}
impl pnxr_script::Apis for EchoApis {
    fn call(
        &self,
        name: &str,
        args: Vec<Value>,
        caller: &Permissions,
        depth: u32,
    ) -> Result<Value, HostError> {
        // The permissions the caller passes on are the ones it has.
        assert!(caller.check_api("text.echo").is_ok());
        let call = json!({ "name": name, "args": args, "depth": depth });
        self.calls.lock().unwrap().push(call.clone());
        Ok(call)
    }
}

/// What a run left behind.
#[derive(Debug, PartialEq)]
struct Outcome {
    api_calls: Vec<Value>,
    reply: Option<Value>,
    files: BTreeMap<String, Vec<u8>>,
    printed: Vec<String>,
    asked: Vec<Value>,
    error: Option<String>,
}

fn fixture(root: &Path) {
    fs::create_dir_all(root.join("d")).unwrap();
    fs::create_dir_all(root.join("m")).unwrap();
    fs::write(root.join("a.txt"), "alpha\n").unwrap();
    fs::write(root.join("d/x.txt"), "x").unwrap();
    image::RgbImage::from_fn(16, 16, |x, y| image::Rgb([(x * 16) as u8, (y * 16) as u8, 90]))
        .save(root.join("pic.png"))
        .unwrap();
}

fn tree(root: &Path, at: &Path, into: &mut BTreeMap<String, Vec<u8>>) {
    for entry in fs::read_dir(at).unwrap().flatten() {
        let path = entry.path();
        let name = path.strip_prefix(root).unwrap().display().to_string();
        if path.is_dir() {
            into.insert(format!("{name}/"), Vec::new());
            tree(root, &path, into);
        } else if name != "store.json" {
            into.insert(name, fs::read(&path).unwrap());
        }
    }
}

#[derive(Clone, Copy)]
enum Engine {
    Rhai,
    Wasm,
}

/// A WASM module that sends `ops` in order and returns the answer of the
/// last one (so the run fails with its error code).
fn module(ops: &[(&str, Value)]) -> Vec<u8> {
    let mut data = Vec::new();
    let mut spans = Vec::new();
    for (op, args) in ops {
        let request = json!({ "op": op, "args": args }).to_string();
        spans.push((1024 + data.len(), request.len()));
        data.extend_from_slice(request.as_bytes());
    }
    let escaped: String = data.iter().map(|b| format!("\\{b:02x}")).collect();
    let mut body = String::new();
    for (i, (at, len)) in spans.iter().enumerate() {
        let call = format!("(call $call (i32.const {at}) (i32.const {len}))");
        body.push_str(&if i + 1 == spans.len() { call } else { format!("(drop {call})") });
    }
    if spans.is_empty() {
        body.push_str("(i64.const 0)");
    }
    let source = format!(
        r#"(module
  (import "pnxr" "call" (func $call (param i32 i32) (result i64)))
  (memory (export "memory") 2 64)
  (global $top (mut i32) (i32.const 8192))
  (data (i32.const 1024) "{escaped}")
  (func (export "pnxr_alloc") (param $len i32) (result i32)
    (local $p i32)
    (local.set $p (global.get $top))
    (global.set $top (i32.add (global.get $top) (local.get $len)))
    (local.get $p))
  (func (export "pnxr_free") (param i32 i32))
  (func (export "pnxr_abi") (result i32) (i32.const 2))
  (func (export "pnxr_entry") (param $ptr i32) (param $len i32) (result i64)
    {body}))"#
    );
    wat::parse_str(source).unwrap()
}

async fn run(case: &Case, engine: Engine) -> Outcome {
    let dir = tempfile::tempdir().unwrap();
    let root = fs::canonicalize(dir.path()).unwrap();
    fixture(&root);
    let printed = Arc::new(Mutex::new(Vec::<String>::new()));
    let sink = printed.clone();
    let output: pnxr_script::Output = Arc::new(move |l| sink.lock().unwrap().push(l.to_owned()));
    let mut permissions = Permissions::none();
    let folder = VfsPath::from_local(&root).unwrap();
    permissions.allow_read(folder.clone()).allow_write(folder);
    match case.setup {
        Setup::Run => {
            permissions.allow_run("true");
        }
        Setup::Network => {
            permissions.allow_network("127.0.0.1");
        }
        Setup::Apis => {
            permissions.allow_api("text.*");
        }
        _ => {}
    }
    let mut options = ScriptOptions::new(
        Arc::new(pnxr_providers::default_registry()),
        root.clone(),
        permissions,
        output,
    );
    let scripted = Arc::new(Scripted::new(case.answers.clone()));
    options.ui = match case.setup {
        Setup::NoDialogs => None,
        Setup::DialogsCancel => Some(Arc::new(Cancelling)),
        _ => Some(scripted.clone()),
    };
    if case.setup == Setup::JobsFail {
        options.jobs = Some(Arc::new(FailingJobs));
    }
    options.store = Some(root.join("store.json"));
    let echo = Arc::new(EchoApis::default());
    options.apis = Some(echo.clone());
    let reply = options.reply.clone();
    let mut invocation = Invocation::new("go", None, None, &[]);
    invocation.results = case.setup == Setup::Results;
    options.invocation = Some(invocation.clone());
    let result: Result<(), ScriptError> = match engine {
        Engine::Rhai => pnxr_script::run("case.rhai", case.rhai, options).await,
        Engine::Wasm => {
            let entry = pnxr_wasm::command_entry("go", Some(&invocation));
            pnxr_wasm::run(module(&case.ops), entry, options).await
        }
    };
    let mut files = BTreeMap::new();
    tree(&root, &root, &mut files);
    let printed = printed.lock().unwrap().clone();
    let api_calls = echo.calls.lock().unwrap().clone();
    let reply = reply.lock().unwrap().clone();
    Outcome {
        api_calls,
        reply,
        files,
        printed,
        asked: scripted.asked(),
        error: result.err().map(|e| e.to_string()),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn every_engine_gives_the_same_results() {
    for case in cases() {
        let rhai = run(&case, Engine::Rhai).await;
        let wasm = run(&case, Engine::Wasm).await;
        match case.error {
            Some(code) => {
                for (engine, outcome) in [("rhai", &rhai), ("wasm", &wasm)] {
                    let error = outcome.error.clone().unwrap_or_default();
                    let wanted = if code == "Failed" { "failed on purpose" } else { code };
                    assert!(error.contains(wanted), "{} on {engine}: {error:?}", case.name);
                }
            }
            None => {
                for (engine, outcome) in [("rhai", &rhai), ("wasm", &wasm)] {
                    assert_eq!(outcome.error, None, "{} on {engine}", case.name);
                }
            }
        }
        assert_eq!(rhai.files, wasm.files, "{}: files differ", case.name);
        assert_eq!(rhai.printed, wasm.printed, "{}: printed lines differ", case.name);
        assert_eq!(rhai.asked, wasm.asked, "{}: dialogs differ", case.name);
        assert_eq!(rhai.api_calls, wasm.api_calls, "{}: function calls differ", case.name);
        assert_eq!(rhai.reply, wasm.reply, "{}: replies differ", case.name);
    }
}

/// Every operation and every error code of the spec is in a case.
#[test]
fn the_cases_cover_the_whole_spec() {
    let spec = pnxr_api::spec();
    let cases = cases();
    let used: std::collections::BTreeSet<String> =
        cases.iter().flat_map(|c| c.ops.iter().map(|(op, _)| (*op).to_owned())).collect();
    let missing: Vec<String> = spec
        .operation_names()
        .into_iter()
        .map(pnxr_api::snake_case)
        .filter(|name| !used.contains(name))
        .collect();
    assert!(missing.is_empty(), "no case runs these operations on both engines: {missing:?}");
    let codes: std::collections::BTreeSet<&str> = cases.iter().filter_map(|c| c.error).collect();
    let missing: Vec<&str> =
        spec.error_codes().into_iter().filter(|c| !codes.contains(c)).collect();
    assert!(missing.is_empty(), "no case fails with these codes: {missing:?}");
}
