//! The key rows under every dialog, in one place so the terminal and the
//! window show the same text, in the same order.
//!
//! The convention: one row, parts apart by
//! four spaces, each `Key: verb` (verbs in lower case; `OK` is the
//! exception), in this priority order, highest first:
//!
//! 1. the main action (`Enter: OK`, `Enter: open`, `Enter: run`…),
//! 2. the keys of the dialog's family (below) and the keys it adds,
//! 3. the hint of the focused control (forms),
//! 4. `Shift+Tab: back`, only when there is a previous question,
//! 5. `F1: help`,
//! 6. `Esc: cancel` (a question or a step) or `Esc: close` (a list or a
//!    message), always last; `Esc: clear` only where Esc empties a filter.
//!
//! When the row is too long for the width, parts drop from the lowest
//! priority up ([`fit`]): the main action and Esc never drop. Dropped keys
//! still work and F1 lists them.
//!
//! A part may lead with a status (`11 found`, `Working…`), without a key.
//!
//! `Ctrl+O` means saved / ready-made only; the Pack question's `Ctrl+O: more
//! options` goes away with the Pack form.
//!
//! Every row is built here, by the builder of its family: [`prompt`] /
//! [`question`], [`form`], [`confirm`] (decision), [`pick`], [`browse`],
//! [`manager`], [`results`], [`message`]. [`status`] puts a status in front.

/// Between two parts.
pub const SEP: &str = "    ";

/// F1: the main shortcuts.
pub const HELP: &str = "F9: all commands    Esc: close";

/// F1 when the shortcuts do not fit the window: the keys that scroll them
/// follow the main action.
pub fn help_scroll() -> String {
    "PgUp/PgDn: scroll    F9: all commands    Esc: close".to_owned()
}

/// Ctrl+J: the transfer queue. `finished`: some transfer has ended, so
/// `x` has something to remove. Entries by priority, highest first: pause,
/// resume, cancel, remove finished, auto, files at once, priority; when the
/// row is narrow `+/-` drops first, then `[/]`, then `a` ([`fit`]).
pub fn jobs(finished: bool) -> String {
    let mut parts =
        vec!["p: pause", "r: resume", "c: cancel", "+/-: priority", "[/]: files at once"];
    parts.push("a: auto");
    if finished {
        parts.push("x: remove finished");
    }
    parts.extend(["F1: help", "Esc: close"]);
    parts.join(SEP)
}

/// A copy conflict: the choice is always explicit, so there is no Enter.
pub fn conflict() -> String {
    [
        "o: overwrite",
        "s: skip",
        "r: keep both",
        "Shift+O / S / R: same for all",
        "a: abort",
        "F1: help",
        "Esc: cancel",
    ]
    .join(SEP)
}

/// The command list (F9). While a shortcut is being recorded `recording`
/// holds the command's name.
pub fn commands(recording: Option<&str>) -> String {
    match recording {
        Some(name) => status(
            &format!("Press the new shortcut for {name} (not a function key: use Ctrl+F)"),
            "Esc: cancel",
        ),
        None => manager(
            "run",
            &["Ctrl+K: shortcut", "Ctrl+F: function key", "Delete: remove shortcut", "F1: help"],
        ),
    }
}

/// The settings screen: `main` are the keys of the focused row (see
/// `Settings::keys`), `filter` what is typed in the find.
pub fn settings(main: &[&str], filter: &str) -> String {
    let mut parts: Vec<&str> = main.to_vec();
    if filter.is_empty() {
        parts.extend(["F1: help", "Type: find", "Esc: close"]);
        parts.join(SEP)
    } else {
        // Esc empties the find; with nothing typed it closes.
        parts.push("Esc: clear");
        status(&format!("Find: {filter}_"), &parts.join(SEP))
    }
}

/// The viewer: `mode` is the viewer's mode (`text`, `document`, `pdf`,
/// `image`, `model`), `diff` a comparison. Every row ends with help and Esc.
pub fn viewer(mode: &str, diff: bool) -> String {
    let keys: &[&str] = if diff {
        &["n / p: next change", "PgUp/PgDn: scroll"]
    } else {
        match mode {
            "pdf" => &["PgUp/PgDn: page", "+/-: zoom", "0: fit", "F4: hex"],
            "model" => &["Arrows: turn", "+/-: zoom", "0: reset", "F4: hex"],
            "image" => &["Arrows: move", "+/-: zoom", "0: fit", "F4: hex"],
            "document" => &["PgUp/PgDn: scroll", "F4: hex"],
            "text" => &["F2: wrap", "Shift+arrows: select", "Ctrl+C: copy", "F4: hex"],
            _ => &["F2: wrap", "F4: hex"],
        }
    };
    let mut parts: Vec<&str> = keys.to_vec();
    parts.extend(["F1: help", "Esc: close"]);
    parts.join(SEP)
}

