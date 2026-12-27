//! The Scripts dialog: the user's scripts as a manager list, one
//! form to change a script (Code, Metadata, Sandbox test) and the AI helper
//! to create or change one. Scripts are automations on the user's files,
//! written by hand or by the AI with the built-in script library.
//!
//! Nothing is written before Save. Shortcuts and function keys are never
//! given here, only in the command list (F9): a rename keeps them, because
//! the command is known by the `id` of the script's header.

use std::path::{Path, PathBuf};

use super::*;
use crate::dialogs::{AiTarget, FormDialog, FormPurpose, ScriptState};
use crate::form::{Control, Form, FormEvent, FormKey, ListRow, Tone};
use crate::hints;
use crate::manager::{self, ManagerRow};
use crate::masks::AiScript;
use crate::scripts::{self, Meta, Script};
use pnxr_host::privileges::{Privileges, Reach};

/// The longest file name, title and description of a script: they are shown in
/// the Scripts list, and the Scripts window must hold them on a line.
const NAME_MAX: usize = 24;
const TITLE_MAX: usize = 28;
const DESCRIPTION_MAX: usize = 48;
/// The choice for a script that fits none of the command list's categories.
const OTHER: &str = "Other (in Scripts)";

/// The tabs of the script form.
const TABS: [&str; 4] = ["Code", "Metadata", "Privileges", "Sandbox test"];
const TAB_CODE: usize = 0;
const TAB_PRIVILEGES: usize = 2;
const TAB_TEST: usize = 3;
/// The scopes of the read and change switches, in the order of their choices.
const REACHES: [Reach; 4] = {
    use Reach::*;
    [None, Panel, Other, Any]
};
const REACH_CHOICES: [&str; 4] = ["Nothing", "Active panel", "Other panel", "Anywhere"];

impl App {
    // ----------------------------------------------------------------- list

    /// Settings > Scripts… (and Tools): the list of the user's scripts.
    pub(super) fn open_scripts(&mut self) {
        self.history.clear();
        let dialog = self.scripts_dialog(String::new(), 0);
        self.overlay = Some(Overlay::Choose(dialog));
    }

    fn scripts_dialog(&self, query: String, cursor: usize) -> ChooseDialog {
        let all = scripts::list(&self.context.paths.scripts_dir());
        let rows: Vec<ManagerRow> = all
            .iter()
            .map(|s| ManagerRow {
                name: s.title().to_owned(),
                detail: s.meta.description.clone(),
                fixed: false,
            })
            .collect();
        let shown = manager::filter(&rows, &query);
        let files: Vec<PathBuf> = shown.iter().map(|&i| all[i].file.clone()).collect();
        let mut items = manager::lines(&rows, &shown);
        let footer = if all.is_empty() {
            items.push("No scripts yet: Ctrl+N writes one, Ctrl+A has the AI write it.".into());
            hints::manager("new", &["Ctrl+A: AI"])
        } else if shown.is_empty() {
            items.push("No script matches.".into());
            hints::manager("new", &["Ctrl+A: AI", "Backspace: erase"])
        } else {
            hints::manager("run", &["F4: edit", "Ctrl+A: AI", "Ctrl+N: new", "Delete: remove"])
        };
        let footer = if query.is_empty() {
            footer
        } else {
            hints::status(&format!("Filter: {query}_"), &footer)
        };
        let mut dialog = ChooseDialog::new(
            "Scripts: automations on your files",
            items,
            ChoosePurpose::Scripts(files),
        );
        dialog.footer = footer;
        dialog.cursor = cursor.min(dialog.items.len().saturating_sub(1));
        dialog.query = Some(query);
        dialog
    }

    fn refresh_scripts(&self, dialog: &mut ChooseDialog) {
        let query = dialog.query.clone().unwrap_or_default();
        *dialog = self.scripts_dialog(query, dialog.cursor);
    }

