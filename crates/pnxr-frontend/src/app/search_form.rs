//! Search (Ctrl+F2): one form, the AI fills it, saved searches, and the
//! results list that fills while the search runs (SC-254).

use super::*;
use crate::dialogs::{FormDialog, FormPurpose};
use crate::form::{Control, Form, FormEvent, FormKey};
use crate::searches::SearchSpec;

impl App {
    /// Opens the Search form with the last search in it.
    pub(super) fn ask_search(&mut self) {
        let spec = self.last_search.clone();
        self.show_search_form(Self::search_form(&spec));
    }

    /// The form for `spec`.
    pub(super) fn search_form(spec: &SearchSpec) -> Form {
        let mut form = Form::new(
            "Search",
            "search",
            vec![
                Control::text("name", "Name       ", &spec.name).on_row(1),
                Control::check("name_regex", "Regex", spec.name_regex).on_row(1),
                Control::text("content", "Containing ", &spec.content).on_row(2),
                Control::check("content_regex", "Regex", spec.content_regex).on_row(2),
                Control::text("size_from", "Size       ", &spec.size_from).width(12).on_row(3),
                Control::text("size_to", "to", &spec.size_to).width(12).on_row(3),
                Control::text("newer", "Age        ", &spec.newer).width(12).on_row(4),
                Control::text("older", "to", &spec.older).width(12).on_row(4),
                Control::check("subfolders", "Subfolders", spec.subfolders).on_row(5),
                Control::check("case", "Case", spec.case).on_row(5),
                Control::check("archives", "Archives", spec.archives).on_row(5),
            ],
        )
        .with_keys(&[FormKey::Ai, FormKey::Saved, FormKey::Save]);
        form.focus = 0;
        form
    }

    /// What a Search form holds.
    pub(super) fn search_spec(form: &Form) -> SearchSpec {
        SearchSpec {
            name: form.value("name"),
            name_regex: form.checked("name_regex"),
            content: form.value("content"),
            content_regex: form.checked("content_regex"),
            size_from: form.value("size_from"),
            size_to: form.value("size_to"),
            newer: form.value("newer"),
            older: form.value("older"),
            subfolders: form.checked("subfolders"),
            case: form.checked("case"),
            archives: form.checked("archives"),
        }
    }

    /// Puts a search into the form's controls.
    pub(super) fn fill_search_form(form: &mut Form, spec: &SearchSpec) {
        form.set_text("name", &spec.name);
        form.set_checked("name_regex", spec.name_regex);
        form.set_text("content", &spec.content);
        form.set_checked("content_regex", spec.content_regex);
        form.set_text("size_from", &spec.size_from);
        form.set_text("size_to", &spec.size_to);
        form.set_text("newer", &spec.newer);
        form.set_text("older", &spec.older);
        form.set_checked("subfolders", spec.subfolders);
        form.set_checked("case", spec.case);
        form.set_checked("archives", spec.archives);
    }

    pub(super) fn show_search_form(&mut self, form: Form) {
        self.overlay = Some(Overlay::Form(FormDialog { form, purpose: FormPurpose::Search }));
    }

    /// A key in the Search form.
    pub(super) fn search_form_key(
        &mut self,
        mut dialog: FormDialog,
        press: KeyPress,
    ) -> Option<Overlay> {
        match dialog.form.key(&press) {
            FormEvent::Cancel => return None,
            FormEvent::Help => {
                let mut help = MessageDialog::new("Search", crate::searches::help_lines());
                help.back_stash = true;
                self.stash = Some(Overlay::Form(dialog));
                return Some(Overlay::Message(help));
            }
            FormEvent::Key(FormKey::Saved) => {
                self.open_saved_masks(dialog.form, FormPurpose::Search);
                return self.overlay.take();
            }
            FormEvent::Key(FormKey::Ai) => {
                self.open_ai_for_search(dialog.form);
                return self.overlay.take();
            }
            FormEvent::Key(FormKey::Undo) => {
                if let Some(before) = self.undo_ai(&dialog.form) {
                    dialog.form = before;
                }
            }
            FormEvent::Key(FormKey::Save) => {
                let initial = dialog.form.value("name");
                return Some(Overlay::Input(InputDialog::new(
                    "Save search",
                    "Name for this search:",
                    if initial == "*" { "" } else { &initial },
                    InputPurpose::SaveMask(Box::new(dialog.form), Box::new(FormPurpose::Search)),
                )));
            }
            FormEvent::Submit => {
                for id in ["name", "content", "size_from", "size_to", "newer", "older"] {
                    dialog.form.set_error(id, None);
                }
                let spec = Self::search_spec(&dialog.form);
                match spec.criteria(SystemTime::now()) {
                    Ok(criteria) => {
                        self.last_search = spec;
                        self.run_search(criteria);
                        return self.overlay.take();
                    }
                    Err((id, reason)) => {
                        dialog.form.set_error(id, Some(reason));
                        if let Some(at) = dialog.form.controls.iter().position(|c| c.id == id) {
                            dialog.form.focus = at;
                        }
                    }
                }
            }
            FormEvent::Changed | FormEvent::None | FormEvent::Key(_) => {}
        }
        Some(Overlay::Form(dialog))
    }

