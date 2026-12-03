//! `api-changes OLD.toml NEW.toml`: prints the changelog of the API between
//! two spec files (Markdown). Exits with 1 when something breaks while the
//! version stays the same, so a breaking change cannot be merged without a
//! new version (docs/api-lifecycle.md). CI runs it against the spec of the
//! last release tag.

use std::process::ExitCode;

use pnxr_api::{Spec, breaking_changes, changelog};

fn load(path: &str) -> Result<Spec, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    Spec::parse(&text).map_err(|e| format!("{path}: {e}"))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [old, new] = args.as_slice() else {
        eprintln!("usage: api-changes OLD.toml NEW.toml");
        return ExitCode::from(2);
    };
    let (old, new) = match (load(old), load(new)) {
        (Ok(old), Ok(new)) => (old, new),
        (Err(e), _) | (_, Err(e)) => {
            eprintln!("{e}");
            return ExitCode::from(2);
        }
    };
    print!("{}", changelog(&old, &new));
    if new.api.version == old.api.version && !breaking_changes(&old, &new).is_empty() {
        eprintln!("the API breaks and its version is still {}: raise it", new.api.version);
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
