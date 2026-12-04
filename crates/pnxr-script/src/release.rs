//! Installing a plugin from a release zip (ADR 0072): the zip is downloaded
//! over https (or read from a file), its sha256 is checked against the one the
//! catalogue promises, and it is unpacked with care into a temporary folder
//! of the plugins folder, checked as a plugin, and moved into place in one
//! step. Nothing of the zip is trusted: names are checked, sizes are limited,
//! links are refused, and the module's own sha256 (in `plugin.json`) is
//! checked after the unpacking.

use std::fs;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

use crate::plugin::{self, Plugin, PluginError};

/// The biggest zip that is downloaded.
pub const MAX_ZIP_BYTES: u64 = 64 * 1024 * 1024;

/// The biggest file inside a zip.
pub const MAX_ENTRY_BYTES: u64 = 64 * 1024 * 1024;

/// The most files a plugin zip may hold.
pub const MAX_ENTRIES: usize = 64;

/// The biggest total size of what a zip unpacks to.
pub const MAX_UNPACKED_BYTES: u64 = 128 * 1024 * 1024;

fn failure(message: impl Into<String>) -> PluginError {
    PluginError::Source(message.into())
}

/// The sha256 of `bytes`, in lowercase hexadecimal.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = pnxr_hash::Hasher::new(pnxr_vfs::HashAlgorithm::Sha256);
    hasher.update(bytes);
    hasher.finish_hex()
}

/// Whether `text` is a sha256: 64 hexadecimal digits.
pub fn is_sha256(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The content of `url`: `https://`, or `file://` (an offline mirror, and the
/// way the tests run without a network). At most `limit` bytes.
pub fn download(url: &str, limit: u64) -> Result<Vec<u8>, PluginError> {
    if let Some(path) = url.strip_prefix("file://") {
        let path = PathBuf::from(path);
        let size = fs::metadata(&path).map_err(|e| failure(format!("{url}: {e}")))?.len();
        if size > limit {
            return Err(failure(format!("{url}: bigger than {limit} bytes")));
        }
        return fs::read(&path).map_err(|e| failure(format!("{url}: {e}")));
    }
    if !url.starts_with("https://") {
        return Err(failure(format!("{url}: plugins are downloaded over https only")));
    }
    let url = url.to_owned();
    // A thread of its own with its own runtime: safe to call from anywhere,
    // including from inside the program's async code.
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| failure(e.to_string()))?;
        runtime.block_on(fetch(&url, limit))
    })
    .join()
    .map_err(|_| failure("the download stopped unexpectedly"))?
}

async fn fetch(url: &str, limit: u64) -> Result<Vec<u8>, PluginError> {
    // reqwest is built without a crypto provider; use ring, as everywhere else.
    let _ = rustls::crypto::ring::default_provider().install_default();
    let client = reqwest::Client::builder()
        .user_agent(concat!("pnxr/", env!("CARGO_PKG_VERSION")))
        .timeout(std::time::Duration::from_secs(120))
        .build()
        .map_err(|e| failure(format!("{url}: {e}")))?;
    let mut response = client.get(url).send().await.map_err(|e| failure(format!("{url}: {e}")))?;
    if !response.status().is_success() {
        return Err(failure(format!("{url}: {}", response.status())));
    }
    if response.content_length().is_some_and(|n| n > limit) {
        return Err(failure(format!("{url}: bigger than {limit} bytes")));
    }
    let mut data = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|e| failure(format!("{url}: {e}")))? {
        data.extend_from_slice(&chunk);
        if data.len() as u64 > limit {
            return Err(failure(format!("{url}: bigger than {limit} bytes")));
        }
    }
    Ok(data)
}

