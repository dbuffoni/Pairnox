//! The complete settings export: one zip file that holds the settings and,
//! when asked, scripts, plugins with their permissions, the state of this
//! computer, and (encrypted with a passphrase) saved logins, AI keys and
//! the certificates.
//!
//! ```text
//! manifest.toml            format = "pairnox-backup", version = 2
//! settings.toml            the v1 settings file (readable)
//! scripts/...              the scripts folder
//! plugins/...              installed plugins
//! plugin-lock.json         what is installed
//! plugin-grants.json       what plugins may do
//! state/...                window size, last folders, connection statistics
//! secrets/logins.toml      \
//! secrets/files/<name>      } only with a passphrase: AES-256 encrypted entries
//! secrets/tls/<name>       /
//! ```
//!
//! Files of version 1 (a TOML settings file) still import.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

use pnxr_config::{AppPaths, Config, ExportBundle, ImportMode};
use pnxr_secrets::SecretStore;
use serde::{Deserialize, Serialize};

const FORMAT: &str = "pairnox-backup";
const VERSION: u32 = 2;
const MANIFEST: &str = "manifest.toml";
const SETTINGS: &str = "settings.toml";
const LOCK: &str = "plugin-lock.json";
const GRANTS: &str = "plugin-grants.json";
const LOGINS: &str = "secrets/logins.toml";
const SECRET_FILES: &str = "secrets/files/";
const SECRET_TLS: &str = "secrets/tls/";
/// Files of the data folder that describe this computer.
const STATE_FILES: [&str; 3] = ["window-size", "last-locations", "connection-stats.json"];

/// What an export holds.
#[derive(Debug, Clone, Default)]
pub struct ExportOptions {
    /// The scripts folder.
    pub scripts: bool,
    /// Installed plugins and what they may do.
    pub plugins: bool,
    /// Window size, last folders and statistics (they only fit this computer).
    pub machine_state: bool,
    /// Saved logins, AI keys and certificates, encrypted with this passphrase.
    pub secrets_passphrase: Option<String>,
}

