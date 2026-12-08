//! Advanced pack (one form: path, format, level, password) and the password
//! of encrypted archives.

use pnxr_archive::{ArchiveFormat, Compression};
use pnxr_transfer::{JobKind, JobSpec};
use pnxr_vfs::VfsPath;

use super::{App, MessageDialog, resolve_location};
use crate::dialogs::{FormDialog, FormPurpose, InputDialog, InputPurpose, Overlay};
use crate::form::{Control, Form, FormEvent};
use crate::input::KeyPress;

/// The compression levels offered, with their names.
const LEVELS: [(&str, u32); 4] = [("Fastest", 1), ("Fast", 3), ("Normal", 6), ("Smallest", 9)];

/// Whether `format` can be protected by a password.
fn can_lock(format: ArchiveFormat) -> bool {
    matches!(format, ArchiveFormat::Zip | ArchiveFormat::SevenZ)
}

/// Whether `format` has a compression level to choose.
fn has_level(format: ArchiveFormat) -> bool {
    !matches!(format, ArchiveFormat::SevenZ | ArchiveFormat::Tar(Compression::None))
}

/// `name` with the extension of `format`: the one it has (of any format
/// that can be written) is replaced, a name without one gets it.
pub fn with_extension(name: &str, format: ArchiveFormat) -> String {
    let lower = name.to_ascii_lowercase();
    let mut known: Vec<String> = ArchiveFormat::writable().iter().map(|f| f.extension()).collect();
    // The longest first, so `.tar.gz` goes before `.gz`.
    known.sort_by_key(|e| std::cmp::Reverse(e.len()));
    let stem = known
        .iter()
        .find(|e| lower.len() > e.len() + 1 && lower.ends_with(&format!(".{e}")))
        .map_or(name, |e| &name[..name.len() - e.len() - 1]);
    format!("{stem}.{}", format.extension())
}

impl App {
    /// The advanced Pack form (Ctrl+O in its question): the typed name picks
    /// the format.
    pub(super) fn ask_pack_form(&mut self, paths: Vec<VfsPath>, typed: &str) {
        let one = paths.len() == 1;
        let formats: Vec<ArchiveFormat> = ArchiveFormat::writable()
            .into_iter()
            // A single compressed file holds one file only.
            .filter(|f| one || !matches!(f, ArchiveFormat::Compressed(_)))
            .collect();
        let typed = typed.trim();
        let name = typed.rsplit(['/', '\\']).next().unwrap_or_default();
        let start = ArchiveFormat::from_file_name(name)
            .and_then(|wanted| formats.iter().position(|&f| f == wanted))
            .unwrap_or(0);
        let labels: Vec<String> = formats.iter().map(|f| f.extension()).collect();
        let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
        let levels: Vec<&str> = LEVELS.iter().map(|(name, _)| *name).collect();
        let title = format!("Pack {}", Self::count_text(&paths));
        let mut form = Form::new(
            &title,
            "pack",
            vec![
                Control::text("archive", "Archive   ", &with_extension(typed, formats[start]))
                    .on_row(1),
                Control::option("format", "Format  ", &labels, start).on_row(2),
                Control::option("level", "Level  ", &levels, 2).on_row(2),
                Control::password("password", "Password ").on_row(3),
                Control::password("repeat", "Repeat  ").on_row(3),
                Control::check("show", "Show", false).on_row(3),
            ],
        );
        Self::sync_pack_form(&mut form, &formats);
        self.show_pack_form(form, paths);
    }

    fn pack_formats(paths: &[VfsPath]) -> Vec<ArchiveFormat> {
        ArchiveFormat::writable()
            .into_iter()
            .filter(|f| paths.len() == 1 || !matches!(f, ArchiveFormat::Compressed(_)))
            .collect()
    }

    /// Hides what the format has no use for and shows or hides the password.
    fn sync_pack_form(form: &mut Form, formats: &[ArchiveFormat]) {
        let format = formats.get(Self::pack_choice(form)).copied().unwrap_or(ArchiveFormat::Zip);
        form.set_hidden("level", !has_level(format));
        for id in ["password", "repeat", "show"] {
            form.set_hidden(id, !can_lock(format));
        }
        let shown = form.checked("show");
        form.show_secret(&["password", "repeat"], shown);
    }

