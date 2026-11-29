//! The Scripts window (Settings > Scripts…): the user's scripts with their
//! title, what they do and their key; new, edit, run and delete (a deleted
//! script is moved to a `.deleted` folder, not lost). Ctrl+A asks the AI for
//! a new script. One script opens in its own form: title, description, key,
//! the code in the editor and a test in a sandbox.

use std::sync::{Arc, Mutex};

use super::plugins::run_pnxr;
use super::*;
use crate::dialogs::{AiTarget, AppForm, FormPurpose};
use crate::form::{FormEvent, FormField};
use crate::scripts::{self, Header};

/// The keys under the Scripts window.
pub(crate) fn scripts_hint() -> String {
    crate::hints::list(
        "run",
        &["F4: edit", "Ins: new", "Del: delete", "Ctrl+A: ask the AI", "F1: help"],
        "close",
    )
}

impl App {
    /// Settings > Scripts…: the list of the user's scripts.
    pub fn open_scripts(&mut self) {
        let dir = self.context.paths.scripts_dir();
        let list = scripts::list(&dir);
        let mut items: Vec<String> = list
            .iter()
            .map(|s| {
                let id = script_id(&s.file);
                scripts::row(s, &self.context.keymap.keys_text(&id))
            })
            .collect();
        if items.is_empty() {
            items.push("(no scripts yet: Ins writes one, Ctrl+A asks the AI)".into());
        }
        let files = list.into_iter().map(|s| s.file).collect();
        let mut dialog = ChooseDialog::new("Scripts", items, ChoosePurpose::Scripts(files));
        dialog.footer = scripts_hint();
        self.overlay = Some(Overlay::Choose(dialog));
    }

    /// Keys of the Scripts window; `None` when the key is not theirs.
    pub(super) fn scripts_key(
        &mut self,
        dialog: &mut ChooseDialog,
        press: &KeyPress,
    ) -> Option<bool> {
        let ChoosePurpose::Scripts(files) = &dialog.purpose else { return None };
        let file = files.get(dialog.cursor).cloned();
        let key = press.plain();
        if press.chord.ctrl && press.chord.key == Key::Char('a') {
            self.open_ai_prompt(AiTarget::NewScript);
            return Some(false);
        }
        match key {
            Some(Key::F(4)) => {
                match file {
                    Some(file) => self.open_script_form(&file),
                    None => self.set_error("No script to edit: Ins writes one"),
                }
                Some(false)
            }
            Some(Key::Insert) => {
                self.ask(
                    "New script",
                    "Name of the script (what the lists show):",
                    "",
                    InputPurpose::NewScript,
                );
                Some(false)
            }
            Some(Key::Delete) => {
                match file {
                    Some(file) => {
                        self.delete_script(&file);
                        self.open_scripts();
                    }
                    None => self.set_error("No script to delete"),
                }
                Some(false)
            }
            _ => None,
        }
    }

    /// Enter in the Scripts window: runs the script like the command list.
    pub(super) fn scripts_chosen(&mut self, files: &[PathBuf], cursor: usize) {
        match files.get(cursor) {
            Some(file) => self.plugin_chosen(PluginChoice::UserScript(file.clone())),
            None => self.set_error("No script to run: Ins writes one, Ctrl+A asks the AI"),
        }
    }

    /// A name was typed for a new script: it starts from a template.
    pub(super) fn new_script_typed(&mut self, title: &str) {
        let title = title.trim();
        if title.is_empty() {
            return;
        }
        let dir = self.context.paths.scripts_dir();
        let file = unused_script_file(&dir, &scripts::file_name_for(title));
        let written = std::fs::create_dir_all(&dir)
            .and_then(|()| std::fs::write(&file, scripts::template(title)));
        match written {
            Ok(()) => self.open_script_form(&file),
            Err(e) => self.set_error(format!("Cannot create the script: {e}")),
        }
    }