/// The text window (View, Edit, New): the keys that matter now.
pub fn text_window(editing: bool, asking: bool, is_new: bool) -> String {
    if asking {
        return "Esc: cancel".into();
    }
    let keys: &[&str] = match (editing, is_new) {
        (false, _) => &["Ctrl+F: find", "Ctrl+G: line", "F4: edit", "h: hex"],
        (true, true) => &["Ctrl+S: create", "Tab: name/text", "Ctrl+F: find", "Ctrl+Z: undo"],
        (true, false) => &["Ctrl+S: save", "Ctrl+F: find", "Ctrl+G: line", "Ctrl+Z: undo"],
    };
    let mut parts: Vec<&str> = keys.to_vec();
    parts.extend(["F1: help", "Esc: close"]);
    parts.join(SEP)
}

/// Prompt family (one text field): `verb` is what Enter does, `extra` the
/// keys it adds (`Ctrl+O: ready-made`, `Ctrl+T: test`, `F1: help`).
pub fn prompt(verb: &str, extra: &[&str]) -> String {
    let mut parts = vec![format!("Enter: {verb}"), "Ctrl+U: clear".to_owned()];
    parts.extend(extra.iter().map(|part| (*part).to_owned()));
    parts.push("Esc: cancel".to_owned());
    parts.join(SEP)
}

/// A question with the plain `Enter: OK`.
pub fn question(extra: &[&str]) -> String {
    prompt("OK", extra)
}

/// Form family (several controls): `extra` are the keys the form adds in
/// priority order (`Ctrl+A: AI`, `Ctrl+T: test`, `Ctrl+O: saved`,
/// `Ctrl+S: save`), `control` the hint of the focused control, if any.
pub fn form(verb: &str, extra: &[&str], control: Option<&str>) -> String {
    let mut parts = vec![format!("Enter: {verb}")];
    parts.extend(extra.iter().map(|part| (*part).to_owned()));
    parts.extend(control.map(str::to_owned));
    parts.extend(["Tab: next".to_owned(), "F1: help".to_owned(), "Esc: cancel".to_owned()]);
    parts.join(SEP)
}

/// Pick-list family: Enter chooses; `esc` is `cancel` for a step of a chain,
/// `close` otherwise.
pub fn pick(filterable: bool, esc: &str) -> String {
    let extra: &[&str] = if filterable { &["Type: filter"] } else { &[] };
    list("choose", extra, esc)
}

/// Browse-list family (jump to a place): `extra` are `Backspace: up`,
/// `F2: rename`, `Delete: forget` where the list has them.
pub fn browse(extra: &[&str]) -> String {
    list("open", extra, "close")
}

/// Manager-list family: `verb` is the default row action, `extra` the
/// others (`F7: add`, `F4: edit`, `Delete: remove`, row actions).
pub fn manager(verb: &str, extra: &[&str]) -> String {
    list(verb, extra, "close")
}

/// Results-list family: `verb` is what Enter does, when it does something;
/// `extra` are `Space: mark`, sort, `Delete: trash` and plugin actions.
pub fn results(verb: Option<&str>, extra: &[&str]) -> String {
    let mut parts: Vec<String> = verb.map(|v| format!("Enter: {v}")).into_iter().collect();
    parts.extend(extra.iter().map(|part| (*part).to_owned()));
    parts.push("Esc: close".to_owned());
    parts.join(SEP)
}

/// A row of keys without an Enter part (a list whose Enter does nothing
/// special): `keys`, then `Esc: <esc>`.
pub fn keys(keys: &[String], esc: &str) -> String {
    let mut parts = keys.to_vec();
    parts.push(format!("Esc: {esc}"));
    parts.join(SEP)
}

/// Message / progress family: `main` is the Enter part when there is one.
pub fn message(main: Option<&str>, extra: &[&str]) -> String {
    let mut parts: Vec<String> = main.map(|m| format!("Enter: {m}")).into_iter().collect();
    parts.extend(extra.iter().map(|part| (*part).to_owned()));
    parts.push("Esc: close".to_owned());
    parts.join(SEP)
}

