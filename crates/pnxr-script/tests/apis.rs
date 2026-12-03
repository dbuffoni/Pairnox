//! Functions that plugins provide (ADR 0070), end to end: a plugin calls a
//! function of another plugin, on Rhai and on WASM, with the permissions,
//! versions and limits the spec promises.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use pnxr_script::apis::ApiSetup;
use pnxr_script::plugin::{self, Context, Grants, Plugin};
use pnxr_vfs::VfsPath;
use serde_json::json;
use tempfile::TempDir;

struct World {
    _dir: TempDir,
    root: PathBuf,
}

impl World {
    fn new() -> Self {
        let dir = TempDir::new().unwrap();
        let root = fs::canonicalize(dir.path()).unwrap();
        for folder in ["plugins", "left", "right"] {
            fs::create_dir(root.join(folder)).unwrap();
        }
        fs::write(root.join("left/a.txt"), "a").unwrap();
        fs::write(root.join("left/b.txt"), "b").unwrap();
        fs::write(root.join("right/c.txt"), "c").unwrap();
        World { _dir: dir, root }
    }

    fn path(&self, relative: &str) -> PathBuf {
        self.root.join(relative)
    }

    /// Installs a Rhai plugin and allows it.
    fn plugin(&self, name: &str, manifest: serde_json::Value, main: &str) -> Plugin {
        let dir = self.path("plugins").join(name);
        fs::create_dir_all(&dir).unwrap();
        let mut manifest = manifest;
        manifest["name"] = json!(name);
        manifest["version"] = json!("1.0.0");
        manifest["api"] = json!(2);
        fs::write(dir.join("plugin.json"), manifest.to_string()).unwrap();
        fs::write(dir.join("main.rhai"), main).unwrap();
        self.allow(&dir)
    }

    /// Installs a WASM plugin made from WAT text, and allows it.
    fn wasm_plugin(&self, name: &str, mut manifest: serde_json::Value, wat: &str) -> Plugin {
        let dir = self.path("plugins").join(name);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("main.wasm"), wat::parse_str(wat).unwrap()).unwrap();
        let sha =
            pnxr_hash::hash_local_file(&dir.join("main.wasm"), pnxr_vfs::HashAlgorithm::Sha256)
                .unwrap();
        manifest["name"] = json!(name);
        manifest["version"] = json!("1.0.0");
        manifest["api"] = json!(2);
        manifest["main"] = json!("main.wasm");
        manifest["sha256"] = json!(sha);
        fs::write(dir.join("plugin.json"), manifest.to_string()).unwrap();
        self.allow(&dir)
    }

    fn allow(&self, dir: &Path) -> Plugin {
        let plugin = Plugin::load(dir).unwrap();
        let mut grants = Grants::load(&self.path("grants.json")).unwrap();
        grants.grant(&plugin).unwrap();
        plugin
    }

    fn context(&self) -> Context {
        let local = |p: PathBuf| VfsPath::from_local(p).unwrap();
        Context {
            panel: Some(local(self.path("left"))),
            other: Some(local(self.path("right"))),
            apis: Some(ApiSetup {
                plugins_dir: self.path("plugins"),
                grants_file: self.path("grants.json"),
            }),
            ..Context::default()
        }
    }
}

async fn run(plugin: &Plugin, command: &str, context: &Context) -> Result<Vec<String>, String> {
    let printed = Arc::new(Mutex::new(Vec::new()));
    let sink = printed.clone();
    let output: pnxr_script::Output =
        Arc::new(move |line| sink.lock().unwrap().push(line.to_owned()));
    let registry = Arc::new(pnxr_providers::default_registry());
    plugin.run(command, context, registry, output).await.map_err(|e| e.to_string())?;
    let lines = printed.lock().unwrap().clone();
    Ok(lines)
}

/// Provides `files.count(folder)`: how many entries a folder has.
fn counter(w: &World) -> Plugin {
    w.plugin(
        "counter",
        json!({
            "apis": [
                { "name": "files.count", "args": [{ "name": "folder", "type": "string" }],
                  "returns": "int", "version": 2 },
                { "name": "files.shout",
                  "args": [{ "name": "text", "type": "string" }, { "name": "times", "type": "int", "optional": true }] }
            ],
            "permissions": { "read": ["$PANEL", "$OTHER"] }
        }),
        r#"
        if context.command == "api:files.count" {
            reply(list(context.api.args[0]).len());
        } else {
            let times = if context.api.args.len() > 1 { context.api.args[1] } else { 1 };
            for i in 0..times { log(context.api.args[0].to_upper()); }
        }
        "#,
    )
}