/// Whether a name inside a zip is one this installer accepts: relative, plain
/// characters, no `..`, no hidden files, no drive letters or backslashes.
fn safe_component(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

/// The path of a zip entry as a list of safe components, or why it is not.
fn entry_parts(name: &str) -> Result<Vec<String>, String> {
    if name.contains('\\') || name.contains(':') || name.starts_with('/') {
        return Err(format!("{name:?}: not a relative path"));
    }
    let path = Path::new(name);
    if path.is_absolute() || path.components().any(|c| !matches!(c, Component::Normal(_))) {
        return Err(format!("{name:?}: not a plain relative path"));
    }
    let parts: Vec<String> = name.trim_end_matches('/').split('/').map(str::to_owned).collect();
    if parts.iter().any(|p| !safe_component(p)) {
        return Err(format!("{name:?}: unexpected characters in the name"));
    }
    Ok(parts)
}

/// Unpacks the plugin zip `bytes` into the new folder `into`: files only, at
/// most one folder level (the plugin's own folder, which is not kept).
/// Returns the number of files written.
pub fn unpack(bytes: &[u8], into: &Path) -> Result<usize, PluginError> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes))
        .map_err(|e| failure(format!("not a zip file: {e}")))?;
    if archive.len() > MAX_ENTRIES {
        return Err(failure(format!("the zip holds more than {MAX_ENTRIES} entries")));
    }
    // First pass: every name, link and size is checked before anything is written.
    let mut files: Vec<(usize, Vec<String>)> = Vec::new();
    let mut total = 0u64;
    for index in 0..archive.len() {
        let entry = archive.by_index(index).map_err(|e| failure(e.to_string()))?;
        let name = entry.name().map_err(|e| failure(format!("entry {index}: {e}")))?.into_owned();
        if entry.is_symlink() || entry.unix_mode().is_some_and(|m| m & 0o170000 == 0o120000) {
            return Err(failure(format!("{name:?}: links are not allowed in a plugin zip")));
        }
        if entry.encrypted() {
            return Err(failure(format!("{name:?}: encrypted entries are not allowed")));
        }
        let parts = entry_parts(&name).map_err(failure)?;
        if entry.is_dir() {
            if parts.len() != 1 {
                return Err(failure(format!("{name:?}: nested folders are not allowed")));
            }
            continue;
        }
        if parts.len() > 2 {
            return Err(failure(format!("{name:?}: nested folders are not allowed")));
        }
        if entry.size() > MAX_ENTRY_BYTES {
            return Err(failure(format!("{name:?}: bigger than {MAX_ENTRY_BYTES} bytes")));
        }
        total += entry.size();
        if total > MAX_UNPACKED_BYTES {
            return Err(failure(format!(
                "the zip unpacks to more than {MAX_UNPACKED_BYTES} bytes"
            )));
        }
        files.push((index, parts));
    }
    if files.is_empty() {
        return Err(failure("the zip holds no files"));
    }
    // Either every file sits in one folder, or none does.
    let nested = files.iter().filter(|(_, p)| p.len() == 2).count();
    if nested != 0 && nested != files.len() {
        return Err(failure("the files of the zip are partly in a folder and partly not"));
    }
    if nested != 0 && files.iter().any(|(_, p)| p[0] != files[0].1[0]) {
        return Err(failure("the zip holds more than one folder"));
    }
    fs::create_dir_all(into).map_err(|e| failure(format!("{}: {e}", into.display())))?;
    let mut written = 0;
    for (index, parts) in files {
        let name = parts.last().expect("a file name").clone();
        let target = into.join(&name);
        if target.exists() {
            return Err(failure(format!("{name:?} appears twice in the zip")));
        }
        let entry = archive.by_index(index).map_err(|e| failure(e.to_string()))?;
        // The sizes in the zip are only claims: the copy stops at the limit.
        let mut data = Vec::new();
        entry
            .take(MAX_ENTRY_BYTES + 1)
            .read_to_end(&mut data)
            .map_err(|e| failure(format!("{name:?}: {e}")))?;
        if data.len() as u64 > MAX_ENTRY_BYTES {
            return Err(failure(format!("{name:?}: bigger than {MAX_ENTRY_BYTES} bytes")));
        }
        fs::File::create(&target)
            .and_then(|mut f| f.write_all(&data))
            .map_err(|e| failure(format!("{}: {e}", target.display())))?;
        written += 1;
    }
    Ok(written)
}

