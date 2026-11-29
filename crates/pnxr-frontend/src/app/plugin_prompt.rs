//! Plugins window, Ctrl+A: a prompt for another AI. The person says what
//! plugin they want; Pairnox writes the text to give any AI (the guide and
//! the API of plugins included), to copy or to save in a file.

use super::*;
use crate::dialogs::{AppForm, FormPurpose};
use crate::form::{FormEvent, FormField};

/// The text to give another AI for a plugin that does `idea`.
pub(crate) fn plugin_prompt(idea: &str) -> String {
    let idea = if idea.trim().is_empty() { "(describe the plugin here)" } else { idea.trim() };
    #[cfg(feature = "scripting")]
    let (guide, api) = (pnxr_script::GUIDE, pnxr_script::TYPES);
    #[cfg(not(feature = "scripting"))]
    let (guide, api) = ("", "");
    format!(
        "Write a plugin for Pairnox, a dual-pane file manager. A plugin is a folder with a \
         `plugin.json` manifest and a TypeScript script (`main.ts`).\n\n\
         What the plugin should do:\n{idea}\n\n\
         Answer with the complete contents of every file, each under its path. Ask in the \
         manifest only for the permissions it needs, give every command a \"short\" name of at \
         most 8 characters for the bottom bar, and comment the code so that someone who does \
         not program can follow it. Use only the API below and standard JavaScript.\n\n\
         <guide>\n{guide}\n</guide>\n\n<api file=\"pnxr.d.ts\">\n{api}\n</api>\n"
    )
}

impl App {
    /// Ctrl+A in the Plugins window.
    pub(super) fn open_plugin_prompt(&mut self) {
        let mut form = AppForm::new(
            "Prompt for another AI",
            FormPurpose::PluginPrompt,
            vec![
                FormField::text("idea", "Plugin idea", ""),
                FormField::button("copy", "Copy the prompt").gap(),
                FormField::button("save", "Save it to a file…"),
            ],
        );
        form.intro = vec![
            "Say what the plugin should do; Pairnox writes the text to give any AI,".into(),
            "with everything it needs to know about plugins.".into(),
        ];
        form.verb = "copy".into();
        form.has_help = true;
        refresh_prompt_notes(&mut form);
        self.overlay = Some(Overlay::Form(form));
    }

    /// An event of the prompt form.
    pub(super) fn plugin_prompt_event(
        &mut self,
        mut form: AppForm,
        event: FormEvent,
    ) -> Option<Overlay> {
        match event {
            FormEvent::Changed(_) => {
                refresh_prompt_notes(&mut form);
                Some(Overlay::Form(form))
            }
            FormEvent::Submit | FormEvent::Pressed("copy") => {
                if form.value("idea").trim().is_empty() {
                    if let Some(field) = form.field_mut("idea") {
                        field.error = Some("Say what the plugin should do first".into());
                    }
                    return Some(Overlay::Form(form));
                }
                self.copy_text(plugin_prompt(form.value("idea")), "the plugin prompt");
                None
            }
            FormEvent::Pressed("save") => {
                if form.value("idea").trim().is_empty() {
                    if let Some(field) = form.field_mut("idea") {
                        field.error = Some("Say what the plugin should do first".into());
                    }
                    return Some(Overlay::Form(form));
                }
                let file = self.context.paths.data_dir.join("plugin-prompt.md");
                self.ask(
                    "Save the prompt",
                    "File to write the prompt to:",
                    &file.display().to_string(),
                    InputPurpose::SavePluginPrompt(plugin_prompt(form.value("idea"))),
                );
                None
            }
            FormEvent::Help => {
                let lines = [
                    "Plugins are written by an AI more easily when it is told how they work.",
                    "This text does that: your idea, the guide and the plugin API.",
                    "",
                    "  Copy the prompt   puts it on the clipboard, to paste in any chat",
                    "  Save to a file    writes it as a Markdown file you can attach",
                    "",
                    "Put what the AI answers in a folder with its plugin.json, and install it",
                    "with `pnxr plugin install <folder>`.",
                ];
                let mut help = MessageDialog::new(
                    "Prompt for another AI",
                    lines.iter().map(|l| (*l).to_owned()).collect(),
                );
                help.then_form = Some(Box::new(form));
                help.back = true;
                Some(Overlay::Message(help))
            }
            _ => Some(Overlay::Form(form)),
        }
    }

    /// The typed file of "Save it to a file…".
    pub(super) fn save_plugin_prompt(&mut self, prompt: &str, file: &str) {
        let file = PathBuf::from(file.trim());
        match std::fs::write(&file, prompt) {
            Ok(()) => self.set_status(format!("The prompt is in {}", file.display())),
            Err(e) => self.set_error(format!("Cannot write {}: {e}", file.display())),
        }
    }
}

fn refresh_prompt_notes(form: &mut AppForm) {
    let size = plugin_prompt(form.value("idea")).chars().count();
    form.notes = vec![format!("The prompt is {size} characters long.")];
}
