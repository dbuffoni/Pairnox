//! The first picture of a video, drawn by the optional `ffmpeg` program.
//!
//! The information sheet of a video is read in pure Rust; the picture needs
//! a decoder, which only `ffmpeg` provides. Without it the sheet is all
//! there is, with a line saying why there is no picture. `ffmpeg` runs in the
//! background with a time limit and is stopped when the viewer moves on.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use image::RgbaImage;
use tokio::sync::Notify;

/// How long `ffmpeg` may take.
pub const TIMEOUT: Duration = Duration::from_secs(5);
/// Width of the picture asked from `ffmpeg`.
pub const PICTURE_WIDTH: u32 = 640;
/// Pictures kept for the files seen last.
const CACHE_SIZE: usize = 8;

/// Why there is no picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// `ffmpeg` is not installed (or the setting names nothing runnable).
    NotFound,
    /// It took longer than [`TIMEOUT`].
    TooSlow,
    /// It ran and gave no picture.
    Unreadable,
    /// The viewer moved on.
    Stopped,
}

impl Failure {
    /// The dim line shown under the information sheet.
    pub fn note(&self) -> String {
        match self {
            Failure::NotFound => "No picture: ffmpeg not found (Settings > Preview)".into(),
            Failure::TooSlow => "No picture: ffmpeg took too long".into(),
            Failure::Unreadable => "No picture: ffmpeg could not read this file".into(),
            Failure::Stopped => String::new(),
        }
    }
}

/// Where in the video the picture is taken: a tenth of the way in, one
/// second when the length is not known.
pub fn seek_seconds(duration: Option<f64>) -> f64 {
    match duration {
        Some(d) if d.is_finite() && d > 0.0 => (d / 10.0 * 1000.0).round() / 1000.0,
        _ => 1.0,
    }
}

/// The arguments of `ffmpeg` that write one picture of `file` to its output.
pub fn arguments(file: &Path, at: f64) -> Vec<String> {
    let mut args: Vec<String> = ["-nostdin", "-v", "error", "-protocol_whitelist", "file", "-ss"]
        .into_iter()
        .map(str::to_owned)
        .collect();
    args.push(format!("{at}"));
    args.push("-i".into());
    args.push(file.display().to_string());
    for a in [
        "-frames:v".to_owned(),
        "1".to_owned(),
        "-vf".to_owned(),
        format!("scale={PICTURE_WIDTH}:-2"),
        "-f".to_owned(),
        "image2pipe".to_owned(),
        "-c:v".to_owned(),
        "png".to_owned(),
        "-".to_owned(),
    ] {
        args.push(a);
    }
    args
}

/// Runs `program` on `file`. `stop` ends it early.
pub async fn first_frame(
    program: &str,
    file: &Path,
    duration: Option<f64>,
    stop: &Notify,
) -> Result<RgbaImage, Failure> {
    let at = seek_seconds(duration);
    let mut child = tokio::process::Command::new(program)
        .args(arguments(file, at))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|_| Failure::NotFound)?;
    let mut out = child.stdout.take().ok_or(Failure::Unreadable)?;
    let read = async {
        use tokio::io::AsyncReadExt;
        let mut bytes = Vec::new();
        let _ = out.read_to_end(&mut bytes).await;
        let status = child.wait().await;
        (bytes, status)
    };
    let (bytes, status) = tokio::select! {
        done = tokio::time::timeout(TIMEOUT, read) => match done {
            Ok(done) => done,
            Err(_) => return Err(Failure::TooSlow),
        },
        () = stop.notified() => return Err(Failure::Stopped),
    };
    if !status.is_ok_and(|s| s.success()) || bytes.is_empty() {
        return Err(Failure::Unreadable);
    }
    image::load_from_memory(&bytes).map(|i| i.to_rgba8()).map_err(|_| Failure::Unreadable)
}

// -------------------------------------------------------------- the cache

