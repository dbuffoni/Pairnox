//! The saved masks of the mask form: a manager list (SC-295) of ready-made
//! masks and the user's own.

use pnxr_config::{SavedMask, SavedTemplate};

use super::*;
use crate::dialogs::{FormPurpose, MaskRow};
use crate::form::Form;
use crate::manager::{self, ManagerRow};
use crate::searches::SearchSpec;

/// What the saved items are called for the form they belong to.
fn kind(back: &FormPurpose) -> &'static str {
    match back {
        FormPurpose::Rename(_) => "template",
        FormPurpose::Search => "search",
        _ => "mask",
    }
}

impl App {
    fn mask_rows(&self, back: &FormPurpose) -> (Vec<ManagerRow>, Vec<MaskRow>) {
        let mut rows = Vec::new();
        let mut kinds = Vec::new();
        if matches!(back, FormPurpose::Search) {
            for (i, saved) in self.context.config.searches.iter().enumerate() {
                rows.push(ManagerRow {
                    name: saved.name.clone(),
                    detail: crate::searches::describe(saved),
                    fixed: false,
                });
                kinds.push(MaskRow::Mine(i));
            }
            return (rows, kinds);
        }
        if matches!(back, FormPurpose::Rename(_)) {
            for (i, (name, template)) in crate::renames::PRESETS.iter().enumerate() {
                rows.push(ManagerRow {
                    name: (*name).to_owned(),
                    detail: (*template).to_owned(),
                    fixed: true,
                });
                kinds.push(MaskRow::Ready(i));
            }
            for (i, saved) in self.context.config.templates.iter().enumerate() {
                rows.push(ManagerRow {
                    name: saved.name.clone(),
                    detail: saved.template.clone(),
                    fixed: false,
                });
                kinds.push(MaskRow::Mine(i));
            }
            return (rows, kinds);
        }
        for (i, (name, mask)) in crate::masks::PRESETS.iter().enumerate() {
            rows.push(ManagerRow {
                name: (*name).to_owned(),
                detail: (*mask).to_owned(),
                fixed: true,
            });
            kinds.push(MaskRow::Ready(i));
        }
        for (i, saved) in self.context.config.masks.iter().enumerate() {
            let regex = if saved.regex { "re: " } else { "" };
            rows.push(ManagerRow {
                name: saved.name.clone(),
                detail: format!("{regex}{}", saved.mask),
                fixed: false,
            });
            kinds.push(MaskRow::Mine(i));
        }
        (rows, kinds)
    }

    /// Opens the saved masks list for `form`, filtered by `query`, the cursor
    /// on row `cursor` of the shown ones.
    pub(super) fn open_saved_masks(&mut self, form: Form, back: FormPurpose) {
        let dialog = self.saved_masks_dialog(form, back, String::new(), 0);
        self.overlay = Some(Overlay::Choose(dialog));
    }

    fn saved_masks_dialog(
        &self,
        form: Form,
        back: FormPurpose,
        query: String,
        cursor: usize,
    ) -> ChooseDialog {
        let (rows, kinds) = self.mask_rows(&back);
        let shown = manager::filter(&rows, &query);
        let items = manager::lines(&rows, &shown);
        let kinds: Vec<MaskRow> = shown.iter().map(|&i| kinds[i]).collect();
        let cursor = cursor.min(items.len().saturating_sub(1));
        let row = shown.get(cursor).map(|&i| &rows[i]);
        let footer = manager::footer("load", &["Ctrl+S: save current"], row, &query);
        let mut dialog = ChooseDialog::new(
            &match kind(&back) {
                "search" => "Saved searches".to_owned(),
                what => format!("Saved {what}s"),
            },
            items,
            ChoosePurpose::SavedMasks { form: Box::new(form), back: Box::new(back), rows: kinds },
        );
        dialog.footer = footer;
        dialog.cursor = cursor;
        dialog.query = Some(query);
        dialog
    }

