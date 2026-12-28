//! Starts the real window (with Qt's offscreen platform, so no display is
//! needed), opens each dialog through the keyboard and checks that QML drew
//! it without complaints. `--self-test` prints the final screen as JSON.

use std::path::Path;
use std::process::Command;

use tempfile::TempDir;

struct Run {
    screen: serde_json::Value,
    stderr: String,
}

/// Runs the window on two folders of `home`, pressing `keys`.
fn run(home: &Path, keys: &str, screenshot: Option<&Path>) -> Run {
    run_with(home, keys, screenshot, &[])
}

/// [`run`] with more arguments.
fn run_with(home: &Path, keys: &str, screenshot: Option<&Path>, more: &[&str]) -> Run {
    let mut command = Command::new(env!("CARGO_BIN_EXE_pnxr-gui"));
    command
        .arg("--self-test")
        .args(more)
        .arg(format!("--keys={keys}"))
        .arg(home.join("left"))
        .arg(home.join("right"))
        .env("QT_QPA_PLATFORM", "offscreen")
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_DATA_HOME", home.join("data"))
        // Windows and macOS ignore XDG: keep each test's settings and
        // transfer journal apart, or parallel tests lock each other out.
        .env("PNXR_CONFIG_DIR", home.join("config"))
        .env("PNXR_DATA_DIR", home.join("data"))
        .env("XDG_RUNTIME_DIR", home);
    if let Some(path) = screenshot {
        command.arg(format!("--screenshot={}", path.display()));
    }
    let output = command.output().expect("pnxr-gui runs");
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(output.status.success(), "pnxr-gui failed ({}): {stderr}", output.status);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let screen = serde_json::from_str(stdout.trim())
        .unwrap_or_else(|e| panic!("keys {keys:?}: {e}\nstdout: {stdout}\nstderr: {stderr}"));
    Run { screen, stderr }
}

fn home() -> TempDir {
    let home = TempDir::new().unwrap();
    std::fs::create_dir(home.path().join("left")).unwrap();
    std::fs::create_dir(home.path().join("right")).unwrap();
    std::fs::write(home.path().join("left/notes.txt"), "first line\nsecond line\n").unwrap();
    home
}

/// QML reports binding errors and missing properties as warnings that name
/// the file; a clean run has none.
fn assert_no_qml_warnings(run: &Run) {
    assert!(!run.stderr.contains("qrc:/"), "QML warnings:\n{}", run.stderr);
}

#[test]
fn the_window_shows_both_panels() {
    let home = home();
    let shot = home.path().join("window.png");
    let run = run(home.path(), "", Some(&shot));
    assert_no_qml_warnings(&run);
    let panels = &run.screen["panels"];
    assert_eq!(panels[0]["active"], true);
    assert_eq!(panels[0]["rows"][1]["name"], "notes.txt");
    assert_eq!(run.screen["keys"][0]["label"], "Help");
    let picture = std::fs::metadata(&shot).expect("screenshot saved");
    assert!(picture.len() > 1000);
}

#[test]
fn the_key_bar_names_the_function_keys() {
    let home = home();
    let run = run(home.path(), "", None);
    assert_no_qml_warnings(&run);
    assert_eq!(run.screen["keys"][4]["label"], "Copy");
}

#[test]
fn every_dialog_draws_cleanly() {
    let home = home();
    for (keys, kind) in [
        ("F1", "help"),
        ("F9", "commands"),
        // Typing in the command list finds commands.
        ("F9 s e t", "commands"),
        ("F9 z z z", "commands"),
        ("F9 Right Ctrl+K", "commands"),
        ("F7", "input"),
        // Search is one form.
        ("Ctrl+F2", "form"),
        // Multi-rename is a form; the new names show in its preview list.
        ("Down Shift+F2", "form"),
        ("Down F8", "confirm"),
        ("Ctrl+Shift+D Ctrl+D", "choose"),
        // A bookmark with two targets asks which one the other panel shows.
        ("Ctrl+Shift+B Ctrl+Up Ctrl+Shift+B Ctrl+D Enter", "choose"),
        ("Shift+F1", "choose"),
        ("Ctrl+N", "choose"),
        // The Plugins dialog (Settings > Plugins…) is a list.
        ("Ctrl+Shift+P Enter", "choose"),
        // Advanced pack: format, level, then the password as dots.
        ("Down Shift+F5 Ctrl+O", "form"),
        ("F9 e x p o r t Enter", "form"),
        ("Down F3", "viewer"),
        ("Ctrl+J", "jobs"),
        ("Ctrl+,", "settings"),
        // About: the logo above the text.
        ("F9 a b o u t Enter", "message"),
        // F1 explains the highlighted command; typing finds a setting.
        ("F9 s w a p F1", "commands"),
        ("Ctrl+, f o n t", "settings"),
    ] {
        let run = run(home.path(), keys, None);
        assert_no_qml_warnings(&run);
        assert_eq!(run.screen["overlay"]["kind"], kind, "{keys}: {}", run.screen["overlay"]);
    }
}