/// `row` with a status in front of it (`11 found`, `Find: x_`, `Working…`).
pub fn status(lead: &str, row: &str) -> String {
    format!("{lead}{SEP}{row}")
}

/// Keys of a few lists that are the first to go from a narrow row, in this
/// order, whatever their place (the transfer queue, the command list): what
/// is rarely needed goes before help does.
const DROP_FIRST: [&str; 5] =
    ["+/-: ", "[/]: ", "a: auto", "Delete: remove shortcut", "Ctrl+F: function key"];

/// `hint` shortened to `width` columns: the parts of [`DROP_FIRST`] go
/// first, then parts drop from the lowest priority up (the one just before
/// Esc first); the first part and Esc stay.
pub fn fit(hint: &str, width: usize) -> String {
    let mut items: Vec<&str> =
        hint.split(SEP).map(str::trim).filter(|item| !item.is_empty()).collect();
    let join = |items: &[&str]| items.join(SEP);
    for prefix in DROP_FIRST {
        if join(&items).chars().count() <= width || items.len() < 3 {
            break;
        }
        if let Some(at) = items.iter().skip(1).position(|i| i.starts_with(prefix)) {
            items.remove(at + 1);
        }
    }
    if join(&items).chars().count() <= width || items.len() < 3 {
        return join(&items);
    }
    let last = items[items.len() - 1];
    let mut kept: Vec<&str> = vec![items[0]];
    for item in &items[1..items.len() - 1] {
        let mut trial = kept.clone();
        trial.push(item);
        trial.push(last);
        if join(&trial).chars().count() > width {
            break;
        }
        kept.push(item);
    }
    kept.push(last);
    join(&kept)
}

/// A yes/no question. `default_no`: Enter says no (what cannot be undone).
pub fn confirm(default_no: bool) -> String {
    if default_no {
        ["Enter: no", "y: yes", "Esc: cancel"].join(SEP)
    } else {
        ["Enter: yes", "n: no", "Esc: cancel"].join(SEP)
    }
}

/// The quick filter bar (shown in the status line while it is open).
pub fn filter_bar() -> String {
    with_help(&list("keep", &["Ctrl+R: regex", "Ctrl+T: type"], "clear"))
}

/// A list: `verb` is what Enter does, `extra` the keys it adds, `esc` the
/// last part (`cancel` for a step of a question, `close` otherwise).
pub fn list(verb: &str, extra: &[&str], esc: &str) -> String {
    let mut parts = vec![format!("Enter: {verb}")];
    parts.extend(extra.iter().map(|part| (*part).to_owned()));
    parts.push(format!("Esc: {esc}"));
    parts.join(SEP)
}

/// `hint` with `F1: help` placed before Esc (after `Shift+Tab: back`).
pub fn with_help(hint: &str) -> String {
    let mut parts: Vec<&str> = hint.split(SEP).filter(|p| !p.is_empty()).collect();
    let at = parts.iter().rposition(|p| p.starts_with("Esc: ")).unwrap_or(parts.len());
    parts.insert(at, "F1: help");
    parts.join(SEP)
}

/// `hint` with `Shift+Tab: back` placed before help and Esc.
pub fn with_back(hint: &str) -> String {
    let mut parts: Vec<&str> = hint.split(SEP).filter(|p| !p.is_empty()).collect();
    let at = parts.iter().position(|p| p.starts_with("F1: ") || p.starts_with("Esc: "));
    parts.insert(at.unwrap_or(parts.len()), "Shift+Tab: back");
    parts.join(SEP)
}

/// `hint` for a dialog whose text does not fit: the keys that scroll it
/// follow the main action (first when `Esc` is the only other part).
pub fn with_scroll(hint: &str) -> String {
    let mut parts: Vec<&str> = hint.split(SEP).filter(|p| !p.is_empty()).collect();
    let main = parts.first().is_some_and(|p| !p.starts_with("Esc: "));
    parts.insert(usize::from(main), "PgUp/PgDn: scroll");
    parts.join(SEP)
}

