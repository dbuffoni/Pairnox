//! Plugin repositories.
//!
//! A repository is a Git repository with a `catalog/` folder holding one
//! `NAME.json` per plugin: its releases, each with the address of its zip and
//! the zip's sha256. The official one, `pairnox-plugins`, writes those files
//! from its own CI at every release. The catalogue is read with `git` (so the
//! user's credentials and proxies apply) and installing downloads the release
//! zip. A repository without `catalog/` but with a `plugins/` folder (the
//! older layout) still works for third parties: its plugins are
//! installed from Git as before. A repository can also list plugins that live
//! in other repositories in `plugins/index.json`.
//!
//! Catalogues are cached on disk, so browsing works offline and the network
//! is used at most once a day (or when asked).

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::plugin::{self, Plugin, PluginError};
use crate::release;
use crate::source::{self, Lock, Repository};

/// The official repository: the catalogue of the `pairnox-plugins` repository.
/// It is the only mention of a plugin repository in the program, and the
/// settings can replace it or switch it off.
pub const OFFICIAL_URL: &str = "https://github.com/dbuffoni/pairnox-plugins.git";

/// Addresses that were the official repository before the plugins moved to
/// their own repository (0.8.11). A saved setting or repository entry with
/// one of them means the official one, so nobody is left on a repository
/// that no longer has plugins.
pub const FORMER_OFFICIAL_URLS: &[&str] = &["https://github.com/dbuffoni/Pairnox"];

/// Whether `url` is one of the [`FORMER_OFFICIAL_URLS`].
pub fn is_former_official(url: &str) -> bool {
    FORMER_OFFICIAL_URLS.iter().any(|old| same_url(old, url))
}

/// The folder of a repository that holds the catalogue (one file per plugin).
pub const CATALOG_FOLDER: &str = "catalog";

/// The folder of a repository that holds plugins in the older layout.
pub const PLUGINS_FOLDER: &str = "plugins";

/// The optional list of plugins that live elsewhere.
pub const INDEX: &str = "index.json";

/// A cached catalogue older than this is fetched again when it is used.
pub const MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);

/// A cached catalogue older than this is shown with a warning: the list may
/// not know of a newer version, or of a release that was withdrawn.
pub const STALE_AFTER: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// A repository, as the settings keep it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepositorySpec {
    /// What `git clone` accepts.
    pub url: String,
    /// A branch or tag (the default branch when absent).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
    /// Whether this is the official slot (the built-in address, or the one the
    /// settings put in its place).
    #[serde(default, skip)]
    pub official: bool,
}

impl RepositorySpec {
    /// The official repository at its built-in address.
    pub fn official() -> Self {
        RepositorySpec { url: OFFICIAL_URL.into(), reference: None, official: true }
    }

    /// The official slot with the address of the settings (`url` or
    /// `url#ref`); the built-in one when it is empty or not an address.
    pub fn official_at(address: Option<&str>) -> Self {
        match address
            .map(str::trim)
            .filter(|a| !a.is_empty())
            .and_then(Self::parse)
            .filter(|s| !is_former_official(&s.url))
        {
            Some(spec) => RepositorySpec { official: true, ..spec },
            None => Self::official(),
        }
    }

    /// A repository that is not the official one.
    pub fn new(url: impl Into<String>, reference: Option<String>) -> Self {
        RepositorySpec { url: url.into(), reference, official: false }
    }

    /// The repository `text` names (`github:owner/repo#ref`, a URL...).
    pub fn parse(text: &str) -> Option<Self> {
        source::parse_repository(text)
            .map(|Repository { url, reference }| RepositorySpec::new(url, reference))
    }

    /// Whether this is the official slot.
    pub fn is_official(&self) -> bool {
        self.official
    }

    /// How it is written back: `url` or `url#ref`.
    pub fn label(&self) -> String {
        match &self.reference {
            Some(reference) => format!("{}#{reference}", self.url),
            None => self.url.clone(),
        }
    }

    fn as_source(&self) -> Repository {
        Repository { url: self.url.clone(), reference: self.reference.clone() }
    }
}

fn same_url(a: &str, b: &str) -> bool {
    let normal = |url: &str| url.trim_end_matches('/').trim_end_matches(".git").to_lowercase();
    normal(a) == normal(b)
}

/// The repositories to use: the official one (unless switched off; at
/// `official_url` when the settings give one), then the user's, without
/// repeats.
pub fn repositories(
    official: bool,
    official_url: Option<&str>,
    extra: &[RepositorySpec],
) -> Vec<RepositorySpec> {
    let mut list = Vec::new();
    if official {
        list.push(RepositorySpec::official_at(official_url));
    }
    for repository in extra {
        // The address the official one had before 0.8.11 is the official one.
        if is_former_official(&repository.url) {
            if list.is_empty() {
                list.push(RepositorySpec::official());
            }
            continue;
        }
        if !list.iter().any(|r: &RepositorySpec| {
            same_url(&r.url, &repository.url) && r.reference == repository.reference
        }) {
            list.push(RepositorySpec { official: false, ..repository.clone() });
        }
    }
    list
}

/// One plugin of a catalogue.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// The plugin's name.
    pub name: String,
    /// Its latest version.
    pub version: String,
    /// One line about it.
    pub description: String,
    /// Who wrote it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    /// Its licence.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
    /// The repository to install it from.
    pub repository: String,
    /// Branch or tag of that repository.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
    /// The folder of the repository holding it.
    pub subdir: String,
    /// The repository whose catalogue lists it (differs from `repository`
    /// for plugins listed in `plugins/index.json`).
    pub listed_in: String,
    /// Whether the official repository lists it.
    pub official: bool,
    /// Its manifest uses something this version of `pnxr` does not know, so
    /// it is listed but cannot be installed here.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub needs_newer: bool,
    /// The titles of the commands it adds (shown by the details).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub commands: Vec<String>,
    /// What it asks to do, in words (`may run: git`, `read the selected files`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub permissions: Vec<String>,
    /// The API version it needs (`api` of its manifest; 0 when unknown).
    #[serde(default)]
    pub api: u32,
    /// For a compiled plugin: the sha256 of its module, which is checked
    /// at install time and before each run (always set for compiled ones).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    /// The release zip to install (https), for a catalogue with `catalog/`.
    /// Without it the plugin is installed from the Git repository.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zip_url: Option<String>,
    /// The sha256 the release zip must have.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zip_sha256: Option<String>,
    /// The oldest Pairnox the release works with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_pnxr: Option<String>,
    /// The functions it provides to other plugins and scripts (`text.stats`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub provides: Vec<String>,
    /// The functions of other plugins it calls (`permissions.apis`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requires: Vec<String>,
    /// When this release was published (ISO 8601).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub published_at: Option<String>,
    /// Every release of the plugin was withdrawn: why. Nothing can be installed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub yanked: Option<String>,
    /// Why it needs a newer Pairnox (empty when `needs_newer` is false or the
    /// reason is not known).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub newer_because: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Cache {
    fetched_at: u64,
    commit: String,
    entries: Vec<Entry>,
}

