//! Add or edit a connection: one form. The address, the name, where
//! the login is kept, the user and the password (or the keys of S3), and
//! Ctrl+T to test the connection with what is typed.

use pnxr_secrets::netrc;
use pnxr_vfs::VfsPath;

use super::*;
use crate::connections::{
    self, check, host_of, profile_of, user_of, uses_keys, uses_password, with_user,
};
use crate::dialogs::{ConnectionState, FormDialog, FormPurpose};
use crate::form::{Control, Form, FormEvent, FormKey, Kind};

const ASK: &str = "Ask each time";
const SAVE_PASSWORD: &str = "Save in the keyring";
const SAVE_KEYS: &str = "Save in ~/.aws/credentials";
const KEEP: &str = "Keep as it is";
/// The lines under the address that list the patterns: all of them, always.
const PATTERNS: [&str; connections::PATTERN_COUNT] =
    ["pat1", "pat2", "pat3", "pat4", "pat5", "pat6", "pat7", "pat8"];

/// Whether `name` is acceptable as a user name.
fn valid_user(user: &str) -> bool {
    !user.is_empty() && !user.contains(|c: char| c.is_whitespace() || c == '@' || c == ':')
}

impl App {
    /// The form for a new connection (`edit` `None`) or for changing a saved
    /// one.
    pub(super) fn ask_connection(&mut self, edit: Option<(String, String)>) {
        let (address, name, login) = match &edit {
            Some((name, uri)) => {
                (uri.clone(), name.clone(), if self.connection_asks(uri) { 0 } else { 2 })
            }
            None => (String::new(), String::new(), 2),
        };
        // The user (or the S3 profile) lives in a field of its own: the address
        // shows protocol, host, port and path only.
        let parsed = VfsPath::parse(&address).ok();
        let user = parsed.as_ref().and_then(user_of).unwrap_or_default();
        let (user, profile) = match &parsed {
            Some(p) if uses_keys(p) => (String::new(), user),
            _ => (user, String::new()),
        };
        let address = match &parsed {
            Some(p) if connections::check(&address).is_ok() => connections::address_text(p),
            _ => address,
        };
        let form = Form::new(
            if edit.is_some() { "Edit connection" } else { "Connection" },
            "save",
            vec![
                Control::text("address", "Address ", &address),
                Control::read_only("summary", "", ""),
                Control::read_only("pat1", "", ""),
                Control::read_only("pat2", "", ""),
                Control::read_only("pat3", "", ""),
                Control::read_only("pat4", "", ""),
                Control::read_only("pat5", "", ""),
                Control::read_only("pat6", "", ""),
                Control::read_only("pat7", "", ""),
                Control::read_only("pat8", "", ""),
                Control::text("name", "Name    ", &name),
                Control::option("login", "Login", &[ASK, SAVE_PASSWORD, KEEP], login).on_row(3),
                Control::text("user", "User    ", &user).width(18).on_row(4),
                Control::text("profile", "Profile ", &profile).width(18).on_row(4),
                Control::password("password", "Password").width(18).on_row(4),
                Control::text("access", "Access key", "").width(24).on_row(5),
                Control::password("secret", "Secret").width(24).on_row(5),
                Control::check("show", "Show", false).on_row(6),
                Control::read_only("test", "", ""),
            ],
        )
        .with_keys(&[FormKey::Test])
        // The form keeps one size while it is typed in: the patterns are always
        // there, and the login rows that come and go have their room; the
        // slack takes what Enter or the test says.
        .with_reserve(connections::PATTERN_COUNT + 8, connections::PATTERN_COUNT + 8);
        let state = ConnectionState {
            edit,
            suggested: String::new(),
            address: String::from("\u{0}"),
            testing: None,
        };
        let mut dialog = FormDialog { form, purpose: FormPurpose::Connection(Box::new(state)) };
        if let FormPurpose::Connection(state) = &mut dialog.purpose {
            self.sync_connection(&mut dialog.form, state);
        }
        self.overlay = Some(Overlay::Form(dialog));
    }

