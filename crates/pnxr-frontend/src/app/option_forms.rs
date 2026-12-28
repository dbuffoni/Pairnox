//! Export listing and Import settings: one form each.

use pnxr_app::backup::{Backup, ExportOptions};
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
                let mut help = MessageDialog::help("Export listing", export_help_lines());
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
                Control::password("passphrase", "Passphrase"),
                Control::read_only(
                    "hint",
                    "",
                    "Replace: everything.  Merge: add to what is here.  Passphrase: only for saved logins and keys",
                ),
            ],
        );
        self.overlay = Some(Overlay::Form(FormDialog { form, purpose: FormPurpose::Import }));
    }

    /// Export settings: where to, and what goes in.
    pub(super) fn ask_export_settings(&mut self) {
        let form = Form::new(
            "Export settings",
            "export",
            vec![
                Control::text("file", "File", &home_file("pairnox-settings.zip")),
                Control::check("scripts", "Scripts", true),
                Control::check("plugins", "Plugins and their permissions", true),
                Control::check("state", "State of this computer (window, last folders)", false),
                Control::check("secrets", "Saved logins and API keys (encrypted)", false),
                Control::password("passphrase", "Passphrase"),
                Control::read_only(
                    "hint",
                    "",
                    "Secrets need a passphrase.  A name ending in .toml: settings only",
                ),
            ],
        );
        self.overlay =
            Some(Overlay::Form(FormDialog { form, purpose: FormPurpose::ExportSettings }));
    }

    /// A key in the Export settings form.
    pub(super) fn export_settings_form_key(
        &mut self,
        mut dialog: FormDialog,
        press: KeyPress,
    ) -> Option<Overlay> {
        match dialog.form.key(&press) {
            FormEvent::Cancel => return None,
            FormEvent::Help => {
                let mut help = MessageDialog::help("Export settings", export_settings_help_lines());
                help.back_stash = true;
                self.stash = Some(Overlay::Form(dialog));
                return Some(Overlay::Message(help));
            }
            FormEvent::Submit => {
                dialog.form.set_error("file", None);
                dialog.form.set_error("passphrase", None);
                let file = expand_home(dialog.form.value("file").trim());
                let wants_secrets = dialog.form.checked("secrets");
                let passphrase = dialog.form.value("passphrase");
                if wants_secrets && passphrase.is_empty() {
                    dialog
                        .form
                        .set_error("passphrase", Some("Type a passphrase for the secrets".into()));
                } else if file.extension().is_some_and(|e| e == "toml") {
                    match ExportBundle::new(&self.context.config).write(&file) {
                        Ok(()) => {
                            self.set_status(format!("Settings exported to {}", file.display()));
                            return None;
                        }
                        Err(e) => dialog.form.set_error("file", Some(e.to_string())),
                    }
                } else {
                    let options = ExportOptions {
                        scripts: dialog.form.checked("scripts"),
                        plugins: dialog.form.checked("plugins"),
                        machine_state: dialog.form.checked("state"),
                        secrets_passphrase: wants_secrets.then_some(passphrase),
                    };
                    match pnxr_app::backup::export(
                        &self.context.paths,
                        &self.context.config,
                        self.context.secrets.as_ref(),
                        &options,
                        &file,
                    ) {
                        Ok(report) => {
                            self.set_status(format!(
                                "Exported to {}: {}",
                                file.display(),
                                report.one_line()
                            ));
                            return None;
                        }
                        Err(e) => dialog.form.set_error("file", Some(e)),
                    }
                }
            }
            FormEvent::Changed | FormEvent::None | FormEvent::Key(_) => {}
        }
        Some(Overlay::Form(dialog))
    }

    /// Applies a read settings file and saves the new settings.
    pub(super) fn run_import(&mut self, backup: Backup, mode: ImportMode) -> Result<(), String> {
        let (config, report) = backup.import(
            &self.context.paths,
            self.context.secrets.as_ref(),
            &self.context.config,
            mode,
        )?;
        self.context.config = config;
        self.apply_settings();
        if self.save_settings() {
            self.set_status(format!("Imported: {}", report.one_line()));
        }
        Ok(())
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
                let mut help = MessageDialog::help("Import settings", import_help_lines());
                help.back_stash = true;
                self.stash = Some(Overlay::Form(dialog));
                return Some(Overlay::Message(help));
            }
            FormEvent::Submit => {
                dialog.form.set_error("file", None);
                dialog.form.set_error("passphrase", None);
                let file = expand_home(dialog.form.value("file").trim());
                let passphrase = dialog.form.value("passphrase");
                let passphrase = (!passphrase.is_empty()).then_some(passphrase);
                match Backup::read(&file, passphrase.as_deref()) {
                    Ok(backup) => {
                        let mode = if dialog.form.value("mode") == "Merge" {
                            ImportMode::Merge
                        } else {
                            ImportMode::Replace
                        };
                        // Permissions of plugins from another computer are
                        // never applied without asking.
                        if let Some(summary) = backup.foreign_grants(&self.context.paths) {
                            let items = vec![
                                format!("Import with the plugins' permissions ({summary})"),
                                "Import without them (plugins ask when first used)".to_owned(),
                            ];
                            return Some(Overlay::Choose(ChooseDialog::new(
                                "This file did not come from this computer",
                                items,
                                ChoosePurpose::ImportGrants { backup: Box::new(backup), mode },
                            )));
                        }
                        match self.run_import(backup, mode) {
                            Ok(()) => return None,
                            Err(e) => dialog.form.set_error("file", Some(e)),
                        }
                    }
                    Err(e) if e.contains("passphrase") => {
                        dialog.form.set_error("passphrase", Some(e));
                    }
                    Err(e) => dialog.form.set_error("file", Some(e)),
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

fn export_settings_help_lines() -> Vec<String> {
    [
        "Writes your settings, and what goes with them, to one zip file.",
        "",
        "  File         where to write it (a name ending in .toml: settings only)",
        "  Scripts      your scripts",
        "  Plugins      installed plugins and what they may do",
        "  State        window size, last folders and statistics of this computer",
        "  Secrets      saved logins, AI keys and certificates, encrypted with the",
        "               passphrase (without it nobody can read them)",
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
        "  File        the file to read (a zip, or a settings file of an older version)",
        "  Mode        Replace changes everything the file holds; Merge adds to what is",
        "              here (bookmarks, connections, key overrides, scripts, plugins)",
        "  Passphrase  needed only for saved logins and keys; without it they are skipped",
        "",
        "Enter imports; Esc cancels.",
    ]
    .iter()
    .map(|l| (*l).to_owned())
    .collect()
}
