//! Writing, checking and testing the location of a connection (the drive
//! list's "New connection…" and "Edit connection").
//!
//! [`check`] says what is wrong with an address and how to write it,
//! while it is being typed; [`run_test`] opens the connection and reports
//! each step, so a failure says where it stopped.

use std::sync::Arc;
use std::time::{Duration, Instant};

use futures::StreamExt;
use pnxr_vfs::{ARCHIVE_SCHEMES, ProviderRegistry, VfsPath};
use regex::Regex;

/// How long each step of a test may take.
const STEP_TIMEOUT: Duration = Duration::from_secs(30);
/// The test reads at most this many entries of the folder.
const LIST_LIMIT: usize = 1000;

/// One kind of remote location.
struct Kind {
    scheme: &'static str,
    /// What it is, in words.
    name: &'static str,
    /// The pattern of an address: no user or password (they have their own
    /// fields), the optional port in brackets.
    sample: &'static str,
    /// Where the password comes from (it is never part of the address).
    password: &'static str,
}

const KINDS: &[Kind] = &[
    Kind {
        scheme: "sftp",
        name: "SFTP over SSH",
        sample: "sftp://host[:22]/path",
        password: "SSH keys, ssh-agent or ~/.ssh/config",
    },
    Kind {
        scheme: "agent",
        name: "agent over SSH",
        sample: "agent://host[:22]/path",
        password: "SSH keys, ssh-agent or ~/.ssh/config",
    },
    Kind {
        scheme: "scs",
        name: "pnxr serve, TLS",
        sample: "scs://host[:7443]/path",
        password: "the certificate (pnxr serve)",
    },
    Kind {
        scheme: "davs",
        name: "WebDAV over HTTPS",
        sample: "davs://host[:443]/path",
        password: "saved in the system keyring, or ~/.netrc",
    },
    Kind {
        scheme: "dav",
        name: "WebDAV",
        sample: "dav://host[:80]/path",
        password: "saved in the system keyring, or ~/.netrc",
    },
    Kind {
        scheme: "smb",
        name: "SMB",
        sample: "smb://host[:445]/share[/path]",
        password: "saved in the system keyring, or ~/.netrc",
    },
    Kind {
        scheme: "s3",
        name: "S3",
        sample: "s3://bucket[/path]",
        password: "~/.aws/credentials or the AWS_* variables",
    },
    Kind {
        scheme: "rclone",
        name: "cloud drive through rclone",
        sample: "rclone:REMOTE:path",
        password: "kept by rclone (rclone config)",
    },
];

/// How many address patterns there are (one line each under the address).
pub const PATTERN_COUNT: usize = 8;

/// The patterns of the addresses, one per line, always the same ones.
pub fn patterns() -> Vec<String> {
    KINDS.iter().map(|k| format!("  {:<32} {}", k.sample, k.name)).collect()
}

/// The text over the patterns while the address is not valid yet.
pub const PATTERNS_TITLE: &str =
    "Address patterns ([:port] is optional; the user has its own field):";

/// The pattern (its place in [`patterns`]) that fits what is typed best:
/// the one whose protocol was typed, or else the first that starts with it.
pub fn best_match(text: &str) -> Option<usize> {
    let typed = text.trim().to_ascii_lowercase();
    if typed.is_empty() {
        return None;
    }
    KINDS
        .iter()
        .position(|k| typed.starts_with(&format!("{}:", k.scheme)))
        .or_else(|| KINDS.iter().position(|k| k.sample.to_ascii_lowercase().starts_with(&typed)))
}

/// How an address is shown in the field: without `user@`, and an rclone
/// drive as `rclone:REMOTE:path`.
pub fn address_text(path: &VfsPath) -> String {
    if path.scheme() == "rclone" {
        return format!("rclone:{}:{}", path.authority(), path.path().trim_start_matches('/'));
    }
    without_user(path)
}