    /// Keys of the scripts list; `None`: not one of its keys.
    pub(super) fn scripts_key(
        &mut self,
        dialog: &mut ChooseDialog,
        press: &KeyPress,
    ) -> Option<bool> {
        let ChoosePurpose::Scripts(files) = &dialog.purpose else { return None };
        let file = files.get(dialog.cursor).cloned();
        let key = press.plain();
        let mut query = dialog.query.clone().unwrap_or_default();
        let ctrl = press.chord.ctrl && !press.chord.alt;
        match (key, press.text) {
            (Some(Key::F(4)), _) => {
                match file.and_then(|f| self.script_named(&f)) {
                    Some(script) => self.edit_script(&script),
                    None => self.set_error("No script to edit"),
                }
                return Some(false);
            }
            (None, _) if ctrl && press.chord.key == Key::Char('n') => {
                self.new_script(None);
                return Some(false);
            }
            (None, _) if ctrl && press.chord.key == Key::Char('a') => {
                self.create_script_with_ai();
                return Some(false);
            }
            (Some(Key::Delete), _) => {
                if let Some(script) = file.and_then(|f| self.script_named(&f)) {
                    self.overlay = Some(super::forget_question(
                        Forget::Script(script.file.clone()),
                        format!(
                            "Remove the script \"{}\"? It goes to the .removed folder of your \
                             scripts, and its shortcut and button name are dropped.",
                            script.title()
                        ),
                    ));
                    return Some(false);
                }
                return Some(true);
            }
            (Some(Key::Backspace), _) => {
                query.pop();
            }
            (_, Some(c)) if !ctrl && !press.chord.alt && !c.is_control() => query.push(c),
            _ => return None,
        }
        dialog.query = Some(query);
        dialog.cursor = 0;
        self.refresh_scripts(dialog);
        Some(true)
    }

    fn script_named(&self, file: &Path) -> Option<Script> {
        scripts::list(&self.context.paths.scripts_dir()).into_iter().find(|s| s.file == file)
    }

    /// Enter on a row: run it on the active panel (on the empty list: new).
    pub(super) fn script_chosen(&mut self, files: Vec<PathBuf>, cursor: usize) {
        match files.get(cursor) {
            Some(file) => self.plugin_chosen(super::PluginChoice::UserScript(file.clone())),
            None => self.new_script(None),
        }
    }

    /// A script was removed (the question was answered yes).
    pub(super) fn forget_script(&mut self, file: &Path) {
        if let Some(script) = self.script_named(file) {
            let id = format!("script.{}", script.id());
            match scripts::remove(file) {
                Ok(_) => {
                    crate::settings::clear_keys_of(&mut self.context.config, &id);
                    self.context.config.labels.remove(&id);
                    self.save_settings();
                    self.apply_key_overrides();
                    self.set_status(format!("Removed the script \"{}\"", script.title()));
                }
                Err(e) => self.set_error(format!("Cannot remove it: {e}")),
            }
        }
        self.open_scripts();
    }

    // ----------------------------------------------------------------- form

    /// The form for a new script: from the template, or holding `source`
    /// (an answer of the AI).
    pub(super) fn new_script(&mut self, source: Option<(String, String)>) {
        let (name, source) = source.unwrap_or_else(|| {
            let name = self.free_script_name("new-script.rhai");
            (name, scripts::template("New script"))
        });
        let state = ScriptState { file: None, id: String::new(), testing: None };
        let form = Self::script_form(&name, &source, &state);
        self.overlay =
            Some(Overlay::Form(FormDialog { form, purpose: FormPurpose::Script(Box::new(state)) }));
    }

    fn free_script_name(&self, wanted: &str) -> String {
        let dir = self.context.paths.scripts_dir();
        if !dir.join(wanted).exists() {
            return wanted.to_owned();
        }
        let stem = wanted.strip_suffix(".rhai").unwrap_or(wanted);
        (2..)
            .map(|n| format!("{stem}-{n}.rhai"))
            .find(|name| !dir.join(name).exists())
            .unwrap_or_else(|| wanted.to_owned())
    }

    fn edit_script(&mut self, script: &Script) {
        let source = std::fs::read_to_string(&script.file).unwrap_or_default();
        let state = ScriptState {
            file: Some(script.file.clone()),
            id: script.id().to_owned(),
            testing: None,
        };
        let form = Self::script_form(&script.name, &source, &state);
        self.overlay =
            Some(Overlay::Form(FormDialog { form, purpose: FormPurpose::Script(Box::new(state)) }));
    }

