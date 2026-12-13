# 0075. Cloud drives through the system rclone, served as local WebDAV

Status: accepted (0.9.7, Daniele 2026-12-13)

Builds on [0010](0010-webdav.md) (the WebDAV engine).

## Context

People keep files in Google Drive, Dropbox, OneDrive and a hundred other services.
Pairnox should browse them like any folder, without ever handling their credentials
(OAuth tokens, refresh tokens, service keys), and without a client library per service.
rclone already speaks all of them, keeps their logins in its own configuration, and
can serve any remote as WebDAV.

## Decision

- **Address**: `rclone:REMOTE:path`, where REMOTE is a remote made with `rclone config`.
  `VfsPath::parse` accepts it and holds it as `rclone://REMOTE/path` (the authority is the
  remote); the connection form shows it back as `rclone:REMOTE:path`.
- **A provider that is the WebDAV engine.** Crate `pnxr-rclone`, scheme `rclone`. On the
  first use of a remote the factory (1) runs `rclone listremotes` and refuses a remote
  that is not there, naming the ones that are; (2) starts `rclone serve webdav REMOTE:` in
  the background, bound to `127.0.0.1` on a free port; (3) waits until the port accepts
  connections (a poll, every 100 ms, up to 30 s; a process that ends first is reported
  with the last lines it wrote on stderr); (4) returns a `WebDavProvider` pointed at
  `http://127.0.0.1:PORT` with the scheme `rclone`. No new protocol code.
- **Login of the local server.** A random password of 24 bytes (`getrandom`), new for every
  connection and user `pnxr`. It goes to rclone in the environment (`RCLONE_USER`,
  `RCLONE_PASS`), not in the arguments, which every user of the computer can read with
  `ps`. It is never written to the settings or to a log.
- **Lifetime.** The provider owns the process (`WebDavProvider::with_guard`); dropping the
  provider (the connection is forgotten, or the program ends) kills it
  (`kill_on_drop`). Not covered: a program killed by force (Windows has no parent-death
  signal without a job object, and `unsafe` code is denied in this workspace); rclone then
  ends when its port is not used, which is a known limit.
- **Errors**: rclone not found (names `PNXR_RCLONE`), remote unknown (lists the remotes),
  server did not start (rclone's own last lines).
- **Settings**: only the environment for now: `PNXR_RCLONE` (full path of the program,
  needed on Windows when it is not in the `PATH`) and `PNXR_RCLONE_FLAGS` (extra flags for
  `serve webdav`, for example `--vfs-cache-mode full`). A settings entry can come later.

## Alternatives considered

- A native Google Drive client: a client per service, OAuth in Pairnox, credentials to keep.
- `rclone mount`: needs FUSE (macFUSE, WinFsp) and root-like set-up; WebDAV needs nothing.
- `rclone rcd`: a management API, not a file protocol; every operation would be new code.

## Consequences

Cloud services work with every command (copy, search, viewer, the queue). rclone must be
installed and configured by the user. The address is not a URL with a host, so the
connection form has no login rows for it.
