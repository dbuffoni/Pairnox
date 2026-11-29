//! The small window that asks the AI for something (Ctrl+A in a form or a
//! list): one line telling what is wanted. It is the same window for a
//! multi-rename rule and for a script; when there is something already, it
//! also offers to refine it or to redo it from scratch.

use std::sync::{Arc, Mutex};

use super::forms::{refresh_rename_notes, rename_form, rename_rule_of};
use super::plugins::{rename_answer, run_pnxr};
use super::*;
use crate::dialogs::{AiTarget, AppForm, FormPurpose};
use crate::form::FormField;
use crate::scripts;

/// The words of the choice between changing what is there and starting over.
const MODES: [&str; 2] = ["Refine what is there", "Redo from scratch"];

impl App {
    /// Opens the AI window for `target` (after asking for the key when the
    /// provider has none).
    pub(super) fn open_ai_prompt(&mut self, target: AiTarget) {
        if !cfg!(feature = "scripting") {
            self.set_error("AI is not part of this build");
            return;
        }
        if !self.ai_ready(AiThen::Prompt(Box::new(target.clone()))) {
            return;
        }
        self.overlay = Some(Overlay::Form(ai_prompt_form(target)));
    }

    /// Esc in the AI window: back to the form it came from, if any.
    pub(super) fn ai_prompt_cancelled(&mut self, form: AppForm) -> Option<Overlay> {
        match form.purpose {
            FormPurpose::AiPrompt(target) => match *target {
                AiTarget::Rename { back, .. } | AiTarget::Script { back, .. } => {
                    Some(Overlay::Form(*back))
                }
                AiTarget::NewScript => {
                    self.open_scripts();
                    None
                }
            },
            _ => None,
        }
    }

    /// F1 in the AI window.
    pub(super) fn ai_prompt_help(&mut self, form: AppForm) -> Overlay {
        let lines = [
            "Write what you want in your own words, in any language.",
            "",
            "Claude is sent your words (and, for a rename, only the file names;",
            "for a change to a script, the script). It does not see your files.",
            "Each request is one call to the AI provider of Settings > AI, billed to its key.",
            "",
            "When there is something already, choose with Left/Right:",
            "  Refine what is there   change it as you say, keeping the rest",
            "  Redo from scratch      write it again from your words alone",
        ];
        let mut help =
            MessageDialog::new("Ask the AI", lines.iter().map(|l| (*l).to_owned()).collect());
        help.then_form = Some(Box::new(form));
        help.back = true;
        Overlay::Message(help)
    }

    /// Enter in the AI window: asks the AI, in the background.
    pub(super) fn ai_prompt_submitted(&mut self, mut form: AppForm) -> Option<Overlay> {
        let text = form.value("prompt").trim().to_owned();
        if text.is_empty() {
            if let Some(field) = form.field_mut("prompt") {
                field.error = Some("Say what you want first".into());
            }
            return Some(Overlay::Form(form));
        }
        let refine = form.field("mode").is_some() && form.chosen("mode") == 0;
        let FormPurpose::AiPrompt(target) = form.purpose else { return None };
        match *target {
            AiTarget::Rename { paths, back } => {
                let description = match (refine, rename_rule_of(&back)) {
                    (true, Ok(rule)) => format!(
                        "The rule now is: template {:?}, find {:?}, replace {:?}, regex {}. \
                         Change it as follows: {text}",
                        rule.template, rule.find, rule.replace, rule.regex
                    ),
                    _ => text,
                };
                self.write_rename_with_ai(paths, description, back);
            }
            AiTarget::NewScript => self.write_script_with_ai(text, None, None),
            AiTarget::Script { file, back } => {
                let from = refine.then(|| file.clone());
                self.write_script_with_ai(text, from, Some(back));
            }
        }
        None
    }

    /// Runs `pnxr ai rename` for `paths`; its rule goes into the form.
    pub(super) fn write_rename_with_ai(
        &mut self,
        paths: Vec<VfsPath>,
        description: String,
        back: Box<AppForm>,
    ) {
        let config = self.context.paths.clone();
        self.set_status("Claude is writing the rename rule…");
        self.spawn_task(async move {
            let printed = Arc::new(Mutex::new(String::new()));
            let sink = printed.clone();
            let output: Arc<dyn Fn(&str) + Send + Sync> =
                Arc::new(move |line| sink.lock().unwrap_or_else(|e| e.into_inner()).push_str(line));
            let mut args = vec!["ai".into(), "rename".into(), "--json".into(), description];
            args.extend(paths.iter().map(VfsPath::to_string));
            let result = run_pnxr(args, &config, None, output).await.and_then(|()| {
                let text = printed.lock().unwrap_or_else(|e| e.into_inner()).clone();
                rename_answer(&text)
            });
            AppEvent::AiRenameDone { paths, result, back }
        });
    }

