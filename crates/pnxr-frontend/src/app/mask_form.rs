//! Select, Unselect and Keep only (`+`, `-`): one form (SC-255).

use pnxr_index::Mask;

use super::*;
use crate::dialogs::{FormDialog, FormPurpose};
use crate::form::{Control, Form, FormEvent, FormKey};
use crate::masks::{MaskMemory, count, source};

const ACTIONS: [&str; 3] = ["Select", "Unselect", "Keep only"];

impl App {
    /// Opens the mask form with the last settings, `action` chosen.
    pub(super) fn ask_mask(&mut self, action: usize) {
        let m = &self.last_mask;
        let mut form = Form::new(
            "Select by mask",
            "apply",
            vec![
                Control::option("action", "Action", &ACTIONS, action),
                Control::text("mask", "Mask  ", &m.text).on_row(1),
                Control::check("regex", "Regex", m.regex).on_row(1),
                Control::check("case", "Case", m.case).on_row(2),
                Control::check("files", "Files", m.files).on_row(2),
                Control::check("folders", "Folders", m.folders).on_row(2),
                Control::read_only("count", "", ""),
            ],
        )
        .with_keys(&[FormKey::Ai, FormKey::Saved, FormKey::Save]);
        // The mask is what is typed first.
        form.focus = 1;
        self.show_mask_form(form);
    }

    /// Shows the mask form with its count up to date.
    pub(super) fn show_mask_form(&mut self, mut form: Form) {
        self.refresh_mask(&mut form);
        self.overlay = Some(Overlay::Form(FormDialog { form, purpose: FormPurpose::Mask }));
    }

    fn mask_memory(form: &Form) -> MaskMemory {
        MaskMemory {
            action: ACTIONS.iter().position(|a| *a == form.value("action")).unwrap_or(0),
            text: form.value("mask"),
            regex: form.checked("regex"),
            case: form.checked("case"),
            files: form.checked("files"),
            folders: form.checked("folders"),
        }
    }

    /// Updates the count line and the error next to the mask.
    fn refresh_mask(&self, form: &mut Form) {
        let memory = Self::mask_memory(form);
        match count(self.workspace.active().entries(), &memory) {
            Ok(line) => {
                form.set_error("mask", None);
                form.set_line("count", &line);
            }
            Err(reason) => {
                form.set_error("mask", Some(reason));
                form.set_line("count", "");
            }
        }
    }

    /// A key in the mask form.
    pub(super) fn mask_form_key(
        &mut self,
        mut dialog: FormDialog,
        press: KeyPress,
    ) -> Option<Overlay> {
        match dialog.form.key(&press) {
            FormEvent::Cancel => return None,
            FormEvent::Help => {
                let mut help = MessageDialog::new("Select by mask", crate::masks::help_lines());
                help.back_stash = true;
                self.stash = Some(Overlay::Form(dialog));
                return Some(Overlay::Message(help));
            }
            FormEvent::Key(FormKey::Saved) => {
                self.open_saved_masks(dialog.form, FormPurpose::Mask);
                return self.overlay.take();
            }
            FormEvent::Key(FormKey::Ai) => {
                self.open_ai_for_mask(dialog.form);
                return self.overlay.take();
            }
            FormEvent::Key(FormKey::Undo) => {
                if let Some(before) = self.undo_ai(&dialog.form) {
                    dialog.form = before;
                }
            }
            FormEvent::Key(FormKey::Save) => {
                let initial = dialog.form.value("mask");
                return Some(Overlay::Input(InputDialog::new(
                    "Save mask",
                    "Name for this mask:",
                    &initial,
                    InputPurpose::SaveMask(Box::new(dialog.form), Box::new(FormPurpose::Mask)),
                )));
            }
            FormEvent::Submit => {
                let memory = Self::mask_memory(&dialog.form);
                match Mask::parse_with(&source(&memory.text, memory.regex), memory.case) {
                    Ok(mask) => {
                        let panel = self.workspace.active_mut();
                        let select = memory.action != 1;
                        if memory.action == 2 {
                            panel.clear_selection();
                        }
                        panel.select_matching(&mask, select, memory.files, memory.folders);
                        self.last_mask = memory;
                        return None;
                    }
                    Err(e) => {
                        dialog.form.set_error("mask", Some(e.reason));
                    }
                }
            }
            FormEvent::Changed | FormEvent::None | FormEvent::Key(_) => {}
        }
        self.refresh_mask(&mut dialog.form);
        Some(Overlay::Form(dialog))
    }
}
