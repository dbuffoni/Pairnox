//! Export listing and Import settings: one form each (SC-256).

use pnxr_config::{ExportBundle, ImportMode};

use super::*;
use crate::dialogs::{FormDialog, FormPurpose};
use crate::export::Format;
use crate::form::{Control, Form, FormEvent};

const MODES: [&str; 2] = ["Replace", "Merge"];

impl App {
    /// Export listing: format, where to, and whether only the selection.
    pub(super) fn ask_export(&mut self) {
        let panel = self.workspace.active();
        let selected = panel.entries().iter().any(|e| panel.is_selected(&e.name));
        let (_, entries) = self.listing_entries(selected);
        if entries.is_empty() {
            return self.set_error("Nothing to export");
        }
        let formats: Vec<&str> = Format::ALL.iter().map(|f| f.label()).collect();
        let form = Form::new(
            "Export listing",
            "export",
            vec![
                Control::option("format", "Format     ", &formats, 0),
                Control::text("destination", "Destination", "").on_row(2),
                Control::read_only("hint", "", "Empty: copy to the clipboard"),
                Control::check("selection", "Selection only", selected),
            ],
        );
        self.overlay = Some(Overlay::Form(FormDialog { form, purpose: FormPurpose::Export }));
    }

    /// A key in the Export form.
    pub(super) fn export_form_key(
        &mut self,
        mut dialog: FormDialog,
        press: KeyPress,
    ) -> Option<Overlay> {
        match dialog.form.key(&press) {
            FormEvent::Cancel => return None,
            FormEvent::Help => {
                let mut help = MessageDialog::new("Export listing", export_help_lines());
                help.back_stash = true;
                self.stash = Some(Overlay::Form(dialog));
                return Some(Overlay::Message(help));
            }
            FormEvent::Submit => {
                dialog.form.set_error("destination", None);
                let selection = dialog.form.checked("selection");
                let format = Format::ALL
                    .get(dialog.form.control("format").map_or(0, |c| c.index))
                    .copied()
                    .unwrap_or(Format::Csv);
                if self.listing_entries(selection).1.is_empty() {
                    dialog.form.set_error("selection", Some("Nothing is selected".into()));
                } else {
                    let to = dialog.form.value("destination");
                    match self.export_listing(format, selection, to.trim()) {
                        Ok(()) => return None,
                        Err(e) => dialog.form.set_error("destination", Some(e)),
                    }
                }
            }
            FormEvent::Changed | FormEvent::None | FormEvent::Key(_) => {}
        }
        Some(Overlay::Form(dialog))
    }

    /// Import settings: the file, and replace or merge.
    pub(super) fn ask_import(&mut self) {
        let form = Form::new(
            "Import settings",
            "import",
            vec![
                Control::text("file", "File", &home_file("pairnox-settings.toml")),
                Control::option("mode", "Mode", &MODES, 0),
                Control::read_only(
                    "hint",
                    "",
                    "Replace: all settings.  Merge: add bookmarks, connections and key overrides",
                ),
            ],
        );
        self.overlay = Some(Overlay::Form(FormDialog { form, purpose: FormPurpose::Import }));
    }

    /// A key in the Import form.
    pub(super) fn import_form_key(
        &mut self,
        mut dialog: FormDialog,
        press: KeyPress,
    ) -> Option<Overlay> {
        match dialog.form.key(&press) {
            FormEvent::Cancel => return None,
            FormEvent::Help => {
                let mut help = MessageDialog::new("Import settings", import_help_lines());
                help.back_stash = true;
                self.stash = Some(Overlay::Form(dialog));
                return Some(Overlay::Message(help));
            }
            FormEvent::Submit => {
                dialog.form.set_error("file", None);
                match ExportBundle::read(&expand_home(dialog.form.value("file").trim())) {
                    Ok(bundle) => {
                        let mode = if dialog.form.value("mode") == "Merge" {
                            ImportMode::Merge
                        } else {
                            ImportMode::Replace
                        };
                        self.context.config = bundle.apply(&self.context.config, mode);
                        self.apply_settings();
                        if self.save_settings() {
                            self.set_status("Settings imported");
                        }
                        return None;
                    }
                    Err(e) => dialog.form.set_error("file", Some(e.to_string())),
                }
            }
            FormEvent::Changed | FormEvent::None | FormEvent::Key(_) => {}
        }
        Some(Overlay::Form(dialog))
    }
}

fn export_help_lines() -> Vec<String> {
    [
        "Writes the names, sizes and dates of the folder to a file.",
        "",
        "  Format         CSV, JSON, Markdown or HTML (Left/Right)",
        "  Destination    a file of this computer that does not exist yet;",
        "                 empty copies the listing to the clipboard",
        "  Selection only just what is selected (when something is)",
        "",
        "Enter exports; Esc cancels.",
    ]
    .iter()
    .map(|l| (*l).to_owned())
    .collect()
}

fn import_help_lines() -> Vec<String> {
    [
        "Reads settings that were exported (Export settings).",
        "",
        "  File    the settings file to read",
        "  Mode    Replace changes all your settings; Merge only adds the bookmarks,",
        "          connections and key overrides it holds",
        "",
        "Enter imports; Esc cancels.",
    ]
    .iter()
    .map(|l| (*l).to_owned())
    .collect()
}