#[test]
fn about_shows_the_logo_from_a_file() {
    let home = home();
    let run = run(home.path(), "F9 a b o u t Enter", None);
    assert_no_qml_warnings(&run);
    let about = &run.screen["overlay"];
    let url = about["logo_url"].as_str().unwrap_or_default();
    assert!(url.starts_with("file://") && url.ends_with("logo-dark.png"), "{about}");
    // `file:///C:/x` on Windows, `file:///tmp/x` elsewhere.
    let path = url.trim_start_matches("file://");
    let path = if cfg!(windows) { path.trim_start_matches('/') } else { path };
    assert!(std::path::Path::new(path).exists(), "{url}");
    assert!(about["lines"][0].as_str().unwrap().starts_with("Pairnox 0."), "{about}");
}

#[test]
fn the_command_list_finds_commands_and_takes_shortcuts() {
    let home = home();
    let found = run(home.path(), "F9 s e t t", None);
    assert_no_qml_warnings(&found);
    let list = &found.screen["overlay"];
    assert_eq!(list["filter"], "sett");
    assert_eq!(list["categories"][0], "All");
    assert_eq!(list["rows"][0]["name"], "Pairnox/Settings…", "{list}");
    assert_eq!(list["rows"][0]["keys"], "Ctrl+,");
    assert!(list["rows"][0]["fkey"].as_str().unwrap().starts_with("Ctrl+F1"), "{list}");
    let ran = run(home.path(), "F9 s e t t Enter", None);
    assert_eq!(ran.screen["overlay"]["kind"], "settings");
    // Files is the second category button; the shortcut is saved.
    let given = run(home.path(), "F9 Right Down Ctrl+K Alt+Z", None);
    assert_no_qml_warnings(&given);
    let list = &given.screen["overlay"];
    assert!(
        list["rows"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["name"].as_str().unwrap().starts_with("Files/"))
    );
    assert_eq!(list["rows"][1]["keys"], "Alt+Z", "{list}");
    let config =
        std::fs::read_to_string(home.path().join("config/config.toml")).unwrap_or_default();
    assert!(config.contains("Alt+Z"), "{config}");
}

#[test]
fn the_quick_view_replaces_the_other_panel() {
    let home = home();
    let run = run(home.path(), "Down Ctrl+Q", None);
    assert_no_qml_warnings(&run);
    let lines = &run.screen["panels"][1]["quick_view"]["lines"];
    assert_eq!(lines[0], "first line");
}

#[test]
fn keys_reach_the_application() {
    let home = home();
    let run = run(home.path(), "F7 Esc Tab", None);
    assert_no_qml_warnings(&run);
    assert!(run.screen["overlay"].is_null(), "Esc closed the dialog");
    assert_eq!(run.screen["panels"][1]["active"], true, "Tab switched panels");
}

#[test]
fn every_viewer_draws_cleanly() {
    let home = home();
    for (name, data) in pnxr_preview::samples::all() {
        std::fs::write(home.path().join("left").join(name), data).unwrap();
    }
    let shot = home.path().join("viewer.png");
    // left/: .., budget.xlsx, guide.md, kickoff.pptx, notes.txt, offer.docx, report.pdf, story.epub, tone.wav, torus.stl
    for (downs, mode) in [
        (1, "document"),
        (2, "document"),
        (5, "document"),
        (6, "pdf"),
        (7, "document"),
        (8, "document"),
        (9, "model"),
    ] {
        let keys = format!("{}F3", "Down ".repeat(downs));
        let run = run(home.path(), &keys, Some(&shot));
        assert_no_qml_warnings(&run);
        let viewer = &run.screen["overlay"];
        assert_eq!(viewer["mode"], mode, "{keys}: {viewer}");
        if mode == "document" {
            assert!(viewer["rich"].as_array().is_some_and(|l| !l.is_empty()), "{viewer}");
        } else {
            let url = viewer["image_url"].as_str().expect("a rendered picture");
            assert!(url.starts_with("file://") && url.ends_with(".png"), "{url}");
        }
    }
}

