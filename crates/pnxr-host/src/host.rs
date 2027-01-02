//! The operations of the API, once. See the crate documentation.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, UNIX_EPOCH};

use serde_json::json;

use pnxr_ops::ConflictPolicy;
use pnxr_transfer::{
    JobOptions, JobSpec, JobState, Journal, ManagerOptions, PackSpec, TransferManager,
};
use pnxr_vfs::{
    Entry, EntryKind, Provider, ProviderRegistry, VfsError, VfsPath, WriteOptions, collect_listing,
};
use serde::Serialize;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use crate::permissions::{Access, Permissions};
use crate::ui::{Ui, UiRequest};

/// Largest file `read_text` reads: scripts that need more should copy.
pub const READ_TEXT_LIMIT: u64 = 256 * 1024 * 1024;
/// The most a `read_bytes` range may return.
pub const READ_RANGE_LIMIT: u64 = 16 * 1024 * 1024;
/// The chunk `hash` reads at a time (the stop flag is checked between chunks).
const HASH_CHUNK: usize = 1024 * 1024;

/// Checks a script's `offset` and `length` (negative values are errors).
fn range_of(offset: i64, length: Option<i64>) -> Result<(u64, Option<u64>), HostError> {
    let bad =
        |what: &str| HostError::new("InvalidArgument", format!("{what} must not be negative"));
    let offset = u64::try_from(offset).map_err(|_| bad("offset"))?;
    let length = length.map(|n| u64::try_from(n).map_err(|_| bad("length"))).transpose()?;
    Ok((offset, length))
}

/// Largest output kept from a program; the rest is dropped.
const RUN_OUTPUT_LIMIT: usize = 16 * 1024 * 1024;

/// Receives what the script prints.
pub type Output = Arc<dyn Fn(&str) + Send + Sync>;

/// Set to stop a script: every operation and every step of the engine
/// looks at it.
pub type StopSignal = Arc<AtomicBool>;

/// An operation failed. `code` is one of the stable codes of the spec
/// (`PermissionDenied`, `NotFound`, `Conflict`, `WrongKind`, `Unsupported`,
/// `InvalidArgument`, `Cancelled`, `Failed`).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct HostError {
    /// The code, for scripts to match on.
    pub code: &'static str,
    /// What went wrong, for people.
    pub message: String,
}

impl HostError {
    /// An error with `code`.
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        HostError { code, message: message.into() }
    }
}

/// The stable error code for a provider error.
pub fn error_code(error: &VfsError) -> &'static str {
    match error {
        VfsError::NotFound(_) => "NotFound",
        VfsError::AlreadyExists(_) | VfsError::DirectoryNotEmpty(_) => "Conflict",
        VfsError::PermissionDenied(_) => "PermissionDenied",
        VfsError::NotADirectory(_) | VfsError::IsADirectory(_) => "WrongKind",
        VfsError::Unsupported { .. } | VfsError::UnknownScheme(_) => "Unsupported",
        VfsError::InvalidPath { .. } => "InvalidArgument",
        VfsError::Cancelled => "Cancelled",
        _ => "Failed",
    }
}

fn vfs_error(error: VfsError) -> HostError {
    HostError::new(error_code(&error), error.to_string())
}

/// An entry as scripts see it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EntryInfo {
    /// The last component.
    pub name: String,
    /// The whole location, local paths as plain paths.
    pub path: String,
    /// `file`, `dir`, `symlink` or `other`.
    pub kind: &'static str,
    /// Size in bytes.
    pub size: i64,
    /// Modification time, milliseconds since 1970.
    pub modified: Option<i64>,
}

impl EntryInfo {
    fn new(entry: &Entry, path: &VfsPath) -> Self {
        EntryInfo {
            name: entry.name.clone(),
            path: display(path),
            kind: match entry.kind {
                EntryKind::File => "file",
                EntryKind::Directory => "dir",
                EntryKind::Symlink => "symlink",
                EntryKind::Other => "other",
            },
            size: entry.size as i64,
            modified: entry
                .modified
                .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                .map(|age| age.as_millis() as i64),
        }
    }
}

/// What a job reports, the same for every kind (`copy`, `move`, `job`).
/// Counts are of files (and links): folders are created as needed and not
/// counted.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct JobReport {
    /// Items done: files copied, moved or deleted; members packed.
    pub done: usize,
    /// Items skipped by the conflict policy.
    pub skipped: usize,
    /// What failed, one line each.
    pub failed: Vec<String>,
    /// Bytes written.
    pub bytes: i64,
}

/// What `copy` and `move` report (the report of any job).
pub type CopyReport = JobReport;

impl From<pnxr_transfer::JobReport> for JobReport {
    fn from(report: pnxr_transfer::JobReport) -> Self {
        JobReport {
            done: report.done,
            skipped: report.skipped,
            failed: report.failed,
            bytes: i64::try_from(report.bytes).unwrap_or(i64::MAX),
        }
    }
}

/// What `run` reports.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RunReport {
    /// The exit code (-1 when killed by a signal).
    pub code: i32,
    /// Standard output.
    pub stdout: String,
    /// Standard error.
    pub stderr: String,
}

/// Where a plugin command was started: `context` in the script.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Invocation {
    /// The command's id from the manifest.
    pub command: String,
    /// The folder of the active panel.
    pub panel: Option<String>,
    /// The folder of the other panel.
    pub other: Option<String>,
    /// The selected (or current) entries of the active panel.
    pub selection: Vec<String>,
    /// Whether the program that started the command can show a list of
    /// results (`show_results`); the window and the terminal can.
    pub results: bool,
    /// For a handler: what started it (`{ "on": "folder-changed", "path": .. }`).
    pub event: Option<serde_json::Value>,
    /// For a function the plugin provides: the call it answers
    /// (`context.api`: `name`, `args`).
    pub api: Option<ApiCall>,
}

