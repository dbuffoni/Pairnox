//! Files and folders: the operations over locations.

use serde::Deserialize;
use serde_json::{Value, json};

use crate::{Error, Result, call};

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

/// A whole file as bytes (the host limits the size: use `copy` for big files).
pub fn read_bytes(path: &str) -> Result<Vec<u8>> {
    let answer = call("pnxr-op/read_bytes", json!([path]))?;
    let text = answer.as_str().ok_or_else(|| Error::failed("read_bytes: no data"))?;
    base64_decode(text).ok_or_else(|| Error::failed(format!("{path}: the host sent bad data")))
}

/// At most `length` bytes of a file from `offset` (at most 16 MiB; past the
/// end gives what exists). Works on files of any size.
pub fn read_range(path: &str, offset: u64, length: u64) -> Result<Vec<u8>> {
    let answer = call("pnxr-op/read_bytes", json!([path, offset, length]))?;
    let text = answer.as_str().ok_or_else(|| Error::failed("read_bytes: no data"))?;
    base64_decode(text).ok_or_else(|| Error::failed(format!("{path}: the host sent bad data")))
}

/// The lowercase hex hash of a file, streamed by the host (`algorithm`:
/// `blake3` (default), `xxh3` or `sha256`). `range` is `(offset, length)`.
pub fn hash(path: &str, algorithm: Option<&str>, range: Option<(u64, u64)>) -> Result<String> {
    let (offset, length) = range.map_or((json!(null), json!(null)), |(o, l)| (json!(o), json!(l)));
    let answer = call("pnxr-op/hash", json!([path, algorithm, offset, length]))?;
    Ok(answer.as_str().unwrap_or_default().to_owned())
}

/// Writes (replaces) a file with text.
pub fn write_text(path: &str, text: &str) -> Result<()> {
    call("pnxr-op/write_text", json!([path, text])).map(drop)
}

/// Writes (replaces) a file with bytes.
pub fn write_bytes(path: &str, bytes: &[u8]) -> Result<()> {
    call("pnxr-op/write_bytes", json!([path, base64_encode(bytes)])).map(drop)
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

/// Packs files and folders into one archive (a job of the queue). `options`
/// may hold `format`, `level`, `password` and `conflict`.
pub fn pack(sources: &[&str], archive: &str, options: &Value) -> Result<JobReport> {
    Ok(serde_json::from_value(call("pnxr-op/pack", json!([sources, archive, options]))?)?)
}

/// Unpacks an archive into a folder (a job of the queue). `options` may hold
/// `password` and `conflict`.
pub fn unpack(archive: &str, destination: &str, options: &Value) -> Result<JobReport> {
    Ok(serde_json::from_value(call("pnxr-op/unpack", json!([archive, destination, options]))?)?)
}

/// The path that points inside the archive file `archive` (the optional
/// `inner` path is inside it), to use with `list`, `read_text` or `stat`.
pub fn archive_path(archive: &str, inner: &str) -> Result<String> {
    let value = call("pnxr-op/archive_path", json!([archive, inner]))?;
    Ok(value.as_str().unwrap_or_default().to_owned())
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

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Standard base64 with padding (the way bytes travel to and from the host).
fn base64_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let n =
            chunk.iter().enumerate().fold(0u32, |n, (i, b)| n | (u32::from(*b) << (16 - 8 * i)));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(ALPHABET[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// Decodes standard base64 (padding optional); `None` when it is not.
fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut bits, mut count) = (0u32, 0u32);
    for byte in text.trim_end_matches('=').bytes() {
        let value = ALPHABET.iter().position(|c| *c == byte)? as u32;
        bits = bits << 6 | value;
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push((bits >> count) as u8);
            bits &= (1 << count) - 1;
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_survive_the_trip_through_base64() {
        for data in [&b""[..], b"a", b"ab", b"abc", b"abcd", &[0, 255, 1, 254, 2]] {
            assert_eq!(base64_decode(&base64_encode(data)).unwrap(), data);
        }
        assert_eq!(base64_encode(b"Man"), "TWFu");
        assert_eq!(base64_encode(b"Ma"), "TWE=");
        assert!(base64_decode("not base64!").is_none());
    }
}