/// Checks `rclone:REMOTE:path`.
fn check_rclone(text: &str) -> Result<Checked, String> {
    let kind = kind_of("rclone").expect("rclone is a kind");
    let rest = text.strip_prefix("rclone:").unwrap_or(text);
    let rest = rest.strip_prefix("//").unwrap_or(rest);
    let remote = rest.split([':', '/']).next().unwrap_or("");
    if remote.is_empty() {
        return Err(format!("The rclone remote is missing, e.g. {}", kind.sample));
    }
    if remote.contains(|c: char| c.is_whitespace() || c == '@') {
        return Err(format!("{remote:?} is not a remote name (see `rclone listremotes`)"));
    }
    let path = VfsPath::parse(text).map_err(|e| e.to_string())?;
    Ok(Checked {
        path,
        summary: format!("{} · remote {remote}", kind.name),
        password: None,
        warning: None,
        secret: None,
    })
}

fn kind_of(scheme: &str) -> Option<&'static Kind> {
    let scheme = match scheme {
        "webdav" => "dav",
        "webdavs" => "davs",
        other => other,
    };
    KINDS.iter().find(|k| k.scheme == scheme)
}

/// The text above the address field.
pub fn prompt() -> &'static str {
    "Address of the server or folder:"
}

/// One sample address of every kind of server, each on its own line, for
/// under the field while nothing is typed yet.
pub fn examples() -> Vec<String> {
    let mut lines =
        vec!["Address patterns ([:port] is optional; the user has its own field):".to_owned()];
    lines.extend(KINDS.iter().map(|k| format!("  {:<32} {}", k.sample, k.name)));
    lines
}

/// Whether connecting to `path` uses a login that Pairnox can keep
/// or ask for: a password (WebDAV, SMB, SFTP, agent) or the keys of S3.
/// Only `pnxr serve` (scs) has none: it uses a certificate.
pub fn uses_password(path: &VfsPath) -> bool {
    matches!(
        kind_of(path.scheme()),
        Some(k) if matches!(k.scheme, "dav" | "davs" | "smb" | "sftp" | "agent" | "s3")
    )
}

/// Whether the login of `path` is a pair of S3 keys, not a password.
pub fn uses_keys(path: &VfsPath) -> bool {
    path.scheme() == "s3"
}

/// The S3 profile of an address (`s3://profile@bucket`), if it names one.
pub fn profile_of(path: &VfsPath) -> Option<String> {
    user_of(path)
}

/// The user name of an address (`user@host`), if it has one.
pub fn user_of(path: &VfsPath) -> Option<String> {
    let authority = path.authority();
    authority.rsplit_once('@').map(|(user, _)| user.to_owned()).filter(|u| !u.is_empty())
}

/// The address without its `user@` (the user has a field of its own).
pub fn without_user(path: &VfsPath) -> String {
    let authority = path.authority();
    let host = authority.rsplit('@').next().unwrap_or(authority);
    format!("{}://{host}{}", path.scheme(), path.path())
}

/// The host of an address, without user and port.
pub fn host_of(path: &VfsPath) -> String {
    let authority = path.authority();
    let host = authority.rsplit('@').next().unwrap_or(authority);
    host.rsplit_once(':').map_or(host, |(name, _)| name).to_owned()
}

/// `path` with `user@` in front of the host.
pub fn with_user(path: &VfsPath, user: &str) -> Option<VfsPath> {
    let authority = path.authority();
    let host = authority.rsplit('@').next().unwrap_or(authority);
    VfsPath::parse(&format!("{}://{user}@{host}{}", path.scheme(), path.path())).ok()
}

/// An address that passed [`check`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    /// The location.
    pub path: VfsPath,
    /// What it is, for the line under the field.
    pub summary: String,
    /// Where its password comes from, if it needs one.
    pub password: Option<&'static str>,
    /// A warning about what was typed (a password in the address).
    pub warning: Option<String>,
    /// A password that was found in the address and taken out of it.
    pub secret: Option<String>,
}

fn address() -> &'static Regex {
    use std::sync::OnceLock;
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^(?P<scheme>[A-Za-z][A-Za-z0-9+.-]*)://(?P<authority>[^/]*)(?P<path>/.*)?$")
            .expect("valid pattern")
    })
}

fn host() -> &'static Regex {
    use std::sync::OnceLock;
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"^(?P<host>[A-Za-z0-9](?:[A-Za-z0-9._-]*[A-Za-z0-9])?|\[[0-9A-Fa-f:.]+\])(?::(?P<port>[0-9]+))?$",
        )
        .expect("valid pattern")
    })
}

