//! The AI helper dialog (SC-253): one small form for every AI use, opened
//! with Ctrl+A. A free-text request; Generate when the target is empty,
//! Refine or Clean and generate when it has content. The answer fills the
//! caller's target (Ctrl+U there undoes it); the dialog applies nothing.

use super::*;
use crate::dialogs::{AiHelper, AiTarget, FormDialog, FormPurpose};
use crate::form::{Control, Form, FormEvent};
use crate::masks::{AiAnswer, AiMask, AiSearch, AiTemplate};
use pnxr_config::AppPaths;
use std::sync::Mutex;

const MODES: [&str; 2] = ["Refine", "Clean and generate"];

impl App {
    /// Ctrl+A in the mask form: the AI helper for it (the providers or the
    /// key come first when there is none).
    pub(super) fn open_ai_for_mask(&mut self, form: Form) {
        self.open_ai(AiTarget::Mask(Box::new(form)));
    }

    /// Ctrl+A in the Multi-rename form.
    pub(super) fn open_ai_for_rename(&mut self, form: Form, paths: Vec<VfsPath>) {
        self.open_ai(AiTarget::Rename(Box::new(form), paths));
    }

    pub(super) fn open_ai(&mut self, target: AiTarget) {
        if !self.ai_ready(AiThen::Helper(Box::new(target.clone()))) {
            return;
        }
        let (title, has_content) = match &target {
            AiTarget::Mask(form) => ("Select by mask with AI", Self::mask_has_content(form)),
            AiTarget::Rename(form, _) => {
                ("Multi-rename with AI", form.value("template") != "{name}.{ext}")
            }
            AiTarget::Search(form) => (
                "Search with AI",
                Self::search_spec(form) != crate::searches::SearchSpec::default(),
            ),
            AiTarget::Script(form, state) => (
                if state.file.is_some() {
                    "Change the script with AI"
                } else {
                    "Create a script with AI"
                },
                state.file.is_some() || !form.value("code").trim().is_empty(),
            ),
        };
        let helper = AiHelper { target, asking: None, history: None };
        self.show_ai_helper(helper, title, has_content, "");
    }

    /// The form the helper was opened from, to go back to.
    fn helper_back(target: AiTarget) -> Overlay {
        match target {
            AiTarget::Mask(form) => {
                Overlay::Form(FormDialog { form: *form, purpose: FormPurpose::Mask })
            }
            AiTarget::Rename(form, paths) => {
                Overlay::Form(FormDialog { form: *form, purpose: FormPurpose::Rename(paths) })
            }
            AiTarget::Search(form) => {
                Overlay::Form(FormDialog { form: *form, purpose: FormPurpose::Search })
            }
            AiTarget::Script(form, state) => {
                Overlay::Form(FormDialog { form: *form, purpose: FormPurpose::Script(state) })
            }
        }
    }

    fn mask_has_content(form: &Form) -> bool {
        let mask = form.value("mask");
        let plain = mask.is_empty() || mask == "*";
        !plain
            || form.checked("regex")
            || form.checked("folders")
            || form.value("action") != "Select"
    }

    fn show_ai_helper(&mut self, helper: AiHelper, title: &str, has_content: bool, request: &str) {
        let mut controls = Vec::new();
        if has_content {
            controls.push(Control::option("mode", "Mode", &MODES, 0));
        }
        controls.push(Control::text("request", "Ask", request));
        controls.push(Control::read_only("status", "", ""));
        let verb = if has_content { "run" } else { "generate" };
        let mut form = Form::new(title, verb, controls);
        form.focus = form.controls.iter().position(|c| c.id == "request").unwrap_or(0);
        self.overlay = Some(Overlay::Form(FormDialog {
            form,
            purpose: FormPurpose::AiHelper(Box::new(helper)),
        }));
    }

