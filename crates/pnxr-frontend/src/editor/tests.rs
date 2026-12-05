use super::*;
use crate::functions::{Entry, EntryKind};

/// A field from `text`, the cursor at `|`.
fn field(text: &str) -> TextField {
    let at = text.find('|').expect("a | for the cursor");
    let plain = text.replacen('|', "", 1);
    let mut f = TextField::new(&plain);
    f.set_cursor(plain[..at].chars().count());
    f
}

/// The field as text with the cursor shown as `|`.
fn show(f: &TextField) -> String {
    let mut chars: Vec<char> = f.text().chars().collect();
    chars.insert(f.cursor(), '|');
    chars.into_iter().collect()
}

fn vocabulary() -> Arc<Vec<Entry>> {
    let mut v = Vec::new();
    let mut f = |name: &str, signature: &str, summary: &str| {
        v.push(Entry {
            name: name.into(),
            kind: EntryKind::Function,
            group: "g".into(),
            signature: signature.into(),
            summary: summary.into(),
            access: String::new(),
            plugin: String::new(),
            example: String::new(),
        })
    };
    f("read_text", "read_text(path: string) -> string", "Reads a file.");
    f("copy", "copy(sources: string[], destination: string, options?: map) -> Job", "Copies.");
    f("today", "today() -> string", "The date.");
    f("log", "log(a, b, ...)", "Prints.");
    v.push(Entry {
        name: "exists".into(),
        kind: EntryKind::Method,
        group: "m".into(),
        signature: "exists() -> bool".into(),
        summary: "Whether it is there.".into(),
        access: String::new(),
        plugin: String::new(),
        example: String::new(),
    });
    v.push(Entry {
        name: "text.stats".into(),
        kind: EntryKind::PluginFunction,
        group: "p".into(),
        signature: "text.stats(path: string) -> TextStats".into(),
        summary: "Counts.".into(),
        access: "apis".into(),
        plugin: "text-tools".into(),
        example: String::new(),
    });
    Arc::new(v)
}

fn editor() -> CodeEditor {
    CodeEditor::with_vocabulary(vocabulary())
}

fn press(ed: &mut CodeEditor, f: &mut TextField, keys: &[&str]) {
    for k in keys {
        let p = if k.chars().count() == 1 {
            KeyPress::char(k.chars().next().unwrap())
        } else {
            KeyPress::chord(k)
        };
        ed.key(f, &p);
    }
}

fn type_text(ed: &mut CodeEditor, f: &mut TextField, text: &str) {
    for c in text.chars() {
        let p = if c == '\n' { KeyPress::key(Key::Enter) } else { KeyPress::char(c) };
        ed.key(f, &p);
    }
}

#[test]
fn enter_keeps_the_indent_and_opens_a_block() {
    let mut ed = editor();
    let mut f = field("    let a = 1;|");
    press(&mut ed, &mut f, &["Enter"]);
    assert_eq!(show(&f), "    let a = 1;\n    |");
    let mut f = field("for x in y {|");
    press(&mut ed, &mut f, &["Enter"]);
    assert_eq!(show(&f), "for x in y {\n    |");
    let mut f = field("if a {|}");
    press(&mut ed, &mut f, &["Enter"]);
    assert_eq!(show(&f), "if a {\n    |\n}");
}

#[test]
fn brackets_and_quotes_close_and_are_stepped_over() {
    let mut ed = editor();
    let mut f = field("|");
    type_text(&mut ed, &mut f, "log(\"a\")");
    assert_eq!(show(&f), "log(\"a\")|");
    let mut f = field("|");
    type_text(&mut ed, &mut f, "[1, 2");
    assert_eq!(show(&f), "[1, 2|]");
    // A quote after a word is not a pair (it is an apostrophe).
    let mut f = field("don|");
    type_text(&mut ed, &mut f, "'");
    assert_eq!(show(&f), "don'|");
}

#[test]
fn backspace_removes_a_pair_and_back_to_the_tab_stop() {
    let mut ed = editor();
    let mut f = field("f(|)");
    press(&mut ed, &mut f, &["Backspace"]);
    assert_eq!(show(&f), "f|");
    let mut f = field("      |x");
    press(&mut ed, &mut f, &["Backspace"]);
    assert_eq!(show(&f), "    |x");
}

#[test]
fn tab_indents_and_shift_tab_unindents_lines() {
    let mut ed = editor();
    let mut f = field("a|");
    press(&mut ed, &mut f, &["Tab"]);
    assert_eq!(show(&f), "a   |");
    let mut f = field("|a\nb\nc");
    press(&mut ed, &mut f, &["Shift+Down", "Shift+Down", "Tab"]);
    assert_eq!(f.text(), "    a\n    b\nc");
    press(&mut ed, &mut f, &["Shift+Tab"]);
    assert_eq!(f.text(), "a\nb\nc");
}

