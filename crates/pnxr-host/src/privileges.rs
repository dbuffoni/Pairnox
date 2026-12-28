//! What a script of the user may do: the `privileges` line of its header.
//!
//! ```text
//! // privileges: read=other, write=panel, run=bsdtar+git, net=api.example.com, api=*
//! ```
//!
//! Five switches, each with a scope. A script with no such line keeps what
//! scripts always had: it changes files of the active panel's folder, reads
//! the other panel's folder, calls any function of an allowed plugin, and
//! runs no program and reaches no network. Whoever writes the script writes
//! the line too: it is the user's own file, and the Privileges tab of the
//! script editor shows and changes it. A script cannot change its own line
//! (it is read once, when the script starts).

use pnxr_vfs::VfsPath;

use crate::permissions::Permissions;

/// Where a script may read (besides what it may change).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    /// Nothing outside the scope of the other switch.
    None,
    /// The folder of the active panel.
    Panel,
    /// The folder of the other panel.
    Other,
    /// Any file the user can reach.
    Any,
}

impl Reach {
    fn word(self) -> &'static str {
        match self {
            Reach::None => "none",
            Reach::Panel => "panel",
            Reach::Other => "other",
            Reach::Any => "any",
        }
    }

    fn parse(word: &str) -> Option<Reach> {
        Some(match word {
            "none" | "off" => Reach::None,
            "panel" => Reach::Panel,
            "other" => Reach::Other,
            "any" | "all" => Reach::Any,
            _ => return None,
        })
    }
}

/// The five privileges of a script.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Privileges {
    /// Reading files outside the panel it was started on.
    pub read: Reach,
    /// Changing files: write, rename, move, delete, pack, unpack.
    pub write: Reach,
    /// Programs it may start, by bare name.
    pub run: Vec<String>,
    /// Hosts it may fetch from (`api.example.com`, `*.example.com`).
    pub net: Vec<String>,
    /// Plugin functions it may call (`text.*`, `*`); empty: none.
    pub api: Vec<String>,
}

impl Default for Privileges {
    /// What scripts could always do.
    fn default() -> Self {
        Privileges {
            read: Reach::Other,
            write: Reach::Panel,
            run: Vec::new(),
            net: Vec::new(),
            api: vec!["*".into()],
        }
    }
}

/// The text of the `privileges` line in the header of `source`, if any.
pub fn header_line(source: &str) -> Option<&str> {
    for line in source.lines() {
        let line = line.trim();
        let Some(comment) = line.strip_prefix("//") else {
            if line.is_empty() || line.starts_with("#!") {
                continue;
            }
            return None;
        };
        if let Some((key, value)) = comment.trim().split_once(':')
            && key.trim() == "privileges"
        {
            return Some(value.trim());
        }
    }
    None
}

impl Privileges {
    /// The privileges `source` asks for in its header; a script with no
    /// line has the default. A line that cannot be understood is an error
    /// (the script does not start with more than the user meant).
    pub fn of_source(source: &str) -> Result<Privileges, String> {
        match header_line(source) {
            Some(line) => Privileges::parse(line),
            None => Ok(Privileges::default()),
        }
    }