#[test]
fn the_settings_screen_saves_changes() {
    let home = home();
    // Down to "Show hidden files" (General has eight options), Enter.
    let run = run(home.path(), "Ctrl+, Down Down Down Down Down Down Down Down Enter", None);
    assert_no_qml_warnings(&run);
    let rows = run.screen["overlay"]["rows"].as_array().unwrap();
    let hidden = rows.iter().find(|r| r["label"] == "Show hidden files").unwrap();
    assert_eq!(hidden["value"], "yes");
    assert_eq!(hidden["changed"], true);
    let saved = std::fs::read_to_string(home.path().join("config/config.toml")).unwrap();
    assert!(saved.contains("show_hidden = true"), "{saved}");
}

#[test]
fn drives_and_connections_are_one_list() {
    let home = home();
    std::fs::create_dir_all(home.path().join("config")).unwrap();
    std::fs::write(
        home.path().join("config/config.toml"),
        "[[connections]]\nname = \"nas\"\nuri = \"sftp://me@nas.invalid/srv\"\n",
    )
    .unwrap();
    let run = run(home.path(), "Shift+F1", None);
    assert_no_qml_warnings(&run);
    let overlay = &run.screen["overlay"];
    assert_eq!(overlay["title"], "Drives", "{overlay}");
    let items: Vec<&str> =
        overlay["items"].as_array().unwrap().iter().map(|i| i.as_str().unwrap()).collect();
    assert!(items[0].starts_with("Disk     Home"), "{items:?}");
    assert!(items.iter().any(|i| i.starts_with("SFTP     nas ")), "{items:?}");
    assert_eq!(*items.last().unwrap(), "New connection…");
}

#[test]
fn settings_with_a_key_file_still_load_and_f4_edits_the_address() {
    let home = home();
    std::fs::create_dir_all(home.path().join("config")).unwrap();
    std::fs::write(
        home.path().join("config/config.toml"),
        "[[connections]]\nname = \"nas\"\nuri = \"sftp://me@nas.invalid/srv\"\n\
         identity_file = \"~/.ssh/nas.pem\"\n",
    )
    .unwrap();
    // The last row is "New connection…"; nas is just above it.
    let run = run(home.path(), "Shift+F1 End Up F4", None);
    assert_no_qml_warnings(&run);
    let overlay = &run.screen["overlay"];
    // F4 opens the connection form (there is no key file to set any more).
    assert_eq!(overlay["kind"], "form", "{overlay}");
    assert_eq!(overlay["title"], "Edit connection");
    let controls: Vec<&serde_json::Value> =
        overlay["rows"].as_array().unwrap().iter().flat_map(|r| r.as_array().unwrap()).collect();
    let text = |id: &str| controls.iter().find(|c| c["id"] == id).map(|c| c["text"].clone());
    // The user has its own field: the address does not carry it.
    assert_eq!(text("address").unwrap(), "sftp://nas.invalid/srv", "{overlay}");
    assert_eq!(text("user").unwrap(), "me", "{overlay}");
    assert!(text("summary").unwrap().as_str().unwrap().starts_with("SFTP over SSH"), "{overlay}");
}

#[test]
fn ctrl_v_pastes_the_clipboard_into_a_question() {
    let home = home();
    // Ctrl+P puts the path of the file under the cursor in the clipboard;
    // Ctrl+V types it into the next question.
    let run = run(home.path(), "Down Ctrl+P Enter F7 Ctrl+V", None);
    assert_no_qml_warnings(&run);
    let overlay = &run.screen["overlay"];
    assert_eq!(overlay["kind"], "input", "{overlay}");
    let text = overlay["text"].as_str().unwrap_or_default();
    assert!(text.ends_with("notes.txt"), "pasted: {text:?}");
}

#[test]
fn the_pack_question_lists_its_keys_in_the_key_row() {
    let home = home();
    let run = run(home.path(), "Down Shift+F5", None);
    assert_no_qml_warnings(&run);
    let overlay = &run.screen["overlay"];
    assert_eq!(overlay["kind"], "input", "{overlay}");
    assert!(!overlay["prompt"].as_str().unwrap().contains("Ctrl+O"), "{overlay}");
    assert!(overlay["hint"].as_str().unwrap().contains("Ctrl+O: more options"), "{overlay}");
}

