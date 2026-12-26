//! # pnxr-rclone
//!
//! Cloud drives (Google Drive, Dropbox, OneDrive, ...) through the rclone that
//! is already installed on the system: `rclone:REMOTE:path`, where REMOTE is a
//! remote the user made with `rclone config`.
//!
//! On the first use of a remote Pairnox starts `rclone serve webdav REMOTE:` in
//! the background, bound to `127.0.0.1` on a free port and protected by a
//! password made for this connection only. The WebDAV engine of
//! `pnxr-webdav` talks to that server, so there is no protocol code here.
//! The process ends when the connection is dropped (the provider owns it).
//! Pairnox never sees the credentials of the cloud service: they stay in
//! rclone's own configuration.
//!
//! The program is `rclone` found in the `PATH`, or the one named by the
//! environment variable `PNXR_RCLONE`; `PNXR_RCLONE_FLAGS` adds flags to
//! `serve webdav` (for example `--vfs-cache-mode full`).

use std::process::Stdio;
use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use pnxr_vfs::{Provider, ProviderFactory, ProviderRegistry, Result, VfsError, VfsPath};
use pnxr_webdav::{WebDavProvider, netrc::Login};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::process::{Child, Command};

/// How long `rclone serve webdav` has to start listening.
const START_TIMEOUT: Duration = Duration::from_secs(30);
/// How long `rclone listremotes` has.
const LIST_TIMEOUT: Duration = Duration::from_secs(20);

/// The address as a person writes it: `rclone:REMOTE:path`.
pub fn display_address(path: &VfsPath) -> String {
    format!("rclone:{}:{}", path.authority(), path.path().trim_start_matches('/'))
}

/// The remote names in the output of `rclone listremotes` (without the colon).
pub fn parse_remotes(output: &str) -> Vec<String> {
    output
        .lines()
        .map(str::trim)
        .filter_map(|line| line.strip_suffix(':'))
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The running `rclone serve webdav`; it is killed when this is dropped.
struct Server {
    child: Child,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.start_kill();
    }
}

/// Creates the provider of an `rclone:` remote.
pub struct RcloneFactory {
    program: String,
    flags: Vec<String>,
}

impl Default for RcloneFactory {
    fn default() -> Self {
        Self::from_env()
    }
}

impl RcloneFactory {
    /// The program and flags the environment names (`PNXR_RCLONE`,
    /// `PNXR_RCLONE_FLAGS`), `rclone` when it names none.
    pub fn from_env() -> Self {
        let program = std::env::var("PNXR_RCLONE")
            .ok()
            .filter(|p| !p.trim().is_empty())
            .unwrap_or_else(|| "rclone".to_owned());
        let flags = std::env::var("PNXR_RCLONE_FLAGS")
            .map(|f| f.split_whitespace().map(str::to_owned).collect())
            .unwrap_or_default();
        RcloneFactory { program, flags }
    }

    /// A factory for the program `program` with extra `flags` (for tests).
    pub fn with_program(program: &str, flags: &[&str]) -> Self {
        RcloneFactory {
            program: program.to_owned(),
            flags: flags.iter().map(|f| (*f).to_owned()).collect(),
        }
    }

    fn not_found(&self) -> VfsError {
        VfsError::Other(format!(
            "rclone was not found ({}): install rclone and put it in the PATH, \
             or set PNXR_RCLONE to its full path",
            self.program
        ))
    }