impl ExportOptions {
    /// Settings, scripts and plugins; no secrets, no state of this computer.
    pub fn standard() -> Self {
        ExportOptions {
            scripts: true,
            plugins: true,
            machine_state: false,
            secrets_passphrase: None,
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct Manifest {
    format: String,
    version: u32,
    #[serde(default)]
    exported_by: String,
    #[serde(default)]
    secrets: bool,
    /// Identifies the computer that made the file (see [`computer_id`]), so
    /// that an import can tell its own files from someone else's.
    #[serde(default)]
    computer: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Logins {
    #[serde(default)]
    login: Vec<LoginEntry>,
}

#[derive(Debug, Serialize, Deserialize)]
struct LoginEntry {
    host: String,
    user: String,
    password: String,
}

/// A read export file. Nothing is changed on this computer until
/// [`Backup::import`].
#[derive(Debug, Clone)]
pub struct Backup {
    bundle: ExportBundle,
    /// Plain parts: name in the zip, content.
    parts: BTreeMap<String, Vec<u8>>,
    /// Decrypted secrets: name in the zip, content.
    secrets: BTreeMap<String, Vec<u8>>,
    /// The file holds secrets (the passphrase was missing when it was read).
    secrets_present: bool,
    version: u32,
    /// The computer that made the file (empty in older files).
    computer: String,
}

/// What an import did, one line each.
#[derive(Debug, Default)]
pub struct Report {
    /// What was applied, and what was skipped and why.
    pub lines: Vec<String>,
}

impl Report {
    /// The lines on one line, for a status bar.
    pub fn one_line(&self) -> String {
        self.lines.join("; ")
    }
}

/// A random name of this installation, kept in the data folder (made on the
/// first export or import). An export file carries it, so that an import
/// knows whether the file came from this computer.
pub fn computer_id(paths: &AppPaths) -> String {
    use std::hash::{BuildHasher, Hasher};
    let file = paths.data_dir.join("computer-id");
    if let Ok(text) = std::fs::read_to_string(&file)
        && !text.trim().is_empty()
    {
        return text.trim().to_owned();
    }
    let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
    hasher.write_u128(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos()),
    );
    hasher.write_u32(std::process::id());
    let id = format!("{:016x}", hasher.finish());
    let _ = std::fs::create_dir_all(&paths.data_dir);
    let _ = std::fs::write(&file, &id);
    id
}

fn safe(name: &str) -> Option<PathBuf> {
    let path = Path::new(name);
    let ok = path.components().all(|c| matches!(c, Component::Normal(_)));
    (ok && !name.is_empty()).then(|| path.to_path_buf())
}

fn walk(dir: &Path, base: &Path, out: &mut Vec<(String, PathBuf)>) {
    let Ok(read) = std::fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = read.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let path = entry.path();
        let Ok(kind) = entry.file_type() else { continue };
        if kind.is_dir() {
            walk(&path, base, out);
        } else if kind.is_file()
            && let Ok(rel) = path.strip_prefix(base)
        {
            let name: Vec<_> = rel.components().map(|c| c.as_os_str().to_string_lossy()).collect();
            out.push((name.join("/"), path));
        }
    }
}

/// The host and user of a connection address (`sftp://me@host:22/x`).
fn host_and_user(uri: &str) -> Option<(String, Option<String>)> {
    let rest = uri.split_once("://")?.1;
    let authority = rest.split('/').next()?;
    let (user, host_port) = match authority.rsplit_once('@') {
        Some((user, host)) => (Some(user.to_owned()), host),
        None => (None, authority),
    };
    let host = host_port.rsplit_once(':').map_or(host_port, |(h, _)| h);
    (!host.is_empty()).then(|| (host.to_owned(), user))
}

/// Writes the export file.
pub fn export(
    paths: &AppPaths,
    config: &Config,
    secrets: &dyn SecretStore,
    options: &ExportOptions,
    file: &Path,
) -> Result<Report, String> {
    let mut report = Report::default();
    let io = |e: std::io::Error| e.to_string();
    let zip_err = |e: zip::result::ZipError| e.to_string();
    let target = file.with_extension("part");
    let out = std::fs::File::create(&target).map_err(io)?;
    let mut zip = zip::ZipWriter::new(std::io::BufWriter::new(out));
    let plain = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    let put = |zip: &mut zip::ZipWriter<_>, name: &str, data: &[u8]| -> Result<(), String> {
        zip.start_file(name, plain).map_err(zip_err)?;
        zip.write_all(data).map_err(io)
    };

    let manifest = Manifest {
        format: FORMAT.into(),
        version: VERSION,
        exported_by: format!("Pairnox {}", env!("CARGO_PKG_VERSION")),
        secrets: options.secrets_passphrase.is_some(),
        computer: computer_id(paths),
    };
    put(
        &mut zip,
        MANIFEST,
        toml::to_string_pretty(&manifest).map_err(|e| e.to_string())?.as_bytes(),
    )?;
    let settings = toml::to_string_pretty(&ExportBundle::new(config)).map_err(|e| e.to_string())?;
    put(&mut zip, SETTINGS, settings.as_bytes())?;
    report.lines.push("settings".into());

    let folder =
        |zip: &mut zip::ZipWriter<_>, dir: PathBuf, prefix: &str| -> Result<usize, String> {
            let mut files = Vec::new();
            walk(&dir, &dir, &mut files);
            for (name, path) in &files {
                let data = std::fs::read(path).map_err(io)?;
                put(zip, &format!("{prefix}{name}"), &data)?;
            }
            Ok(files.len())
        };
    if options.scripts {
        let n = folder(&mut zip, paths.scripts_dir(), "scripts/")?;
        report.lines.push(format!("{n} script file(s)"));
    }
    if options.plugins {
        let n = folder(&mut zip, paths.plugins_dir(), "plugins/")?;
        for (name, path) in [(LOCK, paths.plugin_lock_file()), (GRANTS, paths.plugin_grants_file())]
        {
            if let Ok(data) = std::fs::read(path) {
                put(&mut zip, name, &data)?;
            }
        }
        report.lines.push(format!("{n} plugin file(s) and their permissions"));
    }
    if options.machine_state {
        for name in STATE_FILES {
            if let Ok(data) = std::fs::read(paths.data_dir.join(name)) {
                put(&mut zip, &format!("state/{name}"), &data)?;
            }
        }
        report.lines.push("state of this computer".into());
    }
    if let Some(passphrase) = options.secrets_passphrase.as_deref() {
        if passphrase.is_empty() {
            return Err("the passphrase is empty".into());
        }
        let locked = plain.with_aes_encryption(zip::AesMode::Aes256, passphrase);
        let seal = |zip: &mut zip::ZipWriter<_>, name: &str, data: &[u8]| -> Result<(), String> {
            zip.start_file(name, locked).map_err(zip_err)?;
            zip.write_all(data).map_err(io)
        };
        let mut logins = Logins::default();
        let mut seen = Vec::new();
        for connection in &config.connections {
            let Some((host, user)) = host_and_user(&connection.uri) else { continue };
            if seen.contains(&(host.clone(), user.clone())) {
                continue;
            }
            seen.push((host.clone(), user.clone()));
            if let Some(found) = secrets.lookup(&host, user.as_deref()) {
                logins.login.push(LoginEntry { host, user: found.user, password: found.password });
            }
        }
        seal(
            &mut zip,
            LOGINS,
            toml::to_string_pretty(&logins).map_err(|e| e.to_string())?.as_bytes(),
        )?;
        let mut key_files = vec![pnxr_config::AiProvider::anthropic().key_file(&paths.config_dir)];
        key_files.extend(config.ai.providers.iter().map(|p| p.key_file(&paths.config_dir)));
        key_files.sort();
        key_files.dedup();
        let mut keys = 0;
        for path in key_files {
            if let (Ok(data), Some(name)) = (std::fs::read(&path), path.file_name()) {
                seal(&mut zip, &format!("{SECRET_FILES}{}", name.to_string_lossy()), &data)?;
                keys += 1;
            }
        }
        let mut tls = Vec::new();
        walk(&paths.tls_dir(), &paths.tls_dir(), &mut tls);
        for (name, path) in &tls {
            seal(&mut zip, &format!("{SECRET_TLS}{name}"), &std::fs::read(path).map_err(io)?)?;
        }
        report.lines.push(format!(
            "{} saved login(s), {keys} AI key(s), {} certificate file(s), encrypted",
            logins.login.len(),
            tls.len()
        ));
    }
    zip.finish()
        .map_err(zip_err)?
        .into_inner()
        .map_err(|e| e.to_string())?
        .sync_all()
        .map_err(io)?;
    std::fs::rename(&target, file).map_err(io)?;
    Ok(report)
}

impl Backup {
    /// Reads an export file (a zip, or a settings file of version 1). When
    /// it holds secrets they are read only with `passphrase`; a wrong one is an
    /// error, no passphrase skips them.
    pub fn read(file: &Path, passphrase: Option<&str>) -> Result<Backup, String> {
        let bytes = std::fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
        let origin = file.display().to_string();
        if !bytes.starts_with(b"PK") {
            let text =
                String::from_utf8(bytes).map_err(|_| format!("{origin}: not a settings file"))?;
            let bundle = ExportBundle::parse(&text, &origin).map_err(|e| e.to_string())?;
            return Ok(Backup {
                bundle,
                parts: BTreeMap::new(),
                secrets: BTreeMap::new(),
                secrets_present: false,
                version: 1,
                computer: String::new(),
            });
        }
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes))
            .map_err(|e| format!("{origin}: {e}"))?;
        let names: Vec<String> =
            zip.file_names().filter_map(|n| n.ok().map(|n| n.into_owned())).collect();
        let mut parts = BTreeMap::new();
        let mut secrets = BTreeMap::new();
        let mut manifest = None;
        let mut secrets_present = false;
        for (index, name) in names.iter().enumerate() {
            if name.ends_with('/') {
                continue;
            }
            if name.starts_with("secrets/") {
                secrets_present = true;
                let Some(passphrase) = passphrase else { continue };
                let mut member = match zip.by_index_decrypt(index, passphrase.as_bytes()) {
                    Ok(member) => member,
                    Err(zip::result::ZipError::InvalidPassword) => {
                        return Err("wrong passphrase".into());
                    }
                    Err(e) => return Err(e.to_string()),
                };
                let mut data = Vec::new();
                member.read_to_end(&mut data).map_err(|_| "wrong passphrase".to_owned())?;
                secrets.insert(name.clone(), data);
                continue;
            }
            let mut member = zip.by_index(index).map_err(|e| e.to_string())?;
            let mut data = Vec::new();
            member.read_to_end(&mut data).map_err(|e| format!("{name}: {e}"))?;
            if name == MANIFEST {
                manifest = Some(data);
            } else {
                parts.insert(name.clone(), data);
            }
        }
        let wrong = || format!("{origin}: this is not a Pairnox settings file");
        let manifest: Manifest =
            toml::from_str(std::str::from_utf8(&manifest.ok_or_else(wrong)?).map_err(|_| wrong())?)
                .map_err(|_| wrong())?;
        if manifest.format != FORMAT {
            return Err(wrong());
        }
        if manifest.version > VERSION {
            return Err(format!("{origin}: made by a newer Pairnox ({})", manifest.exported_by));
        }
        let settings = parts.remove(SETTINGS).ok_or_else(wrong)?;
        let text = String::from_utf8(settings).map_err(|_| wrong())?;
        let bundle = ExportBundle::parse(&text, &origin).map_err(|e| e.to_string())?;
        Ok(Backup {
            bundle,
            parts,
            secrets,
            secrets_present,
            version: manifest.version,
            computer: manifest.computer,
        })
    }