#[derive(Debug, Deserialize)]
struct IndexFile {
    plugins: Vec<IndexItem>,
}

#[derive(Debug, Deserialize)]
struct IndexItem {
    name: String,
    #[serde(default)]
    version: String,
    #[serde(default)]
    description: String,
    repository: String,
    #[serde(default, rename = "ref")]
    reference: Option<String>,
    #[serde(default)]
    subdir: Option<String>,
}

/// The plugins of a checked-out repository (its `catalog/` folder, or the
/// older `plugins/` one), and what was wrong with the ones that cannot be listed.
pub fn scan(root: &Path, spec: &RepositorySpec) -> (Vec<Entry>, Vec<String>) {
    if root.join(CATALOG_FOLDER).is_dir() {
        return scan_catalog(root, spec);
    }
    let folder = root.join(PLUGINS_FOLDER);
    let official = spec.is_official();
    let (mut entries, mut problems) = (Vec::new(), Vec::new());
    let mut names: Vec<_> = match fs::read_dir(&folder) {
        Ok(read) => read.flatten().filter(|e| e.path().is_dir()).map(|e| e.file_name()).collect(),
        Err(_) => {
            let hint = if is_former_official(&spec.url) {
                format!("; the official plugins are now at {OFFICIAL_URL}")
            } else {
                String::new()
            };
            problems.push(format!(
                "{}: no {CATALOG_FOLDER}/ or {PLUGINS_FOLDER}/ folder, so it lists no plugins{hint}",
                spec.url
            ));
            return (entries, problems);
        }
    };
    names.sort();
    for name in names {
        let dir = folder.join(&name);
        match Plugin::load(&dir) {
            Ok(plugin) => {
                let m = plugin.manifest;
                let commands = m.commands.iter().map(|c| c.title.clone()).collect();
                let permissions = m.permissions.describe();
                let (api, sha256) = (m.api.unwrap_or(crate::API_VERSION), m.sha256.clone());
                let provides = m.apis.iter().map(|a| a.name.clone()).collect();
                let requires = m.permissions.apis.clone();
                entries.push(Entry {
                    name: m.name,
                    version: m.version,
                    description: m.description,
                    author: m.author,
                    license: m.license,
                    repository: spec.url.clone(),
                    reference: spec.reference.clone(),
                    subdir: format!("{PLUGINS_FOLDER}/{}", name.to_string_lossy()),
                    listed_in: spec.url.clone(),
                    official,
                    commands,
                    permissions,
                    api,
                    sha256,
                    min_pnxr: m.min_pnxr,
                    provides,
                    requires,
                    ..Entry::default()
                });
            }
            Err(PluginError::Manifest { .. }) if !dir.join(plugin::MANIFEST).exists() => {
                problems.push(format!(
                    "{}: {}/{} has no {}",
                    spec.url,
                    PLUGINS_FOLDER,
                    name.to_string_lossy(),
                    plugin::MANIFEST
                ));
            }
            Err(e) => match lenient_entry(&dir.join(plugin::MANIFEST), &name, spec, official) {
                Some(entry) => entries.push(entry),
                None => problems.push(format!(
                    "{}: plugin {}: {}",
                    spec.url,
                    name.to_string_lossy(),
                    short_reason(&e)
                )),
            },
        }
    }
    if let Ok(text) = fs::read_to_string(folder.join(INDEX)) {
        match serde_json::from_str::<IndexFile>(&text) {
            Ok(index) => {
                for item in index.plugins {
                    let Some(target) = RepositorySpec::parse(&item.repository) else {
                        problems
                            .push(format!("{}: {:?} is not a repository", INDEX, item.repository));
                        continue;
                    };
                    entries.push(Entry {
                        name: item.name,
                        version: item.version,
                        description: item.description,
                        author: None,
                        license: None,
                        repository: target.url,
                        reference: item.reference.or(target.reference),
                        subdir: item.subdir.unwrap_or_default(),
                        listed_in: spec.url.clone(),
                        official,
                        ..Entry::default()
                    });
                }
            }
            Err(e) => problems.push(format!("{}/{INDEX}: {e}", PLUGINS_FOLDER)),
        }
    }
    (entries, problems)
}

/// A file of `catalog/`: one plugin and its releases (newest first).
#[derive(Debug, Deserialize)]
struct CatalogFile {
    name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    author: Option<String>,
    #[serde(default)]
    license: Option<String>,
    #[serde(default)]
    repository: Option<String>,
    #[serde(default)]
    provides: Vec<String>,
    #[serde(default)]
    requires: Vec<String>,
    #[serde(default)]
    commands: Vec<String>,
    #[serde(default)]
    permissions: Vec<String>,
    releases: Vec<ReleaseItem>,
}

/// One release of a plugin in the catalogue.
#[derive(Debug, Deserialize)]
struct ReleaseItem {
    version: String,
    #[serde(default)]
    api: Option<u32>,
    #[serde(default)]
    min_pnxr: Option<String>,
    url: String,
    sha256: String,
    #[serde(default)]
    published_at: Option<String>,
    /// `true`, or the reason the release was withdrawn.
    #[serde(default)]
    yanked: Option<serde_json::Value>,
    /// The operations the module uses (`release.json` of `pnxr plugin pack`),
    /// so the list can say "requires newer Pairnox" before downloading.
    #[serde(default)]
    ops: Vec<String>,
}

