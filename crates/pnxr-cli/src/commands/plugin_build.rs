//! `pnxr plugin new`, `build` and `pack`: making a plugin (ADR 0068).
//!
//! A plugin is a Rhai script (`main.rhai`) or a Rust crate compiled to WASM
//! (`plugin.wasm`, written against `pnxr-sdk`). `build` is the one place that
//! checks a plugin against the API spec: it is what CI runs for every plugin
//! of the repository, so a plugin that builds here installs and runs there.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use super::CmdResult;

/// The Rust target of compiled plugins.
const TARGET: &str = "wasm32-unknown-unknown";

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// `pnxr plugin new NAME [--rust]`.
pub fn new(name: &str, rust: bool, dir: Option<String>) -> CmdResult {
    if !valid_name(name) {
        return Err(format!("{name:?}: use lowercase letters, digits and dashes").into());
    }
    let dir = PathBuf::from(dir.unwrap_or_else(|| name.to_owned()));
    if dir.exists() {
        return Err(format!("{} already exists", dir.display()).into());
    }
    fs::create_dir_all(&dir)?;
    let manifest = |main: &str, extra: &str| {
        format!(
            "{{\n  \"name\": \"{name}\",\n  \"version\": \"0.1.0\",\n  \"api\": 2,\n  \
             \"description\": \"What {name} does, in one line\",\n  \"main\": \"{main}\",\n{extra}  \
             \"commands\": [\n    {{ \"id\": \"run\", \"title\": \"Run {name}\", \"short\": \"Run\", \"category\": \"Tools\" }}\n  ],\n  \
             \"permissions\": {{ \"read\": [\"$PANEL\"] }}\n}}\n"
        )
    };
    if rust {
        let crate_name = name.replace('-', "_");
        fs::write(dir.join("plugin.json"), manifest("plugin.wasm", "  \"sha256\": \"\",\n"))?;
        fs::write(
            dir.join("Cargo.toml"),
            format!(
                "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\npublish = false\n\n\
                 # Not part of any workspace: `pnxr plugin build` compiles it to {TARGET}.\n[workspace]\n\n\
                 [lib]\ncrate-type = [\"cdylib\", \"rlib\"]\n\n[dependencies]\n\
                 pnxr-sdk = \"{}\"\n\n[profile.release]\nopt-level = \"s\"\nlto = true\n\
                 codegen-units = 1\npanic = \"abort\"\nstrip = true\n",
                env!("CARGO_PKG_VERSION")
            ),
        )?;
        fs::create_dir_all(dir.join("src"))?;
        fs::write(
            dir.join("src/lib.rs"),
            "use pnxr_sdk::{Request, Result, fs, print};\n\npnxr_sdk::entry!(run);\n\n\
             fn run(request: Request) -> Result<()> {\n    let panel = request.context().panel.unwrap_or_default();\n    \
             for entry in fs::list(&panel)? {\n        print(&entry.name);\n    }\n    Ok(())\n}\n",
        )?;
        fs::write(dir.join(".gitignore"), "/target\nplugin.wasm\n/dist\n")?;
        let _ = crate_name;
        crate::out!(
            "created {}: edit src/lib.rs, then `pnxr plugin build` (needs `rustup target add {TARGET}`)",
            dir.display()
        );
    } else {
        fs::write(dir.join("plugin.json"), manifest("main.rhai", ""))?;
        fs::write(
            dir.join("main.rhai"),
            "// Lists the files of the active panel. See `pnxr run --guide`.\n\
             for f in panel.files() {\n    log(f.name);\n}\n",
        )?;
        crate::out!(
            "created {}: edit main.rhai, then `pnxr test {} --json`",
            dir.display(),
            dir.display()
        );
    }
    Ok(ExitCode::SUCCESS)
}

/// Compiles the Rust plugin in `dir` and puts the module at `plugin.wasm`.
fn compile(dir: &Path) -> Result<(), String> {
    let cargo = dir.join("Cargo.toml");
    let text = fs::read_to_string(&cargo).map_err(|e| format!("{}: {e}", cargo.display()))?;
    let value: toml::Table = text.parse().map_err(|e| format!("{}: {e}", cargo.display()))?;
    let package = value
        .get("package")
        .and_then(|p| p.get("name"))
        .and_then(|n| n.as_str())
        .ok_or_else(|| format!("{}: no [package] name", cargo.display()))?
        .replace('-', "_");
    let status = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
        .args(["build", "--release", "--target", TARGET, "--manifest-path"])
        .arg(&cargo)
        .arg("--target-dir")
        .arg(dir.join("target"))
        .status()
        .map_err(|e| format!("cannot run cargo: {e}"))?;
    if !status.success() {
        return Err(format!(
            "cargo failed (is the target installed? `rustup target add {TARGET}`)"
        ));
    }
    let built = dir.join("target").join(TARGET).join("release").join(format!("{package}.wasm"));
    fs::copy(&built, dir.join("plugin.wasm"))
        .map_err(|e| format!("{}: {e} (the crate must be a cdylib)", built.display()))?;
    Ok(())
}