/// What an installation from a zip needs to know.
#[derive(Debug, Clone, Default)]
pub struct ZipInstall<'a> {
    /// The sha256 the zip must have (the catalogue's); `None` for a file the
    /// user gave (the hash is then reported, not checked).
    pub expected_zip_sha256: Option<&'a str>,
    /// The plugin's name the catalogue promised; the zip must hold that plugin.
    pub expected_name: Option<&'a str>,
    /// Install over a newer version of the same plugin.
    pub allow_downgrade: bool,
}

/// The result of installing from a zip.
#[derive(Debug)]
pub struct Installed {
    /// The plugin as installed.
    pub plugin: Plugin,
    /// The sha256 of the zip.
    pub zip_sha256: String,
    /// The version it replaced, when there was one.
    pub replaced: Option<String>,
}

/// Installs the plugin of the zip `bytes` into `plugins_dir`: checks the zip's
/// sha256, unpacks it into a temporary folder next to the others, checks the
/// plugin (manifest, module sha256, a Pairnox new enough), and moves it into
/// place, replacing an older copy and putting it back if anything fails.
pub fn install_zip(
    bytes: &[u8],
    plugins_dir: &Path,
    options: &ZipInstall<'_>,
) -> Result<Installed, PluginError> {
    let zip_sha256 = sha256_hex(bytes);
    if let Some(expected) = options.expected_zip_sha256
        && !expected.eq_ignore_ascii_case(&zip_sha256)
    {
        return Err(failure(format!(
            "the downloaded zip does not match the catalogue (expected sha256 {expected}, got \
             {zip_sha256}); nothing was installed"
        )));
    }
    fs::create_dir_all(plugins_dir)
        .map_err(|e| failure(format!("{}: {e}", plugins_dir.display())))?;
    // A folder starting with a dot is not a plugin (`plugin::discover` skips it).
    let work = tempfile::Builder::new()
        .prefix(".install-")
        .tempdir_in(plugins_dir)
        .map_err(|e| failure(format!("{}: {e}", plugins_dir.display())))?;
    let staged = work.path().join("plugin");
    unpack(bytes, &staged)?;
    let plugin = Plugin::load(&staged)?;
    let name = plugin.name().to_owned();
    if let Some(expected) = options.expected_name
        && expected != name
    {
        return Err(failure(format!("the zip holds the plugin {name:?}, not {expected:?}")));
    }
    if plugin.manifest.main.ends_with(".wasm") {
        if plugin.manifest.sha256.as_deref().is_none_or(|h| !is_sha256(h)) {
            return Err(failure(format!(
                "{name}: a compiled plugin must carry the sha256 of its module in plugin.json"
            )));
        }
        // The module is the one plugin.json names, byte for byte.
        plugin.verify()?;
    }
    let newer = plugin.needs_newer()?;
    if !newer.is_empty() {
        return Err(failure(format!(
            "{name} {} requires a newer Pairnox: {}",
            plugin.manifest.version,
            newer.join("; ")
        )));
    }
    let target = plugins_dir.join(&name);
    let replaced = Plugin::load(&target).ok().map(|old| old.manifest.version);
    if let Some(old) = &replaced
        && !options.allow_downgrade
        && plugin::version_newer(old, &plugin.manifest.version)
    {
        return Err(failure(format!(
            "{name} {old} is installed and the zip holds {}: installing it would go back to an \
             older version (ask for it explicitly)",
            plugin.manifest.version
        )));
    }
    // Move into place; the old copy waits aside until the new one is there.
    let aside = work.path().join("previous");
    let had_old = target.exists();
    if had_old {
        fs::rename(&target, &aside).map_err(|e| failure(format!("{}: {e}", target.display())))?;
    }
    if let Err(e) = fs::rename(&staged, &target) {
        if had_old {
            let _ = fs::rename(&aside, &target);
        }
        return Err(failure(format!("{}: {e}", target.display())));
    }
    let plugin = Plugin::load(&target)?;
    Ok(Installed { plugin, zip_sha256, replaced })
}

