//! Non-regression coverage against the API spec (`api/pnxr-api.toml`): every
//! operation and every error code of the API the engine implements must be
//! used by at least one test of the script engine, so adding one to the spec
//! without a test fails here.

use std::fs;
use std::path::PathBuf;

fn test_sources() -> String {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests");
    let mut all = String::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        // This file names every operation in its message; it does not count.
        if name.ends_with(".rs") && name != "coverage.rs" && name != "api_spec.rs" {
            all.push_str(&fs::read_to_string(path).unwrap());
        }
    }
    all
}

/// Whether `word` appears in `text` as a whole word ("Failed" but not "FailedX").
fn mentions_word(text: &str, word: &str) -> bool {
    text.match_indices(word).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + word.len()..].chars().next();
        let part = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
        !part(before) && !part(after)
    })
}

#[test]
fn every_operation_of_the_api_is_run_by_a_test() {
    let spec = pnxr_api::spec_for(pnxr_script::API_VERSION).unwrap();
    let sources = test_sources();
    let missing: Vec<&str> = spec
        .operation_names()
        .into_iter()
        .filter(|name| !sources.contains(&format!("pnxr.{name}(")))
        .collect();
    assert!(missing.is_empty(), "no test calls: {missing:?}");
}

#[test]
fn every_error_code_of_the_api_is_checked_by_a_test() {
    let spec = pnxr_api::spec_for(pnxr_script::API_VERSION).unwrap();
    let sources = test_sources();
    let missing: Vec<&str> =
        spec.error_codes().into_iter().filter(|code| !mentions_word(&sources, code)).collect();
    assert!(missing.is_empty(), "no test mentions: {missing:?}");
}