/// A call of a function a plugin provides, as the provider sees it.
#[derive(Debug, Clone, Serialize)]
pub struct ApiCall {
    /// The function, `namespace.name`.
    pub name: String,
    /// The arguments of the call.
    pub args: Vec<serde_json::Value>,
    /// How many calls are nested above this one (0 for a call from a command).
    pub depth: u32,
}

/// Answers calls of functions that plugins provide. `caller` is what the
/// calling script may touch: the provider may touch only what both may.
pub trait Apis: Send + Sync {
    /// Runs the function `name` (it may end with `@version`) and returns
    /// its reply. `depth` is the depth of the new call.
    fn call(
        &self,
        name: &str,
        args: Vec<serde_json::Value>,
        caller: &Permissions,
        depth: u32,
    ) -> Result<serde_json::Value, HostError>;
}

/// Where the function being run puts its answer.
pub type ReplySlot = Arc<std::sync::Mutex<Option<serde_json::Value>>>;

impl Invocation {
    /// The context of `command` run with these panels and selection.
    pub fn new(
        command: &str,
        panel: Option<&VfsPath>,
        other: Option<&VfsPath>,
        selection: &[VfsPath],
    ) -> Self {
        Invocation {
            command: command.to_owned(),
            panel: panel.map(display),
            other: other.map(display),
            selection: selection.iter().map(display).collect(),
            results: std::env::var_os("PNXR_RESULTS").is_some_and(|v| v == "1"),
            event: None,
            api: None,
        }
    }
}

pub use pnxr_transfer::JobKind;

/// A job a script asks for: any kind, one description.
#[derive(Debug, Clone)]
pub struct JobRequest {
    /// What to do.
    pub kind: JobKind,
    /// What to work on (for an unpack: the archive).
    pub sources: Vec<VfsPath>,
    /// Where to (a folder; the archive file for a pack). Unused by deletes.
    pub destination: Option<VfsPath>,
    /// What to do when something is already there. The queue may be more
    /// cautious than this, never less (the user's setting wins).
    pub conflict: ConflictPolicy,
    /// For deletes: to the trash where there is one.
    pub trash: bool,
    /// For packs: the format and level.
    pub pack: Option<(pnxr_archive::ArchiveFormat, u32)>,
    /// The password of an encrypted pack or of a protected archive.
    pub password: Option<String>,
}

impl JobRequest {
    /// The queue's description of the job.
    pub fn spec(&self) -> JobSpec {
        let options =
            JobOptions { conflict: self.conflict, trash: self.trash, ..JobOptions::default() };
        let mut spec =
            JobSpec::new(self.kind, self.sources.clone(), self.destination.clone(), options);
        spec.pack = self.pack.map(|(format, level)| PackSpec {
            format,
            level,
            encrypted: self.password.is_some() && self.kind == JobKind::Pack,
        });
        spec.immediate = self.kind == JobKind::Delete && self.trash;
        spec
    }
}

/// Runs the bulk operations of a script as jobs of the program's queue, so
/// that they show in the jobs window with their progress (and can be
/// paused or cancelled there). The call waits for the job to end.
pub trait Jobs: Send + Sync {
    /// Queues the job and waits for it.
    fn run(&self, request: JobRequest) -> Result<JobReport, HostError>;
}

/// Runs a job on a queue of its own, for programs that have no jobs window
/// (the command line, tests): the same planning and executing as the
/// program's queue, one job at a time.
fn run_on_private_queue(
    registry: Arc<ProviderRegistry>,
    request: JobRequest,
) -> Result<JobReport, HostError> {
    block(async move {
        let failed = |e: pnxr_transfer::JournalError| HostError::new("Failed", e.to_string());
        let manager = TransferManager::new(
            registry,
            Journal::open_in_memory().map_err(failed)?,
            ManagerOptions { max_concurrent_jobs: 1, ..ManagerOptions::default() },
        )
        .map_err(failed)?;
        let id = manager.submit_with_password(request.spec(), request.password).map_err(failed)?;
        manager.run_until_idle().await;
        let job = manager.job(id).map_err(failed)?;
        let report = manager.report(id).map_err(failed)?;
        match job.state {
            JobState::Cancelled => Err(HostError::new("Cancelled", "the job was cancelled")),
            _ => Ok(report.into()),
        }
    })
}

/// What a [`Host`] is made of.
pub struct HostOptions {
    /// Providers for every location the script names.
    pub registry: Arc<ProviderRegistry>,
    /// The folder relative paths start from.
    pub base: PathBuf,
    /// What the script may touch.
    pub permissions: Permissions,
    /// The arguments (`args`).
    pub args: Vec<String>,
    /// Receives `print` output, one call per print.
    pub output: Output,
    /// For a plugin command: where it was started (`context`).
    pub invocation: Option<Invocation>,
    /// Shows dialogs. `None`: dialogs fail with `Unsupported`.
    pub ui: Option<Arc<dyn Ui>>,
    /// Runs copy, move and delete as jobs of the queue. `None`: they run
    /// at once, with the same engine.
    pub jobs: Option<Arc<dyn Jobs>>,
    /// The file the plugin's own store is kept in. `None`: no store.
    pub store: Option<PathBuf>,
    /// Stops the script when set.
    pub stop: StopSignal,
    /// Answers `call_api`. `None`: it fails with `Unsupported`.
    pub apis: Option<Arc<dyn Apis>>,
    /// Where `reply` puts its value.
    pub reply: ReplySlot,
}

/// The operations of the API for one running script or plugin.
pub struct Host {
    registry: Arc<ProviderRegistry>,
    base: PathBuf,
    permissions: Permissions,
    args: Vec<String>,
    output: Output,
    invocation: Option<Invocation>,
    ui: Option<Arc<dyn Ui>>,
    jobs: Option<Arc<dyn Jobs>>,
    store: Option<PathBuf>,
    stop: StopSignal,
    apis: Option<Arc<dyn Apis>>,
    reply: ReplySlot,
}