/// What is wrong with `hint` as the key row of a dialog, if anything.
pub fn check(hint: &str) -> Result<(), String> {
    let parts: Vec<&str> = hint.split(SEP).collect();
    let Some(last) = parts.last() else { return Err("empty".into()) };
    if !(last.starts_with("Esc: cancel")
        || last.starts_with("Esc: close")
        || last.starts_with("Esc: clear"))
    {
        return Err(format!("{hint:?} does not end with Esc: cancel/close"));
    }
    for (i, part) in parts.iter().enumerate() {
        if part.is_empty() || part.trim() != *part || part.contains("  ") {
            return Err(format!("{hint:?}: bad separator around {part:?}"));
        }
        // A status may lead (`11 found`, `Working…`, `Find: x_`).
        if i == 0 && !part.contains(": ") && parts.len() > 1 {
            continue;
        }
        let Some((key, verb)) = part.split_once(": ") else {
            return Err(format!("{hint:?}: {part:?} is not `Key: verb`"));
        };
        if key.is_empty() || verb.is_empty() {
            return Err(format!("{hint:?}: {part:?} is not `Key: verb`"));
        }
        for bad in ["Del", "Backsp", "Escape", "Return", "PageUp", "PgDown", "PgUp "] {
            if key == bad {
                return Err(format!("{hint:?}: key name {key:?}"));
            }
        }
        let first = verb.chars().next().unwrap_or(' ');
        if first.is_uppercase() && !["OK", "AI"].iter().any(|w| verb.starts_with(w)) {
            return Err(format!("{hint:?}: verb {verb:?} is not lower case"));
        }
    }
    // The keys that scroll and clear sit right after the main action.
    let main = usize::from(parts.first().is_some_and(|p| !p.starts_with("Esc: ")));
    if let Some(at) = parts.iter().position(|p| p.starts_with("PgUp/PgDn: scroll"))
        && at > main
    {
        return Err(format!("{hint:?}: scroll must follow the main action"));
    }
    if let Some(at) = parts.iter().position(|p| p.starts_with("Ctrl+U: clear"))
        && at > main
    {
        return Err(format!("{hint:?}: clear must come first among the keys"));
    }
    // Back, help and Esc keep their places.
    let at = |prefix: &str| parts.iter().position(|p| p.starts_with(prefix));
    if let (Some(back), Some(help)) = (at("Shift+Tab: "), at("F1: "))
        && back > help
    {
        return Err(format!("{hint:?}: back must come before help"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shared_rows_follow_the_convention() {
        for hint in [
            HELP,
            &jobs(true),
            &jobs(false),
            &conflict(),
            &question(&[]),
            &confirm(true),
            &confirm(false),
        ] {
            check(hint).unwrap();
        }
        check(&list("open", &["Delete: remove"], "close")).unwrap();
    }

    #[test]
    fn back_goes_before_help_and_esc() {
        let hint = with_back(&question(&["F1: help"]));
        check(&hint).unwrap();
        assert!(hint.ends_with("Shift+Tab: back    F1: help    Esc: cancel"), "{hint}");
        assert_eq!(with_back("Esc: close"), "Shift+Tab: back    Esc: close");
    }

    #[test]
    fn the_scroll_keys_keep_the_order() {
        assert_eq!(with_scroll("Esc: close"), "PgUp/PgDn: scroll    Esc: close");
        let hint = with_scroll(&with_back(&confirm(false)));
        check(&hint).unwrap();
        assert!(hint.starts_with("Enter: yes    PgUp/PgDn: scroll    n: no"), "{hint}");
    }

    #[test]
    fn every_family_builds_a_row_that_passes() {
        for hint in [
            prompt("rename", &["F1: help"]),
            form("search", &["Ctrl+A: AI", "Ctrl+O: saved"], Some("Space: flip")),
            pick(true, "cancel"),
            pick(false, "close"),
            browse(&["Backspace: up", "Delete: forget"]),
            manager("run", &["F7: add", "F4: edit", "Delete: remove"]),
            results(None, &["Space: mark", "Delete: trash"]),
            message(Some("next"), &["PgUp/PgDn: scroll"]),
            message(None, &[]),
            status("11 found", &results(Some("show"), &[])),
        ] {
            check(&hint).unwrap_or_else(|e| panic!("{e}"));
        }
    }

    #[test]
    fn a_short_row_drops_the_lowest_priority_parts_first() {
        let row = form("search", &["Ctrl+A: AI", "Ctrl+O: saved"], Some("Space: flip"));
        assert_eq!(fit(&row, 200), row);
        let narrow = fit(&row, 50);
        assert!(narrow.starts_with("Enter: search    Ctrl+A: AI"), "{narrow}");
        assert!(narrow.ends_with("Esc: cancel") && !narrow.contains("F1"), "{narrow}");
        assert_eq!(fit(&row, 10), "Enter: search    Esc: cancel");
    }

    #[test]
    fn the_viewer_row_follows_its_mode() {
        assert_eq!(
            viewer("text", false),
            "F2: wrap    Shift+arrows: select    Ctrl+C: copy    F4: hex    F1: help    Esc: close"
        );
        assert_eq!(viewer("hex", false), "F2: wrap    F4: hex    F1: help    Esc: close");
        assert_eq!(
            viewer("document", false),
            "PgUp/PgDn: scroll    F4: hex    F1: help    Esc: close"
        );
        assert_eq!(
            viewer("pdf", false),
            "PgUp/PgDn: page    +/-: zoom    0: fit    F4: hex    F1: help    Esc: close"
        );
        assert_eq!(
            viewer("image", false),
            "Arrows: move    +/-: zoom    0: fit    F4: hex    F1: help    Esc: close"
        );
        assert_eq!(
            viewer("model", false),
            "Arrows: turn    +/-: zoom    0: reset    F4: hex    F1: help    Esc: close"
        );
        assert_eq!(
            viewer("text", true),
            "n / p: next change    PgUp/PgDn: scroll    F1: help    Esc: close"
        );
        for mode in ["text", "document", "pdf", "image", "model"] {
            for diff in [false, true] {
                check(&viewer(mode, diff)).unwrap_or_else(|e| panic!("{mode}: {e}"));
            }
        }
    }

    #[test]
    fn the_queue_drops_priority_then_files_at_once_then_auto_when_narrow() {
        let row = jobs(true);
        check(&row).unwrap();
        assert_eq!(fit(&row, 400), row);
        // Priority goes first, then files at once, then auto; the rest stays.
        let base =
            "p: pause    r: resume    c: cancel    x: remove finished    F1: help    Esc: close";
        let low = base.chars().count();
        for width in (low..=row.chars().count()).rev() {
            let shown = fit(&row, width);
            if shown.contains("+/-") {
                continue;
            }
            assert!(!shown.contains("+/-: priority"));
            if shown.contains("[/]") {
                assert!(shown.contains("a: auto"), "{shown}");
            }
            assert!(shown.contains("p: pause") && shown.contains("F1: help"), "{shown}");
        }
        assert_eq!(fit(&row, low), base);
        // Nothing finished: nothing to remove.
        assert!(!jobs(false).contains("remove finished"));
    }

    #[test]
    fn the_command_list_keeps_run_shortcut_and_help_when_narrow() {
        let row = commands(None);
        check(&row).unwrap();
        assert_eq!(fit(&row, 60), "Enter: run    Ctrl+K: shortcut    F1: help    Esc: close");
        let recording = commands(Some("Copy"));
        check(&recording).unwrap();
        assert!(recording.starts_with("Press the new shortcut for Copy"), "{recording}");
        assert!(recording.ends_with("Esc: cancel"), "{recording}");
    }

    #[test]
    fn the_conflict_and_help_rows_end_with_help_and_esc() {
        assert!(conflict().ends_with("a: abort    F1: help    Esc: cancel"));
        check(&conflict()).unwrap();
        assert_eq!(help_scroll(), "PgUp/PgDn: scroll    F9: all commands    Esc: close");
        check(&help_scroll()).unwrap();
    }

    #[test]
    fn the_settings_row_leads_with_the_find_while_it_is_typed() {
        let row = settings(&["Enter: change", "←/→: change", "Delete: default"], "");
        assert_eq!(
            row,
            "Enter: change    ←/→: change    Delete: default    F1: help    Type: find    Esc: close"
        );
        check(&row).unwrap();
        let find = settings(&["Enter: change"], "reg");
        assert_eq!(find, "Find: reg_    Enter: change    Esc: clear");
        check(&find).unwrap();
    }

    #[test]
    fn a_help_page_joins_a_row_before_esc() {
        assert_eq!(
            with_help("Enter: choose    Esc: close"),
            "Enter: choose    F1: help    Esc: close"
        );
        assert_eq!(
            with_help(&with_back("Enter: choose    Esc: cancel")),
            "Enter: choose    Shift+Tab: back    F1: help    Esc: cancel"
        );
    }

    #[test]
    fn odd_rows_are_refused() {
        assert!(check("Enter: OK    Esc: back").is_err());
        assert!(check("Enter: OK    F1: help    PgUp/PgDn: scroll    Esc: close").is_err());
        assert!(check("Enter: OK    Del: remove    Esc: close").is_err());
        assert!(check("Enter: OK  Esc: close").is_err());
        assert!(check("Enter: OK    Esc: cancel    Ctrl+U: clear").is_err());
        assert!(check("Esc: close    Enter: Open").is_err());
    }
}