    fn pack_choice(form: &Form) -> usize {
        form.control("format").map_or(0, |c| c.index)
    }

    pub(super) fn show_pack_form(&mut self, form: Form, paths: Vec<VfsPath>) {
        self.overlay = Some(Overlay::Form(FormDialog { form, purpose: FormPurpose::Pack(paths) }));
    }

    /// A key in the Pack form.
    pub(super) fn pack_form_key(
        &mut self,
        mut dialog: FormDialog,
        paths: Vec<VfsPath>,
        press: KeyPress,
    ) -> Option<Overlay> {
        let formats = Self::pack_formats(&paths);
        let before = Self::pack_choice(&dialog.form);
        match dialog.form.key(&press) {
            FormEvent::Cancel => return None,
            FormEvent::Help => {
                let mut help = MessageDialog::help("Pack", pack_help_lines());
                help.back_stash = true;
                self.stash = Some(Overlay::Form(dialog));
                return Some(Overlay::Message(help));
            }
            FormEvent::Submit => {
                if self.pack_submit(&mut dialog.form, &formats, &paths) {
                    return None;
                }
            }
            FormEvent::Changed | FormEvent::None | FormEvent::Key(_) => {}
        }
        // The extension follows the format.
        if Self::pack_choice(&dialog.form) != before
            && let Some(&format) = formats.get(Self::pack_choice(&dialog.form))
        {
            let typed = dialog.form.value("archive");
            if !typed.trim().is_empty() {
                dialog.form.set_text("archive", &with_extension(typed.trim(), format));
            }
        }
        Self::sync_pack_form(&mut dialog.form, &formats);
        Some(Overlay::Form(FormDialog { purpose: FormPurpose::Pack(paths), ..dialog }))
    }

    /// Enter in the Pack form: starts the packing, or says what is wrong.
    fn pack_submit(
        &mut self,
        form: &mut Form,
        formats: &[ArchiveFormat],
        paths: &[VfsPath],
    ) -> bool {
        for id in ["archive", "repeat"] {
            form.set_error(id, None);
        }
        let Some(&format) = formats.get(Self::pack_choice(form)) else { return false };
        let typed = form.value("archive");
        if typed.trim().is_empty() {
            form.set_error("archive", Some("Type where the archive goes".into()));
            return false;
        }
        let password = if can_lock(format) { form.value("password") } else { String::new() };
        if can_lock(format) && password != form.value("repeat") {
            form.set_error("repeat", Some("The two passwords differ".into()));
            return false;
        }
        let output = match resolve_location(
            &with_extension(typed.trim(), format),
            self.workspace.active().location(),
        ) {
            Ok(output) => output,
            Err(e) => {
                form.set_error("archive", Some(e));
                return false;
            }
        };
        let level = form.control("level").and_then(|c| LEVELS.get(c.index)).map_or(6, |&(_, n)| n);
        self.submit_pack(
            paths.to_vec(),
            output,
            format,
            level,
            (!password.is_empty()).then_some(password),
        );
        true
    }

    /// Queues the packing of `paths` into the archive `output`.
    pub(super) fn submit_pack(
        &mut self,
        paths: Vec<VfsPath>,
        output: VfsPath,
        format: ArchiveFormat,
        level: u32,
        password: Option<String>,
    ) {
        let options = self.context.job_options_to(None, Some(&output));
        let spec = JobSpec {
            pack: Some(pnxr_transfer::PackSpec { format, level, encrypted: password.is_some() }),
            ..JobSpec::new(JobKind::Pack, paths, Some(output), options)
        };
        let title = spec.title();
        match self.manager.submit_with_password(spec, password) {
            Ok(_) => {
                self.set_status(format!("Queued: {title}"));
                self.workspace.active_mut().clear_selection();
            }
            Err(e) => self.set_error(e.to_string()),
        }
        self.refresh_jobs();
    }