    /// The rule Claude wrote is put in the multi-rename form, with what it
    /// says about it above the fields; nothing is renamed before Enter.
    pub(super) fn ai_rename_done(
        &mut self,
        paths: Vec<VfsPath>,
        result: Result<(RenameRule, String), String>,
        back: Box<AppForm>,
    ) {
        match result {
            Ok((rule, explanation)) => {
                let mut form = rename_form(paths, &rule);
                form.intro = vec![format!("Claude: {explanation}")];
                form.notes = Vec::new();
                self.overlay = Some(Overlay::Form(form));
                if let Some(Overlay::Form(form)) = self.overlay.as_mut() {
                    refresh_rename_notes(form);
                }
                self.set_status("The rule is in the form: check the new names, then Enter");
            }
            Err(error) => {
                self.overlay = Some(Overlay::Form(*back));
                self.set_error(format!("Multi-rename with AI: {error}"));
            }
        }
    }

    /// Runs `pnxr ai new --draft` for `description`; `from` is the script to
    /// change. Claude's script is saved only after the form shows it.
    pub(super) fn write_script_with_ai(
        &mut self,
        description: String,
        from: Option<PathBuf>,
        back: Option<Box<AppForm>>,
    ) {
        let paths = self.context.paths.clone();
        let file = from.clone();
        self.set_status("Claude is writing and testing the script…");
        self.spawn_task(async move {
            let printed = Arc::new(Mutex::new(Vec::<String>::new()));
            let sink = printed.clone();
            let output: Arc<dyn Fn(&str) + Send + Sync> = Arc::new(move |line| {
                sink.lock().unwrap_or_else(|e| e.into_inner()).push(line.to_owned())
            });
            let mut args = vec!["ai".to_owned(), "new".to_owned(), "--draft".to_owned()];
            if let Some(from) = &from {
                args.push("--from".into());
                args.push(from.display().to_string());
            }
            args.push(description);
            let result = run_pnxr(args, &paths, None, output).await.and_then(|()| {
                let lines = printed.lock().unwrap_or_else(|e| e.into_inner()).clone();
                scripts::parse_draft(&lines)
            });
            AppEvent::AiScriptDone { file, result, back }
        });
    }

    /// Claude's script is ready: it is saved among the scripts (a changed
    /// script keeps its file; the old code goes to a `.previous` copy) and
    /// its window opens.
    pub(super) fn ai_script_done(
        &mut self,
        file: Option<PathBuf>,
        result: Result<scripts::Draft, String>,
        back: Option<Box<AppForm>>,
    ) {
        let draft = match result {
            Ok(draft) => draft,
            Err(error) => {
                if let Some(back) = back {
                    self.overlay = Some(Overlay::Form(*back));
                }
                return self.set_error(format!("Script with AI: {error}"));
            }
        };
        let dir = self.context.paths.scripts_dir();
        let target = match back.as_deref().map(|b| &b.purpose) {
            Some(FormPurpose::ScriptEdit(existing)) => existing.clone(),
            _ => file.unwrap_or_else(|| unused_name(&dir, &draft.name)),
        };
        let previous = std::fs::read_to_string(&target).ok();
        let written = std::fs::create_dir_all(&dir).and_then(|()| {
            if let Some(old) = &previous {
                let mut copy = target.clone().into_os_string();
                copy.push(".previous");
                std::fs::write(copy, old)?;
            }
            std::fs::write(&target, &draft.code)
        });
        if let Err(e) = written {
            return self.set_error(format!("Cannot save the script: {e}"));
        }
        self.open_script_form(&target);
        self.set_status(format!("Claude: {}", draft.summary));
    }
}

/// `name` in `dir`, or the same with a number when the file exists.
fn unused_name(dir: &Path, name: &str) -> PathBuf {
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

/// The AI window for `target`.
pub(crate) fn ai_prompt_form(target: AiTarget) -> AppForm {
    let (title, label, intro): (&str, &str, &str) = match &target {
        AiTarget::Rename { .. } => (
            "Ask the AI: multi-rename",
            "How to rename",
            "Say how the names should change, e.g. \"date first, as YYYY-MM-DD\".",
        ),
        AiTarget::NewScript => (
            "Ask the AI: new script",
            "What it should do",
            "Say what the script should do; Claude writes it and tests it on sample files.",
        ),
        AiTarget::Script { .. } => (
            "Ask the AI: change the script",
            "What to change",
            "Say what to change, or what the script should do instead.",
        ),
    };
    let mut fields = vec![FormField::text("prompt", label, "")];
    if target.has_content() {
        fields.push(FormField::choice("mode", "Do", &MODES, 0));
    }
    let mut form = AppForm::new(title, FormPurpose::AiPrompt(Box::new(target)), fields);
    form.intro = vec![intro.into()];
    form.verb = "ask".into();
    form.has_help = true;
    form
}