    /// The form for `source` saved (or to be saved) as `name`.
    fn script_form(name: &str, source: &str, _state: &ScriptState) -> Form {
        let meta = scripts::parse(source);
        // A line that cannot be read shows the default; saving writes what the tab says.
        let privileges = Privileges::of_source(source).unwrap_or_default();
        let code = scripts::with_meta(source, &Meta::default());
        let title = if source.is_empty() { "New script" } else { "Edit script" };
        let controls = vec![
            Control::code(
                "code",
                code.trim_start_matches('\n'),
                Some(pnxr_preview::syntax::Language::Rhai),
                4,
            )
            .on_tab(TAB_CODE),
            Control::text("name", "File name   ", name).max_len(NAME_MAX).on_tab(1),
            Control::text("title", "Title       ", &meta.title).max_len(TITLE_MAX).on_tab(1),
            Control::text("description", "Description ", &meta.description)
                .max_len(DESCRIPTION_MAX)
                .on_tab(1),
            Self::category_control(&meta.category).on_tab(1),
            Control::text("short", "Button name ", &meta.short).width(8).max_len(8).on_tab(1),
            Control::read_only(
                "note",
                "",
                "The title and description show in the list and in F9; keys are given in F9.",
            )
            .on_tab(1),
            Self::reach_control("read", "Read files   ", privileges.read).on_tab(TAB_PRIVILEGES),
            Self::reach_control("write", "Change files ", privileges.write).on_tab(TAB_PRIVILEGES),
            Control::text("run", "Run programs ", &privileges.run.join(" "))
                .max_len(80)
                .on_tab(TAB_PRIVILEGES),
            Control::text("net", "Network hosts", &privileges.net.join(" "))
                .max_len(80)
                .on_tab(TAB_PRIVILEGES),
            Control::text("api", "Plugin calls ", &privileges.api.join(" "))
                .max_len(80)
                .on_tab(TAB_PRIVILEGES),
            Control::read_only(
                "privnote",
                "",
                "Change: write, rename, move, delete, pack, unpack.",
            )
            .on_tab(TAB_PRIVILEGES),
            Control::read_only("privnote2", "", "Programs, hosts, calls: names with spaces.")
                .on_tab(TAB_PRIVILEGES),
            Control::read_only(
                "testline",
                "",
                "Ctrl+T runs the script on sample files in a scratch folder.",
            )
            .on_tab(TAB_TEST),
            Control::list("log", "").on_tab(TAB_TEST),
        ];
        let mut form = Form::new(title, "save", controls)
            .with_tabs(&TABS)
            .with_keys(&[FormKey::Ai, FormKey::Test, FormKey::Save])
            .with_extra(&["Ctrl+L: functions"])
            .with_tab_keys(TAB_TEST, &[FormKey::Test, FormKey::Save], false)
            .with_tab_keys(1, &[FormKey::Ai, FormKey::Test, FormKey::Save], false)
            .with_tab_keys(TAB_PRIVILEGES, &[FormKey::Test, FormKey::Save], false)
            .with_tab_focus();
        form.focus = 0;
        if let Some(window) = form.code_window("code") {
            window.vocabulary = script_vocabulary();
        }
        form
    }

    /// A choice of where a script may read or change files.
    fn reach_control(id: &'static str, label: &str, reach: Reach) -> Control {
        let at = REACHES.iter().position(|r| *r == reach).unwrap_or(0);
        Control::option(id, label, &REACH_CHOICES, at)
    }

    /// The privileges the Privileges tab shows.
    fn form_privileges(form: &Form) -> Privileges {
        let reach = |id: &str| {
            let chosen = form.value(id);
            REACH_CHOICES
                .iter()
                .position(|c| *c == chosen)
                .map(|i| REACHES[i])
                .unwrap_or(Reach::None)
        };
        let list = |id: &str| -> Vec<String> {
            form.value(id)
                .split(|c: char| c.is_whitespace() || c == '+' || c == ',')
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect()
        };
        Privileges {
            read: reach("read"),
            write: reach("write"),
            run: list("run"),
            net: list("net"),
            api: list("api"),
        }
    }

    /// The category choice: the built-in categories, or Other.
    fn category_control(current: &str) -> Control {
        let mut values: Vec<&str> = pnxr_config::Category::ALL.iter().map(|c| c.title()).collect();
        values.push(OTHER);
        let chosen = Self::category_choice(current);
        let at = values.iter().position(|v| *v == chosen).unwrap_or(values.len() - 1);
        Control::option("category", "Category    ", &values, at)
    }

    /// The option that stands for the category `name` written in a script.
    fn category_choice(name: &str) -> String {
        pnxr_config::Category::ALL
            .iter()
            .map(|c| c.title())
            .find(|title| title.eq_ignore_ascii_case(name.trim()))
            .unwrap_or(OTHER)
            .to_owned()
    }

    /// What goes into the script's header for a category choice: nothing for
    /// Other, which the command list puts under Scripts.
    fn category_of(choice: &str) -> String {
        if choice == OTHER { String::new() } else { choice.to_owned() }
    }

