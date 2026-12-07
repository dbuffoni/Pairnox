//! `pnxr ai new` against a fake Claude API: it asks, tests with `pnxr test`,
//! sends the report back when the test fails, and saves what passes.
#![cfg(feature = "ai")]

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use assert_cmd::Command;
use predicates::prelude::PredicateBooleanExt;
use predicates::str::contains;
use serde_json::{Value, json};
use tempfile::TempDir;

/// The requests the fake API got: headers and JSON body.
type Seen = Arc<Mutex<Vec<(String, Value)>>>;

/// A server that answers each request with the next of `answers` (the
/// text Claude would write); returns its URL and the requests it got.
fn fake_api(answers: Vec<Value>) -> (String, Seen) {
    serve(answers, false)
}

/// The same for the OpenAI chat API (OpenRouter, local servers).
fn fake_openai(answers: Vec<Value>) -> (String, Seen) {
    serve(answers, true)
}

fn serve(answers: Vec<Value>, openai: bool) -> (String, Seen) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let seen: Seen = Arc::default();
    let record = seen.clone();
    std::thread::spawn(move || {
        for (answer, stream) in answers.into_iter().zip(listener.incoming()) {
            let mut stream = stream.unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let (mut headers, mut length) = (String::new(), 0);
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if line == "\r\n" {
                    break;
                }
                if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = value.trim().parse().unwrap();
                }
                headers.push_str(&line);
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            record.lock().unwrap().push((headers, serde_json::from_slice(&body).unwrap()));
            let reply = if openai {
                json!({
                    "id": "chat_1", "object": "chat.completion",
                    "choices": [{ "index": 0, "finish_reason": "stop",
                        "message": { "role": "assistant", "content": answer.to_string() } }]
                })
            } else {
                json!({
                    "id": "msg_1", "type": "message", "role": "assistant",
                    "model": "claude-opus-5-5", "stop_reason": "end_turn",
                    "content": [
                        { "type": "thinking", "thinking": "", "signature": "sig" },
                        { "type": "text", "text": answer.to_string() }
                    ]
                })
            }
            .to_string();
            let response = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\
                 connection: close\r\n\r\n{reply}",
                reply.len()
            );
            stream.write_all(response.as_bytes()).unwrap();
        }
    });
    (url, seen)
}

fn pnxr(dir: &TempDir, url: &str) -> Command {
    let mut command = Command::cargo_bin("pnxr").unwrap();
    command
        .current_dir(dir.path())
        .env("PNXR_CONFIG_DIR", dir.path().join("config"))
        .env("PNXR_DATA_DIR", dir.path().join("data"))
        .env("PNXR_AI_URL", url)
        .env("ANTHROPIC_API_KEY", "test-key");
    command
}