    /// Rebuilds the list after the filter or the cursor changed.
    fn refresh_saved_masks(&self, dialog: &mut ChooseDialog) {
        if let ChoosePurpose::SavedMasks { form, back, .. } = &dialog.purpose {
            let query = dialog.query.clone().unwrap_or_default();
            *dialog =
                self.saved_masks_dialog((**form).clone(), (**back).clone(), query, dialog.cursor);
        }
    }

    /// Keys of the saved masks list; `None`: not one of its keys.
    pub(super) fn saved_masks_key(
        &mut self,
        dialog: &mut ChooseDialog,
        press: &KeyPress,
    ) -> Option<bool> {
        let ChoosePurpose::SavedMasks { form, back, rows } = &dialog.purpose else { return None };
        let (form, back, row) =
            ((**form).clone(), (**back).clone(), rows.get(dialog.cursor).copied());
        let what = kind(&back);
        let key = press.plain();
        let mut query = dialog.query.clone().unwrap_or_default();
        if press.chord.ctrl && !press.chord.alt && press.chord.key == Key::Char('s') {
            let initial = match &back {
                FormPurpose::Rename(_) => String::new(),
                FormPurpose::Search => match form.value("name") {
                    name if name == "*" => String::new(),
                    name => name,
                },
                _ => form.value("mask"),
            };
            let mut ask = InputDialog::new(
                &format!("Save {what}"),
                &format!("Name for this {what}:"),
                &initial,
                InputPurpose::SaveMask(Box::new(form), Box::new(back)),
            );
            ask.field.set_cursor(0);
            self.overlay = Some(Overlay::Input(ask));
            return Some(false);
        }
        match (key, press.text, row) {
            (Some(Key::F(2)), _, Some(MaskRow::Mine(i))) => {
                let name = self.saved_name(&back, i);
                self.overlay = Some(Overlay::Input(InputDialog::new(
                    &format!("Rename {what}"),
                    "New name:",
                    &name,
                    InputPurpose::RenameMask(i, Box::new(form), Box::new(back)),
                )));
                return Some(false);
            }
            (Some(Key::Delete), _, Some(MaskRow::Mine(i))) => {
                let name = self.saved_name(&back, i);
                self.overlay = Some(super::forget_question(
                    Forget::Mask(i, Box::new(form), Box::new(back)),
                    format!("Remove the saved {what} \"{name}\"?"),
                ));
                return Some(false);
            }
            (Some(Key::F(2) | Key::Delete), _, _) => return Some(true),
            (Some(Key::Backspace), _, _) => {
                query.pop();
            }
            (_, Some(c), _) if !press.chord.ctrl && !press.chord.alt && !c.is_control() => {
                query.push(c);
            }
            _ => return None,
        }
        dialog.query = Some(query);
        dialog.cursor = 0;
        self.refresh_saved_masks(dialog);
        Some(true)
    }

    fn saved_name(&self, back: &FormPurpose, i: usize) -> String {
        match back {
            FormPurpose::Rename(_) => self.context.config.templates[i].name.clone(),
            FormPurpose::Search => self.context.config.searches[i].name.clone(),
            _ => self.context.config.masks[i].name.clone(),
        }
    }

    /// Enter on a row: its mask (or template) goes into the form.
    pub(super) fn saved_mask_chosen(
        &mut self,
        mut form: Form,
        back: FormPurpose,
        kind: Option<MaskRow>,
    ) {
        let templates = matches!(back, FormPurpose::Rename(_));
        let searches = matches!(back, FormPurpose::Search);
        match kind {
            Some(MaskRow::Mine(i)) if searches => {
                if let Some(saved) = self.context.config.searches.get(i) {
                    Self::fill_search_form(&mut form, &SearchSpec::from_saved(saved));
                }
            }
            Some(MaskRow::Ready(i)) if templates => {
                if let Some((_, template)) = crate::renames::PRESETS.get(i) {
                    form.set_text("template", template);
                }
            }
            Some(MaskRow::Mine(i)) if templates => {
                if let Some(saved) = self.context.config.templates.get(i).cloned() {
                    form.set_text("template", &saved.template);
                }
            }
            Some(MaskRow::Ready(i)) => {
                if let Some((_, mask)) = crate::masks::PRESETS.get(i) {
                    form.set_text("mask", mask);
                    form.set_checked("regex", false);
                }
            }
            Some(MaskRow::Mine(i)) => {
                if let Some(saved) = self.context.config.masks.get(i).cloned() {
                    form.set_text("mask", &saved.mask);
                    form.set_checked("regex", saved.regex);
                    form.set_checked("case", saved.case);
                    form.set_checked("files", saved.files);
                    form.set_checked("folders", saved.folders);
                }
            }
            None => {}
        }
        self.show_form_for(form, back);
    }