fn bucket() -> &'static Regex {
    use std::sync::OnceLock;
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^[a-z0-9][a-z0-9.-]{1,61}[a-z0-9]$").expect("valid pattern"))
}

/// Checks the address of a connection. Local paths, `file://` and archive
/// locations are accepted as they are; for a server, `Err` says what is
/// wrong and how to write it.
pub fn check(text: &str) -> Result<Checked, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err(format!("Type a location, for example {}", KINDS[0].sample));
    }
    if text.to_ascii_lowercase().starts_with("rclone:") {
        return check_rclone(text);
    }
    let Some(parts) = address().captures(text) else {
        // Not scheme://…: a local path, or a mistake.
        return match text.split_once(':') {
            Some((scheme, rest)) if kind_of(scheme).is_some() && !rest.starts_with("//") => {
                Err(format!("After {scheme}: write //, e.g. {}", kind_of(scheme).unwrap().sample))
            }
            _ => VfsPath::parse(text)
                .map(|path| Checked {
                    path,
                    summary: "A folder of this computer".into(),
                    password: None,
                    warning: None,
                    secret: None,
                })
                .map_err(|e| e.to_string()),
        };
    };
    let scheme = parts["scheme"].to_ascii_lowercase();
    if scheme == "file" || ARCHIVE_SCHEMES.contains(&scheme.as_str()) {
        return VfsPath::parse(text)
            .map(|path| Checked {
                path,
                summary: "A local location".into(),
                password: None,
                warning: None,
                secret: None,
            })
            .map_err(|e| e.to_string());
    }
    let Some(kind) = kind_of(&scheme) else {
        let known: Vec<String> = KINDS.iter().map(|k| format!("{}://", k.scheme)).collect();
        return Err(format!("{scheme}:// is not supported. Use {}", known.join(", ")));
    };
    let authority = &parts["authority"];
    if authority.contains(char::is_whitespace) {
        return Err("The address has a space before the first /".into());
    }
    let (user, hostport) = match authority.rsplit_once('@') {
        Some((user, hostport)) => (Some(user), hostport),
        None => (None, authority),
    };
    // A password in the address is taken out (it would be saved as plain
    // text) and reported as a warning; the next steps offer safe places.
    let (user, secret) = match user {
        Some(user) if user.contains(':') && kind.scheme != "s3" => {
            let (name, password) = user.split_once(':').unwrap_or((user, ""));
            (Some(name), Some(password.to_owned()).filter(|p| !p.is_empty()))
        }
        other => (other, None),
    };
    if user.is_some_and(str::is_empty) {
        return Err(format!("A user name is missing before @, e.g. {}", kind.sample));
    }
    let warning = secret.as_ref().map(|_| {
        format!(
            "A password in the address would be saved as plain text. It is taken out; you choose where it is kept next ({})",
            kind.password
        )
    });
    let path = parts.name("path").map_or("", |m| m.as_str());
    let mut details = vec![kind.name.to_owned()];

    if kind.scheme == "s3" {
        if !bucket().is_match(hostport) {
            return Err(format!(
                "A bucket name is expected (3-63 lowercase letters, digits, . or -), e.g. {}",
                kind.sample
            ));
        }
        details.push(format!("bucket {hostport}"));
        if let Some(profile) = user {
            details.push(format!("profile {profile}"));
        }
    } else {
        let Some(h) = host().captures(hostport) else {
            return Err(if hostport.is_empty() {
                format!("The host is missing, e.g. {}", kind.sample)
            } else {
                format!("{hostport:?} is not a host name or address (host or host:port)")
            });
        };
        details.push(format!("host {}", &h["host"]));
        if let Some(port) = h.name("port") {
            match port.as_str().parse::<u16>() {
                Ok(n) if n > 0 => details.push(format!("port {n}")),
                _ => return Err(format!("Port {} is not between 1 and 65535", port.as_str())),
            }
        }
        if let Some(user) = user {
            details.push(format!("user {user}"));
        }
        if kind.scheme == "smb" && path.trim_matches('/').is_empty() {
            return Err(format!("An SMB location needs the share: {}", kind.sample));
        }
    }
    // The address without the password.
    let clean = match user {
        Some(user) => format!("{scheme}://{user}@{hostport}{path}"),
        None => format!("{scheme}://{hostport}{path}"),
    };
    let path = VfsPath::parse(&clean).map_err(|e| e.to_string())?;
    Ok(Checked {
        path,
        summary: details.join(" · "),
        password: Some(kind.password),
        warning,
        secret,
    })
}