#[test]
fn a_failing_script_is_fixed_then_saved() {
    let broken = json!({
        "summary": "Removes empty files.",
        "files": [{ "path": "remove-empty.rhai", "content": "throw \"not yet\";" }]
    });
    let fixed = json!({
        "summary": "Removes empty files.",
        "files": [{ "path": "remove-empty.rhai", "content": r#"
            let folder = if args.len() > 0 { dir(args[0]) } else { panel };
            for f in folder.files() {
              if f.size == 0 { f.remove(); }
            }
            log("done");
        "# }]
    });
    let (url, seen) = fake_api(vec![broken, fixed]);
    let dir = TempDir::new().unwrap();
    pnxr(&dir, &url).args(["ai", "new", "remove", "empty", "files"]).assert().success().stdout(
        contains("try 2 of 3")
            .and(contains("Removes empty files."))
            .and(contains("removed panel/empty.log"))
            .and(contains("(F9, Scripts)")),
    );
    assert!(dir.path().join("data/scripts/remove-empty.rhai").exists());

    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 2);
    let (headers, first) = &seen[0];
    assert!(headers.contains("x-api-key: test-key"), "{headers}");
    assert!(headers.contains("anthropic-version: 2026-10-21"), "{headers}");
    assert_eq!(first["model"], "claude-opus-5-5");
    assert_eq!(first["fallbacks"], "default");
    assert_eq!(first["output_config"]["format"]["type"], "json_schema");
    assert!(first["messages"][0]["content"].as_str().unwrap().contains("remove empty files"));
    assert!(first["system"].as_str().unwrap().contains("Pairnox scripting API"));
    // The second request carries Claude's first answer unchanged and the
    // failed test report.
    let messages = seen[1].1["messages"].as_array().unwrap();
    assert_eq!(messages.len(), 3);
    assert_eq!(messages[1]["content"][0]["signature"], "sig");
    assert!(messages[2]["content"].as_str().unwrap().contains("not yet"));

    // The same name again is refused unless --force.
    let again = json!({
        "summary": "s",
        "files": [{ "path": "remove-empty.rhai", "content": "log(\"x\");" }]
    });
    let (url, _) = fake_api(vec![again]);
    pnxr(&dir, &url)
        .args(["ai", "new", "--tries", "1", "again"])
        .assert()
        .failure()
        .stderr(contains("--force"));
}

#[test]
fn without_a_key_it_says_how_to_add_one() {
    let dir = TempDir::new().unwrap();
    let mut command = pnxr(&dir, "http://127.0.0.1:9");
    command.env_remove("ANTHROPIC_API_KEY");
    command.args(["ai", "new", "x"]).assert().failure().stderr(contains("pnxr ai key"));
    pnxr(&dir, "http://127.0.0.1:9")
        .env_remove("ANTHROPIC_API_KEY")
        .args(["ai", "key"])
        .write_stdin("saved-key\n")
        .assert()
        .success();
    let saved = fs::read_to_string(dir.path().join("config/anthropic-api-key")).unwrap();
    assert_eq!(saved, "saved-key");
}

#[test]
fn plugins_are_installed_when_they_pass() {
    let plugin = json!({
        "summary": "Counts the selection.",
        "files": [
            { "path": "plugin.json", "content": r#"{ "name": "count-selected", "version": "1.0.0",
                "commands": [{ "id": "count", "title": "Count selected", "category": "Select" }],
                "permissions": { "read": ["$SELECTION"] } }"# },
            { "path": "main.rhai", "content": "log(`${context.selection.len()} selected`);" }
        ]
    });
    let (url, _) = fake_api(vec![plugin]);
    let dir = TempDir::new().unwrap();
    pnxr(&dir, &url)
        .args(["ai", "new", "--plugin", "count", "the", "selection"])
        .assert()
        .success()
        .stdout(contains("5 selected").and(contains("installed plugin count-selected")));
    assert!(dir.path().join("data/plugins/count-selected/plugin.json").exists());
}

/// A plugin draft that uses more than it asked for is sent back with what the
/// API check found, and the fixed one is installed (the same check every
/// engine's plugin goes through).
#[test]
fn a_plugin_that_asks_for_too_little_is_fixed_by_the_api_check() {
    let draft = |permissions: &str| {
        json!({
            "summary": "Writes a note.",
            "files": [
                { "path": "plugin.json", "content": format!(r#"{{ "name": "note-writer", "version": "1.0.0",
                    "commands": [{{ "id": "note", "title": "Write a note", "category": "Files" }}],
                    "permissions": {permissions} }}"#) },
                { "path": "main.rhai", "content": "write_text(join(context.panel, \"note.txt\"), \"hi\"); log(\"written\");" }
            ]
        })
    };
    let (url, seen) =
        fake_api(vec![draft(r#"{ "read": ["$PANEL"] }"#), draft(r#"{ "write": ["$PANEL"] }"#)]);
    let dir = TempDir::new().unwrap();
    pnxr(&dir, &url)
        .args(["ai", "new", "--plugin", "write", "a", "note"])
        .assert()
        .success()
        .stdout(contains("try 2 of 3").and(contains("installed plugin note-writer")));
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 2);
    let report = seen[1].1["messages"].as_array().unwrap().last().unwrap()["content"].to_string();
    assert!(report.contains("write_text"), "the report names the call: {report}");
}

/// `pnxr ai rename` asks for a rule, checks it on the files, sends the error
/// back when it fails, and prints the rule and the new names.
#[test]
fn rename_rules_are_written_and_checked() {
    let rule = |template: &str| {
        json!({
            "explanation": "Puts the year first.", "template": template,
            "find": "^(.*)_(\\d{4})$", "replace": "${2}_$1", "regex": true, "case": "Lower",
            "counter_start": 1, "counter_step": 1, "counter_width": 1
        })
    };
    let (url, seen) = fake_api(vec![rule("[Q][X]"), rule("[N][X]")]);
    let dir = TempDir::new().unwrap();
    fs::write(dir.path().join("Trip_2024.JPG"), "x").unwrap();
    fs::write(dir.path().join("Party_2023.JPG"), "x").unwrap();
    let output = pnxr(&dir, &url)
        .args(["ai", "rename", "--json", "year first", "Trip_2024.JPG", "Party_2023.JPG"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let report: Value = serde_json::from_slice(&output).unwrap();
    assert_eq!(report["names"], json!(["trip_2024.jpg", "party_2023.jpg"]));
    assert_eq!(report["rule"]["template"], "[N][X]");
    assert_eq!(report["conflicts"], json!([]));
    assert!(dir.path().join("Trip_2024.JPG").exists(), "nothing is renamed");

    let seen = seen.lock().unwrap();
    let first = &seen[0].1;
    assert!(first["messages"][0]["content"].as_str().unwrap().contains("Trip_2024.JPG"));
    assert_eq!(first["output_config"]["format"]["schema"]["required"][1], "template");
    let retry = seen[1].1["messages"][2]["content"].as_str().unwrap();
    assert!(retry.contains("fails"), "{retry}");
}

/// A provider added in Settings (an OpenAI-compatible server) is used with
/// its own address, model and key, and the answer is read from its reply.
#[test]
fn an_openai_compatible_provider_writes_a_script() {
    let script = json!({
        "summary": "Prints hello.",
        "files": [{ "path": "hello.rhai", "content": "log(\"hello\");" }]
    });
    let (url, seen) = fake_openai(vec![script]);
    let dir = TempDir::new().unwrap();
    fs::create_dir_all(dir.path().join("config")).unwrap();
    fs::write(
        dir.path().join("config/config.toml"),
        "[ai]\ndefault = \"router\"\n\n[[ai.providers]]\nname = \"router\"\nkind = \"openai\"\n\
         base_url = \"http://unused.invalid/v1\"\nmodel = \"vendor/some-model\"\n\
         key_env = \"PNXR_TEST_ROUTER_KEY\"\n",
    )
    .unwrap();
    pnxr(&dir, &url)
        .env("PNXR_TEST_ROUTER_KEY", "router-key")
        .env_remove("ANTHROPIC_API_KEY")
        .args(["ai", "new", "say", "hello"])
        .assert()
        .success()
        .stdout(contains("asking vendor/some-model").and(contains("Prints hello.")));
    assert!(dir.path().join("data/scripts/hello.rhai").exists());
    let seen = seen.lock().unwrap();
    let (headers, body) = &seen[0];
    assert!(headers.starts_with("POST /chat/completions"), "{headers}");
    assert!(headers.contains("authorization: Bearer router-key"), "{headers}");
    assert_eq!(body["model"], "vendor/some-model");
    assert_eq!(body["messages"][0]["role"], "system");
    assert_eq!(body["response_format"]["type"], "json_object");
}

#[test]
fn providers_are_listed_with_their_keys() {
    let dir = TempDir::new().unwrap();
    pnxr(&dir, "http://127.0.0.1:9")
        .env_remove("ANTHROPIC_API_KEY")
        .args(["ai", "providers"])
        .assert()
        .success()
        .stdout(contains("anthropic").and(contains("no key")));
    pnxr(&dir, "http://127.0.0.1:9")
        .args(["ai", "providers"])
        .assert()
        .success()
        .stdout(contains("ANTHROPIC_API_KEY"));
}

/// `pnxr ai mask` fills the Select by mask form, sends an invalid mask back
/// to Claude, and counts the matches on the names.
#[test]
fn mask_forms_are_written_and_checked() {
    let answer = |mask: &str| {
        json!({
            "explanation": "The pictures.", "action": "Select", "mask": mask,
            "regex": true, "case": false, "files": true, "folders": false
        })
    };
    let (url, seen) = fake_api(vec![answer("(\\.jpg"), answer("\\.(jpg|png)$")]);
    let dir = TempDir::new().unwrap();
    let output = pnxr(&dir, &url)
        .args(["ai", "mask", "--json", "pictures", "a.jpg", "b.png", "c.txt"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let report: Value = serde_json::from_slice(&output).unwrap();
    assert_eq!(report["mask"], "\\.(jpg|png)$");
    assert_eq!((report["matches"].as_u64(), report["total"].as_u64()), (Some(2), Some(3)));
    assert_eq!(report["regex"], true);
    let seen = seen.lock().unwrap();
    assert!(seen[0].1["messages"][0]["content"].as_str().unwrap().contains("c.txt"));
    assert!(seen[1].1["messages"][2]["content"].as_str().unwrap().contains("not valid"));
}

#[test]
fn templates_are_written_and_checked() {
    let answer =
        |template: &str| json!({ "explanation": "Numbered photos.", "template": template });
    let (url, seen) = fake_api(vec![answer("{nam}"), answer("photo-{counter:3}.{ext lower}")]);
    let dir = TempDir::new().unwrap();
    let output = pnxr(&dir, &url)
        .args([
            "ai",
            "template",
            "--json",
            "--current",
            "{name}.{ext}",
            "number the photos",
            "IMG_1.JPG",
            "IMG_2.JPG",
        ])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let report: Value = serde_json::from_slice(&output).unwrap();
    assert_eq!(report["template"], "photo-{counter:3}.{ext lower}");
    let seen = seen.lock().unwrap();
    let first = seen[0].1["messages"][0]["content"].as_str().unwrap();
    assert!(first.contains("IMG_2.JPG") && first.contains("{name}.{ext}"), "{first}");
    assert!(seen[1].1["messages"][2]["content"].as_str().unwrap().contains("not valid"));
}

#[test]
fn searches_are_filled_and_checked() {
    let answer = |size: &str| {
        json!({
            "explanation": "Big logs.", "name": "*.log", "name_regex": false,
            "content": "error", "content_regex": false, "size_from": size, "size_to": "",
            "newer": "7d", "older": "", "subfolders": false, "case": true, "archives": false,
        })
    };
    let (url, seen) = fake_api(vec![answer("lots"), answer("10k")]);
    let dir = TempDir::new().unwrap();
    let output = pnxr(&dir, &url)
        .args(["ai", "search", "--json", "--current", "{}", "big error logs this week", "a.log"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let report: Value = serde_json::from_slice(&output).unwrap();
    assert_eq!(report["size_from"], "10k");
    assert_eq!((report["subfolders"].clone(), report["case"].clone()), (json!(false), json!(true)));
    let seen = seen.lock().unwrap();
    assert!(seen[0].1["messages"][0]["content"].as_str().unwrap().contains("a.log"));
    assert!(seen[1].1["messages"][2]["content"].as_str().unwrap().contains("not a size"));
}

#[test]
fn a_draft_prints_json_and_saves_nothing() {
    let answer = json!({
        "summary": "Prints the names.",
        "files": [{ "path": "names.rhai", "content": "let n = 1 + 1;\nlog(`${n}`);" }]
    });
    let (url, _) = fake_api(vec![answer]);
    let dir = TempDir::new().unwrap();
    let out = pnxr(&dir, &url).args(["ai", "new", "--draft", "print", "names"]).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let line = text.lines().rev().find(|l| l.trim_start().starts_with('{')).unwrap_or(&text);
    let value: Value = serde_json::from_str(line).unwrap_or_else(|e| panic!("{e}: {text}"));
    assert_eq!(value["name"], "names.rhai");
    assert!(value["code"].as_str().unwrap().contains("log("));
    assert!(!dir.path().join("data/scripts/names.rhai").exists());
}

#[test]
fn a_draft_can_say_the_job_is_not_a_script() {
    let answer = json!({
        "summary": "",
        "files": [],
        "unsupported": "Scripts cannot open windows.",
        "alternative": "Use a plugin."
    });
    let (url, _) = fake_api(vec![answer]);
    let dir = TempDir::new().unwrap();
    pnxr(&dir, &url)
        .args(["ai", "new", "--draft", "show", "a", "window"])
        .assert()
        .success()
        .stdout(contains("unsupported").and(contains("Use a plugin.")));
}

/// A script written as a fixture: what a model would answer.
fn script_answer(content: &str) -> Value {
    json!({ "summary": "A fixture.", "files": [{ "path": "fixture.rhai", "content": content }] })
}

/// Every try fails: it asks exactly `--tries` times, each request carries the
/// error of the one before, nothing is saved, and the drafts are kept.
#[test]
fn it_gives_up_after_the_tries_and_keeps_the_drafts() {
    let answers = vec![
        script_answer("throw \"first problem\";"),
        script_answer("throw \"second problem\";"),
        script_answer("throw \"third problem\";"),
    ];
    let (url, seen) = fake_api(answers);
    let dir = TempDir::new().unwrap();
    pnxr(&dir, &url)
        .args(["ai", "new", "--tries", "3", "never", "works"])
        .assert()
        .failure()
        .stdout(contains("try 3 of 3"))
        .stderr(
            contains("no version passed `pnxr test` in 3 tries").and(contains("the drafts are in")),
        );
    assert!(!dir.path().join("data/scripts/fixture.rhai").exists());
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 3, "no fourth request");
    let report =
        |n: usize| seen[n].1["messages"].as_array().unwrap().last().unwrap()["content"].to_string();
    assert!(report(1).contains("first problem"), "{}", report(1));
    assert!(report(2).contains("second problem"), "{}", report(2));
    // The conversation grows by the answer and the report each round.
    assert_eq!(seen[2].1["messages"].as_array().unwrap().len(), 5);
}

/// The last of three tries is the one that passes: bounded retries are enough.
#[test]
fn it_saves_a_script_that_passes_on_the_last_try() {
    let answers = vec![
        script_answer("throw \"one\";"),
        script_answer("this is not rhai ((("),
        script_answer("log(\"finally\");"),
    ];
    let (url, seen) = fake_api(answers);
    let dir = TempDir::new().unwrap();
    pnxr(&dir, &url)
        .args(["ai", "new", "--tries", "3", "eventually"])
        .assert()
        .success()
        .stdout(contains("try 3 of 3").and(contains("saved")));
    assert!(dir.path().join("data/scripts/fixture.rhai").exists());
    assert_eq!(seen.lock().unwrap().len(), 3);
}

/// An answer with the wrong files is sent back with the reason, and
/// counts as one of the tries.
#[test]
fn an_answer_with_the_wrong_files_is_sent_back() {
    let wrong = json!({ "summary": "x", "files": [] });
    let (url, seen) = fake_api(vec![wrong, script_answer("log(\"ok\");")]);
    let dir = TempDir::new().unwrap();
    pnxr(&dir, &url).args(["ai", "new", "--tries", "2", "x"]).assert().success();
    let seen = seen.lock().unwrap();
    let retry = seen[1].1["messages"][2]["content"].as_str().unwrap();
    assert!(retry.contains("1 to 10 files"), "{retry}");
}

/// A reply that is not the expected JSON stops with a clear message.
#[test]
fn an_unreadable_answer_stops_with_a_message() {
    let (url, _) = fake_api(vec![json!("this is not an answer object")]);
    let dir = TempDir::new().unwrap();
    pnxr(&dir, &url)
        .args(["ai", "new", "--tries", "3", "x"])
        .assert()
        .failure()
        .stderr(contains("not readable"));
    assert!(!dir.path().join("data/scripts").exists());
}

/// A draft that never passes still ends with the last version and its report,
/// marked `passed: false`, so the dialog can show them.
#[test]
fn a_draft_that_never_passes_returns_the_last_version() {
    let answers = vec![script_answer("throw \"a\";"), script_answer("throw \"b\";")];
    let (url, seen) = fake_api(answers);
    let dir = TempDir::new().unwrap();
    let out =
        pnxr(&dir, &url).args(["ai", "new", "--draft", "--tries", "2", "x"]).output().unwrap();
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let line = text.lines().rev().find(|l| l.trim_start().starts_with('{')).unwrap();
    let value: Value = serde_json::from_str(line).unwrap();
    assert_eq!(value["passed"], false);
    assert!(value["code"].as_str().unwrap().contains("\"b\""));
    assert_eq!(seen.lock().unwrap().len(), 2);
}

/// The last JSON line a draft printed.
fn draft_json(url: &str, dir: &TempDir, extra: &[&str]) -> Value {
    let mut args = vec!["ai", "new", "--draft"];
    args.extend(extra);
    args.push("do");
    args.push("something");
    let out = pnxr(dir, url).args(args).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let line = text.lines().rev().find(|l| l.trim_start().starts_with('{')).unwrap_or(&text);
    serde_json::from_str(line).unwrap_or_else(|e| panic!("{e}: {text}"))
}

#[test]
fn a_draft_with_not_enough_information_is_an_error_not_a_script() {
    let answer = json!({ "summary": "", "files": [], "error": "Nothing here says what to do." });
    let (url, _) = fake_api(vec![answer]);
    let dir = TempDir::new().unwrap();
    let value = draft_json(&url, &dir, &[]);
    assert_eq!(value["error"], "Nothing here says what to do.");
    assert!(value.get("code").is_none());
}

#[test]
fn a_placeholder_script_is_an_error() {
    let answer = script_answer("// Report that nothing was asked.\nlog(\"No changes made.\");");
    let (url, _) = fake_api(vec![answer]);
    let dir = TempDir::new().unwrap();
    let value = draft_json(&url, &dir, &[]);
    assert!(value["error"].as_str().unwrap().contains("not enough information"), "{value}");
}

#[test]
fn a_draft_can_ask_a_closed_question_up_to_three_times() {
    let ask = json!({ "summary": "", "files": [], "question": "Which files?",
        "options": ["Pictures", "Documents"] });
    let (url, _) = fake_api(vec![ask.clone(), ask.clone()]);
    let dir = TempDir::new().unwrap();
    let value = draft_json(&url, &dir, &[]);
    assert_eq!(value["question"], "Which files?");
    assert_eq!(value["options"], json!(["Pictures", "Documents"]));
    // The fourth question is turned into an error by the program.
    let asked = r#"[{"question":"a","answer":"b"},{"question":"c","answer":"d"},{"question":"e","answer":"f"}]"#;
    let value = draft_json(&url, &dir, &["--asked", asked]);
    assert!(value["error"].is_string() && value.get("question").is_none(), "{value}");
}
