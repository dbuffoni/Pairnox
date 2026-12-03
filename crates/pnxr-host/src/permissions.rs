//! What a script may touch.
//!
//! Nothing by default. The user grants locations for reading or for
//! writing (which includes reading), or everything; every operation checks
//! the locations it uses before doing anything. A location inside an
//! archive counts as its archive file, so allowing a folder allows reading
//! the archives in it.

use pnxr_vfs::VfsPath;

/// How an operation uses a location.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    /// Listing, details, reading.
    Read,
    /// Creating, changing or removing.
    Write,
}

/// The locations a script may use.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Permissions {
    read: Vec<VfsPath>,
    write: Vec<VfsPath>,
    run: Vec<String>,
    network: Vec<String>,
    events: bool,
    local_network: bool,
    all: bool,
    apis: Vec<String>,
    /// For a function a plugin provides: what the caller may touch too.
    limit: Option<Box<Permissions>>,
}

impl Permissions {
    /// No access at all.
    pub fn none() -> Self {
        Permissions::default()
    }

    /// Access to everything the user can reach.
    pub fn all() -> Self {
        Permissions { all: true, ..Permissions::default() }
    }

    /// Allows reading `location` and everything below it.
    pub fn allow_read(&mut self, location: VfsPath) -> &mut Self {
        self.read.push(location);
        self
    }

    /// Allows reading and changing `location` and everything below it.
    pub fn allow_write(&mut self, location: VfsPath) -> &mut Self {
        self.write.push(location);
        self
    }

    /// Allows starting the program called `name` (a bare name looked up on
    /// the PATH, never a path). `all` does not include programs.
    pub fn allow_run(&mut self, name: &str) -> &mut Self {
        self.run.push(name.to_owned());
        self
    }

    /// Allows fetching from `host`: a name (`api.example.com`) or a
    /// subdomain pattern (`*.example.com`). A pattern never matches an
    /// address or `localhost`; those need to be named.
    pub fn allow_network(&mut self, host: &str) -> &mut Self {
        self.network.push(host.to_ascii_lowercase());
        self
    }

    /// Lets a listed host be an address or `localhost`, and lets names lead
    /// to the user's own machine or network. For tests of the host only: no
    /// plugin manifest can ask for it.
    #[doc(hidden)]
    pub fn allow_local_network(&mut self) -> &mut Self {
        self.local_network = true;
        self
    }

    /// Whether local addresses may be reached (tests only).
    pub fn local_network(&self) -> bool {
        self.local_network
    }

    /// Allows calling the functions of other plugins: `namespace.name`, or
    /// `namespace.*` for a whole namespace, or `*` for all of them (for the
    /// user's own scripts).
    pub fn allow_api(&mut self, name: &str) -> &mut Self {
        self.apis.push(name.to_owned());
        self
    }

    /// Checks that the script may call the function `name`.
    pub fn check_api(&self, name: &str) -> Result<(), String> {
        if self.apis.iter().any(|a| a == "*" || pnxr_api::api_allows(a, name)) {
            Ok(())
        } else {
            Err(format!(
                "{name}: the plugin has no permission to call this function (\"apis\" in permissions)"
            ))
        }
    }

    /// Narrows these permissions to what `caller` may touch as well: a
    /// plugin that answers a call never reaches a file the caller could
    /// not (programs and hosts stay the plugin's own).
    pub fn limited_by(mut self, caller: &Permissions) -> Self {
        self.limit = Some(Box::new(caller.clone()));
        self
    }

    /// Allows reacting to events (a handler started by a change).
    pub fn allow_events(&mut self) -> &mut Self {
        self.events = true;
        self
    }

    /// Whether the plugin may react to events.
    pub fn events(&self) -> bool {
        self.events
    }

    /// Checks that the script may fetch from `host`.
    pub fn check_network(&self, host: &str) -> Result<(), String> {
        let host = host.to_ascii_lowercase();
        let named = !host.is_empty()
            && host != "localhost"
            && host.parse::<std::net::IpAddr>().is_err()
            && !host.starts_with('[');
        let ok = (named || self.local_network)
            && self.network.iter().any(|allowed| match allowed.strip_prefix("*.") {
                Some(domain) => {
                    host.len() > domain.len() + 1 && host.ends_with(&format!(".{domain}"))
                }
                None => allowed == &host,
            });
        if ok {
            Ok(())
        } else {
            Err(format!("{host}: the plugin has no permission to reach this host"))
        }
    }

    /// Checks that the script may start `program`.
    pub fn check_run(&self, program: &str) -> Result<(), String> {
        if program.is_empty() || program.contains(['/', '\\']) {
            return Err(format!(
                "{program:?}: a program is named without a folder (it is looked up on the PATH)"
            ));
        }
        if self.run.iter().any(|allowed| allowed == program) {
            Ok(())
        } else {
            Err(format!("{program}: the plugin has no permission to run this program"))
        }
    }