impl ReleaseItem {
    /// Why it was withdrawn, or `None` when it is still on offer.
    fn withdrawn(&self) -> Option<String> {
        match &self.yanked {
            None | Some(serde_json::Value::Null) | Some(serde_json::Value::Bool(false)) => None,
            Some(serde_json::Value::String(why)) => Some(why.clone()),
            Some(_) => Some("withdrawn".into()),
        }
    }
}

/// The plugins of the `catalog/` folder of a checked-out repository.
fn scan_catalog(root: &Path, spec: &RepositorySpec) -> (Vec<Entry>, Vec<String>) {
    let folder = root.join(CATALOG_FOLDER);
    let (mut entries, mut problems) = (Vec::new(), Vec::new());
    let mut files: Vec<PathBuf> = match fs::read_dir(&folder) {
        Ok(read) => read
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "json"))
            .collect(),
        Err(e) => {
            problems.push(format!("{}: {CATALOG_FOLDER}/: {e}", spec.url));
            return (entries, problems);
        }
    };
    files.sort();
    for file in files {
        let label = format!(
            "{}: {CATALOG_FOLDER}/{}",
            spec.url,
            file.file_name().unwrap().to_string_lossy()
        );
        let parsed = fs::read_to_string(&file)
            .map_err(|e| e.to_string())
            .and_then(|text| serde_json::from_str::<CatalogFile>(&text).map_err(|e| e.to_string()));
        match parsed {
            Ok(item) => match entry_of(item, spec) {
                Ok(entry) => entries.push(entry),
                Err(why) => problems.push(format!("{label}: {why}")),
            },
            Err(why) => problems.push(format!("{label}: {why}")),
        }
    }
    (entries, problems)
}

/// The entry for the newest release on offer of a catalogue file.
fn entry_of(item: CatalogFile, spec: &RepositorySpec) -> Result<Entry, String> {
    let valid = !item.name.is_empty()
        && item.name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if !valid {
        return Err(format!("name {:?}: use lowercase letters, digits and dashes", item.name));
    }
    for r in &item.releases {
        if r.version.is_empty() || !release::is_sha256(&r.sha256) {
            return Err(format!("release {:?}: a version and a sha256 are needed", r.version));
        }
        if !(r.url.starts_with("https://") || r.url.starts_with("file://")) {
            return Err(format!("release {}: the zip address must be https://", r.version));
        }
    }
    // The newest release on offer: the first not withdrawn (the list is newest first).
    let Some(chosen) = item.releases.iter().find(|r| r.withdrawn().is_none()) else {
        let why = item.releases.first().and_then(ReleaseItem::withdrawn);
        return Ok(Entry {
            name: item.name,
            version: item.releases.first().map(|r| r.version.clone()).unwrap_or_default(),
            description: item.description,
            author: item.author,
            license: item.license,
            repository: item.repository.unwrap_or_else(|| spec.url.clone()),
            reference: spec.reference.clone(),
            listed_in: spec.url.clone(),
            official: spec.is_official(),
            yanked: Some(why.unwrap_or_else(|| "no release is on offer".into())),
            ..Entry::default()
        });
    };
    let mut because = Vec::new();
    if let Some(wanted) = &chosen.min_pnxr
        && plugin::version_newer(wanted, plugin::PNXR_VERSION)
    {
        because.push(format!("it needs Pairnox {wanted} or later"));
    }
    because.extend(
        pnxr_api::unavailable_ops(chosen.api, chosen.ops.iter().cloned())
            .into_iter()
            .map(|why| format!("it uses {why}")),
    );
    Ok(Entry {
        name: item.name,
        version: chosen.version.clone(),
        description: item.description,
        author: item.author,
        license: item.license,
        repository: item.repository.unwrap_or_else(|| spec.url.clone()),
        reference: spec.reference.clone(),
        listed_in: spec.url.clone(),
        official: spec.is_official(),
        needs_newer: !because.is_empty(),
        newer_because: because,
        commands: item.commands,
        permissions: item.permissions,
        api: chosen.api.unwrap_or(0),
        zip_url: Some(chosen.url.clone()),
        zip_sha256: Some(chosen.sha256.to_ascii_lowercase()),
        min_pnxr: chosen.min_pnxr.clone(),
        provides: item.provides,
        requires: item.requires,
        published_at: chosen.published_at.clone(),
        ..Entry::default()
    })
}

