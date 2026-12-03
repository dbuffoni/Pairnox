//! The plugins that ship in the repository are sound: each loads, its
//! module matches its `sha256`, and its calls fit the API of this version.

use std::path::Path;

use pnxr_script::plugin::Plugin;

#[test]
fn the_bundled_plugins_load_verify_and_pass_the_api_check() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins");
    let mut seen = 0;
    for entry in std::fs::read_dir(&root).unwrap().flatten() {
        let dir = entry.path();
        if !dir.join("plugin.json").is_file() {
            continue;
        }
        let plugin = Plugin::load(&dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
        plugin.verify().unwrap_or_else(|e| panic!("{e}"));
        let problems = plugin.check_api().unwrap_or_else(|e| panic!("{e}"));
        assert!(problems.is_empty(), "{}: {problems:?}", dir.display());
        if plugin.manifest.main.ends_with(".wasm") {
            assert!(plugin.manifest.sha256.is_some(), "{} has no sha256", dir.display());
        }
        seen += 1;
    }
    assert!(seen >= 3, "found {seen} plugins");
}