    /// Whether the file holds secrets (saved logins, keys, certificates).
    pub fn has_secrets(&self) -> bool {
        self.secrets_present
    }

    /// Whether the secrets were read (the right passphrase was given).
    pub fn secrets_unlocked(&self) -> bool {
        !self.secrets.is_empty()
    }

    /// The settings as they would be after the import.
    pub fn settings(&self) -> &Config {
        &self.bundle.settings
    }

    /// The permissions of plugins that the file would install, as one line,
    /// when the file was NOT made on this computer (or does not say). Such
    /// permissions must be confirmed by the user before they are applied;
    /// see [`Backup::without_grants`].
    pub fn foreign_grants(&self, paths: &AppPaths) -> Option<String> {
        let data = self.parts.get(GRANTS)?;
        let mine = paths.data_dir.join("computer-id");
        let same = !self.computer.is_empty()
            && std::fs::read_to_string(mine).is_ok_and(|id| id.trim() == self.computer);
        (!same).then(|| grants_summary(data))
    }

    /// The same file without the permissions of plugins: the plugins are
    /// installed and ask for their permissions at their first use.
    pub fn without_grants(mut self) -> Backup {
        self.parts.remove(GRANTS);
        self
    }

    /// What the file holds, one line each.
    pub fn contents(&self) -> Vec<String> {
        let count = |prefix: &str| self.parts.keys().filter(|k| k.starts_with(prefix)).count();
        let mut lines = vec![format!("settings (file version {})", self.version)];
        if count("scripts/") > 0 {
            lines.push(format!("{} script file(s)", count("scripts/")));
        }
        if count("plugins/") > 0 {
            lines.push(format!("{} plugin file(s)", count("plugins/")));
        }
        if self.parts.contains_key(GRANTS) {
            lines.push("plugin permissions".into());
        }
        if count("state/") > 0 {
            lines.push("state of the computer it came from".into());
        }
        if self.secrets_present {
            lines.push("saved logins and keys (need the passphrase)".into());
        }
        lines
    }