    /// The remotes rclone knows.
    async fn remotes(&self) -> Result<Vec<String>> {
        let run = async {
            // A program that was written a moment ago can be "busy" for a
            // moment (a parallel start still holds its file): try again.
            let mut tries = 0;
            loop {
                let result = Command::new(&self.program)
                    .arg("listremotes")
                    .stdin(Stdio::null())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped())
                    .kill_on_drop(true)
                    .output()
                    .await;
                match result {
                    Err(e) if is_busy(&e) && tries < 20 => {
                        tries += 1;
                        tokio::time::sleep(Duration::from_millis(50)).await;
                    }
                    other => break other,
                }
            }
        };
        let output = match tokio::time::timeout(LIST_TIMEOUT, run).await {
            Err(_) => return Err(VfsError::Other("rclone listremotes did not answer".into())),
            Ok(Err(e)) if e.kind() == std::io::ErrorKind::NotFound => return Err(self.not_found()),
            Ok(Err(e)) => {
                return Err(VfsError::Other(format!("cannot run {}: {e}", self.program)));
            }
            Ok(Ok(output)) => output,
        };
        if !output.status.success() {
            return Err(VfsError::Other(format!(
                "rclone listremotes failed: {}",
                last_lines(&String::from_utf8_lossy(&output.stderr))
            )));
        }
        Ok(parse_remotes(&String::from_utf8_lossy(&output.stdout)))
    }

    /// Starts the server for `remote`; returns it with the address and login.
    /// The free port is found by binding and dropping a listener, so another
    /// program can take it before rclone does: when rclone stops at once, or
    /// the program answering on the port does not know the password made for
    /// this connection, a new port is tried (three times).
    async fn serve(&self, remote: &str) -> Result<(Server, String, Login)> {
        let mut last = None;
        for _ in 0..3 {
            match self.serve_once(remote).await {
                Ok(started) => return Ok(started),
                Err((error, true)) => last = Some(error),
                Err((error, false)) => return Err(error),
            }
        }
        Err(last.unwrap_or_else(|| VfsError::Other("rclone did not start".into())))
    }

    /// One try of [`serve`](Self::serve); the flag says that a new port may
    /// help.
    async fn serve_once(
        &self,
        remote: &str,
    ) -> std::result::Result<(Server, String, Login), (VfsError, bool)> {
        let fail = |e: VfsError| (e, false);
        // A free port: ask the system for one and hand it over (rclone has no
        // way to report a port it chose, apart from its log).
        let port = {
            let listener = std::net::TcpListener::bind("127.0.0.1:0")
                .map_err(|e| fail(VfsError::Other(format!("no free local port: {e}"))))?;
            listener.local_addr().map_err(|e| fail(VfsError::Other(e.to_string())))?.port()
        };
        let mut bytes = [0u8; 24];
        getrandom::fill(&mut bytes).map_err(|e| {
            fail(VfsError::Other(format!("no random numbers for the password: {e}")))
        })?;
        let password = hex::encode(bytes);
        let login = Login { user: "pnxr".to_owned(), password };
        let addr = format!("127.0.0.1:{port}");
        let mut command = Command::new(&self.program);
        command
            .arg("serve")
            .arg("webdav")
            .arg(format!("{remote}:"))
            .arg("--addr")
            .arg(&addr)
            .args(&self.flags)
            // The login goes in the environment, not in the arguments that
            // every user of the computer can read.
            .env("RCLONE_USER", &login.user)
            .env("RCLONE_PASS", &login.password)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        let mut tries = 0;
        let spawned = loop {
            match command.spawn() {
                Err(e) if is_busy(&e) && tries < 20 => {
                    tries += 1;
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
                other => break other,
            }
        };
        let mut child = spawned.map_err(|e| {
            fail(if e.kind() == std::io::ErrorKind::NotFound {
                self.not_found()
            } else {
                VfsError::Other(format!("cannot start {}: {e}", self.program))
            })
        })?;
        let mut stderr = child.stderr.take();
        let started = Instant::now();
        loop {
            if let Some(status) =
                child.try_wait().map_err(|e| fail(VfsError::Other(e.to_string())))?
            {
                let said = read_all(stderr.as_mut()).await;
                return Err((
                    VfsError::Other(format!(
                        "rclone stopped at once ({status}): {}",
                        last_lines(&said)
                    )),
                    // Most likely the port was taken meanwhile.
                    true,
                ));
            }
            if tokio::net::TcpStream::connect(&addr).await.is_ok() {
                // Is it our rclone that answers (it alone knows the password)?
                if accepts_only_this_login(&addr, &login).await {
                    break;
                }
                let _ = child.start_kill();
                return Err((
                    VfsError::Other(format!(
                        "another program answers on {addr}, not rclone with this login"
                    )),
                    true,
                ));
            }
            if started.elapsed() > START_TIMEOUT {
                let _ = child.start_kill();
                let said = read_all(stderr.as_mut()).await;
                return Err(fail(VfsError::Other(format!(
                    "rclone did not start listening within {} s: {}",
                    START_TIMEOUT.as_secs(),
                    last_lines(&said)
                ))));
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        // What rclone says from now on is not read: drop the pipe so that it
        // never fills up and blocks the server.
        drop(stderr);
        Ok((Server { child }, format!("http://{addr}"), login))
    }
}

/// Whether the server at `addr` accepts `login` and refuses a wrong
/// password (what rclone does with `--user/--pass`; a program that merely
/// holds the port does not).
async fn accepts_only_this_login(addr: &str, login: &Login) -> bool {
    let right = http_status(addr, &login.user, &login.password).await;
    let wrong = http_status(addr, &login.user, "not-the-password").await;
    right.is_some_and(|s| s != 401) && wrong == Some(401)
}

/// The status code of `GET /` with basic authentication.
async fn http_status(addr: &str, user: &str, password: &str) -> Option<u16> {
    let request = format!(
        "GET / HTTP/1.1\r\nHost: {addr}\r\nAuthorization: Basic {}\r\nConnection: close\r\n\r\n",
        base64(format!("{user}:{password}").as_bytes())
    );
    let exchange = async {
        let mut stream = tokio::net::TcpStream::connect(addr).await.ok()?;
        stream.write_all(request.as_bytes()).await.ok()?;
        let mut head = [0u8; 32];
        let mut got = 0;
        while got < 12 {
            let n = stream.read(&mut head[got..]).await.ok()?;
            if n == 0 {
                break;
            }
            got += n;
        }
        let line = std::str::from_utf8(&head[..got]).ok()?;
        line.split(' ').nth(1)?.parse().ok()
    };
    tokio::time::timeout(Duration::from_secs(5), exchange).await.ok().flatten()
}

/// Standard base64 with padding (only for the Authorization header).
fn base64(data: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, b)| n | u32::from(*b) << (16 - 8 * i));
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

/// "Text file busy": the program file is still open for writing somewhere.
fn is_busy(error: &std::io::Error) -> bool {
    error.raw_os_error() == Some(26)
}

/// What a finished (or killed) process left on its error output, at most.
async fn read_all(stream: Option<&mut (impl AsyncRead + Unpin)>) -> String {
    let Some(stream) = stream else { return String::new() };
    let mut text = Vec::new();
    let _ = tokio::time::timeout(Duration::from_secs(2), stream.read_to_end(&mut text)).await;
    String::from_utf8_lossy(&text).into_owned()
}

/// The last few lines of rclone's message, trimmed.
fn last_lines(text: &str) -> String {
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let from = lines.len().saturating_sub(3);
    let joined = lines[from..].join(" / ");
    if joined.is_empty() { "no message".to_owned() } else { joined }
}

#[cfg(test)]
mod serve_tests {
    #[test]
    fn base64_matches_the_standard() {
        assert_eq!(super::base64(b"pnxr:secret"), "cG54cjpzZWNyZXQ=");
        assert_eq!(super::base64(b"ab"), "YWI=");
        assert_eq!(super::base64(b"abc"), "YWJj");
        assert_eq!(super::base64(b""), "");
    }
}

#[async_trait]
impl ProviderFactory for RcloneFactory {
    fn scheme(&self) -> &str {
        "rclone"
    }

    async fn create(&self, path: &VfsPath, _: &ProviderRegistry) -> Result<Arc<dyn Provider>> {
        let remote = path.authority();
        if remote.is_empty() {
            return Err(VfsError::Other(
                "An rclone location is rclone:REMOTE:path (REMOTE comes from `rclone config`)"
                    .into(),
            ));
        }
        let remotes = self.remotes().await?;
        if !remotes.iter().any(|r| r == remote) {
            let known = if remotes.is_empty() {
                "none yet: make one with `rclone config`".to_owned()
            } else {
                remotes.join(", ")
            };
            return Err(VfsError::Other(format!(
                "rclone has no remote named {remote:?} (remotes: {known})"
            )));
        }
        let (server, origin, login) = self.serve(remote).await?;
        let provider = WebDavProvider::with_login(&origin, "rclone", Some(login))?
            .with_guard(Box::new(server));
        Ok(Arc::new(provider))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_typed_address_becomes_a_path() {
        let parse = |t: &str| VfsPath::parse(t).unwrap().to_string();
        assert_eq!(parse("rclone:gdrive:Photos/2026"), "rclone://gdrive/Photos/2026");
        assert_eq!(parse("rclone:gdrive:"), "rclone://gdrive/");
        assert_eq!(parse("rclone:gdrive"), "rclone://gdrive/");
        assert_eq!(parse("rclone://gdrive/x"), "rclone://gdrive/x");
        let path = VfsPath::parse("rclone:gdrive:Photos/2026").unwrap();
        assert_eq!(path.authority(), "gdrive");
        assert_eq!(path.path(), "/Photos/2026");
        assert_eq!(display_address(&path), "rclone:gdrive:Photos/2026");
    }

    #[test]
    fn remotes_are_read_from_the_listing() {
        assert_eq!(parse_remotes("gdrive:\nbox:\n\n"), ["gdrive", "box"]);
        assert!(parse_remotes("").is_empty());
    }

    #[test]
    fn rclone_messages_are_short() {
        assert_eq!(last_lines(""), "no message");
        assert_eq!(last_lines("a\n\nb\nc\nd\n"), "b / c / d");
    }

    #[tokio::test]
    async fn a_missing_program_is_said_clearly() {
        let factory = RcloneFactory::with_program("/nonexistent/rclone-for-pnxr", &[]);
        let path = VfsPath::parse("rclone://gdrive/").unwrap();
        let error = factory.create(&path, &ProviderRegistry::new()).await.err().unwrap();
        assert!(error.to_string().contains("rclone was not found"), "{error}");
    }

    #[cfg(unix)]
    mod with_a_fake_rclone {
        use super::*;
        use std::os::unix::fs::PermissionsExt;

        /// A script that answers `listremotes` and serves nothing but an open
        /// port for `serve webdav`; it writes its process id and the login it
        /// got (from the environment) to `log`, and the arguments too.
        fn fake(dir: &std::path::Path, body: &str) -> String {
            let path = dir.join("rclone");
            std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
            path.to_string_lossy().into_owned()
        }

        const LISTEN: &str = r#"
case "$1" in
  listremotes) echo "gdrive:"; echo "box:"; exit 0;;
  serve)
    echo "$$" > "$LOG.pid"
    echo "$@" > "$LOG.args"
    echo "$RCLONE_USER:$RCLONE_PASS" > "$LOG.login"
    port=${5##*:}
    exec python3 -c "
import base64, os, socket
s = socket.socket(); s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
s.bind(('127.0.0.1', $port)); s.listen(5)
want = base64.b64encode((os.environ['RCLONE_USER'] + ':' + os.environ['RCLONE_PASS']).encode()).decode()
while True:
    c, _ = s.accept()
    data = c.recv(4096).decode('latin1')
    ok = ('Authorization: Basic ' + want) in data
    c.sendall(('HTTP/1.1 200 OK\\r\\nContent-Length: 0\\r\\n\\r\\n' if ok else 'HTTP/1.1 401 Unauthorized\\r\\nContent-Length: 0\\r\\n\\r\\n').encode())
    c.close()
";;
esac
"#;

        fn alive(pid: u32) -> bool {
            std::path::Path::new(&format!("/proc/{pid}")).exists()
                && std::fs::read_to_string(format!("/proc/{pid}/stat"))
                    .map(|s| !s.contains(") Z "))
                    .unwrap_or(false)
        }

        /// With the real rclone, when it is installed: a `local` remote is
        /// listed and read through the provider.
        #[tokio::test]
        async fn the_real_rclone_serves_a_folder() {
            if std::process::Command::new("rclone").arg("version").output().is_err() {
                eprintln!("rclone is not installed: skipped");
                return;
            }
            let dir = tempfile::tempdir().unwrap();
            let config = dir.path().join("rclone.conf");
            std::fs::write(&config, "[here]\ntype = local\n").unwrap();
            let data = dir.path().join("data");
            std::fs::create_dir(&data).unwrap();
            std::fs::write(data.join("a.txt"), "hello").unwrap();
            let program = fake(
                dir.path(),
                // A `local` remote with no path is the folder rclone runs in.
                &format!(
                    "cd '{}' && RCLONE_CONFIG='{}' exec rclone \"$@\"",
                    data.display(),
                    config.display()
                ),
            );
            let factory = RcloneFactory::with_program(&program, &[]);
            let path = VfsPath::parse("rclone:here:").unwrap();
            let provider = factory.create(&path, &ProviderRegistry::new()).await.unwrap();
            let entries = pnxr_vfs::collect_listing(&*provider, &path).await.unwrap();
            let names: Vec<_> = entries.iter().map(|e| e.name.clone()).collect();
            assert_eq!(names, ["a.txt"], "{entries:?}");
            assert_eq!(entries[0].size, 5);
            let file = path.join("a.txt");
            assert_eq!(provider.stat(&file).await.unwrap().size, 5);
        }

        #[tokio::test]
        async fn an_unknown_remote_lists_the_known_ones() {
            let dir = tempfile::tempdir().unwrap();
            let program = fake(dir.path(), LISTEN);
            let factory = RcloneFactory::with_program(&program, &[]);
            let path = VfsPath::parse("rclone://nope/").unwrap();
            let error = factory.create(&path, &ProviderRegistry::new()).await.err().unwrap();
            let text = error.to_string();
            assert!(text.contains("no remote named \"nope\""), "{text}");
            assert!(text.contains("gdrive, box"), "{text}");
        }

        #[tokio::test]
        async fn a_server_that_fails_to_start_shows_what_rclone_said() {
            let dir = tempfile::tempdir().unwrap();
            let program = fake(
                dir.path(),
                r#"case "$1" in listremotes) echo "gdrive:";; serve) echo "Failed to start: bad config" >&2; exit 3;; esac"#,
            );
            let factory = RcloneFactory::with_program(&program, &[]);
            let path = VfsPath::parse("rclone://gdrive/").unwrap();
            let error = factory.create(&path, &ProviderRegistry::new()).await.err().unwrap();
            let text = error.to_string();
            assert!(text.contains("Failed to start: bad config"), "{text}");
        }

        #[tokio::test]
        async fn the_server_starts_on_localhost_with_a_login_and_stops_with_the_provider() {
            let dir = tempfile::tempdir().unwrap();
            let log = dir.path().join("log");
            // SAFETY-free: the fake reads LOG from its own script text.
            let body = format!("LOG='{}'\n{LISTEN}", log.display());
            let program = fake(dir.path(), &body);
            let factory = RcloneFactory::with_program(&program, &["--vfs-cache-mode", "full"]);
            let path = VfsPath::parse("rclone://gdrive/Photos").unwrap();
            let provider = factory.create(&path, &ProviderRegistry::new()).await.unwrap();
            assert_eq!(provider.scheme(), "rclone");
            let pid: u32 = std::fs::read_to_string(dir.path().join("log.pid"))
                .unwrap()
                .trim()
                .parse()
                .unwrap();
            assert!(alive(pid));
            let args = std::fs::read_to_string(dir.path().join("log.args")).unwrap();
            assert!(args.contains("serve webdav gdrive: --addr 127.0.0.1:"), "{args}");
            assert!(args.contains("--vfs-cache-mode full"), "{args}");
            assert!(!args.contains("--pass"), "the password is not an argument: {args}");
            let login = std::fs::read_to_string(dir.path().join("log.login")).unwrap();
            let (user, password) = login.trim().split_once(':').unwrap();
            assert_eq!(user, "pnxr");
            assert_eq!(password.len(), 48, "a random password of 24 bytes");
            assert!(!args.contains(password));
            drop(provider);
            for _ in 0..50 {
                if !alive(pid) {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            assert!(!alive(pid), "rclone stops with the connection");
        }
    }
}