    /// Brings the form in line with the address: what it is, which login
    /// fields apply, the name it suggests.
    fn sync_connection(&self, form: &mut Form, state: &mut ConnectionState) {
        let address = form.value("address");
        let changed = address != state.address;
        let checked = check(&address);
        let (mut password_kind, mut keys_kind) = (false, false);
        let typed = address.trim();
        // The patterns are always listed, the one that fits what is typed stands
        // out. The address itself is red until it is valid and blue once it is:
        // nothing is said about what is wrong while typing.
        for (n, line) in connections::patterns().iter().enumerate() {
            form.set_line(PATTERNS[n], line);
            form.set_marked(PATTERNS[n], connections::best_match(typed) == Some(n));
        }
        form.set_error("address", None);
        form.set_validity("address", (!typed.is_empty()).then_some(checked.is_ok()));
        match &checked {
            Ok(ok) => {
                let how = ok.password.map(|p| format!(" · login: {p}")).unwrap_or_default();
                form.set_line("summary", &format!("{}{how}", ok.summary));
                password_kind = uses_password(&ok.path) && !uses_keys(&ok.path);
                keys_kind = uses_keys(&ok.path);
                if changed {
                    if let Some(user) = user_of(&ok.path) {
                        form.set_text(if keys_kind { "profile" } else { "user" }, &user);
                    }
                    if let Some(secret) = &ok.secret {
                        form.set_text("password", secret);
                    }
                    let suggestion = crate::drives::suggested_name(&ok.path);
                    let name = form.value("name");
                    if name.is_empty() || name == state.suggested {
                        form.set_text("name", &suggestion);
                    }
                    state.suggested = suggestion;
                }
            }
            Err(_) => form.set_line("summary", connections::PATTERNS_TITLE),
        }
        state.address = form.value("address");
        let needs_login = password_kind || keys_kind;
        form.set_hidden("login", !needs_login);
        form.set_hidden("user", !password_kind);
        form.set_hidden("profile", !keys_kind);
        form.set_hidden("password", !password_kind);
        form.set_hidden("access", !keys_kind);
        form.set_hidden("secret", !keys_kind);
        form.set_hidden("show", !needs_login);
        // What "Save" means depends on where the login is kept.
        if let Some(c) = form.control_mut("login") {
            let save = if keys_kind { SAVE_KEYS } else { SAVE_PASSWORD };
            c.kind = Kind::Option(vec![ASK.to_owned(), save.to_owned(), KEEP.to_owned()]);
        }
        let shown = form.checked("show");
        form.show_secret(&["password", "secret"], shown);
    }

    /// A key in the connection form.
    pub(super) fn connection_form_key(
        &mut self,
        mut dialog: FormDialog,
        mut state: Box<ConnectionState>,
        press: KeyPress,
    ) -> Option<Overlay> {
        let was_in_address = dialog.form.focused_id() == Some("address");
        let event = dialog.form.key(&press);
        // Leaving the address: the user it holds moves to its field and the
        // address keeps protocol, host, port and path (not while it is typed).
        if was_in_address && dialog.form.focused_id() != Some("address") {
            Self::move_user_out_of_address(&mut dialog.form);
        }
        match event {
            FormEvent::Cancel => return None,
            FormEvent::Help => {
                let mut help = MessageDialog::help("Connection", connection_help_lines());
                help.back_stash = true;
                self.stash = Some(Overlay::Form(FormDialog {
                    purpose: FormPurpose::Connection(state),
                    ..dialog
                }));
                return Some(Overlay::Message(help));
            }
            FormEvent::Key(FormKey::Test) => {
                state.testing = self.test_connection_form(&mut dialog.form);
            }
            FormEvent::Submit => {
                if self.connection_submit(&mut dialog.form, &state) {
                    return None;
                }
            }
            FormEvent::Changed | FormEvent::None | FormEvent::Key(_) => {}
        }
        self.sync_connection(&mut dialog.form, &mut state);
        Some(Overlay::Form(FormDialog { purpose: FormPurpose::Connection(state), ..dialog }))
    }

    /// Takes `user@` out of the address text (the user is in its own field).
    fn move_user_out_of_address(form: &mut Form) {
        if let Ok(ok) = check(&form.value("address"))
            && let Some(user) = user_of(&ok.path)
        {
            form.set_text(if uses_keys(&ok.path) { "profile" } else { "user" }, &user);
            form.set_text("address", &connections::address_text(&ok.path));
        }
    }