    /// Searches below the folder of the active panel: the results list opens
    /// at once and fills while the search goes on.
    fn run_search(&mut self, criteria: SearchCriteria) {
        let root = self.workspace.active().location().clone();
        let cancel = CancellationToken::new();
        self.search_cancel = Some(cancel.clone());
        let mut dialog = ChooseDialog::new(
            &format!("Search in {}", display_location(&root)),
            Vec::new(),
            ChoosePurpose::SearchResults(Vec::new()),
        );
        dialog.footer = crate::hints::status("searching…", &self.search_row());
        self.overlay = Some(Overlay::Choose(dialog));
        let registry = self.context.registry.clone();
        let events = self.events.clone();
        self.spawn_task(async move {
            let provider = match registry.provider_for(&root).await {
                Ok(provider) => provider,
                Err(e) => return AppEvent::SearchDone(Some(e.to_string())),
            };
            let opener = Arc::new(pnxr_app::RegistryArchives(registry.clone()));
            let mut hits = pnxr_index::search_in_archives(provider, root, criteria, cancel, opener);
            let mut error = None;
            while let Some(hit) = hits.recv().await {
                match hit {
                    Ok(hit) => {
                        let _ = events.send(AppEvent::SearchHit(hit));
                    }
                    // Unreadable folders do not stop the search.
                    Err(e) => error = Some(e.to_string()),
                }
            }
            AppEvent::SearchDone(error)
        });
    }

    /// The results list, whether it is shown or set aside for the viewer.
    pub(super) fn search_results_mut(&mut self) -> Option<&mut ChooseDialog> {
        match (&mut self.overlay, &mut self.results_back) {
            (Some(Overlay::Choose(d)), _)
                if matches!(d.purpose, ChoosePurpose::SearchResults(_)) =>
            {
                Some(d)
            }
            (_, Some(d)) => Some(d),
            _ => None,
        }
    }

    /// Esc in the results: while the search runs it stops (the hits found
    /// stay); then the form comes back with the last values, to run again.
    pub(super) fn search_results_escape(&mut self, mut dialog: ChooseDialog) -> Option<Overlay> {
        if let Some(cancel) = self.search_cancel.take() {
            cancel.cancel();
            if let ChoosePurpose::SearchResults(paths) = &dialog.purpose {
                dialog.footer = crate::hints::status(
                    &format!("{} found, stopped", paths.len()),
                    &self.search_row(),
                );
            }
            return Some(Overlay::Choose(dialog));
        }
        self.ask_search();
        self.overlay.take()
    }

    /// F3 in the results: the file under the cursor in the viewer; Esc there
    /// comes back to the results.
    pub(super) fn view_search_hit(&mut self, dialog: &ChooseDialog) {
        let ChoosePurpose::SearchResults(paths) = &dialog.purpose else { return };
        let Some(path) = paths.get(dialog.cursor).cloned() else { return };
        self.results_back = Some(dialog.clone());
        self.overlay =
            Some(Overlay::Viewer(Viewer::new(path.clone(), self.context.config.viewer.wrap)));
        self.load_file(path, false);
    }

    /// Ctrl+A in the Search form.
    pub(super) fn open_ai_for_search(&mut self, form: Form) {
        self.open_ai(crate::dialogs::AiTarget::Search(Box::new(form)));
    }
}