/// A location as a script writes it: local paths stay plain paths.
pub fn display(path: &VfsPath) -> String {
    if path.scheme() == "file" && path.container().is_none() {
        // Windows paths are kept as `C:/dir`, which every function here
        // and Windows itself read back.
        let text = path.path();
        match text.strip_prefix('/') {
            Some(rest) if is_drive(rest) => rest.to_owned(),
            _ => text.to_owned(),
        }
    } else {
        path.to_string()
    }
}

/// `C:` or `C:/...`: a Windows drive.
fn is_drive(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() >= 2
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && bytes.get(2).is_none_or(|b| *b == b'/' || *b == b'\\')
}

/// Resolves `text` (a URI, an absolute path, or a path relative to `base`).
fn resolve(base: &Path, text: &str) -> Result<VfsPath, HostError> {
    let parsed = if text.contains("://") {
        VfsPath::parse(text)
    } else if cfg!(windows) && (is_drive(text) || text.strip_prefix('/').is_some_and(is_drive)) {
        // A drive path is absolute even where `Path` does not know drives.
        VfsPath::from_local(text.trim_start_matches('/'))
    } else {
        VfsPath::from_local(base.join(text))
    };
    parsed.map_err(|e| HostError::new("InvalidArgument", e.to_string()))
}

/// Resolves names to public addresses only: a plugin can never reach the
/// user's own machine or network, even through a name that points there.
struct PublicOnly {
    /// Tests only: the local machine is fine.
    local: bool,
}

fn is_public(address: &std::net::IpAddr) -> bool {
    use std::net::IpAddr;
    match address {
        IpAddr::V4(a) => {
            !(a.is_loopback()
                || a.is_private()
                || a.is_link_local()
                || a.is_unspecified()
                || a.is_broadcast()
                || a.octets()[0] == 0
                || (a.octets()[0] == 100 && (64..128).contains(&a.octets()[1])))
        }
        IpAddr::V6(a) => {
            !(a.is_loopback()
                || a.is_unspecified()
                || (a.segments()[0] & 0xfe00) == 0xfc00
                || (a.segments()[0] & 0xffc0) == 0xfe80
                || a.to_ipv4_mapped().is_some_and(|v4| !is_public(&IpAddr::V4(v4))))
        }
    }
}

impl reqwest::dns::Resolve for PublicOnly {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        let local = self.local;
        Box::pin(async move {
            let found: Vec<std::net::SocketAddr> =
                tokio::net::lookup_host((name.as_str(), 0)).await?.collect();
            let public: Vec<std::net::SocketAddr> =
                found.into_iter().filter(|a| local || is_public(&a.ip())).collect();
            if public.is_empty() {
                let error: Box<dyn std::error::Error + Send + Sync> =
                    format!("{}: this name does not lead to a public address", name.as_str())
                        .into();
                return Err(error);
            }
            Ok(Box::new(public.into_iter()) as reqwest::dns::Addrs)
        })
    }
}

/// The runtime that drives the work of the synchronous functions.
fn runtime() -> &'static tokio::runtime::Runtime {
    static RUNTIME: std::sync::OnceLock<tokio::runtime::Runtime> = std::sync::OnceLock::new();
    RUNTIME.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            // Pictures are decoded on these threads, and the decoders recurse
            // deeply in debug builds (Windows threads start with 1 MiB).
            .thread_stack_size(64 * 1024 * 1024)
            .worker_threads(2)
            .thread_name("pnxr-host-io")
            .enable_all()
            .build()
            .expect("the runtime of the host")
    })
}

/// The most a fetched answer may hold.
const FETCH_LIMIT: usize = 5 * 1024 * 1024;
/// The most a plugin's store may hold.
const STORE_LIMIT: usize = 1024 * 1024;

/// Runs `work` on [`runtime`] and waits for it.
fn block<T: Send + 'static>(work: impl std::future::Future<Output = T> + Send + 'static) -> T {
    let (sender, receiver) = std::sync::mpsc::channel();
    runtime().spawn(async move {
        let _ = sender.send(work.await);
    });
    receiver.recv().expect("the runtime of the host stopped")
}

async fn provider_of(
    registry: &ProviderRegistry,
    path: &VfsPath,
) -> Result<Arc<dyn Provider>, HostError> {
    registry.provider_for(path).await.map_err(vfs_error)
}

/// A conflict policy by its name in the API.
pub fn conflict_policy(name: &str) -> Result<ConflictPolicy, HostError> {
    Ok(match name {
        "fail" => ConflictPolicy::Fail,
        "overwrite" => ConflictPolicy::Overwrite,
        "overwrite-if-newer" => ConflictPolicy::OverwriteIfNewer,
        "overwrite-if-different-size" => ConflictPolicy::OverwriteIfDifferentSize,
        "skip" => ConflictPolicy::Skip,
        "keep-both" => ConflictPolicy::KeepBoth,
        _ => {
            return Err(HostError::new(
                "InvalidArgument",
                format!("unknown conflict policy {name:?}"),
            ));
        }
    })
}

/// Joins path parts with `/` (`join`).
pub fn join(parts: &[&str]) -> String {
    let mut out = String::new();
    let mut first = true;
    for part in parts.iter().filter(|p| !p.is_empty()) {
        if first {
            out.push_str(part.trim_end_matches('/'));
            first = false;
        } else {
            out.push('/');
            out.push_str(part.trim_matches('/'));
        }
    }
    if out.is_empty() { "/".into() } else { out }
}