    /// The text the form would save: header from Metadata, then the code.
    fn script_source(form: &Form, id: &str, name: &str) -> String {
        let id = if id == name { String::new() } else { id.to_owned() };
        let meta = Meta {
            title: form.value("title").trim().to_owned(),
            description: form.value("description").trim().to_owned(),
            category: Self::category_of(&form.value("category")),
            short: form.value("short").trim().to_owned(),
            id,
            // The default is written as no line, so a script keeps its header short.
            privileges: {
                let privileges = Self::form_privileges(form);
                if privileges == Privileges::default() {
                    String::new()
                } else {
                    privileges.to_line()
                }
            },
        };
        let mut code = form.value("code");
        if !code.ends_with('\n') {
            code.push('\n');
        }
        scripts::with_meta(&code, &meta)
    }

    /// A key in the script form.
    pub(super) fn script_form_key(
        &mut self,
        mut dialog: FormDialog,
        mut state: Box<ScriptState>,
        press: KeyPress,
    ) -> Option<Overlay> {
        let auto = self.context.config.general.script_autocomplete;
        if let Some(window) = dialog.form.code_window("code") {
            window.auto_complete = auto;
        }
        let event = dialog.form.key(&press);
        if let Some(text) = dialog.form.take_copied() {
            self.copy_text(text, "the selection");
        }
        if event == FormEvent::Changed {
            check_code(&mut dialog.form);
        }
        if press.chord.ctrl
            && press.chord.key == Key::Char('l')
            && dialog.form.tab == TAB_CODE
            && !dialog.form.tab_focus
            && dialog.form.code_window("code").is_some()
        {
            let form = FormDialog { purpose: FormPurpose::Script(state), ..dialog };
            return self.open_functions(form, String::new(), 0);
        }
        match event {
            FormEvent::Cancel => {
                self.open_scripts();
                return self.overlay.take();
            }
            FormEvent::Help => {
                let mut help = MessageDialog::help("Edit a script", script_help_lines());
                help.back_stash = true;
                self.stash = Some(Overlay::Form(FormDialog {
                    purpose: FormPurpose::Script(state),
                    ..dialog
                }));
                return Some(Overlay::Message(help));
            }
            FormEvent::Key(FormKey::Test) => {
                state.testing = self.test_script(&mut dialog.form, &state);
            }
            FormEvent::Key(FormKey::Ai) => {
                if cfg!(feature = "scripting") && self.ai_ready_for_script() {
                    self.open_ai(AiTarget::Script(Box::new(dialog.form.clone()), state.clone()));
                    return self.overlay.take();
                }
            }
            FormEvent::Key(FormKey::Save) | FormEvent::Submit => {
                if self.save_script(&mut dialog.form, &state, false) {
                    return None;
                }
                if let Some(Overlay::Confirm(_)) = &self.overlay {
                    return self.overlay.take();
                }
            }
            FormEvent::Changed | FormEvent::None | FormEvent::Key(_) => {}
        }
        Some(Overlay::Form(FormDialog { purpose: FormPurpose::Script(state), ..dialog }))
    }

    /// Ctrl+L: the list of functions, filtered by `query`.
    fn open_functions(
        &mut self,
        form: FormDialog,
        query: String,
        cursor: usize,
    ) -> Option<Overlay> {
        let lower = query.to_lowercase();
        let words: Vec<(String, String)> = function_docs()
            .into_iter()
            .map(|d| (d.name, short_summary(&d.summary)))
            .filter(|(name, what)| {
                lower.is_empty()
                    || name.to_lowercase().contains(&lower)
                    || what.to_lowercase().contains(&lower)
            })
            .collect();
        // What starts with what is typed comes first.
        let mut words = words;
        if !lower.is_empty() {
            words.sort_by_key(|(name, _)| !name.to_lowercase().starts_with(&lower));
        }
        let mut items: Vec<String> =
            words.iter().map(|(name, what)| format!("{name:<16} {what}")).collect();
        if items.is_empty() {
            items.push("No function matches.".into());
        }
        let footer = hints::manager("insert", &["→: details", "Backspace: erase"]);
        let footer = if query.is_empty() {
            footer
        } else {
            hints::status(&format!("Filter: {query}_"), &footer)
        };
        let mut dialog = ChooseDialog::new(
            "Functions a script can call",
            items,
            ChoosePurpose::ScriptFunctions { form: Box::new(form), words },
        );
        dialog.footer = footer;
        dialog.cursor = cursor.min(dialog.items.len().saturating_sub(1));
        dialog.query = Some(query);
        Some(Overlay::Choose(dialog))
    }