    fn search_json(spec: &crate::searches::SearchSpec) -> String {
        serde_json::json!({
            "name": spec.name,
            "name_regex": spec.name_regex,
            "content": spec.content,
            "content_regex": spec.content_regex,
            "size_from": spec.size_from,
            "size_to": spec.size_to,
            "newer": spec.newer,
            "older": spec.older,
            "subfolders": spec.subfolders,
            "case": spec.case,
            "archives": spec.archives,
        })
        .to_string()
    }

    fn mask_json(form: &Form) -> String {
        serde_json::json!({
            "action": form.value("action"),
            "mask": form.value("mask"),
            "regex": form.checked("regex"),
            "case": form.checked("case"),
            "files": form.checked("files"),
            "folders": form.checked("folders"),
        })
        .to_string()
    }

    /// A key in the AI helper.
    pub(super) fn ai_helper_key(
        &mut self,
        mut dialog: FormDialog,
        mut helper: AiHelper,
        press: KeyPress,
    ) -> Option<Overlay> {
        let key = press.plain();
        let back = |this: &mut Self, helper: AiHelper| match helper.target {
            AiTarget::Script(form, state) => Some(this.script_back(*form, *state)),
            target => Some(Self::helper_back(target)),
        };
        // While it asks, only Esc does anything: the answer is dropped.
        if helper.asking.is_some() {
            if key == Some(Key::Esc) {
                helper.asking = None;
                return back(self, helper);
            }
            return Some(Overlay::Form(FormDialog {
                purpose: FormPurpose::AiHelper(Box::new(helper)),
                ..dialog
            }));
        }
        // Up and Down browse the earlier requests.
        if matches!(key, Some(Key::Up | Key::Down)) && !self.ai_history.is_empty() {
            let last = self.ai_history.len() - 1;
            let at = match (helper.history, key) {
                (None, Some(Key::Up)) => last,
                (Some(i), Some(Key::Up)) => i.saturating_sub(1),
                (Some(i), _) => (i + 1).min(last),
                (None, _) => last,
            };
            helper.history = Some(at);
            let text = self.ai_history[at].clone();
            dialog.form.set_text("request", &text);
            return Some(Overlay::Form(FormDialog {
                purpose: FormPurpose::AiHelper(Box::new(helper)),
                ..dialog
            }));
        }
        match dialog.form.key(&press) {
            FormEvent::Cancel => return back(self, helper),
            FormEvent::Help => {
                let mut help = MessageDialog::new("Ask the AI", ai_help_lines());
                help.back_stash = true;
                self.stash = Some(Overlay::Form(FormDialog {
                    purpose: FormPurpose::AiHelper(Box::new(helper)),
                    ..dialog
                }));
                return Some(Overlay::Message(help));
            }
            FormEvent::Submit => {
                let request = dialog.form.value("request").trim().to_owned();
                if request.is_empty() {
                    dialog.form.set_error("request", Some("Write what you want".into()));
                } else {
                    return self.run_ai_helper(dialog, helper, request);
                }
            }
            _ => {}
        }
        Some(Overlay::Form(FormDialog {
            purpose: FormPurpose::AiHelper(Box::new(helper)),
            ..dialog
        }))
    }

