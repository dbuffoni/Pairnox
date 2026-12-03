//! Files and folders: the operations over locations.

use serde::Deserialize;
use serde_json::{Value, json};

use crate::{Result, call};

/// An entry of a folder.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Entry {
    /// The last component of its path.
    pub name: String,
    /// The whole location.
    pub path: String,
    /// `file`, `dir`, `symlink` or `other`.
    pub kind: String,
    /// Size in bytes.
    pub size: i64,
    /// Modification time, milliseconds since 1970.
    pub modified: Option<i64>,
}

impl Entry {
    /// Whether it is a folder.
    pub fn is_dir(&self) -> bool {
        self.kind == "dir"
    }

    /// Whether it is a file.
    pub fn is_file(&self) -> bool {
        self.kind == "file"
    }
}

/// What `image_hash` says about a picture.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ImageInfo {
    /// A perceptual hash: 16 hexadecimal digits.
    pub hash: String,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Size of the file in bytes.
    pub bytes: u64,
}

/// What `copy` reports.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct CopyReport {
    /// Files copied.
    pub done: usize,
    /// Files skipped.
    pub skipped: usize,
    /// What failed, one line each.
    pub failed: Vec<String>,
}

/// The entries of a folder.
pub fn list(path: &str) -> Result<Vec<Entry>> {
    Ok(serde_json::from_value(call("pnxr-op/list", json!([path]))?)?)
}

/// Details of one entry.
pub fn stat(path: &str) -> Result<Entry> {
    Ok(serde_json::from_value(call("pnxr-op/stat", json!([path]))?)?)
}

/// Whether something exists at `path`.
pub fn exists(path: &str) -> Result<bool> {
    Ok(call("pnxr-op/exists", json!([path]))?.as_bool().unwrap_or(false))
}

/// A whole file as UTF-8 text.
pub fn read_text(path: &str) -> Result<String> {
    Ok(call("pnxr-op/read_text", json!([path]))?.as_str().unwrap_or_default().to_owned())
}

/// The perceptual hash of a picture, or `None` when the file is not one.
pub fn image_hash(path: &str) -> Result<Option<ImageInfo>> {
    match call("pnxr-op/image_hash", json!([path]))? {
        Value::Null => Ok(None),
        info => Ok(Some(serde_json::from_value(info)?)),
    }
}

/// Writes (replaces) a file with text.
pub fn write_text(path: &str, text: &str) -> Result<()> {
    call("pnxr-op/write_text", json!([path, text])).map(drop)
}

/// Creates a folder.
pub fn mkdir(path: &str) -> Result<()> {
    call("pnxr-op/mkdir", json!([path])).map(drop)
}

/// Renames or moves within one location.
pub fn rename(from: &str, to: &str) -> Result<()> {
    call("pnxr-op/rename", json!([from, to])).map(drop)
}

/// Removes a file or an empty folder.
pub fn remove(path: &str) -> Result<()> {
    call("pnxr-op/remove", json!([path])).map(drop)
}

/// Copies files and folders into a folder; `conflict` is `fail`, `skip`,
/// `overwrite`, `keep-both`...
pub fn copy(sources: &[&str], destination: &str, conflict: &str) -> Result<CopyReport> {
    let options = json!({ "conflict": conflict });
    Ok(serde_json::from_value(call("pnxr-op/copy", json!([sources, destination, options]))?)?)
}

/// Shows a list of results (when the context says it can).
pub fn show_results(results: &Value) -> Result<()> {
    call("pnxr-op/show_results", json!([results])).map(drop)
}

/// Moves files and folders into a folder, as a job of the queue.
pub fn move_files(sources: &[&str], destination: &str, conflict: &str) -> Result<CopyReport> {
    let options = json!({ "conflict": conflict });
    Ok(serde_json::from_value(call("pnxr-op/move", json!([sources, destination, options]))?)?)
}

/// Deletes files and folders (full ones too), as a job of the queue; to the
/// trash when `trash` is true and the location has one.
pub fn delete(paths: &[&str], trash: bool) -> Result<()> {
    call("pnxr-op/delete", json!([paths, { "trash": trash }])).map(drop)
}

/// What a job did, the same for every kind of job.
pub type JobReport = CopyReport;

/// Runs a job of the queue by its kind (`copy`, `move`, `delete`, `pack` or
/// `unpack`) and waits for it. `args` is a map with `sources`, `destination`,
/// `conflict`, `trash`, `format`, `level` and `password`, as the API
/// documents.
pub fn job(kind: &str, args: &Value) -> Result<JobReport> {
    Ok(serde_json::from_value(call("pnxr-op/job", json!([kind, args]))?)?)
}

/// What `fetch` answers.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Response {
    /// The HTTP status.
    pub status: u16,
    /// The headers, by lowercase name.
    pub headers: std::collections::BTreeMap<String, String>,
    /// The body as text.
    pub text: String,
}

/// Fetches `url` (GET, or what `options` say: `method`, `headers`, `body`,
/// `timeout`) from a host the plugin may reach.
pub fn fetch(url: &str, options: &Value) -> Result<Response> {
    Ok(serde_json::from_value(call("pnxr-op/fetch", json!([url, options]))?)?)
}

/// What the plugin kept under `key`, or `None`.
pub fn store_get(key: &str) -> Result<Option<Value>> {
    match call("pnxr-op/store_get", json!([key]))? {
        Value::Null => Ok(None),
        value => Ok(Some(value)),
    }
}

/// Keeps `value` under `key` for later runs.
pub fn store_set(key: &str, value: &Value) -> Result<()> {
    call("pnxr-op/store_set", json!([key, value])).map(drop)
}

/// Forgets `key`.
pub fn store_remove(key: &str) -> Result<()> {
    call("pnxr-op/store_remove", json!([key])).map(drop)
}

/// Puts `text` on the system clipboard.
pub fn set_clipboard(text: &str) -> Result<()> {
    call("pnxr-op/set_clipboard", json!([text])).map(drop)
}

/// Opens a folder in the active panel.
pub fn navigate(path: &str) -> Result<()> {
    call("pnxr-op/navigate", json!([path])).map(drop)
}

/// Selects entries of the active panel.
pub fn select(names: &[&str]) -> Result<()> {
    call("pnxr-op/select", json!([names])).map(drop)
}
