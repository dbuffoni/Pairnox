//! Multi-rename (Shift+F2): one form with a readable template, the counter,
//! and a preview of every new name (SC-257).

use std::collections::HashSet;

use pnxr_ops::Counter;

use super::*;
use crate::dialogs::{FormDialog, FormPurpose, TemplateText};
use crate::form::{Control, Form, FormEvent, FormKey};
use crate::renames::{self, INSERTS, Source};

impl App {
    /// Opens the Multi-rename form for `targets`.
    pub(super) fn ask_multi_rename(&mut self, targets: Vec<VfsPath>) {
        let form = Form::new(
            "Multi-rename",
            "rename",
            vec![
                Control::text("template", "Template ", "{name}.{ext}"),
                Control::text("start", "Counter start", "1").width(6).on_row(1),
                Control::text("step", "step", "1").width(6).on_row(1),
                Control::check("changed", "Changed only", false).on_row(1),
                Control::read_only("summary", "", ""),
                Control::list("preview", ""),
            ],
        )
        .with_keys(&[FormKey::Ai, FormKey::Saved, FormKey::Save])
        .with_extra(&["{: insert"]);
        self.show_rename_form(form, targets);
    }

    /// Shows the form for `purpose` (the one a list or a helper came from).
    pub(super) fn show_form_for(&mut self, form: Form, purpose: FormPurpose) {
        match purpose {
            FormPurpose::Rename(paths) => self.show_rename_form(form, paths),
            FormPurpose::Search => self.show_search_form(form),
            _ => self.show_mask_form(form),
        }
    }

    /// Shows the rename form with its preview up to date.
    pub(super) fn show_rename_form(&mut self, mut form: Form, paths: Vec<VfsPath>) {
        self.refresh_rename(&mut form, &paths);
        self.overlay =
            Some(Overlay::Form(FormDialog { form, purpose: FormPurpose::Rename(paths) }));
    }

    fn rename_sources(&self, paths: &[VfsPath]) -> Vec<Source> {
        renames::sources(paths, self.workspace.active().entries())
    }

    /// The preview of what the form says.
    fn rename_preview(&self, form: &Form, paths: &[VfsPath]) -> (renames::Preview, Option<String>) {
        let number = |id: &str, what: &str| -> Result<u64, String> {
            form.value(id).trim().parse::<u64>().map_err(|_| format!("{what} must be a number"))
        };
        let (start, step) = (number("start", "Counter start"), number("step", "Step"));
        let counter_error = start.as_ref().err().or(step.as_ref().err()).cloned();
        let counter = Counter { start: start.unwrap_or(1), step: step.unwrap_or(1) };
        let taken: HashSet<String> =
            self.workspace.active().entries().iter().map(|e| e.name.clone()).collect();
        let preview = renames::preview(
            &self.rename_sources(paths),
            &form.value("template"),
            counter,
            form.checked("changed"),
            &form.left_out("preview"),
            &taken,
        );
        (preview, counter_error)
    }

    fn refresh_rename(&self, form: &mut Form, paths: &[VfsPath]) {
        let (preview, counter_error) = self.rename_preview(form, paths);
        form.set_error("template", preview.error.clone());
        form.set_error("start", counter_error.clone().filter(|e| e.starts_with("Counter")));
        form.set_error("step", counter_error.filter(|e| e.starts_with("Step")));
        form.set_line("summary", &format!("{}: {}", Self::count_text(paths), preview.summary));
        form.set_rows("preview", preview.rows, preview.ids, paths.len());
    }

