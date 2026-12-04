//! `pnxr plugin new`, `build` and `pack`: making a plugin (ADR 0068, 0072).
//!
//! A plugin is a Rhai script (`main.rhai`) or a Rust crate compiled to WASM
//! (`plugin.wasm`, written against `pnxr-sdk`). `build` is the one place that
//! checks a plugin against the API spec: it is what CI runs for every plugin
//! of the repository, so a plugin that builds here installs and runs there.
//!
//! A Rust plugin lives in a Cargo workspace (the `pairnox-plugins` repository
//! has one member per plugin): Cargo writes its output to the workspace's
//! `target/`, and `build` stages what a release holds in `dist/NAME/`
//! (`plugin.wasm`, and `plugin.json` with the module's sha256 and the version
//! of `Cargo.toml`, the only place a version is written). The source folder is
//! never changed. `pack` adds the zip, its sha256 and `release.json`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use serde_json::{Value, json};

use super::CmdResult;

/// The Rust target of compiled plugins.
const TARGET: &str = "wasm32-unknown-unknown";

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// The root of the Cargo workspace that `dir` belongs to, when it is one with
/// more than the plugin itself: the nearest parent `Cargo.toml` that has a
/// `[workspace]`. A plugin with its own `[workspace]` table is standalone.
fn workspace_root(dir: &Path) -> Option<PathBuf> {
    let own = read_toml(&dir.join("Cargo.toml"))?;
    if own.contains_key("workspace") {
        return None;
    }
    let dir = fs::canonicalize(dir).ok()?;
    dir.ancestors().skip(1).find_map(|parent| {
        let manifest = read_toml(&parent.join("Cargo.toml"))?;
        manifest.contains_key("workspace").then(|| parent.to_path_buf())
    })
}

fn read_toml(path: &Path) -> Option<toml::Table> {
    fs::read_to_string(path).ok()?.parse().ok()
}