    fn run_ai_helper(
        &mut self,
        mut dialog: FormDialog,
        mut helper: AiHelper,
        request: String,
    ) -> Option<Overlay> {
        if self.ai_history.last() != Some(&request) {
            self.ai_history.push(request.clone());
        }
        self.ai_token += 1;
        let token = self.ai_token;
        helper.asking = Some(token);
        helper.history = None;
        dialog.form.set_line("status", &crate::hints::status("asking…", "Esc: cancel"));
        let refine = dialog.form.control("mode").is_none_or(|c| c.value() == "Refine");
        let mut args = vec!["ai".to_owned()];
        let names: Vec<String>;
        let kind;
        // The script to change, in a file the program reads (kept until it ends).
        let mut script_file: Option<tempfile::NamedTempFile> = None;
        match &helper.target {
            AiTarget::Mask(target) => {
                kind = "mask";
                args.extend(["mask".to_owned(), "--json".to_owned()]);
                if refine {
                    args.extend(["--current".to_owned(), Self::mask_json(target)]);
                }
                args.push(request);
                names = self
                    .workspace
                    .active()
                    .entries()
                    .iter()
                    .filter(|e| e.name != "..")
                    .take(1000)
                    .map(|e| e.name.clone())
                    .collect();
            }
            AiTarget::Search(target) => {
                kind = "search";
                args.extend(["search".to_owned(), "--json".to_owned()]);
                if refine {
                    let spec = Self::search_spec(target);
                    args.extend(["--current".to_owned(), Self::search_json(&spec)]);
                }
                args.push(request);
                // The names of the folder, to show what the files are called.
                names = self
                    .workspace
                    .active()
                    .entries()
                    .iter()
                    .filter(|e| e.name != "..")
                    .take(200)
                    .map(|e| e.name.clone())
                    .collect();
            }
            AiTarget::Script(target, state) => {
                kind = "script";
                args.extend(["new".to_owned(), "--draft".to_owned()]);
                if refine {
                    let (source, _) = Self::script_for_ai(target, state);
                    let written = tempfile::Builder::new()
                        .prefix("pnxr-current-")
                        .suffix(".rhai")
                        .tempfile()
                        .and_then(|mut file| {
                            use std::io::Write;
                            file.write_all(source.as_bytes()).map(|()| file)
                        });
                    match written {
                        Ok(file) => {
                            args.extend([
                                "--current".to_owned(),
                                file.path().display().to_string(),
                            ]);
                            script_file = Some(file);
                        }
                        Err(e) => {
                            helper.asking = None;
                            dialog.form.set_error("request", Some(format!("Cannot prepare: {e}")));
                            dialog.form.set_line("status", "");
                            return Some(Overlay::Form(FormDialog {
                                purpose: FormPurpose::AiHelper(Box::new(helper)),
                                ..dialog
                            }));
                        }
                    }
                }
                args.push(request);
                names = Vec::new();
            }
            AiTarget::Rename(target, paths) => {
                kind = "template";
                args.extend(["template".to_owned(), "--json".to_owned()]);
                if refine {
                    args.extend(["--current".to_owned(), target.value("template")]);
                }
                args.push(request);
                // Up to 200 names, spread over the list.
                let all: Vec<String> =
                    paths.iter().map(|p| p.file_name().unwrap_or_default().to_owned()).collect();
                let step = all.len().div_ceil(200).max(1);
                names = all.into_iter().step_by(step).collect();
            }
        }
        args.extend(names);
        let paths = self.context.paths.clone();
        self.spawn_task(async move {
            let _keep = script_file;
            let printed = Arc::new(Mutex::new(String::new()));
            let sink = printed.clone();
            let output: Arc<dyn Fn(&str) + Send + Sync> =
                Arc::new(move |line| sink.lock().unwrap_or_else(|e| e.into_inner()).push_str(line));
            let result = run_pnxr_ai(args, &paths, output).await.and_then(|()| {
                let text = printed.lock().unwrap_or_else(|e| e.into_inner()).clone();
                let wrong = |e: serde_json::Error| format!("unexpected answer from pnxr: {e}");
                if kind == "mask" {
                    serde_json::from_str::<AiMask>(&text).map(AiAnswer::Mask).map_err(wrong)
                } else if kind == "script" {
                    serde_json::from_str::<crate::masks::AiScript>(&text)
                        .map(AiAnswer::Script)
                        .map_err(wrong)
                } else if kind == "search" {
                    serde_json::from_str::<AiSearch>(&text).map(AiAnswer::Search).map_err(wrong)
                } else {
                    serde_json::from_str::<AiTemplate>(&text).map(AiAnswer::Template).map_err(wrong)
                }
            });
            AppEvent::AiHelperDone { token, result }
        });
        Some(Overlay::Form(FormDialog {
            purpose: FormPurpose::AiHelper(Box::new(helper)),
            ..dialog
        }))
    }