/// Installs from a zip file the user has (`pnxr plugin install ./file.zip`),
/// for use without a network. The hash is reported, not checked.
pub fn install_zip_file(
    file: &Path,
    plugins_dir: &Path,
    allow_downgrade: bool,
) -> Result<Installed, PluginError> {
    let size = fs::metadata(file).map_err(|e| failure(format!("{}: {e}", file.display())))?.len();
    if size > MAX_ZIP_BYTES {
        return Err(failure(format!("{}: bigger than {MAX_ZIP_BYTES} bytes", file.display())));
    }
    let bytes = fs::read(file).map_err(|e| failure(format!("{}: {e}", file.display())))?;
    install_zip(&bytes, plugins_dir, &ZipInstall { allow_downgrade, ..ZipInstall::default() })
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    fn zip_of(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut zip = zip::ZipWriter::new(std::io::Cursor::new(&mut out));
            let options = zip::write::SimpleFileOptions::default();
            for (name, data) in files {
                zip.start_file(*name, options).unwrap();
                zip.write_all(data).unwrap();
            }
            zip.finish().unwrap();
        }
        out
    }

    const MANIFEST: &str = r#"{"name":"hello","version":"1.0.0","api":2,
        "commands":[{"id":"go","title":"Go","short":"Go"}]}"#;

    fn good() -> Vec<u8> {
        zip_of(&[("hello/plugin.json", MANIFEST.as_bytes()), ("hello/main.rhai", b"log(\"hi\");")])
    }

    #[test]
    fn a_good_zip_installs_and_replaces_an_older_copy() {
        let dir = tempfile::tempdir().unwrap();
        let zip = good();
        let hash = sha256_hex(&zip);
        let options = ZipInstall { expected_zip_sha256: Some(&hash), ..ZipInstall::default() };
        let first = install_zip(&zip, dir.path(), &options).unwrap();
        assert_eq!(first.plugin.name(), "hello");
        assert_eq!(first.replaced, None);
        assert!(dir.path().join("hello/main.rhai").is_file());
        let second = install_zip(&zip, dir.path(), &options).unwrap();
        assert_eq!(second.replaced.as_deref(), Some("1.0.0"));
        // Nothing is left behind in the plugins folder.
        let names: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["hello"]);
    }

    #[test]
    fn a_zip_that_does_not_match_the_catalogue_is_refused_before_anything_is_written() {
        let dir = tempfile::tempdir().unwrap();
        let options =
            ZipInstall { expected_zip_sha256: Some(&"0".repeat(64)), ..Default::default() };
        let error = install_zip(&good(), dir.path(), &options).unwrap_err().to_string();
        assert!(error.contains("does not match the catalogue"), "{error}");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn dangerous_names_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        for name in [
            "../evil.txt",
            "hello/../../evil.txt",
            "/etc/evil",
            "hello\\evil",
            "C:evil",
            "hello/.hidden",
            "hello/a b",
            "hello/sub/deep/file",
        ] {
            let zip = zip_of(&[("hello/plugin.json", MANIFEST.as_bytes()), (name, b"x")]);
            let error = install_zip(&zip, dir.path(), &ZipInstall::default());
            assert!(error.is_err(), "{name} was accepted");
            assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0, "{name} left files");
        }
    }

    #[test]
    fn symlinks_and_too_many_files_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let mut out = Vec::new();
        {
            let mut zip = zip::ZipWriter::new(std::io::Cursor::new(&mut out));
            let options = zip::write::SimpleFileOptions::default();
            zip.start_file("hello/plugin.json", options).unwrap();
            zip.write_all(MANIFEST.as_bytes()).unwrap();
            zip.add_symlink("hello/link", "/etc/passwd", options).unwrap();
            zip.finish().unwrap();
        }
        let error = install_zip(&out, dir.path(), &ZipInstall::default()).unwrap_err().to_string();
        assert!(error.contains("links"), "{error}");
        let many: Vec<(String, Vec<u8>)> =
            (0..=MAX_ENTRIES).map(|i| (format!("hello/f{i}"), vec![0])).collect();
        let many: Vec<(&str, &[u8])> =
            many.iter().map(|(n, d)| (n.as_str(), d.as_slice())).collect();
        let error = install_zip(&zip_of(&many), dir.path(), &ZipInstall::default())
            .unwrap_err()
            .to_string();
        assert!(error.contains("more than"), "{error}");
    }

    #[test]
    fn a_compiled_plugin_needs_its_module_hash_and_it_must_match() {
        let dir = tempfile::tempdir().unwrap();
        let manifest = |hash: &str| {
            format!(
                r#"{{"name":"wasmy","version":"1.0.0","api":2,"main":"plugin.wasm"{hash},
                    "commands":[{{"id":"go","title":"Go","short":"Go"}}]}}"#
            )
        };
        let module = wat::parse_str(r#"(module (memory (export "memory") 1))"#).unwrap();
        let without = zip_of(&[
            ("wasmy/plugin.json", manifest("").as_bytes()),
            ("wasmy/plugin.wasm", &module),
        ]);
        let error =
            install_zip(&without, dir.path(), &ZipInstall::default()).unwrap_err().to_string();
        assert!(error.contains("sha256"), "{error}");
        let wrong = manifest(&format!(r#","sha256":"{}""#, "a".repeat(64)));
        let wrong =
            zip_of(&[("wasmy/plugin.json", wrong.as_bytes()), ("wasmy/plugin.wasm", &module)]);
        let error =
            install_zip(&wrong, dir.path(), &ZipInstall::default()).unwrap_err().to_string();
        assert!(error.contains("does not match"), "{error}");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn an_older_version_does_not_replace_a_newer_one_unless_asked() {
        let dir = tempfile::tempdir().unwrap();
        let newer = good().len(); // only to use `good`
        let _ = newer;
        let v2 = MANIFEST.replace("1.0.0", "2.0.0");
        install_zip(
            &zip_of(&[("hello/plugin.json", v2.as_bytes()), ("hello/main.rhai", b"x")]),
            dir.path(),
            &ZipInstall::default(),
        )
        .unwrap();
        let error =
            install_zip(&good(), dir.path(), &ZipInstall::default()).unwrap_err().to_string();
        assert!(error.contains("older version"), "{error}");
        let back = ZipInstall { allow_downgrade: true, ..Default::default() };
        assert_eq!(
            install_zip(&good(), dir.path(), &back).unwrap().plugin.manifest.version,
            "1.0.0"
        );
    }

    #[test]
    fn the_name_the_catalogue_promised_is_the_one_in_the_zip() {
        let dir = tempfile::tempdir().unwrap();
        let options = ZipInstall { expected_name: Some("other"), ..Default::default() };
        let error = install_zip(&good(), dir.path(), &options).unwrap_err().to_string();
        assert!(error.contains("not \"other\""), "{error}");
    }

    #[test]
    fn a_file_url_is_read_and_a_plain_http_one_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("x.zip");
        fs::write(&file, b"abc").unwrap();
        let url = format!("file://{}", file.display());
        assert_eq!(download(&url, 10).unwrap(), b"abc");
        assert!(download(&url, 2).is_err());
        assert!(
            download("http://example.com/x.zip", 10).unwrap_err().to_string().contains("https")
        );
    }
}