/// `pnxr plugin new NAME [--rust]`.
pub fn new(name: &str, rust: bool, dir: Option<String>) -> CmdResult {
    if !valid_name(name) {
        return Err(format!("{name:?}: use lowercase letters, digits and dashes").into());
    }
    // Inside a plugin workspace the plugin is a member: `plugins/NAME`.
    let cwd = std::env::current_dir()?;
    let workspace = rust
        .then(|| {
            cwd.ancestors().find(|p| {
                read_toml(&p.join("Cargo.toml")).is_some_and(|t| {
                    t.get("workspace")
                        .and_then(|w| w.get("members"))
                        .and_then(|m| m.as_array())
                        .is_some_and(|m| m.iter().any(|v| v.as_str() == Some("plugins/*")))
                })
            })
        })
        .flatten()
        .map(Path::to_path_buf);
    let dir = match (&dir, &workspace) {
        (Some(dir), _) => PathBuf::from(dir),
        (None, Some(root)) => root.join("plugins").join(name),
        (None, None) => PathBuf::from(name),
    };
    if dir.exists() {
        return Err(format!("{} already exists", dir.display()).into());
    }
    fs::create_dir_all(&dir)?;
    let manifest = |main: &str| {
        format!(
            "{{\n  \"name\": \"{name}\",\n  \"version\": \"0.1.0\",\n  \"api\": 2,\n  \
             \"description\": \"What {name} does, in one line\",\n  \"main\": \"{main}\",\n  \
             \"commands\": [\n    {{ \"id\": \"run\", \"title\": \"Run {name}\", \"short\": \"Run\", \"category\": \"Tools\" }}\n  ],\n  \
             \"permissions\": {{ \"read\": [\"$PANEL\"] }}\n}}\n"
        )
    };
    if rust {
        let member = workspace.is_some();
        fs::write(dir.join("plugin.json"), manifest("plugin.wasm"))?;
        let sdk = if member {
            "pnxr-sdk.workspace = true".to_owned()
        } else {
            format!("pnxr-sdk = \"{}\"", pnxr_script::API_VERSION)
        };
        let standalone = if member {
            String::new()
        } else {
            format!(
                "# Not part of any workspace: `pnxr plugin build` compiles it to {TARGET}.\n[workspace]\n\n"
            )
        };
        let release = if member {
            String::new()
        } else {
            "\n[profile.release]\nopt-level = \"s\"\nlto = true\ncodegen-units = 1\npanic = \"abort\"\nstrip = true\n"
                .to_owned()
        };
        fs::write(
            dir.join("Cargo.toml"),
            format!(
                "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\npublish = false\n\n\
                 {standalone}[lib]\ncrate-type = [\"cdylib\", \"rlib\"]\n\n[dependencies]\n{sdk}\n{release}"
            ),
        )?;
        fs::create_dir_all(dir.join("src"))?;
        fs::write(
            dir.join("src/lib.rs"),
            "use pnxr_sdk::{Request, Result, fs, print};\n\npnxr_sdk::entry!(run);\n\n\
             fn run(request: Request) -> Result<()> {\n    let panel = request.context().panel.unwrap_or_default();\n    \
             for entry in fs::list(&panel)? {\n        print(&entry.name);\n    }\n    Ok(())\n}\n",
        )?;
        // One case per command: `pnxr plugin build` and CI refuse a plugin without.
        fs::create_dir_all(dir.join("tests"))?;
        fs::write(
            dir.join("tests/cases.json"),
            "{\n  \"commands\": [\n    { \"command\": \"run\" }\n  ],\n  \"functions\": []\n}\n",
        )?;
        if !member {
            fs::write(dir.join(".gitignore"), "/target\n/dist\n")?;
        }
        crate::out!(
            "created {}: edit src/lib.rs, then `pnxr plugin build` (needs `rustup target add {TARGET}`) and `pnxr test dist/{name}`",
            dir.display()
        );
    } else {
        fs::write(dir.join("plugin.json"), manifest("main.rhai"))?;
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

/// What `build` made: the plugin, and where its release files are.
struct Built {
    plugin: pnxr_script::plugin::Plugin,
    /// The folder with the files a release holds.
    staged: PathBuf,
    /// Where `pack` writes by default.
    default_out: PathBuf,
}

/// The version a `Cargo.toml` gives the package (`version.workspace = true`
/// is looked up in the workspace root).
fn cargo_version(package: &toml::Table, root: Option<&Path>) -> Result<String, String> {
    match package.get("version") {
        Some(toml::Value::String(v)) => Ok(v.clone()),
        Some(toml::Value::Table(t))
            if t.get("workspace").and_then(|w| w.as_bool()) == Some(true) =>
        {
            let root = root.ok_or("version.workspace = true outside a workspace")?;
            read_toml(&root.join("Cargo.toml"))
                .and_then(|m| {
                    m.get("workspace")?.get("package")?.get("version")?.as_str().map(str::to_owned)
                })
                .ok_or_else(|| "no [workspace.package] version in the workspace".to_owned())
        }
        _ => Err("Cargo.toml has no package version".to_owned()),
    }
}

/// Compiles the Rust plugin in `dir`; returns the module and the package's
/// version.
fn compile(dir: &Path, root: Option<&Path>, locked: bool) -> Result<(PathBuf, String), String> {
    let cargo = dir.join("Cargo.toml");
    let value = read_toml(&cargo).ok_or_else(|| format!("{}: cannot read it", cargo.display()))?;
    let package = value
        .get("package")
        .and_then(|p| p.as_table())
        .ok_or_else(|| format!("{}: no [package]", cargo.display()))?;
    let name = package
        .get("name")
        .and_then(|n| n.as_str())
        .ok_or_else(|| format!("{}: no [package] name", cargo.display()))?;
    let version = cargo_version(package, root).map_err(|e| format!("{}: {e}", cargo.display()))?;
    let library = value
        .get("lib")
        .and_then(|l| l.get("name"))
        .and_then(|n| n.as_str())
        .unwrap_or(name)
        .replace('-', "_");
    let mut command = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    command.args(["build", "--release", "--target", TARGET, "--manifest-path"]).arg(&cargo);
    if locked {
        command.arg("--locked");
    }
    // A member of a workspace builds into the workspace's `target/` (Cargo's
    // own choice); a plugin on its own gets one next to it.
    let target_dir = match root {
        Some(root) => root.join("target"),
        None => {
            let own = dir.join("target");
            command.arg("--target-dir").arg(&own);
            own
        }
    };
    let status = command.status().map_err(|e| format!("cannot run cargo: {e}"))?;
    if !status.success() {
        return Err(format!(
            "cargo failed (is the target installed? `rustup target add {TARGET}`)"
        ));
    }
    let built = target_dir.join(TARGET).join("release").join(format!("{library}.wasm"));
    if !built.is_file() {
        return Err(format!("{}: not built (the crate must be a cdylib)", built.display()));
    }
    Ok((built, version))
}

/// Writes `plugin.json` of the release folder: the source manifest with the
/// module's sha256 and, for a Rust plugin, the version of `Cargo.toml`.
fn write_manifest(
    source: &Path,
    target: &Path,
    hash: Option<&str>,
    version: Option<&str>,
) -> Result<(), String> {
    let text = fs::read_to_string(source).map_err(|e| format!("{}: {e}", source.display()))?;
    let mut value: Value =
        serde_json::from_str(&text).map_err(|e| format!("{}: {e}", source.display()))?;
    let object = value.as_object_mut().ok_or("plugin.json is not an object")?;
    if let Some(version) = version {
        object.insert("version".into(), json!(version));
    }
    if let Some(hash) = hash {
        object.insert("sha256".into(), json!(hash));
    }
    let mut out = serde_json::to_string_pretty(&value).map_err(|e| e.to_string())?;
    out.push('\n');
    fs::write(target, out).map_err(|e| format!("{}: {e}", target.display()))
}

/// Builds the plugin in `dir`, stages its release files and checks it.
fn build_in(dir: &Path, locked: bool) -> Result<Built, String> {
    let manifest = dir.join("plugin.json");
    let manifest_text =
        fs::read_to_string(&manifest).map_err(|e| format!("{}: {e}", manifest.display()))?;
    let wasm = manifest_text.contains("\"main\": \"plugin.wasm\"")
        || manifest_text.contains("\"main\":\"plugin.wasm\"");
    let (staged, default_out) = if wasm && dir.join("Cargo.toml").is_file() {
        let root = workspace_root(dir);
        let (built, version) = compile(dir, root.as_deref(), locked)?;
        let name = serde_json::from_str::<Value>(&manifest_text)
            .ok()
            .and_then(|v| v.get("name").and_then(|n| n.as_str()).map(str::to_owned))
            .ok_or("plugin.json has no \"name\"")?;
        let base = root.clone().unwrap_or_else(|| dir.to_path_buf());
        let staged = base.join("dist").join(&name);
        let _ = fs::remove_dir_all(&staged);
        fs::create_dir_all(&staged).map_err(|e| format!("{}: {e}", staged.display()))?;
        fs::copy(&built, staged.join("plugin.wasm")).map_err(|e| e.to_string())?;
        let hash = pnxr_hash::hash_local_file(
            &staged.join("plugin.wasm"),
            pnxr_vfs::HashAlgorithm::Sha256,
        )
        .map_err(|e| e.to_string())?;
        write_manifest(&manifest, &staged.join("plugin.json"), Some(&hash), Some(&version))?;
        // The test cases travel with the staged plugin, so `pnxr test dist/NAME`
        // finds them (they are not part of the zip).
        if dir.join("tests").is_dir() {
            copy_dir(&dir.join("tests"), &staged.join("tests")).map_err(|e| e.to_string())?;
        }
        for extra in ["README.md", "LICENSE"] {
            let from = [Some(dir), root.as_deref()]
                .into_iter()
                .flatten()
                .map(|d| d.join(extra))
                .find(|p| p.is_file());
            if let Some(from) = from {
                fs::copy(from, staged.join(extra)).map_err(|e| e.to_string())?;
            }
        }
        (staged.clone(), staged)
    } else if wasm {
        // A folder with a built module (a staged `dist/NAME`): the hash is
        // written into its plugin.json, which is the folder's own.
        if !dir.join("plugin.wasm").is_file() {
            return Err("plugin.wasm is missing and there is no Cargo.toml to build it from".into());
        }
        let hash =
            pnxr_hash::hash_local_file(&dir.join("plugin.wasm"), pnxr_vfs::HashAlgorithm::Sha256)
                .map_err(|e| e.to_string())?;
        write_manifest(&manifest, &manifest, Some(&hash), None)?;
        (dir.to_path_buf(), dir.join("dist"))
    } else {
        (dir.to_path_buf(), dir.join("dist"))
    };
    let plugin = pnxr_script::plugin::Plugin::load(&staged).map_err(|e| e.to_string())?;
    let problems = plugin.check_api().map_err(|e| e.to_string())?;
    if !problems.is_empty() {
        return Err(problems.join("\n"));
    }
    Ok(Built { plugin, staged, default_out })
}

/// `pnxr plugin build [DIR]`.
pub fn build(dir: Option<&str>, locked: bool) -> CmdResult {
    let dir = PathBuf::from(dir.unwrap_or("."));
    let built = build_in(&dir, locked)?;
    let m = &built.plugin.manifest;
    crate::out!("{} {} (API {}): the API check passes", m.name, m.version, m.api.unwrap_or(2));
    if let Some(hash) = &m.sha256 {
        crate::out!("{}  {}", hash, m.main);
    }
    if built.staged != dir {
        crate::out!("staged in {}", built.staged.display());
    }
    Ok(ExitCode::SUCCESS)
}

/// The commit of the repository `dir` is in, when it is in one.
fn git_commit(dir: &Path) -> Option<String> {
    let out = Command::new("git").args(["rev-parse", "HEAD"]).current_dir(dir).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

/// The version of the Rust compiler, when there is one.
fn rustc_version() -> Option<String> {
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    let out = Command::new(rustc).arg("--version").output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

/// `pnxr plugin pack [DIR]`.
pub fn pack(dir: Option<&str>, out: Option<String>, locked: bool) -> CmdResult {
    use std::io::Write;

    let dir = PathBuf::from(dir.unwrap_or("."));
    let built = build_in(&dir, locked)?;
    let plugin = &built.plugin;
    let m = &plugin.manifest;
    let out = out.map(PathBuf::from).unwrap_or_else(|| built.default_out.clone());
    fs::create_dir_all(&out)?;
    let file = out.join(format!("{}-{}.zip", m.name, m.version));
    let mut zip = zip::ZipWriter::new(fs::File::create(&file)?);
    let options = zip::write::SimpleFileOptions::default();
    for name in ["plugin.json", m.main.as_str(), "README.md", "LICENSE"] {
        let path = built.staged.join(name);
        if path.is_file() {
            zip.start_file(format!("{}/{name}", m.name), options).map_err(|e| e.to_string())?;
            zip.write_all(&fs::read(&path)?)?;
        }
    }
    zip.finish().map_err(|e| e.to_string())?;
    let hash = pnxr_hash::hash_local_file(&file, pnxr_vfs::HashAlgorithm::Sha256)?;
    let file_name = file.file_name().unwrap().to_string_lossy().into_owned();
    fs::write(file.with_extension("zip.sha256"), format!("{hash}  {file_name}\n"))?;
    // Everything CI needs to write the catalogue entry of this release.
    let release = json!({
        "name": m.name,
        "version": m.version,
        "api": m.api.unwrap_or(pnxr_script::API_VERSION),
        "min_pnxr": m.min_pnxr,
        "file": file_name,
        "sha256": hash,
        "commit": git_commit(&dir),
        "rust": rustc_version(),
        "pnxr": pnxr_script::plugin::PNXR_VERSION,
        "ops": plugin.used_operations(),
        "provides": m.apis.iter().map(|a| a.name.clone()).collect::<Vec<_>>(),
        "requires": m.permissions.apis,
    });
    fs::write(out.join("release.json"), serde_json::to_string_pretty(&release)? + "\n")?;
    crate::out!("{}\n{hash}", file.display());
    Ok(ExitCode::SUCCESS)
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}