    /// Reads `read=other, write=panel, run=a+b, net=h, api=*`; what is not
    /// named is off.
    pub fn parse(line: &str) -> Result<Privileges, String> {
        let mut p = Privileges {
            read: Reach::None,
            write: Reach::None,
            run: Vec::new(),
            net: Vec::new(),
            api: Vec::new(),
        };
        for part in line.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            let Some((key, value)) = part.split_once('=') else {
                return Err(format!("privileges: \"{part}\" is not key=value"));
            };
            let (key, value) = (key.trim(), value.trim());
            let list = || -> Vec<String> {
                value
                    .split('+')
                    .map(str::trim)
                    .filter(|s| !s.is_empty() && *s != "none" && *s != "off")
                    .map(str::to_owned)
                    .collect()
            };
            match key {
                "read" | "write" => {
                    let reach = Reach::parse(value).ok_or_else(|| {
                        format!("privileges: {key}={value}: use none, panel, other or any")
                    })?;
                    if key == "read" {
                        p.read = reach;
                    } else {
                        p.write = reach;
                    }
                }
                "run" => p.run = list(),
                "net" => p.net = list(),
                "api" => p.api = list(),
                other => return Err(format!("privileges: unknown switch \"{other}\"")),
            }
        }
        Ok(p)
    }

    /// The header line for these privileges.
    pub fn to_line(&self) -> String {
        let list = |items: &[String]| {
            if items.is_empty() { "none".to_owned() } else { items.join("+") }
        };
        format!(
            "read={}, write={}, run={}, net={}, api={}",
            self.read.word(),
            self.write.word(),
            list(&self.run),
            list(&self.net),
            list(&self.api),
        )
    }

    /// The permissions to run with. `panel` and `other` are the folders the
    /// script was started on.
    pub fn permissions(&self, panel: &VfsPath, other: &VfsPath) -> Permissions {
        let mut p = match (self.read, self.write) {
            (Reach::Any, Reach::Any) => Permissions::all(),
            _ => Permissions::none(),
        };
        let place = |reach: Reach| match reach {
            Reach::Panel => Some(panel.clone()),
            Reach::Other => Some(other.clone()),
            _ => None,
        };
        // What may be changed may be read; reading everywhere needs the
        // host's `all`, which `check` only allows together with writing.
        if self.write != Reach::Any {
            if let Some(folder) = place(self.write) {
                p.allow_write(folder);
            }
            if let Some(folder) = place(self.read) {
                p.allow_read(folder);
            }
        }
        for program in &self.run {
            p.allow_run(program);
        }
        for host in &self.net {
            p.allow_network(host);
        }
        for api in &self.api {
            p.allow_api(api);
        }
        p
    }

    /// Reading anywhere while changing only in a scope cannot be told to the
    /// host (its `all` is both), so it is refused up front.
    pub fn check(&self) -> Result<(), String> {
        if self.read == Reach::Any && self.write != Reach::Any {
            return Err("privileges: read=any needs write=any too (reading everywhere \
                        also allows changing everywhere); use read=other or write=any"
                .into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_line_is_what_scripts_always_had() {
        let p = Privileges::of_source("// title: x\nlet a = 1;\n").unwrap();
        assert_eq!(p, Privileges::default());
        assert_eq!(p.to_line(), "read=other, write=panel, run=none, net=none, api=*");
    }

    #[test]
    fn a_line_is_read_and_written_back() {
        let p = Privileges::of_source(
            "// privileges: read=none, write=none, run=bsdtar+git, net=a.test+*.b.test, api=text.*\n",
        )
        .unwrap();
        assert_eq!(p.read, Reach::None);
        assert_eq!(p.run, ["bsdtar", "git"]);
        assert_eq!(p.net, ["a.test", "*.b.test"]);
        assert_eq!(Privileges::parse(&p.to_line()).unwrap(), p);
    }

    #[test]
    fn what_is_not_named_is_off() {
        let p = Privileges::parse("write=panel").unwrap();
        assert_eq!((p.read, p.write), (Reach::None, Reach::Panel));
        assert!(p.api.is_empty());
    }

    #[test]
    fn a_line_that_makes_no_sense_is_an_error() {
        assert!(Privileges::parse("read=everywhere").is_err());
        assert!(Privileges::parse("fly=yes").is_err());
        assert!(Privileges::parse("read").is_err());
        assert!(Privileges::parse("read=any, write=panel").unwrap().check().is_err());
    }

    #[test]
    fn the_permissions_follow_each_switch() {
        let panel = VfsPath::from_local("/work/panel").unwrap();
        let other = VfsPath::from_local("/work/other").unwrap();
        let p = Privileges::parse("read=other, write=panel, run=git, net=a.test, api=text.*")
            .unwrap()
            .permissions(&panel, &other);
        assert!(p.check_run("git").is_ok() && p.check_run("rm").is_err());
        assert!(p.check_network("a.test").is_ok() && p.check_network("b.test").is_err());
        assert!(p.check_api("text.upper").is_ok() && p.check_api("files.all").is_err());
        let none = Privileges::parse("").unwrap().permissions(&panel, &other);
        assert!(none.check_run("git").is_err() && none.check_api("text.upper").is_err());
        let default = Privileges::default().permissions(&panel, &other);
        assert!(default.check_run("git").is_err() && default.check_network("a.test").is_err());
        assert!(default.check_api("anything.at_all").is_ok());
    }
}