    /// Where the form's address goes with the user typed beside it.
    fn connection_location(form: &Form, path: &VfsPath) -> Result<VfsPath, String> {
        if uses_keys(path) {
            let profile = form.value("profile").trim().to_owned();
            if profile.is_empty() || user_of(path) == Some(profile.clone()) {
                return Ok(path.clone());
            }
            if !valid_user(&profile) {
                return Err("A profile name has no spaces, @ or :".into());
            }
            return with_user(path, &profile)
                .ok_or_else(|| "A profile name has no spaces, @ or :".into());
        }
        let user = form.value("user").trim().to_owned();
        if user.is_empty() || !uses_password(path) || user_of(path) == Some(user.clone()) {
            return Ok(path.clone());
        }
        if !valid_user(&user) {
            return Err("A user name has no spaces, @ or :".into());
        }
        with_user(path, &user).ok_or_else(|| "A user name has no spaces, @ or :".into())
    }

    /// Ctrl+T: tests the connection as typed; the answer lands in the form.
    fn test_connection_form(&mut self, form: &mut Form) -> Option<u64> {
        form.set_error("address", None);
        let checked = match check(&form.value("address")) {
            Ok(c) => c,
            Err(_) => {
                // No message: the address is red.
                if let Some(at) = form.controls.iter().position(|c| c.id == "address") {
                    form.focus = at;
                }
                return None;
            }
        };
        let path = match Self::connection_location(form, &checked.path) {
            Ok(p) => p,
            Err(e) => {
                form.set_error("user", Some(e));
                return None;
            }
        };
        let password = form.value("password");
        let secret =
            if password.is_empty() { checked.secret.unwrap_or_default() } else { password };
        if !secret.is_empty()
            && let Some(user) = user_of(&path)
        {
            netrc::set_session(&host_of(&path), &user, &secret);
            self.context.registry.forget(&path);
        }
        let (access, key) = (form.value("access"), form.value("secret"));
        if uses_keys(&path) && !access.is_empty() && !key.is_empty() {
            self.context.remotes.s3_set_session(profile_of(&path).as_deref(), &access, &key);
            self.context.registry.forget(&path);
        }
        self.ai_token += 1;
        let token = self.ai_token;
        form.set_line("test", "Testing…");
        let registry = self.context.registry.clone();
        let location = path.to_string();
        self.spawn_task(async move {
            let lines = connections::run_test(registry, location).await;
            AppEvent::ConnectionTested { token, lines }
        });
        Some(token)
    }

    /// The test finished: its result goes in the form's line.
    pub(super) fn connection_tested(&mut self, token: u64, lines: Vec<String>) {
        let Some(Overlay::Form(FormDialog { form, purpose: FormPurpose::Connection(state) })) =
            &mut self.overlay
        else {
            return;
        };
        if state.testing != Some(token) {
            return;
        }
        state.testing = None;
        let failed = lines.iter().any(|l| l.contains("Failed:"));
        let line = if failed {
            "Test failed: the log shows every step and the whole error".to_owned()
        } else {
            lines
                .iter()
                .rev()
                .find_map(|l| l.strip_prefix("Result: "))
                .map_or_else(String::new, |r| format!("Test: {r}"))
        };
        form.set_line("test", &line);
        if failed {
            // The whole log, wrapped at the window and scrolling, over the
            // form; Enter or Esc comes back to it, `c` copies the log.
            let mut log = MessageDialog::new(crate::dialogs::CONNECTION_TEST, lines);
            log.back_stash = true;
            self.stash = self.overlay.take();
            self.overlay = Some(Overlay::Message(log));
        }
    }

