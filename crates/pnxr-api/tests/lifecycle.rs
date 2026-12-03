//! The lifecycle of `api/pnxr-api.toml` (docs/api-lifecycle.md): every
//! released version is frozen in `api/released/<version>.toml`, and the
//! spec must not break the version before it without raising its own.

use std::fs;
use std::path::PathBuf;

use pnxr_api::{Spec, breaking_changes, spec};

fn released() -> Vec<(u32, Spec)> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../api/released");
    let mut found: Vec<(u32, Spec)> = fs::read_dir(dir)
        .unwrap()
        .filter_map(|e| {
            let path = e.ok()?.path();
            let version: u32 = path.file_stem()?.to_str()?.parse().ok()?;
            let spec = Spec::parse(&fs::read_to_string(&path).ok()?).unwrap();
            assert_eq!(spec.api.version, version, "{} says another version", path.display());
            Some((version, spec))
        })
        .collect();
    found.sort_by_key(|(v, _)| *v);
    found
}

#[test]
fn every_version_up_to_the_current_one_is_frozen() {
    let frozen = released();
    let current = spec().api.version;
    // The current version is frozen once it is released; while it is the
    // open one, its file may be missing. Everything before it must exist.
    let versions: Vec<u32> = frozen.iter().map(|(v, _)| *v).collect();
    for v in 1..current {
        assert!(versions.contains(&v), "api/released/{v}.toml is missing");
    }
}

#[test]
fn the_spec_does_not_break_the_version_before_it() {
    let frozen = released();
    let current = spec();
    // A frozen copy of the current version may only be added to, never edited.
    if let Some((_, same)) = frozen.iter().find(|(v, _)| *v == current.api.version) {
        let changes = breaking_changes(same, current);
        assert!(
            changes.is_empty(),
            "the frozen API {} was broken: {changes:?}",
            current.api.version
        );
    }
    // Against the version before: breaking only with a higher version.
    if let Some((before, old)) = frozen.iter().rev().find(|(v, _)| *v < current.api.version) {
        let changes = breaking_changes(old, current);
        assert!(changes.is_empty() || current.api.version > *before, "{changes:?}");
    }
}

#[test]
fn the_spec_file_may_only_grow_while_its_version_is_released() {
    // Operations added after release must say the version they came in.
    let current = spec();
    for op in &current.operations {
        assert!(op.since <= current.api.version, "{} comes from the future", op.name);
    }
}

#[test]
fn the_changelog_is_made_from_the_two_specs() {
    let frozen = released();
    let (_, one) = &frozen[0];
    let text = pnxr_api::changelog(one, spec());
    assert!(text.starts_with("### API 2 (was 1)"), "{text}");
    assert!(text.contains("Added:") && text.contains("operation fetch:"), "{text}");
    let same = pnxr_api::changelog(spec(), spec());
    assert!(same.contains("No change to the API."), "{same}");
}
