//! config and keys.

use std::path::Path;
use std::process::ExitCode;

use pnxr_app::AppContext;
use pnxr_app::backup;
use pnxr_app::sync::{self, SyncMode};
use pnxr_config::{ExportBundle, ImportMode};

use super::CmdResult;
use crate::cli::{ConfigAction, ConfigArgs};

pub async fn config(mut context: AppContext, args: ConfigArgs) -> CmdResult {
    match args.action {
        ConfigAction::Path => {
            crate::out!("settings: {}", context.paths.config_file().display());
            crate::out!("journal:  {}", context.paths.journal_file().display());
        }
        ConfigAction::Show => crate::out!("{}", context.config.to_toml().trim_end()),
        ConfigAction::Export { file, no_scripts, no_plugins, state, secrets } => {
            if file.ends_with(".toml") {
                ExportBundle::new(&context.config).write(Path::new(&file))?;
                crate::out!("settings exported to {file}");
                return Ok(ExitCode::SUCCESS);
            }
            let options = backup::ExportOptions {
                scripts: !no_scripts,
                plugins: !no_plugins,
                machine_state: state,
                secrets_passphrase: if secrets { Some(passphrase()?) } else { None },
            };
            let report = backup::export(
                &context.paths,
                &context.config,
                context.secrets.as_ref(),
                &options,
                Path::new(&file),
            )?;
            crate::out!("exported to {file}: {}", report.one_line());
        }
        ConfigAction::Import { file, merge, trust_plugin_grants } => {
            let path = Path::new(&file);
            // Ask for the passphrase only when the file needs one.
            let mut found = backup::Backup::read(path, None)?;
            if found.has_secrets()
                && let Some(passphrase) = passphrase_if_given()?
            {
                found = backup::Backup::read(path, Some(&passphrase))?;
            }
            let mode = if merge { ImportMode::Merge } else { ImportMode::Replace };
            // Permissions from another computer are never applied silently.
            if !trust_plugin_grants && let Some(summary) = found.foreign_grants(&context.paths) {
                eprintln!(
                    "pnxr: the file is from another computer: {summary} not applied \
                     (--trust-plugin-grants applies them)"
                );
                found = found.without_grants();
            }
            let (settings, report) =
                found.import(&context.paths, context.secrets.as_ref(), &context.config, mode)?;
            context.config = settings;
            context.save_config()?;
            crate::out!("imported from {file}: {}", report.one_line());
        }
        ConfigAction::Push { locations, merge } => {
            let mode = if merge { SyncMode::Merge } else { SyncMode::Replace };
            let mut failed = false;
            for text in &locations {
                let result = async {
                    let location = crate::location::parse(text).map_err(|e| e.to_string())?;
                    sync::push(&context.registry, &context.config, &location, mode).await
                }
                .await;
                match result {
                    Ok(file) => crate::out!("settings sent to {file}"),
                    Err(e) => {
                        eprintln!("pnxr: {text}: {e}");
                        failed = true;
                    }
                }
            }
            if failed {
                return Ok(ExitCode::FAILURE);
            }
        }
        ConfigAction::Pull { location, merge } => {
            let location = crate::location::parse(&location)?;
            let (theirs, file) = sync::pull(&context.registry, &location).await?;
            let mode = if merge { ImportMode::Merge } else { ImportMode::Replace };
            context.config = ExportBundle::new(&theirs).apply(&context.config, mode);
            context.save_config()?;
            crate::out!("settings fetched from {file}");
        }
    }
    Ok(ExitCode::SUCCESS)
}

pub fn keys(context: &AppContext) -> CmdResult {
    for (category, rows) in context.keymap.help() {
        crate::out!("{}", category.title());
        for (keys, label) in rows {
            crate::out!("  {keys:<22} {label}");
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// The passphrase of the secrets: PNXR_PASSPHRASE, or the first line of the input.
fn passphrase_if_given() -> Result<Option<String>, String> {
    if let Some(value) = std::env::var_os("PNXR_PASSPHRASE") {
        return Ok(Some(value.to_string_lossy().into_owned()));
    }
    if std::io::IsTerminal::is_terminal(&std::io::stdin()) {
        return Ok(None);
    }
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).map_err(|e| e.to_string())?;
    let line = line.trim_end_matches(['\r', '\n']).to_owned();
    Ok((!line.is_empty()).then_some(line))
}

fn passphrase() -> Result<String, String> {
    passphrase_if_given()?
        .ok_or_else(|| "give the passphrase in PNXR_PASSPHRASE or on the input".to_owned())
}