/// The examples that fit what was typed so far (everything while nothing
/// is typed), each on its own line.
fn matching_examples(text: &str) -> Vec<String> {
    let typed = text.trim().to_ascii_lowercase();
    let fits: Vec<&Kind> = KINDS.iter().filter(|k| k.sample.starts_with(&typed)).collect();
    let mut lines =
        vec!["Address patterns ([:port] is optional; the user has its own field):".to_owned()];
    lines.extend(fits.iter().map(|k| format!("  {:<32} {}", k.sample, k.name)));
    lines
}

/// Whether `text` looks like a path of this computer, not a protocol.
fn looks_like_path(text: &str) -> bool {
    let text = text.trim();
    text.starts_with(['/', '~', '.', '\\'])
        || text.as_bytes().get(1) == Some(&b':') && text.as_bytes()[0].is_ascii_alphabetic()
}

/// The lines under the address field while it is typed: the examples that
/// fit the first characters (all of them while nothing is typed), then what
/// was understood or what is wrong. Nothing is called wrong before three
/// characters that fit no protocol and look like no path.
pub fn hints(text: &str) -> Vec<String> {
    let typed = text.trim();
    let fits = KINDS.iter().any(|k| k.sample.starts_with(&typed.to_ascii_lowercase()));
    if typed.is_empty() || (fits && !looks_like_path(typed)) {
        return matching_examples(typed);
    }
    if !looks_like_path(typed) && !typed.contains(':') && typed.chars().count() < 3 {
        return examples();
    }
    if !looks_like_path(typed) && !typed.contains(':') {
        let known: Vec<String> = KINDS.iter().map(|k| format!("{}://", k.scheme)).collect();
        return vec![format!("✗ Invalid address: start with {}", known.join(", "))];
    }
    match check(text) {
        Ok(ok) => {
            let mut lines = vec![format!("✓ {}", ok.summary)];
            if let Some(warning) = ok.warning {
                lines.push(format!("⚠ {warning}"));
            }
            lines
        }
        // A part that is only not typed yet is not an error while typing:
        // the example that fits is shown instead (Enter still refuses).
        Err(e) if is_incomplete(&e) => {
            let lower = typed.to_ascii_lowercase();
            let mut lines = vec![format!("… {e}")];
            lines.extend(
                KINDS
                    .iter()
                    .filter(|k| lower.starts_with(&format!("{}://", k.scheme)))
                    .map(|k| format!("  {:<32} {}", k.sample, k.name)),
            );
            lines
        }
        Err(e) => vec![format!("✗ {e}")],
    }
}

/// Whether the message of [`check`] says only that something is still to
/// be typed (the share of an SMB address, a host, a user name), which the
/// next characters may fix.
pub fn is_incomplete(error: &str) -> bool {
    ["An SMB location needs the share", "The host is missing", "A user name is missing"]
        .iter()
        .any(|start| error.starts_with(start))
}

