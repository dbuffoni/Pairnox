//! New text file: a name and the text of the file, in one form.

use super::*;
use crate::dialogs::{FormDialog, FormPurpose};
use crate::form::{Control, Form, FormEvent, FormKey};

impl App {
    /// New text file: the name (first) and the content (several lines). The
    /// file is made in the folder of the active panel.
    pub(super) fn ask_new_file(&mut self) {
        let here = display_location(self.workspace.active().location());
        let controls = vec![
            Control::text("name", "Name ", ""),
            Control::read_only("folder", "In   ", &here),
            Control::multi("content", "", ""),
        ];
        let form = Form::new("New text file", "create", controls).with_keys(&[FormKey::Save]);
        self.overlay = Some(Overlay::Form(FormDialog { form, purpose: FormPurpose::NewFile }));
    }

    /// A key in the New text file form.
    pub(super) fn new_file_form_key(
        &mut self,
        mut dialog: FormDialog,
        press: KeyPress,
    ) -> Option<Overlay> {
        match dialog.form.key(&press) {
            FormEvent::Cancel => return None,
            FormEvent::Help => {
                let mut help = MessageDialog::help("New text file", new_file_help_lines());
                help.back_stash = true;
                self.stash = Some(Overlay::Form(dialog));
                return Some(Overlay::Message(help));
            }
            FormEvent::Key(FormKey::Save) | FormEvent::Submit => {
                dialog.form.set_error("name", None);
                let name = dialog.form.value("name").trim().to_owned();
                match self.check_new_file_name(&name) {
                    Ok(()) => {
                        let content = dialog.form.value("content");
                        self.create_text_file(name, content);
                        return None;
                    }
                    Err(e) => {
                        dialog.form.set_error("name", Some(e));
                        dialog.form.focus = 0;
                    }
                }
            }
            FormEvent::Changed | FormEvent::None | FormEvent::Key(_) => {}
        }
        Some(Overlay::Form(dialog))
    }

    /// Why `name` cannot be the name of the new file, if it cannot.
    fn check_new_file_name(&self, name: &str) -> Result<(), String> {
        if name.is_empty() {
            return Err("Give the file a name".into());
        }
        if name.contains('/') || name.contains('\\') || name == "." || name == ".." {
            return Err("A name has no / in it (use New folder for folders)".into());
        }
        let panel = self.workspace.active();
        if panel.entries().iter().any(|e| e.name == name) {
            return Err(format!("{name} is already here"));
        }
        Ok(())
    }

    /// Writes `content` to a new file `name` in the active panel's folder. It
    /// never replaces a file (the provider refuses if one appeared since).
    fn create_text_file(&mut self, name: String, content: String) {
        let here = self.workspace.active().location().clone();
        let registry = self.context.registry.clone();
        self.spawn_task(async move {
            let path = here.join(&name);
            let result = write_new_file(&registry, &path, content.as_bytes()).await;
            let step = UndoStep::CreatedFile(path);
            undoable(step, done(result.map(|()| format!("Created {name}")), Some(name)))
        });
    }
}

/// Writes `data` to the file `path`, which must not exist.
pub(super) async fn write_new_file(
    registry: &pnxr_vfs::ProviderRegistry,
    path: &VfsPath,
    data: &[u8],
) -> pnxr_vfs::Result<()> {
    use tokio::io::AsyncWriteExt;
    let provider = registry.provider_for(path).await?;
    let mut sink = provider.write(path, pnxr_vfs::WriteOptions::create_new()).await?;
    sink.write_all(data).await.map_err(|e| pnxr_vfs::VfsError::from_io(path, e))?;
    sink.shutdown().await.map_err(|e| pnxr_vfs::VfsError::from_io(path, e))?;
    Ok(())
}

fn new_file_help_lines() -> Vec<String> {
    [
        "Makes a text file in the folder of the active panel.",
        "",
        "Type the name, then Tab to the text. Enter in the text starts a new line.",
        "Enter in the name, or Ctrl+S anywhere, creates the file.",
        "A name that is already in the folder is refused: nothing is replaced.",
        "Ctrl+Z takes the new file away again.",
    ]
    .iter()
    .map(|s| (*s).to_owned())
    .collect()
}