fn cache_file(cache_dir: &Path, spec: &RepositorySpec) -> PathBuf {
    // FNV-1a: stable between versions, unlike `DefaultHasher`.
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in spec.label().bytes() {
        hash = (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3);
    }
    cache_dir.join(format!("{hash:016x}.json"))
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn read_cache(cache_dir: &Path, spec: &RepositorySpec) -> Option<Cache> {
    serde_json::from_str(&fs::read_to_string(cache_file(cache_dir, spec)).ok()?).ok()
}

/// What the cache holds for `spec`, however old.
pub fn cached(cache_dir: &Path, spec: &RepositorySpec) -> Option<Vec<Entry>> {
    read_cache(cache_dir, spec).map(|c| c.entries)
}

/// Fetches the repository and rebuilds its cached catalogue.
pub fn refresh(
    cache_dir: &Path,
    spec: &RepositorySpec,
) -> Result<(Vec<Entry>, Vec<String>), PluginError> {
    let checkout = source::fetch(&spec.url, spec.reference.as_deref())?;
    let (entries, problems) = scan(&checkout.plugin_dir(None)?, spec);
    let failed = |e: String| PluginError::Source(format!("{}: {e}", cache_dir.display()));
    fs::create_dir_all(cache_dir).map_err(|e| failed(e.to_string()))?;
    let cache = Cache { fetched_at: now(), commit: checkout.commit.clone(), entries };
    let text = serde_json::to_string_pretty(&cache).map_err(|e| failed(e.to_string()))?;
    fs::write(cache_file(cache_dir, spec), text).map_err(|e| failed(e.to_string()))?;
    Ok((cache.entries, problems))
}

/// The catalogue of every repository in `specs`. A catalogue younger than
/// [`MAX_AGE`] comes from the cache unless `force`; when fetching fails the
/// cache is used however old and the problem is reported. A repository
/// that was never fetched and cannot be now only adds a problem.
pub fn available(
    cache_dir: &Path,
    specs: &[RepositorySpec],
    force: bool,
) -> (Vec<Entry>, Vec<String>) {
    let (mut entries, mut problems) = (Vec::new(), Vec::new());
    for spec in specs {
        let cache = read_cache(cache_dir, spec);
        let fresh =
            cache.as_ref().is_some_and(|c| now().saturating_sub(c.fetched_at) < MAX_AGE.as_secs());
        if fresh && !force {
            entries.extend(cache.map(|c| c.entries).unwrap_or_default());
            continue;
        }
        match refresh(cache_dir, spec) {
            Ok((list, found)) => {
                entries.extend(list);
                problems.extend(found);
            }
            Err(e) => match cache {
                Some(old) => {
                    let days = now().saturating_sub(old.fetched_at) / 86_400;
                    let age = if now().saturating_sub(old.fetched_at) > STALE_AFTER.as_secs() {
                        format!(
                            "showing the saved list from {days} days ago: it may miss newer or withdrawn releases"
                        )
                    } else {
                        "showing the saved list".to_owned()
                    };
                    problems.push(format!("{}: {e} ({age})", spec.url));
                    entries.extend(old.entries);
                }
                None => problems.push(format!("{}: {e}", spec.url)),
            },
        }
    }
    (entries, problems)
}

/// What is wrong with a manifest, without the path of the checkout it was
/// read from.
fn short_reason(error: &PluginError) -> String {
    match error {
        PluginError::Manifest { message, .. } => message.clone(),
        other => other.to_string(),
    }
}

/// A catalogue entry for a plugin whose `plugin.json` this version cannot
/// read in full (a field it does not know, from a newer `pnxr`): the few
/// fields every version understands are enough to list it. `None` when even
/// those are missing.
fn lenient_entry(
    manifest: &Path,
    folder: &std::ffi::OsStr,
    spec: &RepositorySpec,
    official: bool,
) -> Option<Entry> {
    let value: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(manifest).ok()?).ok()?;
    let text = |key: &str| value.get(key).and_then(|v| v.as_str()).map(str::to_owned);
    Some(Entry {
        name: text("name")?,
        version: text("version")?,
        description: text("description").unwrap_or_default(),
        author: text("author"),
        license: text("license"),
        repository: spec.url.clone(),
        reference: spec.reference.clone(),
        subdir: format!("{PLUGINS_FOLDER}/{}", folder.to_string_lossy()),
        listed_in: spec.url.clone(),
        official,
        needs_newer: true,
        api: value.get("api").and_then(|v| v.as_u64()).unwrap_or(0) as u32,
        sha256: text("sha256"),
        ..Entry::default()
    })
}

/// Picks the entry named `wanted`: `name` or `name@repository` (a part of
/// the repository's URL, or `official`). A name in several repositories
/// goes to the official one, and is otherwise an error naming the choices.
pub fn find<'a>(entries: &'a [Entry], wanted: &str) -> Result<&'a Entry, PluginError> {
    let (name, from) = match wanted.split_once('@') {
        Some((name, from)) => (name, Some(from)),
        None => (wanted, None),
    };
    let mut found: Vec<&Entry> = entries
        .iter()
        .filter(|e| e.name == name)
        .filter(|e| match from {
            None => true,
            Some("official") => e.official,
            Some(part) => e.listed_in.to_lowercase().contains(&part.to_lowercase()),
        })
        .collect();
    found.dedup_by(|a, b| a.repository == b.repository && a.subdir == b.subdir);
    match found.as_slice() {
        [] => Err(PluginError::NotFound(format!(
            "no plugin {name:?} in the repositories (see `pnxr plugin available`)"
        ))),
        [one] => Ok(one),
        many => {
            if let Some(official) = many.iter().find(|e| e.official) {
                return Ok(official);
            }
            let places: Vec<_> = many.iter().map(|e| e.listed_in.as_str()).collect();
            Err(PluginError::NotFound(format!(
                "{name} is in several repositories ({}): say which, as {name}@REPOSITORY",
                places.join(", ")
            )))
        }
    }
}

/// What `install` and `update` of a catalogue entry may do beyond the usual.
#[derive(Debug, Clone, Copy, Default)]
pub struct InstallOptions {
    /// Install over a newer version of the same plugin.
    pub allow_downgrade: bool,
}

/// Why the entry cannot be installed here, when it cannot.
fn refusal(entry: &Entry) -> Option<String> {
    if let Some(why) = &entry.yanked {
        return Some(format!("{} was withdrawn ({why}): nothing can be installed", entry.name));
    }
    if entry.needs_newer {
        let because = if entry.newer_because.is_empty() {
            String::new()
        } else {
            format!(": {}", entry.newer_because.join("; "))
        };
        return Some(format!(
            "{} {} requires a newer Pairnox{because}: update Pairnox, then install it",
            entry.name, entry.version
        ));
    }
    None
}

/// Installs the catalogue entry and records its source: from its release zip
/// when the catalogue has one (the zip's sha256 is checked before anything is
/// unpacked), otherwise from Git as before.
pub fn install(
    entry: &Entry,
    plugins_dir: &Path,
    lock: &mut Lock,
    options: InstallOptions,
) -> Result<Plugin, PluginError> {
    if let Some(why) = refusal(entry) {
        return Err(PluginError::Source(why));
    }
    if let (Some(url), Some(sha256)) = (&entry.zip_url, &entry.zip_sha256) {
        let bytes = release::download(url, release::MAX_ZIP_BYTES)?;
        let installed = release::install_zip(
            &bytes,
            plugins_dir,
            &release::ZipInstall {
                expected_zip_sha256: Some(sha256),
                expected_name: Some(&entry.name),
                allow_downgrade: options.allow_downgrade,
            },
        )?;
        lock.record(
            installed.plugin.name(),
            source::Source {
                url: entry.listed_in.clone(),
                reference: entry.reference.clone(),
                subdir: None,
                commit: String::new(),
                version: installed.plugin.manifest.version.clone(),
                zip: Some(source::ZipOrigin { url: url.clone(), sha256: installed.zip_sha256 }),
            },
        )?;
        return Ok(installed.plugin);
    }
    let spec = RepositorySpec::new(entry.repository.clone(), entry.reference.clone());
    let subdir = (!entry.subdir.is_empty()).then_some(entry.subdir.as_str());
    source::install(&spec.as_source(), subdir, plugins_dir, lock)
}