/// Opens the connection and reads its folder, telling each step. The last
/// line is the verdict.
pub async fn run_test(registry: Arc<ProviderRegistry>, location: String) -> Vec<String> {
    let started = Instant::now();
    let mut log = Vec::new();
    let say = |log: &mut Vec<String>, text: String| {
        log.push(format!("[{:>5.2} s] {text}", started.elapsed().as_secs_f64()));
    };
    let checked = match check(&location) {
        Ok(checked) => checked,
        Err(e) => {
            say(&mut log, format!("The address is wrong: {e}"));
            log.push("Result: not tested".into());
            return log;
        }
    };
    let path = checked.path;
    say(&mut log, format!("Address: {path}"));
    say(&mut log, format!("It is {}", checked.summary));
    // 1. Target (never the password).
    let user = user_of(&path);
    let host = host_of(&path);
    let port = port_of(&path);
    let login = if !uses_password(&path) {
        "no password (keys or none)"
    } else if pnxr_secrets::netrc::lookup(&host, user.as_deref()).is_some() {
        "a saved login (typed, ~/.netrc or the keyring)"
    } else {
        "none known: it will be asked"
    };
    say(
        &mut log,
        format!(
            "Target: {} on {host}{} as {}, login from {login}",
            path.scheme(),
            port.map(|p| format!(" port {p}")).unwrap_or_default(),
            user.as_deref().unwrap_or("(no user)")
        ),
    );
    // 2. Resolve and 3. connect, for the protocols that go to a host.
    if let (false, Some(port)) = (host.is_empty() || path.scheme() == "file", port) {
        let target = format!("{host}:{port}");
        let resolved = tokio::time::timeout(STEP_TIMEOUT, tokio::net::lookup_host(&target)).await;
        let addresses: Vec<std::net::SocketAddr> = match resolved {
            Ok(Ok(found)) => found.collect(),
            Ok(Err(e)) => {
                return failed(log, started, "cannot resolve the host", &format!("{host}: {e}"));
            }
            Err(_) => {
                return failed(log, started, "cannot resolve the host", "no answer in 30 seconds");
            }
        };
        let shown: Vec<String> = addresses.iter().take(3).map(|a| a.ip().to_string()).collect();
        say(&mut log, format!("Resolved {host}: {}", shown.join(", ")));
        let first = addresses.first().copied();
        if let Some(address) = first {
            match tokio::time::timeout(STEP_TIMEOUT, tokio::net::TcpStream::connect(address)).await
            {
                Ok(Ok(_)) => say(&mut log, format!("TCP connection to {address}: OK")),
                Ok(Err(e)) => {
                    return failed(
                        log,
                        started,
                        "cannot reach the host",
                        &format!("{address}: {e}"),
                    );
                }
                Err(_) => {
                    return failed(
                        log,
                        started,
                        "cannot reach the host",
                        "no answer in 30 seconds",
                    );
                }
            }
        }
    }

    // A cached connection would hide a broken one.
    registry.forget(&path);
    say(&mut log, format!("Opening the {}:// connection (negotiate and log in)…", path.scheme()));
    let provider = match tokio::time::timeout(STEP_TIMEOUT, registry.provider_for(&path)).await {
        Ok(Ok(provider)) => provider,
        Ok(Err(e)) => return failed(log, started, "cannot connect or log in", &e.to_string()),
        Err(_) => {
            return failed(log, started, "cannot connect or log in", "no answer in 30 seconds");
        }
    };
    say(&mut log, "Connected and logged in".into());

    say(&mut log, format!("Reading {}…", path.path()));
    let read = async {
        let mut stream = provider.list(&path).await?;
        let (mut files, mut folders) = (0usize, 0usize);
        while let Some(page) = stream.next().await {
            for entry in page? {
                if entry.kind == pnxr_vfs::EntryKind::Directory {
                    folders += 1;
                } else {
                    files += 1;
                }
            }
            if files + folders >= LIST_LIMIT {
                break;
            }
        }
        Ok::<_, pnxr_vfs::VfsError>((files, folders))
    };
    match tokio::time::timeout(STEP_TIMEOUT, read).await {
        Ok(Ok((files, folders))) => {
            let more = if files + folders >= LIST_LIMIT { " or more" } else { "" };
            say(&mut log, format!("The folder holds {folders} folders and {files} files{more}"));
        }
        Ok(Err(e)) => return failed(log, started, "cannot read the folder", &e.to_string()),
        Err(_) => return failed(log, started, "cannot read the folder", "no answer in 30 seconds"),
    }
    log.push(format!("Result: it works ({:.2} s)", started.elapsed().as_secs_f64()));
    log
}

fn failed(mut log: Vec<String>, started: Instant, step: &str, error: &str) -> Vec<String> {
    log.push(format!("[{:>5.2} s] Failed: {step}", started.elapsed().as_secs_f64()));
    for line in error.lines().filter(|l| !l.trim().is_empty()) {
        log.push(format!("    {line}"));
    }
    let hint = hint_for(error);
    if let Some(hint) = hint {
        log.push(format!("Hint: {hint}"));
    }
    log.push("Result: failed".into());
    log
}