    /// Keys of the function list; `None`: not one of its keys.
    pub(super) fn functions_key(
        &mut self,
        dialog: &mut ChooseDialog,
        press: &KeyPress,
    ) -> Option<bool> {
        let ChoosePurpose::ScriptFunctions { form, words } = &dialog.purpose else { return None };
        let mut query = dialog.query.clone().unwrap_or_default();
        let ctrl = press.chord.ctrl && !press.chord.alt;
        match (press.plain(), press.text) {
            // Right goes into the function: what it does, what it needs, an example.
            (Some(Key::Right), _) => {
                let Some((name, _)) = words.get(dialog.cursor) else { return Some(true) };
                let Some(doc) = function_docs().into_iter().find(|d| &d.name == name) else {
                    return Some(true);
                };
                let mut back = dialog.clone();
                back.cursor = dialog.cursor;
                let mut details = MessageDialog::help(&doc.name, function_detail_lines(&doc));
                details.then_choose = Some(Box::new(back));
                details.back = true;
                self.overlay = Some(Overlay::Message(details));
                return Some(false);
            }
            (Some(Key::Backspace), _) => {
                query.pop();
            }
            (_, Some(c)) if !ctrl && !press.chord.alt && !c.is_control() => query.push(c),
            _ => return None,
        }
        let form = (**form).clone();
        self.overlay = self.open_functions(form, query, 0);
        if let Some(Overlay::Choose(next)) = self.overlay.take() {
            *dialog = next;
        }
        Some(true)
    }

    /// Enter in the function list: the name goes into the code, and the
    /// script form comes back.
    pub(super) fn function_chosen(
        &mut self,
        mut form: Box<FormDialog>,
        words: &[(String, String)],
        cursor: usize,
    ) {
        if let Some((name, _)) = words.get(cursor)
            && let Some(window) = form.form.code_window("code")
        {
            window.insert_text(name);
        }
        self.overlay = Some(Overlay::Form(*form));
    }

    fn ai_ready_for_script(&mut self) -> bool {
        self.ai_ready(AiThen::Nothing)
    }

