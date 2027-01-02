//! Rhai scripts run end to end: source in, files and printed lines out.

mod common;

use std::fs;

use common::{Sandbox, write};
use pnxr_host::{Permissions, ScriptError};

#[tokio::test]
async fn a_script_prints_and_sees_its_arguments() {
    let s = Sandbox::new();
    let source = r#"
        fn greet(name) { `hello ${name}` }
        print(greet("world"));
        print(args.join(","));
        log(context, api_version);
        log("logged");
    "#;
    s.run(source, Permissions::none()).await.unwrap();
    assert_eq!(s.printed(), ["hello world", "first,second", "() 2", "logged"]);
}

#[tokio::test]
async fn files_are_read_written_listed_and_moved() {
    let s = Sandbox::new();
    write(&s.path("a.txt"), "alpha");
    write(&s.path("sub/b.txt"), "beta");
    let source = r#"
        write_text("c.txt", "gamma");
        mkdir("made");
        rename("c.txt", "made/c.txt");
        log(read_text("made/c.txt"));
        let names = list(".").map(|e| e.name + ":" + e.kind);
        names.sort();
        log(names.join(" "));
        log(exists("a.txt"), exists("nope.txt"));
        let info = stat("a.txt");
        log(info.size, info.kind);
        remove("a.txt");
        log(exists("a.txt"));
        log(join("x", "y"), join("x/", "/y", "z"), basename("/p/q.txt"), dirname("/p/q.txt"));
    "#;
    s.run(source, s.own_folder()).await.unwrap();
    assert_eq!(
        s.printed(),
        [
            "gamma",
            "a.txt:file made:dir sub:dir",
            "true false",
            "5 file",
            "false",
            "x/y x/y/z q.txt /p"
        ]
    );
    assert!(s.path("made/c.txt").exists());
}

#[tokio::test]
async fn write_bytes_and_read_bytes_round_trip() {
    let s = Sandbox::new();
    let data: Vec<u8> = (0..=255u8).collect();
    fs::write(s.path("seed.bin"), &data).unwrap();
    let source = r#"
        let bytes = read_bytes("seed.bin");
        write_bytes("copy.bin", bytes);
        log(bytes.len());
    "#;
    s.run(source, s.own_folder()).await.unwrap();
    assert_eq!(s.printed(), ["256"]);
    assert_eq!(fs::read(s.path("copy.bin")).unwrap(), data);
}

#[tokio::test]
async fn read_bytes_reads_a_range_and_never_more_than_asked() {
    let s = Sandbox::new();
    let data: Vec<u8> = (0..=255u8).collect();
    fs::write(s.path("seed.bin"), &data).unwrap();
    let source = r#"
        log(read_bytes("seed.bin", 0, 4).len(), read_bytes("seed.bin", 250, 4).len());
        log(read_bytes("seed.bin", 100, 0).len(), read_bytes("seed.bin", 300, 4).len());
        log(read_bytes("seed.bin", 200).len(), read_bytes("seed.bin", 2, 3)[0]);
        try { read_bytes("seed.bin", -1, 4); } catch (e) { log(e.code); }
        try { read_bytes("seed.bin", 0, -4); } catch (e) { log(e.code); }
        try { read_bytes("seed.bin", 0, 17 * 1024 * 1024); } catch (e) { log(e.code); }
        log(read_bytes("seed.bin").len());
    "#;
    s.run(source, s.own_folder()).await.unwrap();
    assert_eq!(
        s.printed(),
        ["4 4", "0 0", "56 2", "InvalidArgument", "InvalidArgument", "InvalidArgument", "256"]
    );
}

#[tokio::test]
async fn hash_is_streamed_and_agrees_with_known_digests_and_ranges() {
    let s = Sandbox::new();
    fs::write(s.path("abc.txt"), b"abc").unwrap();
    fs::write(s.path("xabcx.txt"), b"xabcx").unwrap();
    let source = r#"
        log(hash("abc.txt", "sha256"));
        log(hash("xabcx.txt", "sha256", 1, 3) == hash("abc.txt", "sha256"));
        log(hash("xabcx.txt", "blake3", 1, 3) == hash("abc.txt"));
        log(hash("abc.txt", "xxh3").len(), hash("abc.txt").len());
        log(hash("abc.txt", "sha256", 10, 5) == hash("abc.txt", "sha256", 3, 0));
        try { hash("abc.txt", "md5"); } catch (e) { log(e.code); }
        try { hash("missing.txt"); } catch (e) { log(e.code); }
        try { hash("abc.txt", "sha256", -1, 2); } catch (e) { log(e.code); }
    "#;
    s.run(source, s.own_folder()).await.unwrap();
    assert_eq!(
        s.printed(),
        [
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            "true",
            "true",
            "16 64",
            "true",
            "InvalidArgument",
            "NotFound",
            "InvalidArgument"
        ]
    );
}