/// What identifies a picture: the file and the state it was in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Key {
    /// The file.
    pub path: String,
    /// Modification time, seconds (0 when unknown).
    pub modified: i64,
    /// Size in bytes.
    pub size: u64,
}

static CACHE: Mutex<Vec<(Key, Arc<RgbaImage>)>> = Mutex::new(Vec::new());

/// The picture kept for `key`, made the most recent.
pub fn cached(key: &Key) -> Option<Arc<RgbaImage>> {
    let mut cache = CACHE.lock().ok()?;
    let at = cache.iter().position(|(k, _)| k == key)?;
    let entry = cache.remove(at);
    let picture = entry.1.clone();
    cache.push(entry);
    Some(picture)
}

/// Keeps `picture` for `key`, dropping the oldest beyond [`CACHE_SIZE`].
pub fn remember(key: Key, picture: Arc<RgbaImage>) {
    if let Ok(mut cache) = CACHE.lock() {
        cache.retain(|(k, _)| k != &key);
        cache.push((key, picture));
        while cache.len() > CACHE_SIZE {
            cache.remove(0);
        }
    }
}

/// A temporary file with the bytes of a video that is not on this disk
/// (deleted when dropped). `ffmpeg` needs a file, and the name's extension
/// helps it recognise the container.
pub struct TempVideo(pub PathBuf);

impl TempVideo {
    /// Writes `data` to a new temporary file named like `name`.
    pub fn new(name: &str, data: &[u8]) -> std::io::Result<Self> {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let folder = std::env::temp_dir().join(format!("pairnox-{}", std::process::id()));
        std::fs::create_dir_all(&folder)?;
        let extension = name.rsplit_once('.').map(|(_, e)| e).unwrap_or("bin");
        let extension: String = extension.chars().filter(char::is_ascii_alphanumeric).collect();
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = folder.join(format!("video-{n}.{extension}"));
        std::fs::write(&path, data)?;
        Ok(TempVideo(path))
    }
}

impl Drop for TempVideo {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_picture_is_taken_a_tenth_into_the_video() {
        assert_eq!(seek_seconds(Some(100.0)), 10.0);
        assert_eq!(seek_seconds(Some(3.0)), 0.3);
        assert_eq!(seek_seconds(None), 1.0);
        assert_eq!(seek_seconds(Some(0.0)), 1.0);
        assert_eq!(seek_seconds(Some(f64::NAN)), 1.0);
    }

    #[test]
    fn the_command_cannot_read_from_the_network_or_stdin() {
        let args = arguments(Path::new("/v/a b.mkv"), 4.5);
        let text = args.join(" ");
        assert!(
            text.starts_with("-nostdin -v error -protocol_whitelist file -ss 4.5 -i /v/a b.mkv")
        );
        assert!(text.ends_with("-frames:v 1 -vf scale=640:-2 -f image2pipe -c:v png -"));
    }

    #[test]
    fn the_cache_keeps_the_last_eight() {
        let picture = Arc::new(RgbaImage::new(1, 1));
        for n in 0..10 {
            remember(
                Key { path: format!("/cache-test/{n}"), modified: 1, size: 2 },
                picture.clone(),
            );
        }
        let key = |n: u64| Key { path: format!("/cache-test/{n}"), modified: 1, size: 2 };
        assert!(cached(&key(0)).is_none());
        assert!(cached(&key(1)).is_none());
        assert!(cached(&key(9)).is_some());
        let changed = Key { modified: 2, ..key(9) };
        assert!(cached(&changed).is_none(), "another modification time is another picture");
    }

    #[tokio::test]
    async fn a_missing_program_is_reported_as_not_found() {
        let stop = Notify::new();
        let r = first_frame("/no/such/ffmpeg-xyz", Path::new("/x.mkv"), None, &stop).await;
        assert_eq!(r.unwrap_err(), Failure::NotFound);
    }
}