    /// Applies everything to this computer. Nothing is written when the
    /// content is not valid; `current` is the settings before the import and
    /// the new ones are returned (the caller saves them).
    pub fn import(
        self,
        paths: &AppPaths,
        secrets: &dyn SecretStore,
        current: &Config,
        mode: ImportMode,
    ) -> Result<(Config, Report), String> {
        // Check every path first: a bad entry stops the import before it starts.
        for name in self.parts.keys().chain(self.secrets.keys()) {
            if safe(name).is_none() {
                return Err(format!("the file holds an unsafe name: {name}"));
            }
        }
        let mut report = Report::default();
        let logins: Logins = match self.secrets.get(LOGINS) {
            Some(data) => toml::from_str(&String::from_utf8_lossy(data))
                .map_err(|_| "the saved logins in the file are damaged".to_owned())?,
            None => Logins::default(),
        };
        let io = |e: std::io::Error| e.to_string();
        let settings = self.bundle.apply(current, mode);
        report.lines.push("settings".into());

        let replace = mode == ImportMode::Replace;
        let folder =
            |prefix: &str, dir: PathBuf, report: &mut Report, what: &str| -> Result<(), String> {
                let members: Vec<_> =
                    self.parts.iter().filter(|(n, _)| n.starts_with(prefix)).collect();
                if members.is_empty() {
                    return Ok(());
                }
                let write = |root: &Path| -> Result<(), String> {
                    for (name, data) in &members {
                        let target = root.join(&name[prefix.len()..]);
                        if let Some(parent) = target.parent() {
                            std::fs::create_dir_all(parent).map_err(io)?;
                        }
                        std::fs::write(&target, data).map_err(io)?;
                    }
                    Ok(())
                };
                if replace {
                    replace_folder(&dir, write)?;
                } else {
                    write(&dir)?;
                }
                report.lines.push(format!("{} {what} file(s)", members.len()));
                Ok(())
            };
        folder("scripts/", paths.scripts_dir(), &mut report, "script")?;
        folder("plugins/", paths.plugins_dir(), &mut report, "plugin")?;
        for (name, file) in [(LOCK, paths.plugin_lock_file()), (GRANTS, paths.plugin_grants_file())]
        {
            if let Some(data) = self.parts.get(name) {
                write_json(&file, data, replace)?;
                if name == GRANTS {
                    report.lines.push(grants_summary(data));
                }
            }
        }
        for name in STATE_FILES {
            if let Some(data) = self.parts.get(&format!("state/{name}")) {
                std::fs::create_dir_all(&paths.data_dir).map_err(io)?;
                std::fs::write(paths.data_dir.join(name), data).map_err(io)?;
            }
        }
        if self.secrets_present && self.secrets.is_empty() {
            report.lines.push("saved logins and keys skipped (no passphrase)".into());
        }
        if !self.secrets.is_empty() {
            let mut keys = 0;
            for (name, data) in &self.secrets {
                let target = if let Some(file) = name.strip_prefix(SECRET_FILES) {
                    paths.config_dir.join(file)
                } else if let Some(file) = name.strip_prefix(SECRET_TLS) {
                    paths.tls_dir().join(file)
                } else {
                    continue;
                };
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent).map_err(io)?;
                }
                write_private(&target, data).map_err(io)?;
                keys += 1;
            }
            report.lines.push(format!("{keys} key and certificate file(s)"));
            if secrets.available() {
                let mut stored = 0;
                for login in &logins.login {
                    if secrets.store(&login.host, &login.user, &login.password).is_ok() {
                        stored += 1;
                    }
                }
                report.lines.push(format!("{stored} saved login(s)"));
            } else if !logins.login.is_empty() {
                report.lines.push(format!(
                    "saved logins skipped: {} is not available here",
                    secrets.name()
                ));
            }
        }
        Ok((settings, report))
    }
}