    /// Checks the form and writes the script. `true` when it is saved (the
    /// list is open again); `false` when something is wrong (shown next to
    /// it) or the name is taken (a question is open).
    fn save_script(&mut self, form: &mut Form, state: &ScriptState, replace: bool) -> bool {
        for id in ["name", "title", "read"] {
            form.set_error(id, None);
        }
        let name = form.value("name").trim().to_owned();
        if let Err(e) = scripts::check_name(&name) {
            form.set_error("name", Some(e));
            form.tab = 1;
            return false;
        }
        if form.value("title").trim().is_empty() {
            form.set_error("title", Some("Give it a title".into()));
            form.tab = 1;
            return false;
        }
        if let Err(e) = Self::form_privileges(form).check() {
            form.set_error("read", Some(e.trim_start_matches("privileges: ").to_owned()));
            form.tab = TAB_PRIVILEGES;
            return false;
        }
        let dir = self.context.paths.scripts_dir();
        let target = dir.join(&name);
        let renamed = state.file.as_ref().is_some_and(|f| f != &target);
        if target.exists() && (state.file.is_none() || renamed) && !replace {
            self.overlay = Some(Overlay::Confirm(ConfirmDialog {
                title: "Replace script".into(),
                lines: vec![format!("A script named {name} exists. Replace it?")],
                purpose: ConfirmPurpose::ReplaceScript(
                    Box::new(form.clone()),
                    Box::new(state.clone()),
                ),
            }));
            return false;
        }
        // The command keeps its id (and so its keys) when the file is renamed.
        let id = if state.id.is_empty() { name.clone() } else { state.id.clone() };
        let source = Self::script_source(form, &id, &name);
        let written = std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&target, &source));
        if let Err(e) = written {
            form.set_error("name", Some(format!("Cannot save: {e}")));
            return false;
        }
        if let Some(old) = state.file.as_ref().filter(|f| **f != target) {
            let _ = std::fs::remove_file(old);
        }
        let title = form.value("title").trim().to_owned();
        self.open_scripts();
        self.set_status(format!(
            "Saved as command \"{title}\" in Scripts (F9). You can assign a shortcut there."
        ));
        true
    }

    /// The question "replace the script?" was answered yes.
    pub(super) fn replace_script(&mut self, mut form: Form, state: ScriptState) {
        if !self.save_script(&mut form, &state, true) {
            self.overlay = Some(Overlay::Form(FormDialog {
                form,
                purpose: FormPurpose::Script(Box::new(state)),
            }));
        }
    }

    /// The question was answered no: back to the form.
    pub(super) fn script_form_again(&mut self, form: Form, state: ScriptState) {
        self.overlay =
            Some(Overlay::Form(FormDialog { form, purpose: FormPurpose::Script(Box::new(state)) }));
    }

    // -------------------------------------------------------------- sandbox

    /// Ctrl+T: runs the script of the form with `pnxr test`, in a scratch
    /// folder with sample files; the report lands in the Sandbox test tab.
    fn test_script(&mut self, form: &mut Form, state: &ScriptState) -> Option<u64> {
        if !cfg!(feature = "scripting") {
            form.set_line("testline", "Scripts are not part of this build");
            form.tab = TAB_TEST;
            return None;
        }
        let name = form.value("name");
        let source = Self::script_source(form, &state.id, &name);
        let scratch = match tempfile::Builder::new().prefix("pnxr-script-").tempdir() {
            Ok(dir) => dir,
            Err(e) => {
                form.set_line("testline", &format!("Cannot prepare the test: {e}"));
                return None;
            }
        };
        let file = scratch.path().join(if name.is_empty() { "script.rhai" } else { &name });
        if let Err(e) = std::fs::write(&file, source) {
            form.set_line("testline", &format!("Cannot prepare the test: {e}"));
            return None;
        }
        self.ai_token += 1;
        let token = self.ai_token;
        form.tab = TAB_TEST;
        form.set_line("testline", "Running… (Esc leaves the form; the test goes on without it)");
        form.set_rows("log", Vec::new(), Vec::new(), 0);
        let paths = self.context.paths.clone();
        self.spawn_task(async move {
            let printed = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
            let sink = printed.clone();
            let output: Arc<dyn Fn(&str) + Send + Sync> = Arc::new(move |line| {
                sink.lock().unwrap_or_else(|e| e.into_inner()).push(line.to_owned())
            });
            let args = vec!["test".to_owned(), file.display().to_string()];
            let result = super::plugins::run_pnxr(args, &paths, None, output).await;
            let mut lines = printed.lock().unwrap_or_else(|e| e.into_inner()).clone();
            if let Err(e) = &result
                && lines.is_empty()
            {
                lines.push(e.clone());
            }
            drop(scratch);
            AppEvent::ScriptTested { token, passed: result.is_ok(), lines }
        });
        Some(token)
    }

    /// The test ended: its structured log goes into the Sandbox test tab.
    pub(super) fn script_tested(&mut self, token: u64, lines: Vec<String>, passed: bool) {
        let Some(Overlay::Form(FormDialog { form, purpose: FormPurpose::Script(state) })) =
            &mut self.overlay
        else {
            return;
        };
        if state.testing != Some(token) {
            return;
        }
        state.testing = None;
        fill_log(form, &lines, passed);
    }

    // ------------------------------------------------------------------- AI

    /// Ctrl+A in the list: a new script, written by the AI.
    pub(super) fn create_script_with_ai(&mut self) {
        if !cfg!(feature = "scripting") {
            self.set_error("Plugins and scripts are not part of this build");
            return;
        }
        let name = self.free_script_name("new-script.rhai");
        let state = ScriptState { file: None, id: String::new(), testing: None };
        let form = Self::script_form(&name, "", &state);
        self.open_ai(AiTarget::Script(Box::new(form), Box::new(state)));
    }

    /// The text of the form as the AI should see it (to change it), written
    /// to a file the CLI reads.
    pub(super) fn script_for_ai(form: &Form, state: &ScriptState) -> (String, Vec<String>) {
        let name = form.value("name");
        let source = Self::script_source(form, &state.id, &name);
        (source, Vec::new())
    }

    /// The AI answered with a script: it opens in the form (nothing is saved
    /// before Save), with the test's report in the Sandbox test tab.
    pub(super) fn fill_script_from_ai(
        &mut self,
        mut form: Form,
        state: ScriptState,
        answer: &AiScript,
    ) {
        if !answer.unsupported.trim().is_empty() {
            return self.script_unsupported(form, state, answer);
        }
        let had_code = !form.value("code").trim().is_empty() && state.file.is_some();
        let meta = scripts::parse(&answer.code);
        form.remember_for_undo();
        form.set_text(
            "code",
            scripts::with_meta(&answer.code, &Meta::default()).trim_start_matches('\n'),
        );
        form.set_text("title", &meta.title);
        form.set_text("description", &meta.description);
        form.set_option("category", &Self::category_choice(&meta.category));
        form.set_text("short", &meta.short);
        if state.file.is_none() && !answer.name.is_empty() {
            let name = self.free_script_name(&answer.name);
            form.set_text("name", &name);
        }
        form.title = "Edit script".into();
        form.focus = 0;
        form.tab = TAB_CODE;
        fill_log(&mut form, &answer.report, answer.passed);
        if let Some(warning) = answer.warning.as_deref().filter(|w| !w.is_empty()) {
            form.set_line("testline", warning);
        }
        let summary = answer.summary.trim();
        self.set_status(match (answer.passed, had_code) {
            (true, _) => format!("AI: {summary} It passed the sandbox test: read it, then Save."),
            (false, _) => "AI: the test did not pass; Ctrl+A asks the AI to fix it.".into(),
        });
        self.overlay =
            Some(Overlay::Form(FormDialog { form, purpose: FormPurpose::Script(Box::new(state)) }));
    }

    /// The request is not a script's job: say why, and what to do.
    fn script_unsupported(&mut self, form: Form, state: ScriptState, answer: &AiScript) {
        let mut lines = vec![answer.unsupported.trim().to_owned(), String::new()];
        if !answer.alternative.trim().is_empty() {
            lines.push(format!("The closest a script can do: {}", answer.alternative.trim()));
            lines.push(String::new());
        }
        lines.push(
            "This needs a plugin: docs/plugins.md, \"Developing a plugin with AI\"; Settings, \
             Plugins… lists the ones you have."
                .to_owned(),
        );
        lines.push("Ctrl+A again to rephrase, or Esc to leave it.".to_owned());
        let mut message = MessageDialog::new("Not a script's job", lines);
        message.back_stash = true;
        self.stash = Some(self.script_back(form, state));
        self.overlay = Some(Overlay::Message(message));
    }

    /// Where Esc goes after an AI helper or a message about a script: the
    /// form when it holds something, else the list.
    pub(super) fn script_back(&mut self, form: Form, state: ScriptState) -> Overlay {
        if state.file.is_none() && form.value("code").trim().is_empty() {
            return Overlay::Choose(self.scripts_dialog(String::new(), 0));
        }
        Overlay::Form(FormDialog { form, purpose: FormPurpose::Script(Box::new(state)) })
    }
}