fn caller(w: &World, apis: serde_json::Value, read: serde_json::Value, main: &str) -> Plugin {
    w.plugin(
        "caller",
        json!({
            "commands": [{ "id": "go", "title": "Go", "short": "Go" }],
            "permissions": { "read": read, "apis": apis }
        }),
        main,
    )
}

#[tokio::test]
async fn a_rhai_plugin_calls_a_function_of_another_plugin() {
    let w = World::new();
    counter(&w);
    let c = caller(
        &w,
        json!(["files.*"]),
        json!(["$PANEL", "$OTHER"]),
        r#"
        log(`${call_api("files.count", [context.panel])}`);
        log(`${call_api("files.count@2", [context.other])}`);
        call_api("files.shout", ["hi", 2]);
        call_api("files.shout", ["one"]);
        "#,
    );
    assert_eq!(run(&c, "go", &w.context()).await.unwrap(), ["2", "1", "HI", "HI", "ONE"]);
}

#[tokio::test]
async fn the_function_reaches_only_what_the_caller_may_reach_too() {
    let w = World::new();
    counter(&w);
    // The counter may read both panels; this caller only the active one.
    let c = caller(
        &w,
        json!(["files.count"]),
        json!(["$PANEL"]),
        r#"
        log(`${call_api("files.count", [context.panel])}`);
        try { call_api("files.count", [context.other]); } catch (e) { log(e.code); log(e.message); }
        "#,
    );
    let lines = run(&c, "go", &w.context()).await.unwrap();
    assert_eq!(lines[..2], ["2", "Failed"]);
    assert!(lines[2].contains("permission"), "{lines:?}");
}

#[tokio::test]
async fn a_plugin_must_declare_the_functions_it_calls() {
    let w = World::new();
    counter(&w);
    let c = caller(
        &w,
        json!(["text.stats"]),
        json!(["$PANEL"]),
        r#"try { call_api("files.count", [context.panel]); } catch (e) { log(e.code); }"#,
    );
    assert_eq!(run(&c, "go", &w.context()).await.unwrap(), ["PermissionDenied"]);
    // The check of the plugin says so before it ever runs.
    let source = fs::read_to_string(c.dir.join("main.rhai")).unwrap();
    let problems = pnxr_api::check_api_calls(
        pnxr_api::spec(),
        Some(2),
        &c.manifest.permissions.apis,
        &pnxr_api::api_calls_in_rhai(&source),
    );
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].contains("files.count") && problems[0].contains("apis"), "{problems:?}");
}

#[tokio::test]
async fn the_provider_must_be_allowed_by_the_user_and_installed() {
    let w = World::new();
    let provider = counter(&w);
    let c = caller(
        &w,
        json!(["files.*", "nothing.*"]),
        json!(["$PANEL"]),
        r#"
        try { call_api("nothing.here", []); } catch (e) { log(e.code); }
        try { call_api("files.count", [context.panel]); } catch (e) { log(e.code); log(e.message); }
        "#,
    );
    Grants::load(&w.path("grants.json")).unwrap().revoke(provider.name()).unwrap();
    let lines = run(&c, "go", &w.context()).await.unwrap();
    assert_eq!(lines[..2], ["NotFound", "PermissionDenied"]);
    assert!(lines[2].contains("not allowed"), "{lines:?}");
}

#[tokio::test]
async fn versions_and_arguments_are_checked() {
    let w = World::new();
    counter(&w);
    let c = caller(
        &w,
        json!(["files.*"]),
        json!(["$PANEL"]),
        r#"
        try { call_api("files.count@3", [context.panel]); } catch (e) { log(e.code); }
        try { call_api("files.count", []); } catch (e) { log(e.code); }
        try { call_api("files.shout", ["a", 1, 2]); } catch (e) { log(e.code); }
        try { call_api("files", []); } catch (e) { log(e.code); }
        "#,
    );
    assert_eq!(
        run(&c, "go", &w.context()).await.unwrap(),
        ["Unsupported", "InvalidArgument", "InvalidArgument", "InvalidArgument"]
    );
}