/// Writes the module's sha256 into `plugin.json` (text edit: the file keeps
/// its layout).
fn write_hash(dir: &Path, hash: &str) -> Result<(), String> {
    let path = dir.join("plugin.json");
    let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let line = format!("  \"sha256\": \"{hash}\",");
    let mut out = Vec::new();
    let mut done = false;
    for l in text.lines() {
        if l.trim_start().starts_with("\"sha256\"") {
            out.push(line.clone());
            done = true;
        } else {
            out.push(l.to_owned());
            if !done && l.trim_start().starts_with("\"main\"") {
                // Inserted below `main`; an existing hash further down is replaced above.
            }
        }
    }
    if !done {
        let at = out
            .iter()
            .position(|l| l.trim_start().starts_with("\"main\""))
            .ok_or("plugin.json has no \"main\"")?;
        out.insert(at + 1, line);
    }
    fs::write(&path, out.join("\n") + "\n").map_err(|e| e.to_string())
}

/// Builds the plugin in `dir` and checks it; returns the plugin.
fn build_in(dir: &Path) -> Result<pnxr_script::plugin::Plugin, String> {
    let manifest_text = fs::read_to_string(dir.join("plugin.json"))
        .map_err(|e| format!("{}: {e}", dir.join("plugin.json").display()))?;
    let wasm = manifest_text.contains("\"main\": \"plugin.wasm\"")
        || manifest_text.contains("\"main\":\"plugin.wasm\"");
    if wasm {
        if dir.join("Cargo.toml").is_file() {
            compile(dir)?;
        } else if !dir.join("plugin.wasm").is_file() {
            return Err("plugin.wasm is missing and there is no Cargo.toml to build it from".into());
        }
        let hash =
            pnxr_hash::hash_local_file(&dir.join("plugin.wasm"), pnxr_vfs::HashAlgorithm::Sha256)
                .map_err(|e| e.to_string())?;
        write_hash(dir, &hash)?;
    }
    let plugin = pnxr_script::plugin::Plugin::load(dir).map_err(|e| e.to_string())?;
    let problems = plugin.check_api().map_err(|e| e.to_string())?;
    if !problems.is_empty() {
        return Err(problems.join("\n"));
    }
    Ok(plugin)
}

/// `pnxr plugin build [DIR]`.
pub fn build(dir: Option<&str>) -> CmdResult {
    let dir = PathBuf::from(dir.unwrap_or("."));
    let plugin = build_in(&dir)?;
    let m = &plugin.manifest;
    crate::out!("{} {} (API {}): the API check passes", m.name, m.version, m.api.unwrap_or(2));
    if let Some(hash) = &m.sha256 {
        crate::out!("{}  {}", hash, m.main);
    }
    Ok(ExitCode::SUCCESS)
}

/// `pnxr plugin pack [DIR]`.
pub fn pack(dir: Option<&str>, out: Option<String>) -> CmdResult {
    use std::io::Write;

    let dir = PathBuf::from(dir.unwrap_or("."));
    let plugin = build_in(&dir)?;
    let m = &plugin.manifest;
    let out = out.map(PathBuf::from).unwrap_or_else(|| dir.join("dist"));
    fs::create_dir_all(&out)?;
    let file = out.join(format!("{}-{}.zip", m.name, m.version));
    let mut zip = zip::ZipWriter::new(fs::File::create(&file)?);
    let options = zip::write::SimpleFileOptions::default();
    for name in ["plugin.json", m.main.as_str(), "README.md", "LICENSE"] {
        let path = dir.join(name);
        if path.is_file() {
            zip.start_file(format!("{}/{name}", m.name), options).map_err(|e| e.to_string())?;
            zip.write_all(&fs::read(&path)?)?;
        }
    }
    zip.finish().map_err(|e| e.to_string())?;
    let hash = pnxr_hash::hash_local_file(&file, pnxr_vfs::HashAlgorithm::Sha256)?;
    fs::write(
        file.with_extension("zip.sha256"),
        format!("{hash}  {}\n", file.file_name().unwrap().to_string_lossy()),
    )?;
    crate::out!("{}\n{hash}", file.display());
    Ok(ExitCode::SUCCESS)
}