/// Replaces the folder `dir` by what `write` puts in a new folder next to
/// it. The old folder is only moved aside once the new one is complete, and
/// comes back when anything fails, so a full disk or a permission error
/// never leaves a half-restored or empty folder.
fn replace_folder(
    dir: &Path,
    write: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<(), String> {
    let io = |e: std::io::Error| e.to_string();
    let name = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let (new, old) = (
        dir.with_file_name(format!("{name}.import-new")),
        dir.with_file_name(format!("{name}.import-old")),
    );
    let _ = std::fs::remove_dir_all(&new);
    let _ = std::fs::remove_dir_all(&old);
    if let Some(parent) = dir.parent() {
        std::fs::create_dir_all(parent).map_err(io)?;
    }
    std::fs::create_dir(&new).map_err(io)?;
    if let Err(e) = write(&new) {
        let _ = std::fs::remove_dir_all(&new);
        return Err(e);
    }
    let existed = dir.exists();
    if existed && let Err(e) = std::fs::rename(dir, &old) {
        let _ = std::fs::remove_dir_all(&new);
        return Err(e.to_string());
    }
    if let Err(e) = std::fs::rename(&new, dir) {
        if existed {
            let _ = std::fs::rename(&old, dir);
        }
        let _ = std::fs::remove_dir_all(&new);
        return Err(e.to_string());
    }
    let _ = std::fs::remove_dir_all(&old);
    Ok(())
}

/// Writes a file that only its owner may read.
fn write_private(path: &Path, data: &[u8]) -> std::io::Result<()> {
    std::fs::write(path, data)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}

/// Writes a JSON file; when merging, objects are combined (imported keys win).
fn write_json(file: &Path, data: &[u8], replace: bool) -> Result<(), String> {
    let io = |e: std::io::Error| e.to_string();
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent).map_err(io)?;
    }
    if !replace
        && let Ok(old) = std::fs::read(file)
        && let (Ok(serde_json::Value::Object(mut mine)), Ok(serde_json::Value::Object(theirs))) =
            (serde_json::from_slice(&old), serde_json::from_slice(data))
    {
        mine.extend(theirs);
        let text = serde_json::to_string_pretty(&serde_json::Value::Object(mine))
            .map_err(|e| e.to_string())?;
        return std::fs::write(file, text).map_err(io);
    }
    std::fs::write(file, data).map_err(io)
}