    /// The AI answered (or failed): fill the form it came from, or show why.
    pub(super) fn ai_helper_done(&mut self, token: u64, result: Result<AiAnswer, String>) {
        let asked = matches!(
            &self.overlay,
            Some(Overlay::Form(FormDialog { purpose: FormPurpose::AiHelper(h), .. })) if h.asking == Some(token)
        );
        if !asked {
            // Cancelled, or another request: not for this window.
            return;
        }
        let Some(Overlay::Form(FormDialog { form, purpose: FormPurpose::AiHelper(helper) })) =
            self.overlay.take()
        else {
            return;
        };
        let mut helper = *helper;
        match (result, helper.target.clone()) {
            (Ok(AiAnswer::Mask(answer)), AiTarget::Mask(target)) => {
                let mut target = *target;
                target.remember_for_undo();
                target.set_option("action", &answer.action);
                target.set_text("mask", &answer.mask);
                target.set_checked("regex", answer.regex);
                target.set_checked("case", answer.case);
                target.set_checked("files", answer.files);
                target.set_checked("folders", answer.folders);
                self.show_mask_form(target);
                self.set_status(format!("AI: {}", answer.explanation.trim()));
            }
            (Ok(AiAnswer::Search(answer)), AiTarget::Search(target)) => {
                let mut target = *target;
                target.remember_for_undo();
                Self::fill_search_form(&mut target, &answer.spec());
                self.show_search_form(target);
                self.set_status(format!("AI: {}", answer.explanation.trim()));
            }
            (Ok(AiAnswer::Template(answer)), AiTarget::Rename(target, paths)) => {
                let mut target = *target;
                target.remember_for_undo();
                target.set_text("template", &answer.template);
                self.show_rename_form(target, paths);
                self.set_status(format!("AI: {}", answer.explanation.trim()));
            }
            (Ok(AiAnswer::Script(answer)), AiTarget::Script(target, state)) => {
                self.fill_script_from_ai(*target, *state, &answer);
            }
            (Ok(_), _) => {
                helper.asking = None;
                self.overlay = Some(Overlay::Form(FormDialog {
                    form,
                    purpose: FormPurpose::AiHelper(Box::new(helper)),
                }));
            }
            (Err(error), _) => {
                helper.asking = None;
                let mut form = form;
                form.set_line("status", "");
                form.set_error("request", Some(error));
                self.overlay = Some(Overlay::Form(FormDialog {
                    form,
                    purpose: FormPurpose::AiHelper(Box::new(helper)),
                }));
            }
        }
    }

    /// Ctrl+U in a form the AI filled: back to how it was.
    pub(super) fn undo_ai(&mut self, form: &Form) -> Option<Form> {
        let before = form.undo.as_ref()?;
        self.set_status("AI fill undone");
        Some((**before).clone())
    }
}

fn ai_help_lines() -> Vec<String> {
    [
        "Write what you want in your own words; the AI fills the form for you.",
        "",
        "  Enter              asks the AI (Generate on an empty form)",
        "  Left / Right       Refine changes what the form holds, Clean and generate starts anew",
        "  Up / Down          earlier requests",
        "  Esc                closes this window, or cancels a request in progress",
        "",
        "The AI only fills the form: nothing is selected until you press Enter there.",
        "Ctrl+U in the form undoes the AI's fill. Only file names are sent, never contents.",
    ]
    .iter()
    .map(|l| (*l).to_owned())
    .collect()
}

/// `pnxr ai …` as a program (the same as the other AI helpers).
async fn run_pnxr_ai(
    args: Vec<String>,
    paths: &AppPaths,
    output: Arc<dyn Fn(&str) + Send + Sync>,
) -> Result<(), String> {
    super::plugins::run_pnxr(args, paths, None, output).await
}
