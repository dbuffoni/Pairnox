//! `pnxr run`: scripts through the real program, with permissions granted on
//! the command line.
#![cfg(feature = "scripting")]

use std::fs;

use assert_cmd::Command;
use predicates::prelude::PredicateBooleanExt;
use predicates::str::contains;
use tempfile::TempDir;

fn pnxr(dir: &TempDir) -> Command {
    let mut command = Command::cargo_bin("pnxr").unwrap();
    command
        .current_dir(dir.path())
        .env("PNXR_CONFIG_DIR", dir.path().join("config"))
        .env("PNXR_DATA_DIR", dir.path().join("data"));
    command
}

#[test]
fn a_script_runs_with_the_locations_it_is_given() {
    let dir = TempDir::new().unwrap();
    fs::create_dir(dir.path().join("work")).unwrap();
    fs::write(dir.path().join("work/a.log"), "x").unwrap();
    fs::write(dir.path().join("work/b.txt"), "y").unwrap();
    let script = r#"
        let folder = args[0];
        let suffix = args[1];
        for entry in list(folder) {
          if entry.name.ends_with(suffix) {
            rename(entry.path, entry.path + ".old");
            log(`renamed ${entry.name}`);
          }
        }
    "#;
    fs::write(dir.path().join("tidy.rhai"), script).unwrap();

    pnxr(&dir)
        .args(["run", "tidy.rhai", "--", "work", ".log"])
        .assert()
        .failure()
        .stderr(contains("--allow-read"));

    pnxr(&dir)
        .args(["run", "tidy.rhai", "--allow-write", "work", "--", "work", ".log"])
        .assert()
        .success()
        .stdout("renamed a.log\n");
    assert!(dir.path().join("work/a.log.old").exists());
    assert!(dir.path().join("work/b.txt").exists());
}

#[test]
fn errors_and_types() {
    let dir = TempDir::new().unwrap();
    fs::write(dir.path().join("bad.rhai"), "throw \"stop here\";").unwrap();
    pnxr(&dir).args(["run", "bad.rhai"]).assert().failure().stderr(contains("stop here"));
    pnxr(&dir).args(["run", "missing.rhai"]).assert().failure().stderr(contains("missing.rhai"));
    fs::write(dir.path().join("loop.rhai"), "while true {}").unwrap();
    pnxr(&dir)
        .args(["run", "loop.rhai", "--timeout", "0.3"])
        .assert()
        .failure()
        .stderr(contains("longer than 0.3 s"));
    pnxr(&dir).args(["run", "--types"]).assert().success().stdout(contains("read_text"));
}

#[test]
fn plugins_are_installed_allowed_and_run() {
    let dir = TempDir::new().unwrap();
    let source = dir.path().join("count-source");
    fs::create_dir_all(&source).unwrap();
    fs::create_dir_all(dir.path().join("work")).unwrap();
    fs::write(dir.path().join("work/a.txt"), "abc").unwrap();
    let manifest = r#"{
        "name": "count",
        "version": "0.1.0",
        "description": "Counts characters",
        "commands": [{ "id": "chars", "title": "Count characters" }],
        "permissions": { "read": ["$SELECTION"] }
    }"#;
    fs::write(source.join("plugin.json"), manifest).unwrap();
    let main = r#"
        for path in context.selection {
          log(`${basename(path)}: ${read_text(path).len()}`);
        }
    "#;
    fs::write(source.join("main.rhai"), main).unwrap();

    pnxr(&dir)
        .args(["plugin", "install", "count-source"])
        .assert()
        .success()
        .stdout("installed count 0.1.0\n")
        .stderr(contains("read the selected files"));
    pnxr(&dir).args(["plugin", "list"]).assert().success().stdout(contains("not allowed yet"));

    // Not interactive here: running needs the permission first.
    pnxr(&dir)
        .args(["plugin", "run", "count", "chars", "work/a.txt"])
        .assert()
        .failure()
        .stderr(contains("pnxr plugin allow count"));
    pnxr(&dir).args(["plugin", "allow", "count"]).assert().success();
    pnxr(&dir)
        .args(["plugin", "run", "count", "chars", "work/a.txt"])
        .assert()
        .success()
        .stdout("a.txt: 3\n");

    pnxr(&dir).args(["plugin", "remove", "count"]).assert().success();
    pnxr(&dir)
        .args(["plugin", "run", "count", "chars"])
        .assert()
        .failure()
        .stderr(contains("no plugin"));
}