/// A plugin that adds a column: its title and the value of each file reach
/// the window's screen description.
#[test]
fn plugin_columns_are_in_the_screen_description() {
    let home = home();
    let data = home.path().join("data");
    let plugin = data.join("plugins/lens");
    std::fs::create_dir_all(&plugin).unwrap();
    std::fs::write(
        plugin.join("plugin.json"),
        r#"{ "name": "lens", "version": "1.0.0",
             "columns": [{ "id": "chars", "title": "Chars", "match": ["*.txt"], "width": 6 }],
             "permissions": { "read": ["$SELECTION"] } }"#,
    )
    .unwrap();
    std::fs::write(
        plugin.join("main.rhai"),
        r#"if context.command == "column:chars" {
  for file in context.selection { log(read_text(file).len().to_string()); }
}"#,
    )
    .unwrap();
    let grants = home.path().join("config/plugin-grants.json");
    std::fs::create_dir_all(grants.parent().unwrap()).unwrap();
    std::fs::write(&grants, r#"{ "lens": { "read": ["$SELECTION"] } }"#).unwrap();
    let shot = home.path().join("window.png");
    let run = run(home.path(), "Ctrl+R", Some(&shot));
    assert_no_qml_warnings(&run);
    let left = &run.screen["panels"][0];
    assert_eq!(left["plugin_heads"][0]["title"], "Chars", "{left}");
    let notes = left["rows"].as_array().unwrap().iter().find(|r| r["name"] == "notes.txt").unwrap();
    // "first line\nsecond line\n" is 23 characters.
    assert_eq!(notes["cells"][0], "23");
}