    /// Moves `file` to the `.deleted` folder of the scripts, where it stays
    /// until the user takes it out.
    fn delete_script(&mut self, file: &Path) {
        let dir = self.context.paths.scripts_dir().join(".deleted");
        let name = file.file_name().unwrap_or_default();
        let moved = std::fs::create_dir_all(&dir).and_then(|()| {
            std::fs::rename(file, unused_script_file(&dir, &name.to_string_lossy()))
        });
        match moved {
            Ok(()) => {
                self.set_status(format!("Moved to {} (move it back to restore it)", dir.display()))
            }
            Err(e) => self.set_error(format!("Cannot delete the script: {e}")),
        }
    }

    /// The form of one script.
    pub(super) fn open_script_form(&mut self, file: &Path) {
        let source = std::fs::read_to_string(file).unwrap_or_default();
        let header = scripts::parse_header(&source);
        let id = script_id(file);
        let bound = self.context.keymap.keys_text(&id);
        let key = if bound.is_empty() { header.key.clone() } else { bound };
        let title = if header.title.is_empty() {
            file.file_stem().unwrap_or_default().to_string_lossy().into_owned()
        } else {
            header.title.clone()
        };
        let mut form = AppForm::new(
            "Script",
            FormPurpose::ScriptEdit(file.to_path_buf()),
            vec![
                FormField::text("title", "Title", &title),
                FormField::text("description", "What it does", &header.description),
                FormField::text("key", "Key", &key),
                FormField::button("code", "Edit the code…").gap(),
                FormField::button("test", "Test in a sandbox"),
            ],
        );
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        form.intro = vec![format!(
            "File: {name}. The code opens in your editor; the test runs it on sample files, never on yours."
        )];
        form.verb = "save".into();
        form.ai = true;
        form.has_help = true;
        self.overlay = Some(Overlay::Form(form));
    }

    /// An event of the script form.
    pub(super) fn script_form_event(
        &mut self,
        mut form: AppForm,
        event: FormEvent,
    ) -> Option<Overlay> {
        let FormPurpose::ScriptEdit(file) = form.purpose.clone() else {
            return Some(Overlay::Form(form));
        };
        match event {
            FormEvent::Submit => match self.save_script_form(&file, &mut form) {
                Ok(()) => {
                    self.open_scripts();
                    None
                }
                Err(()) => Some(Overlay::Form(form)),
            },
            FormEvent::Ai => {
                self.open_ai_prompt(AiTarget::Script { file, back: Box::new(form) });
                None
            }
            FormEvent::Pressed("code") => {
                if self.save_script_form(&file, &mut form).is_err() {
                    return Some(Overlay::Form(form));
                }
                self.edit_local_file(file);
                None
            }
            FormEvent::Pressed("test") => {
                if self.save_script_form(&file, &mut form).is_err() {
                    return Some(Overlay::Form(form));
                }
                self.test_script(file);
                None
            }
            FormEvent::Help => {
                let mut help = MessageDialog::new("Script", script_help());
                help.then_form = Some(Box::new(form));
                help.back = true;
                Some(Overlay::Message(help))
            }
            _ => Some(Overlay::Form(form)),
        }
    }

    /// Writes the title and description in the script's header and gives it
    /// the key; a mistake is shown under its field.
    fn save_script_form(&mut self, file: &Path, form: &mut AppForm) -> Result<(), ()> {
        let key = form.value("key").trim().to_owned();
        let id = script_id(file);
        let chord = if key.is_empty() {
            None
        } else {
            match key.parse::<pnxr_config::KeyChord>() {
                Ok(chord) => Some(chord),
                Err(_) => {
                    if let Some(field) = form.field_mut("key") {
                        field.error =
                            Some(format!("{key} is not a key (for example Ctrl+Shift+T)"));
                    }
                    return Err(());
                }
            }
        };
        if let Some(chord) = &chord {
            let owner = self.context.keymap.command_for(chord).filter(|o| *o != id);
            let action = self.context.keymap.action_for(chord).map(|a| a.id().to_owned());
            if let Some(owner) = owner.or(action) {
                if let Some(field) = form.field_mut("key") {
                    field.error =
                        Some(format!("{chord} is used by {}", self.command_label(&owner)));
                }
                return Err(());
            }
        }
        let source = std::fs::read_to_string(file).unwrap_or_default();
        let header = Header {
            title: form.value("title").trim().to_owned(),
            description: form.value("description").trim().to_owned(),
            key: String::new(),
        };
        if let Err(e) = std::fs::write(file, scripts::with_header(&source, &header)) {
            self.set_error(format!("Cannot save the script: {e}"));
            return Err(());
        }
        let current = self.context.keymap.keys_text(&id);
        let wanted = chord.map(|c| c.to_string()).unwrap_or_default();
        if current != wanted {
            if wanted.is_empty() {
                self.context.config.keys.remove(&id);
            } else {
                self.context.config.keys.insert(id, vec![wanted]);
            }
            self.settings_changed(format!("Saved {}", header.title));
        } else {
            self.set_status(format!("Saved {}", header.title));
        }
        Ok(())
    }