    /// A key in the rename form.
    pub(super) fn rename_form_key(
        &mut self,
        mut dialog: FormDialog,
        paths: Vec<VfsPath>,
        press: KeyPress,
    ) -> Option<Overlay> {
        let in_template =
            dialog.form.controls.get(dialog.form.focus).is_some_and(|c| c.id == "template");
        if in_template
            && !self.pasting
            && press.text == Some('{')
            && !press.chord.ctrl
            && !press.chord.alt
        {
            self.open_insert_list(dialog.form, paths);
            return self.overlay.take();
        }
        match dialog.form.key(&press) {
            FormEvent::Cancel => return None,
            FormEvent::Help => {
                let mut help = MessageDialog::new("Multi-rename", renames::help_lines());
                help.back_stash = true;
                self.stash = Some(Overlay::Form(dialog));
                return Some(Overlay::Message(help));
            }
            FormEvent::Key(FormKey::Saved) => {
                self.open_saved_masks(dialog.form, FormPurpose::Rename(paths));
                return self.overlay.take();
            }
            FormEvent::Key(FormKey::Ai) => {
                self.open_ai_for_rename(dialog.form, paths);
                return self.overlay.take();
            }
            FormEvent::Key(FormKey::Undo) => {
                if let Some(before) = self.undo_ai(&dialog.form) {
                    dialog.form = before;
                }
            }
            FormEvent::Key(FormKey::Save) => {
                return Some(Overlay::Input(InputDialog::new(
                    "Save template",
                    "Name for this template:",
                    "",
                    InputPurpose::SaveMask(
                        Box::new(dialog.form),
                        Box::new(FormPurpose::Rename(paths)),
                    ),
                )));
            }
            FormEvent::Submit => {
                self.refresh_rename(&mut dialog.form, &paths);
                let (preview, counter_error) = self.rename_preview(&dialog.form, &paths);
                if preview.error.is_some() || counter_error.is_some() {
                    self.set_error("Fix the template first");
                } else if preview.conflicts > 0 {
                    self.set_error(format!(
                        "{} names are wrong or taken: change the template or leave those files out (Space)",
                        preview.conflicts
                    ));
                } else if preview.renamed == 0 {
                    self.set_error("Rename: no name would change");
                } else {
                    let sources = self.rename_sources(&paths);
                    let left_out = dialog.form.left_out("preview");
                    let (mut from, mut names) = (Vec::new(), Vec::new());
                    for (i, s) in sources.iter().enumerate() {
                        if left_out.get(i) != Some(&true) && preview.names[i] != s.name {
                            from.push(s.path.clone());
                            names.push(preview.names[i].clone());
                        }
                    }
                    self.run_renames(from, names);
                    return None;
                }
            }
            FormEvent::Changed | FormEvent::None | FormEvent::Key(_) => {}
        }
        self.refresh_rename(&mut dialog.form, &paths);
        Some(Overlay::Form(dialog))
    }

    /// Renames `paths` to `names`; Undo last rename and Ctrl+Z take it back.
    pub(super) fn run_renames(&mut self, paths: Vec<VfsPath>, names: Vec<String>) {
        let registry = self.context.registry.clone();
        self.workspace.active_mut().clear_selection();
        self.spawn_task(async move {
            let count = paths.len();
            let result = apply_renames(&registry, &paths, &names).await;
            let pairs = paths
                .iter()
                .zip(&names)
                .map(|(path, name)| (renamed(path, name), path.clone()))
                .filter(|(now, before)| now != before)
                .collect();
            undoable(
                UndoStep::MultiRenamed(pairs),
                done(result.map(|()| format!("Renamed {count} items")), None),
            )
        });
    }

    /// Undo last rename: takes back the last Multi-rename, if it is the
    /// last thing that can be undone.
    pub(super) fn undo_multi_rename(&mut self) {
        if matches!(self.undo.last(), Some(UndoStep::MultiRenamed(_))) {
            self.undo_last();
        } else {
            self.set_status("No Multi-rename to undo (only the last rename can be)");
        }
    }

    // ------------------------------------------------------- insert list

    fn open_insert_list(&mut self, form: Form, paths: Vec<VfsPath>) {
        let dialog = self.insert_dialog(form, paths, String::new(), 0);
        self.overlay = Some(Overlay::Choose(dialog));
    }

    fn insert_dialog(
        &self,
        form: Form,
        paths: Vec<VfsPath>,
        query: String,
        cursor: usize,
    ) -> ChooseDialog {
        let q = query.to_lowercase();
        let shown: Vec<usize> = (0..INSERTS.len())
            .filter(|&i| {
                INSERTS[i].word.contains(&q) || INSERTS[i].meaning.to_lowercase().contains(&q)
            })
            .collect();
        let items: Vec<String> = shown
            .iter()
            .map(|&i| format!("{:<12} {}", INSERTS[i].word, INSERTS[i].meaning))
            .collect();
        let mut dialog = ChooseDialog::new(
            "Insert in the template",
            items,
            ChoosePurpose::InsertPlaceholder { form: Box::new(form), paths, rows: shown },
        );
        dialog.footer = if query.is_empty() {
            crate::hints::list("insert", &["Type: filter"], "cancel")
        } else {
            crate::hints::status(
                &format!("Filter: {query}_"),
                &crate::hints::list("insert", &[], "cancel"),
            )
        };
        dialog.cursor = cursor.min(dialog.items.len().saturating_sub(1));
        dialog.query = Some(query);
        dialog
    }