#[test]
fn comment_toggle_works_on_the_selected_lines() {
    let mut ed = editor();
    let mut f = field("  a|\n  b\n");
    press(&mut ed, &mut f, &["Ctrl+/"]);
    assert_eq!(f.text(), "  // a\n  b\n");
    press(&mut ed, &mut f, &["Ctrl+/"]);
    assert_eq!(f.text(), "  a\n  b\n");
    let mut f = field("|a\nb\n");
    press(&mut ed, &mut f, &["Shift+Down", "Shift+Down", "Ctrl+/"]);
    assert_eq!(f.text(), "// a\n// b\n");
}

#[test]
fn up_and_down_keep_the_column() {
    let mut ed = editor();
    let mut f = field("abcdef\nab\nabcdef|");
    press(&mut ed, &mut f, &["Up", "Up"]);
    assert_eq!(show(&f), "abcdef|\nab\nabcdef");
    let mut f = field("abcdef|\nab\nabcdef");
    press(&mut ed, &mut f, &["Down"]);
    assert_eq!(show(&f), "abcdef\nab|\nabcdef");
    press(&mut ed, &mut f, &["Down"]);
    assert_eq!(show(&f), "abcdef\nab\nabcdef|");
}

#[test]
fn home_goes_to_the_text_then_to_the_column_zero() {
    let mut ed = editor();
    let mut f = field("    ab|c");
    press(&mut ed, &mut f, &["Home"]);
    assert_eq!(show(&f), "    |abc");
    press(&mut ed, &mut f, &["Home"]);
    assert_eq!(show(&f), "|    abc");
}

#[test]
fn undo_groups_typing_and_redo_comes_back() {
    let mut ed = editor();
    let mut f = field("|");
    type_text(&mut ed, &mut f, "abc");
    press(&mut ed, &mut f, &["Enter"]);
    type_text(&mut ed, &mut f, "de");
    assert_eq!(f.text(), "abc\nde");
    press(&mut ed, &mut f, &["Ctrl+Z"]);
    assert_eq!(f.text(), "abc\n");
    press(&mut ed, &mut f, &["Ctrl+Z"]);
    assert_eq!(f.text(), "abc");
    press(&mut ed, &mut f, &["Ctrl+Z"]);
    assert_eq!(f.text(), "");
    press(&mut ed, &mut f, &["Ctrl+Y"]);
    assert_eq!(f.text(), "abc");
}

#[test]
fn copy_cut_and_paste_use_the_selection() {
    let mut ed = editor();
    let mut f = field("|abc def");
    press(&mut ed, &mut f, &["Ctrl+Shift+Right"]);
    press(&mut ed, &mut f, &["Ctrl+X"]);
    assert_eq!(f.text(), " def");
    press(&mut ed, &mut f, &["End", "Ctrl+V"]);
    assert_eq!(f.text(), " defabc");
    // Without a selection, Ctrl+C copies the line.
    let mut f = field("one|\ntwo");
    press(&mut ed, &mut f, &["Ctrl+C"]);
    assert_eq!(ed.clipboard(), "one\n");
}

#[test]
fn find_selects_the_next_match_and_wraps() {
    let mut ed = editor();
    let mut f = field("|one two one");
    press(&mut ed, &mut f, &["Ctrl+F"]);
    type_text(&mut ed, &mut f, "one");
    press(&mut ed, &mut f, &["Enter"]);
    assert_eq!(ed.selection(&f), Some((0, 3)));
    press(&mut ed, &mut f, &["Enter"]);
    assert_eq!(ed.selection(&f), Some((8, 11)));
    press(&mut ed, &mut f, &["Enter"]);
    assert_eq!(ed.selection(&f), Some((0, 3)));
    assert!(ed.note.starts_with("Match 1 of 2"));
    press(&mut ed, &mut f, &["Esc"]);
    assert!(!ed.prompting());
}

#[test]
fn go_to_line_puts_the_cursor_on_the_text_of_the_line() {
    let mut ed = editor();
    let mut f = field("|a\nb\n  c\nd");
    press(&mut ed, &mut f, &["Ctrl+G"]);
    type_text(&mut ed, &mut f, "3");
    press(&mut ed, &mut f, &["Enter"]);
    assert_eq!(show(&f), "a\nb\n  |c\nd");
}

#[test]
fn the_view_follows_the_cursor() {
    let mut ed = editor();
    ed.rows = 3;
    let text: String = (0..10).map(|n| format!("l{n}\n")).collect();
    let mut f = field(&format!("|{text}"));
    press(&mut ed, &mut f, &["Down", "Down", "Down", "Down", "Down"]);
    assert_eq!(ed.top, 3);
    press(&mut ed, &mut f, &["Ctrl+Home"]);
    assert_eq!(ed.top, 0);
}

