//! `ssh` runs the program itself as its password helper (SC-409): it prints
//! the password exactly as given, including characters `cmd.exe` would
//! interpret, and leaves no helper file behind.

use assert_cmd::Command;

#[test]
fn the_password_helper_prints_the_password_verbatim() {
    for password in ["pa ss", "a&b^c%d|e<f>g", "trailing ", "bang!%PATH%", "quote\"'"] {
        let temp = tempfile::TempDir::new().unwrap();
        let out = Command::cargo_bin("pnxr")
            .unwrap()
            .env("TMPDIR", temp.path())
            .env("TEMP", temp.path())
            .env("PNXR_SSH_ASKPASS", "1")
            .env("PNXR_SSH_PASSWORD", password)
            .arg("Password: ")
            .output()
            .unwrap();
        assert!(out.status.success());
        assert_eq!(String::from_utf8_lossy(&out.stdout), format!("{password}\n"));
        assert_eq!(std::fs::read_dir(temp.path()).unwrap().count(), 0, "no helper file");
    }
}

#[test]
fn without_the_marker_it_is_the_normal_program() {
    let out = Command::cargo_bin("pnxr")
        .unwrap()
        .env("PNXR_SSH_PASSWORD", "secret")
        .arg("--version")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("pnxr") && !text.contains("secret"));
}