/// The port of an address: the one typed, or the usual one of its protocol.
fn port_of(path: &VfsPath) -> Option<u16> {
    let authority = path.authority();
    let host = authority.rsplit('@').next().unwrap_or(authority);
    let typed = host.rsplit_once(':').filter(|(_, p)| !host.ends_with(']') || p.len() < 6);
    if let Some((_, port)) = typed
        && let Ok(port) = port.parse()
    {
        return Some(port);
    }
    match path.scheme() {
        "sftp" | "ssh" | "agent" => Some(22),
        "smb" => Some(445),
        "davs" | "https" | "s3" => Some(443),
        "dav" | "http" => Some(80),
        "scs" => Some(7443),
        _ => None,
    }
}

/// What a known error usually means, in one line. A small table: add the
/// messages that turn up (the first match wins).
pub fn hint_for(error: &str) -> Option<&'static str> {
    const TABLE: &[(&[&str], &str)] = &[
        (
            &["status_logon_failure", "logon failure", "logon_failure"],
            "Wrong user or password, or the login source was not used: check them",
        ),
        (
            &["host key verification failed", "remote host identification has changed"],
            "The server's host key changed or is not known: check ~/.ssh/known_hosts",
        ),
        (
            &["permission denied", "authentication", "unauthorized", "401"],
            "Check the user name and the key, agent, keyring or ~/.netrc entry for this host",
        ),
        (
            &["refused"],
            "The host answers but nothing listens on that port: check the port and the service",
        ),
        (
            &["resolve", "name or service", "lookup", "no such host"],
            "The host name is not known: check the spelling and the network",
        ),
        (
            &["timed out", "no answer"],
            "The host does not answer: check the address, the port and a firewall",
        ),
        (
            &["certificate", "tls", "ssl"],
            "The certificate is not accepted: check the date, the name and the CA",
        ),
        (&["no such file", "not found", "no such share"], "The folder or share does not exist"),
    ];
    let lower = error.to_lowercase();
    TABLE.iter().find(|(words, _)| words.iter().any(|w| lower.contains(w))).map(|(_, hint)| *hint)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_errors_get_a_hint() {
        let smb = "smb://nas.home:445: Protocol error: STATUS_LOGON_FAILURE";
        assert!(hint_for(smb).unwrap().contains("Wrong user or password"));
        assert!(hint_for("Connection refused (os error 111)").unwrap().contains("nothing listens"));
        assert!(hint_for("Host key verification failed.").unwrap().contains("known_hosts"));
        assert!(hint_for("something nobody has seen").is_none());
    }

    #[test]
    fn the_failed_step_shows_the_whole_error_even_when_it_is_long() {
        let long = format!("Protocol error: {}", "x".repeat(300));
        let log = failed(Vec::new(), Instant::now(), "cannot connect or log in", &long);
        assert!(log.iter().any(|l| l.contains(&"x".repeat(300))), "{log:?}");
        assert!(log.iter().any(|l| l.contains("Failed: cannot connect")));
        assert_eq!(log.last().unwrap(), "Result: failed");
    }

    #[test]
    fn ports_are_the_typed_or_the_usual_one() {
        let port = |s: &str| port_of(&VfsPath::parse(s).unwrap());
        assert_eq!(port("sftp://me@h/x"), Some(22));
        assert_eq!(port("sftp://me@h:2222/x"), Some(2222));
        assert_eq!(port("smb://h/share"), Some(445));
        assert_eq!(port("/tmp"), None);
    }

    #[test]
    fn good_addresses_are_described() {
        let ok = check("sftp://me@nas:2222/srv").unwrap();
        assert_eq!(ok.summary, "SFTP over SSH · host nas · port 2222 · user me");
        assert_eq!(ok.path.to_string(), "sftp://me@nas:2222/srv");
        assert!(check("davs://cloud.example.org/remote.php/dav").is_ok());
        assert!(check("smb://nas/photos").is_ok());
        assert!(check("s3://profile@my-bucket/2026").is_ok());
        assert!(check("scs://[::1]:7443/").is_ok());
        assert!(check("agent://build01").is_ok());
        assert!(check("/tmp").is_ok(), "local paths stay valid");
        assert!(check("file:///tmp").is_ok());
    }

    #[test]
    fn rclone_addresses_are_checked_and_the_patterns_are_all_there() {
        let ok = check("rclone:gdrive:Photos/2026").unwrap();
        assert_eq!(ok.path.to_string(), "rclone://gdrive/Photos/2026");
        assert_eq!(ok.summary, "cloud drive through rclone · remote gdrive");
        assert_eq!(address_text(&ok.path), "rclone:gdrive:Photos/2026");
        assert!(check("rclone:gdrive:").is_ok() && check("rclone:gdrive").is_ok());
        assert!(check("rclone:").unwrap_err().contains("remote is missing"));
        assert!(check("rclone:my drive:x").unwrap_err().contains("not a remote name"));
        assert!(!uses_password(&ok.path));
        assert_eq!(patterns().len(), PATTERN_COUNT);
        assert!(patterns().iter().any(|l| l.contains("rclone:REMOTE:path")));
    }

    #[test]
    fn the_pattern_that_fits_is_found() {
        let at = |t: &str| best_match(t).map(|i| KINDS[i].scheme);
        assert_eq!(at(""), None);
        assert_eq!(at("sm"), Some("smb"));
        assert_eq!(at("davs://h"), Some("davs"));
        assert_eq!(at("dav"), Some("davs"), "the first that starts with it");
        assert_eq!(at("dav://h"), Some("dav"));
        assert_eq!(at("sftp://me@nas/x"), Some("sftp"));
        assert_eq!(at("rclone:gd"), Some("rclone"));
        assert_eq!(at("zzz"), None);
    }

    #[test]
    fn mistakes_are_explained() {
        let bad = |text: &str| check(text).unwrap_err();
        assert!(bad("").contains("Type a location"));
        assert!(bad("ftp://host/x").contains("not supported"));
        assert!(bad("sftp:host/x").contains("write //"));
        assert!(bad("sftp:///x").contains("host is missing"));
        assert!(bad("sftp://me@/x").contains("host"));
        assert!(bad("sftp://@host/x").contains("user name is missing"));
        assert!(bad("sftp://host:99999/x").contains("1 and 65535"));
        assert!(bad("sftp://host:0/x").contains("1 and 65535"));
        assert!(bad("sftp://ho st/x").contains("space"));
        assert!(bad("smb://host").contains("share"));
        assert!(bad("s3://Bad_Bucket/x").contains("bucket"));
        assert!(bad("sftp://bad_host!/x").contains("not a host"));
    }

    #[test]
    fn a_password_in_the_address_is_taken_out_with_a_warning() {
        let ok = check("davs://me:s3cret@cloud.example.org/dav").unwrap();
        assert_eq!(ok.path.to_string(), "davs://me@cloud.example.org/dav");
        assert_eq!(ok.secret.as_deref(), Some("s3cret"));
        assert!(ok.warning.unwrap().contains("plain text"));
        let ok = check("smb://me:@nas/share").unwrap();
        assert_eq!(ok.secret, None, "an empty password is nothing");
        assert!(check("sftp://me@nas/x").unwrap().warning.is_none());
        let lines = hints("davs://me:s3cret@host/x");
        assert!(lines[0].starts_with("✓"), "{lines:?}");
        assert!(lines[1].starts_with("⚠"), "{lines:?}");
    }

    #[test]
    fn the_samples_are_one_per_line_and_say_nothing_of_passwords() {
        let lines = hints("");
        assert!(lines.len() > KINDS.len(), "{lines:?}");
        assert!(lines.iter().any(|l| l.contains("sftp://host[:22]/path") && l.contains("SFTP")));
        assert!(lines.iter().all(|l| !l.to_lowercase().contains("password")), "{lines:?}");
        assert_eq!(hints("sftp://").len(), 2, "only the sftp example fits");
        assert!(!prompt().to_lowercase().contains("password"));
    }

    #[test]
    fn a_part_still_to_type_is_not_an_error_while_typing() {
        let lines = hints("smb://dbuff");
        assert!(lines.iter().all(|l| !l.starts_with('✗')), "{lines:?}");
        assert!(lines.iter().any(|l| l.contains("smb://host[:445]/share[/path]")), "{lines:?}");
        // Enter still refuses it.
        assert!(check("smb://dbuff").unwrap_err().contains("needs the share"));
        assert!(hints("smb://dbuff/share")[0].starts_with("✓"));
    }

    #[test]
    fn hints_follow_the_typing() {
        assert_eq!(hints("sftp://me@nas")[0], "✓ SFTP over SSH · host nas · user me");
        assert_eq!(hints("sftp://me@nas").len(), 1, "one line, no password talk");
        assert!(hints("ftp://x")[0].starts_with("✗ "));
    }

    #[test]
    fn the_examples_that_fit_the_first_characters_stay() {
        let sample =
            |lines: &[String]| lines[1..].iter().map(|l| l.trim().to_owned()).collect::<Vec<_>>();
        for typed in ["s", "sm", "smb", "smb:", "smb://", "SMB://us"] {
            let lines = hints(typed);
            assert!(lines.iter().any(|l| l.contains("smb://host")), "{typed}: {lines:?}");
            assert!(lines.iter().all(|l| !l.starts_with('✗')), "{typed}: {lines:?}");
        }
        assert_eq!(sample(&hints("sm")).len(), 1);
        assert!(sample(&hints("s")).len() >= 3, "sftp, smb, s3, scs fit s");
        assert_eq!(hints("dav").len(), 3, "dav:// and davs://");
        // Two characters that fit nothing are not called wrong yet.
        assert_eq!(hints("xy"), examples());
        // Three that fit nothing and are no path are.
        assert!(hints("xyz")[0].starts_with("✗ Invalid address"), "{:?}", hints("xyz"));
        // Paths are checked as paths, with no complaint about absoluteness
        // before anything is typed.
        assert!(hints("/tmp")[0].starts_with('✓'), "{:?}", hints("/tmp"));
        assert!(hints("~")[0].starts_with(['✓', '✗']));
    }

    #[test]
    fn user_and_host_are_read_from_the_address() {
        let path = VfsPath::parse("smb://me@nas:445/share").unwrap();
        assert_eq!(user_of(&path).as_deref(), Some("me"));
        assert_eq!(host_of(&path), "nas");
        assert!(uses_password(&path));
        let bare = VfsPath::parse("davs://cloud.example.org/dav").unwrap();
        assert_eq!(user_of(&bare), None);
        assert_eq!(
            with_user(&bare, "zoe").unwrap().to_string(),
            "davs://zoe@cloud.example.org/dav"
        );
        for uri in ["sftp://me@nas/", "agent://me@nas/", "s3://bucket/", "dav://nas/"] {
            assert!(uses_password(&VfsPath::parse(uri).unwrap()), "{uri}");
        }
        assert!(!uses_password(&VfsPath::parse("scs://nas:7443/").unwrap()));
    }

    #[tokio::test]
    async fn a_test_tells_each_step_and_the_verdict() {
        let registry = Arc::new(ProviderRegistry::new());
        let log = run_test(registry.clone(), "sftp://".into()).await;
        assert!(log.last().unwrap().contains("not tested"), "{log:?}");
        // Something listens: the host resolves, TCP connects, the empty
        // registry then has no provider to log in with.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let log = run_test(registry.clone(), format!("sftp://me@127.0.0.1:{port}/srv")).await;
        let text = log.join("\n");
        assert!(text.contains("Target: sftp on 127.0.0.1 port"), "{text}");
        assert!(text.contains("TCP connection to 127.0.0.1"), "{text}");
        assert!(text.contains("Opening the sftp:// connection"), "{text}");
        assert!(text.contains("Failed: cannot connect"), "{text}");
        assert!(text.contains("no provider"), "{text}");
        assert_eq!(log.last().unwrap(), "Result: failed");
        // Nothing listens: the step that failed is the TCP connection.
        drop(listener);
        let log = run_test(registry, format!("sftp://me@127.0.0.1:{port}/srv")).await;
        let text = log.join("\n");
        assert!(text.contains("Failed: cannot reach the host"), "{text}");
        assert!(text.contains("Hint: The host answers but nothing listens"), "{text}");
        assert_eq!(log.last().unwrap(), "Result: failed");
    }
}
