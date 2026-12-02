//! The V8 engine and its declarations against the API spec
//! (`api/pnxr-api.toml`, ADR 0067). While V8 is there these tests keep the
//! old surface honest; the engines that replace it are checked the same way.

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use pnxr_script::plugin::Plugin;

fn repo(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..").join(path)
}

#[test]
fn the_v8_engine_implements_the_frozen_api_1() {
    // API 2 (the open spec) is for the Rhai and WASM engines; V8 keeps 1.
    assert_eq!(pnxr_script::API_VERSION, 1);
    assert!(pnxr_api::spec_for(pnxr_script::API_VERSION).is_some());
}

#[test]
fn the_declarations_have_the_operations_of_api_1() {
    let types = fs::read_to_string(repo("crates/pnxr-script/js/pnxr.d.ts")).unwrap();
    let declared: BTreeSet<String> = types
        .lines()
        .filter_map(|l| l.trim_start().strip_prefix("function "))
        .filter_map(|l| l.split(['(', '<']).next())
        .map(str::to_owned)
        .collect();
    let spec = pnxr_api::spec_for(pnxr_script::API_VERSION).unwrap();
    let wanted: BTreeSet<String> = spec.operation_names().iter().map(|n| n.to_string()).collect();
    assert_eq!(declared, wanted, "pnxr.d.ts and api/pnxr-api.toml disagree");
}

#[test]
fn the_declared_error_codes_are_the_ones_of_the_spec() {
    let types = fs::read_to_string(repo("crates/pnxr-script/js/pnxr.d.ts")).unwrap();
    let declared: BTreeSet<String> = types
        .lines()
        .filter_map(|l| l.trim_start().strip_prefix("| \""))
        .filter_map(|l| l.split('"').next())
        .filter(|c| c.chars().next().is_some_and(char::is_uppercase))
        .map(str::to_owned)
        .collect();
    let spec = pnxr_api::spec_for(pnxr_script::API_VERSION).unwrap();
    let wanted: BTreeSet<String> = spec.error_codes().iter().map(|c| c.to_string()).collect();
    assert_eq!(declared, wanted);
}

#[test]
fn every_plugin_of_the_repository_passes_the_api_check() {
    let mut checked = 0;
    for entry in fs::read_dir(repo("plugins")).unwrap() {
        let dir = entry.unwrap().path();
        if !dir.join("plugin.json").exists() {
            continue;
        }
        let plugin = Plugin::load(&dir).unwrap();
        let problems = plugin.check_api().unwrap();
        assert!(problems.is_empty(), "{}: {problems:?}", plugin.name());
        checked += 1;
    }
    assert!(checked >= 3, "the official plugins were not found");
}