    /// Keys of the insert list: typing filters, Esc goes back to the form.
    pub(super) fn insert_list_key(
        &mut self,
        dialog: &mut ChooseDialog,
        press: &KeyPress,
    ) -> Option<bool> {
        let ChoosePurpose::InsertPlaceholder { form, paths, .. } = &dialog.purpose else {
            return None;
        };
        let (form, paths) = ((**form).clone(), paths.clone());
        let mut query = dialog.query.clone().unwrap_or_default();
        match (press.plain(), press.text) {
            (Some(Key::Backspace), _) => {
                query.pop();
            }
            (_, Some(c))
                if !press.chord.ctrl && !press.chord.alt && !c.is_control() && c != ' ' =>
            {
                query.push(c);
            }
            _ => return None,
        }
        *dialog = self.insert_dialog(form, paths, query, 0);
        Some(true)
    }

    /// Enter on a row of the insert list.
    pub(super) fn insert_chosen(
        &mut self,
        mut form: Form,
        paths: Vec<VfsPath>,
        row: Option<usize>,
    ) {
        let Some(insert) = row.and_then(|i| INSERTS.get(i)) else {
            return self.show_rename_form(form, paths);
        };
        match insert.asks {
            None => {
                self.insert_text(&mut form, insert.text);
                self.show_rename_form(form, paths);
            }
            Some(change) => {
                let mut fields = vec![Control::text("find", "Find   ", "")];
                if change != "remove" {
                    fields.push(Control::text("with", "Replace", ""));
                }
                let title = match change {
                    "replace" => "Replace text",
                    "remove" => "Remove text",
                    _ => "Regular expression",
                };
                let mut ask = Form::new(title, "insert", fields);
                if change == "regex" {
                    ask.controls[0].label = "Pattern".into();
                    ask.controls[1].label = "Replace".into();
                }
                self.overlay = Some(Overlay::Form(FormDialog {
                    form: ask,
                    purpose: FormPurpose::TemplateText(Box::new(TemplateText {
                        form,
                        paths,
                        source: insert.text.to_owned(),
                        change: change.to_owned(),
                    })),
                }));
            }
        }
    }

    /// A key in the small form that asks for the text of a change.
    pub(super) fn template_text_key(
        &mut self,
        mut dialog: FormDialog,
        ask: TemplateText,
        press: KeyPress,
    ) -> Option<Overlay> {
        let back = |app: &mut App, ask: TemplateText| {
            app.show_rename_form(ask.form, ask.paths);
            app.overlay.take()
        };
        match dialog.form.key(&press) {
            FormEvent::Cancel => return back(self, ask),
            FormEvent::Submit => {
                let find = dialog.form.value("find");
                if find.is_empty() {
                    dialog.form.set_error("find", Some("Write the text to look for".into()));
                } else {
                    let quote = |t: &str| {
                        if t.is_empty()
                            || t.chars().any(|c| c.is_whitespace() || c == '"' || c == '}')
                        {
                            format!("\"{}\"", t.replace('"', ""))
                        } else {
                            t.to_owned()
                        }
                    };
                    let with = dialog.form.value("with");
                    let text = match ask.change.as_str() {
                        "remove" => format!("{{{} remove {}}}", ask.source, quote(&find)),
                        change => format!(
                            "{{{} {change} {} with {}}}",
                            ask.source,
                            quote(&find),
                            quote(&with)
                        ),
                    };
                    let mut ask = ask;
                    let check = pnxr_ops::NameTemplate::parse(&text);
                    if let Err(e) = check {
                        dialog.form.set_error("find", Some(e.0));
                    } else {
                        self.insert_text(&mut ask.form, &text);
                        return back(self, ask);
                    }
                    return Some(Overlay::Form(FormDialog {
                        form: dialog.form,
                        purpose: FormPurpose::TemplateText(Box::new(ask)),
                    }));
                }
            }
            _ => {}
        }
        Some(Overlay::Form(FormDialog {
            form: dialog.form,
            purpose: FormPurpose::TemplateText(Box::new(ask)),
        }))
    }

    /// Puts `text` into the template where the cursor is.
    fn insert_text(&self, form: &mut Form, text: &str) {
        if let Some(c) = form.control_mut("template") {
            for ch in text.chars() {
                c.field.handle(&KeyPress::char(ch));
            }
            form.focus = form.controls.iter().position(|c| c.id == "template").unwrap_or(0);
        }
    }
}
