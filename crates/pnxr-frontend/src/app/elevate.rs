//! Permission denied: retry the failed operation as administrator (SC-376).
//!
//! The app itself is never elevated. The failed job is described to a
//! separate `pnxr` process (`cp`, `mv` or `rm`, every path an argument of its
//! own, no shell), started through `pkexec` (a graphical session) or
//! `sudo -n` (the password already typed in a terminal; the sudo timestamp is
//! reused). What will run is shown first. Linux only for now.

use super::*;
use crate::dialogs::{ConfirmDialog, ConfirmPurpose};
use pnxr_transfer::{JobKind, JobSpec};

/// Whether a job error says the system refused for lack of rights.
pub(super) fn is_denied(error: &str) -> bool {
    let lower = error.to_ascii_lowercase();
    lower.contains("permission denied")
        || lower.contains("operation not permitted")
        || lower.contains("access is denied")
}

/// The words of the failure and the way out, with the real key.
pub(super) fn denied_message(title: &str, reason: &str, key: &str) -> String {
    let way = if key.is_empty() {
        "use \"Retry as administrator\" in the command list".to_owned()
    } else {
        format!("press {key} to retry it as administrator")
    };
    format!("Permission denied: {title}: {reason}. To go on, {way}.")
}

/// The arguments of `pnxr` that do what `spec` did, or why that cannot be
/// done elevated.
pub(super) fn arguments(spec: &JobSpec) -> Result<Vec<String>, String> {
    let local = |paths: &[VfsPath]| -> Result<Vec<String>, String> {
        paths
            .iter()
            .map(|p| {
                p.to_local_path()
                    .filter(|_| p.scheme() == "file")
                    .map(|p| p.display().to_string())
                    .ok_or_else(|| "only local folders can be retried as administrator".to_owned())
            })
            .collect()
    };
    let mut args = Vec::new();
    match spec.kind {
        JobKind::Copy | JobKind::Move => {
            args.push(if spec.kind == JobKind::Copy { "cp" } else { "mv" }.to_owned());
            args.push("--".into());
            args.extend(local(&spec.sources)?);
            let destination = spec.destination.clone().ok_or("no destination")?;
            args.extend(local(&[destination])?);
        }
        JobKind::Delete => {
            args.extend(["rm".to_owned(), "--yes".into(), "--".into()]);
            args.extend(local(&spec.sources)?);
        }
        _ => return Err("only copy, move and delete can be retried as administrator".into()),
    }
    Ok(args)
}

impl App {
    /// The most recent job that failed for lack of rights.
    fn denied_job(&self) -> Option<JobSpec> {
        self.jobs
            .iter()
            .rev()
            .find(|j| j.state == JobState::Failed && j.errors.first().is_some_and(|e| is_denied(e)))
            .map(|j| j.spec.clone())
    }

    /// The command "Retry as administrator": ask first, showing what will run.
    pub(super) fn retry_elevated(&mut self) {
        let Some(spec) = self.denied_job() else {
            return self.set_error("Nothing to retry: no operation failed for lack of rights");
        };
        if let Err(why) = arguments(&spec) {
            return self.set_error(format!("Cannot retry as administrator: {why}"));
        }
        if !cfg!(target_os = "linux") {
            return self.set_error("Retry as administrator is only available on Linux for now");
        }
        let mut lines = vec![
            format!(
                "{} {} item(s) with administrator rights?",
                spec.kind.doing(),
                spec.sources.len()
            ),
            String::new(),
        ];
        for source in spec.sources.iter().take(6) {
            lines.push(format!("  {}", display_location(source)));
        }
        if spec.sources.len() > 6 {
            lines.push(format!("  … and {} more", spec.sources.len() - 6));
        }
        if let Some(destination) = &spec.destination {
            lines.push(format!("  to {}", display_location(destination)));
        }
        if spec.kind == JobKind::Delete {
            lines.push("  deleted for good (no trash)".into());
        }
        lines.push(String::new());
        lines.push("The system asks for your password. New files belong to root.".into());
        self.overlay = Some(Overlay::Confirm(ConfirmDialog {
            title: "Retry as administrator".into(),
            lines,
            purpose: ConfirmPurpose::Elevate(Box::new(spec)),
        }));
    }

    /// Yes: run it through `pkexec` or `sudo -n`, in the background.
    pub(super) fn run_elevated(&mut self, spec: JobSpec) {
        let args = match arguments(&spec) {
            Ok(args) => args,
            Err(why) => return self.set_error(why),
        };
        let title = spec.title();
        let program = super::plugins::pnxr_program();
        let program = std::fs::canonicalize(&program).unwrap_or(program);
        let graphical =
            std::env::var_os("DISPLAY").is_some() || std::env::var_os("WAYLAND_DISPLAY").is_some();
        self.set_status(format!("Asking for administrator rights: {title}…"));
        self.spawn_task(async move {
            let finished = tokio::task::spawn_blocking(move || {
                let mut command = if graphical && which("pkexec") {
                    std::process::Command::new("pkexec")
                } else {
                    let mut c = std::process::Command::new("sudo");
                    c.arg("-n");
                    c
                };
                let sudo = command.get_program() == "sudo";
                command.arg(&program).args(&args).stdin(std::process::Stdio::null());
                (command.output(), sudo)
            })
            .await;
            let (message, error) = match finished {
                Ok((Ok(out), _)) if out.status.success() => {
                    (format!("Done as administrator: {title}"), false)
                }
                Ok((Ok(out), sudo)) => {
                    let text = String::from_utf8_lossy(&out.stderr);
                    let text = text.trim();
                    let why = if sudo && text.contains("password is required") {
                        "sudo needs your password: run `sudo -v` in a terminal, then try again"
                            .to_owned()
                    } else if out.status.code() == Some(126) || out.status.code() == Some(127) {
                        "the password prompt was cancelled or the password was wrong".to_owned()
                    } else if text.is_empty() {
                        format!("ended with {}", out.status)
                    } else {
                        text.trim_start_matches("pnxr: ").to_owned()
                    };
                    (format!("As administrator: {title}: {why}"), true)
                }
                Ok((Err(e), _)) => (format!("Cannot ask for administrator rights: {e}"), true),
                Err(e) => (e.to_string(), true),
            };
            AppEvent::TaskDone { message, error, reload: true, focus: None }
        });
    }
}

fn which(program: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|path| std::env::split_paths(&path).any(|dir| dir.join(program).is_file()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_refusals_for_lack_of_rights_are_retried() {
        assert!(is_denied("open /etc/x: Permission denied (os error 13)"));
        assert!(is_denied("Operation not permitted"));
        assert!(!is_denied("No such file or directory"));
    }

    #[test]
    fn the_message_names_the_real_key() {
        let text = denied_message("Copy a.txt", "Permission denied", "Ctrl+Shift+E");
        assert!(text.contains("press Ctrl+Shift+E"), "{text}");
        assert!(denied_message("x", "y", "").contains("command list"));
    }

    #[test]
    fn every_path_is_an_argument_of_its_own() {
        let spec = JobSpec::new(
            JobKind::Copy,
            vec![VfsPath::from_local("/a b/$(touch x)").unwrap()],
            Some(VfsPath::from_local("/root/dest").unwrap()),
            Default::default(),
        );
        let args = arguments(&spec).unwrap();
        assert_eq!(args[..2], ["cp", "--"]);
        assert_eq!(args.len(), 4);
        assert!(args[2].ends_with("$(touch x)"));
    }
}