/// What a catalogue update found.
#[derive(Debug)]
pub enum Updated {
    /// The installed version is the newest on offer.
    Current {
        /// The installed version.
        version: String,
    },
    /// A newer version was installed.
    Newer {
        /// The plugin as installed now.
        plugin: Box<Plugin>,
        /// The version it replaced.
        from: String,
    },
}

/// Updates plugin `name`: one installed from a release zip is looked up in
/// the (freshly fetched) catalogues of `specs`; one installed from Git goes
/// back to its repository.
pub fn update(
    name: &str,
    cache_dir: &Path,
    specs: &[RepositorySpec],
    plugins_dir: &Path,
    lock: &mut Lock,
) -> Result<Updated, PluginError> {
    let Some(origin) = lock.get(name).cloned() else {
        return Err(PluginError::Source(format!(
            "{name} was not installed from a repository (nothing to update from): see `pnxr plugin list`"
        )));
    };
    if origin.zip.is_none() {
        return Ok(match source::update(name, plugins_dir, lock)? {
            source::Updated::Current { version } => Updated::Current { version },
            source::Updated::Newer { plugin, from } => Updated::Newer { plugin, from: from.0 },
        });
    }
    let (entries, problems) = available(cache_dir, specs, true);
    let entry = entries
        .iter()
        .find(|e| e.name == name && same_url(&e.listed_in, &origin.url))
        .ok_or_else(|| {
            PluginError::Source(format!(
                "{name} is no longer in the catalogue of {}{}",
                origin.url,
                problems.first().map(|p| format!(" ({p})")).unwrap_or_default()
            ))
        })?;
    if !plugin::version_newer(&entry.version, &origin.version) {
        return Ok(Updated::Current { version: origin.version });
    }
    let plugin = install(entry, plugins_dir, lock, InstallOptions::default())?;
    Ok(Updated::Newer { plugin: Box::new(plugin), from: origin.version })
}

/// A function a plugin calls that no installed plugin provides.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Missing {
    /// What the plugin may call: `text.stats` or `text.*`.
    pub required: String,
    /// The catalogue plugins that provide it (names), best first; empty when
    /// no catalogue knows one.
    pub providers: Vec<String>,
}

/// The functions `requires` that no plugin installed in `plugins_dir`
/// provides, with the catalogue plugins that do. The
/// installer proposes them; it does not install them by itself.
pub fn missing_providers(
    requires: &[String],
    entries: &[Entry],
    plugins_dir: &Path,
) -> Vec<Missing> {
    let (installed, _) = plugin::discover(plugins_dir);
    let provided: Vec<&str> =
        installed.iter().flat_map(|p| p.manifest.apis.iter().map(|a| a.name.as_str())).collect();
    let mut missing = Vec::new();
    for required in requires {
        if provided.iter().any(|name| pnxr_api::api_allows(required, name)) {
            continue;
        }
        let providers: Vec<String> = entries
            .iter()
            .filter(|e| e.yanked.is_none() && !e.needs_newer)
            .filter(|e| e.provides.iter().any(|name| pnxr_api::api_allows(required, name)))
            .map(|e| e.name.clone())
            .collect();
        missing.push(Missing { required: required.clone(), providers });
    }
    missing
}

/// The plugin of the same name that is installed from another origin than
/// `entry`'s, when there is one: installing would replace it (the caller asks first).
pub fn other_origin(entry: &Entry, lock: &Lock, plugins_dir: &Path) -> Option<String> {
    let installed = Plugin::load(&plugins_dir.join(&entry.name)).ok()?;
    match lock.get(installed.name()) {
        Some(origin) if same_url(&origin.url, &entry.listed_in) => None,
        Some(origin) => Some(origin.url.clone()),
        None => Some("a folder on this computer".into()),
    }
}

/// A catalogue line with what is known locally about the plugin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// The catalogue entry.
    pub entry: Entry,
    /// The installed version, when it is installed.
    pub installed: Option<String>,
    /// The installed copy is older than the catalogue's.
    pub update: bool,
}

impl Row {
    /// `Official`, or `Unofficial` followed by where it comes from.
    pub fn origin(&self) -> String {
        if self.entry.official {
            "Official".into()
        } else {
            format!("Unofficial ({})", self.entry.listed_in)
        }
    }

    /// `installed 1.0`, `installed 1.0, update 1.1` or empty.
    pub fn state(&self) -> String {
        if let Some(why) = &self.entry.yanked {
            return format!("withdrawn: {why}");
        }
        if self.entry.needs_newer {
            return "requires newer Pairnox".into();
        }
        match (&self.installed, self.update) {
            (Some(v), true) => format!("installed {v}, update {}", self.entry.version),
            (Some(v), false) => format!("installed {v}"),
            (None, _) => String::new(),
        }
    }
}