/// The scheme of an archive file's name: `.zip`, `.tar`, `.tgz`,
/// `.tar.gz`..., `.7z`, `.rar`, `.gz`, `.xz`, `.bz2`, `.zst`.
fn archive_scheme(archive: &str) -> Result<&'static str, HostError> {
    let lower = archive.to_ascii_lowercase();
    let scheme = if lower.ends_with(".zip") {
        "zip"
    } else if [".tar", ".tgz", ".tar.gz", ".tar.xz", ".txz", ".tar.bz2", ".tbz2", ".tar.zst"]
        .iter()
        .any(|ext| lower.ends_with(ext))
    {
        "tar"
    } else if lower.ends_with(".7z") {
        "7z"
    } else if lower.ends_with(".rar") {
        "rar"
    } else if lower.ends_with(".gz") {
        "gz"
    } else if lower.ends_with(".xz") {
        "xz"
    } else if lower.ends_with(".bz2") {
        "bz2"
    } else if lower.ends_with(".zst") {
        "zst"
    } else {
        return Err(HostError::new(
            "InvalidArgument",
            format!(
                "{archive:?} is not an archive file name (zip, tar, tgz, 7z, rar, gz, xz, bz2, zst)"
            ),
        ));
    };
    Ok(scheme)
}

/// The last component of a path (`basename`).
pub fn basename(path: &str) -> String {
    path.trim_end_matches('/').rsplit('/').next().unwrap_or_default().to_owned()
}

/// Everything but the last component (`dirname`).
pub fn dirname(path: &str) -> String {
    let trimmed = path.trim_end_matches('/');
    match trimmed.rfind('/') {
        None => ".".into(),
        Some(0) => "/".into(),
        Some(at) => trimmed[..at].to_owned(),
    }
}

impl Host {
    /// A host for one run.
    pub fn new(options: HostOptions) -> Self {
        Host {
            registry: options.registry,
            base: options.base,
            permissions: options.permissions,
            args: options.args,
            output: options.output,
            invocation: options.invocation,
            ui: options.ui,
            jobs: options.jobs,
            store: options.store,
            stop: options.stop,
            apis: options.apis,
            reply: options.reply,
        }
    }

    /// `call_api`: runs a function another plugin provides.
    pub fn call_api(
        &self,
        name: &str,
        args: Vec<serde_json::Value>,
    ) -> Result<serde_json::Value, HostError> {
        self.check_stop()?;
        let invalid = |m: String| HostError::new("InvalidArgument", m);
        let (plain, _) = pnxr_api::split_call(name).map_err(invalid)?;
        if !pnxr_api::valid_function_name(plain) {
            return Err(invalid(format!("{plain:?}: a function is named namespace.name")));
        }
        self.permissions.check_api(plain).map_err(|e| HostError::new("PermissionDenied", e))?;
        let Some(apis) = &self.apis else {
            return Err(HostError::new("Unsupported", "this program cannot call plugin functions"));
        };
        let depth = self.invocation.as_ref().and_then(|i| i.api.as_ref()).map_or(0, |c| c.depth);
        if depth + 1 > pnxr_api::MAX_API_DEPTH {
            return Err(HostError::new(
                "Failed",
                format!(
                    "{plain}: functions call functions more than {} deep",
                    pnxr_api::MAX_API_DEPTH
                ),
            ));
        }
        apis.call(name, args, &self.permissions, depth + 1)
    }

    /// `reply`: the answer of the function being run.
    pub fn reply(&self, value: serde_json::Value) -> Result<(), HostError> {
        *self.reply.lock().unwrap_or_else(|e| e.into_inner()) = Some(value);
        Ok(())
    }

    /// The signal that stops this run.
    pub fn stop_signal(&self) -> &StopSignal {
        &self.stop
    }

    /// Fails with `Cancelled` when the user stopped the script.
    pub fn check_stop(&self) -> Result<(), HostError> {
        if self.stop.load(Ordering::Relaxed) {
            Err(HostError::new("Cancelled", "the script was stopped"))
        } else {
            Ok(())
        }
    }