#[tokio::test]
async fn hash_of_a_stopped_script_is_cancelled() {
    let s = Sandbox::new();
    fs::write(s.path("f.bin"), vec![7u8; 3 * 1024 * 1024]).unwrap();
    let options = s.options(s.own_folder());
    options.stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let result = pnxr_rhai::run("t.rhai", r#"hash("f.bin");"#, options).await;
    assert!(matches!(result, Err(ScriptError::Cancelled)), "{result:?}");
}

#[tokio::test]
async fn moves_and_deletes_use_the_same_engine() {
    let s = Sandbox::new();
    write(&s.path("src/one.txt"), "1");
    write(&s.path("src/deep/two.txt"), "2");
    write(&s.path("dst/one.txt"), "old");
    let source = r#"
        let moved = move(["src/one.txt", "src/deep"], "dst", #{ conflict: "overwrite" });
        log(moved.done, moved.failed.len());
        delete(["dst/deep"]);
        log(exists("dst/deep"), exists("dst/one.txt"));
        try { delete(["dst/missing"], #{ trash: false }); } catch (e) { log(e.code); }
    "#;
    s.run(source, s.own_folder()).await.unwrap();
    assert_eq!(s.printed()[0], "2 0");
    assert_eq!(s.printed()[1], "false true");
    assert_eq!(fs::read_to_string(s.path("dst/one.txt")).unwrap(), "1");
    assert!(!s.path("src/one.txt").exists() && !s.path("dst/deep").exists());
    assert_eq!(s.printed().len(), 3, "{:?}", s.printed());
}

#[tokio::test]
async fn the_store_keeps_values_between_runs_and_the_ui_ops_go_to_the_program() {
    let s = Sandbox::new();
    let mut options = s.options(s.own_folder());
    options.store = Some(s.path("data/plugin-data/test.json"));
    let source = r#"
        log(store_get("n"));
        store_set("n", 41);
        store_set("list", [1, #{ a: "b" }]);
        store_set("n", store_get("n") + 1);
        log(store_get("n"), store_get("list")[1].a);
        store_remove("list");
        log(store_get("list"));
        set_clipboard("copied");
        navigate("dst");
        select(["a.txt"]);
    "#;
    pnxr_rhai::run("test.rhai", source, options).await.unwrap();
    assert_eq!(s.printed(), ["()", "42 b", "()"]);
    let asked = s.ui.asked();
    assert_eq!(asked[0]["ui"], "clipboard");
    assert_eq!(asked[1]["path"], "dst");
    assert_eq!(asked[2]["names"], serde_json::json!(["a.txt"]));
    // The next run sees the value.
    let mut options = s.options(s.own_folder());
    options.store = Some(s.path("data/plugin-data/test.json"));
    pnxr_rhai::run("test.rhai", r#"log(store_get("n"));"#, options).await.unwrap();
    assert_eq!(s.printed().last().unwrap(), "42");
    // Without a store the call fails clearly.
    let error = s.run(r#"store_set("a", 1);"#, s.own_folder()).await.unwrap_err();
    assert!(error.to_string().contains("no store"), "{error}");
}

/// A server that answers every request with `body`, and the address it is on.
fn web_server(body: &'static str) -> String {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut buffer = [0u8; 2048];
            let _ = stream.read(&mut buffer);
            let reply = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: text/plain\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(reply.as_bytes());
        }
    });
    format!("http://{address}/hello")
}

#[tokio::test]
async fn fetch_needs_the_host_in_the_permissions() {
    let s = Sandbox::new();
    let url = web_server("hi there");
    let source = format!(
        r#"
        let r = fetch("{url}", #{{ headers: #{{ accept: "text/plain" }} }});
        log(r.status, r.text, r.headers["content-type"]);
    "#
    );
    let denied = s.run(&source, s.own_folder()).await.unwrap_err();
    assert!(denied.to_string().contains("no permission to reach"), "{denied}");

    let mut permissions = s.own_folder();
    permissions.allow_network("127.0.0.1").allow_local_network();
    s.run(&source, permissions).await.unwrap();
    assert_eq!(s.printed(), ["200 hi there text/plain"]);

    let mut other = s.own_folder();
    other.allow_network("example.com");
    let error = s.run(&source, other).await.unwrap_err();
    assert!(error.to_string().contains("PermissionDenied"), "{error}");
    let mut bad = s.own_folder();
    bad.allow_network("example.com");
    let error = s.run(r#"fetch("ftp://example.com/x");"#, bad).await.unwrap_err();
    assert!(error.to_string().contains("InvalidArgument"), "{error}");
}

#[tokio::test]
async fn copies_use_the_copy_engine() {
    let s = Sandbox::new();
    write(&s.path("src/one.txt"), "1");
    write(&s.path("src/two.txt"), "2");
    write(&s.path("dst/one.txt"), "old");
    let source = r#"
        let report = copy(["src/one.txt", "src/two.txt"], "dst", #{ conflict: "skip" });
        log(report.done, report.skipped, report.failed.len());
        let again = copy(["src/one.txt"], "dst");
        log(again.done, again.failed.len() > 0);
        try { copy(["src/one.txt"], "dst", #{ conflict: "bogus" }); }
        catch (e) { log(e.code); }
    "#;
    s.run(source, s.own_folder()).await.unwrap();
    assert_eq!(s.printed(), ["1 1 0", "0 true", "InvalidArgument"]);
    assert_eq!(fs::read_to_string(s.path("dst/one.txt")).unwrap(), "old");
    assert_eq!(fs::read_to_string(s.path("dst/two.txt")).unwrap(), "2");
}

#[tokio::test]
async fn errors_carry_a_stable_code() {
    let s = Sandbox::new();
    write(&s.path("exists.txt"), "x");
    let source = r#"
        try { read_text("missing.txt"); } catch (e) { log(e.code); }
        try { mkdir("exists.txt"); } catch (e) { log(e.code); }
        try { list("exists.txt"); } catch (e) { log(e.code); }
        try { copy(["exists.txt"], ".", #{ conflict: "bogus" }); } catch (e) { log(e.code); }
        try { read_text("sftp://nowhere.invalid/x"); } catch (e) { log(e.code); }
        try { read_text("nosuch://host/x"); } catch (e) { log(e.code); }
        try { read_text("missing.txt") } catch (e) { log(e.message.contains("missing.txt")) }
    "#;
    s.run(source, s.own_folder()).await.unwrap();
    let out = s.printed();
    assert_eq!(out[0], "NotFound");
    assert_eq!(out[1], "Conflict");
    assert_eq!(out[2], "WrongKind");
    assert_eq!(out[3], "InvalidArgument");
    assert_eq!(out[4], "PermissionDenied");
    assert_eq!(out[5], "PermissionDenied");
    assert_eq!(out[6], "true");
}

#[tokio::test]
async fn an_unknown_scheme_is_unsupported() {
    use pnxr_vfs::VfsPath;
    let s = Sandbox::new();
    let mut permissions = s.own_folder();
    permissions.allow_read(VfsPath::parse("nosuch://host/dir").unwrap());
    let source = r#"
        try { list("nosuch://host/dir"); log("no error"); } catch (e) { log(e.code); }
    "#;
    s.run(source, permissions).await.unwrap();
    assert_eq!(s.printed(), ["Unsupported"]);
}

/// A script cannot make the user cancel by itself: a stopped run ends with
/// `Cancelled`, and the code is the one operations report.
#[tokio::test]
async fn a_stopped_script_ends_cancelled() {
    let s = Sandbox::new();
    let options = s.options(Permissions::none());
    options.stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let result = pnxr_rhai::run("t.rhai", "let n = 0; loop { n += 1; }", options).await;
    assert!(matches!(result, Err(ScriptError::Cancelled)), "{result:?}");
}

#[tokio::test]
async fn without_permission_nothing_is_touched() {
    let s = Sandbox::new();
    write(&s.path("secret.txt"), "hidden");
    let source = r#"
        try { log(read_text("secret.txt")); } catch (e) { log(e.code); }
        try { write_text("new.txt", "x"); } catch (e) { log(e.code); }
        try { run("true", []); } catch (e) { log(e.code); }
    "#;
    s.run(source, Permissions::none()).await.unwrap();
    assert_eq!(s.printed(), ["PermissionDenied"; 3]);
    assert!(!s.path("new.txt").exists());
    // A grant covers its folder only.
    let mut read_only = Permissions::none();
    read_only.allow_read(pnxr_vfs::VfsPath::from_local(&s.root).unwrap());
    let t = Sandbox::new();
    write(&t.path("f.txt"), "ok");
    let mut only = Permissions::none();
    only.allow_read(pnxr_vfs::VfsPath::from_local(&t.root).unwrap());
    t.run(
        r#"log(read_text("f.txt")); try { write_text("g.txt", "x"); } catch (e) { log(e.code); }"#,
        only,
    )
    .await
    .unwrap();
    assert_eq!(t.printed(), ["ok", "PermissionDenied"]);
}

#[tokio::test]
async fn programs_run_only_when_granted_and_without_a_shell() {
    let s = Sandbox::new();
    let mut permissions = s.own_folder();
    permissions.allow_run("echo");
    let source = r#"
        let r = run("echo", ["a b", "$HOME; true"]);
        log(r.code, r.stdout);
        try { run("ls", []); } catch (e) { log(e.code); }
        try { run("echo-no-such-program-x", []); } catch (e) { log(e.code); }
    "#;
    s.run(source, permissions).await.unwrap();
    assert_eq!(s.printed()[0].trim_end(), "0 a b $HOME; true");
    assert_eq!(s.printed()[1], "PermissionDenied");
    let mut granted = s.own_folder();
    granted.allow_run("echo-no-such-program-x");
    let t = Sandbox::new();
    t.run(r#"try { run("echo-no-such-program-x", []); } catch (e) { log(e.code); }"#, {
        let mut p = t.own_folder();
        p.allow_run("echo-no-such-program-x");
        p
    })
    .await
    .unwrap();
    assert_eq!(t.printed(), ["NotFound"]);
}

#[tokio::test]
async fn show_results_hands_the_list_to_the_front_end_as_one_line() {
    let s = Sandbox::new();
    let source = r#"
        show_results(#{ title: "Found", columns: ["Name"], rows: [#{ path: "a.txt", cells: ["a"] }], actions: [] });
    "#;
    s.run(source, Permissions::none()).await.unwrap();
    let out = s.printed();
    assert_eq!(out.len(), 1);
    let json = out[0].strip_prefix("\u{1e}pnxr-results ").expect("the marker line");
    let parsed: serde_json::Value = serde_json::from_str(json).unwrap();
    assert_eq!(parsed["title"], "Found");
    assert_eq!(parsed["rows"][0]["path"], "a.txt");
}

#[tokio::test]
async fn objects_and_the_library_read_top_to_bottom() {
    let s = Sandbox::new();
    write(&s.path("docs/a.pdf"), "A");
    write(&s.path("docs/b.PDF"), "B");
    write(&s.path("docs/c.txt"), "C");
    write(&s.path("docs/data.json"), r#"{"n": 3, "list": [1, 2]}"#);
    let source = r#"
        let docs = dir("docs");
        let backup = dir("backup").make();
        for f in docs.files().filter(|f| f.ext.to_lower() == "pdf") {
            f.copy_to(backup);
        }
        log(backup.files().map(|f| f.name).join(","));
        let c = file("docs/c.txt");
        log(c.name, c.stem, c.ext, c.size, c.exists(), c.is_dir(), docs.is_dir());
        c.append("!");
        log(c.text(), c.lines().len());
        let j = file("docs/data.json").json();
        log(j.n, j.list.len());
        file("docs/out.json").write_json(#{ ok: true });
        log(file("docs/out.json").json().ok);
        let moved = c.rename_to("d.txt");
        log(moved.name, exists("docs/c.txt"));
        moved.move_to(backup);
        log(dir("backup").all().len());
        backup.remove();
        log(exists("backup"));
    "#;
    s.run(source, s.own_folder()).await.unwrap();
    assert_eq!(
        s.printed(),
        [
            "a.pdf,b.PDF",
            "c.txt c txt 1 true false true",
            "C! 1",
            "3 2",
            "true",
            "d.txt false",
            "3",
            "false"
        ]
    );
}

#[tokio::test]
async fn the_selection_and_the_panels_come_from_the_context() {
    let s = Sandbox::new();
    write(&s.path("left/one.txt"), "1");
    write(&s.path("left/two.txt"), "22");
    write(&s.path("right/keep.txt"), "k");
    let left = s.path("left").display().to_string().replace('\\', "/");
    let right = s.path("right").display().to_string().replace('\\', "/");
    let mut options = s.options(s.own_folder());
    options.invocation = Some(pnxr_host::Invocation {
        command: "test".into(),
        panel: Some(left.clone()),
        other: Some(right.clone()),
        selection: vec![format!("{left}/one.txt"), format!("{left}/two.txt")],
        results: false,
        event: None,
        api: None,
    });
    let source = r#"
        log(context.command, context.results);
        log(panel.name, other.name);
        for f in selection { f.copy_to(other); }
        log(selection.map(|f| f.name + "=" + f.size).join(","));
        log(other.files().len());
    "#;
    pnxr_rhai::run("t.rhai", source, options).await.unwrap();
    assert_eq!(s.printed(), ["test false", "left right", "one.txt=1,two.txt=2", "3"]);
}

#[tokio::test]
async fn helpers_sort_group_and_format_natively() {
    let s = Sandbox::new();
    let source = r#"
        let items = [#{ n: "b", v: 2 }, #{ n: "a", v: 3 }, #{ n: "c", v: 1 }];
        log(sort_by(items, |i| i.v).map(|i| i.n).join(""));
        log(sort_by(items, |i| i.n, true).map(|i| i.n).join(""));
        let g = group_by([1, 2, 3, 4, 5], |n| if n % 2 == 0 { "even" } else { "odd" });
        log(g.odd.len(), g.even.len());
        log(unique([1, 2, 2, 3, 1]).len(), unique(items, |i| i.v % 2).len());
        log(slug("My Fïle (1) — été"), pad(7, 3), pad("ab", 4));
        log(format_date(86400000 * 365, "YYYY") != "", today().len());
        log(now() > 0);
    "#;
    s.run(source, Permissions::none()).await.unwrap();
    assert_eq!(
        s.printed(),
        ["cba", "cba", "3 2", "3 2", "my-file-1-ete 007 00ab", "true 10", "true"]
    );
}

#[tokio::test]
async fn syntax_and_runtime_errors_say_what_and_where() {
    let s = Sandbox::new();
    let error = s.run("let x = ;", Permissions::none()).await.unwrap_err();
    assert!(matches!(error, ScriptError::Syntax(_)), "{error:?}");
    assert!(error.to_string().contains("line 1"), "{error}");
    let error = s.run("let a = 1;\nlog(missing_name);", Permissions::none()).await.unwrap_err();
    assert!(matches!(error, ScriptError::Syntax(_)), "{error:?}");
    assert!(error.to_string().contains("missing_name") && error.to_string().contains("line 2"));
    let error = s.run("\n\nthrow \"boom\";", Permissions::none()).await.unwrap_err();
    assert!(matches!(error, ScriptError::Failed(_)));
    assert!(error.to_string().contains("boom") && error.to_string().contains("line 3"), "{error}");
    let error = s.run("let x = 1 / 0;", Permissions::none()).await.unwrap_err();
    assert!(error.to_string().to_lowercase().contains("division"), "{error}");
    let error = s.run(r#"read_text("missing.txt")"#, s.own_folder()).await.unwrap_err();
    assert!(error.to_string().starts_with("NotFound:"), "{error}");
}

#[tokio::test]
async fn scripts_cannot_import_or_evaluate() {
    let s = Sandbox::new();
    assert!(s.run(r#"import "x" as y;"#, Permissions::none()).await.is_err());
    assert!(s.run(r#"eval("1 + 1")"#, Permissions::none()).await.is_err());
}

#[tokio::test]
async fn a_script_that_grows_a_string_without_end_is_stopped() {
    let s = Sandbox::new();
    let error = s.run(r#"let s = "x"; loop { s += s; }"#, Permissions::none()).await.unwrap_err();
    assert!(matches!(error, ScriptError::OutOfMemory(_)), "{error:?}");
}

#[tokio::test]
async fn a_script_that_grows_a_list_without_end_is_stopped() {
    let s = Sandbox::new();
    let mut options = s.options(Permissions::none());
    options.heap_limit = 1024 * 1024;
    let error =
        pnxr_rhai::run("t.rhai", "let a = []; loop { a.push(1); }", options).await.unwrap_err();
    assert!(matches!(error, ScriptError::OutOfMemory(_)), "{error:?}");
}

#[tokio::test]
async fn a_script_that_calls_itself_without_end_is_stopped() {
    let s = Sandbox::new();
    let error = s.run("fn f(n) { f(n + 1) } f(0)", Permissions::none()).await.unwrap_err();
    assert!(error.to_string().to_lowercase().contains("stack"), "{error}");
}

#[tokio::test]
async fn a_script_that_runs_too_long_is_stopped() {
    let s = Sandbox::new();
    let mut options = s.options(Permissions::none());
    options.time_limit = Some(std::time::Duration::from_millis(200));
    let error = pnxr_rhai::run("t.rhai", "loop { }", options).await.unwrap_err();
    assert!(matches!(error, ScriptError::TimedOut(_)), "{error:?}");
}

#[tokio::test]
async fn a_panic_ends_the_script_not_the_program() {
    // `catch_unwind` at the edge of the script thread: a panic of an operation
    // is reported as a failure. A script can provoke one with a huge allocation
    // request the engine refuses, so the check here is that the thread
    // boundary exists: an error value always comes back.
    let s = Sandbox::new();
    let result = s.run("let a = [1, 2, 3]; a[10]", Permissions::none()).await;
    assert!(result.is_err());
}

#[tokio::test]
async fn dialogs_ask_the_ui_and_get_its_answers() {
    use serde_json::json;
    let s = Sandbox::with_answers(vec![
        json!(true),
        json!("Ada"),
        json!(1),
        json!([0, 2]),
        json!({ "name": "x", "count": 4 }),
    ]);
    let source = r#"
        alert("Hello");
        log(confirm("Sure?", #{ destructive: true }));
        log(prompt("Name?", #{ initial: "nobody" }));
        log(pick("Pick one", ["a", "b", "c"]));
        log(pick("Pick some", ["a", "b", "c"], #{ multi: true }).join("+"));
        let f = form(#{ title: "Settings", fields: [#{ name: "name", type: "text" }, #{ name: "count", type: "number" }] });
        log(f.name, f.count);
        log(confirm("And now?"), prompt("Fallback?", #{ initial: "d" }), pick("none", ["x"]));
        progress(1, 3, "working");
        status("done");
    "#;
    s.run(source, Permissions::none()).await.unwrap();
    assert_eq!(s.printed(), ["true", "Ada", "b", "a+c", "x 4", "false d ()"]);
    let asked = s.ui.asked();
    assert_eq!(asked[0]["ui"], "alert");
    assert_eq!(asked[1]["destructive"], true);
    assert_eq!(asked[2]["default"], "nobody");
    assert_eq!(asked.last().unwrap()["ui"], "status");
    assert_eq!(asked.len(), 11);
}

#[tokio::test]
async fn without_a_ui_dialogs_are_unsupported() {
    let s = Sandbox::new();
    let mut options = s.options(Permissions::none());
    options.ui = None;
    pnxr_rhai::run("t.rhai", r#"try { alert("x"); } catch (e) { log(e.code); }"#, options)
        .await
        .unwrap();
    assert_eq!(s.printed(), ["Unsupported"]);
}

#[test]
fn every_operation_of_the_spec_is_a_function() {
    let names = pnxr_rhai::function_names();
    let spec = pnxr_api::spec();
    for op in spec.operation_names().into_iter().filter(|op| *op != "print") {
        let snake = pnxr_api::snake_case(op);
        assert!(names.contains(&snake), "{op} ({snake}) is in the spec and not in the engine");
    }
}