    /// Opens `file` in the editor (as F4 does for the file under the cursor).
    fn edit_local_file(&mut self, local: PathBuf) {
        if self.edit_in_terminal(&local) {
            return;
        }
        self.external = Some(External {
            command: self.editor_command(&local),
            reload_settings: false,
            rename: None,
        });
    }

    /// Runs `pnxr test` on the script: sample files in a scratch folder.
    fn test_script(&mut self, file: PathBuf) {
        let paths = self.context.paths.clone();
        self.set_status("Testing the script on sample files…");
        self.spawn_task(async move {
            let printed = Arc::new(Mutex::new(Vec::<String>::new()));
            let sink = printed.clone();
            let output: Arc<dyn Fn(&str) + Send + Sync> = Arc::new(move |line| {
                sink.lock().unwrap_or_else(|e| e.into_inner()).push(line.to_owned())
            });
            let args = vec!["test".to_owned(), file.display().to_string()];
            let result = run_pnxr(args, &paths, None, output).await;
            let lines = printed.lock().unwrap_or_else(|e| e.into_inner()).clone();
            AppEvent::ScriptDone {
                title: "Test in a sandbox".into(),
                lines,
                error: result.err(),
                plugin: None,
            }
        });
    }
}

/// The command id of a script file.
pub(crate) fn script_id(file: &Path) -> String {
    format!("script.{}", file.file_name().unwrap_or_default().to_string_lossy())
}

/// `name` in `dir`, or the same with a number when the file exists.
fn unused_script_file(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let (stem, extension) = name.rsplit_once('.').unwrap_or((name, "ts"));
    (2..)
        .map(|n| dir.join(format!("{stem}-{n}.{extension}")))
        .find(|candidate| !candidate.exists())
        .unwrap_or(first)
}

/// F1 in the script form.
fn script_help() -> Vec<String> {
    [
        "A script is a TypeScript file in your scripts folder.",
        "",
        "  Title         the name the lists and the command list show",
        "  What it does  one sentence, shown in the Scripts window",
        "  Key           a key that runs it from the panels (Ctrl+Shift+T)",
        "  Edit the code opens the file in your editor",
        "  Test          runs it on sample files in a scratch folder, never on yours",
        "",
        "Ctrl+A asks the AI to change the script: say what to change, or start again.",
        "Enter saves; the file keeps its name when the title changes, so keys stay.",
    ]
    .iter()
    .map(|l| (*l).to_owned())
    .collect()
}

/// F1 in the Scripts window.
pub(crate) fn scripts_help() -> Vec<String> {
    [
        "Your scripts: TypeScript files that run from the command list (F9)",
        "and from the key you give them.",
        "",
        "  Enter  run on the panels      F4    edit title, key, code, test",
        "  Ins    a new script           Del   delete (moved to .deleted)",
        "  Ctrl+A ask the AI to write one from a description",
        "",
        "The AI writes the script and tests it on sample files before showing it;",
        "read it before you use it on files that matter.",
    ]
    .iter()
    .map(|l| (*l).to_owned())
    .collect()
}