/// The words the script editor offers: the language's keywords, the names
/// a script starts with and every function it can call.
/// The first sentence of a function's summary, short enough for a list row.
fn short_summary(summary: &str) -> String {
    // The first sentence: a full stop after a letter or bracket, then a capital.
    let chars: Vec<char> = summary.chars().collect();
    let end = (1..chars.len().saturating_sub(2)).find(|&i| {
        chars[i] == '.'
            && chars[i + 1] == ' '
            && chars[i + 2].is_uppercase()
            && (chars[i - 1].is_alphanumeric() || chars[i - 1] == ')')
    });
    let sentence: String = match end {
        Some(i) => chars[..i].iter().collect(),
        None => summary.to_owned(),
    };
    let first = sentence.trim_end_matches('.');
    if first.chars().count() > 70 {
        let cut: String = first.chars().take(69).collect();
        format!("{}…", cut.trim_end())
    } else {
        first.to_owned()
    }
}

/// One function of the catalogue (what the editor's function list shows).
struct FunctionDoc {
    name: String,
    summary: String,
    signature: String,
    needs: String,
    example: String,
}

/// The lines of the details of a function: what it does, how to call it,
/// what it needs and an example.
fn function_detail_lines(doc: &FunctionDoc) -> Vec<String> {
    let mut lines = vec![doc.summary.clone(), String::new()];
    lines.push(format!("  Call      {}", doc.signature));
    lines.push(format!("  Needs     {}", doc.needs));
    lines.push(String::new());
    lines.push("Example".to_owned());
    lines.extend(doc.example.lines().map(|l| format!("  {l}")));
    lines.push(String::new());
    lines.push(
        "Enter or Esc: back to the list (there Enter writes the name into the code).".to_owned(),
    );
    lines
}

/// The catalogue of what a script can call.
#[cfg(feature = "scripting")]
fn function_docs() -> Vec<FunctionDoc> {
    pnxr_script::functions::functions()
        .into_iter()
        .map(|d| FunctionDoc {
            name: d.name,
            summary: d.summary,
            signature: d.signature,
            needs: d.needs,
            example: d.example,
        })
        .collect()
}