/// `pnxr test` runs a script in a throwaway folder and reports what changed,
/// without touching the files next to it.
#[test]
fn test_reports_what_a_script_did() {
    let dir = TempDir::new().unwrap();
    let script = r#"
        let folder = args[0];
        for entry in list(folder) {
          if entry.kind == "file" && entry.size == 0 {
            remove(entry.path);
            log(`removed ${entry.name}`);
          }
        }
        write_text(join(folder, "notes.txt"), "rewritten");
    "#;
    fs::write(dir.path().join("tidy.rhai"), script).unwrap();
    let output = pnxr(&dir)
        .args(["test", "tidy.rhai", "--json"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let report: serde_json::Value = serde_json::from_slice(&output).unwrap();
    assert_eq!(report["passed"], true, "{report}");
    assert_eq!(report["checks"][0]["name"], "syntax");
    let run = &report["runs"][0];
    assert_eq!(run["output"], serde_json::json!(["removed empty.log"]));
    assert_eq!(run["removed"], serde_json::json!(["panel/empty.log"]));
    assert_eq!(run["changed"], serde_json::json!(["panel/notes.txt"]));

    // Errors and syntax errors fail the test, with the message.
    fs::write(dir.path().join("bad.rhai"), "remove(\"/etc/passwd\");").unwrap();
    pnxr(&dir)
        .args(["test", "bad.rhai"])
        .assert()
        .code(1)
        .stdout(contains("PermissionDenied").or(contains("no permission")).and(contains("FAILED")));
    fs::write(dir.path().join("broken.rhai"), "let = 1;").unwrap();
    pnxr(&dir).args(["test", "broken.rhai"]).assert().code(1).stdout(contains("syntax  "));
}

/// Plugins are tested command by command, with their permissions filled
/// in with the test folders.
#[test]
fn test_runs_plugin_commands() {
    let dir = TempDir::new().unwrap();
    let sorter = dir.path().join("sorter");
    fs::create_dir_all(&sorter).unwrap();
    fs::write(
        sorter.join("plugin.json"),
        r#"{ "name": "sorter", "version": "1.0.0", "api": 2,
             "commands": [{ "id": "sort", "title": "Sort by type" }],
             "permissions": { "write": ["$PANEL"] } }"#,
    )
    .unwrap();
    fs::write(
        sorter.join("main.rhai"),
        r#"let moved = 0;
for item in selection {
    if item.is_dir() || item.ext == "" { continue; }
    item.move_to(panel.dir(item.ext.to_lower()).make());
    moved += 1;
}
log(`moved ${moved} file${if moved == 1 { "" } else { "s" }}`);"#,
    )
    .unwrap();
    pnxr(&dir)
        .arg("test")
        .arg(&sorter)
        .args(["--select", "photo.JPG", "--select", "notes.txt"])
        .assert()
        .success()
        .stdout(
            contains("run sort  passed")
                .and(contains("| moved 2 files"))
                .and(contains("created panel/jpg/photo.JPG"))
                .and(contains("removed panel/notes.txt")),
        );
    // Nothing was installed.
    assert!(!dir.path().join("data/plugins").exists());

    // A plugin asking for too little fails, and says why.
    let source = dir.path().join("reader");
    fs::create_dir_all(&source).unwrap();
    fs::write(
        source.join("plugin.json"),
        r#"{ "name": "reader", "version": "1.0.0",
             "commands": [{ "id": "touch", "title": "Touch" }],
             "permissions": { "read": ["$PANEL"], "write": ["/somewhere"] } }"#,
    )
    .unwrap();
    fs::write(source.join("main.rhai"), "write_text(join(context.panel, \"x\"), \"\");").unwrap();
    pnxr(&dir)
        .args(["test", "reader", "--json"])
        .assert()
        .code(1)
        .stdout(contains("/somewhere is not granted").and(contains("--allow-write")));
    pnxr(&dir)
        .args(["test", "reader", "--command", "nope"])
        .assert()
        .code(1)
        .stdout(contains("no command"));
}

#[test]
fn the_guide_is_printed() {
    let dir = TempDir::new().unwrap();
    pnxr(&dir).args(["run", "--guide"]).assert().success().stdout(contains("pnxr test"));
}

