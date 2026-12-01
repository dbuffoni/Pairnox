//! The saved masks of the mask form: a manager list (SC-295) of ready-made
//! masks and the user's own.

use pnxr_config::SavedMask;

use super::*;
use crate::dialogs::MaskRow;
use crate::form::Form;
use crate::manager::{self, ManagerRow};

impl App {
    fn mask_rows(&self) -> (Vec<ManagerRow>, Vec<MaskRow>) {
        let mut rows = Vec::new();
        let mut kinds = Vec::new();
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
    pub(super) fn open_saved_masks(&mut self, form: Form) {
        let dialog = self.saved_masks_dialog(form, String::new(), 0);
        self.overlay = Some(Overlay::Choose(dialog));
    }

    fn saved_masks_dialog(&self, form: Form, query: String, cursor: usize) -> ChooseDialog {
        let (rows, kinds) = self.mask_rows();
        let shown = manager::filter(&rows, &query);
        let items = manager::lines(&rows, &shown);
        let kinds: Vec<MaskRow> = shown.iter().map(|&i| kinds[i]).collect();
        let cursor = cursor.min(items.len().saturating_sub(1));
        let row = shown.get(cursor).map(|&i| &rows[i]);
        let footer = manager::footer("load", &["Ctrl+S: save current"], row, &query);
        let mut dialog = ChooseDialog::new(
            "Saved masks",
            items,
            ChoosePurpose::SavedMasks { form: Box::new(form), rows: kinds },
        );
        dialog.footer = footer;
        dialog.cursor = cursor;
        dialog.query = Some(query);
        dialog
    }

    /// Rebuilds the list after the filter or the cursor changed.
    fn refresh_saved_masks(&self, dialog: &mut ChooseDialog) {
        if let ChoosePurpose::SavedMasks { form, .. } = &dialog.purpose {
            let query = dialog.query.clone().unwrap_or_default();
            *dialog = self.saved_masks_dialog((**form).clone(), query, dialog.cursor);
        }
    }

    /// Keys of the saved masks list; `None`: not one of its keys.
    pub(super) fn saved_masks_key(
        &mut self,
        dialog: &mut ChooseDialog,
        press: &KeyPress,
    ) -> Option<bool> {
        let ChoosePurpose::SavedMasks { form, rows } = &dialog.purpose else { return None };
        let (form, row) = ((**form).clone(), rows.get(dialog.cursor).copied());
        let key = press.plain();
        let mut query = dialog.query.clone().unwrap_or_default();
        if press.chord.ctrl && !press.chord.alt && press.chord.key == Key::Char('s') {
            let initial = form.value("mask");
            let mut ask = InputDialog::new(
                "Save mask",
                "Name for this mask:",
                &initial,
                InputPurpose::SaveMask(Box::new(form)),
            );
            ask.field.set_cursor(0);
            self.overlay = Some(Overlay::Input(ask));
            return Some(false);
        }
        match (key, press.text, row) {
            (Some(Key::F(2)), _, Some(MaskRow::Mine(i))) => {
                let name = self.context.config.masks[i].name.clone();
                self.overlay = Some(Overlay::Input(InputDialog::new(
                    "Rename mask",
                    "New name:",
                    &name,
                    InputPurpose::RenameMask(i, Box::new(form)),
                )));
                return Some(false);
            }
            (Some(Key::Delete), _, Some(MaskRow::Mine(i))) => {
                let name = self.context.config.masks[i].name.clone();
                self.overlay = Some(super::forget_question(
                    Forget::Mask(i, Box::new(form)),
                    format!("Remove the saved mask \"{name}\"?"),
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

    /// Enter on a row: its mask goes into the form.
    pub(super) fn saved_mask_chosen(&mut self, mut form: Form, kind: Option<MaskRow>) {
        match kind {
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
        self.show_mask_form(form);
    }

    /// The name typed for saving the form's content.
    pub(super) fn save_mask_named(&mut self, form: Form, name: &str) {
        let name = name.trim();
        if name.is_empty() {
            return self.open_saved_masks(form);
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
        self.open_saved_masks(form);
    }

    /// The new name typed for a saved mask.
    pub(super) fn rename_mask(&mut self, index: usize, form: Form, name: &str) {
        let name = name.trim();
        if !name.is_empty()
            && let Some(saved) = self.context.config.masks.get_mut(index)
        {
            saved.name = name.to_owned();
            self.save_settings();
        }
        self.open_saved_masks(form);
    }

    /// A saved mask was forgotten: back to the list.
    pub(super) fn forget_mask(&mut self, index: usize, form: Form) {
        if index < self.context.config.masks.len() {
            self.context.config.masks.remove(index);
            self.save_settings();
        }
        self.open_saved_masks(form);
    }
}