    /// The password of an encrypted archive.
    pub(super) fn submit_archive_input(&mut self, purpose: InputPurpose, text: &str) {
        let InputPurpose::ArchivePassword(container) = purpose else { return };
        let unpacking = self.password_wanted.take().filter(|a| *a == container);
        if text.is_empty() {
            self.password_declined.insert(container.to_string());
            return;
        }
        pnxr_archive::set_password(&container, text);
        self.context.registry.forget(&container);
        match unpacking {
            Some(archive) => self.unpack_archive(archive),
            None => self.reload_panels(None),
        }
    }

    /// Asks for the password of an encrypted archive one of the panels is
    /// in, once it is known that one is needed (opening it, or reading
    /// from it, failed for that reason).
    pub(super) fn ask_archive_password(&mut self) {
        let mut shown: Vec<VfsPath> = self.password_wanted.iter().cloned().collect();
        for side in [pnxr_panel::SideId::Left, pnxr_panel::SideId::Right] {
            let mut next = self.workspace.side(side).panel().location().container();
            while let Some(container) = next {
                shown.push(container.clone());
                next = container.container();
            }
        }
        let keys: Vec<String> = shown.iter().map(ToString::to_string).collect();
        // Archives that were left may ask again next time.
        self.password_declined.retain(|k| keys.contains(k));
        // A viewer that could not read the file gives way to the question.
        if self.overlay.as_ref().is_some_and(|o| !matches!(o, Overlay::Viewer(_))) {
            return;
        }
        for container in shown {
            if pnxr_archive::needs_password(&container)
                && !self.password_declined.contains(&container.to_string())
            {
                let prompt = if pnxr_archive::was_refused(&container) {
                    format!(
                        "Wrong password. Try again for {}:",
                        container.file_name().unwrap_or("the archive")
                    )
                } else {
                    format!(
                        "{} is encrypted. Password (not stored anywhere):",
                        container.file_name().unwrap_or("The archive")
                    )
                };
                let mut dialog = InputDialog::new(
                    "Password",
                    &prompt,
                    "",
                    InputPurpose::ArchivePassword(container),
                );
                dialog.secret = true;
                self.overlay = Some(Overlay::Input(dialog));
                return;
            }
        }
    }
}

fn pack_help_lines() -> Vec<String> {
    [
        "Packs the items into one archive.",
        "",
        "  Archive      where the archive goes; the extension follows the format",
        "  Format       Left/Right: zip, 7z, tar and the compressed tars; a single file can",
        "               also be compressed alone (gz, xz, bz2, zst)",
        "  Level        Fastest to Smallest (zip and the compressed formats)",
        "  Password     zip and 7z only (AES-256; 7z hides the names too). Empty: none.",
        "               It is not stored anywhere. Repeat it to be sure.",
        "  Show         shows the password as you type it",
        "",
        "Enter packs in the background; Esc cancels.",
    ]
    .iter()
    .map(|l| (*l).to_owned())
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_extension_follows_the_format() {
        use Compression::*;
        assert_eq!(with_extension("/tmp/photos.zip", ArchiveFormat::SevenZ), "/tmp/photos.7z");
        assert_eq!(with_extension("photos", ArchiveFormat::Zip), "photos.zip");
        assert_eq!(with_extension("photos.tar.gz", ArchiveFormat::Tar(Zstd)), "photos.tar.zst");
        assert_eq!(with_extension("a.b.zip", ArchiveFormat::Tar(Xz)), "a.b.tar.xz");
        // A name that only looks like an extension is kept whole.
        assert_eq!(with_extension("my.report", ArchiveFormat::Zip), "my.report.zip");
        assert_eq!(with_extension(".zip", ArchiveFormat::Zip), ".zip.zip");
    }

    #[test]
    fn only_zip_and_7z_take_a_password() {
        use Compression::*;
        assert!(can_lock(ArchiveFormat::Zip) && can_lock(ArchiveFormat::SevenZ));
        assert!(!can_lock(ArchiveFormat::Tar(Gzip)));
        assert!(!has_level(ArchiveFormat::SevenZ) && has_level(ArchiveFormat::Zip));
    }
}