#[test]
fn the_folder_text_keeps_its_formatting() {
    let home = home();
    std::fs::write(
        home.path().join("left/pnxr_folder.md"),
        "# Release files\n\nKeep **data.bin**.\n",
    )
    .unwrap();
    let run = run(home.path(), "", None);
    assert_no_qml_warnings(&run);
    let text = &run.screen["panels"][0]["folder_text"];
    assert_eq!(text[0]["heading"], 1, "{text}");
    assert!(text.to_string().contains(r#""style":"bold""#), "{text}");
}

/// The smallest window of the reviews (800×500) with a 24 point font: every
/// dialog that holds text draws without a QML complaint, and the main
/// shortcuts scroll with the keys.
#[test]
fn dialogs_draw_cleanly_in_a_small_window_with_a_large_font() {
    let home = home();
    std::fs::create_dir(home.path().join("config")).unwrap();
    std::fs::write(home.path().join("config/config.toml"), "[appearance]\nfont_size = 24\n")
        .unwrap();
    for (keys, kind) in [
        ("F1 PageDown", "help"),
        ("F9 a b o u t Enter PageDown", "message"),
        ("F9 i n s t a l l Enter PageDown", "input"),
        ("F9 i n s t a l l Enter F1 End", "message"),
        ("F9 i n s t a l l Enter m e Enter End", "confirm"),
        ("Shift+F1", "choose"),
        ("Down F3", "viewer"),
    ] {
        let run = run_with(home.path(), keys, None, &["--size=800x500"]);
        assert_no_qml_warnings(&run);
        assert_eq!(run.screen["overlay"]["kind"], kind, "{keys}: {}", run.screen["overlay"]);
    }
}

/// The real mouse, sent to the window as Qt would deliver it: a click puts the
/// cursor in the text of a form, and dragging over it selects. (Both once
/// failed in the box of the script AI, because every key press made the form
/// build its controls again, in the middle of a press.)
#[test]
fn the_mouse_moves_the_cursor_and_selects_in_a_form_text_box() {
    let home = home();
    std::fs::create_dir(home.path().join("config")).unwrap();
    std::fs::write(home.path().join("config/anthropic-api-key"), "sk-ant-demo\n").unwrap();
    let open = "F9 s c r i p t s Enter Ctrl+N Ctrl+A h e l l o w o r l d";
    let request = |run: &Run| {
        let rows = run.screen["overlay"]["rows"].as_array().expect("a form").clone();
        rows.iter()
            .flat_map(|row| row.as_array().unwrap().clone())
            .find(|c| c["id"] == "request")
            .expect("the request box")
    };
    let size = ["--size=1280x800"];

    let typed = run_with(home.path(), open, None, &size);
    assert_no_qml_warnings(&typed);
    assert_eq!(request(&typed)["cursor"], 10, "{}", request(&typed));

    // Points are relative to the box, so the window's scale does not matter.
    let clicked = run_with(home.path(), &format!("{open} Click:field-request@40,12"), None, &size);
    assert_eq!(request(&clicked)["cursor"], 5, "{}", request(&clicked));
    assert_eq!(request(&clicked)["selection"], serde_json::json!([0, 0]));

    // Whatever the size of the window (Windows gives a smaller one than asked).
    for size in ["--size=1280x800", "--size=1000x700"] {
        let dragged =
            run_with(home.path(), &format!("{open} Drag:field-request@8,12,70,12"), None, &[size]);
        let selection = request(&dragged)["selection"].clone();
        let (from, to) = (selection[0].as_u64().unwrap(), selection[1].as_u64().unwrap());
        assert!(to > from + 3, "{size}: the drag selected {selection}");
    }
}

/// SC-421: the key scripts shared with the terminal's tests (pnxr-frontend's
/// parity module) lead the real window to the same state.
#[test]
fn the_shared_scenarios_pass_in_the_window() {
    for scenario in pnxr_frontend::parity::SCENARIOS {
        let home = home();
        // The cursor starts on `..`: one Down reaches notes.txt.
        let keys = format!("Down {}", scenario.keys);
        let run = run(home.path(), &keys, None);
        assert_no_qml_warnings(&run);
        if let Err(e) = scenario.check(&run.screen, home.path()) {
            panic!("{e}");
        }
    }
}

/// SC-418: Ctrl+C and Ctrl+V on files go through the system clipboard of the
/// window (Qt's offscreen platform has one): the copy arrives, a cut moves.
#[test]
fn files_go_through_the_system_clipboard() {
    let home = home();
    let run = run(home.path(), "Down Ctrl+C Tab Ctrl+V", None);
    assert_no_qml_warnings(&run);
    assert!(home.path().join("right/notes.txt").exists(), "{}", run.screen["status"]);
    assert!(home.path().join("left/notes.txt").exists());
    let home = self::home();
    run_with(home.path(), "Down Ctrl+X Tab Ctrl+V", None, &[]);
    assert!(home.path().join("right/notes.txt").exists());
    assert!(!home.path().join("left/notes.txt").exists(), "a cut moves");
}

/// How much of the quick view (the right half of the window, between its
/// title and its footer) differs from the panel's own background: a page has
/// its paper, frame and text; an empty or blank panel has nothing.
fn drawn_in_right_half(picture: &Path) -> f64 {
    let image = image::open(picture).expect("the screenshot").to_rgb8();
    let (width, height) = image.dimensions();
    let background = image.get_pixel(width - 4, 60).0;
    let (mut drawn, mut all) = (0u64, 0u64);
    for y in 40..height.saturating_sub(120) {
        for x in width / 2 + 8..width - 8 {
            let pixel = image.get_pixel(x, y).0;
            all += 1;
            if pixel.iter().zip(background).any(|(a, b)| a.abs_diff(b) > 24) {
                drawn += 1;
            }
        }
    }
    drawn as f64 / all as f64
}

/// SC-423: turning the pages of a PDF in the quick view (Shift+PgDn) left the
/// panel empty from the second page on: the picture's size was worked out
/// from `sourceSize`, which stays 0 once the source changes.
#[test]
fn a_pdf_turned_in_the_quick_view_is_always_drawn() {
    let home = home();
    for (name, data) in pnxr_preview::samples::all() {
        std::fs::write(home.path().join("left").join(name), data).unwrap();
    }
    // left/: .., budget.xlsx, guide.md, kickoff.pptx, notes.txt, offer.docx, report.pdf, ...
    let shot = home.path().join("page.png");
    // The pause lets the first page be drawn before it is turned: the failure
    // needs a picture on show when the source changes.
    for (turns, page) in [
        ("", 1),
        ("Wait:1500 Shift+PageDown", 2),
        ("Wait:1500 Shift+PageDown Wait:1500 Shift+PageUp Wait:1500 Shift+PageDown", 2),
    ] {
        let keys = format!("{}Ctrl+Q {turns}", "Down ".repeat(6));
        let run = run(home.path(), keys.trim(), Some(&shot));
        assert_no_qml_warnings(&run);
        let view = &run.screen["panels"][1]["quick_view"];
        assert_eq!(view["info"], format!("page {page} of 3"), "{keys}: {view}");
        let drawn = drawn_in_right_half(&shot);
        assert!(drawn > 0.03, "{keys}: the page is not drawn (drawn {drawn:.3})");
    }
}