    /// Checks `path` for `access`; the error names the missing permission.
    pub fn check(&self, path: &VfsPath, access: Access) -> Result<(), String> {
        if let Some(caller) = &self.limit {
            caller.check(path, access)?;
        }
        if self.all {
            return Ok(());
        }
        let target = outermost(path);
        let inside = |granted: &Vec<VfsPath>| granted.iter().any(|base| target.starts_with(base));
        let allowed = match access {
            Access::Read => inside(&self.read) || inside(&self.write),
            // Archives are read-only, so a path inside one is never written.
            Access::Write => path.container().is_none() && inside(&self.write),
        };
        if allowed {
            Ok(())
        } else {
            let flag = if access == Access::Read { "--allow-read" } else { "--allow-write" };
            Err(format!("{path}: the script has no permission for this location (pnxr run {flag})"))
        }
    }
}

/// The archive file holding `path` (through any nesting), or `path` itself.
fn outermost(path: &VfsPath) -> &VfsPath {
    match path.container() {
        Some(container) => outermost(container),
        None => path,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(text: &str) -> VfsPath {
        VfsPath::parse(text).unwrap()
    }

    #[test]
    fn nothing_is_allowed_by_default() {
        let none = Permissions::none();
        assert!(none.check(&path("/tmp/x"), Access::Read).is_err());
        assert!(Permissions::all().check(&path("sftp://h/etc"), Access::Write).is_ok());
    }

    #[test]
    fn grants_cover_what_is_below() {
        let mut p = Permissions::none();
        p.allow_read(path("/data/in")).allow_write(path("sftp://host/out"));
        assert!(p.check(&path("/data/in/a/b"), Access::Read).is_ok());
        assert!(p.check(&path("/data/in/a"), Access::Write).is_err());
        assert!(p.check(&path("/data/inside"), Access::Read).is_err());
        assert!(p.check(&path("/data/in/../secret"), Access::Read).is_err(), "normalized first");
        assert!(p.check(&path("sftp://host/out/new"), Access::Write).is_ok());
        assert!(p.check(&path("sftp://host/out/new"), Access::Read).is_ok());
        assert!(p.check(&path("sftp://other/out"), Access::Read).is_err());
        let error = p.check(&path("/etc"), Access::Write).unwrap_err();
        assert!(error.contains("--allow-write"), "{error}");
    }

    #[test]
    fn only_listed_hosts_are_reached() {
        let mut p = Permissions::none();
        p.allow_network("api.example.com").allow_network("*.cdn.test");
        assert!(p.check_network("api.example.com").is_ok());
        assert!(p.check_network("API.example.com").is_ok());
        assert!(p.check_network("img.cdn.test").is_ok());
        assert!(p.check_network("cdn.test").is_err(), "a pattern needs a subdomain");
        assert!(p.check_network("evil.com").is_err());
        assert!(p.check_network("localhost").is_err());
        assert!(p.check_network("127.0.0.1").is_err());
        let mut local = Permissions::none();
        local.allow_network("127.0.0.1").allow_network("*.1");
        assert!(local.check_network("127.0.0.1").is_err(), "never an address");
        assert!(local.check_network("10.0.0.1").is_err(), "patterns never match addresses");
        assert!(Permissions::all().check_network("example.com").is_err(), "all is files only");
    }

    #[test]
    fn only_named_programs_run() {
        let mut p = Permissions::none();
        p.allow_run("bsdtar");
        assert!(p.check_run("bsdtar").is_ok());
        assert!(p.check_run("7z").is_err());
        assert!(p.check_run("/usr/bin/bsdtar").is_err(), "no paths");
        assert!(p.check_run("").is_err());
        assert!(Permissions::all().check_run("bsdtar").is_err(), "all is files only");
    }

    #[test]
    fn archives_count_as_their_file() {
        let mut p = Permissions::none();
        p.allow_write(path("/data"));
        let inside = path("zip:///data/a.zip!/docs/readme");
        assert!(p.check(&inside, Access::Read).is_ok());
        assert!(p.check(&inside, Access::Write).is_err(), "archives are read-only");
        assert!(p.check(&path("zip:///other/a.zip!/x"), Access::Read).is_err());
    }
}

#[cfg(test)]
mod network_tests {
    use super::Permissions;

    #[test]
    fn local_addresses_are_never_allowed_even_when_listed() {
        let mut p = Permissions::none();
        p.allow_network("127.0.0.1").allow_network("localhost").allow_network("example.org");
        assert!(p.check_network("127.0.0.1").is_err());
        p.allow_local_network();
        assert!(p.check_network("127.0.0.1").is_ok(), "tests may");
        let mut p = Permissions::none();
        p.allow_network("127.0.0.1").allow_network("localhost").allow_network("example.org");
        assert!(p.check_network("localhost").is_err());
        assert!(p.check_network("example.org").is_ok());
    }
}