/// A Git repository (made with the system's git) holding a plugin.
fn plugin_repository(dir: &std::path::Path, version: &str, description: &str) {
    let git = |args: &[&str]| {
        let status = std::process::Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(args)
            .current_dir(dir)
            .status()
            .unwrap();
        assert!(status.success(), "git {args:?}");
    };
    std::fs::create_dir_all(dir).unwrap();
    if !dir.join(".git").exists() {
        git(&["init", "--quiet", "--initial-branch=main"]);
    }
    std::fs::write(
        dir.join("plugin.json"),
        format!(
            r#"{{"name":"fromgit","version":"{version}","description":"{description}",
                "commands":[{{"id":"go","title":"Go"}}]}}"#
        ),
    )
    .unwrap();
    std::fs::write(dir.join("main.rhai"), "log(\"hi\");").unwrap();
    git(&["add", "."]);
    git(&["commit", "--quiet", "-m", version]);
}

#[test]
fn a_plugin_installs_from_git_and_updates() {
    if std::process::Command::new("git").arg("--version").output().is_err() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path().join("repo");
    plugin_repository(&repo, "1.0.0", "first");
    let url = format!("file://{}", repo.display());

    let pnxr = || {
        let mut command = Command::cargo_bin("pnxr").unwrap();
        command
            .env("PNXR_CONFIG_DIR", dir.path().join("config"))
            .env("PNXR_DATA_DIR", dir.path().join("data"));
        command
    };
    pnxr().args(["plugin", "install", &url]).assert().success().stdout(contains("fromgit 1.0.0"));
    // The repository itself is not copied, only the plugin.
    assert!(!dir.path().join("data/plugins/fromgit/.git").exists());
    assert!(dir.path().join("data/plugins/fromgit/main.rhai").exists());
    pnxr()
        .args(["plugin", "list"])
        .assert()
        .success()
        .stdout(contains("fromgit 1.0.0").and(contains(format!("from {url}"))));
    let lock = std::fs::read_to_string(dir.path().join("data/plugin-lock.json")).unwrap();
    assert!(lock.contains("\"fromgit\"") && lock.contains("\"commit\""), "{lock}");

    pnxr().args(["plugin", "update"]).assert().success().stdout(contains("up to date"));

    plugin_repository(&repo, "1.1.0", "second");
    pnxr()
        .args(["plugin", "update", "fromgit"])
        .assert()
        .success()
        .stdout(contains("1.0.0 -> 1.1.0"));
    pnxr().args(["plugin", "list"]).assert().stdout(contains("fromgit 1.1.0"));
    pnxr().args(["plugin", "update"]).assert().success().stdout(contains("up to date"));

    // A plugin copied from a folder has no source to update from.
    pnxr().args(["plugin", "install", repo.to_str().unwrap()]).assert().success();
    pnxr()
        .args(["plugin", "update", "fromgit"])
        .assert()
        .failure()
        .stderr(contains("not installed from a repository"));
    // A missing repository is reported, not hung on.
    pnxr()
        .args(["plugin", "install", &format!("file://{}/nope", dir.path().display())])
        .assert()
        .failure()
        .stderr(contains("git clone"));
}

#[test]
fn plugin_repositories_are_added_listed_and_installed_by_name() {
    if std::process::Command::new("git").arg("--version").output().is_err() {
        return;
    }
    let dir = TempDir::new().unwrap();
    let repo = dir.path().join("repo");
    let plugin_dir = repo.join("plugins/hello");
    fs::create_dir_all(&plugin_dir).unwrap();
    fs::write(
        plugin_dir.join("plugin.json"),
        r#"{"name":"hello","version":"1.0.0","description":"Says hello",
            "commands":[{"id":"hi","title":"Hi"}]}"#,
    )
    .unwrap();
    fs::write(plugin_dir.join("main.rhai"), "log(\"hello\");").unwrap();
    for args in [vec!["init", "-q"], vec!["add", "."], vec!["commit", "-q", "-m", "x"]] {
        let status = std::process::Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(args)
            .current_dir(&repo)
            .status()
            .unwrap();
        assert!(status.success());
    }
    let url = format!("file://{}", repo.display()).replace('\\', "/");

    // Nothing is added without a confirmation.
    pnxr(&dir).args(["plugin", "repo", "add", &url]).assert().failure().stderr(contains("--yes"));
    pnxr(&dir).args(["plugin", "repo", "add", &url, "--yes"]).assert().success();
    pnxr(&dir).args(["plugin", "repo", "list"]).assert().success().stdout(contains(&url));
    // The official repository is switched off so the test needs no network.
    pnxr(&dir).args(["plugin", "repo", "official", "off"]).assert().success();
    pnxr(&dir)
        .args(["plugin", "available"])
        .assert()
        .success()
        .stdout(contains("hello 1.0.0  [Unofficial").and(contains("Says hello")));
    pnxr(&dir).args(["plugin", "install", "hello"]).assert().success();
    pnxr(&dir)
        .args(["plugin", "available", "--search", "hello"])
        .assert()
        .success()
        .stdout(contains("installed 1.0.0"));
    pnxr(&dir).args(["plugin", "repo", "remove", &url]).assert().success();
    pnxr(&dir).args(["plugin", "available"]).assert().success().stdout(contains("no plugin found"));
    // Installed plugins stay.
    pnxr(&dir).args(["plugin", "list"]).assert().success().stdout(contains("hello 1.0.0"));
}