    /// Enter: checks the form and stores the connection. `false` when
    /// something is wrong (shown next to the field).
    fn connection_submit(&mut self, form: &mut Form, state: &ConnectionState) -> bool {
        for id in ["address", "name", "user", "profile", "password", "access", "secret"] {
            form.set_error(id, None);
        }
        let fail = |form: &mut Form, id: &str, reason: &str| {
            form.set_error(id, (!reason.is_empty()).then(|| reason.to_owned()));
            if let Some(at) = form.controls.iter().position(|c| c.id == id) {
                form.focus = at;
            }
            false
        };
        let checked = match check(&form.value("address")) {
            Ok(c) => c,
            // No message: the address is red; the focus goes to it.
            Err(_) => return fail(form, "address", ""),
        };
        let name = form.value("name").trim().to_owned();
        if name.is_empty() {
            return fail(form, "name", "Give it a name");
        }
        let edited = state.edit.as_ref().map(|(n, _)| n.as_str());
        if self.context.config.connections.iter().any(|c| c.name == name) && edited != Some(&name) {
            return fail(form, "name", &format!("There is already a connection called {name}"));
        }
        let path = match Self::connection_location(form, &checked.path) {
            Ok(p) => p,
            Err(e) => return fail(form, "user", &e),
        };
        let uri = path.to_string();
        let replace = state.edit.clone();
        if !uses_password(&path) {
            self.store_connection(name, uri, replace, false);
            return true;
        }
        let login = form.value("login");
        let keys = uses_keys(&path);
        if login == KEEP {
            self.store_connection(name, uri, replace, false);
            return true;
        }
        let ask = login == ASK;
        let typed_password = {
            let p = form.value("password");
            if p.is_empty() { checked.secret.clone().unwrap_or_default() } else { p }
        };
        if keys {
            let (access, key) = (form.value("access").trim().to_owned(), form.value("secret"));
            if ask {
                if !access.is_empty() && !key.is_empty() {
                    self.context.remotes.s3_set_session(
                        profile_of(&path).as_deref(),
                        &access,
                        &key,
                    );
                }
                self.store_connection(name, uri, replace, true);
                return true;
            }
            if access.is_empty() {
                return fail(form, "access", "Type the access key ID");
            }
            if key.is_empty() {
                return fail(form, "secret", "Type the secret access key");
            }
            let profile = profile_of(&path);
            return match self.context.remotes.s3_save(profile.as_deref(), &access, &key) {
                Ok(file) => {
                    self.context.remotes.s3_set_session(profile.as_deref(), &access, &key);
                    self.store_connection(name, uri, replace, false);
                    self.set_status(format!("S3 keys saved in {}", file.display()));
                    true
                }
                Err(e) => fail(form, "secret", &format!("Cannot save the keys: {e}")),
            };
        }
        let Some(user) = user_of(&path) else {
            return fail(form, "user", "Type the user name");
        };
        let host = host_of(&path);
        if ask {
            if !typed_password.is_empty() {
                netrc::set_session(&host, &user, &typed_password);
            }
            self.store_connection(name, uri, replace, true);
            return true;
        }
        if typed_password.is_empty() {
            return fail(form, "password", "Type the password to save");
        }
        match self.context.secrets.store(&host, &user, &typed_password) {
            Ok(()) => {
                netrc::set_session(&host, &user, &typed_password);
                self.store_connection(name, uri, replace, false);
                self.set_status(format!(
                    "Login of {user}@{host} saved in {}",
                    self.context.secrets.name()
                ));
                true
            }
            Err(e) => fail(
                form,
                "password",
                &format!(
                    "Cannot save the login in {}: {e}. Choose Ask each time",
                    self.context.secrets.name()
                ),
            ),
        }
    }
}

fn connection_help_lines() -> Vec<String> {
    [
        "Saves a server or folder in the drive list.",
        "",
        "  Address    sftp://host[:port]/path, smb://…, davs://…, s3://bucket, agent://…,",
        "             rclone:REMOTE:path (the patterns are listed under the box; the address is",
        "             red until it is valid, then blue; user and password have their own fields)",
        "  Name       what the drive list calls it (the host, until you change it)",
        "  Login      Ask each time keeps the password in memory only; Save puts it in the",
        "             system keyring (S3 keys in ~/.aws/credentials); Keep as it is leaves",
        "             SSH keys, ssh-agent, ~/.netrc or ~/.aws as they are",
        "  Show       shows the password as you type it",
        "  Ctrl+T     tests the connection with what is typed; the answer shows in the form",
        "",
        "The password is never part of the address and never written to the settings.",
    ]
    .iter()
    .map(|l| (*l).to_owned())
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_names_are_checked() {
        assert!(valid_user("dan") && valid_user("d.an-1"));
        assert!(!valid_user("") && !valid_user("a b") && !valid_user("a@b") && !valid_user("a:b"));
    }
}