#[test]
fn completion_opens_after_two_letters_and_accepts_with_enter() {
    let mut ed = editor();
    let mut f = field("|");
    type_text(&mut ed, &mut f, "r");
    assert!(ed.popup.is_none());
    type_text(&mut ed, &mut f, "e");
    let popup = ed.popup.as_ref().expect("a list after two letters");
    assert_eq!(popup.items[0].label, "read_text");
    press(&mut ed, &mut f, &["Enter"]);
    // The call is written with its parentheses, the cursor inside.
    assert_eq!(show(&f), "read_text(|)");
    assert!(ed.popup.is_none());
}

#[test]
fn completion_can_be_turned_off_and_asked_for() {
    let mut ed = editor();
    ed.auto_complete = false;
    let mut f = field("|");
    type_text(&mut ed, &mut f, "to");
    assert!(ed.popup.is_none());
    press(&mut ed, &mut f, &["Ctrl+Space"]);
    assert_eq!(ed.popup.as_ref().unwrap().items[0].label, "today");
    press(&mut ed, &mut f, &["Tab"]);
    // A function without arguments puts the cursor after the parentheses.
    assert_eq!(show(&f), "today()|");
}

#[test]
fn a_dot_offers_methods_and_a_call_api_string_the_plugin_functions() {
    let mut ed = editor();
    let mut f = field("f|");
    type_text(&mut ed, &mut f, ".");
    let popup = ed.popup.as_ref().expect("methods after a dot");
    assert_eq!(popup.items[0].label, "exists");
    press(&mut ed, &mut f, &["Esc"]);
    assert!(ed.popup.is_none());
    let mut f = field("call_api(\"|\")");
    press(&mut ed, &mut f, &["Ctrl+Space"]);
    let popup = ed.popup.as_ref().expect("plugin functions in the string");
    assert_eq!(popup.items[0].label, "text.stats");
    press(&mut ed, &mut f, &["Enter"]);
    assert_eq!(show(&f), "call_api(\"text.stats|\")");
}

#[test]
fn names_defined_in_the_script_are_offered() {
    let mut ed = editor();
    let mut f = field("let counter = 0;\nfor file in selection {}\nco|");
    press(&mut ed, &mut f, &["Ctrl+Space"]);
    let labels: Vec<&str> =
        ed.popup.as_ref().unwrap().items.iter().map(|c| c.label.as_str()).collect();
    assert!(labels.contains(&"counter"), "{labels:?}");
    let mut f = field("let counter = 0;\nfor file in selection {}\nfi|");
    press(&mut ed, &mut f, &["Ctrl+Space"]);
    let labels: Vec<&str> =
        ed.popup.as_ref().unwrap().items.iter().map(|c| c.label.as_str()).collect();
    assert!(labels.contains(&"file"), "{labels:?}");
}

#[test]
fn the_signature_shows_the_argument_being_written() {
    let ed = editor();
    let f = field("copy(files, |");
    let s = ed.signature(&f).expect("a signature inside the call");
    assert!(s.text.starts_with("copy("));
    let (a, b) = s.current.unwrap();
    let shown: String = s.text.chars().skip(a).take(b - a).collect();
    assert_eq!(shown, "destination: string");
    let f = field("copy(f(1), g(2), |");
    let s = ed.signature(&f).unwrap();
    let (a, b) = s.current.unwrap();
    assert_eq!(s.text.chars().skip(a).take(b - a).collect::<String>(), "options?: map");
    // Outside any call: nothing.
    assert!(ed.signature(&field("let a = |")).is_none());
}

#[test]
fn errors_are_found_with_f8() {
    let mut ed = editor();
    ed.errors = vec![(2, "unexpected".into()), (5, "missing )".into())];
    let mut f = field("|a\nb\n  c\nd\ne\nf");
    press(&mut ed, &mut f, &["F8"]);
    assert_eq!(show(&f), "a\nb\n  |c\nd\ne\nf");
    assert!(ed.note.contains("Line 3"));
    press(&mut ed, &mut f, &["F8"]);
    assert_eq!(f.cursor(), "a\nb\n  c\nd\ne\n".chars().count());
    press(&mut ed, &mut f, &["F8"]);
    assert_eq!(f.cursor(), "a\nb\n  ".chars().count());
}

#[test]
fn escape_closes_things_one_at_a_time_and_then_leaves() {
    let mut ed = editor();
    let mut f = field("to|");
    press(&mut ed, &mut f, &["Ctrl+Space"]);
    assert!(ed.popup.is_some());
    assert_eq!(ed.key(&mut f, &KeyPress::key(Key::Esc)), CodeEvent::Changed);
    assert!(ed.popup.is_none());
    assert_eq!(ed.key(&mut f, &KeyPress::key(Key::Esc)), CodeEvent::Cancel);
}

#[test]
fn ctrl_l_asks_for_the_catalogue_and_ctrl_a_is_left_to_the_form() {
    let mut ed = editor();
    let mut f = field("|");
    assert_eq!(ed.key(&mut f, &KeyPress::chord("Ctrl+L")), CodeEvent::Catalog);
    assert_eq!(ed.key(&mut f, &KeyPress::chord("Ctrl+A")), CodeEvent::None);
}