#[test]
fn test_checks_the_cases_file_and_demands_coverage() {
    let dir = TempDir::new().unwrap();
    let plugin = dir.path().join("sorter");
    fs::create_dir_all(plugin.join("tests")).unwrap();
    fs::write(
        plugin.join("plugin.json"),
        r#"{ "name": "sorter", "version": "1.0.0", "api": 2,
             "commands": [{ "id": "sort", "title": "Sort" }, { "id": "other", "title": "Other" }],
             "permissions": { "write": ["$PANEL"] } }"#,
    )
    .unwrap();
    fs::write(
        plugin.join("main.rhai"),
        r#"for item in selection { item.move_to(panel.dir("all").make()); }
log("done");"#,
    )
    .unwrap();
    // Without a cases file, `--require-cases` fails.
    pnxr(&dir)
        .arg("test")
        .arg(&plugin)
        .args(["--select", "notes.txt", "--require-cases"])
        .assert()
        .failure();
    // A cases file that covers `sort` only: the other command is reported.
    fs::write(
        plugin.join("tests/cases.json"),
        r#"{ "commands": [ { "command": "sort", "select": ["notes.txt"],
             "created": ["panel/all/notes.txt"], "output_contains": ["done"] } ] }"#,
    )
    .unwrap();
    pnxr(&dir)
        .arg("test")
        .arg(&plugin)
        .arg("--require-cases")
        .assert()
        .failure()
        .stdout(contains("other"));
    // Covering both passes.
    fs::write(
        plugin.join("tests/cases.json"),
        r#"{ "commands": [
             { "command": "sort", "select": ["notes.txt"], "created": ["panel/all/notes.txt"], "output_contains": ["done"] },
             { "command": "other", "select": ["photo.JPG"], "created": ["panel/all/photo.JPG"] } ] }"#,
    )
    .unwrap();
    pnxr(&dir).arg("test").arg(&plugin).arg("--require-cases").assert().success();
    // A wrong expectation fails and says what was expected.
    fs::write(
        plugin.join("tests/cases.json"),
        r#"{ "commands": [ { "command": "sort", "select": ["notes.txt"], "created": ["panel/nope"] } ] }"#,
    )
    .unwrap();
    pnxr(&dir).arg("test").arg(&plugin).assert().failure().stdout(contains("expected"));
}

/// The `privileges` line of a script's header decides what `--privileges`
/// lets it do; a script with no line keeps today's default.
#[test]
fn the_privileges_line_of_the_header_limits_a_script() {
    let dir = TempDir::new().unwrap();
    for folder in ["panel", "other"] {
        fs::create_dir(dir.path().join(folder)).unwrap();
        fs::write(dir.path().join(folder).join("f.txt"), "x").unwrap();
    }
    let panel = dir.path().join("panel").display().to_string();
    let other = dir.path().join("other").display().to_string();
    let body = format!("list(\"{other}\");\nremove(\"{panel}/f.txt\");\n");
    let run = |header: &str, name: &str| {
        fs::write(dir.path().join(name), format!("{header}{body}")).unwrap();
        let mut command = pnxr(&dir);
        command.args(["run", name, "--privileges", "--panel", &panel, "--other", &other]);
        command
    };

    // No line: the panel is changed, the other panel is read.
    run("", "default.rhai").assert().success();
    assert!(!dir.path().join("panel/f.txt").exists());

    // Read-only: the same script is refused and nothing is removed.
    fs::write(dir.path().join("panel/f.txt"), "x").unwrap();
    run("// privileges: read=other, write=none\n", "readonly.rhai")
        .assert()
        .failure()
        .stderr(contains("no permission"));
    assert!(dir.path().join("panel/f.txt").exists());

    // Nothing but the panel: the other folder cannot be listed.
    run("// privileges: read=none, write=panel\n", "panelonly.rhai")
        .assert()
        .failure()
        .stderr(contains("no permission"));

    // A line that cannot be understood stops the script.
    run("// privileges: read=everywhere\n", "bad.rhai")
        .assert()
        .failure()
        .stderr(contains("privileges"));
}