/// One line about the permissions that came with the plugins.
fn grants_summary(data: &[u8]) -> String {
    let count = serde_json::from_slice::<serde_json::Value>(data)
        .ok()
        .and_then(|v| v.as_object().map(|o| o.len()))
        .unwrap_or(0);
    format!("permissions of {count} plugin(s) (check them in Plugins)")
}

#[cfg(test)]
mod tests {
    use super::*;
    use pnxr_secrets::MemorySecrets;

    fn profile(dir: &Path) -> (AppPaths, Config) {
        let paths = AppPaths::in_dir(dir);
        std::fs::create_dir_all(paths.scripts_dir().join("sub")).unwrap();
        std::fs::write(paths.scripts_dir().join("hello.rhai"), "log(\"hi\");").unwrap();
        std::fs::write(paths.scripts_dir().join("sub/two.rhai"), "log(\"2\");").unwrap();
        std::fs::create_dir_all(paths.plugins_dir().join("p1")).unwrap();
        std::fs::write(paths.plugins_dir().join("p1/plugin.wasm"), b"\0asm").unwrap();
        std::fs::write(paths.plugin_lock_file(), r#"{"p1":{"version":"1"}}"#).unwrap();
        std::fs::create_dir_all(&paths.config_dir).unwrap();
        std::fs::write(paths.plugin_grants_file(), r#"{"p1":["read"]}"#).unwrap();
        std::fs::write(paths.config_dir.join("anthropic-api-key"), "sk-secret-key").unwrap();
        std::fs::create_dir_all(paths.tls_dir()).unwrap();
        std::fs::write(paths.tls_dir().join("ca.pem"), "PEM-DATA").unwrap();
        std::fs::create_dir_all(&paths.data_dir).unwrap();
        std::fs::write(paths.data_dir.join("window-size"), "800 600").unwrap();
        let mut config = Config::default();
        config.panels.show_hidden = true;
        config.connections.push(pnxr_config::Connection {
            name: "nas".into(),
            uri: "sftp://anna@nas.example:22/srv".into(),
            identity_file: None,
            options: Default::default(),
        });
        (paths, config)
    }

    fn all() -> ExportOptions {
        ExportOptions {
            scripts: true,
            plugins: true,
            machine_state: true,
            secrets_passphrase: Some("correct horse".into()),
        }
    }

    #[test]
    fn everything_comes_back_on_a_clean_profile() {
        let from = tempfile::tempdir().unwrap();
        let (paths, config) = profile(from.path());
        let store = MemorySecrets::new();
        store.store("nas.example", "anna", "pw-of-anna").unwrap();
        let file = from.path().join("all.zip");
        export(&paths, &config, &store, &all(), &file).unwrap();

        let to = tempfile::tempdir().unwrap();
        let clean = AppPaths::in_dir(to.path());
        let fresh = MemorySecrets::new();
        let backup = Backup::read(&file, Some("correct horse")).unwrap();
        assert!(backup.has_secrets() && backup.secrets_unlocked());
        let (settings, report) =
            backup.import(&clean, &fresh, &Config::default(), ImportMode::Replace).unwrap();
        assert_eq!(settings, config);
        assert!(report.lines.iter().any(|l| l.contains("1 saved login")), "{report:?}");
        assert_eq!(
            std::fs::read_to_string(clean.scripts_dir().join("sub/two.rhai")).unwrap(),
            "log(\"2\");"
        );
        assert_eq!(std::fs::read(clean.plugins_dir().join("p1/plugin.wasm")).unwrap(), b"\0asm");
        assert_eq!(
            std::fs::read_to_string(clean.plugin_lock_file()).unwrap(),
            r#"{"p1":{"version":"1"}}"#
        );
        assert_eq!(
            std::fs::read_to_string(clean.plugin_grants_file()).unwrap(),
            r#"{"p1":["read"]}"#
        );
        assert_eq!(
            std::fs::read_to_string(clean.config_dir.join("anthropic-api-key")).unwrap(),
            "sk-secret-key"
        );
        assert_eq!(std::fs::read_to_string(clean.tls_dir().join("ca.pem")).unwrap(), "PEM-DATA");
        assert_eq!(std::fs::read_to_string(clean.data_dir.join("window-size")).unwrap(), "800 600");
        assert_eq!(fresh.lookup("nas.example", Some("anna")).unwrap().password, "pw-of-anna");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(clean.config_dir.join("anthropic-api-key"))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
    }

    #[test]
    fn the_standard_export_holds_no_secret() {
        let from = tempfile::tempdir().unwrap();
        let (paths, config) = profile(from.path());
        let store = MemorySecrets::new();
        store.store("nas.example", "anna", "pw-of-anna").unwrap();
        let file = from.path().join("plain.zip");
        export(&paths, &config, &store, &ExportOptions::standard(), &file).unwrap();
        let bytes = std::fs::read(&file).unwrap();
        let text = String::from_utf8_lossy(&bytes);
        for secret in ["pw-of-anna", "sk-secret-key", "PEM-DATA"] {
            assert!(!text.contains(secret), "{secret} is in the file");
        }
        let backup = Backup::read(&file, None).unwrap();
        assert!(!backup.has_secrets());
        // State of the computer is off by default.
        assert!(!backup.contents().iter().any(|l| l.contains("state")));
    }

    #[test]
    fn encrypted_secrets_are_not_readable_in_the_file() {
        let from = tempfile::tempdir().unwrap();
        let (paths, config) = profile(from.path());
        let store = MemorySecrets::new();
        store.store("nas.example", "anna", "pw-of-anna").unwrap();
        let file = from.path().join("all.zip");
        export(&paths, &config, &store, &all(), &file).unwrap();
        let bytes = std::fs::read(&file).unwrap();
        let text = String::from_utf8_lossy(&bytes);
        assert!(!text.contains("pw-of-anna") && !text.contains("sk-secret-key"));
    }

    #[test]
    fn a_wrong_passphrase_fails_and_changes_nothing() {
        let from = tempfile::tempdir().unwrap();
        let (paths, config) = profile(from.path());
        let file = from.path().join("all.zip");
        export(&paths, &config, &MemorySecrets::new(), &all(), &file).unwrap();
        let err = Backup::read(&file, Some("wrong")).unwrap_err();
        assert!(err.contains("passphrase"), "{err}");
        // Without a passphrase everything but the secrets imports.
        let to = tempfile::tempdir().unwrap();
        let clean = AppPaths::in_dir(to.path());
        let backup = Backup::read(&file, None).unwrap();
        assert!(backup.has_secrets() && !backup.secrets_unlocked());
        let fresh = MemorySecrets::new();
        let (_, report) =
            backup.import(&clean, &fresh, &Config::default(), ImportMode::Replace).unwrap();
        assert!(report.lines.iter().any(|l| l.contains("skipped (no passphrase)")));
        assert!(!clean.config_dir.join("anthropic-api-key").exists());
        assert!(fresh.lookup("nas.example", None).is_none());
    }

    #[test]
    fn merge_keeps_what_is_here() {
        let from = tempfile::tempdir().unwrap();
        let (paths, config) = profile(from.path());
        let file = from.path().join("s.zip");
        export(&paths, &config, &MemorySecrets::new(), &ExportOptions::standard(), &file).unwrap();
        let to = tempfile::tempdir().unwrap();
        let mine = AppPaths::in_dir(to.path());
        std::fs::create_dir_all(mine.scripts_dir()).unwrap();
        std::fs::write(mine.scripts_dir().join("mine.rhai"), "x").unwrap();
        std::fs::write(
            mine.plugin_grants_file()
                .parent()
                .map(|p| {
                    std::fs::create_dir_all(p).unwrap();
                    mine.plugin_grants_file()
                })
                .unwrap(),
            r#"{"other":["write"]}"#,
        )
        .unwrap();
        let backup = Backup::read(&file, None).unwrap();
        backup.import(&mine, &MemorySecrets::new(), &Config::default(), ImportMode::Merge).unwrap();
        assert!(mine.scripts_dir().join("mine.rhai").exists());
        assert!(mine.scripts_dir().join("hello.rhai").exists());
        let grants = std::fs::read_to_string(mine.plugin_grants_file()).unwrap();
        assert!(grants.contains("other") && grants.contains("p1"), "{grants}");
        // Replace removes what the file does not hold.
        let backup = Backup::read(&file, None).unwrap();
        backup
            .import(&mine, &MemorySecrets::new(), &Config::default(), ImportMode::Replace)
            .unwrap();
        assert!(!mine.scripts_dir().join("mine.rhai").exists());
    }

    #[test]
    fn a_settings_file_of_version_1_still_imports() {
        let dir = tempfile::tempdir().unwrap();
        let mut config = Config::default();
        config.panels.show_hidden = true;
        let file = dir.path().join("old.toml");
        ExportBundle::new(&config).write(&file).unwrap();
        let backup = Backup::read(&file, None).unwrap();
        let paths = AppPaths::in_dir(dir.path());
        let (settings, _) = backup
            .import(&paths, &MemorySecrets::new(), &Config::default(), ImportMode::Replace)
            .unwrap();
        assert_eq!(settings, config);
        assert!(Backup::read(&dir.path().join("missing"), None).is_err());
    }

    #[test]
    fn a_file_with_a_path_outside_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("bad.zip");
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&file).unwrap());
        let o = zip::write::SimpleFileOptions::default();
        zip.start_file(MANIFEST, o).unwrap();
        zip.write_all(b"format = \"pairnox-backup\"\nversion = 2\n").unwrap();
        zip.start_file(SETTINGS, o).unwrap();
        zip.write_all(toml::to_string(&ExportBundle::new(&Config::default())).unwrap().as_bytes())
            .unwrap();
        zip.start_file("scripts/../../evil", o).unwrap();
        zip.write_all(b"x").unwrap();
        zip.finish().unwrap();
        let backup = Backup::read(&file, None).unwrap();
        let paths = AppPaths::in_dir(dir.path().join("p"));
        let err = backup
            .import(&paths, &MemorySecrets::new(), &Config::default(), ImportMode::Replace)
            .unwrap_err();
        assert!(err.contains("unsafe"), "{err}");
        assert!(!dir.path().join("p").exists());
    }

    #[test]
    fn a_failing_replace_keeps_the_old_folder() {
        let dir = tempfile::tempdir().unwrap();
        let scripts = dir.path().join("scripts");
        std::fs::create_dir_all(&scripts).unwrap();
        std::fs::write(scripts.join("keep.rhai"), "old").unwrap();
        let result = replace_folder(&scripts, |new| {
            std::fs::write(new.join("half.rhai"), "new").unwrap();
            Err("disk full".into())
        });
        assert_eq!(result.unwrap_err(), "disk full");
        assert_eq!(std::fs::read_to_string(scripts.join("keep.rhai")).unwrap(), "old");
        assert!(!scripts.join("half.rhai").exists());
        let names: Vec<_> = std::fs::read_dir(dir.path()).unwrap().flatten().collect();
        assert_eq!(names.len(), 1, "no leftover staging folder");
        // A good write swaps the folders.
        replace_folder(&scripts, |new| {
            std::fs::write(new.join("a.rhai"), "new").map_err(|e| e.to_string())
        })
        .unwrap();
        assert!(!scripts.join("keep.rhai").exists());
        assert_eq!(std::fs::read_to_string(scripts.join("a.rhai")).unwrap(), "new");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn grants_from_another_computer_are_not_applied_without_asking() {
        let from = tempfile::tempdir().unwrap();
        let (paths, config) = profile(from.path());
        let file = from.path().join("s.zip");
        export(&paths, &config, &MemorySecrets::new(), &ExportOptions::standard(), &file).unwrap();

        // Another computer: the question is needed, and a "no" imports the
        // plugins without their permissions.
        let to = tempfile::tempdir().unwrap();
        let other = AppPaths::in_dir(to.path());
        let backup = Backup::read(&file, None).unwrap();
        assert!(backup.foreign_grants(&other).unwrap().contains("1 plugin"));
        backup
            .without_grants()
            .import(&other, &MemorySecrets::new(), &Config::default(), ImportMode::Replace)
            .unwrap();
        assert!(other.plugins_dir().join("p1/plugin.wasm").exists());
        assert!(!other.plugin_grants_file().exists());

        // The computer that made the file imports it silently.
        let again = Backup::read(&file, None).unwrap();
        assert!(again.foreign_grants(&paths).is_none());
    }
}
