//! Opening a file or folder with the system's default program: `xdg-open`
//! (or `gio open`) on Linux, `open` on macOS, the URL handler of the shell on
//! Windows. The program is started without a shell (the path is one
//! argument), detached from the terminal and with its output discarded, so
//! it cannot write on the screen of the text interface.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The command lines to try for `path`, first choice first. `PNXR_OPENER`
/// (a program name) replaces them all: tests and unusual systems.
pub fn commands(path: &Path, os: &str, override_program: Option<&str>) -> Vec<Vec<String>> {
    let file = path.display().to_string();
    if let Some(program) = override_program.filter(|p| !p.trim().is_empty()) {
        return vec![vec![program.to_owned(), file]];
    }
    match os {
        "macos" => vec![vec!["open".into(), file]],
        "windows" => vec![vec!["rundll32".into(), "url.dll,FileProtocolHandler".into(), file]],
        _ => vec![vec!["xdg-open".into(), file.clone()], vec!["gio".into(), "open".into(), file]],
    }
}

/// Opens `path`. A relative path is made absolute first, so a name that
/// starts with a dash is never read as an option.
pub fn open(path: &Path) -> Result<(), String> {
    let path = std::path::absolute(path).unwrap_or_else(|_| PathBuf::from(path));
    let choice = std::env::var("PNXR_OPENER").ok();
    let candidates = commands(&path, std::env::consts::OS, choice.as_deref());
    let mut last = String::from("no program to open files with");
    for line in candidates {
        match spawn(&line) {
            Ok(()) => return Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                last = format!("{} is not installed", line[0]);
            }
            Err(e) => return Err(format!("{}: {e}", line[0])),
        }
    }
    Err(last)
}

fn spawn(line: &[String]) -> std::io::Result<()> {
    let mut command = Command::new(&line[0]);
    command.args(&line[1..]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // Its own process group: a Ctrl+C meant for the terminal does not reach it.
        command.process_group(0);
    }
    let mut child = command.spawn()?;
    // Reaped in the background so it does not stay a zombie; never waited for here.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_path_is_one_argument_on_every_system() {
        let odd = Path::new("/tmp/-rf a 'b' \"c\" $HOME.txt");
        for os in ["linux", "macos", "windows"] {
            for line in commands(odd, os, None) {
                assert_eq!(line.last().unwrap(), &odd.display().to_string(), "{os}: {line:?}");
                assert!(!line[0].contains(' '));
            }
        }
        assert_eq!(commands(odd, "linux", None)[0][0], "xdg-open");
        assert_eq!(commands(odd, "linux", None)[1][..2], ["gio", "open"]);
        assert_eq!(commands(odd, "macos", None)[0][0], "open");
        assert_eq!(commands(odd, "windows", None)[0][0], "rundll32");
    }

    #[test]
    fn the_override_replaces_the_system_program() {
        let lines = commands(Path::new("/a"), "linux", Some("my-opener"));
        assert_eq!(lines, vec![vec!["my-opener".to_owned(), "/a".to_owned()]]);
        assert_eq!(commands(Path::new("/a"), "linux", Some("  ")).len(), 2);
    }

    #[test]
    fn a_missing_program_is_an_error_not_a_panic() {
        let err = spawn(&["pnxr-no-such-opener-program".into(), "/x".into()]).unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::NotFound);
    }
}