    /// The version of the program.
    pub fn version(&self) -> &'static str {
        env!("CARGO_PKG_VERSION")
    }

    /// The version of the API.
    pub fn api_version(&self) -> u32 {
        pnxr_api::version()
    }

    /// The arguments of the run.
    pub fn args(&self) -> &[String] {
        &self.args
    }

    /// Where the command was started, if it is a plugin command.
    pub fn context(&self) -> Option<&Invocation> {
        self.invocation.as_ref()
    }

    /// The folder relative paths start from.
    pub fn base(&self) -> &Path {
        &self.base
    }

    /// `print`.
    pub fn print(&self, text: &str) {
        (self.output)(text);
    }

    fn locate(
        &self,
        text: &str,
        access: Access,
    ) -> Result<(Arc<ProviderRegistry>, VfsPath), HostError> {
        self.check_stop()?;
        let path = resolve(&self.base, text)?;
        self.permissions.check(&path, access).map_err(|e| HostError::new("PermissionDenied", e))?;
        Ok((self.registry.clone(), path))
    }

    /// `list`: the entries of a folder, without `.` and `..`.
    pub fn list(&self, path: &str) -> Result<Vec<EntryInfo>, HostError> {
        let (registry, path) = self.locate(path, Access::Read)?;
        block(async move {
            let provider = provider_of(&registry, &path).await?;
            let entries = collect_listing(provider.as_ref(), &path).await.map_err(vfs_error)?;
            Ok(entries.iter().map(|e| EntryInfo::new(e, &path.join(&e.name))).collect())
        })
    }

    /// `stat`: details of one entry.
    pub fn stat(&self, path: &str) -> Result<EntryInfo, HostError> {
        let (registry, path) = self.locate(path, Access::Read)?;
        block(async move {
            let provider = provider_of(&registry, &path).await?;
            let entry = provider.stat(&path).await.map_err(vfs_error)?;
            Ok(EntryInfo::new(&entry, &path))
        })
    }

    /// `exists`.
    pub fn exists(&self, path: &str) -> Result<bool, HostError> {
        let (registry, path) = self.locate(path, Access::Read)?;
        block(async move {
            let provider = provider_of(&registry, &path).await?;
            match provider.stat(&path).await {
                Ok(_) => Ok(true),
                Err(VfsError::NotFound(_)) => Ok(false),
                Err(e) => Err(vfs_error(e)),
            }
        })
    }

    /// `read_text`: a whole file as UTF-8 text.
    pub fn read_text(&self, path: &str) -> Result<String, HostError> {
        let data = self.read_limited(path, READ_TEXT_LIMIT)?.ok_or_else(|| {
            HostError::new("Failed", format!("{path}: too large for read_text; use copy"))
        })?;
        String::from_utf8(data)
            .map_err(|_| HostError::new("InvalidArgument", format!("{path}: not UTF-8 text")))
    }

    /// `read_bytes`: a whole file.
    pub fn read_bytes(&self, path: &str) -> Result<Vec<u8>, HostError> {
        self.read_limited(path, READ_TEXT_LIMIT)?.ok_or_else(|| {
            HostError::new("Failed", format!("{path}: too large for read_bytes; use copy"))
        })
    }

    /// `read_bytes` with a range: at most `length` bytes from `offset`
    /// (`None` = up to the end). Reading past the end gives the bytes that
    /// exist. A range is at most [`READ_RANGE_LIMIT`] bytes.
    pub fn read_range(
        &self,
        path: &str,
        offset: i64,
        length: Option<i64>,
    ) -> Result<Vec<u8>, HostError> {
        let (offset, length) = range_of(offset, length)?;
        if length.is_some_and(|n| n > READ_RANGE_LIMIT) {
            return Err(HostError::new(
                "InvalidArgument",
                format!("{path}: a range is at most {} MiB", READ_RANGE_LIMIT >> 20),
            ));
        }
        let wanted = length.unwrap_or(READ_RANGE_LIMIT);
        let (registry, path) = self.locate(path, Access::Read)?;
        let data = block(async move {
            let provider = provider_of(&registry, &path).await?;
            let reader = provider.read(&path, offset).await.map_err(vfs_error)?;
            let mut data = Vec::new();
            // One byte more than asked tells a range without `length` that
            // runs past the cap.
            reader
                .take(wanted + 1)
                .read_to_end(&mut data)
                .await
                .map_err(|e| vfs_error(VfsError::from_io(&path, e)))?;
            Ok(data)
        })?;
        if data.len() as u64 > wanted {
            if length.is_some() {
                let mut data = data;
                data.truncate(wanted as usize);
                return Ok(data);
            }
            return Err(HostError::new(
                "InvalidArgument",
                format!(
                    "the rest of the file is over {} MiB: pass a length",
                    READ_RANGE_LIMIT >> 20
                ),
            ));
        }
        Ok(data)
    }

    /// `hash`: the lowercase hex digest of a file (or of a range of it),
    /// streamed in chunks so the memory stays constant, local or remote.
    /// The stop flag is checked between chunks.
    pub fn hash(
        &self,
        path: &str,
        algorithm: Option<&str>,
        offset: i64,
        length: Option<i64>,
    ) -> Result<String, HostError> {
        let name = algorithm.unwrap_or("blake3");
        let algorithm = pnxr_hash::parse_algorithm(name).ok_or_else(|| {
            HostError::new(
                "InvalidArgument",
                format!("unknown hash algorithm {name:?}: use blake3, xxh3 or sha256"),
            )
        })?;
        let (offset, length) = range_of(offset, length)?;
        let (registry, path) = self.locate(path, Access::Read)?;
        self.check_stop()?;
        let stop = self.stop.clone();
        block(async move {
            let provider = provider_of(&registry, &path).await?;
            let reader = provider.read(&path, offset).await.map_err(vfs_error)?;
            let mut reader = reader.take(length.unwrap_or(u64::MAX));
            let mut hasher = pnxr_hash::Hasher::new(algorithm);
            let mut buf = vec![0u8; HASH_CHUNK];
            loop {
                if stop.load(Ordering::Relaxed) {
                    return Err(HostError::new("Cancelled", "the script was stopped"));
                }
                let n = reader
                    .read(&mut buf)
                    .await
                    .map_err(|e| vfs_error(VfsError::from_io(&path, e)))?;
                if n == 0 {
                    break;
                }
                hasher.update(&buf[..n]);
            }
            Ok(hasher.finish_hex())
        })
    }

    /// The content of a file, or `None` when it is bigger than `limit`.
    fn read_limited(&self, path: &str, limit: u64) -> Result<Option<Vec<u8>>, HostError> {
        let (registry, path) = self.locate(path, Access::Read)?;
        block(async move {
            let provider = provider_of(&registry, &path).await?;
            let reader = provider.read(&path, 0).await.map_err(vfs_error)?;
            let mut data = Vec::new();
            let mut limited = reader.take(limit + 1);
            limited
                .read_to_end(&mut data)
                .await
                .map_err(|e| vfs_error(VfsError::from_io(&path, e)))?;
            Ok((data.len() as u64 <= limit).then_some(data))
        })
    }

    /// `write_text`.
    pub fn write_text(&self, path: &str, text: &str) -> Result<(), HostError> {
        self.write_bytes(path, text.as_bytes().to_vec())
    }

    /// `write_bytes`.
    pub fn write_bytes(&self, path: &str, bytes: Vec<u8>) -> Result<(), HostError> {
        let (registry, path) = self.locate(path, Access::Write)?;
        block(async move {
            let provider = provider_of(&registry, &path).await?;
            let options =
                WriteOptions { size_hint: Some(bytes.len() as u64), ..WriteOptions::truncate() };
            let mut sink = provider.write(&path, options).await.map_err(vfs_error)?;
            let io = |e| vfs_error(VfsError::from_io(&path, e));
            sink.write_all(&bytes).await.map_err(io)?;
            sink.shutdown().await.map_err(io)
        })
    }

    /// `mkdir`.
    pub fn mkdir(&self, path: &str) -> Result<(), HostError> {
        let (registry, path) = self.locate(path, Access::Write)?;
        block(async move {
            let provider = provider_of(&registry, &path).await?;
            provider.create_dir(&path).await.map_err(vfs_error)
        })
    }

    /// `rename`: within one location.
    pub fn rename(&self, from: &str, to: &str) -> Result<(), HostError> {
        let (registry, from) = self.locate(from, Access::Write)?;
        let (_, to) = self.locate(to, Access::Write)?;
        block(async move {
            let provider = provider_of(&registry, &from).await?;
            if from.provider_key() != to.provider_key() {
                return Err(HostError::new(
                    "InvalidArgument",
                    format!("{from} and {to} are in different locations: use copy, then remove"),
                ));
            }
            provider.rename(&from, &to).await.map_err(vfs_error)
        })
    }

    /// `remove`: a file or an empty folder.
    pub fn remove(&self, path: &str) -> Result<(), HostError> {
        let (registry, path) = self.locate(path, Access::Write)?;
        block(async move {
            let provider = provider_of(&registry, &path).await?;
            let entry = provider.stat(&path).await.map_err(vfs_error)?;
            let removed = if entry.is_dir() {
                provider.remove_dir(&path).await
            } else {
                provider.remove_file(&path).await
            };
            removed.map_err(vfs_error)
        })
    }

    /// `copy`: files and folders into a folder, with the panels' engine.
    pub fn copy(
        &self,
        sources: &[String],
        destination: &str,
        conflict: &str,
    ) -> Result<CopyReport, HostError> {
        self.transfer(JobKind::Copy, sources, destination, conflict)
    }

    /// `move`: files and folders into a folder, across locations too.
    pub fn move_files(
        &self,
        sources: &[String],
        destination: &str,
        conflict: &str,
    ) -> Result<CopyReport, HostError> {
        self.transfer(JobKind::Move, sources, destination, conflict)
    }

    /// Copy or move, as a job.
    fn transfer(
        &self,
        kind: JobKind,
        sources: &[String],
        destination: &str,
        conflict: &str,
    ) -> Result<JobReport, HostError> {
        let conflict = conflict_policy(conflict)?;
        self.check_stop()?;
        let access = if kind == JobKind::Move { Access::Write } else { Access::Read };
        let mut paths = Vec::new();
        for source in sources {
            paths.push(self.locate(source, access)?.1);
        }
        let destination = self.locate(destination, Access::Write)?.1;
        self.run_job(JobRequest {
            kind,
            sources: paths,
            destination: Some(destination),
            conflict,
            trash: false,
            pack: None,
            password: None,
        })
    }

    /// The job on the program's queue when there is one, else on a queue of
    /// its own.
    fn run_job(&self, request: JobRequest) -> Result<JobReport, HostError> {
        match &self.jobs {
            Some(jobs) => jobs.run(request),
            None => run_on_private_queue(self.registry.clone(), request),
        }
    }

    /// `delete`: files and folders with everything below them, as a job.
    pub fn delete(&self, paths: &[String], trash: bool) -> Result<(), HostError> {
        self.check_stop()?;
        let mut located = Vec::new();
        for path in paths {
            located.push(self.locate(path, Access::Write)?.1);
        }
        let report = self.run_job(JobRequest {
            kind: JobKind::Delete,
            sources: located,
            destination: None,
            conflict: ConflictPolicy::Fail,
            trash,
            pack: None,
            password: None,
        })?;
        match report.failed.first() {
            Some(message) => Err(HostError::new("Failed", message.clone())),
            None => Ok(()),
        }
    }

    /// `archivePath`: the path that points inside the archive file `archive`
    /// (`zip://file:///tmp/a.zip!/docs`), by the file's name. It does not open it.
    pub fn archive_path(&self, archive: &str, inner: &str) -> Result<String, HostError> {
        let scheme = archive_scheme(archive)?;
        let container = resolve(&self.base, archive)?;
        let inner = inner.trim_start_matches('/');
        VfsPath::parse(&format!("{scheme}://{container}!/{inner}"))
            .map(|p| p.to_string())
            .map_err(|e| HostError::new("InvalidArgument", e.to_string()))
    }

    /// `pack`: files and folders into one archive; the archive is the
    /// destination of a `pack` job (`format` is guessed from its name).
    pub fn pack(
        &self,
        sources: &[String],
        archive: &str,
        options: &serde_json::Value,
    ) -> Result<JobReport, HostError> {
        let mut map = match options {
            serde_json::Value::Null => serde_json::Map::new(),
            serde_json::Value::Object(map) => map.clone(),
            _ => return Err(HostError::new("InvalidArgument", "the options must be a map")),
        };
        map.insert("sources".into(), serde_json::json!(sources));
        map.insert("destination".into(), serde_json::json!(archive));
        self.job("pack", &serde_json::Value::Object(map))
    }

    /// `unpack`: an archive into a folder.
    pub fn unpack(
        &self,
        archive: &str,
        destination: &str,
        options: &serde_json::Value,
    ) -> Result<JobReport, HostError> {
        let mut map = match options {
            serde_json::Value::Null => serde_json::Map::new(),
            serde_json::Value::Object(map) => map.clone(),
            _ => return Err(HostError::new("InvalidArgument", "the options must be a map")),
        };
        map.insert("sources".into(), serde_json::json!([archive]));
        map.insert("destination".into(), serde_json::json!(destination));
        self.job("unpack", &serde_json::Value::Object(map))
    }

    /// `job`: any job of the queue by its kind name (`copy`, `move`,
    /// `delete`, `pack`, `unpack`), described by a map.
    pub fn job(&self, kind: &str, args: &serde_json::Value) -> Result<JobReport, HostError> {
        self.check_stop()?;
        let invalid = |message: String| HostError::new("InvalidArgument", message);
        let kind = JobKind::parse(kind).ok_or_else(|| {
            invalid(format!("unknown job kind {kind:?}; use copy, move, delete, pack or unpack"))
        })?;
        let map =
            args.as_object().ok_or_else(|| invalid("the job arguments must be a map".into()))?;
        const KNOWN: [&str; 7] =
            ["sources", "destination", "conflict", "trash", "format", "level", "password"];
        if let Some(unknown) = map.keys().find(|key| !KNOWN.contains(&key.as_str())) {
            return Err(invalid(format!("unknown job argument {unknown:?}")));
        }
        let text = |key: &str| -> Result<Option<String>, HostError> {
            match map.get(key) {
                None | Some(serde_json::Value::Null) => Ok(None),
                Some(serde_json::Value::String(s)) => Ok(Some(s.clone())),
                Some(_) => Err(invalid(format!("{key} must be text"))),
            }
        };
        let sources: Vec<String> = match map.get("sources") {
            Some(serde_json::Value::Array(items)) => items
                .iter()
                .map(|item| {
                    item.as_str()
                        .map(str::to_owned)
                        .ok_or_else(|| invalid("sources must be a list of text".into()))
                })
                .collect::<Result<_, _>>()?,
            _ => return Err(invalid("sources must be a list of text".into())),
        };
        if sources.is_empty() || (kind == JobKind::Unpack && sources.len() != 1) {
            return Err(invalid(if kind == JobKind::Unpack {
                "unpack takes exactly one archive in sources".into()
            } else {
                "sources is empty".into()
            }));
        }
        let destination = text("destination")?;
        if kind.needs_destination() && destination.is_none() {
            return Err(invalid(format!("{} needs a destination", kind.name())));
        }
        let conflict = conflict_policy(&text("conflict")?.unwrap_or_else(|| "fail".into()))?;
        let trash = match map.get("trash") {
            None | Some(serde_json::Value::Null) => false,
            Some(serde_json::Value::Bool(b)) => *b,
            Some(_) => return Err(invalid("trash must be true or false".into())),
        };
        let password = text("password")?.filter(|p| !p.is_empty());
        let pack = if kind == JobKind::Pack {
            let format = match text("format")? {
                Some(name) => pnxr_archive::ArchiveFormat::parse(&name)
                    .ok_or_else(|| invalid(format!("unknown archive format {name:?}")))?,
                None => destination
                    .as_deref()
                    .and_then(|d| d.rsplit(['/', '\\']).next())
                    .and_then(pnxr_archive::ArchiveFormat::from_file_name)
                    .ok_or_else(|| {
                        invalid("cannot tell the archive format from the name; give format".into())
                    })?,
            };
            let level = match map.get("level") {
                None | Some(serde_json::Value::Null) => 6,
                Some(value) => value
                    .as_u64()
                    .filter(|l| (1..=9).contains(l))
                    .ok_or_else(|| invalid("level must be a number from 1 to 9".into()))?
                    as u32,
            };
            Some((format, level))
        } else {
            None
        };
        let (source_access, destination_access) = match kind {
            JobKind::Move | JobKind::Delete => (Access::Write, Access::Write),
            _ => (Access::Read, Access::Write),
        };
        let mut located = Vec::new();
        for source in &sources {
            located.push(self.locate(source, source_access)?.1);
        }
        let destination = match &destination {
            Some(d) if kind.needs_destination() => Some(self.locate(d, destination_access)?.1),
            _ => None,
        };
        self.run_job(JobRequest {
            kind,
            sources: located,
            destination,
            conflict,
            trash,
            pack,
            password,
        })
    }

    /// `run`: starts a program the plugin was granted, without a shell.
    pub fn run(
        &self,
        program: &str,
        args: &[String],
        cwd: Option<&str>,
    ) -> Result<RunReport, HostError> {
        self.check_stop()?;
        self.permissions.check_run(program).map_err(|e| HostError::new("PermissionDenied", e))?;
        let dir = match cwd {
            Some(text) => {
                self.locate(text, Access::Read)?.1.to_local_path().ok_or_else(|| {
                    HostError::new("InvalidArgument", "cwd must be a local folder")
                })?
            }
            None => self.base.clone(),
        };
        let (program, args) = (program.to_owned(), args.to_vec());
        block(async move {
            let mut command = tokio::process::Command::new(&program);
            pnxr_vfs::proc::hide_console(command.as_std_mut());
            let output = command
                .args(&args)
                .current_dir(dir)
                .stdin(std::process::Stdio::null())
                .kill_on_drop(true)
                .output()
                .await
                .map_err(|e| {
                    if e.kind() == std::io::ErrorKind::NotFound {
                        HostError::new(
                            "NotFound",
                            format!("{program} is not installed (not found on the PATH)"),
                        )
                    } else {
                        HostError::new("Failed", format!("cannot run {program}: {e}"))
                    }
                })?;
            let text = |bytes: &[u8]| {
                String::from_utf8_lossy(&bytes[..bytes.len().min(RUN_OUTPUT_LIMIT)]).into_owned()
            };
            Ok(RunReport {
                code: output.status.code().unwrap_or(-1),
                stdout: text(&output.stdout),
                stderr: text(&output.stderr),
            })
        })
    }

    /// `show_results`: hands a list of results to the interface (one line
    /// the window or the terminal turns into a list).
    pub fn show_results(&self, results: &serde_json::Value) -> Result<(), HostError> {
        if !results.is_object() {
            return Err(HostError::new("InvalidArgument", "results must be a map"));
        }
        self.print(&format!("\u{1e}pnxr-results {results}"));
        Ok(())
    }

    /// `fetch`: a web address from a host the plugin may reach.
    pub fn fetch(
        &self,
        url: &str,
        options: &serde_json::Value,
    ) -> Result<serde_json::Value, HostError> {
        self.check_stop()?;
        let parsed = reqwest::Url::parse(url)
            .map_err(|e| HostError::new("InvalidArgument", format!("{url}: {e}")))?;
        if !matches!(parsed.scheme(), "http" | "https") {
            return Err(HostError::new("InvalidArgument", format!("{url}: only http and https")));
        }
        let host = parsed.host_str().unwrap_or_default().to_owned();
        self.permissions.check_network(&host).map_err(|e| HostError::new("PermissionDenied", e))?;
        let permissions = self.permissions.clone();
        let local = permissions.local_network();
        let method = options.get("method").and_then(|m| m.as_str()).unwrap_or("GET").to_owned();
        let method = reqwest::Method::from_bytes(method.to_ascii_uppercase().as_bytes())
            .map_err(|_| HostError::new("InvalidArgument", format!("{method}: not a method")))?;
        let timeout =
            options.get("timeout").and_then(|t| t.as_f64()).unwrap_or(30.0).clamp(1.0, 120.0);
        let headers: Vec<(String, String)> = options
            .get("headers")
            .and_then(|h| h.as_object())
            .map(|h| {
                h.iter()
                    .map(|(k, v)| (k.clone(), v.as_str().unwrap_or_default().to_owned()))
                    .collect()
            })
            .unwrap_or_default();
        let body = options.get("body").and_then(|b| b.as_str()).map(str::to_owned);
        let url = parsed.to_string();
        block(async move {
            let _ = rustls::crypto::ring::default_provider().install_default();
            // A redirect to another host needs that host's permission too.
            let policy = reqwest::redirect::Policy::custom(move |attempt| {
                let allowed =
                    attempt.url().host_str().is_some_and(|h| permissions.check_network(h).is_ok());
                if attempt.previous().len() >= 5 || !allowed {
                    attempt.stop()
                } else {
                    attempt.follow()
                }
            });
            let client = reqwest::Client::builder()
                .redirect(policy)
                .dns_resolver(std::sync::Arc::new(PublicOnly { local }))
                .timeout(Duration::from_secs_f64(timeout))
                .user_agent(concat!("pairnox-plugin/", env!("CARGO_PKG_VERSION")))
                .build()
                .map_err(|e| HostError::new("Failed", e.to_string()))?;
            let mut request = client.request(method, &url);
            for (name, value) in headers {
                request = request.header(name, value);
            }
            if let Some(body) = body {
                request = request.body(body);
            }
            let mut response = request
                .send()
                .await
                .map_err(|e| HostError::new("Failed", format!("{url}: {e}")))?;
            let status = response.status().as_u16();
            let mut map = serde_json::Map::new();
            for (name, value) in response.headers() {
                map.insert(name.as_str().to_owned(), json!(value.to_str().unwrap_or_default()));
            }
            let mut bytes = Vec::new();
            while let Some(chunk) =
                response.chunk().await.map_err(|e| HostError::new("Failed", e.to_string()))?
            {
                bytes.extend_from_slice(&chunk);
                if bytes.len() > FETCH_LIMIT {
                    return Err(HostError::new("Failed", "the answer is bigger than 5 MiB"));
                }
            }
            Ok(json!({
                "status": status,
                "headers": map,
                "text": String::from_utf8_lossy(&bytes),
            }))
        })
    }

    fn store_file(&self) -> Result<&Path, HostError> {
        self.store.as_deref().ok_or_else(|| {
            HostError::new("Unsupported", "this run has no store (it is not a plugin)")
        })
    }

    fn read_store(&self) -> Result<serde_json::Map<String, serde_json::Value>, HostError> {
        let file = self.store_file()?;
        match std::fs::read_to_string(file) {
            Ok(text) => Ok(serde_json::from_str(&text).unwrap_or_default()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Default::default()),
            Err(e) => Err(HostError::new("Failed", format!("{}: {e}", file.display()))),
        }
    }

    fn write_store(
        &self,
        map: &serde_json::Map<String, serde_json::Value>,
    ) -> Result<(), HostError> {
        let file = self.store_file()?;
        let text =
            serde_json::to_string(map).map_err(|e| HostError::new("Failed", e.to_string()))?;
        if text.len() > STORE_LIMIT {
            return Err(HostError::new("Failed", "the store holds up to 1 MiB"));
        }
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent).map_err(|e| HostError::new("Failed", e.to_string()))?;
        }
        let temporary = file.with_extension("tmp");
        std::fs::write(&temporary, text)
            .and_then(|()| std::fs::rename(&temporary, file))
            .map_err(|e| HostError::new("Failed", format!("{}: {e}", file.display())))
    }

    /// `store_get`: what the plugin kept under `key`, or null.
    pub fn store_get(&self, key: &str) -> Result<serde_json::Value, HostError> {
        Ok(self.read_store()?.remove(key).unwrap_or(serde_json::Value::Null))
    }

    /// `store_set`: keeps `value` under `key`.
    pub fn store_set(&self, key: &str, value: serde_json::Value) -> Result<(), HostError> {
        let mut map = self.read_store()?;
        map.insert(key.to_owned(), value);
        self.write_store(&map)
    }

    /// `store_remove`: forgets `key`.
    pub fn store_remove(&self, key: &str) -> Result<(), HostError> {
        let mut map = self.read_store()?;
        map.remove(key);
        self.write_store(&map)
    }

    /// Shows a dialog and waits for the answer (`ui_*`).
    pub fn ask(&self, request: UiRequest) -> Result<serde_json::Value, HostError> {
        self.check_stop()?;
        match &self.ui {
            Some(ui) => ui.ask(request),
            None => Err(HostError::new("Unsupported", "this program cannot show dialogs")),
        }
    }
}