/// The catalogue lines for `entries` (filtered by `search`, matched on the
/// name and description), with what is installed in `plugins_dir`.
pub fn rows(entries: &[Entry], search: &str, plugins_dir: &Path) -> Vec<Row> {
    let (installed, _) = plugin::discover(plugins_dir);
    let needle = search.to_lowercase();
    entries
        .iter()
        .filter(|e| {
            needle.is_empty()
                || e.name.to_lowercase().contains(&needle)
                || e.description.to_lowercase().contains(&needle)
        })
        .map(|entry| {
            let have = installed.iter().find(|p| p.name() == entry.name);
            Row {
                installed: have.map(|p| p.manifest.version.clone()),
                update: have
                    .is_some_and(|p| plugin::version_newer(&entry.version, &p.manifest.version)),
                entry: entry.clone(),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plugin(root: &Path, folder: &str, name: &str, version: &str) {
        let dir = root.join("plugins").join(folder);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("plugin.json"),
            format!(
                r#"{{"name":"{name}","version":"{version}","description":"{name} plugin",
                    "commands":[{{"id":"go","title":"Go"}}]}}"#
            ),
        )
        .unwrap();
        fs::write(dir.join("main.rhai"), "log(\"hi\");").unwrap();
    }

    fn entry(name: &str, repo: &str, official: bool) -> Entry {
        Entry {
            name: name.into(),
            version: "1".into(),
            repository: repo.into(),
            subdir: format!("plugins/{name}"),
            listed_in: repo.into(),
            official,
            api: 2,
            ..Entry::default()
        }
    }

    #[test]
    fn a_manifest_with_a_newer_field_is_listed_but_cannot_be_installed() {
        let dir = tempfile::tempdir().unwrap();
        plugin(dir.path(), "old", "old", "1.0.0");
        let folder = dir.path().join("plugins/newer");
        fs::create_dir_all(&folder).unwrap();
        fs::write(
            folder.join("plugin.json"),
            r#"{"name":"newer","version":"2.0.0","description":"d","future_field":1}"#,
        )
        .unwrap();
        let spec = RepositorySpec::new("https://example.org/x.git", None);
        let (entries, problems) = scan(dir.path(), &spec);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(entries.len(), 2);
        let newer = entries.iter().find(|e| e.name == "newer").unwrap();
        assert!(newer.needs_newer);
        let row = Row { entry: newer.clone(), installed: None, update: false };
        assert_eq!(row.state(), "requires newer Pairnox");
        let mut lock = Lock::load(&dir.path().join("lock.json")).unwrap();
        let err = install(newer, dir.path(), &mut lock, InstallOptions::default())
            .unwrap_err()
            .to_string();
        assert!(err.contains("newer Pairnox"), "{err}");
    }

    #[test]
    fn the_catalogue_is_the_manifests_under_plugins() {
        let dir = tempfile::tempdir().unwrap();
        plugin(dir.path(), "a", "a", "1.0.0");
        plugin(dir.path(), "b", "b", "2.1.0");
        fs::create_dir_all(dir.path().join("plugins/broken")).unwrap();
        fs::write(
            dir.path().join("plugins/index.json"),
            r#"{"plugins":[{"name":"far","version":"3","description":"elsewhere",
                "repository":"github:me/far","ref":"v3","subdir":"x"}]}"#,
        )
        .unwrap();
        let spec = RepositorySpec::parse("https://example.com/me/repo.git").unwrap();
        let (entries, problems) = scan(dir.path(), &spec);
        let names: Vec<_> = entries.iter().map(|e| (e.name.as_str(), e.subdir.as_str())).collect();
        assert_eq!(names, [("a", "plugins/a"), ("b", "plugins/b"), ("far", "x")]);
        assert_eq!(entries[2].repository, "https://github.com/me/far.git");
        assert_eq!(entries[2].reference.as_deref(), Some("v3"));
        assert_eq!(entries[2].listed_in, spec.url);
        assert!(entries.iter().all(|e| !e.official));
        assert_eq!(problems.len(), 1, "{problems:?}");
    }

    #[test]
    fn rows_say_where_a_plugin_comes_from_and_what_is_installed() {
        let root = tempfile::tempdir().unwrap();
        plugin(root.path(), "x", "x", "1");
        let dir = root.path().join("plugins");
        let mut newer = entry("x", OFFICIAL_URL, true);
        newer.version = "2".into();
        let list = [entry("x", OFFICIAL_URL, true), entry("y", "https://other/y.git", false)];
        let found = rows(&list, "", &dir);
        assert_eq!(found[0].origin(), "Official");
        assert_eq!(found[1].origin(), "Unofficial (https://other/y.git)");
        assert_eq!(found[0].state(), "installed 1");
        assert!(found[1].installed.is_none() && found[1].state().is_empty());
        let found = rows(&[newer], "", &dir);
        assert_eq!(found[0].state(), "installed 1, update 2");
        assert_eq!(rows(&list, "Y", &dir).len(), 1);
    }

    #[test]
    fn a_repository_without_plugins_is_reported() {
        let dir = tempfile::tempdir().unwrap();
        let spec = RepositorySpec::parse("github:me/none").unwrap();
        let (entries, problems) = scan(dir.path(), &spec);
        assert!(entries.is_empty() && problems[0].contains("no catalog/ or plugins/ folder"));
    }

    #[test]
    fn official_comes_first_and_repeats_are_dropped() {
        let extra = [
            RepositorySpec::parse("github:me/more").unwrap(),
            RepositorySpec::parse("github:me/more").unwrap(),
            RepositorySpec::parse("https://github.com/dbuffoni/pairnox-plugins").unwrap(),
        ];
        let list = repositories(true, None, &extra);
        assert!(list[0].is_official());
        assert_eq!(list.len(), 2, "the official one listed again is the same");
        assert_eq!(repositories(false, None, &extra).len(), 2);
        assert!(!repositories(false, None, &extra[..1])[0].is_official());
    }

    #[test]
    fn a_name_in_two_repositories_needs_a_choice_unless_official() {
        let list = [entry("x", "https://a/x.git", false), entry("x", "https://b/x.git", false)];
        let error = find(&list, "x").unwrap_err().to_string();
        assert!(error.contains("x@REPOSITORY"), "{error}");
        assert_eq!(find(&list, "x@b/").unwrap().repository, "https://b/x.git");
        let with_official = [list[0].clone(), entry("x", OFFICIAL_URL, true)];
        assert!(find(&with_official, "x").unwrap().official);
        assert!(find(&with_official, "x@https://a").is_ok());
        assert!(find(&list, "nope").is_err());
    }

    #[test]
    fn the_cache_serves_a_catalogue_when_the_network_does_not() {
        let cache = tempfile::tempdir().unwrap();
        let spec = RepositorySpec::parse("file:///nonexistent/repo.git").unwrap();
        // Nothing cached and nothing to fetch: a problem, no entries.
        let (entries, problems) = available(cache.path(), std::slice::from_ref(&spec), false);
        assert!(entries.is_empty() && problems.len() == 1);
        // An old cache is shown with a note.
        let old = Cache {
            fetched_at: 1,
            commit: "c".into(),
            entries: vec![entry("x", &spec.url, false)],
        };
        fs::write(cache_file(cache.path(), &spec), serde_json::to_string(&old).unwrap()).unwrap();
        let (entries, problems) = available(cache.path(), std::slice::from_ref(&spec), false);
        assert_eq!(entries.len(), 1);
        assert!(problems[0].contains("saved list"), "{problems:?}");
    }

    // ---- the catalogue of release zips ----

    fn zip_of(files: &[(&str, &[u8])]) -> Vec<u8> {
        use std::io::Write;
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

    fn manifest(version: &str, extra: &str) -> String {
        format!(
            r#"{{"name":"hello","version":"{version}","api":2,"description":"Says hello",
                "commands":[{{"id":"go","title":"Go","short":"Go"}}]{extra}}}"#
        )
    }

    /// A repository on disk with `catalog/hello.json` and the zips it names.
    fn catalog_repo(root: &Path, releases: &[(&str, bool)]) -> RepositorySpec {
        fs::create_dir_all(root.join("catalog")).unwrap();
        let mut items = Vec::new();
        for (version, yanked) in releases {
            let zip = zip_of(&[
                ("hello/plugin.json", manifest(version, "").as_bytes()),
                ("hello/main.rhai", b"log(\"hi\");"),
            ]);
            let file = root.join(format!("hello-{version}.zip"));
            fs::write(&file, &zip).unwrap();
            items.push(format!(
                r#"{{"version":"{version}","api":2,"url":"file://{}","sha256":"{}"{}}}"#,
                file.display(),
                release::sha256_hex(&zip),
                if *yanked { r#","yanked":"broken""# } else { "" }
            ));
        }
        fs::write(
            root.join("catalog/hello.json"),
            format!(
                r#"{{"name":"hello","description":"Says hello","provides":["greet.hello"],
                    "requires":["text.stats"],"releases":[{}]}}"#,
                items.join(",")
            ),
        )
        .unwrap();
        RepositorySpec::new("https://example.org/plugins.git", None)
    }

    #[test]
    fn the_catalogue_lists_the_newest_release_on_offer() {
        let dir = tempfile::tempdir().unwrap();
        let spec = catalog_repo(dir.path(), &[("2.0.0", true), ("1.5.0", false), ("1.0.0", false)]);
        let (entries, problems) = scan(dir.path(), &spec);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(entries.len(), 1);
        let e = &entries[0];
        assert_eq!((e.name.as_str(), e.version.as_str()), ("hello", "1.5.0"), "2.0.0 is withdrawn");
        assert_eq!(e.provides, ["greet.hello"]);
        assert_eq!(e.requires, ["text.stats"]);
        assert!(e.zip_url.is_some() && e.zip_sha256.as_deref().is_some_and(release::is_sha256));
        assert!(!e.needs_newer);
    }

    #[test]
    fn a_plugin_whose_releases_are_all_withdrawn_cannot_be_installed() {
        let dir = tempfile::tempdir().unwrap();
        let spec = catalog_repo(dir.path(), &[("1.0.0", true)]);
        let (entries, _) = scan(dir.path(), &spec);
        assert_eq!(entries[0].yanked.as_deref(), Some("broken"));
        let plugins = dir.path().join("installed");
        let mut lock = Lock::load(&dir.path().join("lock.json")).unwrap();
        let error = install(&entries[0], &plugins, &mut lock, InstallOptions::default())
            .unwrap_err()
            .to_string();
        assert!(error.contains("withdrawn"), "{error}");
        let rows = rows(&entries, "", &plugins);
        assert!(rows[0].state().starts_with("withdrawn"));
    }

    #[test]
    fn a_release_that_needs_a_newer_pairnox_or_an_operation_we_lack_is_marked() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("catalog")).unwrap();
        let zip = "https://example.org/x.zip";
        let hash = "a".repeat(64);
        let file = |name: &str, extra: &str| {
            fs::write(
                dir.path().join(format!("catalog/{name}.json")),
                format!(
                    r#"{{"name":"{name}","releases":[{{"version":"1.0.0","url":"{zip}","sha256":"{hash}"{extra}}}]}}"#
                ),
            )
            .unwrap();
        };
        file("old-enough", r#","min_pnxr":"0.1.0""#);
        file("too-new", r#","min_pnxr":"99.0.0""#);
        file("future-op", r#","api":3,"ops":["read_text","teleport"]"#);
        file("api-number-only", r#","api":3,"ops":["read_text"]"#);
        file("glued-name", r#","api":2,"ops":["read_bytespnxr"]"#);
        let spec = RepositorySpec::new("https://example.org/plugins.git", None);
        let (entries, problems) = scan(dir.path(), &spec);
        assert!(problems.is_empty(), "{problems:?}");
        let by = |n: &str| entries.iter().find(|e| e.name == n).unwrap();
        assert!(!by("old-enough").needs_newer);
        assert!(by("too-new").needs_newer);
        assert!(
            by("future-op").needs_newer && by("future-op").newer_because[0].contains("teleport")
        );
        assert!(!by("api-number-only").needs_newer, "the api number is not a gate");
        assert!(!by("glued-name").needs_newer, "letters of the next string are not an operation");
    }

    #[test]
    fn a_bad_catalogue_file_is_a_problem_and_the_others_are_listed() {
        let dir = tempfile::tempdir().unwrap();
        let spec = catalog_repo(dir.path(), &[("1.0.0", false)]);
        fs::write(dir.path().join("catalog/broken.json"), "{ nope").unwrap();
        fs::write(
            dir.path().join("catalog/plain.json"),
            r#"{"name":"plain","releases":[{"version":"1","url":"http://x/y.zip","sha256":"abc"}]}"#,
        )
        .unwrap();
        let (entries, problems) = scan(dir.path(), &spec);
        assert_eq!(entries.len(), 1);
        assert_eq!(problems.len(), 2, "{problems:?}");
    }

    #[test]
    fn installing_from_the_catalogue_downloads_the_zip_checks_it_and_remembers_it() {
        let dir = tempfile::tempdir().unwrap();
        let spec = catalog_repo(dir.path(), &[("1.0.0", false)]);
        let (entries, _) = scan(dir.path(), &spec);
        let plugins = dir.path().join("installed");
        let mut lock = Lock::load(&dir.path().join("lock.json")).unwrap();
        let plugin = install(&entries[0], &plugins, &mut lock, InstallOptions::default()).unwrap();
        assert_eq!(plugin.manifest.version, "1.0.0");
        let origin = lock.get("hello").unwrap();
        assert!(origin.zip.as_ref().unwrap().url.starts_with("file://"));
        assert_eq!(origin.url, spec.url);
        // The same entry with a wrong promise is refused and changes nothing.
        let mut lying = entries[0].clone();
        lying.zip_sha256 = Some("0".repeat(64));
        fs::remove_dir_all(plugins.join("hello")).unwrap();
        let error = install(&lying, &plugins, &mut lock, InstallOptions::default())
            .unwrap_err()
            .to_string();
        assert!(error.contains("does not match the catalogue"), "{error}");
        assert!(!plugins.join("hello").exists());
    }

    #[test]
    fn an_update_finds_the_newer_release_in_the_catalogue() {
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join("cache");
        let spec = catalog_repo(dir.path(), &[("1.0.0", false)]);
        let (entries, _) = scan(dir.path(), &spec);
        let plugins = dir.path().join("installed");
        let mut lock = Lock::load(&dir.path().join("lock.json")).unwrap();
        install(&entries[0], &plugins, &mut lock, InstallOptions::default()).unwrap();
        // The cache holds today's catalogue: nothing newer.
        fs::create_dir_all(&cache).unwrap();
        let write_cache = |entries: Vec<Entry>| {
            let cached = Cache { fetched_at: now(), commit: "c".into(), entries };
            fs::write(cache_file(&cache, &spec), serde_json::to_string(&cached).unwrap()).unwrap();
        };
        write_cache(entries.clone());
        let specs = std::slice::from_ref(&spec);
        // `update` refreshes first; the unreachable repository falls back to the cache.
        assert!(matches!(
            update("hello", &cache, specs, &plugins, &mut lock).unwrap(),
            Updated::Current { .. }
        ));
        // A newer release appears in the catalogue.
        let newer_dir = tempfile::tempdir().unwrap();
        let newer_spec = catalog_repo(newer_dir.path(), &[("1.1.0", false), ("1.0.0", false)]);
        let (newer, _) = scan(newer_dir.path(), &newer_spec);
        write_cache(newer);
        match update("hello", &cache, specs, &plugins, &mut lock).unwrap() {
            Updated::Newer { plugin, from } => {
                assert_eq!((from.as_str(), plugin.manifest.version.as_str()), ("1.0.0", "1.1.0"));
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(lock.get("hello").unwrap().version, "1.1.0");
    }

    #[test]
    fn the_installer_proposes_the_plugin_that_provides_a_required_function() {
        let dir = tempfile::tempdir().unwrap();
        let mut provider = entry("text-tools", "https://x/y.git", true);
        provider.provides = vec!["text.stats".into()];
        let other = entry("other", "https://x/y.git", true);
        let entries = [other, provider];
        let plugins = dir.path().join("plugins");
        let missing =
            missing_providers(&["text.stats".into(), "nothing.here".into()], &entries, &plugins);
        assert_eq!(missing[0].providers, ["text-tools"]);
        assert!(missing[1].providers.is_empty());
        // Once a plugin that provides it is installed, nothing is missing.
        let folder = plugins.join("have");
        fs::create_dir_all(&folder).unwrap();
        fs::write(
            folder.join("plugin.json"),
            r#"{"name":"have","version":"1","apis":[{"name":"text.stats"}]}"#,
        )
        .unwrap();
        fs::write(folder.join("main.rhai"), "reply(1);").unwrap();
        let missing = missing_providers(&["text.*".into()], &entries, &plugins);
        assert!(missing.is_empty(), "{missing:?}");
    }

    #[test]
    fn a_name_installed_from_another_origin_is_noticed() {
        let dir = tempfile::tempdir().unwrap();
        let spec = catalog_repo(dir.path(), &[("1.0.0", false)]);
        let (entries, _) = scan(dir.path(), &spec);
        let plugins = dir.path().join("installed");
        let mut lock = Lock::load(&dir.path().join("lock.json")).unwrap();
        assert_eq!(other_origin(&entries[0], &lock, &plugins), None, "nothing installed yet");
        install(&entries[0], &plugins, &mut lock, InstallOptions::default()).unwrap();
        assert_eq!(other_origin(&entries[0], &lock, &plugins), None, "the same origin");
        let mut elsewhere = entries[0].clone();
        elsewhere.listed_in = "https://someone.else/plugins.git".into();
        assert!(other_origin(&elsewhere, &lock, &plugins).is_some());
    }

    #[test]
    fn the_official_slot_can_be_pointed_somewhere_else() {
        assert_eq!(RepositorySpec::official_at(None).url, OFFICIAL_URL);
        assert_eq!(RepositorySpec::official_at(Some("  ")).url, OFFICIAL_URL);
        // The address of before 0.8.11 means the official one.
        assert_eq!(
            RepositorySpec::official_at(Some("https://github.com/dbuffoni/Pairnox.git")).url,
            OFFICIAL_URL
        );
        let old = RepositorySpec::new("https://github.com/dbuffoni/Pairnox", None);
        let other = RepositorySpec::new("https://other/x.git", None);
        let list = repositories(true, None, &[old.clone(), other.clone()]);
        assert_eq!(list.len(), 2);
        assert!(list[0].is_official() && list[0].url == OFFICIAL_URL && list[1].url == other.url);
        let list = repositories(false, None, &[old]);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].url, OFFICIAL_URL);
        let custom = RepositorySpec::official_at(Some("github:me/mine#v2"));
        assert!(custom.is_official());
        assert_eq!(custom.label(), "https://github.com/me/mine.git#v2");
        let list = repositories(true, Some("github:me/mine"), &[]);
        assert!(list[0].is_official() && list[0].url.contains("me/mine"));
        assert!(repositories(false, Some("github:me/mine"), &[]).is_empty());
    }
}