#[cfg(not(feature = "scripting"))]
fn function_docs() -> Vec<FunctionDoc> {
    Vec::new()
}

fn script_vocabulary() -> Vec<(String, String)> {
    let mut words: Vec<(String, String)> = [
        "let", "const", "fn", "if", "else", "switch", "for", "in", "while", "loop", "break",
        "continue", "return", "throw", "try", "catch", "true", "false",
    ]
    .iter()
    .map(|w| ((*w).to_owned(), "keyword".to_owned()))
    .collect();
    for (name, what) in [
        ("args", "the arguments of the command"),
        ("context", "where the script was started"),
        ("panel", "the active panel"),
        ("other", "the other panel"),
        ("selection", "the marked items, or the one under the cursor"),
    ] {
        words.push((name.to_owned(), what.to_owned()));
    }
    #[cfg(feature = "scripting")]
    words.extend(pnxr_script::vocabulary().iter().cloned());
    words
}

/// Checks the script as typed (when it changed since the last check) and
/// keeps what is wrong with it under the code.
#[cfg(feature = "scripting")]
fn check_code(form: &mut Form) {
    use std::hash::{Hash, Hasher};
    let Some(window) = form.code_window("code") else { return };
    let text = window.text();
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut hasher);
    let hash = hasher.finish();
    if hash == window.checked {
        return;
    }
    window.checked = hash;
    window.problem = pnxr_script::check("script", &text).err().map(|e| e.to_string());
}

#[cfg(not(feature = "scripting"))]
fn check_code(_form: &mut Form) {}

/// The report of a test, one row per line, the failed ones marked.
fn fill_log(form: &mut Form, lines: &[String], passed: bool) {
    let rows: Vec<ListRow> = lines
        .iter()
        .map(|line| {
            let tone = if line.contains("FAILED") || line.contains("error:") {
                Tone::Bad
            } else if line.contains("skipped") {
                Tone::Dim
            } else {
                Tone::Normal
            };
            ListRow { text: line.clone(), tone }
        })
        .collect();
    let total = rows.len();
    form.set_rows("log", rows, Vec::new(), 0);
    let _ = total;
    form.set_line(
        "testline",
        if passed {
            "The test passed on sample files; read the script before using it on files that matter."
        } else {
            "The test did not pass: see below."
        },
    );
}

fn script_help_lines() -> Vec<String> {
    [
        "A script is an automation on your files, written in Rhai (rhai.rs) with the script library:",
        "panel, other, selection(), file() and dir(). It cannot reach the network or run programs unless its Privileges tab says so.",
        "",
        "  Code            the script; every step is commented",
        "  Metadata        title and description (shown in the list and in F9), category,",
        "                  the name of its bottom bar button and the file name",
        "  Privileges      what it may do: read and change files (nothing, the active or the",
        "                  other panel, anywhere), programs to run, hosts to reach, plugin",
        "                  calls; the default is the active panel's files, the other panel's",
        "                  folder to read and any plugin, with no programs and no network",
        "  Sandbox test    Ctrl+T runs it on sample files in a scratch folder and reports",
        "                  syntax, run time, output and the files it read or changed",
        "",
        "  Ctrl+PgUp/PgDn  change tab        Ctrl+S  save        Ctrl+A  change it with the AI",
        "  Nothing is written before Save. Shortcuts and function keys are given in F9.",
        "  A request a script cannot do (a new command, a window) needs a plugin:",
        "  docs/plugins.md, \"Developing a plugin with AI\".",
    ]
    .iter()
    .map(|l| (*l).to_owned())
    .collect()
}

/// F1 in the scripts list.
pub fn scripts_help_lines() -> Vec<String> {
    [
        "Scripts are automations on your files: they work on the files of the panels through the",
        "script library, with the permissions of the active folder. Write one by hand (Ctrl+N), or",
        "describe it to the AI (Ctrl+A), which writes it, tests it in a scratch folder and shows",
        "the result in the edit form; nothing is saved until you press Save there.",
        "",
        "  Enter   run on the active panel        F4      edit (Code, Metadata, Privileges, Sandbox test)",
        "  Ctrl+N  new, from a template           Ctrl+A  create with AI",
        "  Delete  remove (kept in .removed, its shortcut is dropped)",
        "  Type    filter the list",
        "",
        "Shortcuts and function keys are given in the command list (F9), under Scripts.",
    ]
    .iter()
    .map(|l| (*l).to_owned())
    .collect()
}