#[tokio::test]
async fn functions_may_not_call_each_other_forever() {
    let w = World::new();
    w.plugin(
        "again",
        json!({
            "commands": [{ "id": "go", "title": "Go", "short": "Go" }],
            "apis": [{ "name": "loop.again" }],
            "permissions": { "apis": ["loop.again"] }
        }),
        r#"call_api("loop.again", []);"#,
    );
    let again = Plugin::load(&w.path("plugins/again")).unwrap();
    let error = run(&again, "go", &w.context()).await.unwrap_err();
    assert!(error.contains("deep"), "{error}");
}

/// A module that sends one request and ends.
fn module(request: serde_json::Value) -> String {
    let text = request.to_string();
    let escaped: String = text.bytes().map(|b| format!("\\{b:02x}")).collect();
    format!(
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
    (call $call (i32.const 1024) (i32.const {len}))))"#,
        len = text.len()
    )
}

#[tokio::test]
async fn a_wasm_plugin_provides_a_function_a_rhai_plugin_calls() {
    let w = World::new();
    w.wasm_plugin(
        "seven",
        json!({ "apis": [{ "name": "num.seven", "returns": "map" }] }),
        &module(json!({ "op": "reply", "args": [{ "n": 7 }] })),
    );
    let c = caller(
        &w,
        json!(["num.seven"]),
        json!([]),
        r#"let r = call_api("num.seven", []); log(`${r.n}`);"#,
    );
    assert_eq!(run(&c, "go", &w.context()).await.unwrap(), ["7"]);
}

#[tokio::test]
async fn a_wasm_plugin_calls_a_function_a_rhai_plugin_provides() {
    let w = World::new();
    counter(&w);
    let c = w.wasm_plugin(
        "wasm-caller",
        json!({
            "commands": [{ "id": "go", "title": "Go", "short": "Go" }],
            "permissions": { "apis": ["files.shout"] }
        }),
        &module(json!({ "op": "call_api", "args": ["files.shout", ["from wasm"]] })),
    );
    assert_eq!(run(&c, "go", &w.context()).await.unwrap(), ["FROM WASM"]);
}

#[tokio::test]
async fn a_wasm_plugin_that_did_not_ask_for_the_function_is_refused() {
    let w = World::new();
    counter(&w);
    let c = w.wasm_plugin(
        "wasm-caller",
        json!({
            "commands": [{ "id": "go", "title": "Go", "short": "Go" }],
            "permissions": { "apis": ["files.count"] }
        }),
        &module(json!({ "op": "call_api", "args": ["files.shout", ["x"]] })),
    );
    let error = run(&c, "go", &w.context()).await.unwrap_err();
    assert!(error.contains("PermissionDenied"), "{error}");
}

#[test]
fn the_manifest_is_checked_when_it_loads_and_against_the_spec() {
    let w = World::new();
    let bad = |apis: serde_json::Value| {
        let dir = w.path("plugins/bad");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("plugin.json"),
            json!({ "name": "bad", "version": "1", "api": 2, "apis": apis }).to_string(),
        )
        .unwrap();
        fs::write(dir.join("main.rhai"), "").unwrap();
        Plugin::load(&dir)
    };
    assert!(bad(json!([{ "name": "nodot" }])).is_err());
    assert!(bad(json!([{ "name": "a.b" }, { "name": "a.b" }])).is_err());
    // The standard namespace `text` has a contract.
    let stats = |args: serde_json::Value, returns: &str| {
        bad(json!([{ "name": "text.stats", "args": args, "returns": returns }]))
            .unwrap()
            .check_api()
            .unwrap()
    };
    let path = json!([{ "name": "path", "type": "string" }]);
    assert!(stats(path.clone(), "TextStats").is_empty());
    assert!(stats(path.clone(), "int")[0].contains("returns"));
    assert!(stats(json!([]), "TextStats")[0].contains("arguments"));
    let other = bad(json!([{ "name": "text.nothing" }])).unwrap().check_api().unwrap();
    assert!(other[0].contains("not in the standard namespace"), "{other:?}");
    let reserved = bad(json!([{ "name": "pnxr.x" }])).unwrap().check_api().unwrap();
    assert!(reserved[0].contains("reserved"), "{reserved:?}");
    // A namespace the spec does not know is free.
    assert!(bad(json!([{ "name": "mine.anything" }])).unwrap().check_api().unwrap().is_empty());
    let _ = plugin::discover(&w.path("plugins"));
}