    /// The name typed for saving the form's content.
    pub(super) fn save_mask_named(&mut self, form: Form, back: FormPurpose, name: &str) {
        let name = name.trim();
        if name.is_empty() {
            return self.open_saved_masks(form, back);
        }
        if matches!(back, FormPurpose::Search) {
            let saved = Self::search_spec(&form).saved(name);
            let all = &mut self.context.config.searches;
            match all.iter_mut().find(|s| s.name == saved.name) {
                Some(existing) => *existing = saved,
                None => all.push(saved),
            }
            self.save_settings();
            self.set_status(format!("Saved search \"{name}\""));
            return self.open_saved_masks(form, back);
        }
        if matches!(back, FormPurpose::Rename(_)) {
            let saved = SavedTemplate { name: name.to_owned(), template: form.value("template") };
            let all = &mut self.context.config.templates;
            match all.iter_mut().find(|t| t.name == saved.name) {
                Some(existing) => *existing = saved,
                None => all.push(saved),
            }
            self.save_settings();
            self.set_status(format!("Saved template \"{name}\""));
            return self.open_saved_masks(form, back);
        }
        let saved = SavedMask {
            name: name.to_owned(),
            mask: form.value("mask"),
            regex: form.checked("regex"),
            case: form.checked("case"),
            files: form.checked("files"),
            folders: form.checked("folders"),
        };
        let masks = &mut self.context.config.masks;
        match masks.iter_mut().find(|m| m.name == saved.name) {
            Some(existing) => *existing = saved,
            None => masks.push(saved),
        }
        self.save_settings();
        self.set_status(format!("Saved mask \"{name}\""));
        self.open_saved_masks(form, back);
    }

    /// The new name typed for a saved mask or template.
    pub(super) fn rename_mask(&mut self, index: usize, form: Form, back: FormPurpose, name: &str) {
        let name = name.trim();
        if !name.is_empty() {
            if matches!(back, FormPurpose::Search) {
                if let Some(saved) = self.context.config.searches.get_mut(index) {
                    saved.name = name.to_owned();
                    self.save_settings();
                }
            } else if matches!(back, FormPurpose::Rename(_)) {
                if let Some(saved) = self.context.config.templates.get_mut(index) {
                    saved.name = name.to_owned();
                    self.save_settings();
                }
            } else if let Some(saved) = self.context.config.masks.get_mut(index) {
                saved.name = name.to_owned();
                self.save_settings();
            }
        }
        self.open_saved_masks(form, back);
    }

    /// A saved mask or template was forgotten: back to the list.
    pub(super) fn forget_mask(&mut self, index: usize, form: Form, back: FormPurpose) {
        if matches!(back, FormPurpose::Search) {
            if index < self.context.config.searches.len() {
                self.context.config.searches.remove(index);
                self.save_settings();
            }
        } else if matches!(back, FormPurpose::Rename(_)) {
            if index < self.context.config.templates.len() {
                self.context.config.templates.remove(index);
                self.save_settings();
            }
        } else if index < self.context.config.masks.len() {
            self.context.config.masks.remove(index);
            self.save_settings();
        }
        self.open_saved_masks(form, back);
    }
}
